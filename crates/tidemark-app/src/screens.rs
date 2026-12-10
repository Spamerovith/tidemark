//! Screens and overlays of design A "Midnight Atlas": main menu, map HUD,
//! pause, settings, about, layers, newcomer hints and toasts.

use std::collections::HashMap;

use taffy::prelude::*;
use tidemark_core::pack::NO_COUNTRY;

use crate::actions::Action;
use crate::anim::{Spring, Tween};
use crate::app_play::Drawing;
use crate::army_ui;
use crate::camera::Camera;
use crate::game::{Mode, Session, Settings, Tool, World};
use crate::play_ui;
use crate::research_ui;
use crate::strings::{group_digits, provinces_word, tr, trf};
use crate::ui::icons::{Icon, IconCache};
use crate::ui::layout::{self, Content, El, Hit, Visual};
use crate::ui::text::TextSys;
use crate::ui::{rgb8, theme, Layer, Quad, Rgba};
use tidemark_core::tech::Tech;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Menu,
    Map,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overlay {
    Pause,
    Settings,
    About,
    Layers,
    Hints(u8),
    Update,
    Scenarios,
    Outcome,
    Army,
    Science,
    /// The list of saved games.
    Saves,
}

/// Text of one line of the load list.
pub struct SaveRow {
    pub file: String,
    pub name: String,
    pub detail: String,
}

const SAVES_PER_PAGE: usize = 5;

pub struct Toast {
    pub text: String,
    pub age: f32,
}

pub const TOAST_S: f32 = 2.6;

pub struct Ui {
    pub screen: Screen,
    pub overlays: Vec<Overlay>,
    pub screen_in: Tween,
    pub overlay_in: Tween,
    pub card: Spring,
    pub press: HashMap<Action, Spring>,
    pub toggles: HashMap<Action, Spring>,
    pub pressed: Option<Action>,
    pub hits: Vec<Hit>,
    pub toast: Option<Toast>,
    /// Safe-area insets in logical px: top, right, bottom, left.
    pub insets: [f32; 4],
    /// "Continue" line for the menu (None = no save).
    pub continue_line: Option<String>,
    /// Saves shown by the load list, its page and the row about to be deleted.
    pub saves: Vec<SaveRow>,
    pub saves_page: u16,
    pub delete_armed: Option<u16>,
    /// Open branch of the research screen and the chosen technology.
    pub research_tab: u8,
    pub research_pick: Option<Tech>,
    /// Army screen: 0 troops, 1 economy.
    pub army_tab: u8,
    pub army_pick: u8,
    /// How many batches one purchase takes: index into [`crate::army_ui::STEPS`].
    pub buy_step: u8,
    /// Province a nuclear strike is armed against.
    pub strike_armed: Option<u32>,
    /// Explosions still burning: map point, age in seconds, intercepted.
    pub blasts: Vec<([f32; 2], f32, bool)>,
}

impl Ui {
    pub fn new() -> Ui {
        Ui {
            screen: Screen::Menu,
            overlays: Vec::new(),
            screen_in: Tween::new(0.35),
            overlay_in: Tween::done(0.22),
            card: Spring::new(0.0),
            press: HashMap::new(),
            toggles: HashMap::new(),
            pressed: None,
            hits: Vec::new(),
            toast: None,
            insets: [0.0; 4],
            continue_line: None,
            saves: Vec::new(),
            saves_page: 0,
            delete_armed: None,
            research_tab: 0,
            research_pick: None,
            army_tab: 0,
            army_pick: 0,
            buy_step: 1,
            strike_armed: None,
            blasts: Vec::new(),
        }
    }

    pub fn go(&mut self, s: Screen) {
        self.screen = s;
        self.overlays.retain(|o| *o == Overlay::Update);
        self.screen_in = Tween::new(0.35);
    }

    pub fn push(&mut self, o: Overlay) {
        self.overlays.retain(|x| *x != o);
        self.overlays.push(o);
        self.overlay_in = Tween::new(0.22);
    }

    pub fn pop(&mut self) -> Option<Overlay> {
        let o = self.overlays.pop();
        self.overlay_in = Tween::done(0.22);
        o
    }

    pub fn top(&self) -> Option<Overlay> {
        self.overlays.last().copied()
    }

    pub fn toast(&mut self, text: impl Into<String>) {
        self.toast = Some(Toast {
            text: text.into(),
            age: 0.0,
        });
    }

    pub fn hit_test(&self, p: [f32; 2]) -> Option<&Hit> {
        // later hits are drawn on top
        self.hits.iter().rev().find(|h| {
            p[0] >= h.rect[0]
                && p[0] <= h.rect[0] + h.rect[2]
                && p[1] >= h.rect[1]
                && p[1] <= h.rect[1] + h.rect[3]
        })
    }

    pub fn set_pressed(&mut self, a: Option<Action>) {
        if let Some(p) = self.pressed {
            self.press
                .entry(p)
                .or_insert_with(|| Spring::snappy(1.0))
                .target = 1.0;
        }
        // backgrounds are not buttons: they must not shrink under a finger
        let a = a.filter(|a| !matches!(a, Action::Absorb | Action::Backdrop));
        self.pressed = a;
        if let Some(p) = a {
            self.press
                .entry(p)
                .or_insert_with(|| Spring::snappy(1.0))
                .target = 0.95;
        }
    }

    pub fn set_toggle(&mut self, a: Action, on: bool) {
        let s = self
            .toggles
            .entry(a)
            .or_insert_with(|| Spring::new(if on { 1.0 } else { 0.0 }));
        s.target = if on { 1.0 } else { 0.0 };
    }

    fn toggle_value(&self, a: Action, on: bool) -> f32 {
        self.toggles
            .get(&a)
            .map(|s| s.value)
            .unwrap_or(if on { 1.0 } else { 0.0 })
    }

    /// Advance animations; true while anything is still moving.
    pub fn tick(&mut self, dt: f32) -> bool {
        let mut busy = self.screen_in.step(dt) | self.overlay_in.step(dt) | self.card.step(dt);
        for s in self.press.values_mut() {
            busy |= s.step(dt);
        }
        for s in self.toggles.values_mut() {
            busy |= s.step(dt);
        }
        busy |= !self.blasts.is_empty();
        for b in &mut self.blasts {
            b.1 += dt;
        }
        self.blasts.retain(|b| b.1 < play_ui::BLAST_S);
        if let Some(t) = &mut self.toast {
            t.age += dt;
            busy = true;
            if t.age > TOAST_S {
                self.toast = None;
            }
        }
        busy
    }
}

impl Default for Ui {
    fn default() -> Self {
        Ui::new()
    }
}

impl Visual for Ui {
    fn press_scale(&self, a: Action) -> f32 {
        self.press.get(&a).map(|s| s.value).unwrap_or(1.0)
    }
}

/// Everything the screens need to read.
pub struct View<'a> {
    pub world: &'a World,
    pub session: Option<&'a Session>,
    pub settings: &'a Settings,
    pub updater: &'a crate::update::Updater,
    pub camera: &'a Camera,
    pub drawing: Option<&'a Drawing>,
    /// Logical screen size.
    pub size: [f32; 2],
    pub dpr: f32,
}

fn round_btn(icon: Icon, size: f32, a: Action) -> El {
    El::new(Style::default())
        .size(size, size)
        .center()
        .glass(size * 0.5)
        .on(a)
        .child(El::icon(icon, 22.0, 1.8, theme::TEXT))
}

pub(crate) fn primary_btn(icon: Icon, label: &str, h: f32, a: Action) -> El {
    El::row()
        .height(h)
        .center()
        .gap(10.0)
        .solid(theme::ACCENT, (h / 3.0).round())
        .shadow(28.0, 8.0, [0.24, 0.88, 0.77, 0.32])
        .on(a)
        .child(El::icon(icon, 24.0, 2.2, theme::ACCENT_INK))
        .child(El::text(
            label,
            if h >= 60.0 { 19.0 } else { 16.0 },
            800,
            theme::ACCENT_INK,
        ))
}

pub(crate) fn secondary_btn(icon: Icon, label: &str, h: f32, a: Action) -> El {
    El::row()
        .height(h)
        .center()
        .gap(9.0)
        .solid(theme::BUTTON, (h / 3.0).round())
        .border(1.0, theme::BUTTON_BORDER)
        .on(a)
        .child(El::icon(icon, 20.0, 1.8, theme::TEXT))
        .child(El::text(label, 15.0, 700, theme::TEXT))
}

pub(crate) fn full(size: [f32; 2]) -> El {
    El::new(Style {
        size: Size {
            width: length(size[0]),
            height: length(size[1]),
        },
        ..Default::default()
    })
}

/// Centred column of at most `max_w` logical px.
fn centered_width(size: [f32; 2], margin: f32, max_w: f32) -> (f32, f32) {
    let w = (size[0] - margin * 2.0).min(max_w);
    ((size[0] - w) * 0.5, w)
}

pub fn build_menu(ui: &Ui, v: &View) -> El {
    let [t, _, b, _] = ui.insets;
    let (left, w) = centered_width(v.size, 16.0, 440.0);
    let top_row = El::row()
        .abs(Some(t + 14.0), Some(20.0), None, Some(20.0))
        .style(|s| s.justify_content = JustifyContent::SPACE_BETWEEN)
        .child(
            El::row()
                .gap(12.0)
                .child(
                    El {
                        content: Content::Logo { size: 40.0 },
                        ..El::default()
                    }
                    .size(40.0, 40.0),
                )
                .child(El::text(tr("app.name"), 24.0, 800, theme::TEXT).spacing(-0.017)),
        )
        .child(round_btn(Icon::Sliders, 48.0, Action::OpenSettings));
    let cont = match &ui.continue_line {
        Some(l) => l.clone(),
        None => tr("menu.no_save").to_string(),
    };
    let cont = El::text(cont, 12.0, 600, theme::TEXT_DIM).centered_text();
    let slide = (1.0 - ui.screen_in.eased()) * 24.0;
    let panel = El::col()
        .abs(None, None, Some(b + 30.0 - slide), Some(left))
        .width(w)
        .glass(30.0)
        .pad(14.0, 14.0, 14.0, 14.0)
        .gap(12.0)
        .child(primary_btn(Icon::Play, tr("menu.play"), 66.0, Action::Play))
        .child(
            El::row()
                .gap(12.0)
                .child(secondary_btn(Icon::Edit, tr("menu.editor"), 58.0, Action::Editor).grow())
                .child(
                    secondary_btn(Icon::Flag, tr("menu.scenarios"), 58.0, Action::Scenarios).grow(),
                ),
        )
        .children(if ui.continue_line.is_some() {
            vec![El::row()
                .gap(12.0)
                .child(
                    secondary_btn(Icon::Play, tr("menu.continue"), 58.0, Action::Continue).grow(),
                )
                .child(secondary_btn(Icon::Save, tr("menu.load"), 58.0, Action::OpenSaves).grow())]
        } else {
            vec![]
        })
        .child(cont.style(|s| s.padding.top = length(2.0)));
    full(v.size).child(top_row).child(panel)
}

fn menu_gradients(layer: &mut Layer, size: [f32; 2], dpr: f32, a: f32) {
    let (w, h) = (size[0] * dpr, size[1] * dpr);
    let c = |al: f32| -> Rgba { [10.0 / 255.0, 16.0 / 255.0, 28.0 / 255.0, al * a] };
    layer
        .quads
        .push(Quad::gradient([0.0, 0.0, w, h * 0.26], c(0.72), c(0.0)));
    layer.quads.push(Quad::gradient(
        [0.0, h * 0.44, w, h * 0.34],
        c(0.0),
        c(0.94),
    ));
    layer.quads.push(Quad::solid(
        [0.0, h * 0.78, w, h * 0.22 + 1.0],
        0.0,
        c(0.94),
    ));
}

fn map_gradients(layer: &mut Layer, size: [f32; 2], dpr: f32) {
    let (w, h) = (size[0] * dpr, size[1] * dpr);
    let c = |al: f32| -> Rgba { [10.0 / 255.0, 16.0 / 255.0, 28.0 / 255.0, al] };
    layer
        .quads
        .push(Quad::gradient([0.0, 0.0, w, h * 0.18], c(0.6), c(0.0)));
    layer.quads.push(Quad::gradient(
        [0.0, h * 0.66, w, h * 0.34 + 1.0],
        c(0.0),
        c(0.7),
    ));
}

/// Compact text button; several share one row.
fn chip_btn(label: &str, a: Action) -> El {
    El::row()
        .height(40.0)
        .center()
        .grow()
        .solid(theme::BUTTON, 13.0)
        .border(1.0, theme::BUTTON_BORDER)
        .on(a)
        .child(El::text(label, 13.0, 700, theme::TEXT))
}

fn dock_btn(icon: Icon, label: &str, active: bool, a: Action) -> El {
    let fg = if active {
        theme::ACCENT_INK
    } else {
        theme::TEXT
    };
    let mut e = El::col()
        .size(64.0, 64.0)
        .center()
        .gap(4.0)
        .on(a)
        .child(El::icon(icon, 24.0, 2.0, fg))
        .child(El::text(label, 11.0, 700, fg));
    if active {
        e = e.solid(theme::ACCENT, 22.0);
    }
    e
}

pub fn build_map(ui: &Ui, v: &View) -> El {
    let s = v.session.expect("map screen needs a session");
    let [t, _, b, _] = ui.insets;
    // top-left plate: country chip, name, era
    let (chip, name, sub): (Rgba, String, String) = match s.active {
        Some(c) => {
            let n = s.country_provinces.get(c as usize).copied().unwrap_or(0) as usize;
            (
                rgb8(s.state.countries[c as usize].color, 1.0),
                s.country_name(c).to_string(),
                trf(
                    "plate.provinces",
                    &[
                        &match &s.play {
                            Some(p) => trf("plate.year", &[&p.year().to_string()]),
                            None => s.era.clone(),
                        },
                        &format!("{n} {}", provinces_word(n)),
                    ],
                ),
            )
        }
        None => (
            [1.0, 1.0, 1.0, 0.10],
            match s.mode {
                Mode::Editor => tr("mode.editor").to_string(),
                Mode::Play => tr("plate.choose").to_string(),
            },
            match s.mode {
                Mode::Editor => tr("plate.editor_sub").to_string(),
                Mode::Play => tr("plate.choose_sub").to_string(),
            },
        ),
    };
    let plate = El::row()
        .height(52.0)
        .glass(26.0)
        .pad(0.0, 20.0, 0.0, 8.0)
        .gap(12.0)
        .style(|st| st.max_size.width = length(v.size[0] - 16.0 - 16.0 - 52.0 - 12.0))
        .child(
            El::new(Style::default())
                .size(36.0, 36.0)
                .solid(chip, 18.0)
                .border(2.0, [1.0, 1.0, 1.0, 0.7]),
        )
        .child(
            El::col()
                .style(|st| st.flex_shrink = 1.0)
                .child(El::text(name, 16.0, 800, theme::TEXT))
                .child(El::text(sub, 11.0, 600, theme::TEXT_DIM)),
        );
    let top = El::row()
        .abs(Some(t + 12.0), Some(16.0), None, Some(16.0))
        .style(|st| {
            st.justify_content = JustifyContent::SPACE_BETWEEN;
            st.align_items = AlignItems::START;
        })
        .child(plate)
        .child(
            El::col()
                .gap(12.0)
                .style(|st| st.align_items = AlignItems::END)
                .child(round_btn(Icon::Pause, 52.0, Action::Pause))
                .children(if s.mode == Mode::Editor {
                    vec![
                        round_btn(Icon::Undo, 44.0, Action::Undo).disabled(!s.history.can_undo()),
                        round_btn(Icon::Redo, 44.0, Action::Redo).disabled(!s.history.can_redo()),
                    ]
                } else if s.play.is_some() {
                    vec![play_ui::speed_button(s.speed)]
                } else {
                    vec![]
                }),
        );

    let mut root = full(v.size).child(top);
    if let Some(p) = play_ui::resource_plate(ui, v) {
        root = root.child(p);
    }
    if let Some(b) = play_ui::stance_buttons(ui, v) {
        root = root.child(b);
    }

    if s.mode == Mode::Editor && s.selected.is_none() && s.tool == Tool::Paint {
        let (left, w) = centered_width(v.size, 16.0, 440.0);
        let mut bar = El::row().gap(8.0);
        if s.active.is_some() {
            bar = bar.child(chip_btn(tr("editor.other"), Action::PickCountry));
        }
        bar = bar.child(chip_btn(tr("editor.reset"), Action::ResetMap));
        root = root.child(
            El::col()
                .glass(20.0)
                .pad(10.0, 10.0, 10.0, 10.0)
                .gap(8.0)
                .on(Action::Absorb)
                .child(
                    El::text(
                        tr(if s.active.is_some() {
                            "editor.tap_regions"
                        } else {
                            "editor.pick"
                        }),
                        12.0,
                        600,
                        theme::TEXT_DIM,
                    )
                    .centered_text()
                    .wrap(),
                )
                .child(bar)
                .abs(None, None, Some(b + 112.0), Some(left))
                .width(w),
        );
    }

    // province card
    if let Some(p) = s.selected {
        let k = ui.card.value.clamp(0.0, 1.2);
        let prov = &v.world.pack.provinces[p as usize];
        let owner = s.owner_of(p);
        let owner_name = if owner == NO_COUNTRY {
            tr("card.unowned").to_string()
        } else {
            s.country_name(owner).to_string()
        };
        let area = trf("card.area", &[&group_digits(prov.area_km2.round() as u64)]);
        // the owner's army, while a game is running
        let army = s
            .play
            .as_ref()
            .and_then(|play| play.forces.get(owner as usize))
            .map(play_ui::army_line);
        let (icon, hint) = match (s.mode, s.tool) {
            (Mode::Editor, Tool::Paint) => (Icon::Brush, tr("card.hint_paint").to_string()),
            (Mode::Editor, _) => (Icon::Cursor, format!("{owner_name} · {area}")),
            (Mode::Play, _) => (
                Icon::Flag,
                match &army {
                    Some(a) => {
                        format!("{owner_name} · {area}\n{}\n{a}", region_line(v.world, s, p))
                    }
                    None => format!("{owner_name} · {area}"),
                },
            ),
        };
        let mut card = El::col()
            .glass(22.0)
            .pad(14.0, 8.0, 14.0, 16.0)
            .gap(12.0)
            .on(Action::Absorb)
            .child(
                El::row()
                    .gap(14.0)
                    .child(
                        El::new(Style::default())
                            .size(42.0, 42.0)
                            .center()
                            .solid([0.24, 0.88, 0.77, 0.14], 14.0)
                            .child(El::icon(icon, 24.0, 2.0, theme::ACCENT)),
                    )
                    .child(
                        El::col()
                            .grow()
                            .child(El::text(prov.name.clone(), 15.0, 800, theme::TEXT).wrap())
                            .child(
                                El::text(hint, 12.0, 600, theme::TEXT_DIM)
                                    .wrap()
                                    .style(|st| st.margin.top = length(2.0)),
                            ),
                    )
                    .child(
                        El::new(Style::default())
                            .size(44.0, 44.0)
                            .center()
                            .on(Action::CloseCard)
                            .child(El::icon(Icon::Close, 20.0, 1.8, theme::TEXT_DIM)),
                    ),
            );
        let can_choose = s.mode == Mode::Editor || s.play.is_none();
        if owner != NO_COUNTRY && s.active != Some(owner) && can_choose {
            let label = match s.mode {
                Mode::Editor => tr("card.paint_as").to_string(),
                Mode::Play => trf("card.play_as", &[&owner_name]),
            };
            card = card.child(
                El::row()
                    .height(44.0)
                    .center()
                    .gap(8.0)
                    .style(|st| st.margin.right = length(8.0))
                    .solid(theme::ACCENT, 14.0)
                    .on(Action::MakeActive)
                    .child(El::icon(
                        if s.mode == Mode::Editor {
                            Icon::Brush
                        } else {
                            Icon::Flag
                        },
                        18.0,
                        2.0,
                        theme::ACCENT_INK,
                    ))
                    .child(El::text(label, 14.0, 800, theme::ACCENT_INK)),
            );
        } else if owner != NO_COUNTRY && s.active == Some(owner) {
            card = card.child(
                El::row()
                    .gap(8.0)
                    .child(El::icon(Icon::Check, 16.0, 2.2, theme::ACCENT))
                    .child(El::text(tr("card.active"), 12.0, 700, theme::ACCENT)),
            );
        }
        if let Some(play) = &s.play {
            if let Some(a) = play.alliance_of(owner) {
                card = card.child(El::text(
                    trf("ally.member", &[&a.name]),
                    12.0,
                    700,
                    theme::ACCENT,
                ));
            }
            if owner != NO_COUNTRY && owner != play.player {
                let allied = play.allied(play.player, owner);
                let (label, action, color, ink) = if allied {
                    (
                        tr("ally.leave"),
                        Action::LeaveAlliance,
                        theme::BUTTON,
                        theme::TEXT,
                    )
                } else if play.at_war(play.player, owner) {
                    (
                        tr("war.offer_peace"),
                        Action::OfferPeace,
                        theme::BUTTON,
                        theme::TEXT,
                    )
                } else {
                    (
                        tr("war.declare"),
                        Action::DeclareWar,
                        theme::DANGER,
                        [0.16, 0.03, 0.02, 1.0],
                    )
                };
                card = card.child(
                    El::row()
                        .height(44.0)
                        .center()
                        .style(|st| st.margin.right = length(8.0))
                        .solid(color, 14.0)
                        .on(action)
                        .child(El::text(label, 14.0, 800, ink)),
                );
                if !allied && !play.at_war(play.player, owner) {
                    card = card.child(
                        El::row()
                            .height(44.0)
                            .center()
                            .style(|st| st.margin.right = length(8.0))
                            .solid(theme::BUTTON, 14.0)
                            .on(Action::OfferAlliance)
                            .child(El::text(tr("ally.offer"), 14.0, 800, theme::TEXT)),
                    );
                }
            }
        }
        if let Some(play) = &s.play {
            if let Some(tools) = play_ui::site_buttons(ui, play, p, owner) {
                card = card.child(tools);
            }
        }
        if s.mode == Mode::Editor {
            let mut tools = El::row().gap(6.0).style(|st| st.margin.right = length(8.0));
            tools = tools.child(chip_btn(tr("editor.new_country"), Action::NewCountry));
            if owner != NO_COUNTRY {
                tools = tools
                    .child(chip_btn(tr("editor.rename"), Action::Rename))
                    .child(chip_btn(tr("editor.color"), Action::CycleColor));
                if s.active.is_some() && s.active != Some(owner) {
                    tools = tools.child(chip_btn(tr("editor.annex"), Action::Annex));
                }
            }
            card = card.child(tools);
        }
        let (left, w) = centered_width(v.size, 16.0, 440.0);
        root = root.child(
            card.abs(None, None, Some(b + 112.0 - (1.0 - k) * 30.0), Some(left))
                .width(w)
                .opacity(k.clamp(0.0, 1.0)),
        );
    }

    // dock
    let select = (
        Icon::Cursor,
        tr("dock.select"),
        s.tool == Tool::Select,
        Action::ToolSelect,
    );
    let wave = (
        Icon::Wave,
        match s.mode {
            Mode::Editor => tr("dock.strip"),
            Mode::Play => tr("dock.wave"),
        },
        s.tool == Tool::Wave,
        Action::ToolWave,
    );
    let width = (
        Icon::Sliders,
        play_ui::brush_label(s.brush),
        false,
        Action::CycleBrush,
    );
    let layers = (Icon::Layers, tr("dock.layers"), false, Action::ToolLayers);
    let menu = (Icon::Menu, tr("dock.menu"), false, Action::Pause);
    let tools: Vec<(Icon, &str, bool, Action)> = match s.mode {
        Mode::Editor => {
            let paint = (
                Icon::Brush,
                tr("dock.paint"),
                s.tool == Tool::Paint,
                Action::ToolPaint,
            );
            if s.tool == Tool::Wave {
                vec![select, paint, wave, width, menu]
            } else {
                vec![select, paint, wave, layers, menu]
            }
        }
        Mode::Play => vec![
            select,
            wave,
            (Icon::Flag, tr("dock.army"), false, Action::OpenArmy),
            (Icon::Grid, tr("dock.science"), false, Action::OpenScience),
            menu,
        ],
    };
    let n = tools.len() as f32;
    let dock_w = 64.0 * n + 4.0 * (n - 1.0) + 12.0;
    let slide = (1.0 - ui.screen_in.eased()) * 30.0;
    let dock = El::row()
        .abs(
            None,
            None,
            Some(b + 28.0 - slide),
            Some((v.size[0] - dock_w) * 0.5),
        )
        .glass(34.0)
        .pad(6.0, 6.0, 6.0, 6.0)
        .gap(4.0)
        .children(
            tools
                .into_iter()
                .map(|(i, l, a, act)| dock_btn(i, l, a, act)),
        );
    root.child(dock)
}

pub(crate) fn backdrop(size: [f32; 2], a: f32) -> El {
    full(size)
        .abs(Some(0.0), None, None, Some(0.0))
        .solid([5.0 / 255.0, 8.0 / 255.0, 15.0 / 255.0, 0.55 * a], 0.0)
        .on(Action::Backdrop)
}

pub(crate) fn sheet(size: [f32; 2], max_w: f32, k: f32) -> (El, f32, f32) {
    let (left, w) = centered_width(size, 24.0, max_w);
    let e = El::col()
        .glass(28.0)
        .pad(20.0, 20.0, 20.0, 20.0)
        .gap(10.0)
        .on(Action::Absorb)
        .width(w)
        .opacity(k);
    (e, left, w)
}

pub(crate) fn title(t: &str) -> El {
    El::text(t, 20.0, 800, theme::TEXT)
        .centered_text()
        .style(|s| s.margin.bottom = length(4.0))
}

fn saves_sheet(ui: &Ui, v: &View, k: f32) -> El {
    let (sh, left, _) = sheet(v.size, 400.0, k);
    let mut sh = sh.child(title(tr("saves.title")));
    if ui.saves.is_empty() {
        sh = sh.child(El::text(tr("menu.no_save"), 13.0, 600, theme::TEXT_DIM).centered_text());
    }
    let pages = ui.saves.len().div_ceil(SAVES_PER_PAGE).max(1);
    let page = (ui.saves_page as usize).min(pages - 1);
    let first = page * SAVES_PER_PAGE;
    for (i, row) in ui.saves.iter().enumerate().skip(first).take(SAVES_PER_PAGE) {
        let i = i as u16;
        let armed = ui.delete_armed == Some(i);
        sh = sh.child(
            El::row()
                .gap(8.0)
                .child(
                    El::col()
                        .pad(9.0, 14.0, 9.0, 14.0)
                        .gap(2.0)
                        .solid(theme::BUTTON, 16.0)
                        .border(1.0, theme::BUTTON_BORDER)
                        .on(Action::LoadSave(i))
                        .grow()
                        .child(El::text(&row.name, 14.0, 800, theme::TEXT))
                        .child(El::text(&row.detail, 11.0, 600, theme::TEXT_DIM)),
                )
                .child(
                    El::new(Style::default())
                        .size(48.0, 48.0)
                        .center()
                        .solid(theme::BUTTON, 16.0)
                        .border(1.0, theme::BUTTON_BORDER)
                        .on(Action::DeleteSave(i))
                        .child(El::icon(
                            if armed { Icon::Check } else { Icon::Close },
                            20.0,
                            1.8,
                            if armed {
                                theme::ACCENT
                            } else {
                                theme::TEXT_DIM
                            },
                        )),
                ),
        );
    }
    if pages > 1 {
        sh = sh.child(
            El::row()
                .gap(12.0)
                .child(
                    secondary_btn(
                        Icon::ChevronLeft,
                        tr("saves.newer"),
                        44.0,
                        Action::SavesPage(page.saturating_sub(1) as u16),
                    )
                    .grow(),
                )
                .child(
                    secondary_btn(
                        Icon::Chevron,
                        tr("saves.older"),
                        44.0,
                        Action::SavesPage((page + 1).min(pages - 1) as u16),
                    )
                    .grow(),
                ),
        );
    }
    sh = sh.child(primary_btn(
        Icon::Close,
        tr("settings.close"),
        48.0,
        Action::CloseSaves,
    ));
    let top = ui.insets[0] + 16.0 + (1.0 - k) * 20.0;
    full(v.size)
        .child(backdrop(v.size, k))
        .child(sh.abs(Some(top), None, None, Some(left)))
}

/// What the owner would lose with this region, in percent of the country.
fn region_line(world: &World, s: &Session, province: u32) -> String {
    let owner = s.owner_of(province);
    let mut all = tidemark_core::military::Worth::default();
    for (p, &o) in s.state.owners.iter().enumerate() {
        if o == owner {
            if let Some(&w) = world.worth.get(p) {
                all.add(w);
            }
        }
    }
    let Some(&w) = world.worth.get(province as usize) else {
        return String::new();
    };
    let part = all.split_off(w);
    let percent = |x: f32| {
        let p = x * 100.0;
        if p > 0.0 && p < 1.0 {
            "<1".to_string()
        } else {
            format!("{p:.0}")
        }
    };
    trf(
        "card.region",
        &[
            &percent(part.people),
            &percent(part.wealth),
            &percent(part.oil),
            &percent(part.power),
        ],
    )
}

fn switch(ui: &Ui, a: Action, on: bool) -> El {
    let t = ui.toggle_value(a, on);
    let mix = |x: f32, y: f32| x + (y - x) * t;
    let bg = [
        mix(1.0, theme::ACCENT[0]),
        mix(1.0, theme::ACCENT[1]),
        mix(1.0, theme::ACCENT[2]),
        mix(0.14, 1.0),
    ];
    El::row()
        .size(48.0, 28.0)
        .solid(bg, 14.0)
        .pad(0.0, 3.0, 0.0, 3.0 + 20.0 * t)
        .child(
            El::new(Style::default())
                .size(22.0, 22.0)
                .solid([1.0, 1.0, 1.0, 1.0], 11.0)
                .shadow(6.0, 1.0, [0.0, 0.0, 0.0, 0.3]),
        )
}

fn toggle_row(ui: &Ui, label: &str, a: Action, on: bool) -> El {
    El::row()
        .height(52.0)
        .pad(0.0, 14.0, 0.0, 16.0)
        .solid(theme::BUTTON, 16.0)
        .style(|s| s.justify_content = JustifyContent::SPACE_BETWEEN)
        .on(a)
        .child(El::text(label, 15.0, 700, theme::TEXT).style(|s| s.flex_shrink = 1.0))
        .child(switch(ui, a, on))
}

pub fn build_overlay(ui: &Ui, v: &View, o: Overlay) -> El {
    let k = if ui.top() == Some(o) {
        ui.overlay_in.eased()
    } else {
        1.0
    };
    let [_, _, b, _] = ui.insets;
    let mut root = full(v.size);
    match o {
        Overlay::Scenarios => {
            root = play_ui::scenarios_sheet(ui, v, k);
        }
        Overlay::Saves => {
            root = saves_sheet(ui, v, k);
        }
        Overlay::Outcome => {
            root = play_ui::outcome_sheet(ui, v, k);
        }
        Overlay::Army => {
            root = army_ui::army_screen(ui, v, k);
        }
        Overlay::Science => {
            root = research_ui::research_screen(ui, v, k);
        }
        Overlay::Pause => {
            let (sh, left, _) = sheet(v.size, 360.0, k);
            let sh = sh
                .child(title(tr("pause.title")))
                .child(primary_btn(
                    Icon::Play,
                    tr("pause.resume"),
                    56.0,
                    Action::Resume,
                ))
                .child(secondary_btn(
                    Icon::Save,
                    tr("pause.save"),
                    52.0,
                    Action::Save,
                ))
                .child(secondary_btn(
                    Icon::Download,
                    tr("menu.load"),
                    52.0,
                    Action::OpenSaves,
                ))
                .child(secondary_btn(
                    Icon::Sliders,
                    tr("pause.settings"),
                    52.0,
                    Action::OpenSettings,
                ))
                .children(if v.session.is_some_and(|s| s.mode == Mode::Editor) {
                    vec![
                        secondary_btn(Icon::Layers, tr("editor.export"), 52.0, Action::ExportMap),
                        secondary_btn(Icon::Download, tr("editor.import"), 52.0, Action::ImportMap),
                    ]
                } else {
                    vec![]
                })
                .child(secondary_btn(
                    Icon::Home,
                    tr("pause.exit"),
                    52.0,
                    Action::ExitToMenu,
                ));
            let top = (v.size[1] * 0.5 - 230.0 + (1.0 - k) * 20.0).max(ui.insets[0] + 12.0);
            root = root
                .child(backdrop(v.size, k))
                .child(sh.abs(Some(top), None, None, Some(left)));
        }
        Overlay::Settings => {
            let s = v.settings;
            let (sh, left, _) = sheet(v.size, 380.0, k);
            let sh = sh
                .child(title(tr("settings.title")))
                .child(toggle_row(
                    ui,
                    tr("settings.labels"),
                    Action::ToggleLabels,
                    s.show_labels,
                ))
                .child(toggle_row(
                    ui,
                    tr("settings.prov_borders"),
                    Action::ToggleProvinceBorders,
                    s.show_province_borders,
                ))
                .child(toggle_row(
                    ui,
                    tr("settings.hints"),
                    Action::ToggleHints,
                    !s.hints_seen,
                ))
                .child(toggle_row(
                    ui,
                    tr("settings.sound"),
                    Action::ToggleSound,
                    s.sound,
                ))
                .child(
                    El::row()
                        .height(52.0)
                        .pad(0.0, 14.0, 0.0, 16.0)
                        .solid(theme::BUTTON, 16.0)
                        .style(|s| s.justify_content = JustifyContent::SPACE_BETWEEN)
                        .on(Action::OpenAbout)
                        .child(El::text(tr("settings.about"), 15.0, 700, theme::TEXT))
                        .child(El::icon(Icon::Chevron, 20.0, 1.8, theme::TEXT_DIM)),
                )
                .child(
                    primary_btn(
                        Icon::Check,
                        tr("settings.close"),
                        52.0,
                        Action::CloseSettings,
                    )
                    .style(|s| s.margin.top = length(6.0)),
                );
            let top = (v.size[1] * 0.5 - 230.0 + (1.0 - k) * 20.0).max(ui.insets[0] + 12.0);
            root = root
                .child(backdrop(v.size, k))
                .child(sh.abs(Some(top), None, None, Some(left)));
        }
        Overlay::About => {
            let (sh, left, _) = sheet(v.size, 380.0, k);
            let mut sh = sh
                .child(title(tr("about.title")))
                .child(El::text(tr("about.approx"), 13.0, 600, theme::TEXT_DIM).wrap());
            for line in &v.world.pack.attribution {
                sh = sh.child(El::text(format!("• {line}"), 13.0, 600, theme::TEXT).wrap());
            }
            sh = sh.child(El::text(
                format!("Tidemark {}", crate::version()),
                12.0,
                600,
                theme::TEXT_DIM,
            ));
            sh = sh.child(
                primary_btn(Icon::Check, tr("settings.close"), 52.0, Action::CloseAbout)
                    .style(|s| s.margin.top = length(6.0)),
            );
            let top = (v.size[1] * 0.5 - 220.0).max(ui.insets[0] + 12.0);
            root = root
                .child(backdrop(v.size, k))
                .child(sh.abs(Some(top), None, None, Some(left)));
        }
        Overlay::Layers => {
            let s = v.settings;
            let (left, w) = centered_width(v.size, 16.0, 420.0);
            let sh = El::col()
                .glass(24.0)
                .pad(16.0, 16.0, 16.0, 16.0)
                .gap(10.0)
                .width(w)
                .opacity(k)
                .on(Action::Absorb)
                .child(El::text(tr("layers.title"), 16.0, 800, theme::TEXT))
                .child(toggle_row(
                    ui,
                    tr("settings.labels"),
                    Action::ToggleLabels,
                    s.show_labels,
                ))
                .child(toggle_row(
                    ui,
                    tr("settings.prov_borders"),
                    Action::ToggleProvinceBorders,
                    s.show_province_borders,
                ));
            root = root
                .child(
                    full(v.size)
                        .abs(Some(0.0), None, None, Some(0.0))
                        .on(Action::CloseLayers),
                )
                .child(sh.abs(None, None, Some(b + 112.0 - (1.0 - k) * 16.0), Some(left)));
        }
        Overlay::Update => {
            use crate::update::State;
            let u = v.updater;
            let name = u
                .manifest()
                .map(|m| m.version_name.clone())
                .unwrap_or_default();
            let (sh, left, _) = sheet(v.size, 380.0, k);
            let mut sh = sh
                .child(
                    El::row()
                        .gap(12.0)
                        .child(
                            El::new(Style::default())
                                .size(42.0, 42.0)
                                .center()
                                .solid([0.24, 0.88, 0.77, 0.14], 14.0)
                                .child(El::icon(Icon::Download, 24.0, 2.0, theme::ACCENT)),
                        )
                        .child(
                            El::text(tr("update.title"), 18.0, 800, theme::TEXT)
                                .wrap()
                                .grow(),
                        ),
                )
                .child(El::text(trf("update.body", &[&name]), 14.0, 600, theme::TEXT_DIM).wrap());
            if let Some(m) = u.manifest() {
                if !m.notes.is_empty() {
                    sh = sh.child(El::text(m.notes.clone(), 13.0, 600, theme::TEXT_DIM).wrap());
                }
            }
            if let State::Downloading { done, total, .. } = &u.state {
                let frac = if *total > 0 {
                    (*done as f32 / *total as f32).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let pct = if *total > 0 {
                    format!("{:.0}%", frac * 100.0)
                } else {
                    format!("{:.1} МБ", *done as f32 / 1048576.0)
                };
                sh = sh
                    .child(
                        El::row()
                            .height(8.0)
                            .solid([1.0, 1.0, 1.0, 0.12], 4.0)
                            .style(|s| s.margin.top = length(6.0))
                            .child(
                                El::new(Style::default())
                                    .height(8.0)
                                    .solid(theme::ACCENT, 4.0)
                                    .style(|s| s.size.width = percent(frac.max(0.03))),
                            ),
                    )
                    .child(El::text(
                        trf("update.downloading", &[&pct]),
                        13.0,
                        700,
                        theme::TEXT_DIM,
                    ));
            } else {
                let ready = matches!(u.state, State::Ready { .. });
                sh = sh.child(
                    El::row()
                        .gap(12.0)
                        .style(|s| s.margin.top = length(6.0))
                        .child(
                            secondary_btn(
                                Icon::Close,
                                tr("update.later"),
                                52.0,
                                Action::UpdateLater,
                            )
                            .grow(),
                        )
                        .child(
                            primary_btn(
                                Icon::Download,
                                if ready {
                                    tr("update.install")
                                } else {
                                    tr("update.now")
                                },
                                52.0,
                                Action::UpdateNow,
                            )
                            .grow(),
                        ),
                );
            }
            let top = (v.size[1] * 0.5 - 150.0 + (1.0 - k) * 20.0).max(ui.insets[0] + 12.0);
            root = root
                .child(backdrop(v.size, k))
                .child(sh.abs(Some(top), None, None, Some(left)));
        }
        Overlay::Hints(step) => {
            let editor = v.session.map(|s| s.mode == Mode::Editor).unwrap_or(true);
            let text = match step {
                0 => tr("hint.1"),
                1 => tr("hint.2"),
                _ => {
                    if editor {
                        tr("hint.3_editor")
                    } else {
                        tr("hint.3_play")
                    }
                }
            };
            let last = step >= 2;
            // keep clear of the undo/redo column on the right in the editor
            let (left, w) = if editor {
                (16.0, (v.size[0] - 16.0 - 16.0 - 44.0 - 12.0).min(420.0))
            } else {
                centered_width(v.size, 16.0, 420.0)
            };
            let dots = El::row().gap(6.0).children((0..3u8).map(|i| {
                let on = i == step;
                El::new(Style::default())
                    .size(if on { 18.0 } else { 6.0 }, 6.0)
                    .solid(
                        if on {
                            theme::ACCENT
                        } else {
                            [1.0, 1.0, 1.0, 0.25]
                        },
                        3.0,
                    )
            }));
            let sh = El::col()
                .glass(24.0)
                .pad(18.0, 18.0, 16.0, 18.0)
                .gap(14.0)
                .width(w)
                .opacity(k)
                .border(1.0, [0.24, 0.88, 0.77, 0.35])
                .on(Action::Absorb)
                .child(
                    El::row()
                        .gap(12.0)
                        .style(|s| s.align_items = AlignItems::START)
                        .child(El::icon(Icon::Info, 22.0, 1.8, theme::ACCENT))
                        .child(El::text(text, 14.0, 600, theme::TEXT).wrap().grow()),
                )
                .child(
                    El::row()
                        .style(|s| s.justify_content = JustifyContent::SPACE_BETWEEN)
                        .child(dots)
                        .child(
                            El::row()
                                .gap(8.0)
                                .children(if last {
                                    vec![]
                                } else {
                                    vec![El::row()
                                        .height(40.0)
                                        .pad(0.0, 12.0, 0.0, 12.0)
                                        .center()
                                        .on(Action::HintSkip)
                                        .child(El::text(
                                            tr("hint.skip"),
                                            13.0,
                                            700,
                                            theme::TEXT_DIM,
                                        ))]
                                })
                                .child(
                                    El::row()
                                        .height(40.0)
                                        .pad(0.0, 16.0, 0.0, 16.0)
                                        .center()
                                        .solid(theme::ACCENT, 14.0)
                                        .on(Action::HintNext)
                                        .child(El::text(
                                            if last {
                                                tr("hint.done")
                                            } else {
                                                tr("hint.next")
                                            },
                                            13.0,
                                            800,
                                            theme::ACCENT_INK,
                                        )),
                                ),
                        ),
                );
            // at the top, under the plate: the province card and the dock stay visible
            let top = ui.insets[0] + 76.0 - (1.0 - k) * 16.0;
            root = root.child(sh.abs(Some(top), None, None, Some(left)));
        }
    }
    root
}

/// Build all UI layers for the frame and collect clickable regions.
pub fn build_layers(
    ui: &mut Ui,
    v: &View,
    text: &mut TextSys,
    icons: &mut IconCache,
) -> Vec<Layer> {
    let mut layers: Vec<Layer> = (0..crate::ui::LAYERS).map(|_| Layer::default()).collect();
    let mut hits = Vec::new();
    let fade = ui.screen_in.eased();
    match ui.screen {
        Screen::Menu => {
            menu_gradients(&mut layers[0], v.size, v.dpr, 1.0);
            let root = build_menu(ui, v);
            layout::render(
                &root,
                [0.0, 0.0],
                v.size,
                v.dpr,
                fade,
                text,
                icons,
                ui,
                &mut layers[0],
                &mut hits,
            );
        }
        Screen::Map => {
            map_gradients(&mut layers[0], v.size, v.dpr);
            play_ui::draw_strokes(v, &mut layers[0]);
            if let Some(numbers) = play_ui::war_numbers(ui, v) {
                // not interactive: its hit areas are thrown away
                layout::render(
                    &numbers,
                    [0.0, 0.0],
                    v.size,
                    v.dpr,
                    fade,
                    text,
                    icons,
                    ui,
                    &mut layers[0],
                    &mut Vec::new(),
                );
            }
            if v.session.is_some() {
                let root = build_map(ui, v);
                layout::render(
                    &root,
                    [0.0, 0.0],
                    v.size,
                    v.dpr,
                    fade,
                    text,
                    icons,
                    ui,
                    &mut layers[0],
                    &mut hits,
                );
            }
        }
    }
    // overlays: only the top one is interactive
    let n = ui.overlays.len();
    for (i, o) in ui.overlays.clone().into_iter().enumerate() {
        let root = build_overlay(ui, v, o);
        let mut h = Vec::new();
        let li = (1 + i).min(2);
        layout::render(
            &root,
            [0.0, 0.0],
            v.size,
            v.dpr,
            1.0,
            text,
            icons,
            ui,
            &mut layers[li],
            &mut h,
        );
        if i + 1 == n {
            // hints are not modal: the map HUD under them stays usable
            if !matches!(o, Overlay::Hints(_)) {
                hits.clear();
            }
            hits.extend(h);
        }
    }
    // below the power plate while a game is running
    let playing = ui.screen == Screen::Map && v.session.is_some_and(|s| s.play.is_some());
    let toast_top = if playing { 190.0 } else { 76.0 };
    if let Some(t) = &ui.toast {
        let a = (t.age / 0.18)
            .min(1.0)
            .min(((TOAST_S - t.age) / 0.3).clamp(0.0, 1.0));
        let pill = El::row()
            .glass(20.0)
            .pad(10.0, 18.0, 10.0, 18.0)
            .style(|s| s.max_size.width = length(v.size[0] - 48.0))
            .child(
                El::text(t.text.clone(), 13.0, 700, theme::TEXT)
                    .wrap()
                    .style(|s| {
                        s.flex_shrink = 1.0;
                        s.min_size.width = length(0.0);
                    }),
            );
        let root = full(v.size).child(
            El::row()
                .abs(
                    Some(ui.insets[0] + toast_top - (1.0 - a) * 10.0),
                    Some(0.0),
                    None,
                    Some(0.0),
                )
                .style(|s| s.justify_content = JustifyContent::CENTER)
                .child(pill),
        );
        let mut h = Vec::new();
        layout::render(
            &root,
            [0.0, 0.0],
            v.size,
            v.dpr,
            a,
            text,
            icons,
            ui,
            &mut layers[3],
            &mut h,
        );
    }
    ui.hits = hits;
    layers
}
