//! A whole game without a window: choose a country, attack, let the AI run,
//! save, reload, play a scenario. Rendering is checked when a GPU exists.
//!
//! Set TIDEMARK_SHOTS=<dir> to keep screenshots.

use tidemark::actions::Action;
use tidemark::headless::Headless;
use tidemark_core::military::Tech;
use tidemark_core::split::Stroke;

fn setup() -> Option<Headless> {
    let dir = std::env::temp_dir().join(format!("tidemark-play-test-{}", std::process::id()));
    // process ids repeat: start without the saves of an earlier run
    let _ = std::fs::remove_dir_all(&dir);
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

    // without a declaration of war the army does not move
    let a = h.core.camera.to_screen(home);
    let b = h.core.camera.to_screen(target);
    h.action(Action::ToolWave);
    assert!(h.core.stroke_begin(a), "drag from own land must draw");
    h.core.stroke_move([b[0] - a[0], b[1] - a[1]]);
    h.core.stroke_end();
    assert!(h.core.session.as_ref().unwrap().cuts.is_empty());

    // declare war from the card
    h.action(Action::ToolSelect);
    let german = h.core.world.hit(target).unwrap();
    h.core.session.as_mut().unwrap().selected = Some(german);
    h.core.ui.card.target = 1.0;
    h.settle();
    // today they are both in NATO: this test is about one war
    let session = h.core.session.as_mut().unwrap();
    session.play.as_mut().unwrap().alliances.clear();
    shot(&mut h, "13-declare");
    h.core.action(Action::DeclareWar);
    let play = h.core.session.as_ref().unwrap().play.as_ref().unwrap();
    assert!(play.at_war(fra, deu));

    // the army and research screens
    h.action(Action::OpenArmy);
    shot(&mut h, "14-army");
    let troops = |h: &Headless| {
        let s = h.core.session.as_ref().unwrap();
        s.play.as_ref().unwrap().forces[fra as usize].troops
    };
    let before_buy = troops(&h);
    h.action(Action::Buy(0));
    assert!(troops(&h) > before_buy);
    h.action(Action::ClosePanel);
    // the research screen: pick a tank, start it, look at the other branches
    h.action(Action::OpenScience);
    h.action(Action::SelectTech(Tech::ElectricTank as u8));
    h.action(Action::Research(Tech::ElectricTank as u8));
    let running = |h: &Headless| {
        let s = h.core.session.as_ref().unwrap();
        s.play.as_ref().unwrap().forces[fra as usize]
            .progress(Tech::ElectricTank)
            .is_some()
    };
    assert!(running(&h));
    shot(&mut h, "15-science-tanks");
    h.action(Action::SelectTech(Tech::Reforms as u8));
    h.action(Action::Research(Tech::Reforms as u8));
    shot(&mut h, "15b-science-economy");
    h.action(Action::ClosePanel);
    h.action(Action::OpenArmy);
    h.action(Action::ArmyTab(1));
    h.action(Action::Build(0));
    shot(&mut h, "15c-economy");
    h.action(Action::ArmyTab(0));
    h.action(Action::ClosePanel);

    // circle a piece of Germany: out from home, around, and back
    let d = [b[0] - a[0], b[1] - a[1]];
    let side = [-d[1] * 0.45, d[0] * 0.45];
    assert!(h.core.stroke_begin(a));
    h.core
        .stroke_move([d[0] * 0.5 + side[0], d[1] * 0.5 + side[1]]);
    h.core.stroke_move([d[0] * 0.5, d[1] * 0.5]);
    h.core
        .stroke_move([-d[0] * 0.3 - side[0] * 1.8, -d[1] * 0.3 - side[1] * 1.8]);
    shot(&mut h, "16-drawing");
    let before = h.core.world.pack.provinces.len();
    h.core.stroke_end();
    {
        let s = h.core.session.as_ref().unwrap();
        let play = s.play.as_ref().unwrap();
        let drawn = play
            .offensives
            .iter()
            .filter(|o| o.attacker == fra && !o.auto)
            .count();
        assert_eq!(drawn, 1, "a battle has begun");
        assert!(h.core.world.pack.provinces.len() > before);
    }
    // give France the upper hand so that its front visibly moves
    h.core
        .session
        .as_mut()
        .unwrap()
        .play
        .as_mut()
        .unwrap()
        .forces[fra as usize]
        .troops = 900_000.0;
    run(&mut h, 4.0);
    assert!(
        !h.core.fronts().is_empty(),
        "the front is inside a province"
    );
    shot(&mut h, "17-battle");
    run(&mut h, 14.0);
    let s = h.core.session.as_ref().unwrap();
    let play = s.play.as_ref().unwrap();
    assert_eq!(s.state.owners.len(), h.core.world.pack.provinces.len());
    let taken = s.state.owners[before..]
        .iter()
        .filter(|&&o| o == fra)
        .count();
    eprintln!(
        "battle: {taken} pieces taken, {} offensives left, troops {:.0} vs {:.0}",
        play.offensives.len(),
        play.forces[fra as usize].troops,
        play.forces[deu as usize].troops,
    );
    shot(&mut h, "18-front");

    // a long fast game with the AI: nothing may break
    h.core.session.as_mut().unwrap().speed = 3;
    let t = std::time::Instant::now();
    run(&mut h, 60.0);
    let s = h.core.session.as_ref().unwrap();
    let play = s.play.as_ref().unwrap();
    eprintln!(
        "simulated {:.0} weeks in {:?}: {} cuts, {} provinces, {} wars, {} countries left",
        play.weeks,
        t.elapsed(),
        s.cuts.len(),
        h.core.world.pack.provinces.len(),
        play.wars.len(),
        s.country_provinces.iter().filter(|&&n| n > 0).count(),
    );
    assert!(play.weeks > 10.0);
    while h.core.ui.top().is_some() {
        h.core.back();
    }
    h.core.camera.zoom = 12.0 * h.dpr;
    h.core.camera.pan_px([0.0, 0.0]);
    shot(&mut h, "19-later");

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

    // named saves: several are kept side by side, loaded and deleted
    h.action(Action::Pause);
    h.action(Action::Save);
    h.core.save_as("Вторая партия");
    h.core.save_as("Вторая партия");
    // the game moved on while the menus animated: remember what was saved
    let saved = h.core.session.as_ref().unwrap().state.owners.clone();
    h.action(Action::ExitToMenu);
    shot(&mut h, "24-menu-with-saves");
    h.action(Action::OpenSaves);
    shot(&mut h, "25-saves");
    let named = |h: &Headless| {
        h.core
            .ui
            .saves
            .iter()
            .filter(|r| r.file.starts_with("saves/"))
            .count()
    };
    assert_eq!(named(&h), 2, "the same name overwrites");
    let i = h
        .core
        .ui
        .saves
        .iter()
        .position(|r| r.name == "Вторая партия")
        .unwrap() as u16;
    // compared before the game gets a chance to move on
    h.core.action(Action::LoadSave(i));
    assert_eq!(h.core.session.as_ref().expect("loads").state.owners, saved);
    h.action(Action::Pause);
    h.action(Action::OpenSaves);
    let i = h
        .core
        .ui
        .saves
        .iter()
        .position(|r| r.name == "Вторая партия")
        .unwrap() as u16;
    h.action(Action::DeleteSave(i));
    assert_eq!(named(&h), 2, "one tap is not enough to delete");
    h.action(Action::DeleteSave(i));
    assert_eq!(named(&h), 1);
    h.action(Action::ExitToMenu);

    // editor: a free strip cuts and repaints, undo gives the land back
    h.action(Action::Editor);
    let prov = h.core.world.hit(target).unwrap();
    h.core.session.as_mut().unwrap().selected = Some(prov);
    h.core.ui.card.target = 1.0;
    h.action(Action::NewCountry);
    h.action(Action::CloseCard);
    shot(&mut h, "20-editor");
    // tap another country's region: it is taken; tap again: given back
    h.action(Action::PickCountry);
    let at = h.core.camera.to_screen(home);
    let foreign = h.core.world.hit(home).unwrap();
    h.core.tap_map(h.core.camera.to_screen(target));
    let mine = h.core.session.as_ref().unwrap().active.unwrap();
    let before = h.core.session.as_ref().unwrap().owner_of(foreign);
    assert_ne!(mine, before);
    h.core.tap_map(at);
    assert_eq!(h.core.session.as_ref().unwrap().owner_of(foreign), mine);
    h.core.tick(0.2);
    shot(&mut h, "20b-sweep");
    h.core.tap_map(at);
    assert_eq!(h.core.session.as_ref().unwrap().owner_of(foreign), before);
    // starting over needs two taps
    h.action(Action::ResetMap);
    h.action(Action::ResetMap);
    let s = h.core.session.as_ref().unwrap();
    assert!(s.active.is_none() && !s.history.can_undo());
    h.core.session.as_mut().unwrap().selected = Some(prov);
    h.core.ui.card.target = 1.0;
    h.action(Action::NewCountry);
    h.action(Action::CloseCard);
    h.action(Action::ToolWave);
    let owners = h.core.session.as_ref().unwrap().state.owners.clone();
    h.core
        .attack(Stroke::new(&[target, [target[0] + 3.0, target[1]]], 1.2));
    let s = h.core.session.as_ref().unwrap();
    assert_ne!(s.state.owners[..owners.len()], owners[..]);
    h.action(Action::Undo);
    shot(&mut h, "21-strip-undone");

    // the map survives a trip through the clipboard
    h.action(Action::Redo);
    let s = h.core.session.as_ref().unwrap();
    let (owners, countries) = (s.state.owners.clone(), s.state.countries.clone());
    h.action(Action::Pause);
    shot(&mut h, "22-editor-pause");
    h.action(Action::ExportMap);
    h.action(Action::Pause);
    h.action(Action::ImportMap);
    let s = h.core.session.as_ref().unwrap();
    assert_eq!(s.state.owners, owners);
    assert_eq!(s.state.countries, countries);
    shot(&mut h, "23-imported");
}
