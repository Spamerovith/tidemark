//! Play-mode UI: resources plate, army numbers on the map, the army and
//! research sheets, scenario list, game result and the line under the finger.

use taffy::prelude::*;
use tidemark_core::military::{Building, Flows, Forces, Unit, BUILDINGS, MAX_BUILDINGS, UNITS};
use tidemark_core::rules::{Difficulty, Goal, Outcome, PlayState};
use tidemark_core::scenario::SCENARIOS;
use tidemark_core::state::CountryId;

use crate::actions::Action;
use crate::screens::{backdrop, full, primary_btn, secondary_btn, sheet, title, Ui, View};
use crate::strings::{group_digits, tr, trf};
use crate::ui::icons::Icon;
use crate::ui::layout::El;
use crate::ui::{theme, Layer, Quad, Rgba};

const ENEMY: Rgba = [1.0, 0.62, 0.55, 1.0];
/// Explanations inside sheets: brighter than the usual dim text.
const ABOUT: Rgba = [0.74, 0.80, 0.89, 1.0];

fn difficulty_name(d: Difficulty) -> &'static str {
    tr(match d {
        Difficulty::Easy => "difficulty.easy",
        Difficulty::Normal => "difficulty.normal",
        Difficulty::Hard => "difficulty.hard",
    })
}

/// 4 198 512
fn full_number(x: f32) -> String {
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

fn money(bn: f32) -> String {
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
fn signed(x: f32, magnitude: &str) -> String {
    format!("{}{magnitude}", if x < 0.0 { "−" } else { "+" })
}

fn decimal(x: f32) -> String {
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

fn unit_about(u: Unit) -> &'static str {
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
pub fn war_numbers(v: &View) -> Option<El> {
    let s = v.session?;
    let play: &PlayState = s.play.as_ref()?;
    let mut root = full(v.size);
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

fn panel_top(ui: &Ui, k: f32) -> f32 {
    ui.insets[0] + 12.0 + (1.0 - k) * 20.0
}

fn with_backdrop(v: &View, k: f32, sheet: El) -> El {
    full(v.size).child(backdrop(v.size, k)).child(sheet)
}

fn tab_button(label: &str, active: bool, a: Action) -> El {
    El::row()
        .height(36.0)
        .center()
        .grow()
        .solid(if active { theme::ACCENT } else { theme::BUTTON }, 11.0)
        .on(a)
        .child(El::text(
            label,
            13.0,
            800,
            if active {
                theme::ACCENT_INK
            } else {
                theme::TEXT
            },
        ))
}

/// A list entry with a name, an explanation and a buy button.
fn shop_row(name: String, about: &str, button: String, can: bool, a: Action) -> El {
    El::col()
        .pad(7.0, 12.0, 7.0, 12.0)
        .gap(4.0)
        .solid(theme::BUTTON, 14.0)
        .child(El::text(name, 14.0, 800, theme::TEXT))
        .child(El::text(about, 11.0, 600, ABOUT).wrap())
        .child(
            El::row()
                .height(32.0)
                .center()
                .solid(if can { theme::ACCENT } else { theme::BUTTON }, 10.0)
                .on(a)
                .child(El::text(
                    button,
                    12.0,
                    800,
                    if can {
                        theme::ACCENT_INK
                    } else {
                        theme::TEXT_DIM
                    },
                )),
        )
}

/// Money, fuel and electricity with the weekly growth of each.
fn balance_lines(f: &Forces, flows: &Flows) -> Vec<El> {
    let line = |text: String| El::text(text, 12.0, 700, theme::TEXT).wrap();
    let m = flows.income - flows.upkeep;
    let fu = flows.fuel_in - flows.fuel_out;
    let p = flows.power_have - flows.power_need;
    let mut lines = vec![
        line(trf(
            "army.money",
            &[
                &money(f.money),
                &money(flows.income),
                &money(flows.upkeep),
                &signed(m, &money(m.abs())),
            ],
        )),
        line(trf(
            "army.fuel",
            &[
                &short(f.fuel),
                &short(flows.fuel_in),
                &short(flows.fuel_out),
                &signed(fu, &short(fu.abs())),
            ],
        )),
        line(trf(
            "army.power",
            &[
                &short(f.energy),
                &decimal(flows.power_have),
                &decimal(flows.power_need),
                &signed(p, &decimal(p.abs())),
            ],
        )),
    ];
    // too many vehicles for the supply
    let worst = f.fuel_factor().min(f.power_factor());
    if worst < 0.99 {
        lines.push(
            El::text(
                trf("army.short", &[&format!("{:.0}", worst * 100.0)]),
                11.0,
                700,
                theme::DANGER,
            )
            .wrap(),
        );
    }
    lines
}

/// Buy troops and equipment, or build up the economy that feeds them.
pub fn army_sheet(ui: &Ui, v: &View, k: f32) -> El {
    let (sh, left, _) = sheet(v.size, 400.0, k);
    let mut sh = sh.pad(14.0, 14.0, 14.0, 14.0).gap(7.0);
    sh = sh.child(
        El::row()
            .gap(8.0)
            .child(tab_button(
                tr("army.title"),
                ui.army_tab == 0,
                Action::ArmyTab(0),
            ))
            .child(tab_button(
                tr("economy.title"),
                ui.army_tab == 1,
                Action::ArmyTab(1),
            )),
    );
    let play = v.session.and_then(|s| s.play.as_ref());
    let Some((play, f)) = play.and_then(|p| Some((p, p.forces.get(p.player as usize)?))) else {
        return with_backdrop(v, k, sh.abs(Some(panel_top(ui, k)), None, None, Some(left)));
    };
    let flows = f.flows(play.fighting(play.player));
    sh = sh.children(balance_lines(f, &flows));
    if ui.army_tab == 1 {
        for (i, &b) in BUILDINGS.iter().enumerate() {
            let (name, about, gain) = match b {
                Building::Factory => (
                    "economy.factory",
                    "economy.factory_about",
                    money(f.output(b)),
                ),
                Building::Refinery => (
                    "economy.refinery",
                    "economy.refinery_about",
                    short(f.output(b)),
                ),
                Building::PowerPlant => {
                    ("economy.plant", "economy.plant_about", decimal(f.output(b)))
                }
            };
            let price = f.building_price(b);
            sh = sh.child(shop_row(
                format!("{}: {:.0}", tr(name), f.built(b)),
                &trf(about, &[&gain]),
                trf("economy.build", &[&money(price)]),
                f.money >= price && f.built(b) < MAX_BUILDINGS,
                Action::Build(i as u8),
            ));
        }
        sh = sh.child(El::text(tr("economy.hint"), 11.0, 600, ABOUT).wrap());
    } else {
        let people = decimal(f.population);
        let line = if f.recruits >= 1.0 {
            trf("army.people_recruits", &[&people, &short(f.recruits)])
        } else {
            trf("army.people", &[&people])
        };
        sh = sh.child(El::text(line, 12.0, 700, theme::TEXT).wrap());
        // how the army compares with the first enemy
        if let Some(enemy) = play.enemies(play.player).first().copied() {
            let none = Forces::default();
            let e = play.forces.get(enemy as usize).unwrap_or(&none);
            let mine = f.strength(e);
            let theirs = e.strength(f);
            let name = v.session.map(|s| s.country_name(enemy)).unwrap_or("");
            sh = sh.child(
                El::text(
                    trf(
                        "army.compare",
                        &[
                            &short(mine.total),
                            name,
                            &short(theirs.total),
                            &format!("{:.0}", (mine.sky - 1.0) * 100.0),
                        ],
                    ),
                    12.0,
                    700,
                    if mine.total < theirs.total {
                        ENEMY
                    } else {
                        theme::ACCENT
                    },
                )
                .wrap(),
            );
            sh = sh.child(
                El::text(
                    trf(
                        "army.branches",
                        &[
                            &short(mine.infantry),
                            &short(mine.armour),
                            &short(mine.air),
                            &short(mine.drones),
                        ],
                    ),
                    11.0,
                    600,
                    ABOUT,
                )
                .wrap(),
            );
        }
        for (i, &u) in UNITS.iter().enumerate() {
            let locked = u.requires().filter(|&t| !f.has(t));
            let full_up = f.room(u) < 1.0;
            let can = locked.is_none()
                && !full_up
                && f.money >= f.price(u)
                && (u != Unit::Troops || f.manpower >= u.batch().min(f.room(u)));
            let button = match locked {
                Some(t) => trf("army.locked", &[t.info().name]),
                None if full_up => tr("army.full").to_string(),
                None => trf("army.buy", &[&short(u.batch()), &money(f.price(u))]),
            };
            sh = sh.child(shop_row(
                trf(
                    "army.count",
                    &[unit_name(u), &full_number(f.count(u)), &short(f.limit(u))],
                ),
                unit_about(u),
                button,
                can,
                Action::Buy(i as u8),
            ));
        }
    }
    sh = sh.child(primary_btn(
        Icon::Check,
        tr("settings.close"),
        44.0,
        Action::ClosePanel,
    ));
    with_backdrop(v, k, sh.abs(Some(panel_top(ui, k)), None, None, Some(left)))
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
