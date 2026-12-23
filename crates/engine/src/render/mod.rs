//! Runs the render passes in order. `window.rs` and `headless.rs` decide where the result goes.
//!
//! The engine opens each pass, and features such as grass only draw into it. That way any of them
//! can be missing without the others noticing.

mod frame;
mod gpu;
mod mesh;
mod opaque;
mod post;
mod scene;
mod shader;
mod shadow;
mod shapes;
mod timing;
mod ui;
pub(crate) use ui::zoom as ui_zoom;
mod window;

use anyhow::{Result, anyhow};
use wgpu::util::DeviceExt;

use crate::{
    camera::Camera,
    game::Setup,
    plugins::{Passed, Weather, WeatherStyle},
    scene::Scene,
    screen::Screen,
    style::{Fog, Style},
};
use frame::Frame;
use opaque::OpaquePass;
use post::{PostPasses, PostTargets};
use shadow::ShadowPass;

pub(crate) use gpu::{Gpu, create_instance};
pub(crate) use mesh::{drop_layouts, skinned_layouts, vertex_layouts};
pub(crate) use opaque::{DEPTH_TEST, solid_pipeline};
pub(crate) use post::PostOptions;
pub(crate) use scene::GpuScene;
pub(crate) use shader::{build, folder as shader_folder, read};
pub(crate) use shadow::shadow_pipeline;
pub(crate) use shapes::{Shapes, shape_pipeline};
pub(crate) use timing::{Timer, Times, median};
pub(crate) use ui::Painter;
pub use ui::Panel;
pub(crate) use window::WindowRenderer;

/// Half floats store light far brighter than white, which bloom and the tonemap need.
pub(crate) const SCENE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Four depth samples per pixel smooth the edges of thin blades.
pub(crate) const MULTISAMPLE: wgpu::MultisampleState = wgpu::MultisampleState {
    count: 4,
    mask: !0,
    alpha_to_coverage_enabled: false,
};

/// One moment of the world, seen from one camera.
pub(crate) struct View<'a> {
    pub world: &'a hecs::World,
    pub style: &'a Style,
    pub weather: Weather,
    pub passed: Passed,
    /// 0 shows the previous step, 1 the current one.
    pub alpha: f32,
    /// Width of the picture divided by its height.
    pub aspect: f32,
    pub camera: Camera,
    /// The camera as it was at this moment of the simulation. `camera` may have turned a little further
    /// already. None if the picture is seen from somewhere else than the game's camera.
    pub simulated: Option<Camera>,
    /// Distance along the view direction that is sharp.
    pub focus_distance: f32,
    /// Simulated seconds since the start.
    pub time: f32,
    /// Size of the scene's picture compared to the finished one.
    pub resolution: f32,
}

impl View<'_> {
    /// Moves things with an `InView` from where the simulation has them to where this picture needs them.
    pub fn to_picture(&self) -> glam::Mat4 {
        match self.simulated {
            Some(simulated) if simulated != self.camera => {
                self.camera.matrix() * simulated.matrix().inverse()
            }
            _ => glam::Mat4::IDENTITY,
        }
    }
}

/// When a feature draws.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Eq, Ord)]
pub(crate) enum Stage {
    /// Hides what is behind it.
    Solid,
    /// Paints over everything solid.
    OverSolid,
    /// Last, and it can read the finished picture without the see-through things.
    SeeThrough,
}

/// Pictures of the frame that a feature can read.
pub(crate) struct Attached<'a> {
    /// The picture without see-through things.
    pub behind: &'a wgpu::TextureView,
    /// If any feature needs them.
    pub shapes: Option<&'a Shapes>,
}

/// The part of a plugin that runs on the GPU. Frame values are bound to group 0, light to group 1.
/// Group 2 is for materials and group 3 for the feature's own values.
pub(crate) trait Feature {
    /// Name of its pass, for measuring.
    fn name(&self) -> &'static str;
    fn stage(&self) -> Stage;
    /// If a shader fails to compile, the old one has to stay.
    fn reload_shaders(&mut self, device: &wgpu::Device) -> Result<()>;
    /// The scene is another one now.
    fn set_scene(&mut self, _shared: &Shared, _scene: &Scene) {}
    /// The picture has another size now.
    fn resize(&mut self, _device: &wgpu::Device, _attached: &Attached) {}
    /// Whether it reads `Attached::shapes`.
    fn needs_shapes(&self) -> bool {
        false
    }
    /// Whether it asks what lies under a roof, also in dry weather.
    fn needs_cover(&self) -> bool {
        false
    }
    /// Name of a pass of its own before the scene is drawn, if there is one.
    fn first_pass(&self) -> Option<&'static str> {
        None
    }
    /// Draws into its own textures. `frame` is group 0. `Attached::shapes` is ready by then.
    fn draw_first(
        &self,
        _encoder: &mut wgpu::CommandEncoder,
        _frame: &wgpu::BindGroup,
        _time: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) {
    }
    /// Before each frame.
    fn prepare(&mut self, queue: &wgpu::Queue, view: &View);
    /// Adds shadows to the shadow map. There is no light in group 1 yet.
    fn draw_shadows(&self, _pass: &mut wgpu::RenderPass<'_>, _scene: &GpuScene) {}
    /// Adds its things to `Attached::shapes`, if there are any. There is no light in group 1.
    fn draw_shapes(&self, _pass: &mut wgpu::RenderPass<'_>, _scene: &GpuScene) {}
    /// Draws solid materials together with the engine's own.
    fn draw_surfaces(&self, _pass: &mut wgpu::RenderPass<'_>, _scene: &GpuScene) {}
    fn draw(&self, pass: &mut wgpu::RenderPass<'_>, scene: &GpuScene);
}

/// Plugins hand these over before there is a GPU.
pub(crate) type MakeFeature = Box<dyn Fn(&Shared) -> Result<Box<dyn Feature>>>;

/// The GPU, and what everything drawn in a scene has in common.
pub(crate) struct Shared {
    pub gpu: Gpu,
    frame: Frame,
    light_layout: wgpu::BindGroupLayout,
    pub material_layout: wgpu::BindGroupLayout,
}

impl Shared {
    fn new(gpu: Gpu) -> Self {
        Self {
            frame: Frame::new(&gpu.device),
            light_layout: scene::light_layout(&gpu.device),
            material_layout: scene::material_layout(&gpu.device),
            gpu,
        }
    }

    /// Bindings for something that is drawn in the scene.
    pub fn pipeline_layout(
        &self,
        label: &str,
        material: Option<&wgpu::BindGroupLayout>,
        own: Option<&wgpu::BindGroupLayout>,
    ) -> wgpu::PipelineLayout {
        self.layout(label, Some(&self.light_layout), material, own)
    }

    /// The same without light, for the shadow map, which can't be read meanwhile, and for shapes.
    pub fn shadow_layout(
        &self,
        label: &str,
        material: Option<&wgpu::BindGroupLayout>,
        own: Option<&wgpu::BindGroupLayout>,
    ) -> wgpu::PipelineLayout {
        self.layout(label, None, material, own)
    }

    fn layout(
        &self,
        label: &str,
        light: Option<&wgpu::BindGroupLayout>,
        material: Option<&wgpu::BindGroupLayout>,
        own: Option<&wgpu::BindGroupLayout>,
    ) -> wgpu::PipelineLayout {
        let groups = [Some(&self.frame.layout), light, material, own];
        let used = groups
            .iter()
            .rposition(Option::is_some)
            .map_or(0, |i| i + 1);
        let device = &self.gpu.device;
        device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(label),
            bind_group_layouts: &groups[..used],
            immediate_size: 0,
        })
    }
}

/// A feature's own values, for group 3.
pub(crate) struct Uniform {
    pub buffer: wgpu::Buffer,
    pub layout: wgpu::BindGroupLayout,
    pub group: wgpu::BindGroup,
}

impl Uniform {
    pub fn new(device: &wgpu::Device, label: &str, contents: &[u8]) -> Self {
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(label),
            entries: &[Self::ENTRY],
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        });
        Self {
            buffer,
            layout,
            group,
        }
    }

    /// Binding 0 of group 3.
    pub const ENTRY: wgpu::BindGroupLayoutEntry = wgpu::BindGroupLayoutEntry {
        binding: 0,
        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    };
}

pub(crate) struct Renderer {
    shared: Shared,
    shadow: ShadowPass,
    opaque: OpaquePass,
    /// In drawing order.
    features: Vec<Box<dyn Feature>>,
    post: PostPasses,
    scene: Option<GpuScene>,
    targets: Option<Targets>,
    /// Whether there can be rain.
    has_weather: bool,
    /// Set this to measure passes.
    pub timer: Option<Timer>,
}

/// Textures that the scene passes draw into.
struct Targets {
    size: (u32, u32),
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
    /// `color` with its samples averaged, before see-through things are drawn.
    solid: wgpu::TextureView,
    /// The same with them. None if there are none.
    complete: Option<wgpu::TextureView>,
    shapes: Option<Shapes>,
    post: PostTargets,
}

impl Renderer {
    pub fn new(
        instance: wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
        output_format: wgpu::TextureFormat,
        setup: &Setup,
    ) -> Result<Self> {
        let shared = Shared::new(pollster::block_on(Gpu::new(instance, surface))?);
        let mut features = setup
            .features
            .iter()
            .map(|make| make(&shared))
            .collect::<Result<Vec<_>>>()?;
        // Keeps the order in which the plugins were added within each stage.
        features.sort_by_key(|feature| feature.stage());
        Ok(Self {
            shadow: ShadowPass::new(&shared)?,
            opaque: OpaquePass::new(&shared)?,
            features,
            post: PostPasses::new(&shared.gpu.device, output_format, setup.post)?,
            shared,
            scene: None,
            targets: None,
            has_weather: setup.style.find::<WeatherStyle>().is_some(),
            timer: None,
        })
    }

    pub fn gpu(&self) -> &Gpu {
        &self.shared.gpu
    }

    /// Names of everything that is measured, in drawing order.
    pub fn passes(&self) -> Vec<&'static str> {
        let features = self.features.iter().map(|feature| feature.name());
        let cover = (self.has_weather || self.needs_cover()).then_some("cover");
        let shapes = self.needs_shapes().then_some("shapes");
        ["shadow"]
            .into_iter()
            .chain(cover)
            .chain(shapes)
            .chain(self.features.iter().filter_map(|f| f.first_pass()))
            .chain(["opaque"])
            .chain(features)
            .chain(self.post.passes())
            .collect()
    }

    fn needs_shapes(&self) -> bool {
        self.features.iter().any(|feature| feature.needs_shapes())
    }

    fn needs_cover(&self) -> bool {
        self.features.iter().any(|feature| feature.needs_cover())
    }

    /// Replaces everything that is drawn.
    pub fn set_scene(&mut self, scene: &Scene) {
        let maps = [&self.shadow.map, &self.shadow.cover];
        self.scene = Some(GpuScene::new(&self.shared, maps, scene));
        for feature in &mut self.features {
            feature.set_scene(&self.shared, scene);
        }
    }

    /// Recompiles all shaders from disk. A shader that fails keeps its previous version.
    pub fn reload_shaders(&mut self) -> Result<()> {
        let device = &self.shared.gpu.device;
        let mut results = vec![
            self.shadow.reload_shader(device),
            self.opaque.reload_shader(device),
            self.post.reload_shaders(device),
        ];
        results.extend(self.features.iter_mut().map(|f| f.reload_shaders(device)));
        let failures: Vec<_> = results
            .into_iter()
            .filter_map(|result| result.err().map(|error| format!("{error:#}")))
            .collect();
        match failures.is_empty() {
            true => Ok(()),
            false => Err(anyhow!(failures.join("\n"))),
        }
    }

    /// Records every pass needed to draw one frame into `target`. Without a scene there are none.
    pub fn draw(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        size: (u32, u32),
        view: &View,
    ) {
        // Only the last pass works at full size.
        let size = Screen::scaled(size, view.resolution);
        let needs_shapes = self.needs_shapes();
        let needs_cover = self.needs_cover();
        // Without rain, a map that nobody asks for only gets cleared.
        let is_wet = view.weather.rain > 0.0 || view.passed.wet > 0.0;
        let with_cover = needs_cover || (self.has_weather && is_wet);
        let Some(scene) = &mut self.scene else { return };
        let (device, queue) = (&self.shared.gpu.device, &self.shared.gpu.queue);
        let targets = match self.targets.take() {
            Some(targets) if targets.size == size => targets,
            _ => {
                let targets = Targets::new(
                    device,
                    size,
                    self.features.iter().any(|f| f.stage() == Stage::SeeThrough),
                    needs_shapes,
                    &self.post,
                );
                let attached = Attached {
                    behind: &targets.solid,
                    shapes: targets.shapes.as_ref(),
                };
                for feature in &mut self.features {
                    feature.resize(device, &attached);
                }
                targets
            }
        };
        let joints = scene.place_objects(&self.shared.gpu, view);
        let frame = &mut self.shared.frame;
        let gpu = &self.shared.gpu;
        frame.update(gpu, view, &scene.lighting, &joints, with_cover);
        for feature in &mut self.features {
            feature.prepare(queue, view);
        }
        let scene = &*scene;
        let frame = &self.shared.frame.group;
        let time = |pass| self.timer.as_ref().and_then(|timer| timer.writes(pass));

        let mut pass = self.shadow.begin(encoder, time("shadow"));
        pass.set_bind_group(0, frame, &[]);
        self.shadow.draw(&mut pass, scene);
        for feature in &self.features {
            feature.draw_shadows(&mut pass, scene);
        }
        drop(pass);

        if self.has_weather || needs_cover {
            let mut pass = self.shadow.begin_cover(encoder, time("cover"));
            if with_cover {
                pass.set_bind_group(0, &self.shared.frame.above, &[]);
                self.shadow.draw(&mut pass, scene);
                self.shadow.draw_panes(&mut pass, scene);
            }
        }

        if let Some(shapes) = &targets.shapes {
            let mut pass = shapes.begin(encoder, time("shapes"));
            pass.set_bind_group(0, frame, &[]);
            for feature in &self.features {
                feature.draw_shapes(&mut pass, scene);
            }
        }

        for feature in &self.features {
            if let Some(name) = feature.first_pass() {
                feature.draw_first(encoder, frame, time(name));
            }
        }

        // The last pass before and after the see-through things begin averages the samples.
        let stages = self.features.iter().map(|feature| feature.stage());
        let mut see_through_left = stages.filter(|stage| *stage == Stage::SeeThrough).count();
        let mut solid_left = self.features.len() - see_through_left;
        let resolve = (solid_left == 0).then_some(&targets.solid);
        let background = Some(view.style.get::<Fog>().background);
        let mut pass = targets.begin(encoder, "opaque", background, resolve, time("opaque"));
        pass.set_bind_group(0, frame, &[]);
        pass.set_bind_group(1, &scene.light_group, &[]);
        self.opaque.draw(&mut pass, scene);
        for feature in &self.features {
            feature.draw_surfaces(&mut pass, scene);
        }
        drop(pass);

        for feature in &self.features {
            let resolve = match feature.stage() {
                Stage::Solid | Stage::OverSolid => {
                    solid_left -= 1;
                    (solid_left == 0).then_some(&targets.solid)
                }
                Stage::SeeThrough => {
                    see_through_left -= 1;
                    targets.complete.as_ref().filter(|_| see_through_left == 0)
                }
            };
            let name = feature.name();
            let mut pass = targets.begin(encoder, name, None, resolve, time(name));
            pass.set_bind_group(0, frame, &[]);
            pass.set_bind_group(1, &scene.light_group, &[]);
            feature.draw(&mut pass, scene);
        }
        self.post.draw(
            queue,
            encoder,
            &targets.post,
            target,
            view,
            self.timer.as_ref(),
        );
        self.targets = Some(targets);
        if let Some(timer) = &mut self.timer {
            timer.end_frame();
        }
    }
}

impl Targets {
    fn new(
        device: &wgpu::Device,
        size: (u32, u32),
        see_through: bool,
        shapes: bool,
        post: &PostPasses,
    ) -> Self {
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
        let solid = texture("solid scene", SCENE_FORMAT, 1);
        let complete = see_through.then(|| texture("scene", SCENE_FORMAT, 1));
        Self {
            size,
            color: texture("scene samples", SCENE_FORMAT, MULTISAMPLE.count),
            post: post.targets(device, size, complete.as_ref().unwrap_or(&solid), &depth),
            shapes: shapes.then(|| Shapes::new(device, size)),
            solid,
            complete,
            depth,
        }
    }

    /// Starts a pass that adds to the scene, or with `clear` starts it anew. With `resolve`, the
    /// samples of each pixel are averaged into that texture at the end.
    fn begin<'a>(
        &self,
        encoder: &'a mut wgpu::CommandEncoder,
        label: &str,
        clear: Option<crate::color::Color>,
        resolve: Option<&wgpu::TextureView>,
        timestamps: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) -> wgpu::RenderPass<'a> {
        let (color, depth) = match clear {
            Some(color) => {
                let [r, g, b] = color.0.map(f64::from);
                // Depth is reversed, so 0 is infinitely far away.
                let color = wgpu::Color { r, g, b, a: 1.0 };
                (wgpu::LoadOp::Clear(color), wgpu::LoadOp::Clear(0.0))
            }
            None => (wgpu::LoadOp::Load, wgpu::LoadOp::Load),
        };
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(label),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.color,
                depth_slice: None,
                resolve_target: resolve,
                ops: wgpu::Operations {
                    load: color,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth,
                depth_ops: Some(wgpu::Operations {
                    load: depth,
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: timestamps,
            ..Default::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use glam::{Mat4, Vec3};
    use hecs::World;

    use super::*;
    use crate::{
        App,
        assets::gltf::{MaterialData, MaterialKind, MeshData, Model},
        game::Plugins,
        plugins::*,
        scene::Object,
    };

    /// Draws a square with these plugins and returns the names of the passes.
    fn draw(plugins: impl Plugins) -> Vec<&'static str> {
        let setup = App::new("test").plugins(plugins).set_up().unwrap();
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let mut renderer = Renderer::new(create_instance(), None, format, &setup).unwrap();
        let model = Model {
            meshes: vec![MeshData {
                positions: vec![Vec3::ZERO, Vec3::X, Vec3::Y],
                normals: vec![Vec3::Z; 3],
                uvs: vec![Default::default(); 3],
                colors: vec![Vec3::ONE; 3],
                indices: vec![0, 1, 2],
                ..Default::default()
            }],
            materials: vec![MaterialData {
                color: [1.0; 3],
                image: None,
                kind: MaterialKind::Ramp,
            }],
            ..Default::default()
        };
        let object = Object::of_model(0, Mat4::IDENTITY, false);
        let camera = Camera::looking_at(Vec3::Z * 3.0, Vec3::ZERO, 1.0);
        let scene = Scene::from_parts(camera, vec![model], vec![object]);
        let mut world = World::new();
        scene.spawn(&mut world, &setup, None).unwrap();
        renderer.set_scene(&scene);
        let device = &renderer.gpu().device;
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: 64,
                height: 32,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        let view = View {
            world: &world,
            style: &setup.style,
            weather: Weather {
                rain: 1.0,
                ..Weather::CLEAR
            },
            passed: Passed::default(),
            alpha: 1.0,
            aspect: 2.0,
            camera,
            simulated: None,
            focus_distance: 3.0,
            time: 0.0,
            resolution: 1.0,
        };
        let target = target.create_view(&Default::default());
        renderer.draw(&mut encoder, &target, (64, 32), &view);
        renderer.gpu().queue.submit([encoder.finish()]);
        assert_eq!(renderer.gpu().error_count(), 0);
        renderer.reload_shaders().unwrap();
        renderer.passes()
    }

    #[test]
    fn every_plugin_works_without_the_others() {
        assert_eq!(draw(Physics), ["shadow", "opaque", "composite"]);
        assert_eq!(draw(Bloom), ["shadow", "opaque", "bloom", "composite"]);
        assert_eq!(draw(DepthOfField)[2], "dof");
        assert_eq!(draw(Grass)[2], "grass");
        assert_eq!(draw(Foliage)[2], "foliage");
        assert_eq!(draw(Glass)[2], "glass");
        let lines = ["shadow", "shapes", "opaque", "outlines", "composite"];
        assert_eq!(draw(Outlines), lines);
        assert_eq!(draw(Lamps), ["shadow", "opaque", "composite"]);
        let contact = ["shadow", "shapes", "contact", "opaque", "contact shade"];
        assert_eq!(draw(ContactShade)[..5], contact);
        assert_eq!(draw(Dust)[1..4], ["cover", "opaque", "dust"]);
        assert_eq!(draw(Streams)[2], "streams");
        let weather = ["shadow", "cover", "opaque", "rain", "composite"];
        assert_eq!(draw(ShowWeather), weather);
        // Lines go over everything solid, whatever the order in the list.
        assert_eq!(draw((Outlines, Foliage))[3..5], ["foliage", "outlines"]);
        // See-through things come last, whatever the order in the list.
        assert_eq!(draw((Glass, Grass))[2..4], ["grass", "glass"]);
    }
}
