//! What changes with the hour of the day: the sky, and lamps that switch themselves on.
//!
//! The game has the clock and tells the look what time it is, see `Style::set_hour`. Which colours and
//! which sun belong to an hour is in `times` in the style file.

use anyhow::Result;
use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use hecs::World;
use serde::{Deserialize, Serialize};

use crate::{
    color::Color,
    game::{Context, Plugin, Setup},
    plugins::Shown,
    render::{
        self, DEPTH_TEST, Feature, GpuScene, MULTISAMPLE, SCENE_FORMAT, Shared, Stage, Uniform,
        View,
    },
    style::{Light, Panel, Section, mix},
};

const SHADER: &str = "sky.wgsl";

/// Draws a sky, and lets lamps follow the clock.
pub struct Daytime;

impl Plugin for Daytime {
    fn name(&self) -> &'static str {
        "Daytime"
    }

    fn setup(&mut self, setup: &mut Setup) -> Result<()> {
        setup.style::<SkyStyle>();
        setup.component::<LitAt>("lit_at");
        setup
            .features
            .push(Box::new(|shared| Ok(Box::new(SkyFeature::new(shared)?))));
        Ok(())
    }

    fn loaded(&mut self, world: &mut World, ctx: &mut Context) {
        switch(world, ctx.style.hour(), ctx.weather.gloom());
    }

    fn step(&mut self, world: &mut World, ctx: &mut Context) {
        switch(world, ctx.style.hour(), ctx.weather.gloom());
    }
}

fn switch(world: &mut World, hour: Option<f32>, gloom: f32) {
    let Some(hour) = hour else {
        return;
    };
    for lit in world.query_mut::<&mut LitAt>() {
        lit.level = lit.at(hour).max(gloom * lit.gloom);
    }
}

/// The `Lamp` and the `Glow` of this object only shine at these hours. Without a clock they always do.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LitAt {
    /// The hours at which it goes on and off. It can shine across midnight.
    pub from: f32,
    pub to: f32,
    /// How many hours it takes to get bright, and to go out.
    pub fade: f32,
    /// How bright it is on the dullest day, whatever the hour.
    pub gloom: f32,
    /// The share of its `Glow` that is left while it is off, so that a lamp doesn't turn black.
    pub off: f32,
    /// From 0 to 1.
    #[serde(skip)]
    level: f32,
}

impl Default for LitAt {
    fn default() -> Self {
        Self {
            from: 18.0,
            to: 7.0,
            fade: 0.25,
            gloom: 0.0,
            off: 0.3,
            level: 1.0,
        }
    }
}

impl LitAt {
    fn at(&self, hour: f32) -> f32 {
        let since_on = (hour - self.from).rem_euclid(24.0);
        let length = (self.to - self.from).rem_euclid(24.0);
        let fade = self.fade.max(0.001);
        match since_on < length {
            true => (since_on / fade).min(1.0),
            // On its way out.
            false => (1.0 - (since_on - length) / fade).max(0.0),
        }
    }

    /// What the strength of its lamp is multiplied by.
    pub(crate) fn lamp(&self) -> f32 {
        self.level
    }

    pub(crate) fn glow(&self) -> f32 {
        mix(self.off, 1.0, self.level)
    }
}

/// The sun in it, or the moon, stands where `Light::sun` says that the light comes from. Below the horizon
/// it can't be seen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SkyStyle {
    pub top: Color,
    pub horizon: Color,
    /// How quickly the colour of the horizon ends. Higher is sooner.
    pub curve: f32,
    pub disc: Color,
    /// Its brightness. Above 1 is brighter than white and feeds the bloom.
    pub brightness: f32,
    /// How wide it is, in degrees.
    pub size: f32,
    /// Light in the haze around it.
    pub halo: f32,
    pub stars: f32,
    /// Share of the sky, from 0 to 1.
    pub clouds: f32,
    pub cloud: Color,
    pub cloud_shadow: Color,
    pub cloud_size: f32,
    pub cloud_speed: f32,
    /// Share of the sunlight that a cloud holds back where its shadow falls.
    pub cloud_shade: f32,
    /// How high they are, in units. Higher ones have larger shadows, which move faster.
    pub cloud_altitude: f32,
}

impl Default for SkyStyle {
    fn default() -> Self {
        Self {
            top: Color::hex(0x5b93c4),
            horizon: Color::hex(0xc9dfe8),
            curve: 2.5,
            disc: Color::hex(0xfff3d0),
            brightness: 1.5,
            size: 4.0,
            halo: 0.3,
            stars: 0.0,
            clouds: 0.4,
            cloud: Color::hex(0xf7f7f2),
            cloud_shadow: Color::hex(0xcfdce4),
            cloud_size: 1.0,
            cloud_speed: 0.01,
            cloud_shade: 0.0,
            cloud_altitude: 40.0,
        }
    }
}

impl Section for SkyStyle {
    const NAME: &str = "sky";
    const TITLE: &str = "Sky";

    fn sliders(&mut self, panel: &mut Panel) {
        panel.color("Above", &mut self.top);
        panel.color("Horizon", &mut self.horizon);
        panel.slider("Horizon ends", &mut self.curve, 1.0..=10.0);
        panel.color("Sun or moon", &mut self.disc);
        panel.slider("Brightness", &mut self.brightness, 0.0..=5.0);
        panel.slider("Size", &mut self.size, 0.0..=20.0);
        panel.slider("Halo", &mut self.halo, 0.0..=2.0);
        panel.slider("Stars", &mut self.stars, 0.0..=2.0);
        panel.slider("Clouds", &mut self.clouds, 0.0..=1.0);
        panel.color("Cloud", &mut self.cloud);
        panel.color("Cloud shadow", &mut self.cloud_shadow);
        panel.slider("Cloud size", &mut self.cloud_size, 0.2..=5.0);
        panel.slider("Cloud speed", &mut self.cloud_speed, 0.0..=0.2);
        panel.slider("Cloud shade", &mut self.cloud_shade, 0.0..=1.0);
        panel.slider("Cloud altitude", &mut self.cloud_altitude, 5.0..=200.0);
    }

    fn blend(&self, next: &Self, t: f32) -> Self {
        Self {
            top: self.top.mix(next.top, t),
            horizon: self.horizon.mix(next.horizon, t),
            curve: mix(self.curve, next.curve, t),
            disc: self.disc.mix(next.disc, t),
            brightness: mix(self.brightness, next.brightness, t),
            size: mix(self.size, next.size, t),
            halo: mix(self.halo, next.halo, t),
            stars: mix(self.stars, next.stars, t),
            clouds: mix(self.clouds, next.clouds, t),
            cloud: self.cloud.mix(next.cloud, t),
            cloud_shadow: self.cloud_shadow.mix(next.cloud_shadow, t),
            // Blending these would move every cloud at once.
            cloud_size: self.cloud_size,
            cloud_speed: self.cloud_speed,
            cloud_shade: mix(self.cloud_shade, next.cloud_shade, t),
            cloud_altitude: self.cloud_altitude,
        }
    }
}

/// Must match `Sky` in `sky.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SkyUniform {
    forward: Vec3,
    curve: f32,
    right: Vec3,
    stars: f32,
    up: Vec3,
    halo: f32,
    top: [f32; 3],
    disc_edge: f32,
    disc: Vec3,
    mist: f32,
    horizon: [f32; 3],
    padding_1: f32,
    disc_direction: Vec3,
    padding_2: f32,
    cloud: [f32; 3],
    padding_3: f32,
    cloud_shadow: [f32; 3],
    padding_4: f32,
}

struct SkyFeature {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::PipelineLayout,
    uniform: Uniform,
}

impl SkyFeature {
    fn new(shared: &Shared) -> Result<Self> {
        let device = &shared.gpu.device;
        let uniform = Uniform::new(device, "sky", &[0; size_of::<SkyUniform>()]);
        let layout = shared.pipeline_layout("sky", None, Some(&uniform.layout));
        Ok(Self {
            pipeline: create_pipeline(device, &layout)?,
            layout,
            uniform,
        })
    }
}

impl Feature for SkyFeature {
    fn name(&self) -> &'static str {
        "sky"
    }

    fn stage(&self) -> Stage {
        Stage::Solid
    }

    fn reload_shaders(&mut self, device: &wgpu::Device) -> Result<()> {
        self.pipeline = create_pipeline(device, &self.layout)?;
        Ok(())
    }

    fn prepare(&mut self, queue: &wgpu::Queue, view: &View) {
        let style: &SkyStyle = view.style.get();
        let camera = view.camera.matrix();
        let half_height = (view.camera.fov_y / 2.0).tan();
        let direction = |local: Vec3| camera.transform_vector3(local);
        let weather = Shown::new(view);
        // What still shines through a closed sky.
        let clear = weather.sunlight();
        let uniform = SkyUniform {
            forward: direction(Vec3::NEG_Z),
            curve: style.curve.max(0.01),
            right: direction(Vec3::X) * half_height * view.aspect,
            stars: style.stars * clear,
            up: direction(Vec3::Y) * half_height,
            halo: style.halo * clear,
            top: weather.dull(style.top).0,
            disc_edge: (style.size / 2.0).to_radians().cos(),
            disc: Vec3::from(weather.dull(style.disc).0) * style.brightness,
            // Almost nothing is left of the horizon in the thickest mist.
            mist: 1.0 - (-60.0 * weather.mist()).exp(),
            horizon: weather.dull(style.horizon).0,
            padding_1: 0.0,
            disc_direction: view.style.get::<Light>().sun.place(),
            padding_2: 0.0,
            // A closed sky has no bright side.
            cloud: weather
                .dull(style.cloud.mix(style.cloud_shadow, 0.65 * weather.gloom))
                .0,
            padding_3: 0.0,
            cloud_shadow: weather.dull(style.cloud_shadow).0,
            padding_4: 0.0,
        };
        queue.write_buffer(&self.uniform.buffer, 0, bytemuck::bytes_of(&uniform));
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>, _: &GpuScene) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(3, &self.uniform.group, &[]);
        pass.draw(0..3, 0..1);
    }
}

fn create_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
) -> Result<wgpu::RenderPipeline> {
    render::build(device, SHADER, &render::read(SHADER)?, |module| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sky"),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module,
                entry_point: Some("vs_sky"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            // Only where nothing else is.
            depth_stencil: Some(wgpu::DepthStencilState {
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Equal),
                ..DEPTH_TEST
            }),
            multisample: MULTISAMPLE,
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: Some("fs_sky"),
                compilation_options: Default::default(),
                targets: &[Some(SCENE_FORMAT.into())],
            }),
            multiview_mask: None,
            cache: None,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lamps_shine_across_midnight() {
        let lamp = LitAt {
            from: 18.0,
            to: 7.0,
            fade: 0.5,
            ..Default::default()
        };
        for (hour, level) in [
            (12.0, 0.0),
            (18.0, 0.0),
            (18.25, 0.5),
            (19.0, 1.0),
            (0.0, 1.0),
            (6.9, 1.0),
            (7.25, 0.5),
            (8.0, 0.0),
        ] {
            assert!((lamp.at(hour) - level).abs() < 1e-4, "{hour}");
        }
        let one = LitAt {
            level: 0.0,
            off: 0.3,
            ..lamp
        };
        assert_eq!((one.lamp(), one.glow()), (0.0, 0.3));
    }
}
