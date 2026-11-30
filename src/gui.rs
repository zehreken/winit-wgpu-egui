use egui::{Color32, RichText, Ui, ViewportId};
use egui_wgpu::wgpu::TextureFormat;
use egui_wgpu::{Renderer, RendererOptions, ScreenDescriptor};
use egui_winit::{State, egui};
use wgpu::{Device, Queue};
use winit::window::Window;

struct Test {
    is_window_open: bool,
}

impl Test {
    fn new() -> Self {
        Self {
            is_window_open: true,
        }
    }

    fn draw(&mut self, ui: &mut Ui, fps: f32) {
        egui::Panel::top("menubar_container").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.label(RichText::new(format!("FPS: {0:.2}", fps)).color(Color32::RED));
                ui.menu_button("File", |ui| {
                    if ui.button("About...").clicked() {
                        self.is_window_open = true;
                        ui.close();
                    }
                });
            });
        });

        egui::Window::new("Hello, winit-wgpu-egui")
            .open(&mut self.is_window_open)
            .show(ui.ctx(), |ui| {
                ui.label(
                    "This is the most basic example of how to use winit, wgpu and egui together.",
                );
                ui.label("Mandatory heart: ♥");

                ui.separator();

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x /= 2.0;
                    ui.label("Learn more about wgpu at");
                    ui.hyperlink("https://docs.rs/wgpu");
                });
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x /= 2.0;
                    ui.label("Learn more about winit at");
                    ui.hyperlink("https://docs.rs/winit");
                });
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x /= 2.0;
                    ui.label("Learn more about egui at");
                    ui.hyperlink("https://docs.rs/egui");
                });
            });
    }
}

pub struct Gui {
    ctx: egui::Context,
    state: State,
    renderer: Renderer,
    view: Test,
}

impl Gui {
    pub fn new(window: &Window, device: &Device, texture_format: TextureFormat) -> Self {
        let max_texture_size = device.limits().max_texture_dimension_2d as usize;

        let ctx = egui::Context::default();
        let state = State::new(
            ctx.clone(),
            ViewportId::ROOT,
            window,
            Some(window.scale_factor() as f32),
            window.theme(),
            Some(max_texture_size),
        );
        let renderer = Renderer::new(device, texture_format, RendererOptions::default());

        Self {
            ctx,
            state,
            renderer,
            view: Test::new(),
        }
    }

    pub fn handle_event(&mut self, window: &Window, event: &winit::event::WindowEvent) {
        let _ = self.state.on_window_event(window, event);
    }

    pub fn render(
        &mut self,
        window: &Window,
        render_target: &wgpu::TextureView,
        device: &Device,
        queue: &Queue,
        size_in_pixels: [u32; 2],
        fps: f32,
    ) {
        let raw_input = self.state.take_egui_input(window);
        let mut output = self.ctx.run_ui(raw_input, |ui| {
            self.view.draw(ui, fps);
        });

        self.state
            .handle_platform_output(window, output.platform_output);
        let paint_jobs = self.ctx.tessellate(output.shapes, output.pixels_per_point);
        let screen_descriptor = ScreenDescriptor {
            size_in_pixels,
            pixels_per_point: output.pixels_per_point,
        };

        // Upload all resources to the GPU.
        // Deltas must be drained: egui asserts on drop that every delta was handled.
        for (id, image_deltas) in output.textures_delta.set.drain() {
            for image_delta in &image_deltas {
                self.renderer.update_texture(device, queue, id, image_delta);
            }
        }
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("gui encoder"),
        });
        let user_cmd_bufs = self.renderer.update_buffers(
            device,
            queue,
            &mut encoder,
            &paint_jobs,
            &screen_descriptor,
        );

        // Render egui with WGPU
        {
            let mut rpass = encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("egui"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: render_target,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                })
                // egui-wgpu requires a RenderPass<'static>
                .forget_lifetime();

            self.renderer
                .render(&mut rpass, &paint_jobs, &screen_descriptor);
        }
        queue.submit(user_cmd_bufs.into_iter().chain(Some(encoder.finish())));

        // Cleanup
        for id in output.textures_delta.free.drain() {
            self.renderer.free_texture(&id);
        }
    }
}
