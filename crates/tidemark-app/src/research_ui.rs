//! The research screen: slots on top, branch tabs, the technology tree and a
//! card with the details of the chosen node.

use taffy::prelude::*;
use tidemark_core::military::{Forces, Tech, TREE};
use tidemark_core::tech::{Category, Effect, Info, CATEGORIES};

use crate::actions::Action;
use crate::screens::{full, Ui, View};
use crate::strings::{tr, trf};
use crate::ui::icons::Icon;
use crate::ui::layout::El;
use crate::ui::{theme, Rgba};

pub(crate) const BACK: Rgba = [0.035, 0.055, 0.098, 0.985];
pub(crate) const CARD: Rgba = [0.085, 0.12, 0.19, 1.0];
const CARD_DONE: Rgba = [0.08, 0.27, 0.25, 1.0];
pub(crate) const CARD_LOCKED: Rgba = [0.058, 0.082, 0.13, 1.0];
const LINE: Rgba = [1.0, 1.0, 1.0, 0.22];
pub(crate) const SOFT: Rgba = [0.74, 0.80, 0.89, 1.0];
pub(crate) const GOLD: Rgba = [0.96, 0.78, 0.38, 1.0];

#[derive(Clone, Copy, PartialEq)]
enum Status {
    Done,
    /// Share finished, 0..1.
    Running(f32),
    Open,
    Locked,
}

fn status(f: &Forces, t: Tech, year: u32) -> Status {
    if f.has(t) {
        Status::Done
    } else if let Some(points) = f.progress(t) {
        Status::Running((points / t.info().cost).clamp(0.0, 1.0))
    } else if f.can_research(t, year) {
        Status::Open
    } else {
        Status::Locked
    }
}

fn weeks_left(f: &Forces, t: Tech) -> u32 {
    let left = t.info().cost - f.progress(t).unwrap_or(0.0);
    (left / f.research_rate()).ceil().max(1.0) as u32
}

pub(crate) fn block(x: f32, y: f32, w: f32, h: f32) -> El {
    El::new(Style::default())
        .abs(Some(y), None, None, Some(x))
        .size(w, h)
}

pub(crate) fn progress_bar(w: f32, share: f32, color: Rgba) -> El {
    El::row()
        .size(w, 4.0)
        .solid([1.0, 1.0, 1.0, 0.14], 2.0)
        .child(
            El::new(Style::default())
                .size((w * share).max(4.0), 4.0)
                .solid(color, 2.0),
        )
}

/// One research slot: what runs in it and for how long.
fn slot(f: &Forces, index: usize, w: f32) -> El {
    match f.projects.get(index) {
        Some(p) => {
            let i = p.tech.info();
            El::col()
                .width(w)
                .height(46.0)
                .pad(6.0, 10.0, 6.0, 10.0)
                .gap(3.0)
                .solid(CARD, 12.0)
                .border(1.0, theme::ACCENT)
                .on(Action::SelectTech(p.tech as u8))
                .child(El::text(i.name, 12.0, 800, theme::TEXT))
                .child(El::text(
                    trf("science.weeks_left", &[&weeks_left(f, p.tech).to_string()]),
                    10.0,
                    600,
                    SOFT,
                ))
                .child(progress_bar(w - 20.0, p.points / i.cost, theme::ACCENT))
        }
        None => El::col()
            .width(w)
            .height(46.0)
            .center()
            .solid(CARD_LOCKED, 12.0)
            .border(1.0, GOLD)
            .child(El::text(tr("science.free_slot"), 12.0, 800, GOLD)),
    }
}

/// The first research not yet done that gives another slot.
fn next_slot_tech(f: &Forces) -> Option<Tech> {
    TREE.iter()
        .filter(|i| i.effects.iter().any(|e| e.0 == Effect::Slot))
        .map(|i| i.tech)
        .find(|&t| !f.has(t))
}

fn add_slot(t: Tech, w: f32) -> El {
    El::col()
        .width(w)
        .height(46.0)
        .center()
        .gap(1.0)
        .solid(CARD_LOCKED, 12.0)
        .border(1.0, theme::BUTTON_BORDER)
        .on(Action::ShowTech(t as u8))
        .child(El::text(tr("science.add_slot"), 12.0, 800, theme::TEXT))
        .child(El::text(t.info().name, 9.0, 700, SOFT))
}

fn node(f: &Forces, info: &Info, year: u32, chosen: bool, x: f32, y: f32, w: f32) -> El {
    let st = status(f, info.tech, year);
    let (fill, border, text) = match st {
        Status::Done => (CARD_DONE, theme::ACCENT, theme::TEXT),
        Status::Running(_) => (CARD, theme::ACCENT, theme::TEXT),
        Status::Open => (CARD, [1.0, 1.0, 1.0, 0.45], theme::TEXT),
        Status::Locked => (CARD_LOCKED, [1.0, 1.0, 1.0, 0.10], theme::TEXT_DIM),
    };
    let note = match st {
        Status::Done => tr("science.node_done").to_string(),
        Status::Running(s) => format!("{:.0}%", s * 100.0),
        Status::Open => trf("science.weeks", &[&weeks_left(f, info.tech).to_string()]),
        Status::Locked if year < info.year => trf("science.from_year", &[&info.year.to_string()]),
        Status::Locked => tr("science.node_locked").to_string(),
    };
    let ink = match st {
        Status::Done | Status::Running(_) => theme::ACCENT,
        Status::Open => theme::TEXT,
        Status::Locked => theme::TEXT_DIM,
    };
    block(x, y, w, NODE_H)
        .style(|s| {
            s.flex_direction = FlexDirection::Column;
            s.justify_content = JustifyContent::CENTER;
            s.align_items = AlignItems::CENTER;
            s.gap = Size {
                width: length(0.0),
                height: length(2.0),
            };
        })
        .solid(fill, 12.0)
        .border(
            if chosen { 2.5 } else { 1.0 },
            if chosen { GOLD } else { border },
        )
        .on(Action::SelectTech(info.tech as u8))
        .child(El::icon(miniature(info.tech), 30.0, 1.5, ink))
        .child(
            El::text(info.name, 10.0, 800, text)
                .wrap()
                .centered_text()
                .width(w - 8.0),
        )
        .child(El::text(
            note,
            9.0,
            700,
            match st {
                Status::Done | Status::Running(_) => theme::ACCENT,
                Status::Open => SOFT,
                Status::Locked => theme::TEXT_DIM,
            },
        ))
}

const NODE_H: f32 = 76.0;
const ROW_H: f32 = 88.0;

/// The miniature drawn on a technology's node.
fn miniature(t: Tech) -> Icon {
    match t {
        Tech::Fpv => Icon::Drone,
        Tech::DroneSwarm => Icon::Swarm,
        Tech::BetterTanks => Icon::TankHeavy,
        Tech::ElectricTank => Icon::TankElectric,
        Tech::ActiveProtection => Icon::TankShield,
        Tech::StealthJets => Icon::Stealth,
        Tech::AirDefence => Icon::Missile,
        Tech::ElectronicWarfare => Icon::Radio,
        Tech::Nuclear => Icon::Atom,
        Tech::SyntheticFuel => Icon::Flask,
        Tech::FieldMedicine => Icon::Medic,
        Tech::Logistics => Icon::Truck,
        Tech::ArmsIndustry => Icon::Factory,
        Tech::Satellites => Icon::Satellite,
        Tech::Fortifications => Icon::Fort,
        Tech::Rifles => Icon::Rifle,
        Tech::NightVision => Icon::Eye,
        Tech::Exoskeleton => Icon::Exo,
        Tech::BodyArmour => Icon::Vest,
        Tech::Mechanised => Icon::Truck,
        Tech::Engines => Icon::Engine,
        Tech::Autoloader => Icon::TankShell,
        Tech::SolidBattery => Icon::Battery,
        Tech::AiTank => Icon::TankAi,
        Tech::JetEngines => Icon::Plane,
        Tech::CloseSupport => Icon::Plane,
        Tech::PrecisionBombs => Icon::Bomb,
        Tech::Turbines => Icon::Engine,
        Tech::MissileShield => Icon::Missile,
        Tech::Hypersonic => Icon::Rocket,
        Tech::DroneWorkshops => Icon::Drone,
        Tech::ThermalDrones => Icon::Eye,
        Tech::FiberDrones => Icon::Drone,
        Tech::AiDrones => Icon::Chip,
        Tech::WarEconomy => Icon::Coin,
        Tech::Refining => Icon::Oil,
        Tech::Solar => Icon::Sun,
        Tech::Fusion => Icon::Bolt,
        Tech::Universities => Icon::Book,
        Tech::Computers => Icon::Chip,
        Tech::ArtificialIntelligence => Icon::Chip,
        Tech::Institute => Icon::Flask,
        Tech::Academy => Icon::Book,
        Tech::Cyber => Icon::Radio,
        Tech::Reforms => Icon::Chart,
        Tech::Industrialisation => Icon::Factory,
        Tech::TradeHub => Icon::Globe,
        Tech::EconomicMiracle => Icon::Star,
        Tech::TaxReform => Icon::Coin,
        Tech::TechParks => Icon::Chip,
        Tech::NewWells => Icon::Derrick,
        Tech::ShaleOil => Icon::Derrick,
        Tech::ResearchTown => Icon::Flask,
        Tech::ThinkTank => Icon::Star,
        Tech::Independence => Icon::Shield,
        Tech::Unbreakable => Icon::Fort,
        Tech::NuclearWeapons => Icon::Bomb,
    }
}

/// Lines from a parent node down to its child.
fn connector(root: El, from: (f32, f32), to: (f32, f32), lit: bool) -> El {
    let color = if lit { theme::ACCENT } else { LINE };
    // leave the parent downwards, run sideways just above the child
    let turn = to.1 - 10.0;
    let mut root = root.child(block(from.0 - 1.0, from.1, 2.0, turn - from.1).solid(color, 0.0));
    if (to.0 - from.0).abs() > 1.0 {
        let (a, b) = (from.0.min(to.0), from.0.max(to.0));
        root = root.child(block(a - 1.0, turn - 1.0, b - a + 2.0, 2.0).solid(color, 0.0));
    }
    root.child(block(to.0 - 1.0, turn, 2.0, to.1 - turn).solid(color, 0.0))
}

/// The branch shown when the screen opens, and the node chosen in it.
fn chosen_in(category: Category, pick: Option<Tech>) -> Option<Tech> {
    pick.filter(|t| t.info().category == category)
}

pub fn research_screen(ui: &Ui, v: &View, k: f32) -> El {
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
    let year = play.year();

    // header
    root = root
        .child(
            block(x0, top, inner - 52.0, 44.0)
                .style(|s| {
                    s.flex_direction = FlexDirection::Column;
                    s.justify_content = JustifyContent::CENTER;
                })
                .child(El::text(tr("science.title"), 20.0, 800, theme::TEXT))
                .child(El::text(
                    trf(
                        "science.subtitle",
                        &[
                            &year.to_string(),
                            &format!("{:.0}", f.research_rate()),
                            &f.projects.len().to_string(),
                            &f.slots().to_string(),
                        ],
                    ),
                    11.0,
                    600,
                    SOFT,
                )),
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

    // slots, and one more cell that leads to the research which adds the next
    let mut y = top + 52.0;
    let next = next_slot_tech(f);
    let cells = f.slots() + next.is_some() as usize;
    let per_row = if cells > 4 { 3 } else { 2 };
    let slot_w = (inner - 8.0 * (per_row - 1) as f32) / per_row as f32;
    for i in 0..cells {
        let sx = x0 + (i % per_row) as f32 * (slot_w + 8.0);
        let sy = y + (i / per_row) as f32 * 52.0;
        let cell = match next {
            Some(t) if i == f.slots() => add_slot(t, slot_w),
            _ => slot(f, i, slot_w),
        };
        root = root.child(block(sx, sy, slot_w, 46.0).child(cell));
    }
    y += cells.div_ceil(per_row) as f32 * 52.0 + 4.0;

    // branch tabs, four per row; the national focus is Ukraine's alone
    let ukraine = v
        .session
        .is_some_and(|s| s.state.country(play.player).is_some_and(|c| c.tag == "UKR"));
    let tabs = if ukraine {
        CATEGORIES.len()
    } else {
        CATEGORIES.len() - 1
    };
    let tab = (ui.research_tab as usize).min(tabs - 1);
    let tab_w = (inner - 18.0) / 4.0;
    for (i, c) in CATEGORIES.iter().take(tabs).enumerate() {
        let known = TREE
            .iter()
            .filter(|t| t.category == *c && f.has(t.tech))
            .count();
        let total = TREE.iter().filter(|t| t.category == *c).count();
        let active = i == tab;
        // the focus is waiting to be taken
        let waiting = |t: Tech| f.can_research(t, year) && f.progress(t).is_none();
        let urgent =
            *c == Category::Focus && (waiting(Tech::Independence) || waiting(Tech::Unbreakable));
        root = root.child(
            block(
                x0 + (i % 4) as f32 * (tab_w + 6.0),
                y + (i / 4) as f32 * 36.0,
                tab_w,
                31.0,
            )
            .style(|s| {
                s.justify_content = JustifyContent::CENTER;
                s.align_items = AlignItems::CENTER;
            })
            .solid(
                if active {
                    theme::ACCENT
                } else if urgent {
                    GOLD
                } else {
                    CARD
                },
                10.0,
            )
            .on(Action::ResearchTab(i as u8))
            .child(El::text(
                if known == total {
                    format!("{} ✓", c.name())
                } else {
                    c.name().to_string()
                },
                11.0,
                800,
                if active || urgent {
                    theme::ACCENT_INK
                } else {
                    theme::TEXT
                },
            )),
        );
    }
    y += 80.0;

    // the tree
    let category = CATEGORIES[tab];
    let pick = chosen_in(category, ui.research_pick);
    let nodes: Vec<&Info> = TREE.iter().filter(|t| t.category == category).collect();
    let col_w = (inner - 16.0) / 3.0;
    let at = |i: &Info| (x0 + i.col as f32 * (col_w + 8.0), y + i.row as f32 * ROW_H);
    for i in &nodes {
        if let Some(p) = i.parent {
            let (px, py) = at(p.info());
            let (cx, cy) = at(i);
            root = connector(
                root,
                (px + col_w * 0.5, py + NODE_H),
                (cx + col_w * 0.5, cy),
                f.has(p),
            );
        }
    }
    for i in &nodes {
        let (nx, ny) = at(i);
        root = root.child(node(f, i, year, pick == Some(i.tech), nx, ny, col_w));
    }

    // details of the chosen technology
    let card_h = 146.0;
    let card_y = v.size[1] - bottom - card_h;
    let mut card = block(x0, card_y, inner, card_h)
        .style(|s| {
            s.flex_direction = FlexDirection::Column;
            s.gap = Size {
                width: length(0.0),
                height: length(6.0),
            };
        })
        .solid(CARD, 18.0)
        .border(1.0, theme::BUTTON_BORDER)
        .pad(12.0, 14.0, 12.0, 14.0);
    match pick {
        None => {
            card = card
                .child(El::text(tr("science.pick"), 14.0, 800, theme::TEXT).wrap())
                .child(El::text(tr("science.pick_about"), 12.0, 600, SOFT).wrap());
        }
        Some(t) => {
            let i = t.info();
            let st = status(f, t, year);
            let need = match i.parent {
                _ if t == Tech::Independence && !f.focus_open => {
                    tr("science.focus_need").to_string()
                }
                _ if t == Tech::Unbreakable && !f.second_open => {
                    tr("science.focus2_need").to_string()
                }
                Some(p) if !f.has(p) => trf("science.needs", &[p.info().name]),
                _ if year < i.year => trf("science.from_year", &[&i.year.to_string()]),
                _ => trf("science.takes", &[&weeks_left(f, t).to_string()]),
            };
            let (label, on) = match st {
                Status::Done => (tr("science.node_done").to_string(), false),
                Status::Running(_) => (tr("science.cancel").to_string(), true),
                Status::Open if f.projects.len() < f.slots() => {
                    (tr("science.start").to_string(), true)
                }
                Status::Open => (tr("science.no_slot").to_string(), false),
                Status::Locked => (tr("science.node_locked").to_string(), false),
            };
            card = card
                .child(
                    El::row()
                        .gap(10.0)
                        .child(El::icon(miniature(t), 34.0, 1.8, theme::ACCENT))
                        .child(El::text(i.name, 16.0, 800, theme::TEXT)),
                )
                .child(El::text(i.about, 12.0, 600, SOFT).wrap())
                .child(El::text(
                    if st == Status::Done {
                        tr("science.already").to_string()
                    } else {
                        need
                    },
                    11.0,
                    700,
                    GOLD,
                ))
                .child(
                    El::row()
                        .height(40.0)
                        .center()
                        .solid(if on { theme::ACCENT } else { theme::BUTTON }, 12.0)
                        .on(Action::Research(t as u8))
                        .child(El::text(
                            label,
                            14.0,
                            800,
                            if on {
                                theme::ACCENT_INK
                            } else {
                                theme::TEXT_DIM
                            },
                        )),
                );
        }
    }
    root.child(card).opacity(k)
}
