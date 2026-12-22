//! The egui panel for tuning values while the program runs.

use egui::ViewportId;
use winit::{event::WindowEvent, window::Window};

use super::gpu::Gpu;
use crate::style::Style;

pub struct Ui {
    pub visible: bool,
    context: egui::Context,
    state: egui_winit::State,
    renderer: egui_wgpu::Renderer,
}

/// What the user asked for in the panel.
#[derive(Debug, Default, Clone, Copy)]
pub struct Actions {
    pub save_style: bool,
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
            visible: true,
            context,
            state,
            renderer: egui_wgpu::Renderer::new(&gpu.device, output_format, Default::default()),
        }
    }

    /// Returns true if the panel used the event, so the game should ignore it.
    pub fn on_event(&mut self, window: &Window, event: &WindowEvent) -> bool {
        self.visible && self.state.on_window_event(window, event).consumed
    }

    /// Runs the panel and draws it over `target`.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        window: &Window,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        size: (u32, u32),
        style: &mut Style,
    ) -> Actions {
        let mut actions = Actions::default();
        if !self.visible {
            return actions;
        }
        let input = self.state.take_egui_input(window);
        let mut output = self
            .context
            .run_ui(input, |ui| show_window(ui.ctx(), style, &mut actions));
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

fn show_window(context: &egui::Context, style: &mut Style, actions: &mut Actions) {
    egui::Window::new("Glade")
        .default_pos((12.0, 12.0))
        .resizable(false)
        .show(context, |ui| panel(ui, style, actions));
}

fn panel(ui: &mut egui::Ui, style: &mut Style, actions: &mut Actions) {
    ui.horizontal(|ui| {
        // egui's colour button works in linear light, like our colours.
        ui.color_edit_button_rgb(&mut style.background.0);
        ui.label("Background");
    });
    ui.separator();
    // egui may build the panel twice in one frame, so a click must not be overwritten.
    actions.save_style |= ui.button("Save style").clicked();
    ui.weak("F1 hides this panel");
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
        let mut output =
            context.run_ui(input, |ui| show_window(ui.ctx(), &mut style, &mut actions));
        output.textures_delta.clear();
        (actions, output)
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
