//! Android runner on android-activity (NativeActivity).
//!
//! winit 0.30 ignores `onDestroy` on Android, so the activity hangs forever
//! whenever the system recreates it (theme/wallpaper colour changes, overlay
//! updates — changes that cannot be declared in `configChanges`). This loop
//! handles the full lifecycle itself and returns from `android_main` on
//! `Destroy`, which lets the activity finish cleanly.

use std::ptr::NonNull;
use std::sync::Mutex;
use std::time::Duration;

use android_activity::input::{InputEvent, KeyAction, Keycode, MotionAction};
use android_activity::{AndroidApp, InputStatus, MainEvent, PollEvent};
use raw_window_handle::{
    AndroidDisplayHandle, AndroidNdkWindowHandle, DisplayHandle, HandleError, HasDisplayHandle,
    RawDisplayHandle, RawWindowHandle,
};

use crate::platform;
use crate::shell::{Shell, TouchPhase};

#[derive(Debug)]
struct AndroidDisplay;

impl HasDisplayHandle for AndroidDisplay {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        // SAFETY: the Android display handle carries no pointers.
        Ok(unsafe {
            DisplayHandle::borrow_raw(RawDisplayHandle::Android(AndroidDisplayHandle::new()))
        })
    }
}

/// The runtime survives activity recreation inside the same process: the
/// GPU device, the loaded world and the open session are kept, only the
/// window surface is recreated.
static SHELL: Mutex<Option<Shell>> = Mutex::new(None);

fn dpr(app: &AndroidApp) -> f32 {
    app.config()
        .density()
        .map(|d| d as f32 / 160.0)
        .unwrap_or(2.0)
}

struct Runner {
    app: AndroidApp,
    shell: Shell,
    /// Keeps the native window referenced while a surface uses it.
    window: Option<android_activity::ndk::native_window::NativeWindow>,
    resumed: bool,
    dirty: bool,
    animating: bool,
    quit: bool,
}

impl Runner {
    fn attach(&mut self) {
        let Some(win) = self.app.native_window() else {
            return;
        };
        let size = (win.width().max(1) as u32, win.height().max(1) as u32);
        let ptr: NonNull<std::ffi::c_void> = win.ptr().cast();
        let res = self.shell.attach(
            size,
            dpr(&self.app),
            &|| Some(Box::new(AndroidDisplay)),
            &|inst: &wgpu::Instance| {
                let target = wgpu::SurfaceTargetUnsafe::RawHandle {
                    raw_display_handle: Some(
                        RawDisplayHandle::Android(AndroidDisplayHandle::new()),
                    ),
                    raw_window_handle: RawWindowHandle::AndroidNdk(AndroidNdkWindowHandle::new(
                        ptr,
                    )),
                };
                // SAFETY: `win` is kept alive in `self.window` until the surface is dropped (detach).
                unsafe { inst.create_surface_unsafe(target) }.map_err(|e| e.to_string())
            },
        );
        match res {
            Ok(()) => {
                self.window = Some(win);
                self.metrics();
                self.dirty = true;
            }
            Err(e) => {
                log::error!("cannot start graphics: {e}");
                self.quit = true;
            }
        }
    }

    fn detach(&mut self) {
        self.shell.autosave();
        self.shell.detach();
        self.window = None;
    }

    fn metrics(&mut self) {
        if let Some(w) = &self.window {
            let size = (w.width().max(1) as u32, w.height().max(1) as u32);
            self.shell
                .set_metrics(size, dpr(&self.app), platform::insets_px());
            self.dirty = true;
        }
    }

    fn main_event(&mut self, e: MainEvent<'_>) {
        match e {
            MainEvent::InitWindow { .. } => self.attach(),
            MainEvent::TerminateWindow { .. } => self.detach(),
            MainEvent::WindowResized { .. }
            | MainEvent::ContentRectChanged { .. }
            | MainEvent::ConfigChanged { .. }
            | MainEvent::InsetsChanged { .. } => self.metrics(),
            MainEvent::RedrawNeeded { .. } => self.dirty = true,
            MainEvent::GainedFocus => {
                // insets are reliable once the window has focus
                self.metrics();
            }
            MainEvent::LostFocus => {
                self.shell.touch(0, TouchPhase::Cancel, [0.0; 2]);
            }
            MainEvent::Resume { .. } => {
                self.resumed = true;
                self.dirty = true;
                // the app can stay in memory for days: look for updates
                // every time the player comes back
                self.shell.check_updates();
            }
            MainEvent::Pause => {
                self.resumed = false;
                self.shell.autosave();
            }
            MainEvent::SaveState { .. } | MainEvent::Stop => self.shell.autosave(),
            MainEvent::LowMemory => log::warn!("low memory"),
            MainEvent::Destroy => {
                log::info!("destroy requested");
                self.shell.autosave();
                self.quit = true;
            }
            _ => {}
        }
    }

    fn input(&mut self) {
        let mut events = Vec::new();
        let mut back = false;
        match self.app.input_events_iter() {
            Ok(mut iter) => loop {
                let more = iter.next(|ev| match ev {
                    InputEvent::MotionEvent(m) => {
                        let phase = match m.action() {
                            MotionAction::Down | MotionAction::PointerDown => {
                                Some(TouchPhase::Down)
                            }
                            MotionAction::Up | MotionAction::PointerUp => Some(TouchPhase::Up),
                            MotionAction::Move => Some(TouchPhase::Move),
                            MotionAction::Cancel => Some(TouchPhase::Cancel),
                            _ => None,
                        };
                        if let Some(phase) = phase {
                            match phase {
                                TouchPhase::Down | TouchPhase::Up => {
                                    let p = m.pointer_at_index(m.pointer_index());
                                    events.push((p.pointer_id() as u64, phase, [p.x(), p.y()]));
                                }
                                _ => {
                                    for p in m.pointers() {
                                        events.push((p.pointer_id() as u64, phase, [p.x(), p.y()]));
                                    }
                                }
                            }
                        }
                        InputStatus::Handled
                    }
                    InputEvent::KeyEvent(k) => match k.key_code() {
                        Keycode::Back => {
                            if k.action() == KeyAction::Up {
                                back = true;
                            }
                            InputStatus::Handled
                        }
                        _ => InputStatus::Unhandled,
                    },
                    _ => InputStatus::Unhandled,
                });
                if !more {
                    break;
                }
            },
            Err(e) => log::warn!("input: {e}"),
        }
        if !events.is_empty() {
            self.dirty = true;
        }
        for (id, phase, pos) in events {
            self.shell.touch(id, phase, pos);
        }
        if back {
            self.dirty = true;
            if !self.shell.back() {
                self.shell.autosave();
                platform::leave();
            }
        }
    }

    fn run(mut self) {
        while !self.quit {
            let active = self.resumed && self.shell.has_surface() && (self.dirty || self.animating);
            let timeout = if active { Some(Duration::ZERO) } else { None };
            let app = self.app.clone();
            app.poll_events(timeout, |ev| match ev {
                PollEvent::Main(e) => self.main_event(e),
                // background threads (update check/download) wake us to show results
                PollEvent::Wake => self.dirty = true,
                PollEvent::Timeout => {}
                _ => {}
            });
            if self.quit {
                break;
            }
            self.input();
            if self.resumed && self.shell.has_surface() && (self.dirty || self.animating) {
                self.dirty = false;
                self.animating = self.shell.redraw();
            }
        }
        self.detach();
        *SHELL.lock().unwrap() = Some(self.shell);
        log::info!("android_main exits");
    }
}

pub fn main(app: AndroidApp) {
    platform::set_app(app.clone());
    platform::init_logging();
    log::info!("Tidemark {} starting", crate::version());
    let shell = SHELL.lock().unwrap().take().unwrap_or_default();
    let r = Runner {
        app,
        shell,
        window: None,
        resumed: false,
        dirty: true,
        animating: false,
        quit: false,
    };
    r.run();
}
