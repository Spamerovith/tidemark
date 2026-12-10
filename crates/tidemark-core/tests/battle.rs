//! The reported bug: Ukraine, with a hundred times the army, lost to Moldova.

use tidemark_core::military::{province_worth, Stance, Tech, Unit};
use tidemark_core::pack::WorldPack;
use tidemark_core::rules::{areas, province_at, Difficulty, Goal, PlayState, Tick};
use tidemark_core::split::Stroke;
use tidemark_core::state::MapState;
use tidemark_core::strategic::{SiteError, SiteKind, StrikeError, AIR_DEFENCE_REACH};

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

#[test]
fn the_whole_border_advances_from_every_side() {
    let mut pack = world();
    let mut state = MapState::from_pack(&pack);
    let rus = state.country_by_tag("RUS").unwrap();
    let ukr = state.country_by_tag("UKR").unwrap();
    let blr = state.country_by_tag("BLR").unwrap();
    // Russia also holds Belarus: Ukraine is attacked from the east and north
    for o in &mut state.owners {
        if *o == blr {
            *o = rus;
        }
    }
    let mut play = PlayState::new(&pack, &state, rus, Difficulty::Easy, Goal::Free, 2026, 5);
    play.forces[rus as usize].troops = 6_000_000.0;
    play.declare_war(rus, ukr);
    play.advance(&mut pack, &mut state, 2.0);
    let mut touching = std::collections::HashSet::new();
    for b in &pack.detailed().borders {
        if b.len < 2 || b.b == tidemark_core::pack::NO_PROVINCE {
            continue;
        }
        for (x, y) in [(b.a, b.b), (b.b, b.a)] {
            if state.owner(x) == ukr && state.owner(y) == rus {
                touching.insert(x);
            }
        }
    }
    let moving: Vec<_> = play.front.iter().filter(|f| f.attacker == rus).collect();
    assert!(touching.len() > 8, "{}", touching.len());
    assert!(
        touching
            .iter()
            .all(|p| moving.iter().any(|f| f.province == *p)),
        "every province on the line is under attack: {} of {}",
        moving.len(),
        touching.len()
    );
    let depth: Vec<f32> = moving.iter().map(|f| f.progress).collect();
    let max = depth.iter().copied().fold(0.0, f32::max);
    let min = depth.iter().copied().fold(1.0, f32::min);
    assert!(max > min * 1.5, "the line is uneven: {min}..{max}");
}

#[test]
fn a_much_weaker_neighbour_cannot_advance_against_a_busy_giant() {
    let mut pack = world();
    let mut state = MapState::from_pack(&pack);
    let ukr = state.country_by_tag("UKR").unwrap();
    let pol = state.country_by_tag("POL").unwrap();
    let mut play = PlayState::new(&pack, &state, ukr, Difficulty::Hard, Goal::Free, 2026, 5);
    play.forces[ukr as usize].troops = 800_000.0;
    play.forces[pol as usize].troops = 260_000.0;
    // several wars at once, which used to split the army into helplessness
    for tag in ["ROU", "BGR", "HUN", "SVK", "MDA"] {
        let c = state.country_by_tag(tag).unwrap();
        play.declare_war(ukr, c);
    }
    play.declare_war(pol, ukr);
    let before: Vec<_> = state.owners.clone();
    for _ in 0..26 {
        play.advance(&mut pack, &mut state, 1.0);
    }
    let taken = before
        .iter()
        .zip(&state.owners)
        .filter(|(&a, &b)| a == ukr && b == pol)
        .count();
    assert_eq!(taken, 0, "Poland took Ukrainian land");
}

#[test]
fn an_invaded_country_only_gets_weaker() {
    let mut pack = world();
    let mut state = MapState::from_pack(&pack);
    let rus = state.country_by_tag("RUS").unwrap();
    let ukr = state.country_by_tag("UKR").unwrap();
    let mut play = PlayState::new(&pack, &state, rus, Difficulty::Normal, Goal::Free, 2026, 5);
    play.forces[rus as usize].troops = 6_000_000.0;
    let start = areas(&pack, &state)[ukr as usize];
    let army = play.forces[ukr as usize].troops;
    play.declare_war(rus, ukr);
    let mut last = f32::MAX;
    let mut checked = 0;
    for _ in 0..400 {
        play.advance(&mut pack, &mut state, 0.5);
        let kept = areas(&pack, &state)[ukr as usize] / start;
        let troops = play.forces[ukr as usize].troops;
        if kept < 0.9 {
            assert!(troops <= last * 1.001, "army grew: {last} -> {troops}");
            last = troops;
            checked += 1;
        }
        if kept < 0.5 {
            assert!(troops < army * 0.6, "{troops} of {army} with {kept} left");
        }
        if !play.at_war(rus, ukr) {
            break;
        }
    }
    assert!(checked > 0, "Ukraine never lost any land");
}

#[test]
fn people_follow_real_numbers() {
    let pack = world();
    let state = MapState::from_pack(&pack);
    let play = PlayState::new(&pack, &state, 0, Difficulty::Normal, Goal::Free, 2026, 1);
    let people = |tag: &str| play.forces[state.country_by_tag(tag).unwrap() as usize].population;
    assert!((people("CHN") - 1410.0).abs() < 15.0, "{}", people("CHN"));
    assert!((people("RUS") - 144.0).abs() < 2.0, "{}", people("RUS"));
    assert!((people("GHA") - 34.1).abs() < 1.0, "{}", people("GHA"));
    // most Russians live in the west, not in the huge empty east
    let rus = state.country_by_tag("RUS").unwrap();
    let worth = province_worth(&pack);
    let west: f32 = pack
        .provinces
        .iter()
        .zip(&worth)
        .filter(|(p, _)| p.country == rus && p.label[0] < 60.0)
        .map(|(_, w)| w.people)
        .sum();
    assert!(west > 144.0 * 0.55, "{west}");
}

#[test]
fn conquest_brings_people_and_soldiers() {
    let mut pack = world();
    let mut state = MapState::from_pack(&pack);
    let ukr = state.country_by_tag("UKR").unwrap();
    let rou = state.country_by_tag("ROU").unwrap();
    let mut play = PlayState::new(&pack, &state, ukr, Difficulty::Easy, Goal::Free, 2026, 3);
    play.forces[ukr as usize].troops = 1_200_000.0;
    play.forces[ukr as usize].drones = 900_000.0;
    play.forces[rou as usize].troops = 30_000.0;
    let people = play.forces[ukr as usize].population;
    play.declare_war(ukr, rou);
    for _ in 0..400 {
        play.advance(&mut pack, &mut state, 0.5);
        if !play.at_war(ukr, rou) {
            break;
        }
    }
    assert!(!play.at_war(ukr, rou), "Romania should have fallen");
    let f = &play.forces[ukr as usize];
    assert!(f.population > people + 10.0, "{people} -> {}", f.population);
    let at_peace = f.troops;
    let waiting = f.recruits;
    for _ in 0..100 {
        // frightened neighbours may attack: this is about peacetime
        play.wars.clear();
        play.advance(&mut pack, &mut state, 0.5);
    }
    let f = &play.forces[ukr as usize];
    assert!(
        waiting > 0.0 && f.troops > at_peace + 50_000.0,
        "{at_peace} -> {} ({waiting} waiting)",
        f.troops
    );
}

#[test]
fn half_the_regions_are_about_half_the_country() {
    let pack = world();
    let mut state = MapState::from_pack(&pack);
    let rus = state.country_by_tag("RUS").unwrap();
    let ukr = state.country_by_tag("UKR").unwrap();
    let mut play = PlayState::new(&pack, &state, rus, Difficulty::Normal, Goal::Free, 2026, 5);
    let was = play.forces[ukr as usize].clone();
    let winner = play.forces[rus as usize].clone();
    let before = state.owners.clone();
    let mine: Vec<usize> = (0..before.len()).filter(|&p| before[p] == ukr).collect();
    let mut east = mine.clone();
    east.sort_by(|&a, &b| pack.provinces[b].label[0].total_cmp(&pack.provinces[a].label[0]));
    for &p in &east[..mine.len() / 2] {
        state.owners[p] = rus;
    }
    play.hand_over(&pack, &state, &before);
    let now = &play.forces[ukr as usize];
    let income = |f: &tidemark_core::military::Forces| f.flows(false).income;
    for (name, a, b) in [
        ("people", was.population, now.population),
        ("economy", was.gdp, now.gdp),
        ("oil", was.oil, now.oil),
        ("power", was.power, now.power),
        ("income", income(&was), income(now)),
        ("troops", was.troops, now.troops),
        ("tanks", was.tanks, now.tanks),
    ] {
        let left = b / a;
        assert!((0.3..0.7).contains(&left), "{name}: {left} left");
    }
    let got = &play.forces[rus as usize];
    assert!(got.gdp > winner.gdp && got.oil > winner.oil && got.power > winner.power);
    assert!(income(got) > income(&winner));
    // taking it all leaves nothing
    let before = state.owners.clone();
    for &p in &mine {
        state.owners[p] = rus;
    }
    play.hand_over(&pack, &state, &before);
    assert_eq!(play.forces[ukr as usize].troops, 0.0);
    assert_eq!(play.forces[ukr as usize].gdp, 0.0);
}

/// The player is Ukraine and Russia attacks it for a year, each with the
/// given army and the matching share of its equipment. Returns the share of
/// Ukraine not yet overrun, and both sides' losses (Russia first).
fn russia_attacks(troops_ru: f32, troops_ua: f32, focus: bool) -> (f32, f32, f32) {
    let mut pack = world();
    let mut state = MapState::from_pack(&pack);
    let rus = state.country_by_tag("RUS").unwrap();
    let ukr = state.country_by_tag("UKR").unwrap();
    let mut play = PlayState::new(&pack, &state, ukr, Difficulty::Normal, Goal::Free, 2026, 5);
    for (c, troops) in [(rus, troops_ru), (ukr, troops_ua)] {
        let f = &mut play.forces[c as usize];
        let k = troops / f.troops;
        f.troops = troops;
        f.tanks *= k;
        f.aircraft *= k;
        f.drones *= k;
        f.initial_troops = troops;
    }
    if focus {
        play.forces[ukr as usize].grant(Tech::Independence);
    }
    let start = areas(&pack, &state)[ukr as usize];
    play.declare_war(rus, ukr);
    let mut losses = (0.0, 0.0);
    for _ in 0..104 {
        play.advance(&mut pack, &mut state, 0.5);
        let Some(w) = play.war(rus, ukr) else { break };
        losses = (w.losses_a, w.losses_b);
    }
    // provinces only partly overrun count by how far the front has got
    let overrun: f32 = play
        .front
        .iter()
        .filter(|f| f.attacker == rus && state.owner(f.province) == ukr)
        .map(|f| pack.provinces[f.province as usize].area_km2 * f.progress)
        .sum();
    let left = (areas(&pack, &state)[ukr as usize] - overrun) / start;
    (left, losses.0, losses.1)
}

#[test]
fn the_focus_lets_600k_hold_a_million() {
    let (without, ..) = russia_attacks(1_000_000.0, 600_000.0, false);
    let (with, russian, ukrainian) = russia_attacks(1_000_000.0, 600_000.0, true);
    println!("1M vs 600k: {without} without, {with} with; losses {russian} / {ukrainian}");
    assert!(with > 0.97, "Ukraine holds {with}");
    assert!(
        without < 0.92,
        "without the focus Russia advances: {without}"
    );
    assert!(russian > ukrainian * 2.5, "{russian} vs {ukrainian}");
}

#[test]
fn three_million_still_break_through() {
    let (kept, ..) = russia_attacks(3_000_000.0, 400_000.0, true);
    println!("3M vs 400k with the focus: Ukraine keeps {kept}");
    assert!(kept < 0.75, "Ukraine holds {kept}");
}

#[test]
fn the_focus_opens_only_while_russia_is_winning_and_the_ai_takes_it() {
    let mut pack = world();
    let mut state = MapState::from_pack(&pack);
    let rus = state.country_by_tag("RUS").unwrap();
    let ukr = state.country_by_tag("UKR").unwrap();
    let mut play = PlayState::new(&pack, &state, rus, Difficulty::Easy, Goal::Free, 2026, 5);
    play.advance(&mut pack, &mut state, 0.5);
    assert!(!play.forces[ukr as usize].can_research(Tech::Independence, 2026));
    play.forces[rus as usize].troops = 3_000_000.0;
    play.declare_war(rus, ukr);
    let mut taken = false;
    for _ in 0..60 {
        play.advance(&mut pack, &mut state, 0.5);
        let f = &play.forces[ukr as usize];
        taken |= f.progress(Tech::Independence).is_some() || f.has(Tech::Independence);
    }
    assert!(taken, "the AI never took its focus");
    assert!(!play.forces[rus as usize].can_research(Tech::Independence, 2026));
}

#[test]
fn an_army_told_to_defend_stays_put() {
    let mut pack = world();
    let mut state = MapState::from_pack(&pack);
    let ukr = state.country_by_tag("UKR").unwrap();
    let mda = state.country_by_tag("MDA").unwrap();
    let mut play = PlayState::new(&pack, &state, ukr, Difficulty::Easy, Goal::Free, 2026, 3);
    play.forces[ukr as usize].stance = Stance::Defend;
    play.declare_war(ukr, mda);
    for _ in 0..20 {
        play.advance(&mut pack, &mut state, 0.5);
    }
    assert!(play.front.iter().all(|f| f.attacker != ukr));
    play.forces[ukr as usize].stance = Stance::Attack;
    for _ in 0..4 {
        play.advance(&mut pack, &mut state, 0.5);
    }
    let moved = play.front.iter().any(|f| f.attacker == ukr)
        || state
            .owners
            .iter()
            .zip(&pack.provinces)
            .any(|(&o, p)| o == ukr && p.country == mda);
    assert!(moved);
}

#[test]
fn silos_strike_and_air_defence_can_stop_the_bomb() {
    let pack = world();
    let state = MapState::from_pack(&pack);
    let rus = state.country_by_tag("RUS").unwrap();
    let ukr = state.country_by_tag("UKR").unwrap();
    let mut play = PlayState::new(&pack, &state, ukr, Difficulty::Normal, Goal::Free, 2026, 5);
    // the nuclear powers start armed, Ukraine does not
    assert_eq!(play.loaded_silos(rus), 2);
    assert_eq!(play.loaded_silos(ukr), 0);
    let kyiv = province_at(&pack, pack.countries[ukr as usize].label).unwrap();
    play.forces[ukr as usize].money = 500.0;
    assert_eq!(
        play.build_site(&pack, &state, ukr, SiteKind::Silo, kyiv),
        Err(SiteError::NeedsScience)
    );
    play.forces[ukr as usize].grant(Tech::NuclearWeapons);
    play.build_site(&pack, &state, ukr, SiteKind::Silo, kyiv)
        .unwrap();
    assert_eq!(play.loaded_silos(ukr), 0, "a new silo needs time");
    let mut tick = Tick::default();
    assert_eq!(
        play.strike(&pack, &state, rus, kyiv, &mut tick),
        Err(StrikeError::NotAtWar)
    );
    play.declare_war(rus, ukr);

    // without air defence the bomb always lands
    let before = play.forces[ukr as usize].clone();
    assert_eq!(play.strike(&pack, &state, rus, kyiv, &mut tick), Ok(true));
    let after = &play.forces[ukr as usize];
    assert!(after.troops < before.troops * 0.96);
    assert!(after.population < before.population - 0.5);
    assert!(
        play.site(kyiv, SiteKind::Silo).is_none(),
        "the silo is gone"
    );
    assert_eq!(play.loaded_silos(rus), 1, "the other one is reloading");

    // four air defences stop most bombs
    let at = pack.provinces[kyiv as usize].label;
    let near: Vec<u32> = (0..pack.provinces.len() as u32)
        .filter(|&p| state.owner(p) == ukr)
        .filter(|&p| {
            let l = pack.provinces[p as usize].label;
            (l[0] - at[0]).hypot(l[1] - at[1]) < AIR_DEFENCE_REACH
        })
        .take(4)
        .collect();
    for p in near {
        play.build_site(&pack, &state, ukr, SiteKind::AirDefence, p)
            .unwrap();
    }
    assert!(play.interception(ukr, at) > 0.75);
}

#[test]
fn after_the_war_with_russia_ukraine_gets_a_second_focus() {
    let mut pack = world();
    let mut state = MapState::from_pack(&pack);
    let rus = state.country_by_tag("RUS").unwrap();
    let ukr = state.country_by_tag("UKR").unwrap();
    let mut play = PlayState::new(&pack, &state, ukr, Difficulty::Easy, Goal::Free, 2026, 5);
    play.advance(&mut pack, &mut state, 0.5);
    assert!(!play.forces[ukr as usize].can_research(Tech::Unbreakable, 2026));
    play.declare_war(rus, ukr);
    play.advance(&mut pack, &mut state, 0.5);
    assert!(!play.forces[ukr as usize].can_research(Tech::Unbreakable, 2026));
    play.wars.clear();
    play.advance(&mut pack, &mut state, 0.5);
    assert!(play.forces[ukr as usize].can_research(Tech::Unbreakable, 2026));
}

#[test]
fn aircraft_can_be_bought_by_the_thousand() {
    let pack = world();
    let state = MapState::from_pack(&pack);
    let usa = state.country_by_tag("USA").unwrap();
    let mut play = PlayState::new(&pack, &state, usa, Difficulty::Easy, Goal::Free, 2026, 5);
    let f = &mut play.forces[usa as usize];
    f.money = 1000.0;
    let (planes, price) = f.order(Unit::Aircraft, 100);
    assert_eq!(planes, 1000.0);
    let had = f.aircraft;
    assert_eq!(f.buy_many(Unit::Aircraft, 100), 100);
    assert_eq!(f.aircraft, had + 1000.0);
    assert!((f.money - (1000.0 - price)).abs() < 0.1);
    // "all of it" stops where the money or the limit ends
    f.buy_many(Unit::Aircraft, u32::MAX);
    assert!(f.money < f.price(Unit::Aircraft) || f.room(Unit::Aircraft) < 1.0);
}

#[test]
fn allies_come_to_help_and_cannot_attack_each_other() {
    let pack = world();
    let state = MapState::from_pack(&pack);
    let id = |tag: &str| state.country_by_tag(tag).unwrap();
    let (rus, est, usa, deu, ukr) = (id("RUS"), id("EST"), id("USA"), id("DEU"), id("UKR"));
    let mut play = PlayState::new(&pack, &state, ukr, Difficulty::Hard, Goal::Free, 2026, 3);
    assert!(!play.declare_war(deu, est));
    assert!(play.declare_war(rus, est));
    assert!(play.at_war(rus, usa) && play.at_war(rus, deu));
    assert!(!play.at_war(rus, ukr));
}

#[test]
fn the_players_allies_march_with_them() {
    let pack = world();
    let state = MapState::from_pack(&pack);
    let id = |tag: &str| state.country_by_tag(tag).unwrap();
    let (pol, blr, rus, usa) = (id("POL"), id("BLR"), id("RUS"), id("USA"));
    let mut play = PlayState::new(&pack, &state, pol, Difficulty::Normal, Goal::Free, 2026, 3);
    assert!(play.declare_war(pol, blr));
    // our side and theirs both come
    assert!(play.at_war(usa, blr) && play.at_war(usa, rus) && play.at_war(pol, rus));
}

#[test]
fn an_ordered_assault_goes_in_against_a_stronger_enemy() {
    let mut pack = world();
    let mut state = MapState::from_pack(&pack);
    let pol = state.country_by_tag("POL").unwrap();
    let blr = state.country_by_tag("BLR").unwrap();
    let from = pack.countries[pol as usize].label;
    let to = pack.countries[blr as usize].label;
    let mut play = PlayState::new(&pack, &state, pol, Difficulty::Hard, Goal::Free, 2026, 3);
    play.alliances.clear();
    play.forces[pol as usize].troops = 240_000.0;
    play.forces[blr as usize].troops = 700_000.0;
    play.declare_war(pol, blr);
    let before = areas(&pack, &state)[blr as usize];
    for _ in 0..40 {
        if play.offensives.iter().all(|o| o.auto) {
            let stroke = Stroke::new(&[from, to], 2.5);
            if let Ok(plan) = play.plan(&pack, &state, pol, stroke, Some(blr)) {
                play.execute(&mut pack, &mut state, &plan);
            }
        }
        play.advance(&mut pack, &mut state, 0.5);
    }
    let gained = before - areas(&pack, &state)[blr as usize];
    let pushed = play.front.iter().any(|f| f.attacker == pol);
    assert!(gained > 0.0 || pushed, "the assault never moved");
    assert!(play.forces[pol as usize].troops < 240_000.0);
}

/// The reported bug: 60 thousand held off half a million and took land back.
#[test]
fn half_a_million_roll_over_sixty_thousand() {
    let mut pack = world();
    let mut state = MapState::from_pack(&pack);
    let pol = state.country_by_tag("POL").unwrap();
    let blr = state.country_by_tag("BLR").unwrap();
    let mut play = PlayState::new(&pack, &state, pol, Difficulty::Hard, Goal::Free, 2026, 3);
    play.alliances.clear();
    play.forces[pol as usize].troops = 500_000.0;
    play.forces[blr as usize].troops = 60_000.0;
    play.declare_war(pol, blr);
    let (mine, theirs) = (
        areas(&pack, &state)[pol as usize],
        areas(&pack, &state)[blr as usize],
    );
    for _ in 0..100 {
        play.advance(&mut pack, &mut state, 0.5);
    }
    let now = areas(&pack, &state);
    assert!(
        now[blr as usize] < theirs * 0.7,
        "{theirs} -> {}",
        now[blr as usize]
    );
    assert!(now[pol as usize] >= mine);
}
