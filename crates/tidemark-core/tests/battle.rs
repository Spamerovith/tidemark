//! The reported bug: Ukraine, with a hundred times the army, lost to Moldova.

use tidemark_core::military::Tech;
use tidemark_core::pack::WorldPack;
use tidemark_core::rules::{areas, Difficulty, Goal, PlayState};
use tidemark_core::split::Stroke;
use tidemark_core::state::MapState;

fn world() -> WorldPack {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/world.tmw");
    WorldPack::from_bytes(&std::fs::read(path).expect("world pack")).expect("valid pack")
}

#[test]
fn a_huge_army_crushes_a_tiny_one() {
    let mut pack = world();
    let mut state = MapState::from_pack(&pack);
    let ukr = state.country_by_tag("UKR").unwrap();
    let mda = state.country_by_tag("MDA").unwrap();
    let from = pack.countries[ukr as usize].label;
    let to = pack.countries[mda as usize].label;
    let mut play = PlayState::new(&pack, &state, ukr, Difficulty::Hard, Goal::Free, 2026, 3);
    let (mine, theirs) = (
        play.forces[ukr as usize].troops,
        play.forces[mda as usize].troops,
    );
    play.declare_war(ukr, mda);
    // even with empty stores the big army must win
    play.forces[ukr as usize].fuel = 0.0;
    play.forces[ukr as usize].money = 0.0;
    // a long war on a tight budget: fuel and money must not betray the army
    for _ in 0..300 {
        if play.offensives.iter().all(|o| o.attacker != ukr) && play.at_war(ukr, mda) {
            let stroke = Stroke::new(&[from, to, [to[0] + 0.5, to[1] + 0.5]], 2.5).filled();
            if let Ok(plan) = play.plan(&pack, &state, ukr, stroke, Some(mda)) {
                play.execute(&mut pack, &mut state, &plan);
            }
        }
        play.advance(&mut pack, &mut state, 0.5);
        if !play.at_war(ukr, mda) {
            break;
        }
    }
    let lost = mine - play.forces[ukr as usize].troops;
    assert!(
        lost < theirs * 2.0,
        "Ukraine lost {lost:.0} soldiers against an army of {theirs:.0}"
    );
    assert!(play.forces[ukr as usize].troops > mine * 0.9);
    assert!(
        !state.owners.contains(&mda),
        "Moldova should have capitulated, {} weeks passed",
        play.weeks
    );
}

/// Run a war the player does nothing in. Returns the share of land each side
/// still holds after `weeks`, and the soldiers each lost.
fn war(attacker: &str, defender: &str, weeks: u32, boost: bool) -> (f32, f32, f32, f32) {
    let mut pack = world();
    let mut state = MapState::from_pack(&pack);
    let a = state.country_by_tag(attacker).unwrap();
    let d = state.country_by_tag(defender).unwrap();
    let mut play = PlayState::new(&pack, &state, d, Difficulty::Normal, Goal::Free, 2026, 5);
    if boost {
        let f = &mut play.forces[d as usize];
        for t in [
            Tech::Fpv,
            Tech::DroneSwarm,
            Tech::ThermalDrones,
            Tech::Fortifications,
        ] {
            f.grant(t);
        }
        f.drones *= 1.5;
    }
    let size = |s: &MapState, pack: &WorldPack, c| areas(pack, s)[c as usize];
    let (area_a, area_d) = (size(&state, &pack, a), size(&state, &pack, d));
    play.declare_war(a, d);
    for _ in 0..weeks * 2 {
        // keep the third parties out: only this war is measured
        play.wars
            .retain(|w| (w.a == a && w.b == d) || (w.a == d && w.b == a));
        play.advance(&mut pack, &mut state, 0.5);
    }
    let w = play.war(a, d);
    let (lost_a, lost_d) = w.map(|w| (w.losses_a, w.losses_b)).unwrap_or((0.0, 0.0));
    let result = (
        size(&state, &pack, a) / area_a,
        size(&state, &pack, d) / area_d,
        lost_a,
        lost_d,
    );
    println!("{attacker} -> {defender} {weeks} wk boost={boost}: {result:?}");
    result
}

#[test]
fn russia_cannot_walk_over_ukraine() {
    let (_, held, lost_ru, lost_ua) = war("RUS", "UKR", 52, false);
    assert!(held > 0.7, "after a year Ukraine holds {held}");
    assert!(lost_ru > lost_ua, "attacking costs more");
    let (_, held_boost, ..) = war("RUS", "UKR", 104, true);
    let (_, held_plain, ..) = war("RUS", "UKR", 104, false);
    assert!(
        held_boost > held_plain + 0.03 || held_boost > 0.97,
        "drones and forts must help: {held_boost} vs {held_plain}"
    );
}

#[test]
fn conquering_a_big_neighbour_takes_years() {
    let (_, poland, ..) = war("UKR", "POL", 52, false);
    assert!(poland > 0.6, "after a year Poland holds {poland}");
    let (_, germany, ..) = war("UKR", "DEU", 52, false);
    assert!(germany > 0.8, "{germany}");
}
