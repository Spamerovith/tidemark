//! A whole game without a window: choose a country, attack, let the AI run,
//! save, reload, play a scenario. Rendering is checked when a GPU exists.
//!
//! Set TIDEMARK_SHOTS=<dir> to keep screenshots.

use tidemark::actions::Action;
use tidemark::headless::Headless;
use tidemark_core::split::Stroke;

fn setup() -> Option<Headless> {
    let dir = std::env::temp_dir().join(format!("tidemark-play-test-{}", std::process::id()));
    std::env::set_var("TIDEMARK_DATA", &dir);
    match Headless::new((540, 1170), 1.4) {
        Ok(mut h) => {
            h.core.settings.hints_seen = true;
            h.settle();
            Some(h)
        }
        Err(e) => {
            if std::env::var_os("TIDEMARK_REQUIRE_GPU").is_some() {
                panic!("no GPU for play tests: {e}");
            }
            eprintln!("skipping play test: {e}");
            None
        }
    }
}

fn shot(h: &mut Headless, name: &str) {
    let img = h.frame();
    if let Some(dir) = std::env::var_os("TIDEMARK_SHOTS") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        tidemark::headless::write_png(&dir.join(format!("{name}.png")), h.size, &img).unwrap();
    }
}

/// Run the game for `secs` seconds of real time.
fn run(h: &mut Headless, secs: f32) {
    for _ in 0..(secs * 20.0) as usize {
        h.core.tick(0.05);
    }
}

#[test]
fn full_game_flow() {
    let Some(mut h) = setup() else { return };

    // scenario list
    h.action(Action::Scenarios);
    shot(&mut h, "10-scenarios");
    h.action(Action::StartScenario(0));
    shot(&mut h, "11-ww1");
    h.core.back();
    h.action(Action::ExitToMenu);

    // free play as France
    h.action(Action::Play);
    let fra = h.core.state().country_by_tag("FRA").unwrap();
    let deu = h.core.state().country_by_tag("DEU").unwrap();
    let home = h.core.world.pack.countries[fra as usize].label;
    let target = h.core.world.pack.countries[deu as usize].label;
    let prov = h.core.world.hit(home).unwrap();
    h.core.camera.center = [(home[0] + target[0]) * 0.5, (home[1] + target[1]) * 0.5];
    h.core.camera.zoom = 30.0 * h.dpr;
    h.core.camera.pan_px([0.0, 0.0]);
    h.core.session.as_mut().unwrap().selected = Some(prov);
    h.core.ui.card.target = 1.0;
    h.settle();
    shot(&mut h, "12-choose");
    h.core.action(Action::MakeActive);
    assert!(h.core.session.as_ref().unwrap().play.is_some());

    // draw with the finger from home towards the neighbour
    let a = h.core.camera.to_screen(home);
    let b = h.core.camera.to_screen(target);
    assert!(h.core.stroke_begin(a), "drag from own land must draw");
    h.core
        .stroke_move([(b[0] - a[0]) * 0.6, (b[1] - a[1]) * 0.6]);
    shot(&mut h, "13-drawing");
    h.core
        .stroke_move([(b[0] - a[0]) * 0.4, (b[1] - a[1]) * 0.4]);
    let before = h.core.world.pack.provinces.len();
    h.core.stroke_end();
    run(&mut h, 0.7);
    shot(&mut h, "14-wave");
    run(&mut h, 2.0);
    let s = h.core.session.as_ref().unwrap();
    let play = s.play.as_ref().unwrap();
    assert!(
        play.pending.iter().all(|p| p.owner != fra),
        "the wave has arrived"
    );
    let taken = s.state.owners[before..]
        .iter()
        .filter(|&&o| o == fra)
        .count();
    assert!(taken > 0, "cut pieces belong to the attacker");
    eprintln!("pieces: {}, held: {taken}", s.state.owners.len() - before);
    assert!(!s.cuts.is_empty(), "the stroke cuts provinces");
    assert!(h.core.world.pack.provinces.len() > before);
    assert_eq!(s.state.owners.len(), h.core.world.pack.provinces.len());
    shot(&mut h, "15-after");

    // a long fast game with the AI: nothing may break
    h.core.session.as_mut().unwrap().speed = 3;
    let t = std::time::Instant::now();
    run(&mut h, 40.0);
    let s = h.core.session.as_ref().unwrap();
    let weeks = s.play.as_ref().unwrap().weeks;
    eprintln!(
        "simulated {weeks:.0} weeks in {:?}: {} cuts, {} provinces",
        t.elapsed(),
        s.cuts.len(),
        h.core.world.pack.provinces.len()
    );
    assert!(weeks > 10.0);
    while h.core.ui.top().is_some() {
        h.core.back();
    }
    h.core.camera.zoom = 12.0 * h.dpr;
    h.core.camera.pan_px([0.0, 0.0]);
    shot(&mut h, "16-later");

    // save and reload give the same map
    let s = h.core.session.as_ref().unwrap();
    let (owners, provinces, play) = (
        s.state.owners.clone(),
        h.core.world.pack.provinces.clone(),
        s.play.clone(),
    );
    h.core.action(Action::ExitToMenu);
    assert!(h.core.session.is_none());
    h.settle();
    h.core.action(Action::Continue);
    let s = h.core.session.as_ref().expect("save loads");
    assert_eq!(h.core.world.pack.provinces.len(), provinces.len());
    assert_eq!(s.state.owners, owners);
    assert_eq!(s.play.as_ref().map(|p| p.weeks), play.map(|p| p.weeks));
    h.core.action(Action::ExitToMenu);

    // editor: a free strip cuts and repaints, undo gives the land back
    h.action(Action::Editor);
    let prov = h.core.world.hit(target).unwrap();
    h.core.session.as_mut().unwrap().selected = Some(prov);
    h.core.ui.card.target = 1.0;
    h.action(Action::NewCountry);
    shot(&mut h, "17-editor");
    h.action(Action::ToolWave);
    let owners = h.core.session.as_ref().unwrap().state.owners.clone();
    h.core
        .attack(Stroke::new(&[target, [target[0] + 3.0, target[1]]], 1.2));
    let s = h.core.session.as_ref().unwrap();
    assert_ne!(s.state.owners[..owners.len()], owners[..]);
    h.action(Action::Undo);
    shot(&mut h, "18-strip-undone");

    // the map survives a trip through the clipboard
    h.action(Action::Redo);
    let s = h.core.session.as_ref().unwrap();
    let (owners, countries) = (s.state.owners.clone(), s.state.countries.clone());
    h.action(Action::Pause);
    shot(&mut h, "19-editor-pause");
    h.action(Action::ExportMap);
    h.action(Action::Pause);
    h.action(Action::ImportMap);
    let s = h.core.session.as_ref().unwrap();
    assert_eq!(s.state.owners, owners);
    assert_eq!(s.state.countries, countries);
    shot(&mut h, "20-imported");
}
