//! Play-mode UI: resources plate, army numbers on the map, the army and
//! research sheets, scenario list, game result and the line under the finger.

use taffy::prelude::*;
use tidemark_core::military::{Forces, Stance, Tech, Unit};
use tidemark_core::rules::{Difficulty, Goal, Outcome, PlayState};
use tidemark_core::scenario::SCENARIOS;
use tidemark_core::state::CountryId;
use tidemark_core::strategic::{Site, SiteKind, AIR_DEFENCE_PRICE, BLAST, SILO_PRICE};

use crate::actions::Action;
use crate::screens::{backdrop, full, primary_btn, secondary_btn, sheet, title, Ui, View};
use crate::strings::{group_digits, tr, trf};
use crate::ui::icons::Icon;
use crate::ui::layout::El;
use crate::ui::{theme, Layer, Quad, Rgba};

const ENEMY: Rgba = [1.0, 0.62, 0.55, 1.0];
fn difficulty_name(d: Difficulty) -> &'static str {
    tr(match d {
        Difficulty::Easy => "difficulty.easy",
        Difficulty::Normal => "difficulty.normal",
        Difficulty::Hard => "difficulty.hard",
    })
}

/// 4 198 512
pub(crate) fn full_number(x: f32) -> String {
    group_digits(x.max(0.0).round() as u64)
}

/// 950, 12,5 тыс, 4,2 млн
pub fn short(x: f32) -> String {
    let x = x.max(0.0);
    let s = if x >= 1e6 {
        format!("{:.1} млн", x / 1e6)
    } else if x >= 10_000.0 {
        format!("{:.0} тыс", x / 1e3)
    } else {
        format!("{x:.0}")
    };
    s.replace('.', ",")
}

pub(crate) fn money(bn: f32) -> String {
    let s = if bn.abs() >= 10.0 {
        format!("{bn:.0} млрд")
    } else if bn.abs() >= 1.0 {
        format!("{bn:.1} млрд")
    } else {
        format!("{:.0} млн", bn * 1000.0)
    };
    s.replace('.', ",")
}

/// "+1,2 млрд" or "−300 млн".
pub(crate) fn signed(x: f32, magnitude: &str) -> String {
    format!("{}{magnitude}", if x < 0.0 { "−" } else { "+" })
}

pub(crate) fn decimal(x: f32) -> String {
    format!("{x:.1}").replace('.', ",")
}

pub fn unit_name(u: Unit) -> &'static str {
    tr(match u {
        Unit::Troops => "unit.troops",
        Unit::Tanks => "unit.tanks",
        Unit::ElectricTanks => "unit.etanks",
        Unit::Aircraft => "unit.aircraft",
        Unit::Drones => "unit.drones",
    })
}

pub(crate) fn unit_about(u: Unit) -> &'static str {
    tr(match u {
        Unit::Troops => "unit.troops_about",
        Unit::Tanks => "unit.tanks_about",
        Unit::ElectricTanks => "unit.etanks_about",
        Unit::Aircraft => "unit.aircraft_about",
        Unit::Drones => "unit.drones_about",
    })
}

/// One line about a country's army, for the province card.
pub fn army_line(f: &Forces) -> String {
    trf(
        "army.line",
        &[
            &short(f.troops),
            &short(f.tanks + f.e_tanks),
            &short(f.aircraft),
            &short(f.drones),
        ],
    )
}

/// Troops, equipment, money, fuel and electricity of the player.
pub fn resource_plate(ui: &Ui, v: &View) -> Option<El> {
    let s = v.session?;
    let play = s.play.as_ref()?;
    let f = play.forces.get(play.player as usize)?;
    let flows = f.flows(play.fighting(play.player));
    let percent_now = play.share(&s.country_area, play.player) * 100.0;
    let share = if percent_now < 10.0 {
        format!("{percent_now:.1}").replace('.', ",")
    } else {
        format!("{percent_now:.0}")
    };
    let goal = match play.goal {
        Goal::Free => trf("goal.free", &[&share]),
        Goal::Share { percent, year } => trf(
            "goal.share",
            &[&share, &percent.to_string(), &year.to_string()],
        ),
        Goal::LastStanding => {
            let alive = s.country_provinces.iter().filter(|&&n| n > 0).count();
            trf("goal.last", &[&alive.to_string()])
        }
    };
    let balance = flows.income - flows.upkeep;
    let fuel_balance = flows.fuel_in - flows.fuel_out;
    let power_balance = flows.power_have - flows.power_need;
    let mut e = El::col()
        .abs(Some(ui.insets[0] + 72.0), None, None, Some(16.0))
        .width(250.0)
        .glass(18.0)
        .pad(10.0, 14.0, 10.0, 14.0)
        .gap(4.0)
        .on(Action::OpenArmy)
        .child(El::text(army_line(f), 12.0, 800, theme::TEXT).wrap())
        .child(El::text(
            trf(
                "plate.money",
                &[&money(f.money), &signed(balance, &money(balance.abs()))],
            ),
            11.0,
            700,
            theme::TEXT,
        ))
        .child(El::text(
            trf(
                "plate.fuel",
                &[
                    &short(f.fuel),
                    &signed(fuel_balance, &short(fuel_balance.abs())),
                ],
            ),
            11.0,
            700,
            theme::TEXT,
        ))
        .child(El::text(
            trf(
                "plate.power",
                &[
                    &short(f.energy),
                    &signed(power_balance, &decimal(power_balance.abs())),
                ],
            ),
            11.0,
            700,
            theme::TEXT,
        ))
        .child(El::text(goal, 11.0, 600, theme::TEXT_DIM).wrap());
    for enemy in play.enemies(play.player).into_iter().take(3) {
        if let Some(w) = play.war(play.player, enemy) {
            let (mine, theirs) = if w.a == play.player {
                (w.losses_a, w.losses_b)
            } else {
                (w.losses_b, w.losses_a)
            };
            e = e.child(
                El::text(
                    trf(
                        "war.line",
                        &[s.country_name(enemy), &short(mine), &short(theirs)],
                    ),
                    11.0,
                    700,
                    ENEMY,
                )
                .wrap(),
            );
        }
    }
    Some(e)
}

/// The two army orders, under the speed button.
pub fn stance_buttons(ui: &Ui, v: &View) -> Option<El> {
    let play = v.session?.play.as_ref()?;
    let now = play.forces.get(play.player as usize)?.stance;
    let button = |icon, label: &str, stance, index| {
        let on = now == stance;
        let ink = if on { theme::ACCENT_INK } else { theme::TEXT };
        let e = El::col().size(84.0, 60.0).center().gap(3.0);
        let e = if on {
            e.solid(theme::ACCENT, 18.0)
        } else {
            e.glass(18.0)
        };
        e.on(Action::SetStance(index))
            .child(El::icon(icon, 26.0, 1.8, ink))
            .child(El::text(label, 11.0, 800, ink))
    };
    Some(
        El::col()
            .abs(Some(ui.insets[0] + 140.0), Some(14.0), None, None)
            .gap(8.0)
            .child(button(Icon::Swords, tr("stance.attack"), Stance::Attack, 0))
            .child(button(Icon::Shield, tr("stance.defend"), Stance::Defend, 1)),
    )
}

/// How long an explosion stays on screen.
pub const BLAST_S: f32 = 3.0;

/// Where a map point is on screen, if it is clear of the bars.
fn on_map(v: &View, at: [f32; 2]) -> Option<(f32, f32)> {
    let p = v.camera.to_screen(at);
    let (x, y) = (p[0] / v.dpr, p[1] / v.dpr);
    let inside = x > -20.0 && y > 130.0 && x < v.size[0] + 20.0 && y < v.size[1] - 110.0;
    inside.then_some((x, y))
}

fn site_marker(v: &View, site: &Site, ours: bool) -> Option<El> {
    let (x, y) = on_map(v, site.at)?;
    // the two kinds of one province stand side by side
    let (icon, dx) = match site.kind {
        SiteKind::AirDefence => (Icon::Missile, -12.0),
        SiteKind::Silo => (Icon::Atom, 12.0),
    };
    let ring = if !ours {
        ENEMY
    } else if site.ready_in > 0.0 {
        theme::TEXT_DIM
    } else {
        theme::ACCENT
    };
    Some(
        El::new(Style::default())
            .abs(Some(y - 11.0), None, None, Some(x + dx - 11.0))
            .size(22.0, 22.0)
            .center()
            .solid([0.04, 0.06, 0.1, 0.88], 11.0)
            .border(1.5, ring)
            .child(El::icon(icon, 15.0, 1.8, ring)),
    )
}

/// A growing, fading fireball; a small pale puff when it was shot down.
fn blast(v: &View, at: [f32; 2], age: f32, intercepted: bool) -> Vec<El> {
    let Some((x, y)) = on_map(v, at) else {
        return Vec::new();
    };
    let t = (age / BLAST_S).clamp(0.0, 1.0);
    let full = if intercepted {
        36.0
    } else {
        (BLAST * v.camera.zoom / v.dpr * 2.0).clamp(50.0, 320.0)
    };
    let fade = 1.0 - t * t;
    let circle = |size: f32, color: Rgba| {
        El::new(Style::default())
            .abs(Some(y - size * 0.5), None, None, Some(x - size * 0.5))
            .size(size, size)
            .solid(color, size * 0.5)
    };
    let grow = (t * 2.5).min(1.0);
    if intercepted {
        return vec![circle(full * grow, [0.8, 0.9, 1.0, 0.8 * fade])];
    }
    vec![
        circle(full * grow, [1.0, 0.35, 0.1, 0.5 * fade]),
        circle(full * 0.6 * grow, [1.0, 0.65, 0.2, 0.75 * fade]),
        circle(full * 0.3 * grow, [1.0, 0.97, 0.85, 0.95 * fade]),
    ]
}

/// Building on our own region, or striking an enemy one.
pub fn site_buttons(ui: &Ui, play: &PlayState, province: u32, owner: CountryId) -> Option<El> {
    let button = |label: String, ready: bool, a: Action| {
        El::row()
            .height(40.0)
            .center()
            .grow()
            .solid(theme::BUTTON, 13.0)
            .border(1.0, theme::BUTTON_BORDER)
            .on(a)
            .child(El::text(
                label,
                12.0,
                800,
                if ready { theme::TEXT } else { theme::TEXT_DIM },
            ))
    };
    let me = play.player;
    let money_now = play.forces.get(me as usize)?.money;
    let row = El::row().gap(8.0).style(|s| s.margin.right = length(8.0));
    if owner == me {
        let aa = match play.site(province, SiteKind::AirDefence) {
            Some(_) => button(tr("site.aa_here").to_string(), false, Action::Absorb),
            None => button(
                trf("site.aa", &[&money(AIR_DEFENCE_PRICE)]),
                money_now >= AIR_DEFENCE_PRICE,
                Action::PlaceAirDefence,
            ),
        };
        let silo = match play.site(province, SiteKind::Silo) {
            Some(s) if s.ready_in > 0.0 => button(
                trf("site.silo_wait", &[&format!("{:.0}", s.ready_in.ceil())]),
                false,
                Action::Absorb,
            ),
            Some(_) => button(tr("site.silo_ready").to_string(), false, Action::Absorb),
            None if !play.may_build_silos(me) => button(
                tr("site.silo_locked").to_string(),
                true,
                Action::ShowTech(Tech::NuclearWeapons as u8),
            ),
            None => button(
                trf("site.silo", &[&money(SILO_PRICE)]),
                money_now >= SILO_PRICE,
                Action::PlaceSilo,
            ),
        };
        return Some(row.child(aa).child(silo));
    }
    if !play.at_war(me, owner) || play.sites_of(me, SiteKind::Silo) == 0 {
        return None;
    }
    let loaded = play.loaded_silos(me);
    let armed = ui.strike_armed == Some(province);
    let label = if loaded == 0 {
        tr("nuke.reloading").to_string()
    } else if armed {
        tr("nuke.fire").to_string()
    } else {
        trf("nuke.button", &[&loaded.to_string()])
    };
    let hot = loaded > 0;
    Some(
        row.child(
            El::row()
                .height(44.0)
                .center()
                .grow()
                .solid(
                    if armed {
                        [1.0, 0.75, 0.2, 1.0]
                    } else if hot {
                        theme::DANGER
                    } else {
                        theme::BUTTON
                    },
                    14.0,
                )
                .on(Action::Strike)
                .child(El::text(
                    label,
                    14.0,
                    800,
                    if hot {
                        [0.16, 0.03, 0.02, 1.0]
                    } else {
                        theme::TEXT_DIM
                    },
                )),
        ),
    )
}

/// A number written across the map, centred on a map point.
fn map_number(v: &View, at: [f32; 2], dy: f32, text: String, size: f32, color: Rgba) -> Option<El> {
    let p = v.camera.to_screen(at);
    let (x, y) = (p[0] / v.dpr, p[1] / v.dpr + dy);
    if x < -40.0 || y < 130.0 || x > v.size[0] + 40.0 || y > v.size[1] - 110.0 {
        return None;
    }
    let w = 220.0;
    Some(
        El::col()
            .abs(Some(y), None, None, Some(x - w * 0.5))
            .width(w)
            .child(El::text(text, size, 800, color).centered_text()),
    )
}

/// Army sizes of the warring sides and encircled pockets, over the map.
pub fn war_numbers(ui: &Ui, v: &View) -> Option<El> {
    let s = v.session?;
    let play: &PlayState = s.play.as_ref()?;
    let mut root = full(v.size);
    for site in &play.sites {
        // from far away only our own are worth the clutter
        if site.owner != play.player && v.camera.zoom / v.dpr < 9.0 {
            continue;
        }
        if let Some(m) = site_marker(v, site, site.owner == play.player) {
            root = root.child(m);
        }
    }
    for &(at, age, intercepted) in &ui.blasts {
        for e in blast(v, at, age, intercepted) {
            root = root.child(e);
        }
    }
    let enemies = play.enemies(play.player);
    let sides: Vec<CountryId> = std::iter::once(play.player)
        .chain(enemies.iter().copied())
        .collect();
    if !enemies.is_empty() {
        for c in sides {
            let Some(label) = s.country_label.get(c as usize).copied().flatten() else {
                continue;
            };
            let Some(f) = play.forces.get(c as usize) else {
                continue;
            };
            let color = if c == play.player {
                [1.0, 1.0, 1.0, 1.0]
            } else {
                ENEMY
            };
            if let Some(n) = map_number(v, label, 8.0, full_number(f.troops), 20.0, color) {
                root = root.child(n);
            }
        }
    }
    for l in &play.landings {
        if l.attacker != play.player && l.defender != play.player {
            continue;
        }
        let text = trf(
            "war.landing_label",
            &[&format!("{:.0}", l.weeks_left.max(0.0).ceil())],
        );
        if let Some(n) = map_number(v, l.at, -10.0, text, 14.0, [0.75, 0.92, 1.0, 1.0]) {
            root = root.child(n);
        }
    }
    for p in &play.pockets {
        let involved = p.country == play.player || p.captor == play.player;
        if !involved && v.camera.zoom / v.dpr < 12.0 {
            continue;
        }
        let text = trf("war.encircled", &[&full_number(p.troops)]);
        if let Some(n) = map_number(v, p.at, -8.0, text, 14.0, [1.0, 0.93, 0.7, 1.0]) {
            root = root.child(n);
        }
    }
    Some(root)
}

/// Round button showing the game speed.
pub fn speed_button(speed: u8) -> El {
    let label = ["II", "1×", "2×", "4×"][speed.min(3) as usize];
    El::new(Style::default())
        .size(52.0, 52.0)
        .center()
        .glass(26.0)
        .on(Action::CycleSpeed)
        .child(El::text(label, 16.0, 800, theme::TEXT))
}

pub fn brush_label(brush: u8) -> &'static str {
    tr(["brush.thin", "brush.medium", "brush.wide"][brush.min(2) as usize])
}

fn with_backdrop(v: &View, k: f32, sheet: El) -> El {
    full(v.size).child(backdrop(v.size, k)).child(sheet)
}

pub fn scenarios_sheet(ui: &Ui, v: &View, k: f32) -> El {
    let (sh, left, _) = sheet(v.size, 400.0, k);
    let mut sh = sh.child(title(tr("scenario.title"))).child(secondary_btn(
        Icon::Sliders,
        &trf(
            "difficulty.label",
            &[difficulty_name(v.settings.difficulty)],
        ),
        44.0,
        Action::CycleDifficulty,
    ));
    for (i, sc) in SCENARIOS.iter().enumerate() {
        sh = sh.child(
            El::col()
                .pad(9.0, 14.0, 9.0, 14.0)
                .gap(2.0)
                .solid(theme::BUTTON, 16.0)
                .border(1.0, theme::BUTTON_BORDER)
                .on(Action::StartScenario(i as u8))
                .child(El::text(sc.name, 14.0, 800, theme::TEXT))
                .child(El::text(sc.summary, 11.0, 600, theme::TEXT_DIM).wrap()),
        );
    }
    sh = sh.child(El::text(tr("scenario.approx"), 11.0, 600, theme::TEXT_DIM).wrap());
    sh = sh.child(primary_btn(
        Icon::Close,
        tr("scenario.close"),
        48.0,
        Action::CloseScenarios,
    ));
    let top = ui.insets[0] + 16.0 + (1.0 - k) * 20.0;
    with_backdrop(v, k, sh.abs(Some(top), None, None, Some(left)))
}

pub fn outcome_sheet(ui: &Ui, v: &View, k: f32) -> El {
    let (sh, left, _) = sheet(v.size, 360.0, k);
    let play = v.session.and_then(|s| s.play.as_ref());
    let outcome = play.and_then(|p| p.outcome);
    let (head, body) = match outcome {
        Some(Outcome::Victory) => ("result.victory", "result.victory_body"),
        Some(Outcome::TimeOut) => ("result.timeout", "result.timeout_body"),
        _ => ("result.defeat", "result.defeat_body"),
    };
    let year = play.map(|p| p.year()).unwrap_or(0).to_string();
    let mut sh = sh
        .child(title(tr(head)))
        .child(El::text(trf(body, &[&year]), 13.0, 600, theme::TEXT_DIM).wrap());
    if outcome != Some(Outcome::Defeat) {
        sh = sh.child(secondary_btn(
            Icon::Play,
            tr("result.keep"),
            52.0,
            Action::KeepPlaying,
        ));
    }
    sh = sh.child(primary_btn(
        Icon::Home,
        tr("pause.exit"),
        52.0,
        Action::ExitToMenu,
    ));
    let top = (v.size[1] * 0.5 - 130.0).max(ui.insets[0] + 12.0);
    with_backdrop(v, k, sh.abs(Some(top), None, None, Some(left)))
}

fn dot(layer: &mut Layer, at: [f32; 2], r: f32, color: [f32; 4]) {
    layer.quads.push(Quad::solid(
        [at[0] - r, at[1] - r, r * 2.0, r * 2.0],
        r,
        color,
    ));
}

/// Walk a polyline in steps, calling `f(point, distance)`.
fn walk(points: &[[f32; 2]], step: f32, mut f: impl FnMut([f32; 2], f32)) {
    let mut done = 0.0;
    let mut next = 0.0;
    for w in points.windows(2) {
        let len = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
        while len > 0.0 && next <= done + len {
            let t = (next - done) / len;
            f(
                [
                    w[0][0] + (w[1][0] - w[0][0]) * t,
                    w[0][1] + (w[1][1] - w[0][1]) * t,
                ],
                next,
            );
            next += step;
        }
        done += len;
    }
}

/// The line under the finger, drawn under the HUD.
pub fn draw_strokes(v: &View, layer: &mut Layer) {
    let d = v.dpr;
    let a = theme::ACCENT;
    let with = |alpha: f32| [a[0], a[1], a[2], alpha];
    let Some(line) = v.drawing else { return };
    // dashed path of the finger, and the closing edge of the area it takes
    walk(&line.points, 9.0 * d, |p, _| {
        dot(layer, p, 2.6 * d, with(0.95))
    });
    if let (Some(&first), Some(&tip)) = (line.points.first(), line.points.last()) {
        walk(&[tip, first], 14.0 * d, |p, _| {
            dot(layer, p, 1.8 * d, with(0.5))
        });
    }
}
