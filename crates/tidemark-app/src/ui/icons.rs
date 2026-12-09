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
