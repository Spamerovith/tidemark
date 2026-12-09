//! Desktop runner (winit) for development: mouse acts as a finger, the
//! wheel zooms, Escape is "back".

use std::sync::Arc;

use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

use crate::platform;
use crate::shell::{Shell, TouchPhase};

const MOUSE_ID: u64 = u64::MAX;

#[derive(Default)]
struct Desktop {
    shell: Shell,
    window: Option<Arc<Window>>,
    mouse: [f32; 2],
    mouse_down: bool,
}

impl Desktop {
    fn metrics(&self) -> ((u32, u32), f32) {
        let w = self.window.as_ref().unwrap();
        let s = w.inner_size();
        ((s.width, s.height), w.scale_factor() as f32)
    }

    fn request(&self) {
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }
}

impl ApplicationHandler for Desktop {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_none() {
            let attrs = Window::default_attributes()
                .with_title("Tidemark")
                .with_inner_size(winit::dpi::LogicalSize::new(390.0, 844.0));
            match el.create_window(attrs) {
                Ok(w) => self.window = Some(Arc::new(w)),
                Err(e) => {
                    log::error!("window: {e}");
                    el.exit();
                    return;
                }
            }
        }
        let (size, dpr) = self.metrics();
        let window = self.window.clone().unwrap();
        let display = el.owned_display_handle();
        let res = self.shell.attach(
            size,
            dpr,
            &|| Some(Box::new(display.clone())),
            &|inst: &wgpu::Instance| {
                inst.create_surface(window.clone())
                    .map_err(|e| e.to_string())
            },
        );
        if let Err(e) = res {
            log::error!("{e}");
            el.exit();
            return;
        }
        self.shell.set_metrics(size, dpr, platform::insets_px());
        self.request();
    }

    fn suspended(&mut self, _el: &ActiveEventLoop) {
        self.shell.autosave();
        self.shell.detach();
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                self.shell.autosave();
                el.exit();
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                let (size, dpr) = self.metrics();
                self.shell.set_metrics(size, dpr, platform::insets_px());
            }
            WindowEvent::RedrawRequested => {
                if self.shell.redraw() {
                    self.request();
                }
                return;
            }
            WindowEvent::Touch(t) => {
                let phase = match t.phase {
                    winit::event::TouchPhase::Started => TouchPhase::Down,
                    winit::event::TouchPhase::Moved => TouchPhase::Move,
                    winit::event::TouchPhase::Ended => TouchPhase::Up,
                    winit::event::TouchPhase::Cancelled => TouchPhase::Cancel,
                };
                self.shell
                    .touch(t.id, phase, [t.location.x as f32, t.location.y as f32]);
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.mouse = [position.x as f32, position.y as f32];
                if !self.mouse_down {
                    return;
                }
                self.shell.touch(MOUSE_ID, TouchPhase::Move, self.mouse);
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                self.mouse_down = state == ElementState::Pressed;
                let phase = if self.mouse_down {
                    TouchPhase::Down
                } else {
                    TouchPhase::Up
                };
                self.shell.touch(MOUSE_ID, phase, self.mouse);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 60.0,
                };
                self.shell.wheel(self.mouse, dy);
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                if matches!(
                    event.logical_key,
                    Key::Named(NamedKey::Escape) | Key::Named(NamedKey::BrowserBack)
                ) && !self.shell.back()
                {
                    self.shell.autosave();
                    el.exit();
                }
            }
            WindowEvent::Focused(false) => {
                self.shell.touch(MOUSE_ID, TouchPhase::Cancel, self.mouse);
                self.mouse_down = false;
                self.shell.autosave();
            }
            _ => return,
        }
        self.request();
    }
}

pub fn run() {
    let event_loop = EventLoop::new().expect("event loop");
    event_loop.set_control_flow(winit::event_loop::ControlFlow::Wait);
    let mut d = Desktop::default();
    event_loop.run_app(&mut d).expect("run");
}
