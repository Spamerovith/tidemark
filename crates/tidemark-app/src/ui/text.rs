//! Text shaping and rendering (glyphon / cosmic-text) with Manrope.

use std::collections::HashMap;

use glyphon::{
    Attrs, Buffer, Cache, Color, Family, FontSystem, Metrics, Resolution, Shaping, SwashCache,
    TextArea, TextAtlas, TextBounds, TextRenderer, Viewport, Weight,
};

pub const FONT_FAMILY: &str = "Manrope";

pub const FONTS: [&[u8]; 4] = [
    include_bytes!("../../../../assets/fonts/Manrope-400.ttf"),
    include_bytes!("../../../../assets/fonts/Manrope-600.ttf"),
    include_bytes!("../../../../assets/fonts/Manrope-700.ttf"),
    include_bytes!("../../../../assets/fonts/Manrope-800.ttf"),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    /// Font size in physical px.
    pub size: f32,
    pub weight: u16,
    /// Letter spacing in em.
    pub spacing: f32,
    pub line_height: f32,
}

impl TextStyle {
    pub fn new(size: f32, weight: u16) -> TextStyle {
        TextStyle {
            size,
            weight,
            spacing: 0.0,
            line_height: 1.25,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    text: String,
    size: u32,
    weight: u16,
    spacing: i32,
    width: u32,
    center: bool,
}

/// A piece of text to draw this frame.
#[derive(Clone, Debug)]
pub struct TextItem {
    pub text: String,
    pub style: TextStyle,
    /// Wrap width in px (None = single line).
    pub width: Option<f32>,
    pub center: bool,
    pub pos: [f32; 2],
    pub color: [f32; 4],
    /// Clip rectangle `[x0, y0, x1, y1]`.
    pub clip: Option<[f32; 4]>,
}

pub struct TextSys {
    pub fonts: FontSystem,
    swash: SwashCache,
    pub atlas: TextAtlas,
    viewport: Viewport,
    renderers: Vec<TextRenderer>,
    buffers: HashMap<Key, (Buffer, u64)>,
    frame: u64,
}

impl TextSys {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        samples: u32,
        layers: usize,
    ) -> TextSys {
        let mut db = glyphon::fontdb::Database::new();
        for f in FONTS {
            db.load_font_data(f.to_vec());
        }
        db.set_sans_serif_family(FONT_FAMILY);
        let fonts = FontSystem::new_with_locale_and_db("ru-RU".into(), db);
        let cache = Cache::new(device);
        let mut atlas = TextAtlas::new(device, queue, &cache, format);
        let viewport = Viewport::new(device, &cache);
        let ms = wgpu::MultisampleState {
            count: samples,
            ..Default::default()
        };
        let renderers = (0..layers)
            .map(|_| TextRenderer::new(&mut atlas, device, ms, None))
            .collect();
        TextSys {
            fonts,
            swash: SwashCache::new(),
            atlas,
            viewport,
            renderers,
            buffers: HashMap::new(),
            frame: 0,
        }
    }

    /// A fresh text system for measuring only (tests, layout without GPU).
    pub fn font_system() -> FontSystem {
        let mut db = glyphon::fontdb::Database::new();
        for f in FONTS {
            db.load_font_data(f.to_vec());
        }
        db.set_sans_serif_family(FONT_FAMILY);
        FontSystem::new_with_locale_and_db("ru-RU".into(), db)
    }

    fn key(text: &str, st: &TextStyle, width: Option<f32>, center: bool) -> Key {
        Key {
            text: text.to_string(),
            size: (st.size * 8.0).round() as u32,
            weight: st.weight,
            spacing: (st.spacing * 1000.0).round() as i32,
            width: width.map(|w| (w * 2.0).round() as u32).unwrap_or(0),
            center,
        }
    }

    fn ensure(&mut self, text: &str, st: &TextStyle, width: Option<f32>, center: bool) -> &Buffer {
        let k = Self::key(text, st, width, center);
        let frame = self.frame;
        let fonts = &mut self.fonts;
        let e = self.buffers.entry(k).or_insert_with(|| {
            let mut b = Buffer::new(fonts, Metrics::new(st.size, st.size * st.line_height));
            b.set_size(width, None);
            let attrs = Attrs::new()
                .family(Family::Name(FONT_FAMILY))
                .weight(Weight(st.weight))
                .letter_spacing(st.spacing);
            let align = if center {
                Some(glyphon::cosmic_text::Align::Center)
            } else {
                None
            };
            b.set_text(text, &attrs, Shaping::Advanced, align);
            b.shape_until_scroll(fonts, false);
            (b, frame)
        });
        e.1 = frame;
        &e.0
    }

    /// Size of laid-out text in px.
    pub fn measure(&mut self, text: &str, st: &TextStyle, width: Option<f32>) -> [f32; 2] {
        let b = self.ensure(text, st, width, false);
        measure_buffer(b)
    }

    /// Shape and upload a layer of text. Call once per layer per frame.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layer: usize,
        size: (u32, u32),
        items: &[TextItem],
    ) {
        self.viewport.update(
            queue,
            Resolution {
                width: size.0,
                height: size.1,
            },
        );
        for it in items {
            self.ensure(&it.text, &it.style, it.width, it.center);
        }
        let mut areas = Vec::with_capacity(items.len());
        for it in items {
            let k = Self::key(&it.text, &it.style, it.width, it.center);
            let b = &self.buffers[&k].0;
            let c = it.color;
            let to8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            let clip = it.clip.unwrap_or([0.0, 0.0, size.0 as f32, size.1 as f32]);
            areas.push(TextArea {
                buffer: b,
                left: it.pos[0],
                top: it.pos[1],
                scale: 1.0,
                bounds: TextBounds {
                    left: clip[0] as i32,
                    top: clip[1] as i32,
                    right: clip[2].ceil() as i32,
                    bottom: clip[3].ceil() as i32,
                },
                default_color: Color::rgba(to8(c[0]), to8(c[1]), to8(c[2]), to8(c[3])),
                custom_glyphs: &[],
            });
        }
        if let Err(e) = self.renderers[layer].prepare(
            device,
            queue,
            &mut self.fonts,
            &mut self.atlas,
            &self.viewport,
            areas,
            &mut self.swash,
        ) {
            log::warn!("text prepare: {e}");
        }
    }

    pub fn render(&self, layer: usize, pass: &mut wgpu::RenderPass<'_>) {
        if let Err(e) = self.renderers[layer].render(&self.atlas, &self.viewport, pass) {
            log::warn!("text render: {e}");
        }
    }

    /// Drop buffers unused for a while and trim the atlas. Call after a frame.
    pub fn end_frame(&mut self) {
        self.frame += 1;
        if self.buffers.len() > 600 {
            let keep_after = self.frame.saturating_sub(120);
            self.buffers.retain(|_, v| v.1 >= keep_after);
        }
        self.atlas.trim();
    }
}

pub fn measure_buffer(b: &Buffer) -> [f32; 2] {
    let mut w: f32 = 0.0;
    let mut h: f32 = 0.0;
    for run in b.layout_runs() {
        w = w.max(run.line_w);
        h = h.max(run.line_top + run.line_height);
    }
    [w, h]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cyrillic_shapes_with_manrope() {
        let mut fs = TextSys::font_system();
        let mut b = Buffer::new(&mut fs, Metrics::new(20.0, 26.0));
        b.set_size(None, None);
        b.set_text(
            "Играть",
            &Attrs::new()
                .family(Family::Name(FONT_FAMILY))
                .weight(Weight(800)),
            Shaping::Advanced,
            None,
        );
        b.shape_until_scroll(&mut fs, false);
        let [w, h] = measure_buffer(&b);
        assert!(w > 40.0 && w < 120.0, "{w}");
        assert!(h > 20.0);
        // every glyph resolved to a real glyph (no .notdef)
        for run in b.layout_runs() {
            for g in run.glyphs {
                assert_ne!(g.glyph_id, 0);
            }
        }
    }
}
