//! Line icons (24x24 grid, stroke 1.8, round caps) tessellated with lyon.

use std::collections::HashMap;

use lyon::extra::parser::{ParserOptions, PathParser, Source};
use lyon::path::Path;
use lyon::tessellation::{
    BuffersBuilder, StrokeOptions, StrokeTessellator, StrokeVertex, VertexBuffers,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Play,
    Edit,
    Layers,
    Sliders,
    Pause,
    Cursor,
    Wave,
    Menu,
    Undo,
    Redo,
    Flag,
    Chevron,
    ChevronLeft,
    Map,
    Close,
    Grid,
    Brush,
    Check,
    Save,
    Home,
    Info,
    Download,
    // research miniatures
    Tank,
    TankHeavy,
    TankShield,
    TankElectric,
    TankAi,
    TankShell,
    Engine,
    Battery,
    Plane,
    Stealth,
    Rocket,
    Bomb,
    Missile,
    Drone,
    Swarm,
    Radio,
    Helmet,
    Vest,
    Medic,
    Rifle,
    Eye,
    Fort,
    Truck,
    Exo,
    Coin,
    Chart,
    Globe,
    Star,
    Factory,
    Oil,
    Derrick,
    Bolt,
    Sun,
    Atom,
    Book,
    Chip,
    Flask,
    Satellite,
    // army orders
    Swords,
    Shield,
}

/// SVG path data for each icon, taken from the design mockups.
pub fn path_data(icon: Icon) -> &'static [&'static str] {
    match icon {
        Icon::Play => &["M7 5l12 7-12 7z"],
        Icon::Edit => &["M4 20h4L19 9l-4-4L4 16z", "M13.5 6.5l4 4"],
        Icon::Layers => &["M12 3l9 5-9 5-9-5z", "M3 13l9 5 9-5"],
        Icon::Sliders => &[
            "M4 7h10M18 7h2M4 17h2M10 17h10",
            "M14 7a2 2 0 1 0 4 0a2 2 0 1 0 -4 0",
            "M6 17a2 2 0 1 0 4 0a2 2 0 1 0 -4 0",
        ],
        Icon::Pause => &["M8 5v14M16 5v14"],
        Icon::Cursor => &["M5 3l14 7-6 2-2 6z"],
        Icon::Wave => &["M3 17c4 0 4-10 9-10s4 10 9 10"],
        Icon::Menu => &["M4 7h16M4 12h16M4 17h10"],
        Icon::Undo => &["M9 14L4 9l5-5", "M4 9h10a6 6 0 0 1 0 12h-3"],
        Icon::Redo => &["M15 14l5-5-5-5", "M20 9H10a6 6 0 0 0 0 12h3"],
        Icon::Flag => &["M5 21V4", "M5 4h12l-2 4 2 4H5"],
        Icon::Chevron => &["M9 6l6 6-6 6"],
        Icon::ChevronLeft => &["M15 6l-6 6 6 6"],
        Icon::Map => &["M9 4L3 6v14l6-2 6 2 6-2V4l-6 2z", "M9 4v14M15 6v14"],
        Icon::Close => &["M6 6l12 12M18 6L6 18"],
        Icon::Grid => &[
            "M5.5 4h4a1.5 1.5 0 0 1 1.5 1.5v4a1.5 1.5 0 0 1 -1.5 1.5h-4a1.5 1.5 0 0 1 -1.5 -1.5v-4a1.5 1.5 0 0 1 1.5 -1.5z",
            "M14.5 4h4a1.5 1.5 0 0 1 1.5 1.5v4a1.5 1.5 0 0 1 -1.5 1.5h-4a1.5 1.5 0 0 1 -1.5 -1.5v-4a1.5 1.5 0 0 1 1.5 -1.5z",
            "M5.5 13h4a1.5 1.5 0 0 1 1.5 1.5v4a1.5 1.5 0 0 1 -1.5 1.5h-4a1.5 1.5 0 0 1 -1.5 -1.5v-4a1.5 1.5 0 0 1 1.5 -1.5z",
            "M14.5 13h4a1.5 1.5 0 0 1 1.5 1.5v4a1.5 1.5 0 0 1 -1.5 1.5h-4a1.5 1.5 0 0 1 -1.5 -1.5v-4a1.5 1.5 0 0 1 1.5 -1.5z",
        ],
        Icon::Brush => &["M4 20c3 0 5-1.5 5-4a2.5 2.5 0 0 0 -5 0c0 2-1 3-1 4z", "M9 15L20 4"],
        Icon::Check => &["M5 12.5l4.5 4.5L19 7.5"],
        Icon::Save => &["M5 4h11l3 3v13H5z", "M8 4v5h7V4", "M8 20v-6h8v6"],
        Icon::Home => &["M4 11l8-7 8 7", "M6 9.5V20h12V9.5"],
        Icon::Info => &["M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0", "M12 11v6", "M12 7.5v.01"],
        Icon::Download => &["M12 4v11", "M7 10.5l5 5 5-5", "M5 20h14"],
        Icon::Tank => &["M2 15.5h20l-2.5 5H4.5z", "M6.5 18v.01M10.2 18v.01M13.8 18v.01M17.5 18v.01", "M6 15.5l1.5-4h7l1.5 4", "M15 13h7"],
        Icon::TankHeavy => &["M2 15.5h20l-2.5 5H4.5z", "M6.5 18v.01M10.2 18v.01M13.8 18v.01M17.5 18v.01", "M5 15.5v-3l2.5-3h8l2 3v3", "M17 11.5h6M22 10v3", "M9 9.5v-2h4v2"],
        Icon::TankShield => &["M2 15.5h20l-2.5 5H4.5z", "M6.5 18v.01M10.2 18v.01M13.8 18v.01M17.5 18v.01", "M5 15.5l1.5-3.5h6l1.5 3.5", "M13 13.5h4", "M18 2.5l4 1.5v3.5c0 2.5-2 4-4 5c-2-1-4-2.500-4-5V4z"],
        Icon::TankElectric => &["M2 15.5h20l-2.5 5H4.5z", "M6.5 18v.01M10.2 18v.01M13.8 18v.01M17.5 18v.01", "M6 15.5l1.5-4h7l1.5 4", "M15 13h7", "M12 1.5L8.500 6.5h3L10 10.500l5.500-6h-3l1.500-3z"],
        Icon::TankAi => &["M2 15.5h20l-2.5 5H4.5z", "M6.5 18v.01M10.2 18v.01M13.8 18v.01M17.5 18v.01", "M6 15.5l1.5-4h7l1.5 4", "M15 13h7", "M8 3h6v6H8z","M10 3V1.500M12 3V1.500M10 9v1.500M12 9v1.500M8 5H6.500M8 7H6.500M14 5h1.500M14 7h1.500"],
        Icon::TankShell => &["M2 15.5h20l-2.5 5H4.5z", "M6.5 18v.01M10.2 18v.01M13.8 18v.01M17.5 18v.01", "M6 15.5l1.5-4h7l1.5 4", "M15 13h7", "M6 8V4.500c0-1.500 1-2.500 1.500-3c.5.5 1.500 1.500 1.500 3V8z","M12 8V4.500c0-1.500 1-2.500 1.500-3c.5.5 1.500 1.500 1.500 3V8z"],
        Icon::Engine => &["M7 9h9l3 3h2v6h-2l-2 2H8l-2-3H3v-6h3z", "M9 9V5h6v4M8 5h8", "M10 14.500h5"],
        Icon::Battery => &["M3 7h16v11H3z", "M19 10.500h2.500v4H19", "M12 8.500l-3 4.500h3l-1 3.500l4-5h-3z"],
        Icon::Plane => &["M12 2c1 0 1.500 1.500 1.500 3v4l8 5v2.500l-8-2.500v4.500l2.500 2V22L12 21l-4 1v-1.500l2.500-2V14l-8 2.500V14l8-5V5c0-1.500.5-3 1.500-3z"],
        Icon::Stealth => &["M12 2l3 8l7 8l-5-1l-2 3l-3-3l-3 3l-2-3l-5 1l7-8z", "M12 8v5"],
        Icon::Rocket => &["M14 3c4 0 7 0 7 0s0 3 0 7l-8 8l-7-7z", "M16 8v.01", "M6 11l-3 1l2 3M13 18l-1 3l-3-2", "M3 21l4-4"],
        Icon::Bomb => &["M8 8l8 8c2 2 4 5 4 5s-3-2-5-4L7 9z", "M8 8c-1.500-1.500-4-1.500-5-.500c1 1 .5 3.500 2 4.500c1 .7 2 .7 2.500.5", "M8 8l.500-4.500l3 2l.5 4"],
        Icon::Missile => &["M3 21h18", "M6 21l2-5h8l2 5", "M9 16L17 5l3-2l-1 4l-8 9", "M14 9l-4-1M15.500 11l.5 4"],
        Icon::Drone => &["M9 10h6v4H9z", "M9 10L5 6M15 10l4-4M9 14l-4 4M15 14l4 4", "M2.500 6h5M16.500 6h5M2.500 18h5M16.500 18h5"],
        Icon::Swarm => &["M5 7h4M7 7v3M3.500 5h3M7.500 5h3", "M15 7h4M17 7v3M13.500 5h3M17.500 5h3", "M10 17h4M12 17v3M8.500 15h3M12.500 15h3"],
        Icon::Radio => &["M12 12v9M8 21h8", "M12 12v.01", "M8.500 8.500a5 5 0 0 0 0 7M15.500 8.500a5 5 0 0 1 0 7", "M5.500 5.500a9 9 0 0 0 0 13M18.500 5.500a9 9 0 0 1 0 13"],
        Icon::Swords => &["M4 4h3l10 10-3 3L4 7z", "M20 4h-3L7 14l3 3L20 7z", "M5 19l4-4M19 19l-4-4"],
        Icon::Shield => &["M12 3l8 3v6c0 5-3.500 8-8 9c-4.500-1-8-4-8-9V6z", "M8.500 12l2.500 2.500l4.500-5"],
        Icon::Helmet => &["M4 15c0-6 3.500-10 8-10s8 4 8 10z", "M2.500 15h19", "M7 15v2c0 1.500 2 3 5 3"],
        Icon::Vest => &["M7 3l2 3h6l2-3l3 3l-2 4v11H6V10L4 6z", "M9 12h6M9 16h6"],
        Icon::Medic => &["M9 3h6v6h6v6h-6v6H9v-6H3V9h6z"],
        Icon::Rifle => &["M2 10h15l2-2h3v3h-9l-1 3h-3l-1 4H5l1-5H2z", "M17 8V6"],
        Icon::Eye => &["M2 12c3-5 6.500-7 10-7s7 2 10 7c-3 5-6.500 7-10 7s-7-2-10-7z", "M9 12a3 3 0 1 0 6 0a3 3 0 1 0 -6 0"],
        Icon::Fort => &["M4 21V8h3v3h3V8h4v3h3V8h3v13z", "M10 21v-4a2 2 0 0 1 4 0v4"],
        Icon::Truck => &["M2 6h12v11H2z", "M14 10h5l3 4v3h-8", "M7 19v.01M17 19v.01"],
        Icon::Exo => &["M10 4a2 2 0 1 0 4 0a2 2 0 1 0 -4 0", "M12 7v7M7 9l5 1l5-1M8 22l2-8h4l2 8", "M5 12v5M19 12v5"],
        Icon::Coin => &["M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0", "M15 8.500H11a2 2 0 0 0 0 4h2a2 2 0 0 1 0 4H9M12 6v12"],
        Icon::Chart => &["M4 4v16h17", "M7 15l4-5l3 3l6-7", "M15.500 6H20v4.500"],
        Icon::Globe => &["M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0", "M3 12h18M12 3c3 3 3 15 0 18c-3-3-3-15 0-18"],
        Icon::Star => &["M12 3l2.700 5.700l6.300.8l-4.600 4.300l1.200 6.200L12 17l-5.600 3l1.200-6.200L3 9.500l6.300-.8z"],
        Icon::Factory => &["M3 21V10l6 4v-4l6 4V4h5v17z", "M7 17.500h2M12 17.500h2"],
        Icon::Oil => &["M12 3c3 4.500 6 8 6 11.500a6 6 0 0 1-12 0C6 11 9 7.500 12 3z", "M9.500 15a2.500 2.500 0 0 0 2.500 2.500"],
        Icon::Derrick => &["M8 21l4-18l4 18", "M6 21h12M9.500 15h5M10.500 10h3M9.500 15l4-5M14.500 15l-4-5"],
        Icon::Bolt => &["M13 2L5 14h6l-1 8l9-12h-6z"],
        Icon::Sun => &["M8 12a4 4 0 1 0 8 0a4 4 0 1 0 -8 0", "M12 2v3M12 19v3M2 12h3M19 12h3M5 5l2 2M17 17l2 2M19 5l-2 2M7 17l-2 2"],
        Icon::Atom => &["M11 12a1 1 0 1 0 2 0a1 1 0 1 0 -2 0", "M3 12c0-2 4-3.500 9-3.500s9 1.500 9 3.500s-4 3.500-9 3.500s-9-1.500-9-3.500z", "M7.500 4.500c1.700-1 5 1.700 7.500 6s3 8.500 1.500 9s-5-1.700-7.500-6s-3-8-1.500-9z"],
        Icon::Book => &["M12 6c-2-2-5-2.500-9-2v15c4-.5 7 0 9 2c2-2 5-2.500 9-2V4c-4-.5-7 0-9 2z", "M12 6v15"],
        Icon::Chip => &["M6 6h12v12H6z", "M10 10h4v4h-4z", "M9 6V3M15 6V3M9 21v-3M15 21v-3M6 9H3M6 15H3M21 9h-3M21 15h-3"],
        Icon::Flask => &["M9 3h6M10 3v6l-6 10a1.500 1.500 0 0 0 1.300 2h13.400a1.500 1.500 0 0 0 1.300-2l-6-10V3", "M7 15h10"],
        Icon::Satellite => &["M9 11l4-4l4 4l-4 4z", "M7 9L3 5M5 11L2 8M9 7L6 4M15 17l4 4M17 15l3 3M13 19l3 3", "M5 15a5 5 0 0 0 4 4M3 17a8 8 0 0 0 4 4"],
    }
}

/// Tessellated icon in 24x24 units scaled to `size` px.
pub struct IconMesh {
    pub verts: Vec<[f32; 2]>,
    pub idx: Vec<u32>,
}

#[derive(Default)]
pub struct IconCache {
    meshes: HashMap<(Icon, u32, u32), IconMesh>,
}

fn parse(d: &str) -> Path {
    let mut parser = PathParser::new();
    let mut builder = Path::builder();
    let mut src = Source::new(d.chars());
    if let Err(e) = parser.parse(&ParserOptions::DEFAULT, &mut src, &mut builder) {
        log::error!("icon path {d:?}: {e:?}");
    }
    builder.build()
}

pub fn tessellate(icon: Icon, size: f32, stroke: f32) -> IconMesh {
    let scale = size / 24.0;
    let mut geo: VertexBuffers<[f32; 2], u32> = VertexBuffers::new();
    let mut tess = StrokeTessellator::new();
    let opts = StrokeOptions::default()
        .with_line_width(stroke / scale)
        .with_line_cap(lyon::tessellation::LineCap::Round)
        .with_line_join(lyon::tessellation::LineJoin::Round)
        .with_tolerance(0.05 / scale.max(0.01));
    for d in path_data(icon) {
        let path = parse(d);
        let _ = tess.tessellate_path(
            &path,
            &opts,
            &mut BuffersBuilder::new(&mut geo, |v: StrokeVertex| {
                let p = v.position();
                [p.x * scale, p.y * scale]
            }),
        );
    }
    IconMesh {
        verts: geo.vertices,
        idx: geo.indices,
    }
}

impl IconCache {
    pub fn get(&mut self, icon: Icon, size: f32, stroke: f32) -> &IconMesh {
        let key = (icon, (size * 4.0) as u32, (stroke * 16.0) as u32);
        self.meshes
            .entry(key)
            .or_insert_with(|| tessellate(icon, size, stroke))
    }
}

/// The Tidemark logo: a circle with a wave, 40x40 grid.
pub fn logo_meshes(size: f32) -> (IconMesh, IconMesh) {
    let scale = size / 40.0;
    let stroke = |d: &str, w: f32| {
        let mut geo: VertexBuffers<[f32; 2], u32> = VertexBuffers::new();
        let opts = StrokeOptions::default()
            .with_line_width(w)
            .with_line_cap(lyon::tessellation::LineCap::Round)
            .with_tolerance(0.05 / scale);
        let _ = StrokeTessellator::new().tessellate_path(
            &parse(d),
            &opts,
            &mut BuffersBuilder::new(&mut geo, |v: StrokeVertex| {
                let p = v.position();
                [p.x * scale, p.y * scale]
            }),
        );
        IconMesh {
            verts: geo.vertices,
            idx: geo.indices,
        }
    };
    (
        stroke("M3 20a17 17 0 1 0 34 0a17 17 0 1 0 -34 0", 2.0),
        stroke("M5 24c5-9 9 5 14-3s9-6 16-8", 3.2),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_tessellates() {
        let all = [
            Icon::Play,
            Icon::Edit,
            Icon::Layers,
            Icon::Sliders,
            Icon::Pause,
            Icon::Cursor,
            Icon::Wave,
            Icon::Menu,
            Icon::Undo,
            Icon::Redo,
            Icon::Flag,
            Icon::Chevron,
            Icon::ChevronLeft,
            Icon::Map,
            Icon::Close,
            Icon::Grid,
            Icon::Brush,
            Icon::Check,
            Icon::Save,
            Icon::Home,
            Icon::Info,
            Icon::Download,
            Icon::Tank,
            Icon::TankHeavy,
            Icon::TankShield,
            Icon::TankElectric,
            Icon::TankAi,
            Icon::TankShell,
            Icon::Engine,
            Icon::Battery,
            Icon::Plane,
            Icon::Stealth,
            Icon::Rocket,
            Icon::Bomb,
            Icon::Missile,
            Icon::Drone,
            Icon::Swarm,
            Icon::Radio,
            Icon::Helmet,
            Icon::Vest,
            Icon::Medic,
            Icon::Rifle,
            Icon::Eye,
            Icon::Fort,
            Icon::Truck,
            Icon::Exo,
            Icon::Coin,
            Icon::Chart,
            Icon::Globe,
            Icon::Star,
            Icon::Factory,
            Icon::Oil,
            Icon::Derrick,
            Icon::Bolt,
            Icon::Sun,
            Icon::Atom,
            Icon::Book,
            Icon::Chip,
            Icon::Flask,
            Icon::Satellite,
            Icon::Swords,
            Icon::Shield,
        ];
        for i in all {
            let m = tessellate(i, 24.0, 1.8);
            assert!(m.idx.len() >= 6, "{i:?}");
            for v in &m.verts {
                assert!(
                    v[0] > -2.0 && v[0] < 26.0 && v[1] > -2.0 && v[1] < 26.0,
                    "{i:?} {v:?}"
                );
            }
        }
        let (a, b) = logo_meshes(40.0);
        assert!(!a.idx.is_empty() && !b.idx.is_empty());
    }
}
