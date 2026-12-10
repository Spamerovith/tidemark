//! No country may start a game already running out of anything.

use tidemark_core::pack::WorldPack;
use tidemark_core::rules::{Difficulty, PlayState};
use tidemark_core::scenario::SCENARIOS;

fn world() -> WorldPack {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/world.tmw");
    WorldPack::from_bytes(&std::fs::read(path).expect("world pack")).expect("valid pack")
}

#[test]
fn nobody_starts_in_the_red() {
    let pack = world();
    for sc in SCENARIOS {
        let state = sc.build(&pack);
        let play = PlayState::new(&pack, &state, 0, Difficulty::Normal, sc.goal, sc.year, 1);
        let mut bad = Vec::new();
        for (c, f) in play.forces.iter().enumerate() {
            if !state.owners.contains(&(c as u16)) {
                continue;
            }
            for war in [false, true] {
                let x = f.flows(war);
                if x.income < x.upkeep || x.fuel_in < x.fuel_out || x.power_have < x.power_need {
                    bad.push(format!(
                        "{} war={war} money {:.3}/{:.3} fuel {:.0}/{:.0} power {:.1}/{:.1}",
                        state.countries[c].tag,
                        x.income,
                        x.upkeep,
                        x.fuel_in,
                        x.fuel_out,
                        x.power_have,
                        x.power_need
                    ));
                }
            }
        }
        assert!(
            bad.is_empty(),
            "{}: {} deficits, e.g.\n{}",
            sc.id,
            bad.len(),
            bad.iter().take(15).cloned().collect::<Vec<_>>().join("\n")
        );
    }
}
