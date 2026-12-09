//! Reading Natural Earth and applying ownership decisions.
//!
//! Every deviation from the raw Natural Earth attribution is listed in
//! [`OWNER_OVERRIDES`] / [`ISO_PREFIX_OWNER`] and printed by the converter,
//! so the decisions are reviewable.

use std::collections::HashMap;
use std::path::Path;

use anyhow::{anyhow, Context, Result};
use shapefile::dbase::{FieldValue, Record};

/// Ownership by ISO 3166-2 prefix. Takes precedence over everything else.
/// Ukraine within its internationally recognised 1991 borders: Crimea and
/// Sevastopol are attributed to Russia in Natural Earth's de facto admin-1.
pub const ISO_PREFIX_OWNER: &[(&str, &str, &str)] = &[
    (
        "UA-",
        "UKR",
        "Крым и Севастополь — Украина (границы 1991 года, международное признание)",
    ),
    (
        "MA-15",
        "SAH",
        "Эль-Аюн — Сегиет-эль-Хамра — Западная Сахара (марокканский суверенитет не признан ООН)",
    ),
    (
        "MA-16",
        "SAH",
        "Уэд-эд-Дахаб — Западная Сахара (марокканский суверенитет не признан ООН)",
    ),
];

/// `adm0_a3` -> owner tag (`""` = unowned), with the reason.
pub const OWNER_OVERRIDES: &[(&str, &str, &str)] = &[
    (
        "CYN",
        "CYP",
        "Северный Кипр — Кипр (признан только Турцией)",
    ),
    ("CNM", "CYP", "Буферная зона ООН на Кипре — Кипр"),
    ("ESB", "GBR", "Декелия — Великобритания (суверенная база)"),
    ("WSB", "GBR", "Акротири — Великобритания (суверенная база)"),
    ("SOL", "SOM", "Сомалиленд — Сомали (не признан)"),
    (
        "KAS",
        "IND",
        "Ледник Сиачен — Индия (фактический контроль, спор с Пакистаном)",
    ),
    (
        "BRI",
        "BRA",
        "Бразильский остров — Бразилия (администрируется Бразилией)",
    ),
    (
        "USG",
        "CUB",
        "Гуантанамо — Куба (суверенитет Кубы, аренда США)",
    ),
    ("KAB", "KAZ", "Байконур — Казахстан (аренда России)"),
    (
        "KOS",
        "KOS",
        "Косово — отдельная страна (признано большинством членов ООН, но не всеми)",
    ),
    (
        "TWN",
        "TWN",
        "Тайвань — отдельная страна (фактически независим; признание ограничено)",
    ),
    (
        "SAH",
        "SAH",
        "Западная Сахара — отдельная территория (несамоуправляемая территория по списку ООН)",
    ),
    (
        "PSX",
        "PSX",
        "Палестина — отдельная страна (признана большинством членов ООН)",
    ),
    (
        "PGA",
        "",
        "Острова Спратли — ничьи (спор КНР, Тайваня, Вьетнама, Филиппин, Малайзии, Брунея)",
    ),
    ("ATA", "", "Антарктида — ничья (Договор об Антарктике)"),
    (
        "BRT",
        "",
        "Бир-Тавиль — ничья (не претендует ни одна страна)",
    ),
    (
        "SPI",
        "",
        "Южное Патагонское ледниковое плато — ничья (спор Аргентины и Чили)",
    ),
];

/// Natural Earth sovereignty codes that are not ISO codes.
pub const SOV_CODES: &[(&str, &str)] = &[
    ("FR1", "FRA"),
    ("GB1", "GBR"),
    ("US1", "USA"),
    ("CH1", "CHN"),
    ("IS1", "ISR"),
    ("KA1", "KAZ"),
    ("CU1", "CUB"),
    ("DN1", "DNK"),
    ("NL1", "NLD"),
    ("AU1", "AUS"),
    ("NZ1", "NZL"),
    ("FI1", "FIN"),
];

/// Short Russian names where Natural Earth uses a long form.
pub const NAME_OVERRIDES: &[(&str, &str)] = &[
    ("CHN", "Китай"),
    ("USA", "США"),
    ("GBR", "Великобритания"),
    ("RUS", "Россия"),
    ("PRK", "КНДР"),
    ("KOR", "Южная Корея"),
    ("COD", "ДР Конго"),
    ("COG", "Республика Конго"),
    ("CAF", "ЦАР"),
    ("ARE", "ОАЭ"),
    ("DOM", "Доминикана"),
    ("BIH", "Босния и Герцеговина"),
    ("MKD", "Северная Македония"),
    ("CZE", "Чехия"),
    ("KOS", "Косово"),
    ("TWN", "Тайвань"),
    ("SAH", "Западная Сахара"),
    ("PSX", "Палестина"),
    ("VAT", "Ватикан"),
    ("FSM", "Микронезия"),
    ("TLS", "Восточный Тимор"),
    ("CIV", "Кот-д’Ивуар"),
    ("SWZ", "Эсватини"),
    ("LAO", "Лаос"),
    ("VNM", "Вьетнам"),
    ("IRN", "Иран"),
    ("SYR", "Сирия"),
    ("BOL", "Боливия"),
    ("VEN", "Венесуэла"),
    ("TZA", "Танзания"),
    ("MDA", "Молдавия"),
    ("HTI", "Гаити"),
];

pub struct SrcProvince {
    pub code: String,
    pub name: String,
    pub owner: String,
    /// Label point lon/lat.
    pub label: [f64; 2],
    /// Polygons: rings in lon/lat; first ring of each polygon is outer.
    pub rings: Vec<Vec<[f64; 2]>>,
}

pub struct SrcCountry {
    pub name: String,
    pub label: [f64; 2],
}

fn text(r: &Record, k: &str) -> String {
    match r.get(k) {
        Some(FieldValue::Character(Some(s))) => s.trim().to_string(),
        Some(FieldValue::Memo(s)) => s.trim().to_string(),
        _ => String::new(),
    }
}

fn num(r: &Record, k: &str) -> Option<f64> {
    match r.get(k) {
        Some(FieldValue::Numeric(Some(v))) => Some(*v),
        Some(FieldValue::Float(Some(v))) => Some(*v as f64),
        Some(FieldValue::Double(v)) => Some(*v),
        Some(FieldValue::Integer(v)) => Some(*v as f64),
        _ => None,
    }
}

pub struct Admin0 {
    pub by_a3: HashMap<String, (String, String, [f64; 2])>, // a3 -> (sov_a3, name_ru, label)
}

pub fn read_admin0(dir: &Path) -> Result<Admin0> {
    let path = dir.join("ne_10m_admin_0_countries.dbf");
    let mut rdr = shapefile::dbase::Reader::from_path(&path)
        .with_context(|| format!("open {}", path.display()))?;
    let mut by_a3 = HashMap::new();
    for rec in rdr.iter_records() {
        let rec = rec?;
        let a3 = text(&rec, "ADM0_A3");
        let name = {
            let n = text(&rec, "NAME_RU");
            if n.is_empty() {
                text(&rec, "NAME")
            } else {
                n
            }
        };
        let label = [
            num(&rec, "LABEL_X").unwrap_or(0.0),
            num(&rec, "LABEL_Y").unwrap_or(0.0),
        ];
        by_a3.insert(a3, (text(&rec, "SOV_A3"), name, label));
    }
    Ok(Admin0 { by_a3 })
}

impl Admin0 {
    /// Owner tag for an admin-1 record, or "" for unowned.
    pub fn owner_of(&self, adm0_a3: &str, iso_3166_2: &str) -> Result<String> {
        for (pre, tag, _) in ISO_PREFIX_OWNER {
            if iso_3166_2.starts_with(pre) {
                return Ok(tag.to_string());
            }
        }
        if let Some((_, tag, _)) = OWNER_OVERRIDES.iter().find(|o| o.0 == adm0_a3) {
            return Ok(tag.to_string());
        }
        let (sov, _, _) = self
            .by_a3
            .get(adm0_a3)
            .ok_or_else(|| anyhow!("admin-0 has no {adm0_a3}"))?;
        let sov = SOV_CODES
            .iter()
            .find(|s| s.0 == sov)
            .map(|s| s.1)
            .unwrap_or(sov.as_str());
        if self.by_a3.contains_key(sov) {
            Ok(sov.to_string())
        } else {
            Ok(adm0_a3.to_string())
        }
    }

    pub fn country(&self, tag: &str) -> SrcCountry {
        let (_, name, label) = self.by_a3.get(tag).cloned().unwrap_or_default();
        let name = NAME_OVERRIDES
            .iter()
            .find(|n| n.0 == tag)
            .map(|n| n.1.to_string())
            .unwrap_or(name);
        SrcCountry { name, label }
    }
}

pub fn read_admin1(dir: &Path, admin0: &Admin0) -> Result<Vec<SrcProvince>> {
    let path = dir.join("ne_10m_admin_1_states_provinces.shp");
    let mut rdr =
        shapefile::Reader::from_path(&path).with_context(|| format!("open {}", path.display()))?;
    let mut out = Vec::new();
    for item in rdr.iter_shapes_and_records_as::<shapefile::Polygon, Record>() {
        let (shape, rec) = item?;
        let code = text(&rec, "adm1_code");
        let mut name = text(&rec, "name_ru");
        if name.is_empty() {
            name = text(&rec, "name");
        }
        let owner = admin0.owner_of(&text(&rec, "adm0_a3"), &text(&rec, "iso_3166_2"))?;
        let label = [
            num(&rec, "longitude").unwrap_or(f64::NAN),
            num(&rec, "latitude").unwrap_or(f64::NAN),
        ];
        let rings = shape
            .rings()
            .iter()
            .map(|r| r.points().iter().map(|p| [p.x, p.y]).collect())
            .collect();
        out.push(SrcProvince {
            code,
            name,
            owner,
            label,
            rings,
        });
    }
    Ok(out)
}

/// Signed spherical area of a lon/lat ring in km² (sign follows orientation).
pub fn ring_area_km2(ring: &[[f64; 2]]) -> f64 {
    const R: f64 = 6371.0088;
    let n = ring.len();
    if n < 3 {
        return 0.0;
    }
    let mut s = 0.0;
    for i in 0..n {
        let a = ring[i];
        let b = ring[(i + 1) % n];
        s += (b[0] - a[0]).to_radians() * (2.0 + a[1].to_radians().sin() + b[1].to_radians().sin());
    }
    s * R * R / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn area_of_one_degree_cell_at_equator() {
        let a = ring_area_km2(&[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]).abs();
        assert!((a - 12364.0).abs() < 50.0, "{a}");
    }
}
