//! Clouds, rain, wind and mist. The game says how much there is of each in `Context::weather`, and the
//! plugin shows it.

use anyhow::Result;
use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use hecs::World;
use serde::{Deserialize, Serialize};

use crate::{
    color::Color,
    game::{Context, Plugin, Setup},
    plugins::SkyStyle,
    render::{
        self, DEPTH_TEST, Feature, GpuScene, MULTISAMPLE, SCENE_FORMAT, Shared, Stage, Uniform,
        View,
    },
    style::{Panel, Section, Wind, mix},
    time::STEP,
};

const SHADER: &str = "rain.wgsl";

/// Shows `Context::weather`. Rain needs to know what lies under a roof, so solid things and window panes
/// inside the scene's `shadow_area` keep it out.
pub struct ShowWeather;

impl Plugin for ShowWeather {
    fn name(&self) -> &'static str {
        "ShowWeather"
    }

    fn setup(&mut self, setup: &mut Setup) -> Result<()> {
        setup.style::<WeatherStyle>();
        setup
            .features
            .push(Box::new(|shared| Ok(Box::new(RainFeature::new(shared)?))));
        Ok(())
    }

    fn loaded(&mut self, _: &mut World, ctx: &mut Context) {
        // Everything outside is as wet as it would be after a while.
        ctx.passed.wet = ctx.weather.rain.min(1.0);
    }

    fn step(&mut self, _: &mut World, ctx: &mut Context) {
        let style = ctx.style.get::<WeatherStyle>();
        let speed = ctx.style.get::<Wind>().speed;
        ctx.passed.pass(&ctx.weather, style, speed, STEP);
    }
}

/// How much there is of each kind of weather, from 0 to 1. A game changes it slowly.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Weather {
    /// 0 is the sky as the style file has it for this hour. 1 leaves no gap, and the day gets dull.
    pub clouds: f32,
    pub rain: f32,
    /// On top of the wind in the style file.
    pub wind: f32,
    pub mist: f32,
    /// None at all, also in the style's own sky.
    pub no_clouds: bool,
    pub no_cloud_shadows: bool,
}

/// What the weather has left behind until now.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Passed {
    /// How wet everything under the open sky is. Follows the rain.
    pub wet: f32,
    /// How far gusts and clouds have come because of `Weather::wind`, on top of what they do without it.
    /// Counted here, because with `speed * time` a new speed would also change where they have been.
    pub gusts: f32,
    pub drift: f32,
}

impl Default for Weather {
    fn default() -> Self {
        Self::CLEAR
    }
}

impl Weather {
    pub const CLEAR: Self = Self {
        clouds: 0.0,
        rain: 0.0,
        wind: 0.0,
        mist: 0.0,
        no_clouds: false,
        no_cloud_shadows: false,
    };

    /// How dull the day is, from 0 to 1. A sky that is only half closed is still a bright one.
    pub fn gloom(&self) -> f32 {
        let t = ((self.clouds - 0.3) / 0.7).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }
}

impl Passed {
    fn pass(&mut self, now: &Weather, style: &WeatherStyle, gust_speed: f32, dt: f32) {
        // It gets wet much faster than it dries.
        let (goal, seconds) = match now.rain > self.wet {
            true => (now.rain.min(1.0), style.soaks),
            false => (now.rain.min(1.0), style.dries),
        };
        let most = dt / seconds.max(0.1);
        self.wet += (goal - self.wet).clamp(-most, most);
        self.gusts += now.wind * style.gust_speed * gust_speed * dt;
        self.drift += now.wind * style.drift * dt;
    }
}

/// What each kind of weather looks like at its strongest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WeatherStyle {
    /// Under a closed sky, colours lean towards this one.
    pub dull: Color,
    /// How much they do, from 0 to 1.
    pub dullness: f32,
    /// Share of the brightness that is lost.
    pub darker: f32,
    /// Share of the direct sunlight that is lost, and what comes from everywhere instead.
    pub hides_sun: f32,
    pub fill: f32,
    /// How thick mist is, how thick rain makes the air, and how far from the camera both begin.
    pub mist: f32,
    pub haze: f32,
    pub mist_start: f32,
    /// How many times stronger the strongest wind bends things, on top of the usual one.
    pub wind: f32,
    /// How much faster it moves gusts, and clouds in sky widths per second.
    pub gust_speed: f32,
    pub drift: f32,
    pub drop: Color,
    pub drops: f32,
    /// In units, and units per second.
    pub drop_length: f32,
    pub drop_width: f32,
    pub drop_speed: f32,
    /// How visible one is, from 0 to 1.
    pub drop_opacity: f32,
    /// Share of the brightness that wet things lose.
    pub wet_darker: f32,
    /// How much of the wet ground is covered by puddles.
    pub puddles: f32,
    /// How visible the drops on window panes are.
    pub on_glass: f32,
    /// Seconds until everything is wet, and dry again.
    pub soaks: f32,
    pub dries: f32,
}

impl Default for WeatherStyle {
    fn default() -> Self {
        Self {
            dull: Color::hex(0xa9b4bf),
            dullness: 0.55,
            darker: 0.22,
            hides_sun: 0.85,
            fill: 0.08,
            mist: 0.05,
            haze: 0.012,
            mist_start: 7.0,
            wind: 2.5,
            gust_speed: 1.5,
            drift: 0.02,
            drop: Color::hex(0xe4eef4),
            drops: 9000.0,
            drop_length: 0.45,
            drop_width: 0.007,
            drop_speed: 11.0,
            drop_opacity: 0.5,
            wet_darker: 0.28,
            puddles: 0.5,
            on_glass: 0.45,
            soaks: 12.0,
            dries: 60.0,
        }
    }
}

impl Section for WeatherStyle {
    const NAME: &str = "weather";
    const TITLE: &str = "Weather";

    fn sliders(&mut self, panel: &mut Panel) {
        panel.color("Dull days", &mut self.dull);
        panel.slider("Dullness", &mut self.dullness, 0.0..=1.0);
        panel.slider("Darker", &mut self.darker, 0.0..=1.0);
        panel.slider("Hides the sun", &mut self.hides_sun, 0.0..=1.0);
        panel.slider("Fill", &mut self.fill, 0.0..=0.5);
        panel.slider("Mist", &mut self.mist, 0.0..=0.2);
        panel.slider("Haze in rain", &mut self.haze, 0.0..=0.1);
        panel.slider("Mist begins", &mut self.mist_start, 0.0..=30.0);
        panel.slider("Wind", &mut self.wind, 0.0..=8.0);
        panel.slider("Gust speed", &mut self.gust_speed, 0.0..=5.0);
        panel.slider("Cloud speed", &mut self.drift, 0.0..=0.2);
        panel.color("Drop", &mut self.drop);
        panel.slider("Drops", &mut self.drops, 0.0..=30000.0);
        panel.slider("Drop length", &mut self.drop_length, 0.05..=2.0);
        panel.slider("Drop width", &mut self.drop_width, 0.001..=0.03);
        panel.slider("Drop speed", &mut self.drop_speed, 1.0..=30.0);
        panel.slider("Drop opacity", &mut self.drop_opacity, 0.0..=1.0);
        panel.slider("Wet is darker", &mut self.wet_darker, 0.0..=1.0);
        panel.slider("Puddles", &mut self.puddles, 0.0..=1.0);
        panel.slider("Drops on glass", &mut self.on_glass, 0.0..=1.0);
        panel.slider("Gets wet in", &mut self.soaks, 0.1..=60.0);
        panel.slider("Dries in", &mut self.dries, 0.1..=300.0);
    }
}

/// The weather as the renderer needs it, together with its look. Without the plugin it is always clear.
pub(crate) struct Shown {
    pub now: Weather,
    pub passed: Passed,
    pub style: WeatherStyle,
    pub gloom: f32,
}

impl Shown {
    pub fn new(view: &View) -> Self {
        let (now, passed, style) = match view.style.find::<WeatherStyle>() {
            Some(style) => (view.weather, view.passed, style.clone()),
            None => (Weather::CLEAR, Passed::default(), WeatherStyle::default()),
        };
        Self {
            now,
            passed,
            style,
            gloom: now.gloom(),
        }
    }

    /// What is left of the direct sunlight.
    pub fn sunlight(&self) -> f32 {
        1.0 - self.gloom * self.style.hides_sun
    }

    /// Light that a closed sky sends from everywhere.
    pub fn fill(&self) -> f32 {
        self.gloom * self.style.fill
    }

    /// A colour of the sky or the light, as it is on a dull day. It keeps its brightness apart from
    /// `darker`, so that a dull night is still a night.
    pub fn dull(&self, color: Color) -> Color {
        if self.gloom <= 0.0 {
            return color;
        }
        let brightness = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        let share = brightness(color.0) / brightness(self.style.dull.0).max(0.001);
        let grey = Color(self.style.dull.0.map(|c| c * share));
        let mixed = color.mix(grey, self.gloom * self.style.dullness);
        Color(mixed.0.map(|c| c * (1.0 - self.gloom * self.style.darker)))
    }

    pub fn wind(&self) -> f32 {
        1.0 + self.now.wind * self.style.wind
    }

    /// Mist per unit of distance.
    pub fn mist(&self) -> f32 {
        self.now.mist * self.style.mist + self.now.rain * self.style.haze
    }

    /// How much of the sky clouds cover. More than 1 closes the last gaps.
    pub fn cloud_cover(&self, sky: &SkyStyle) -> f32 {
        match self.now.no_clouds {
            true => 0.0,
            false => mix(sky.clouds, 1.35_f32.max(sky.clouds), self.now.clouds),
        }
    }

    /// Share of the sunlight that one cloud holds back. Under a closed sky there is no sun left to lose.
    pub fn cloud_shade(&self, sky: &SkyStyle) -> f32 {
        match self.now.no_clouds || self.now.no_cloud_shadows {
            true => 0.0,
            false => sky.cloud_shade * (1.0 - self.gloom),
        }
    }
}

/// Must match `Rain` in `rain.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct RainUniform {
    color: Vec3,
    opacity: f32,
    /// Units per second, slanted by the wind.
    velocity: Vec3,
    length: f32,
    width: f32,
    padding: [f32; 3],
}

struct RainFeature {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::PipelineLayout,
    uniform: Uniform,
    drops: u32,
}

impl RainFeature {
    fn new(shared: &Shared) -> Result<Self> {
        let device = &shared.gpu.device;
        let uniform = Uniform::new(device, "rain", &[0; size_of::<RainUniform>()]);
        let layout = shared.pipeline_layout("rain", None, Some(&uniform.layout));
        Ok(Self {
            pipeline: create_pipeline(device, &layout)?,
            layout,
            uniform,
            drops: 0,
        })
    }
}

impl Feature for RainFeature {
    fn name(&self) -> &'static str {
        "rain"
    }

    fn stage(&self) -> Stage {
        Stage::SeeThrough
    }

    fn reload_shaders(&mut self, device: &wgpu::Device) -> Result<()> {
        self.pipeline = create_pipeline(device, &self.layout)?;
        Ok(())
    }

    fn prepare(&mut self, queue: &wgpu::Queue, view: &View) {
        let shown = Shown::new(view);
        let style = &shown.style;
        self.drops = (style.drops * shown.now.rain.max(0.0)) as u32;
        let (wind_x, wind_z) = view.style.get::<Wind>().direction.to_radians().sin_cos();
        // It lights up with the sky, so at night the drops are dark too.
        let sky = view.style.find::<SkyStyle>().map(|sky| sky.horizon);
        let light = shown.dull(sky.unwrap_or(Color([1.0; 3])));
        let slant = 0.8 + 4.0 * shown.now.wind;
        let uniform = RainUniform {
            color: Vec3::from(style.drop.0) * Vec3::from(light.0),
            opacity: style.drop_opacity,
            velocity: Vec3::new(wind_x * slant, -style.drop_speed.max(0.1), wind_z * slant),
            length: style.drop_length,
            width: style.drop_width,
            padding: [0.0; 3],
        };
        queue.write_buffer(&self.uniform.buffer, 0, bytemuck::bytes_of(&uniform));
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>, _: &GpuScene) {
        if self.drops > 0 {
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(3, &self.uniform.group, &[]);
            pass.draw(0..6, 0..self.drops);
        }
    }
}

fn create_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
) -> Result<wgpu::RenderPipeline> {
    render::build(device, SHADER, &render::read(SHADER)?, |module| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("rain"),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module,
                entry_point: Some("vs_rain"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                depth_write_enabled: Some(false),
                ..DEPTH_TEST
            }),
            multisample: MULTISAMPLE,
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: Some("fs_rain"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: SCENE_FORMAT,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(now: Weather) -> Shown {
        let style = WeatherStyle::default();
        Shown {
            now,
            passed: Passed::default(),
            style,
            gloom: now.gloom(),
        }
    }

    #[test]
    fn clear_weather_changes_nothing() {
        let clear = shown(Weather::CLEAR);
        let color = Color::hex(0x7ca6cf);
        assert_eq!(clear.dull(color), color);
        assert_eq!(
            (clear.sunlight(), clear.fill(), clear.wind()),
            (1.0, 0.0, 1.0)
        );
        assert_eq!(clear.mist(), 0.0);
    }

    #[test]
    fn a_closed_sky_is_dull_and_a_dull_night_stays_dark() {
        let closed = shown(Weather {
            clouds: 1.0,
            ..Weather::CLEAR
        });
        assert!(closed.sunlight() < 0.3);
        let brightness = |color: Color| color.0.iter().sum::<f32>();
        for hex in [0x7ca6cf, 0x0f1736] {
            let color = Color::hex(hex);
            let dull = closed.dull(color);
            assert!(brightness(dull) < brightness(color), "{hex:x}");
            let spread = |Color([r, _, b]): Color| (b - r) / b;
            assert!(spread(dull) < spread(color), "{hex:x} is still as blue");
        }
        // The style may have more clouds than that already.
        let sky = SkyStyle {
            clouds: 2.0,
            ..Default::default()
        };
        assert_eq!(closed.cloud_cover(&sky), 2.0);
    }

    #[test]
    fn rain_soaks_fast_and_dries_slowly() {
        let style = WeatherStyle::default();
        let rain = Weather {
            rain: 1.0,
            wind: 1.0,
            ..Weather::CLEAR
        };
        let mut passed = Passed::default();
        for _ in 0..60 * 13 {
            passed.pass(&rain, &style, 1.0, STEP);
        }
        assert_eq!(passed.wet, 1.0);
        let before = passed;
        assert!(before.gusts > 1.0 && before.drift > 0.1);
        for _ in 0..60 * 13 {
            passed.pass(&Weather::CLEAR, &style, 1.0, STEP);
        }
        assert!(passed.wet > 0.7 && passed.wet < 1.0);
        // What the wind has moved stays where it is.
        assert_eq!((passed.gusts, passed.drift), (before.gusts, before.drift));
    }
}
