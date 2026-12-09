//! `tidemark-data --raw <dir> --out <file> [--min-km2 N]`
//!
//! `<dir>` must contain the unpacked Natural Earth folders
//! `ne_10m_admin_0_countries` and `ne_10m_admin_1_states_provinces`
//! (see `scripts/fetch-data`).

use std::path::PathBuf;

use anyhow::{bail, Context, Result};
use tidemark_core::pack::WorldPack;
use tidemark_data::{convert, sources, Params};

fn main() -> Result<()> {
    let mut raw = PathBuf::from("data/raw");
    let mut out = PathBuf::from("assets/world.tmw");
    let mut prm = Params::default();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--raw" => raw = args.next().context("--raw needs a value")?.into(),
            "--out" => out = args.next().context("--out needs a value")?.into(),
            "--min-km2" => {
                prm.min_province_km2 = args.next().context("--min-km2 needs a value")?.parse()?
            }
            "--decisions" => {
                for (pre, tag, why) in sources::ISO_PREFIX_OWNER {
                    println!("{pre}* -> {tag}: {why}");
                }
                for (a3, tag, why) in sources::OWNER_OVERRIDES {
                    println!(
                        "{a3} -> {}: {why}",
                        if tag.is_empty() { "(ничья)" } else { tag }
                    );
                }
                return Ok(());
            }
            other => bail!("unknown argument {other}"),
        }
    }
    let t = std::time::Instant::now();
    let (pack, rep) = convert(&raw, &prm)?;
    let bytes = pack.to_bytes();
    // verify that what we write reads back identically
    let back = WorldPack::from_bytes(&bytes).context("re-reading the pack")?;
    if back != pack {
        bail!("pack roundtrip mismatch");
    }
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&out, &bytes).with_context(|| format!("write {}", out.display()))?;
    println!(
        "{}: {} провинций (из {} в источнике), {} стран, {:.1} МБ, id {}, {:.1} с",
        out.display(),
        rep.provinces,
        rep.source_provinces,
        rep.countries,
        bytes.len() as f64 / 1048576.0,
        WorldPack::content_id(&bytes),
        t.elapsed().as_secs_f64()
    );
    if std::env::var_os("TIDEMARK_LIST").is_some() {
        for (i, c) in pack.countries.iter().enumerate() {
            let n = pack
                .provinces
                .iter()
                .filter(|p| p.country as usize == i)
                .count();
            println!("  {} {} ({n})", c.tag, c.name);
        }
    }
    for l in &rep.lod_lines {
        println!("  {l}");
    }
    println!("  ничьи провинции: {}", rep.unowned.join(", "));
    println!(
        "  провинций без русского названия в источнике: {}",
        rep.missing_ru_names
    );
    Ok(())
}
