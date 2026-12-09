//! Map labels: country names (spaced capitals) and province names that
//! appear when zoomed in. Greedy collision avoidance by priority.

use tidemark_core::pack::NO_COUNTRY;
use tidemark_core::projection::WORLD_W;

use crate::camera::Camera;
use crate::game::{Session, World};
use crate::ui::text::{TextItem, TextStyle, TextSys};
use crate::ui::theme;

struct Cand {
    text: String,
    style: TextStyle,
    at: [f32; 2],
    color: [f32; 4],
    priority: f32,
}

/// Approximate on-screen extent (physical px) of an area in km².
fn extent_px(area_km2: f32, cam: &Camera) -> f32 {
    area_km2.max(0.0).sqrt() / 111.0 * cam.zoom
}

pub fn build(
    world: &World,
    s: &Session,
    cam: &Camera,
    text: &mut TextSys,
    max: usize,
) -> Vec<TextItem> {
    let dpr = cam.dpr;
    let v = cam.visible();
    let (k0, k1) = cam.wrap_range();
    let mut cands: Vec<Cand> = Vec::new();
    let lz = cam.zoom / dpr; // logical px per map unit

    for (c, lbl) in s.country_label.iter().enumerate() {
        let Some(l) = lbl else { continue };
        let ext = extent_px(s.country_area[c], cam) / dpr;
        if ext < 46.0 {
            continue;
        }
        let size = (ext * 0.075).clamp(9.0, 20.0);
        // fade country names out when zoomed far into them
        let fade = if lz > 60.0 {
            (1.0 - (lz - 60.0) / 80.0).clamp(0.45, 1.0)
        } else {
            1.0
        };
        let name = s.state.countries[c].name.to_uppercase();
        let st = TextStyle {
            size: size * dpr,
            weight: 700,
            spacing: 0.09,
            line_height: 1.2,
        };
        for k in k0..=k1 {
            let x = l[0] + k as f32 * WORLD_W;
            if x < v[0] - 40.0 || x > v[2] + 40.0 || l[1] < v[1] - 20.0 || l[1] > v[3] + 20.0 {
                continue;
            }
            cands.push(Cand {
                text: name.clone(),
                style: st,
                at: cam.to_screen([x, l[1]]),
                color: [theme::TEXT[0], theme::TEXT[1], theme::TEXT[2], 0.62 * fade],
                priority: 1e9 + s.country_area[c],
            });
        }
    }

    if lz > 16.0 {
        let a = ((lz - 16.0) / 14.0).clamp(0.0, 1.0);
        for (i, p) in world.pack.provinces.iter().enumerate() {
            let ext = extent_px(p.area_km2, cam) / dpr;
            if ext < 58.0 {
                continue;
            }
            for k in k0..=k1 {
                let x = p.label[0] + k as f32 * WORLD_W;
                if x < v[0] || x > v[2] || p.label[1] < v[1] || p.label[1] > v[3] {
                    continue;
                }
                let owned = s.state.owners[i] != NO_COUNTRY;
                let st = TextStyle {
                    size: 11.0 * dpr,
                    weight: 600,
                    spacing: 0.02,
                    line_height: 1.2,
                };
                cands.push(Cand {
                    text: p.name.clone(),
                    style: st,
                    at: cam.to_screen([x, p.label[1]]),
                    color: [
                        theme::TEXT_DIM[0],
                        theme::TEXT_DIM[1],
                        theme::TEXT_DIM[2],
                        a * if owned { 0.85 } else { 0.6 },
                    ],
                    priority: p.area_km2,
                });
            }
        }
    }

    cands.sort_by(|a, b| b.priority.total_cmp(&a.priority));
    if std::env::var_os("TIDEMARK_DEBUG_LABELS").is_some() {
        for c in cands.iter().take(12) {
            log::info!("label cand {} at {:?}", c.text, c.at);
        }
    }
    let mut placed: Vec<[f32; 4]> = Vec::new();
    let mut out = Vec::new();
    let pad = 4.0 * dpr;
    for c in cands {
        if out.len() >= max {
            break;
        }
        let [w, h] = text.measure(&c.text, &c.style, None);
        let r = [
            c.at[0] - w * 0.5 - pad,
            c.at[1] - h * 0.5 - pad,
            c.at[0] + w * 0.5 + pad,
            c.at[1] + h * 0.5 + pad,
        ];
        if r[2] < 0.0 || r[0] > cam.viewport[0] || r[3] < 0.0 || r[1] > cam.viewport[1] {
            continue;
        }
        if placed
            .iter()
            .any(|q| r[0] < q[2] && r[2] > q[0] && r[1] < q[3] && r[3] > q[1])
        {
            continue;
        }
        placed.push(r);
        out.push(TextItem {
            text: c.text,
            style: c.style,
            width: None,
            center: false,
            pos: [c.at[0] - w * 0.5, c.at[1] - h * 0.5],
            color: c.color,
            clip: None,
        });
    }
    out
}
