//! The egui panel for tuning values while the program runs.

use std::ops::RangeInclusive;

use egui::ViewportId;
use winit::{event::WindowEvent, window::Window};

use super::{
    gpu::Gpu,
    timing::{PASSES, Times},
};
use crate::{
    color::Color,
    menu::{Choice, Menu},
    style::{RampStop, Style},
};

pub struct Ui {
    pub visible: bool,
    context: egui::Context,
    state: egui_winit::State,
    renderer: egui_wgpu::Renderer,
}

/// What the user asked for in the panel or the menu.
#[derive(Debug, Default, Clone, Copy)]
pub struct Actions {
    pub save_style: bool,
    pub choice: Option<Choice>,
}

/// What appears on top of the picture.
pub struct Overlay<'a> {
    pub style: &'a mut Style,
    pub menu: &'a mut Menu,
    /// What a key would do right now. Shows even while the panel is hidden.
    pub hint: Option<&'a str>,
    pub times: Option<Times>,
}

impl Ui {
    pub fn new(gpu: &Gpu, window: &Window, output_format: wgpu::TextureFormat) -> Self {
        let context = egui::Context::default();
        let state = egui_winit::State::new(
            context.clone(),
            ViewportId::ROOT,
            window,
            None,
            None,
            Some(gpu.device.limits().max_texture_dimension_2d as usize),
        );
        Self {
            visible: false,
            context,
            state,
            renderer: egui_wgpu::Renderer::new(&gpu.device, output_format, Default::default()),
        }
    }

    /// Returns true if the panel or the menu used the event, so the game should ignore it.
    pub fn on_event(&mut self, window: &Window, event: &WindowEvent) -> bool {
        self.state.on_window_event(window, event).consumed
    }

    /// Runs the panel and the menu and draws them over `target`.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        window: &Window,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        size: (u32, u32),
        overlay: Overlay,
    ) -> Actions {
        let mut actions = Actions::default();
        let visible = self.visible;
        let input = self.state.take_egui_input(window);
        let mut output = self.context.run_ui(input, |ui| {
            if visible {
                show_window(ui.ctx(), overlay.style, overlay.times, &mut actions);
            }
            if overlay.menu.open {
                actions.choice = overlay.menu.show(ui.ctx()).or(actions.choice);
            } else if let Some(hint) = overlay.hint {
                show_hint(ui.ctx(), hint);
            }
        });
        self.state
            .handle_platform_output(window, output.platform_output);

        let triangles = self
            .context
            .tessellate(output.shapes, output.pixels_per_point);
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: size.into(),
            pixels_per_point: output.pixels_per_point,
        };
        // egui panics if any texture change is left unhandled, so both lists are drained.
        for (id, deltas) in output.textures_delta.set.drain() {
            for delta in &deltas {
                self.renderer
                    .update_texture(&gpu.device, &gpu.queue, id, delta);
            }
        }
        let extra =
            self.renderer
                .update_buffers(&gpu.device, &gpu.queue, encoder, &triangles, &screen);
        // Only custom paint callbacks produce extra work, and we have none.
        debug_assert!(extra.is_empty());

        let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ui"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        self.renderer
            .render(&mut pass.forget_lifetime(), &triangles, &screen);
        for id in output.textures_delta.free.drain() {
            self.renderer.free_texture(&id);
        }
        actions
    }
}

fn show_window(
    context: &egui::Context,
    style: &mut Style,
    times: Option<Times>,
    actions: &mut Actions,
) {
    egui::Window::new("Glade")
        .default_pos((12.0, 12.0))
        .resizable(false)
        .show(context, |ui| panel(ui, style, times, actions));
}

/// One line at the bottom of the screen that says which key does something here.
fn show_hint(context: &egui::Context, hint: &str) {
    egui::Area::new(egui::Id::unique("hint"))
        .anchor(egui::Align2::CENTER_BOTTOM, (0.0, -36.0))
        .interactable(false)
        .show(context, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.add(egui::Label::new(egui::RichText::new(hint).size(18.0)).extend());
            });
        });
}

fn panel(ui: &mut egui::Ui, style: &mut Style, times: Option<Times>, actions: &mut Actions) {
    // Stays in reach however far the sections below are scrolled.
    ui.horizontal(|ui| {
        // egui may build the panel twice in one frame, so a click must not be overwritten.
        actions.save_style |= ui.button("Save style").clicked();
        ui.weak("F1 hides this panel, F2 flies");
    });
    ui.separator();
    if let Some(times) = times {
        ui.collapsing(format!("GPU {:.2} ms", times.total), |ui| {
            egui::Grid::new("times").show(ui, |ui| {
                for (name, ms) in PASSES.iter().zip(times.passes) {
                    ui.label(*name);
                    ui.monospace(format!("{ms:5.2}"));
                    ui.end_row();
                }
            });
            ui.weak("A GPU with little to do slows down,\nso --timings shows lower numbers.");
        });
        ui.separator();
    }
    egui::ScrollArea::vertical().show(ui, |ui| sections(ui, style));
}

fn sections(ui: &mut egui::Ui, style: &mut Style) {
    section(ui, "Ramp", |ui| ramp(ui, &mut style.ramp));
    section(ui, "Sun", |ui| {
        let sun = &mut style.sun;
        slider(ui, "Direction", &mut sun.azimuth, 0.0..=360.0);
        slider(ui, "Height", &mut sun.elevation, 5.0..=89.0);
        slider(ui, "Strength", &mut sun.strength, 0.0..=1.0);
        slider(ui, "Edge softness", &mut sun.softness, 0.0..=1.0);
        slider(ui, "Shadow blur", &mut sun.shadow_blur, 0.0..=0.5);
        slider(ui, "Fill light", &mut style.fill, 0.0..=1.0);
    });
    section(ui, "Light pool", |ui| {
        let pool = &mut style.pool;
        slider(ui, "Strength", &mut pool.strength, 0.0..=1.0);
        slider(ui, "Glow", &mut pool.glow, 0.0..=10.0);
        slider(ui, "Rim fade", &mut pool.edge, 0.0..=1.0);
    });
    section(ui, "Fog", |ui| {
        let fog = &mut style.fog;
        color(ui, "Fog colour", &mut fog.color);
        color(ui, "Background", &mut style.background);
        slider(ui, "Density", &mut fog.density, 0.0..=0.3);
        slider(ui, "Height falloff", &mut fog.falloff, 0.0..=1.0);
    });
    section(ui, "Grass", |ui| {
        let grass = &mut style.grass;
        color(ui, "Root", &mut grass.root);
        color(ui, "Tip", &mut grass.tip);
        color(ui, "Tall blades", &mut grass.pale);
        slider(ui, "Dark roots", &mut grass.gradient, 0.2..=4.0);
        slider(ui, "Amount", &mut grass.amount, 0.0..=1.0);
        slider(ui, "Height", &mut grass.height, 0.1..=2.0);
        slider(ui, "Width", &mut grass.width, 0.01..=0.3);
        slider(ui, "Bend", &mut grass.bend, 0.0..=2.0);
        slider(ui, "Makes room", &mut grass.push, 0.0..=3.0);
        slider(ui, "Room size", &mut grass.push_radius, 0.1..=4.0);
        slider(ui, "Thins from", &mut grass.fade_start, 0.0..=60.0);
        slider(ui, "Gone at", &mut grass.fade_end, 1.0..=80.0);
        slider(ui, "Full detail to", &mut grass.detail_distance, 0.0..=60.0);
    });
    section(ui, "Moss", |ui| {
        let moss = &mut style.moss;
        color(ui, "Root", &mut moss.root);
        color(ui, "Tip", &mut moss.tip);
        slider(ui, "Coverage", &mut moss.coverage, 0.0..=1.0);
        slider(ui, "Edge softness", &mut moss.softness, 0.0..=0.5);
        slider(ui, "Height", &mut moss.height, 0.0..=0.4);
    });
    section(ui, "Flowers and leaves", |ui| {
        let foliage = &mut style.foliage;
        slider(ui, "Dark parts", &mut foliage.shade, 0.0..=1.0);
        slider(ui, "Sway", &mut foliage.sway, 0.0..=2.0);
        slider(ui, "Light through", &mut foliage.through, 0.0..=1.0);
        color(ui, "Tint of that light", &mut foliage.through_color);
    });
    section(ui, "Lantern", |ui| {
        let glass = &mut style.glass;
        color(ui, "Glass edge", &mut glass.edge);
        slider(ui, "Edge strength", &mut glass.strength, 0.0..=3.0);
        slider(ui, "Edge thinness", &mut glass.power, 0.5..=8.0);
        slider(ui, "Refraction", &mut glass.refraction, 0.0..=1.0);
        slider(ui, "Highlight", &mut glass.highlight, 0.0..=2.0);
        let liquid = &mut style.liquid;
        slider(ui, "Liquid density", &mut liquid.density, 0.0..=4.0);
        slider(ui, "Light inside", &mut liquid.scatter, 0.0..=2.0);
        slider(ui, "Liquid line", &mut liquid.line, 0.0..=2.0);
        slider(ui, "Ripples", &mut liquid.ripple, 0.0..=0.1);
        slider(ui, "Slosh speed", &mut liquid.slosh_speed, 0.2..=4.0);
        slider(ui, "Slosh fade", &mut liquid.slosh_fade, 0.0..=1.0);
        slider(ui, "Markings asleep", &mut style.glow.asleep, 0.0..=10.0);
        slider(ui, "Markings awake", &mut style.glow.awake, 0.0..=10.0);
    });
    section(ui, "Wind", |ui| {
        let wind = &mut style.wind;
        slider(ui, "Direction", &mut wind.direction, 0.0..=360.0);
        slider(ui, "Strength", &mut wind.strength, 0.0..=1.5);
        slider(ui, "Speed", &mut wind.speed, 0.0..=8.0);
        slider(ui, "Gust size", &mut wind.gust_size, 1.0..=20.0);
    });
    section(ui, "Depth of field", |ui| {
        let focus = &mut style.focus;
        slider(ui, "Blur", &mut focus.blur, 0.0..=0.05);
        slider(ui, "Largest blur", &mut focus.limit, 0.0..=0.05);
        slider(ui, "Sharp zone", &mut focus.range, 0.0..=0.5);
        slider(ui, "Focus speed", &mut focus.speed, 0.5..=10.0);
    });
    section(ui, "Bloom", |ui| {
        slider(ui, "Strength", &mut style.bloom.strength, 0.0..=0.5);
        slider(ui, "Spread", &mut style.bloom.spread, 0.0..=1.0);
    });
    section(ui, "Sound", |ui| {
        let sound = &mut style.sound;
        slider(ui, "Music", &mut sound.music, -60.0..=6.0);
        slider(ui, "Ambience", &mut sound.ambience, -60.0..=6.0);
        slider(ui, "Steps", &mut sound.steps, -60.0..=6.0);
        slider(ui, "Lantern", &mut sound.lantern, -60.0..=6.0);
        slider(ui, "Natural distance", &mut sound.distance, 1.0..=30.0);
    });
    section(ui, "Colour grade", |ui| {
        let grade = &mut style.grade;
        slider(ui, "Exposure", &mut grade.exposure, 0.0..=3.0);
        slider(ui, "Contrast", &mut grade.contrast, 0.5..=2.0);
        slider(ui, "Saturation", &mut grade.saturation, 0.0..=2.0);
        color(ui, "Shadow hue", &mut grade.shadows);
        color(ui, "Highlight hue", &mut grade.highlights);
        slider(ui, "Compress from", &mut grade.shoulder, 0.0..=1.0);
        slider(ui, "Vignette", &mut style.vignette.strength, 0.0..=1.0);
        slider(ui, "Vignette start", &mut style.vignette.size, 0.0..=1.0);
    });
}

fn section(ui: &mut egui::Ui, title: &str, contents: impl FnOnce(&mut egui::Ui)) {
    egui::CollapsingHeader::new(title)
        // Tests open every section, because a closed one builds none of its sliders.
        .open(cfg!(test).then_some(true))
        .show(ui, contents);
}

fn slider(ui: &mut egui::Ui, label: &str, value: &mut f32, range: RangeInclusive<f32>) {
    // By default egui also clamps values nobody touched, so opening the panel could change the look.
    let slider = egui::Slider::new(value, range).clamping(egui::SliderClamping::Edits);
    ui.add(slider.text(label));
}

fn color(ui: &mut egui::Ui, label: &str, color: &mut Color) {
    ui.horizontal(|ui| {
        color_button(ui, color);
        ui.label(label);
    });
}

fn color_button(ui: &mut egui::Ui, color: &mut Color) {
    // egui's colour button works in linear light, like our colours. It rounds the value slightly
    // even when nobody touched it, so only take over real edits.
    let mut edited = color.0;
    if ui.color_edit_button_rgb(&mut edited).changed() {
        color.0 = edited;
    }
}

/// Colour stops from shadow (0) to full light (1).
fn ramp(ui: &mut egui::Ui, stops: &mut Vec<RampStop>) {
    let mut remove = None;
    let removable = stops.len() > 1;
    for (index, stop) in stops.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            color_button(ui, &mut stop.color);
            slider(ui, "", &mut stop.at, 0.0..=1.0);
            if ui
                .add_enabled(removable, egui::Button::new("Remove"))
                .clicked()
            {
                remove = Some(index);
            }
        });
    }
    if let Some(index) = remove {
        stops.remove(index);
    }
    if ui.button("Add colour").clicked()
        && let Some(last) = stops.last().copied()
    {
        stops.push(last);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asset_path;

    /// Runs one frame of the panel with the given input.
    fn frame(context: &egui::Context, events: Vec<egui::Event>) -> (Actions, egui::FullOutput) {
        let mut style = Style::load(&asset_path("style.ron")).unwrap();
        let mut actions = Actions::default();
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let mut output = context.run_ui(input, |ui| {
            show_window(ui.ctx(), &mut style, None, &mut actions)
        });
        output.textures_delta.clear();
        (actions, output)
    }

    #[test]
    fn showing_the_panel_changes_nothing() {
        let context = egui::Context::default();
        let mut style = Style::load(&asset_path("style.ron")).unwrap();
        // Beyond the slider, but allowed in the file.
        style.pool.glow = 1000.0;
        let before = style.clone();
        for _ in 0..2 {
            let mut output = context.run_ui(Default::default(), |ui| {
                show_window(ui.ctx(), &mut style, None, &mut Actions::default());
            });
            output.textures_delta.clear();
        }
        assert_eq!(style, before);
    }

    /// Where a piece of text was drawn.
    fn find_text(output: &egui::FullOutput, wanted: &str) -> Option<egui::Pos2> {
        output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) if text.galley.text() == wanted => {
                    Some(text.visual_bounding_rect().center())
                }
                _ => None,
            })
    }

    #[test]
    fn save_button_reports_a_click() {
        let context = egui::Context::default();
        // A new egui window spends its first frame measuring itself.
        frame(&context, vec![]);
        let (actions, output) = frame(&context, vec![]);
        assert!(!actions.save_style);
        let pos = find_text(&output, "Save style").expect("button is visible");

        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(&context, vec![egui::Event::PointerMoved(pos), button(true)]);
        assert!(frame(&context, vec![button(false)]).0.save_style);
    }
}
