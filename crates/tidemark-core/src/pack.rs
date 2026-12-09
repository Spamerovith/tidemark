//! Binary world pack: countries, provinces and pre-triangulated geometry.
//!
//! Produced by `tidemark-data` at build time and loaded by the app. The
//! format is little-endian, versioned, and read without any allocation-heavy
//! parsing (vertex arrays are copied in bulk).

use crate::geom::{Bbox, P2};

pub const MAGIC: [u8; 4] = *b"TMWP";
pub const VERSION: u32 = 1;
/// "No owner" country index.
pub const NO_COUNTRY: u16 = u16::MAX;
/// "No neighbour" (sea) side of a border arc.
pub const NO_PROVINCE: u32 = u32::MAX;

#[derive(Clone, Debug, PartialEq)]
pub struct CountryDef {
    /// Stable tag (ISO 3166-1 alpha-3 where available).
    pub tag: String,
    /// Display name (Russian).
    pub name: String,
    /// Fill colour (sRGB).
    pub color: [u8; 3],
    /// Label anchor in map space.
    pub label: P2,
    /// Initial total area, km².
    pub area_km2: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProvinceDef {
    /// Stable key (Natural Earth `adm1_code` of the largest merged part).
    pub key: String,
    /// Display name (Russian).
    pub name: String,
    /// Initial owner (index into countries) or [`NO_COUNTRY`].
    pub country: u16,
    /// Label anchor in map space.
    pub label: P2,
    /// Area in km² (from source data, summed over merged parts).
    pub area_km2: f32,
    /// Bounding box in map space (detailed LOD).
    pub bbox: Bbox,
}

/// One ring of a province polygon inside a LOD vertex array.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RingRef {
    pub start: u32,
    pub len: u32,
    pub province: u32,
}

/// A border polyline shared by up to two provinces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BorderArc {
    pub start: u32,
    pub len: u32,
    /// Province on one side.
    pub a: u32,
    /// Province on the other side or [`NO_PROVINCE`] for a coastline.
    pub b: u32,
}

/// One level of detail.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lod {
    /// Simplification tolerance in map units.
    pub tolerance: f32,
    /// Fill vertices: all ring points, ring after ring.
    pub verts: Vec<P2>,
    /// Province index per fill vertex.
    pub vert_prov: Vec<u32>,
    /// Triangle list into `verts`.
    pub indices: Vec<u32>,
    /// Rings (outer rings and holes), grouped by province.
    pub rings: Vec<RingRef>,
    /// Per province: `[first ring, ring count]`.
    pub prov_rings: Vec<[u32; 2]>,
    /// Border polyline points.
    pub border_pts: Vec<P2>,
    /// Border arcs.
    pub borders: Vec<BorderArc>,
}

impl Lod {
    pub fn ring_points(&self, r: &RingRef) -> &[P2] {
        &self.verts[r.start as usize..(r.start + r.len) as usize]
    }

    pub fn province_rings(&self, p: u32) -> &[RingRef] {
        let [s, n] = self.prov_rings[p as usize];
        &self.rings[s as usize..(s + n) as usize]
    }

    pub fn arc_points(&self, a: &BorderArc) -> &[P2] {
        &self.border_pts[a.start as usize..(a.start + a.len) as usize]
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorldPack {
    /// Data attribution lines (shown in the app's "About").
    pub attribution: Vec<String>,
    pub countries: Vec<CountryDef>,
    pub provinces: Vec<ProvinceDef>,
    /// LODs from coarse to detailed. The last one is used for hit testing.
    pub lods: Vec<Lod>,
}

#[derive(Debug)]
pub enum PackError {
    BadMagic,
    BadVersion(u32),
    Truncated,
    BadUtf8,
    Invalid(&'static str),
}

impl std::fmt::Display for PackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PackError::BadMagic => write!(f, "not a Tidemark world pack"),
            PackError::BadVersion(v) => write!(f, "unsupported pack version {v}"),
            PackError::Truncated => write!(f, "pack is truncated"),
            PackError::BadUtf8 => write!(f, "pack contains invalid UTF-8"),
            PackError::Invalid(s) => write!(f, "invalid pack: {s}"),
        }
    }
}

impl std::error::Error for PackError {}

impl WorldPack {
    pub fn detailed(&self) -> &Lod {
        self.lods.last().expect("pack has at least one LOD")
    }

    pub fn country_index(&self, tag: &str) -> Option<u16> {
        self.countries
            .iter()
            .position(|c| c.tag == tag)
            .map(|i| i as u16)
    }

    /// Serialize to bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.buf.extend_from_slice(&MAGIC);
        w.u32(VERSION);
        w.u32(self.attribution.len() as u32);
        for a in &self.attribution {
            w.str(a);
        }
        w.u32(self.countries.len() as u32);
        for c in &self.countries {
            w.str(&c.tag);
            w.str(&c.name);
            w.buf.extend_from_slice(&c.color);
            w.p2(c.label);
            w.f32(c.area_km2);
        }
        w.u32(self.provinces.len() as u32);
        for p in &self.provinces {
            w.str(&p.key);
            w.str(&p.name);
            w.u16(p.country);
            w.p2(p.label);
            w.f32(p.area_km2);
            w.p2(p.bbox.min);
            w.p2(p.bbox.max);
        }
        w.u32(self.lods.len() as u32);
        for l in &self.lods {
            w.f32(l.tolerance);
            w.p2s(&l.verts);
            w.u32s(&l.vert_prov);
            w.u32s(&l.indices);
            w.u32(l.rings.len() as u32);
            for r in &l.rings {
                w.u32(r.start);
                w.u32(r.len);
                w.u32(r.province);
            }
            w.u32(l.prov_rings.len() as u32);
            for r in &l.prov_rings {
                w.u32(r[0]);
                w.u32(r[1]);
            }
            w.p2s(&l.border_pts);
            w.u32(l.borders.len() as u32);
            for b in &l.borders {
                w.u32(b.start);
                w.u32(b.len);
                w.u32(b.a);
                w.u32(b.b);
            }
        }
        w.buf
    }

    /// Parse and validate a pack.
    pub fn from_bytes(bytes: &[u8]) -> Result<WorldPack, PackError> {
        let mut r = Reader { b: bytes, i: 0 };
        if r.take(4)? != MAGIC {
            return Err(PackError::BadMagic);
        }
        let v = r.u32()?;
        if v != VERSION {
            return Err(PackError::BadVersion(v));
        }
        let mut pack = WorldPack::default();
        for _ in 0..r.u32()? {
            pack.attribution.push(r.str()?);
        }
        for _ in 0..r.u32()? {
            let tag = r.str()?;
            let name = r.str()?;
            let c = r.take(3)?;
            pack.countries.push(CountryDef {
                tag,
                name,
                color: [c[0], c[1], c[2]],
                label: r.p2()?,
                area_km2: r.f32()?,
            });
        }
        for _ in 0..r.u32()? {
            pack.provinces.push(ProvinceDef {
                key: r.str()?,
                name: r.str()?,
                country: r.u16()?,
                label: r.p2()?,
                area_km2: r.f32()?,
                bbox: Bbox {
                    min: r.p2()?,
                    max: r.p2()?,
                },
            });
        }
        for _ in 0..r.u32()? {
            let mut l = Lod {
                tolerance: r.f32()?,
                verts: r.p2s()?,
                vert_prov: r.u32s()?,
                indices: r.u32s()?,
                ..Default::default()
            };
            for _ in 0..r.u32()? {
                l.rings.push(RingRef {
                    start: r.u32()?,
                    len: r.u32()?,
                    province: r.u32()?,
                });
            }
            for _ in 0..r.u32()? {
                l.prov_rings.push([r.u32()?, r.u32()?]);
            }
            l.border_pts = r.p2s()?;
            for _ in 0..r.u32()? {
                l.borders.push(BorderArc {
                    start: r.u32()?,
                    len: r.u32()?,
                    a: r.u32()?,
                    b: r.u32()?,
                });
            }
            pack.lods.push(l);
        }
        if r.i != bytes.len() {
            return Err(PackError::Invalid("trailing bytes"));
        }
        pack.validate()?;
        Ok(pack)
    }

    /// Structural validation (indices in range, ring tables consistent).
    pub fn validate(&self) -> Result<(), PackError> {
        let np = self.provinces.len() as u32;
        if self.lods.is_empty() {
            return Err(PackError::Invalid("no LODs"));
        }
        for p in &self.provinces {
            if p.country != NO_COUNTRY && p.country as usize >= self.countries.len() {
                return Err(PackError::Invalid("province country out of range"));
            }
        }
        for l in &self.lods {
            let nv = l.verts.len() as u32;
            if l.vert_prov.len() != l.verts.len() {
                return Err(PackError::Invalid("vert_prov length"));
            }
            if l.indices.len() % 3 != 0 || l.indices.iter().any(|&i| i >= nv) {
                return Err(PackError::Invalid("triangle index"));
            }
            if l.vert_prov.iter().any(|&p| p >= np) {
                return Err(PackError::Invalid("vertex province"));
            }
            if l.prov_rings.len() != self.provinces.len() {
                return Err(PackError::Invalid("prov_rings length"));
            }
            for (pi, &[s, n]) in l.prov_rings.iter().enumerate() {
                if (s + n) as usize > l.rings.len() {
                    return Err(PackError::Invalid("prov_rings range"));
                }
                if l.rings[s as usize..(s + n) as usize]
                    .iter()
                    .any(|r| r.province != pi as u32)
                {
                    return Err(PackError::Invalid("ring province mismatch"));
                }
            }
            if l.rings
                .iter()
                .any(|r| r.start + r.len > nv || r.province >= np)
            {
                return Err(PackError::Invalid("ring range"));
            }
            let nb = l.border_pts.len() as u32;
            if l.borders.iter().any(|b| {
                b.start + b.len > nb || b.len < 2 || b.a >= np || (b.b != NO_PROVINCE && b.b >= np)
            }) {
                return Err(PackError::Invalid("border arc"));
            }
        }
        Ok(())
    }

    /// Stable identifier of the pack content (FNV-1a 64 of the serialized bytes).
    pub fn content_id(bytes: &[u8]) -> String {
        let mut h: u64 = 0xcbf29ce484222325;
        for &b in bytes {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        format!("{h:016x}")
    }
}

#[derive(Default)]
struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    fn u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    fn f32(&mut self, v: f32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    fn p2(&mut self, p: P2) {
        self.f32(p[0]);
        self.f32(p[1]);
    }
    fn str(&mut self, s: &str) {
        self.u32(s.len() as u32);
        self.buf.extend_from_slice(s.as_bytes());
    }
    fn p2s(&mut self, v: &[P2]) {
        self.u32(v.len() as u32);
        for p in v {
            self.p2(*p);
        }
    }
    fn u32s(&mut self, v: &[u32]) {
        self.u32(v.len() as u32);
        for x in v {
            self.u32(*x);
        }
    }
}

struct Reader<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], PackError> {
        if self.i + n > self.b.len() {
            return Err(PackError::Truncated);
        }
        let s = &self.b[self.i..self.i + n];
        self.i += n;
        Ok(s)
    }
    fn u16(&mut self) -> Result<u16, PackError> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> Result<u32, PackError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn f32(&mut self) -> Result<f32, PackError> {
        Ok(f32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn p2(&mut self) -> Result<P2, PackError> {
        Ok([self.f32()?, self.f32()?])
    }
    fn str(&mut self) -> Result<String, PackError> {
        let n = self.u32()? as usize;
        let s = self.take(n)?;
        String::from_utf8(s.to_vec()).map_err(|_| PackError::BadUtf8)
    }
    fn count(&mut self, elem: usize) -> Result<usize, PackError> {
        let n = self.u32()? as usize;
        if n.saturating_mul(elem) > self.b.len() - self.i {
            return Err(PackError::Truncated);
        }
        Ok(n)
    }
    fn p2s(&mut self) -> Result<Vec<P2>, PackError> {
        let n = self.count(8)?;
        let s = self.take(n * 8)?;
        Ok(s.chunks_exact(8)
            .map(|c| {
                [
                    f32::from_le_bytes(c[0..4].try_into().unwrap()),
                    f32::from_le_bytes(c[4..8].try_into().unwrap()),
                ]
            })
            .collect())
    }
    fn u32s(&mut self) -> Result<Vec<u32>, PackError> {
        let n = self.count(4)?;
        let s = self.take(n * 4)?;
        Ok(s.chunks_exact(4)
            .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
            .collect())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A tiny 2x1 world: two square provinces of two countries sharing an edge.
    pub fn tiny_pack() -> WorldPack {
        let verts = vec![
            [0.0, 0.0],
            [10.0, 0.0],
            [10.0, 10.0],
            [0.0, 10.0],
            [10.0, 0.0],
            [20.0, 0.0],
            [20.0, 10.0],
            [10.0, 10.0],
        ];
        let lod = Lod {
            tolerance: 0.0,
            verts,
            vert_prov: vec![0, 0, 0, 0, 1, 1, 1, 1],
            indices: vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7],
            rings: vec![
                RingRef {
                    start: 0,
                    len: 4,
                    province: 0,
                },
                RingRef {
                    start: 4,
                    len: 4,
                    province: 1,
                },
            ],
            prov_rings: vec![[0, 1], [1, 1]],
            border_pts: vec![
                [10.0, 0.0],
                [10.0, 10.0],
                [10.0, 10.0],
                [0.0, 10.0],
                [0.0, 0.0],
                [20.0, 0.0],
            ],
            borders: vec![
                BorderArc {
                    start: 0,
                    len: 2,
                    a: 0,
                    b: 1,
                },
                BorderArc {
                    start: 2,
                    len: 4,
                    a: 0,
                    b: NO_PROVINCE,
                },
            ],
        };
        WorldPack {
            attribution: vec!["test".into()],
            countries: vec![
                CountryDef {
                    tag: "AAA".into(),
                    name: "Альфа".into(),
                    color: [1, 2, 3],
                    label: [5.0, 5.0],
                    area_km2: 100.0,
                },
                CountryDef {
                    tag: "BBB".into(),
                    name: "Бета".into(),
                    color: [4, 5, 6],
                    label: [15.0, 5.0],
                    area_km2: 100.0,
                },
            ],
            provinces: vec![
                ProvinceDef {
                    key: "A-1".into(),
                    name: "Запад".into(),
                    country: 0,
                    label: [5.0, 5.0],
                    area_km2: 100.0,
                    bbox: Bbox {
                        min: [0.0, 0.0],
                        max: [10.0, 10.0],
                    },
                },
                ProvinceDef {
                    key: "B-1".into(),
                    name: "Восток".into(),
                    country: 1,
                    label: [15.0, 5.0],
                    area_km2: 100.0,
                    bbox: Bbox {
                        min: [10.0, 0.0],
                        max: [20.0, 10.0],
                    },
                },
            ],
            lods: vec![lod],
        }
    }

    #[test]
    fn roundtrip() {
        let p = tiny_pack();
        let b = p.to_bytes();
        let q = WorldPack::from_bytes(&b).unwrap();
        assert_eq!(p, q);
        assert_eq!(
            WorldPack::content_id(&b),
            WorldPack::content_id(&q.to_bytes())
        );
    }

    #[test]
    fn rejects_garbage() {
        assert!(matches!(
            WorldPack::from_bytes(b"nope"),
            Err(PackError::BadMagic)
        ));
        let mut b = tiny_pack().to_bytes();
        b.truncate(b.len() - 3);
        assert!(WorldPack::from_bytes(&b).is_err());
    }

    #[test]
    fn validation_catches_bad_index() {
        let mut p = tiny_pack();
        p.lods[0].indices[0] = 99;
        assert!(p.validate().is_err());
    }
}
