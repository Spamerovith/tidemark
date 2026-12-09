//! Natural Earth -> Tidemark world pack converter.

pub mod assemble;
pub mod merge;
pub mod sources;
pub mod topology;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use anyhow::Result;
use tidemark_core::geom::{Bbox, P2};
use tidemark_core::pack::{CountryDef, ProvinceDef, WorldPack, NO_COUNTRY};
use tidemark_core::palette::{color_graph, COUNTRY_COLORS};
use tidemark_core::projection::project;

use assemble::{build_lod, LodInput, LodParams};
use topology::SrcRing;

pub struct Params {
    /// Provinces smaller than this (km²) are merged into neighbours.
    pub min_province_km2: f64,
    /// (tolerance, min ring area) per LOD in map units, coarse first.
    pub lods: Vec<(f64, f64)>,
}

impl Default for Params {
    fn default() -> Self {
        Params {
            min_province_km2: 100.0,
            lods: vec![(0.08, 0.004), (0.01, 0.00002)],
        }
    }
}

#[derive(Default)]
pub struct Report {
    pub source_provinces: usize,
    pub provinces: usize,
    pub countries: usize,
    pub unowned: Vec<String>,
    pub lod_lines: Vec<String>,
    pub missing_ru_names: usize,
}

const QUANT: f64 = 1e6;

pub fn convert(raw: &Path, prm: &Params) -> Result<(WorldPack, Report)> {
    let admin0 = sources::read_admin0(&raw.join("ne_10m_admin_0_countries"))?;
    let src = sources::read_admin1(&raw.join("ne_10m_admin_1_states_provinces"), &admin0)?;
    let mut rep = Report {
        source_provinces: src.len(),
        ..Default::default()
    };

    // countries
    let tags: BTreeSet<&str> = src
        .iter()
        .map(|p| p.owner.as_str())
        .filter(|t| !t.is_empty())
        .collect();
    let tags: Vec<&str> = tags.into_iter().collect();
    let tag_index: HashMap<&str, usize> = tags.iter().enumerate().map(|(i, t)| (*t, i)).collect();
    let prov_country: Vec<u32> = src
        .iter()
        .map(|p| {
            if p.owner.is_empty() {
                u32::MAX
            } else {
                tag_index[p.owner.as_str()] as u32
            }
        })
        .collect();

    // points and rings
    let mut key_id: HashMap<(i64, i64), u32> = HashMap::new();
    let mut ll: Vec<[f64; 2]> = Vec::new();
    let mut rings: Vec<SrcRing> = Vec::new();
    let mut area_km2 = vec![0.0f64; src.len()];
    for (pi, p) in src.iter().enumerate() {
        let mut signed = 0.0;
        for r in &p.rings {
            signed += sources::ring_area_km2(r);
            let mut ids: Vec<u32> = r
                .iter()
                .map(|c| {
                    let k = ((c[0] * QUANT).round() as i64, (c[1] * QUANT).round() as i64);
                    *key_id.entry(k).or_insert_with(|| {
                        ll.push([k.0 as f64 / QUANT, k.1 as f64 / QUANT]);
                        (ll.len() - 1) as u32
                    })
                })
                .collect();
            topology::clean_ring(&mut ids);
            if ids.len() >= 3 {
                rings.push(SrcRing {
                    owner: pi as u32,
                    pts: ids,
                });
            }
        }
        area_km2[pi] = signed.abs();
    }
    let proj: Vec<[f64; 2]> = ll.iter().map(|c| project(c[0], c[1])).collect();
    let topo = topology::build(&rings, ll.len());

    // adjacency for merging and colouring
    let mut shared: Vec<(u32, u32, f64)> = Vec::new();
    let mut country_edges: BTreeSet<(usize, usize)> = BTreeSet::new();
    for arc in &topo.arcs {
        if arc.users.len() < 2 {
            continue;
        }
        let a = rings[arc.users[0].0 as usize].owner;
        let b = rings[arc.users[1].0 as usize].owner;
        if a == b {
            continue;
        }
        let len: f64 = arc
            .pts
            .windows(2)
            .map(|w| {
                let (p, q) = (proj[w[0] as usize], proj[w[1] as usize]);
                ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt()
            })
            .sum();
        shared.push((a, b, len));
        let (ca, cb) = (prov_country[a as usize], prov_country[b as usize]);
        if ca != cb && ca != u32::MAX && cb != u32::MAX {
            country_edges.insert((ca.min(cb) as usize, ca.max(cb) as usize));
        }
    }
    let nodes: Vec<merge::Node> = src
        .iter()
        .enumerate()
        .map(|(i, _)| merge::Node {
            country: prov_country[i],
            area: area_km2[i],
        })
        .collect();
    let group = merge::merge_small(&nodes, &shared, prm.min_province_km2);
    let n_groups = group.iter().map(|g| *g as usize + 1).max().unwrap_or(0);
    let ring_group: Vec<u32> = rings.iter().map(|r| group[r.owner as usize]).collect();

    // arcs that are not real borders: antimeridian cuts and the south pole edge
    let hidden: Vec<bool> = topo
        .arcs
        .iter()
        .map(|a| {
            a.pts.iter().all(|&i| ll[i as usize][0].abs() >= 179.9999)
                || a.pts.iter().all(|&i| ll[i as usize][1] <= -89.9)
        })
        .collect();

    let mut pack = WorldPack {
        attribution: vec![
            "Границы: Natural Earth (общественное достояние), naturalearthdata.com".into(),
            "Шрифт: Manrope, SIL Open Font License 1.1".into(),
        ],
        ..Default::default()
    };
    for (li, &(tol, min_area)) in prm.lods.iter().enumerate() {
        let keep_largest = li + 1 == prm.lods.len();
        let (lod, st) = build_lod(
            &LodInput {
                topo: &topo,
                pts: &proj,
                ring_group: &ring_group,
                n_groups,
                hidden_arc: &hidden,
            },
            &LodParams {
                tolerance: tol,
                min_ring_area: min_area,
                keep_largest,
            },
        );
        rep.lod_lines.push(format!(
            "LOD tol={tol}: {} вершин, {} треугольников, {} колец, {} дуг границ ({} точек); отброшено колец {}, разорванных цепочек {}, ошибок триангуляции {}, провинций без геометрии {}",
            lod.verts.len(),
            lod.indices.len() / 3,
            lod.rings.len(),
            lod.borders.len(),
            lod.border_pts.len(),
            st.dropped_rings,
            st.broken_chains,
            st.earcut_failures,
            st.empty_provinces
        ));
        pack.lods.push(lod);
    }

    // provinces (one per group)
    let mut members: Vec<Vec<usize>> = vec![Vec::new(); n_groups];
    for (i, g) in group.iter().enumerate() {
        members[*g as usize].push(i);
    }
    let mut country_prov_count: HashMap<u32, usize> = HashMap::new();
    for c in &prov_country {
        *country_prov_count.entry(*c).or_default() += 1;
    }
    let detailed = pack.lods.last().unwrap().clone();
    for (g, m) in members.iter().enumerate() {
        let big = *m
            .iter()
            .max_by(|a, b| area_km2[**a].total_cmp(&area_km2[**b]).then(b.cmp(a)))
            .unwrap();
        let c = prov_country[big];
        let mut bbox = Bbox::EMPTY;
        for r in detailed.province_rings(g as u32) {
            bbox.union(&Bbox::from_points(detailed.ring_points(r)));
        }
        let whole_country = c != u32::MAX && m.len() > 1 && country_prov_count[&c] == m.len();
        let mut name = if whole_country {
            admin0.country(tags[c as usize]).name
        } else {
            src[big].name.clone()
        };
        if name.is_empty() {
            name = src[big].code.clone();
        }
        if !src[big]
            .name
            .chars()
            .any(|ch| ('а'..='я').contains(&ch.to_lowercase().next().unwrap_or(ch)))
        {
            rep.missing_ru_names += 1;
        }
        let lbl = src[big].label;
        let label: P2 = if lbl[0].is_finite() && lbl[1].is_finite() {
            let p = project(lbl[0], lbl[1]);
            [p[0] as f32, p[1] as f32]
        } else {
            bbox.center()
        };
        let label = if bbox.contains(label) || bbox.is_empty() {
            label
        } else {
            bbox.center()
        };
        if c == u32::MAX {
            rep.unowned.push(name.clone());
        }
        pack.provinces.push(ProvinceDef {
            key: src[big].code.clone(),
            name,
            country: if c == u32::MAX { NO_COUNTRY } else { c as u16 },
            label,
            area_km2: m.iter().map(|&i| area_km2[i]).sum::<f64>() as f32,
            bbox: if bbox.is_empty() {
                Bbox {
                    min: label,
                    max: label,
                }
            } else {
                bbox
            },
        });
    }

    // countries
    let edges: Vec<(usize, usize)> = country_edges.into_iter().collect();
    let seeds: Vec<u64> = tags
        .iter()
        .map(|t| {
            t.bytes()
                .fold(7u64, |h, b| h.wrapping_mul(31).wrapping_add(b as u64))
        })
        .collect();
    let colors = color_graph(tags.len(), &edges, COUNTRY_COLORS.len(), &seeds);
    let mut country_area: BTreeMap<usize, f64> = BTreeMap::new();
    let mut country_big: HashMap<usize, (f64, P2)> = HashMap::new();
    for p in &pack.provinces {
        if p.country != NO_COUNTRY {
            let ci = p.country as usize;
            *country_area.entry(ci).or_default() += p.area_km2 as f64;
            let e = country_big.entry(ci).or_insert((0.0, p.label));
            if p.area_km2 as f64 > e.0 {
                *e = (p.area_km2 as f64, p.label);
            }
        }
    }
    for (i, t) in tags.iter().enumerate() {
        let sc = admin0.country(t);
        let label = if sc.label != [0.0, 0.0] {
            let p = project(sc.label[0], sc.label[1]);
            [p[0] as f32, p[1] as f32]
        } else {
            country_big.get(&i).map(|x| x.1).unwrap_or([0.0, 0.0])
        };
        pack.countries.push(CountryDef {
            tag: t.to_string(),
            name: if sc.name.is_empty() {
                t.to_string()
            } else {
                sc.name
            },
            color: COUNTRY_COLORS[colors[i]],
            label,
            area_km2: *country_area.get(&i).unwrap_or(&0.0) as f32,
        });
    }
    rep.provinces = pack.provinces.len();
    rep.countries = pack.countries.len();
    pack.validate().map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok((pack, rep))
}
