//! Play-mode UI: power plate, scenario list, game result, the line under the
//! finger and the wave front.

use taffy::prelude::*;
use tidemark_core::rules::{self, Difficulty, Goal, Outcome};
use tidemark_core::scenario::SCENARIOS;

use crate::actions::Action;
use crate::app_play::BRUSH_PX;
use crate::screens::{backdrop, primary_btn, secondary_btn, sheet, title, Ui, View};
use crate::strings::{tr, trf};
use crate::ui::icons::Icon;
use crate::ui::layout::El;
use crate::ui::{theme, Layer, Quad};

fn difficulty_name(d: Difficulty) -> &'static str {
    tr(match d {
        Difficulty::Easy => "difficulty.easy",
        Difficulty::Normal => "difficulty.normal",
        Difficulty::Hard => "difficulty.hard",
    })
}

/// "Power 240 / 900" with a bar and the goal, shown under the country plate.
pub fn power_plate(ui: &Ui, v: &View) -> Option<El> {
    let s = v.session?;
    let play = s.play.as_ref()?;
    let c = play.player as usize;
    let area = s.country_area.get(c).copied().unwrap_or(0.0);
    let power = play.power.get(c).copied().unwrap_or(0.0);
    let cap = rules::capacity(area);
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
    let w = 210.0;
    let bar_w = w - 28.0;
    let fill = (power / cap).clamp(0.0, 1.0) * bar_w;
    let bar = El::row()
        .size(bar_w, 6.0)
        .solid([1.0, 1.0, 1.0, 0.12], 3.0)
        .child(
            El::new(Style::default())
                .size(fill.max(6.0), 6.0)
                .solid(theme::ACCENT, 3.0),
        );
    Some(
        El::col()
            .abs(Some(ui.insets[0] + 72.0), None, None, Some(16.0))
            .width(w)
            .glass(18.0)
            .pad(10.0, 14.0, 10.0, 14.0)
            .gap(6.0)
            .child(El::text(
                trf(
                    "play.power",
                    &[
                        &(power as u32).to_string(),
                        &(cap as u32).to_string(),
                        &(rules::income(area) as u32).to_string(),
                    ],
                ),
                12.0,
                800,
                theme::TEXT,
            ))
            .child(bar)
            .child(El::text(goal, 11.0, 600, theme::TEXT_DIM).wrap()),
    )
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
    full_with(
        v,
        backdrop(v.size, k),
        sh.abs(Some(top), None, None, Some(left)),
    )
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
    full_with(
        v,
        backdrop(v.size, k),
        sh.abs(Some(top), None, None, Some(left)),
    )
}

fn full_with(v: &View, a: El, b: El) -> El {
    crate::screens::full(v.size).child(a).child(b)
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

/// The line under the finger and the glowing wave fronts, drawn under the HUD.
pub fn draw_strokes(v: &View, layer: &mut Layer) {
    let d = v.dpr;
    let a = theme::ACCENT;
    let with = |alpha: f32| [a[0], a[1], a[2], alpha];
    for w in v.waves {
        let pts: Vec<[f32; 2]> = w.points.iter().map(|&p| v.camera.to_screen(p)).collect();
        let total: f32 = pts
            .windows(2)
            .map(|s| (s[1][0] - s[0][0]).hypot(s[1][1] - s[0][1]))
            .sum();
        let r = w.width * v.camera.zoom * 0.5;
        let head = total * w.t.min(1.0);
        let fade = ((1.15 - w.t) / 0.15).clamp(0.0, 1.0);
        let mut front = None;
        walk(&pts, 6.0 * d, |p, at| {
            if at <= head {
                front = Some(p);
            }
        });
        if let Some(p) = front {
            dot(layer, p, r * 1.25, with(0.16 * fade));
            dot(layer, p, r * 0.75, with(0.30 * fade));
            dot(layer, p, r * 0.28, [1.0, 1.0, 1.0, 0.75 * fade]);
        }
    }
    let Some(line) = v.drawing else { return };
    // dashed path of the finger
    walk(&line.points, 9.0 * d, |p, _| {
        dot(layer, p, 2.6 * d, with(0.95))
    });
    if let Some(&tip) = line.points.last() {
        let brush = v.session.map(|s| s.brush).unwrap_or(1).min(2) as usize;
        let r = BRUSH_PX[brush] * d * 0.5;
        let mut ring = Quad::solid([tip[0] - r, tip[1] - r, r * 2.0, r * 2.0], r, with(0.18));
        ring.params[1] = 2.0 * d;
        ring.border = with(1.0);
        layer.quads.push(ring);
    }
}
