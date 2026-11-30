use std::{collections::VecDeque, sync::Arc, time::Instant};

use winit::{
    application::ApplicationHandler,
    dpi::{PhysicalSize, Size},
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoop},
    window::{Window, WindowId},
};

use crate::{gui, renderer};

/// Everything that can only exist once a window has been created.
struct State {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    surface_config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: renderer::Renderer,
    gui: gui::Gui,
}

impl State {
    fn new(window: Arc<Window>) -> Self {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::PRIMARY,
            ..wgpu::InstanceDescriptor::new_with_display_handle(Box::new(window.clone()))
        });
        // Passing an Arc<Window> gives the surface a 'static lifetime, no unsafe needed
        let surface = instance.create_surface(window.clone()).unwrap();

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::default(),
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .unwrap();

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: None,
            required_features: wgpu::Features::default(),
            required_limits: wgpu::Limits::default(),
            ..Default::default()
        }))
        .unwrap();

        let size = window.inner_size();
        let surface_caps = surface.get_capabilities(&adapter);
        let texture_format = surface_caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(surface_caps.formats[0]);

        let surface_config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: texture_format,
            color_space: Default::default(),
            width: size.width,
            height: size.height,
            present_mode: surface_caps.present_modes[0],
            alpha_mode: surface_caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &surface_config);

        let renderer = renderer::Renderer::new(&device, &surface_config);
        let gui = gui::Gui::new(&window, &device, texture_format);

        Self {
            window,
            surface,
            surface_config,
            device,
            queue,
            renderer,
            gui,
        }
    }

    fn resize(&mut self, size: PhysicalSize<u32>) {
        if size.width == 0 || size.height == 0 {
            return;
        }
        self.surface_config.width = size.width;
        self.surface_config.height = size.height;
        self.surface.configure(&self.device, &self.surface_config);
    }

    fn render(&mut self, elapsed_time: f32, fps: f32) {
        let output_frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            // Minimized / hidden window or timeout, skip this frame
            wgpu::CurrentSurfaceTexture::Occluded | wgpu::CurrentSurfaceTexture::Timeout => return,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(&self.device, &self.surface_config);
                return;
            }
            other => {
                eprintln!("Dropped frame: {other:?}");
                return;
            }
        };
        let output_view = output_frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        self.renderer
            .render(&self.device, &self.queue, &output_view, elapsed_time);
        self.gui.render(
            &self.window,
            &output_view,
            &self.device,
            &self.queue,
            [self.surface_config.width, self.surface_config.height],
            fps,
        );
        self.window.pre_present_notify();
        self.queue.present(output_frame);
    }
}

pub struct App {
    state: Option<State>,
    rolling_frame_times: VecDeque<f32>,
    earlier: Instant,
    elapsed_time: f32,
}

impl App {
    fn new() -> Self {
        Self {
            state: None,
            rolling_frame_times: VecDeque::from([0.0; 60]),
            earlier: Instant::now(),
            elapsed_time: 0.0,
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.is_some() {
            return;
        }
        let attributes = Window::default_attributes()
            .with_decorations(true)
            .with_resizable(false)
            .with_transparent(false)
            .with_title("winit-wgpu-egui")
            .with_inner_size(Size::Physical(PhysicalSize {
                width: 1600,
                height: 1200,
            }));
        let window = Arc::new(event_loop.create_window(attributes).unwrap());
        self.state = Some(State::new(window));
        self.earlier = Instant::now();
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        let Some(state) = self.state.as_mut() else {
            return;
        };
        if state.window.id() != window_id {
            return;
        }

        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                state.resize(size);
                state
                    .gui
                    .handle_event(&state.window, &WindowEvent::Resized(size));
            }
            WindowEvent::RedrawRequested => {
                let frame_time = self.earlier.elapsed().as_secs_f32();
                self.earlier = Instant::now();
                self.elapsed_time += frame_time;
                self.rolling_frame_times.pop_front();
                self.rolling_frame_times.push_back(frame_time);
                let fps = calculate_fps(&self.rolling_frame_times);

                state.render(self.elapsed_time, fps);
                state.window.request_redraw();
            }
            event => state.gui.handle_event(&state.window, &event),
        }
    }
}

pub fn run() {
    let event_loop = EventLoop::new().unwrap();
    let mut app = App::new();
    event_loop.run_app(&mut app).unwrap();
}

pub fn calculate_fps(times: &VecDeque<f32>) -> f32 {
    let sum: f32 = times.iter().sum();
    let average_time = sum / times.len() as f32;
    1.0 / average_time
}
