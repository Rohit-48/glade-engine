//! Draws egui: the game's own interface, and the panel for tuning values while it runs.

use std::ops::RangeInclusive;

use egui::ViewportId;
use winit::{event::WindowEvent, window::Window};

use super::{gpu::Gpu, timing::Times};
use crate::{
    color::Color,
    style::{RampStop, Style},
};

/// Boards and menus may be this high, in egui's units. In a window that is less high, everything is drawn
/// smaller.
const FULL_HEIGHT: f32 = 620.0;
/// Below this nobody could read it.
const SMALLEST: f32 = 0.5;

/// How much smaller than usual the interface is for a window of this height, in egui's units.
pub fn zoom(height: f32) -> f32 {
    (height / FULL_HEIGHT).clamp(SMALLEST, 1.0)
}

/// Draws what egui has laid out.
pub struct Painter {
    pub context: egui::Context,
    renderer: egui_wgpu::Renderer,
}

impl Painter {
    pub fn new(gpu: &Gpu, output_format: wgpu::TextureFormat) -> Self {
        Self {
            context: egui::Context::default(),
            renderer: egui_wgpu::Renderer::new(&gpu.device, output_format, Default::default()),
        }
    }

    /// Draws over `target`.
    pub fn paint(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        size: (u32, u32),
        mut output: egui::FullOutput,
    ) {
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

/// The user interface in a window.
pub struct Ui {
    painter: Painter,
    state: egui_winit::State,
    /// The mouse, in egui's units.
    pointer: egui::Pos2,
}

impl Ui {
    pub fn new(gpu: &Gpu, window: &Window, output_format: wgpu::TextureFormat) -> Self {
        let painter = Painter::new(gpu, output_format);
        let state = egui_winit::State::new(
            painter.context.clone(),
            ViewportId::ROOT,
            window,
            None,
            None,
            Some(gpu.device.limits().max_texture_dimension_2d as usize),
        );
        Self {
            painter,
            state,
            pointer: egui::Pos2::ZERO,
        }
    }

    /// Returns true if the panel or a menu used the event, so the game should ignore it.
    pub fn on_event(&mut self, window: &Window, event: &WindowEvent) -> bool {
        let used = self.state.on_window_event(window, event).consumed;
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                let scale = egui_winit::pixels_per_point(&self.painter.context, window);
                self.pointer = egui::pos2(position.x as f32, position.y as f32) / scale;
                used
            }
            // egui only knows where the mouse was in the last picture. After a quick move, the click
            // would go to the world behind a panel.
            WindowEvent::MouseInput { .. } => {
                let layer = self.painter.context.layer_id_at(self.pointer);
                // The background is as large as the window.
                used || layer.is_some_and(|layer| layer.order != egui::Order::Background)
            }
            _ => used,
        }
    }

    /// Whether the mouse is on a panel, menu or button.
    pub fn has_pointer(&self) -> bool {
        self.painter.context.egui_wants_pointer_input()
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
        let height = size.1 as f32 / window.scale_factor() as f32;
        let zoom = zoom(height);
        let context = &self.painter.context;
        // Setting it like this changes this picture too, and not only the next one.
        context.options_mut(|options| options.zoom_factor = zoom);
        let input = self.state.take_egui_input(window);
        let mut output = self.painter.context.run_ui(input, contents);
        let platform = std::mem::take(&mut output.platform_output);
        self.state.handle_platform_output(window, platform);
        self.painter.paint(gpu, encoder, target, size, output);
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
    let hours = style.hours();
    if !hours.is_empty() {
        let mut chosen = style.chosen();
        ui.horizontal_wrapped(|ui| {
            ui.set_max_width(260.0);
            ui.selectable_value(&mut chosen, None, "Clock");
            for (index, hour) in hours.into_iter().enumerate() {
                let minutes = hour.fract() * 60.0;
                let name = format!("{}:{minutes:02.0}", hour.floor());
                ui.selectable_value(&mut chosen, Some(index), name);
            }
        });
        style.choose(chosen);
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

    pub(crate) fn note(&mut self, words: &str) {
        self.ui.weak(words);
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
