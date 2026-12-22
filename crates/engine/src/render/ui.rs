//! Draws egui: the game's own interface, and the panel for tuning values while it runs.

use std::ops::RangeInclusive;

use egui::ViewportId;
use winit::{event::WindowEvent, window::Window};

use super::{gpu::Gpu, timing::Times};
use crate::{
    color::Color,
    style::{RampStop, Style},
};

pub struct Ui {
    context: egui::Context,
    state: egui_winit::State,
    renderer: egui_wgpu::Renderer,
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
            context,
            state,
            renderer: egui_wgpu::Renderer::new(&gpu.device, output_format, Default::default()),
        }
    }

    /// Returns true if the panel or a menu used the event, so the game should ignore it.
    pub fn on_event(&mut self, window: &Window, event: &WindowEvent) -> bool {
        self.state.on_window_event(window, event).consumed
    }

    /// Runs `contents` and draws the result over `target`.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        window: &Window,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        size: (u32, u32),
        contents: impl FnMut(&mut egui::Ui),
    ) {
        let input = self.state.take_egui_input(window);
        let mut output = self.context.run_ui(input, contents);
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
    }
}

/// The F1 panel. Returns true if the style should be saved.
pub fn show_panel(
    context: &egui::Context,
    title: &str,
    style: &mut Style,
    times: Option<&Times>,
) -> bool {
    let mut save = false;
    egui::Window::new(title)
        .default_pos((12.0, 12.0))
        .resizable(false)
        .show(context, |ui| save = panel(ui, style, times));
    save
}

fn panel(ui: &mut egui::Ui, style: &mut Style, times: Option<&Times>) -> bool {
    // Stays in reach however far the sections below are scrolled.
    let save = ui.horizontal(|ui| {
        let button = ui.button("Save style");
        ui.weak("F1 hides this panel, F2 flies");
        button.clicked()
    });
    ui.separator();
    if let Some(times) = times {
        ui.collapsing(format!("GPU {:.2} ms", times.total), |ui| {
            egui::Grid::new("times").show(ui, |ui| {
                for (name, ms) in &times.passes {
                    ui.label(*name);
                    ui.monospace(format!("{ms:5.2}"));
                    ui.end_row();
                }
            });
            ui.weak("A GPU with little to do slows down,\nso --timings shows lower numbers.");
        });
        ui.separator();
    }
    egui::ScrollArea::vertical().show(ui, |ui| style.sliders(&mut Panel { ui }));
    save.inner
}

/// Where a style section puts its controls.
pub struct Panel<'a> {
    ui: &'a mut egui::Ui,
}

impl Panel<'_> {
    pub(crate) fn section(&mut self, title: &str, contents: impl FnOnce(&mut Panel)) {
        egui::CollapsingHeader::new(title)
            // Tests open every section, because a closed one builds none of its sliders.
            .open(cfg!(test).then_some(true))
            .show(self.ui, |ui| contents(&mut Panel { ui }));
    }

    pub fn slider(&mut self, label: &str, value: &mut f32, range: RangeInclusive<f32>) {
        slider(self.ui, label, value, range);
    }

    pub fn color(&mut self, label: &str, color: &mut Color) {
        self.ui.horizontal(|ui| {
            color_button(ui, color);
            ui.label(label);
        });
    }

    /// Colour stops from shadow (0) to full light (1).
    pub fn ramp(&mut self, stops: &mut Vec<RampStop>) {
        ramp(self.ui, stops);
    }
}

fn slider(ui: &mut egui::Ui, label: &str, value: &mut f32, range: RangeInclusive<f32>) {
    // By default egui also clamps values nobody touched, so opening the panel could change the look.
    let slider = egui::Slider::new(value, range).clamping(egui::SliderClamping::Edits);
    ui.add(slider.text(label));
}

fn color_button(ui: &mut egui::Ui, color: &mut Color) {
    // egui's colour button works in linear light, like our colours. It rounds the value slightly
    // even when nobody touched it, so only take over real edits.
    let mut edited = color.0;
    if ui.color_edit_button_rgb(&mut edited).changed() {
        color.0 = edited;
    }
}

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
    use crate::{App, plugins::*, style::Light};

    /// The sections of every plugin.
    fn full_style() -> Style {
        let mut app = App::new("test").plugins((DefaultPlugins, Grass, Foliage, Glass));
        app.set_up().unwrap().style
    }

    /// Runs one frame of the panel with the given input.
    fn frame(
        context: &egui::Context,
        style: &mut Style,
        events: Vec<egui::Event>,
    ) -> (bool, egui::FullOutput) {
        let mut save = false;
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let mut output = context.run_ui(input, |ui| {
            save |= show_panel(ui.ctx(), "test", style, None);
        });
        output.textures_delta.clear();
        (save, output)
    }

    #[test]
    fn showing_the_panel_changes_nothing() {
        let context = egui::Context::default();
        let mut style = full_style();
        // Beyond the slider, but allowed in the file.
        style.get_mut::<Light>().pool.glow = 1000.0;
        let before = style.to_text().unwrap();
        for _ in 0..2 {
            frame(&context, &mut style, vec![]);
        }
        assert_eq!(style.to_text().unwrap(), before);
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
        let mut style = full_style();
        let mut frame = |events| frame(&context, &mut style, events);
        // A new egui window spends its first frame measuring itself.
        frame(vec![]);
        let (save, output) = frame(vec![]);
        assert!(!save);
        let pos = find_text(&output, "Save style").expect("button is visible");

        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(vec![egui::Event::PointerMoved(pos), button(true)]);
        assert!(frame(vec![button(false)]).0);
    }
}
