//! The army screen, built like the research screen: resources on top, two
//! tabs, a grid of cards and the details of the chosen one below.

use taffy::prelude::*;
use tidemark_core::military::{Building, Forces, Unit, BUILDINGS, MAX_BUILDINGS, UNITS};
use tidemark_core::rules::PlayState;

use crate::actions::Action;
use crate::play_ui::{decimal, full_number, money, short, signed, unit_about, unit_name};
use crate::research_ui::{block, progress_bar, BACK, CARD, CARD_LOCKED, GOLD, SOFT};
use crate::screens::{full, Ui, View};
use crate::strings::{tr, trf};
use crate::ui::icons::Icon;
use crate::ui::layout::El;
use crate::ui::{theme, Rgba};

const ENEMY: Rgba = [1.0, 0.62, 0.55, 1.0];
const CARD_H: f32 = 106.0;
/// How many batches one purchase can take; the last is "everything".
pub const STEPS: [u32; 4] = [1, 10, 100, u32::MAX];

/// One thing that can be bought or built.
struct Item {
    icon: Icon,
    name: &'static str,
    /// How much there is, big on the card.
    have: String,
    limit: String,
    /// Share of the limit reached.
    share: f32,
    /// The line at the bottom of the card.
    offer: String,
    about: String,
    /// The text of the button and whether it works.
    button: String,
    can: bool,
    action: Action,
}

fn unit_icon(u: Unit) -> Icon {
    match u {
        Unit::Troops => Icon::Helmet,
        Unit::Tanks => Icon::TankHeavy,
        Unit::ElectricTanks => Icon::TankElectric,
        Unit::Aircraft => Icon::Plane,
        Unit::Drones => Icon::Drone,
    }
}

fn unit_item(f: &Forces, index: usize, u: Unit) -> Item {
    let locked = u.requires().filter(|&t| !f.has(t));
    let full_up = f.room(u) < 1.0;
    let price = money(f.price(u));
    let can = locked.is_none()
        && !full_up
        && f.money >= f.price(u)
        && (u != Unit::Troops || f.manpower >= u.batch().min(f.room(u)));
    let (offer, button, action) = match locked {
        // the button leads to the research that is missing
        Some(t) => (
            tr("army.card_locked").to_string(),
            tr("army.to_science").to_string(),
            Action::ShowTech(t as u8),
        ),
        None if full_up => (
            tr("army.card_full").to_string(),
            tr("army.full").to_string(),
            Action::Buy(index as u8),
        ),
        None => (
            trf("army.card_buy", &[&short(u.batch()), &price]),
            trf("army.buy", &[&short(u.batch()), &price]),
            Action::Buy(index as u8),
        ),
    };
    let about = match locked {
        Some(t) => format!("{} {}", unit_about(u), trf("army.locked", &[t.info().name])),
        None => unit_about(u).to_string(),
    };
    Item {
        icon: unit_icon(u),
        name: unit_name(u),
        have: if f.count(u) >= 1_000_000.0 {
            short(f.count(u))
        } else {
            full_number(f.count(u))
        },
        limit: trf("army.of", &[&short(f.limit(u))]),
        share: (f.count(u) / f.limit(u).max(1.0)).clamp(0.0, 1.0),
        offer,
        about,
        button,
        can: can || locked.is_some(),
        action,
    }
}

fn building_item(f: &Forces, index: usize, b: Building) -> Item {
    let (icon, name, about, gain) = match b {
        Building::Factory => (
            Icon::Factory,
            "economy.factory",
            "economy.factory_about",
            money(f.output(b)),
        ),
        Building::Refinery => (
            Icon::Derrick,
            "economy.refinery",
            "economy.refinery_about",
            short(f.output(b)),
        ),
        Building::PowerPlant => (
            Icon::Bolt,
            "economy.plant",
            "economy.plant_about",
            decimal(f.output(b)),
        ),
    };
    let price = money(f.building_price(b));
    let built = f.built(b);
    Item {
        icon,
        name: tr(name),
        have: format!("{built:.0}"),
        limit: trf("army.of", &[&format!("{MAX_BUILDINGS:.0}")]),
        share: (built / MAX_BUILDINGS).clamp(0.0, 1.0),
        offer: if built >= MAX_BUILDINGS {
            tr("army.card_full").to_string()
        } else {
            price.clone()
        },
        about: trf(about, &[&gain]),
        button: trf("economy.build", &[&price]),
        can: f.money >= f.building_price(b) && built < MAX_BUILDINGS,
        action: Action::Build(index as u8),
    }
}

fn column() -> impl Fn(&mut Style) {
    |s| {
        s.flex_direction = FlexDirection::Column;
        s.justify_content = JustifyContent::CENTER;
        s.align_items = AlignItems::CENTER;
        s.gap = Size {
            width: length(0.0),
            height: length(2.0),
        };
    }
}

fn card(item: &Item, index: usize, chosen: bool, x: f32, y: f32, w: f32) -> El {
    block(x, y, w, CARD_H)
        .style(column())
        .solid(CARD, 14.0)
        .border(
            if chosen { 2.5 } else { 1.0 },
            if chosen { GOLD } else { theme::BUTTON_BORDER },
        )
        .on(Action::ArmyPick(index as u8))
        .child(
            El::row()
                .gap(8.0)
                .child(El::icon(item.icon, 32.0, 1.5, theme::ACCENT))
                .child(El::text(item.name, 12.0, 800, theme::TEXT)),
        )
        .child(
            El::row()
                .gap(5.0)
                .child(El::text(item.have.clone(), 18.0, 800, theme::TEXT))
                .child(El::text(item.limit.clone(), 10.0, 600, SOFT)),
        )
        .child(progress_bar(w - 24.0, item.share, theme::ACCENT))
        .child(El::text(
            item.offer.clone(),
            10.0,
            700,
            if item.can { GOLD } else { theme::TEXT_DIM },
        ))
}

/// Money, fuel or electricity: the store and how fast it grows.
fn store(label: &str, have: String, rate: String, x: f32, y: f32, w: f32) -> El {
    block(x, y, w, 58.0)
        .style(column())
        .solid(CARD_LOCKED, 12.0)
        .child(El::text(label, 10.0, 700, SOFT))
        .child(El::text(have, 14.0, 800, theme::TEXT))
        .child(El::text(rate, 10.0, 700, theme::ACCENT))
}

/// Population, and how the army compares with the first enemy.
fn summary(v: &View, play: &PlayState, f: &Forces) -> Vec<(String, f32, Rgba)> {
    let people = decimal(f.population);
    let mut lines = vec![(
        if f.recruits >= 1.0 {
            trf("army.people_recruits", &[&people, &short(f.recruits)])
        } else {
            trf("army.people", &[&people])
        },
        12.0,
        theme::TEXT,
    )];
    if let Some(enemy) = play.enemies(play.player).first().copied() {
        let none = Forces::default();
        let e = play.forces.get(enemy as usize).unwrap_or(&none);
        let mine = f.strength(e);
        let theirs = e.strength(f);
        let name = v.session.map(|s| s.country_name(enemy)).unwrap_or("");
        lines.push((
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
            if mine.total < theirs.total {
                ENEMY
            } else {
                theme::ACCENT
            },
        ));
        lines.push((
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
            SOFT,
        ));
    }
    // too many vehicles for the supply
    let worst = f.fuel_factor().min(f.power_factor());
    if worst < 0.99 {
        lines.push((
            trf("army.short", &[&format!("{:.0}", worst * 100.0)]),
            11.0,
            theme::DANGER,
        ));
    }
    lines
}

/// Buttons choosing how much to buy: +10, +100, +1000 or all.
fn steps(chosen: u8, u: Unit, width: f32) -> El {
    let w = (width - 18.0) / 4.0;
    let mut row = El::row().height(36.0).gap(6.0);
    for (i, &n) in STEPS.iter().enumerate() {
        let label = if n == u32::MAX {
            tr("army.all").to_string()
        } else {
            format!("+{}", short(u.batch() * n as f32))
        };
        let on = chosen as usize == i;
        row = row.child(
            El::row()
                .size(w, 36.0)
                .center()
                .solid(if on { GOLD } else { theme::BUTTON }, 10.0)
                .on(Action::BuyStep(i as u8))
                .child(El::text(
                    label,
                    13.0,
                    800,
                    if on { theme::ACCENT_INK } else { theme::TEXT },
                )),
        );
    }
    row
}

pub fn army_screen(ui: &Ui, v: &View, k: f32) -> El {
    let top = ui.insets[0] + 8.0;
    let bottom = ui.insets[2] + 10.0;
    let width = v.size[0].min(460.0);
    let left = (v.size[0] - width) * 0.5;
    let inner = width - 24.0;
    let x0 = left + 12.0;

    let mut root = full(v.size).child(
        block(0.0, 0.0, v.size[0], v.size[1])
            .solid(BACK, 0.0)
            .on(Action::Absorb),
    );
    let Some((play, f)) = v
        .session
        .and_then(|s| s.play.as_ref())
        .and_then(|p| Some((p, p.forces.get(p.player as usize)?)))
    else {
        return root;
    };

    // header
    root = root
        .child(
            block(x0, top, inner - 52.0, 44.0)
                .style(|s| {
                    s.flex_direction = FlexDirection::Column;
                    s.justify_content = JustifyContent::CENTER;
                })
                .child(El::text(tr("army.title"), 20.0, 800, theme::TEXT)),
        )
        .child(
            block(x0 + inner - 44.0, top, 44.0, 44.0)
                .style(|s| {
                    s.justify_content = JustifyContent::CENTER;
                    s.align_items = AlignItems::CENTER;
                })
                .solid(CARD, 22.0)
                .on(Action::ClosePanel)
                .child(El::icon(Icon::Close, 20.0, 2.0, theme::TEXT)),
        );

    // stores
    let mut y = top + 52.0;
    let flows = f.flows(play.fighting(play.player));
    let (m, fu, p) = (
        flows.income - flows.upkeep,
        flows.fuel_in - flows.fuel_out,
        flows.power_have - flows.power_need,
    );
    let w = (inner - 16.0) / 3.0;
    for (i, (label, have, rate)) in [
        (
            tr("army.money_short"),
            money(f.money),
            signed(m, &money(m.abs())),
        ),
        (
            tr("army.fuel_short"),
            short(f.fuel),
            signed(fu, &short(fu.abs())),
        ),
        (
            tr("army.power_short"),
            short(f.energy),
            signed(p, &decimal(p.abs())),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let x = x0 + i as f32 * (w + 8.0);
        root = root.child(store(label, have, trf("army.per_week", &[&rate]), x, y, w));
    }
    y += 66.0;

    // every line gets room for a wrap
    for (text, size, color) in summary(v, play, f) {
        let h = size * 2.8;
        root = root.child(
            block(x0, y, inner, h).child(El::text(text, size, 700, color).wrap().width(inner)),
        );
        y += h;
    }

    // tabs
    let tab_w = (inner - 8.0) * 0.5;
    for (i, label) in [tr("army.tab_units"), tr("economy.title")]
        .into_iter()
        .enumerate()
    {
        let active = ui.army_tab as usize == i;
        root = root.child(
            block(x0 + i as f32 * (tab_w + 8.0), y, tab_w, 34.0)
                .style(|s| {
                    s.justify_content = JustifyContent::CENTER;
                    s.align_items = AlignItems::CENTER;
                })
                .solid(if active { theme::ACCENT } else { CARD }, 10.0)
                .on(Action::ArmyTab(i as u8))
                .child(El::text(
                    label,
                    13.0,
                    800,
                    if active {
                        theme::ACCENT_INK
                    } else {
                        theme::TEXT
                    },
                )),
        );
    }
    y += 44.0;

    // the cards, two per row
    let items: Vec<Item> = if ui.army_tab == 1 {
        BUILDINGS
            .iter()
            .enumerate()
            .map(|(i, &b)| building_item(f, i, b))
            .collect()
    } else {
        UNITS
            .iter()
            .enumerate()
            .map(|(i, &u)| unit_item(f, i, u))
            .collect()
    };
    let pick = (ui.army_pick as usize).min(items.len() - 1);
    for (i, item) in items.iter().enumerate() {
        let x = x0 + (i % 2) as f32 * (tab_w + 8.0);
        let cy = y + (i / 2) as f32 * (CARD_H + 8.0);
        root = root.child(card(item, i, i == pick, x, cy, tab_w));
    }

    // details of the chosen card
    let mut items = items;
    // units are bought in a size the player chooses
    let unit = (ui.army_tab != 1)
        .then(|| UNITS[pick])
        .filter(|u| u.requires().is_none_or(|t| f.has(t)));
    if let Some(u) = unit {
        let (amount, price) = f.order(u, STEPS[ui.buy_step as usize % 4]);
        if amount > 0.0 {
            items[pick].button = trf("army.buy", &[&short(amount), &money(price)]);
        }
    }
    let item = &items[pick];
    let detail_h = if unit.is_some() { 180.0 } else { 138.0 };
    let detail = block(x0, v.size[1] - bottom - detail_h, inner, detail_h)
        .style(|s| {
            s.flex_direction = FlexDirection::Column;
            s.gap = Size {
                width: length(0.0),
                height: length(6.0),
            };
        })
        .solid(CARD, 18.0)
        .border(1.0, theme::BUTTON_BORDER)
        .pad(12.0, 14.0, 12.0, 14.0)
        .child(
            El::row()
                .gap(10.0)
                .child(El::icon(item.icon, 34.0, 1.8, theme::ACCENT))
                .child(El::text(item.name, 16.0, 800, theme::TEXT)),
        )
        .child(
            El::text(item.about.clone(), 12.0, 600, SOFT)
                .wrap()
                .width(inner - 28.0)
                .height(32.0),
        )
        .children(unit.map(|u| steps(ui.buy_step, u, inner - 28.0)))
        .child(
            El::row()
                .height(40.0)
                .center()
                .solid(
                    if item.can {
                        theme::ACCENT
                    } else {
                        theme::BUTTON
                    },
                    12.0,
                )
                .on(item.action)
                .child(El::text(
                    item.button.clone(),
                    14.0,
                    800,
                    if item.can {
                        theme::ACCENT_INK
                    } else {
                        theme::TEXT_DIM
                    },
                )),
        );
    root.child(detail).opacity(k)
}
