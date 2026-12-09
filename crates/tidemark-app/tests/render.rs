//! Off-screen render tests: the menu and the map render real pixels.
//!
//! Needs a GPU adapter (CI installs Mesa lavapipe). Without one the tests are
//! skipped unless TIDEMARK_REQUIRE_GPU is set, in which case they fail.

use tidemark::actions::Action;
use tidemark::headless::Headless;
use tidemark::screens::Screen;

fn setup() -> Option<Headless> {
    let dir = std::env::temp_dir().join(format!("tidemark-render-test-{}", std::process::id()));
    std::env::set_var("TIDEMARK_DATA", &dir);
    match Headless::new((540, 1170), 1.4) {
        Ok(mut h) => {
            h.core.settings.hints_seen = true;
            h.settle();
            Some(h)
        }
        Err(e) => {
            if std::env::var_os("TIDEMARK_REQUIRE_GPU").is_some() {
                panic!("no GPU for render tests: {e}");
            }
            eprintln!("skipping render test: {e}");
            None
        }
    }
}

fn px(img: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * w + x) * 4) as usize;
    [img[i], img[i + 1], img[i + 2]]
}

fn close(a: [u8; 3], b: [u8; 3], tol: i32) -> bool {
    (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= tol)
}

fn distinct_colors(img: &[u8]) -> usize {
    let mut set = std::collections::HashSet::new();
    for c in img.chunks_exact(4).step_by(7) {
        set.insert([c[0] >> 3, c[1] >> 3, c[2] >> 3]);
    }
    set.len()
}

#[test]
fn menu_and_map_render() {
    let Some(mut h) = setup() else { return };
    let (w, hh) = h.size;

    // main menu: the accent "Play" button sits in the bottom panel
    let img = h.frame();
    assert_eq!(img.len(), (w * hh * 4) as usize);
    assert!(distinct_colors(&img) > 40, "menu looks empty");
    let play = h
        .core
        .ui
        .hits
        .iter()
        .find(|x| x.action == Action::Play)
        .expect("play button laid out")
        .rect;
    let c = px(
        &img,
        w,
        (play[0] + play[2] * 0.15) as u32,
        (play[1] + play[3] * 0.5) as u32,
    );
    assert!(close(c, [0x3D, 0xE0, 0xC5], 12), "play button colour {c:?}");
    // the button is in the lower part of the screen and fits horizontally
    assert!(play[1] > hh as f32 * 0.6 && play[0] >= 0.0 && play[0] + play[2] <= w as f32);

    // editor: map with the dock
    h.action(Action::Editor);
    assert_eq!(h.screen(), Screen::Map);
    let img = h.frame();
    assert!(distinct_colors(&img) > 40, "map looks empty");
    assert!(
        h.core.ui.hits.iter().any(|x| x.action == Action::ToolPaint),
        "dock laid out"
    );

    // tap France at the screen centre after centring the camera on Paris
    let paris = tidemark_core::projection::project(2.35, 47.0);
    h.core.camera.center = [paris[0] as f32, paris[1] as f32];
    h.core.camera.zoom = h.core.camera.viewport[0] / 25.0;
    h.core.camera.pan_px([0.0, 0.0]);
    let centre = [w as f32 * 0.5, hh as f32 * 0.5];
    h.core.tap_map(centre);
    h.settle();
    let sel = h
        .core
        .session
        .as_ref()
        .and_then(|s| s.selected)
        .expect("a province is selected");
    let fra = h.core.world.pack.country_index("FRA").unwrap();
    assert_eq!(h.core.session.as_ref().unwrap().owner_of(sel), fra);
    let before = h.frame();
    let c0 = px(&before, w, centre[0] as u32, centre[1] as u32);

    // make Germany active and paint the French province: its colour changes
    let berlin = tidemark_core::projection::project(13.4, 52.5);
    let bs = h
        .core
        .camera
        .to_screen([berlin[0] as f32, berlin[1] as f32]);
    h.core.tap_map(bs);
    h.settle();
    h.action(Action::MakeActive);
    h.core.tap_map(centre);
    h.settle();
    let deu = h.core.world.pack.country_index("DEU").unwrap();
    assert_eq!(h.core.session.as_ref().unwrap().owner_of(sel), deu);
    let after = h.frame();
    let c1 = px(&after, w, centre[0] as u32, centre[1] as u32);
    assert_ne!(c0, c1, "painting must recolour the province");

    // undo restores the owner
    h.action(Action::Undo);
    assert_eq!(h.core.session.as_ref().unwrap().owner_of(sel), fra);

    // pause overlay renders and blocks the map
    h.action(Action::Pause);
    let _ = h.frame();
    assert!(h.core.ui.hits.iter().any(|x| x.action == Action::Resume));
    assert!(!h.core.ui.hits.iter().any(|x| x.action == Action::ToolPaint));
}
