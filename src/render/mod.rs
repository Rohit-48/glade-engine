//! Runs the render passes in order. `window.rs` and `headless.rs` decide where the result goes.

mod foliage;
mod frame;
mod glass;
mod gpu;
mod grass;
mod mesh;
mod opaque;
mod post;
mod scene;
mod shader;
mod shadow;
mod timing;
mod ui;
mod window;

use anyhow::{Result, anyhow};

use crate::{camera::Frustum, scene::Scene, sim::Snapshot, style::Style};
use foliage::FoliagePass;
use frame::Frame;
use glass::GlassPass;
use gpu::Gpu;
use grass::{GrassPass, View};
use opaque::OpaquePass;
use post::{PostPasses, PostTargets};
use scene::GpuScene;
use shadow::ShadowPass;

pub use gpu::create_instance;
pub use timing::{PASSES, Timer, Times};
pub use window::WindowRenderer;

/// Half floats store light far brighter than white, which bloom and the tonemap need.
const SCENE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Four depth samples per pixel smooth the edges of thin blades.
const MULTISAMPLE: wgpu::MultisampleState = wgpu::MultisampleState {
    count: 4,
    mask: !0,
    alpha_to_coverage_enabled: false,
};

pub struct Renderer {
    pub gpu: Gpu,
    frame: Frame,
    shadow: ShadowPass,
    opaque: OpaquePass,
    foliage: FoliagePass,
    grass: GrassPass,
    glass: GlassPass,
    post: PostPasses,
    scene: Option<GpuScene>,
    targets: Option<Targets>,
    /// Set this to measure passes.
    pub timer: Option<Timer>,
}

/// Textures that the scene passes draw into.
struct Targets {
    size: (u32, u32),
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
    /// `color` with its samples averaged, before the lantern is drawn.
    opaque: wgpu::TextureView,
    behind_glass: wgpu::BindGroup,
    /// The same with the lantern.
    resolved: wgpu::TextureView,
    post: PostTargets,
}

impl Renderer {
    pub fn new(
        instance: wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
        output_format: wgpu::TextureFormat,
    ) -> Result<Self> {
        let gpu = pollster::block_on(Gpu::new(instance, surface))?;
        let frame = Frame::new(&gpu.device);
        let opaque = OpaquePass::new(&gpu.device, &frame.layout, SCENE_FORMAT)?;
        let shadow = ShadowPass::new(&gpu.device, &frame.layout, &opaque.material_layout)?;
        let foliage = FoliagePass::new(
            &gpu.device,
            &frame.layout,
            &opaque.light_layout,
            &opaque.material_layout,
            SCENE_FORMAT,
        )?;
        let grass = GrassPass::new(
            &gpu.device,
            &frame.layout,
            &opaque.light_layout,
            SCENE_FORMAT,
        )?;
        let glass = GlassPass::new(
            &gpu.device,
            &frame.layout,
            &opaque.light_layout,
            &opaque.material_layout,
        )?;
        let post = PostPasses::new(&gpu.device, output_format)?;
        Ok(Self {
            gpu,
            frame,
            shadow,
            opaque,
            foliage,
            grass,
            glass,
            post,
            scene: None,
            targets: None,
            timer: None,
        })
    }

    /// Replaces everything that is drawn.
    pub fn set_scene(&mut self, scene: &Scene) {
        self.scene = Some(GpuScene::new(
            &self.gpu,
            &self.opaque.material_layout,
            &self.opaque.light_layout,
            &self.shadow.map,
            scene,
        ));
    }

    /// Recompiles all shaders from disk. A shader that fails keeps its previous version.
    pub fn reload_shaders(&mut self) -> Result<()> {
        let device = &self.gpu.device;
        let failures: Vec<String> = [
            self.shadow.reload_shader(device),
            self.opaque.reload_shader(device),
            self.foliage.reload_shader(device),
            self.grass.reload_shader(device),
            self.glass.reload_shader(device),
            self.post.reload_shaders(device),
        ]
        .into_iter()
        .filter_map(|result| result.err().map(|error| format!("{error:#}")))
        .collect();
        if failures.is_empty() {
            Ok(())
        } else {
            Err(anyhow!(failures.join("\n")))
        }
    }

    /// Records every pass needed to draw one frame into `target`.
    pub fn draw(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        size: (u32, u32),
        style: &Style,
        snapshot: &Snapshot,
    ) {
        let targets = match self.targets.take() {
            Some(targets) if targets.size == size => targets,
            _ => Targets::new(&self.gpu.device, size, &self.glass, &self.post),
        };
        let aspect = size.0 as f32 / size.1 as f32;
        let time = |pass| self.timer.as_ref().and_then(|timer| timer.writes(pass));
        let frame = &self.frame.group;
        if let Some(scene) = &self.scene {
            self.frame
                .update(&self.gpu.queue, aspect, style, snapshot, &scene.lighting);
            scene.move_objects(&self.gpu.queue, &snapshot.moved);
            self.shadow.draw(encoder, frame, scene, time("shadow"));
        }
        self.opaque.draw(
            encoder,
            &targets,
            style.background,
            frame,
            self.scene.as_ref(),
            time("opaque"),
        );
        self.foliage.draw(
            encoder,
            &targets,
            frame,
            self.scene.as_ref(),
            time("foliage"),
        );
        let view = View {
            frustum: Frustum::new(snapshot.camera.view_proj(aspect)),
            position: snapshot.camera.position,
        };
        self.grass.draw(
            encoder,
            &targets,
            frame,
            self.scene.as_ref(),
            &style.grass,
            &view,
            time("grass"),
        );
        self.glass
            .draw(encoder, &targets, frame, self.scene.as_ref(), time("glass"));
        self.post.draw(
            &self.gpu.queue,
            encoder,
            &targets,
            target,
            style,
            snapshot.focus_distance,
            self.timer.as_ref(),
        );
        self.targets = Some(targets);
        if let Some(timer) = &mut self.timer {
            timer.end_frame();
        }
    }
}

impl Targets {
    fn new(device: &wgpu::Device, size: (u32, u32), glass: &GlassPass, post: &PostPasses) -> Self {
        let texture = |label, format, sample_count| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width: size.0,
                        height: size.1,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let depth = texture("scene depth", DEPTH_FORMAT, MULTISAMPLE.count);
        let opaque = texture("scene without glass", SCENE_FORMAT, 1);
        let resolved = texture("scene", SCENE_FORMAT, 1);
        Self {
            size,
            color: texture("scene samples", SCENE_FORMAT, MULTISAMPLE.count),
            post: post.targets(device, size, &resolved, &depth),
            behind_glass: glass.read_behind(device, &opaque),
            opaque,
            depth,
            resolved,
        }
    }
}
