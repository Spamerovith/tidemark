//! Tidemark Android client (also runs on desktop for development).

pub mod actions;
pub mod anim;
pub mod app;
pub mod camera;
pub mod game;
pub mod gpu;
pub mod headless;
pub mod input;
pub mod labels;
pub mod map_gfx;
pub mod platform;
pub mod render;
pub mod screens;
pub mod strings;
pub mod ui;

#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    use winit::event_loop::EventLoop;
    use winit::platform::android::EventLoopBuilderExtAndroid;

    platform::set_app(app.clone());
    platform::init_logging();
    log::info!("Tidemark {} starting", env!("CARGO_PKG_VERSION"));
    let event_loop = match EventLoop::builder().with_android_app(app).build() {
        Ok(e) => e,
        Err(e) => {
            log::error!("event loop: {e}");
            return;
        }
    };
    event_loop.set_control_flow(winit::event_loop::ControlFlow::Wait);
    let mut a = app::App::new();
    if let Err(e) = event_loop.run_app(&mut a) {
        log::error!("event loop ended: {e}");
    }
}

/// Desktop entry point (development and screenshots).
#[cfg(not(target_os = "android"))]
pub fn desktop_main() {
    platform::init_logging();
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--screenshots") {
        let dir = args
            .get(i + 1)
            .cloned()
            .unwrap_or_else(|| "screenshots".into());
        if let Err(e) = screenshots(std::path::Path::new(&dir)) {
            eprintln!("screenshots failed: {e}");
            std::process::exit(1);
        }
        return;
    }
    let event_loop = winit::event_loop::EventLoop::new().expect("event loop");
    event_loop.set_control_flow(winit::event_loop::ControlFlow::Wait);
    let mut a = app::App::new();
    event_loop.run_app(&mut a).expect("run");
}

/// Render the main screens to PNG files (uses a temporary user data dir).
#[cfg(not(target_os = "android"))]
pub fn screenshots(dir: &std::path::Path) -> Result<(), String> {
    use actions::Action;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let size = (1080, 2340);
    let dpr = 2.77;
    let mut h = headless::Headless::new(size, dpr)?;
    h.core.settings.hints_seen = true;
    h.settle();
    let shot = |h: &mut headless::Headless, name: &str| -> Result<(), String> {
        let px = h.frame();
        let p = dir.join(format!("{name}.png"));
        headless::write_png(&p, size, &px)?;
        println!("{}", p.display());
        Ok(())
    };
    shot(&mut h, "01-menu")?;
    h.action(Action::Editor);
    // select France and paint Belgium with it
    let paris = tidemark_core::projection::project(2.35, 48.85);
    let brussels = tidemark_core::projection::project(4.35, 50.85);
    h.core.camera.center = [6.0, -62.0];
    h.core.camera.zoom = h.core.camera.viewport[0] / 30.0;
    h.core.camera.pan_px([0.0, 0.0]);
    let tap = |h: &mut headless::Headless, p: [f64; 2]| {
        let s = h.core.camera.to_screen([p[0] as f32, p[1] as f32]);
        h.core.tap_map(s);
        h.settle();
    };
    tap(&mut h, paris);
    shot(&mut h, "02-map-selected")?;
    h.action(Action::MakeActive);
    tap(&mut h, brussels);
    shot(&mut h, "03-map-painted")?;
    h.core.camera.zoom = h.core.camera.min_zoom();
    h.core.camera.pan_px([0.0, 0.0]);
    h.action(Action::CloseCard);
    shot(&mut h, "04-world")?;
    h.action(Action::Pause);
    shot(&mut h, "05-pause")?;
    h.action(Action::OpenSettings);
    shot(&mut h, "06-settings")?;
    h.core.ui.overlays.clear();
    h.core.settings.hints_seen = false;
    h.core.ui.push(screens::Overlay::Hints(0));
    h.settle();
    shot(&mut h, "07-hints")?;
    Ok(())
}
