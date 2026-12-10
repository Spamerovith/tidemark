//! Tidemark Android client (also runs on desktop for development).

/// Version shown to the player: 0.<stage>.<build>; the build number comes
/// from CI (TIDEMARK_VERSION_CODE, also the Android versionCode).
pub fn version() -> String {
    format!(
        "0.2.{}",
        option_env!("TIDEMARK_VERSION_CODE").unwrap_or("dev")
    )
}

pub mod actions;
pub mod anim;
pub mod app;
pub mod app_play;
pub mod army_ui;
pub mod camera;
pub mod game;
pub mod gpu;
pub mod headless;
pub mod input;
pub mod labels;
pub mod map_gfx;
pub mod platform;
pub mod play_ui;
pub mod render;
pub mod research_ui;
pub mod screens;
pub mod shell;
pub mod strings;
pub mod ui;
pub mod update;

#[cfg(target_os = "android")]
pub mod android;
#[cfg(not(target_os = "android"))]
pub mod desktop;

#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: android_activity::AndroidApp) {
    android::main(app);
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
    desktop::run();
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
    h.core.ui.overlays.clear();
    h.core.updater.state = update::State::Available(update::Manifest {
        version_code: 99,
        version_name: "0.2.99".into(),
        apk: "https://example.invalid/tidemark.apk".into(),
        notes: String::new(),
    });
    h.core.ui.push(screens::Overlay::Update);
    h.settle();
    shot(&mut h, "08-update")?;
    Ok(())
}
