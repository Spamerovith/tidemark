//! The reported bug: Ukraine, with a hundred times the army, lost to Moldova.

use tidemark_core::pack::WorldPack;
use tidemark_core::rules::{Difficulty, Goal, PlayState};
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
