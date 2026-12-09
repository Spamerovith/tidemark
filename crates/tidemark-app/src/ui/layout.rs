//! Declarative element tree laid out with taffy (flexbox) and emitted into
//! draw layers. Sizes are in logical px; emission scales by the DPR.

use taffy::prelude::*;

use super::icons::{Icon, IconCache};
use super::text::{TextItem, TextStyle, TextSys};
use super::{theme, with_alpha, Layer, Quad, Rgba};
use crate::actions::Action;

#[derive(Clone, Debug)]
pub enum Bg {
    None,
    Glass { radius: f32 },
    Solid { color: Rgba, radius: f32 },
}

#[derive(Clone, Debug)]
pub struct TextSpec {
    pub text: String,
    pub size: f32,
    pub weight: u16,
    pub color: Rgba,
    pub spacing: f32,
    pub wrap: bool,
    pub center: bool,
}

#[derive(Clone, Debug)]
pub enum Content {
    None,
    Text(TextSpec),
    Icon {
        icon: Icon,
        size: f32,
        stroke: f32,
        color: Rgba,
    },
    Logo {
        size: f32,
    },
}

#[derive(Clone, Debug)]
pub struct El {
    pub style: Style,
    pub bg: Bg,
    pub border: Option<(f32, Rgba)>,
    pub shadow: Option<(f32, f32, Rgba)>, // blur, y offset, colour
    pub content: Content,
    pub action: Option<Action>,
    pub disabled: bool,
    pub opacity: f32,
    pub children: Vec<El>,
}

impl Default for El {
    fn default() -> Self {
        El {
            style: Style::default(),
            bg: Bg::None,
            border: None,
            shadow: None,
            content: Content::None,
            action: None,
            disabled: false,
            opacity: 1.0,
            children: Vec::new(),
        }
    }
}

pub fn px(v: f32) -> LengthPercentage {
    length(v)
}

impl El {
    pub fn new(style: Style) -> El {
        El {
            style,
            ..Default::default()
        }
    }
    pub fn row() -> El {
        El::new(Style {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            ..Default::default()
        })
    }
    pub fn col() -> El {
        El::new(Style {
            flex_direction: FlexDirection::Column,
            ..Default::default()
        })
    }
    pub fn text(text: impl Into<String>, size: f32, weight: u16, color: Rgba) -> El {
        El {
            content: Content::Text(TextSpec {
                text: text.into(),
                size,
                weight,
                color,
                spacing: 0.0,
                wrap: false,
                center: false,
            }),
            ..Default::default()
        }
    }
    pub fn icon(icon: Icon, size: f32, stroke: f32, color: Rgba) -> El {
        El {
            style: Style {
                size: Size {
                    width: length(size),
                    height: length(size),
                },
                flex_shrink: 0.0,
                ..Default::default()
            },
            content: Content::Icon {
                icon,
                size,
                stroke,
                color,
            },
            ..Default::default()
        }
    }
    pub fn wrap(mut self) -> El {
        if let Content::Text(t) = &mut self.content {
            t.wrap = true;
        }
        self
    }
    pub fn centered_text(mut self) -> El {
        if let Content::Text(t) = &mut self.content {
            t.center = true;
            t.wrap = true;
        }
        self.style.size.width = percent(1.0);
        self
    }
    pub fn spacing(mut self, em: f32) -> El {
        if let Content::Text(t) = &mut self.content {
            t.spacing = em;
        }
        self
    }
    pub fn style(mut self, f: impl FnOnce(&mut Style)) -> El {
        f(&mut self.style);
        self
    }
    pub fn size(mut self, w: f32, h: f32) -> El {
        self.style.size = Size {
            width: length(w),
            height: length(h),
        };
        self
    }
    pub fn height(mut self, h: f32) -> El {
        self.style.size.height = length(h);
        self
    }
    pub fn width(mut self, w: f32) -> El {
        self.style.size.width = length(w);
        self
    }
    pub fn grow(mut self) -> El {
        self.style.flex_grow = 1.0;
        self.style.flex_basis = length(0.0);
        self.style.min_size.width = length(0.0);
        self
    }
    pub fn gap(mut self, g: f32) -> El {
        self.style.gap = Size {
            width: length(g),
            height: length(g),
        };
        self
    }
    pub fn pad(mut self, t: f32, r: f32, b: f32, l: f32) -> El {
        self.style.padding = Rect {
            top: px(t),
            right: px(r),
            bottom: px(b),
            left: px(l),
        };
        self
    }
    pub fn center(mut self) -> El {
        self.style.align_items = AlignItems::CENTER;
        self.style.justify_content = JustifyContent::CENTER;
        self
    }
    pub fn glass(mut self, radius: f32) -> El {
        self.bg = Bg::Glass { radius };
        self.shadow = Some((30.0, 10.0, theme::SHADOW));
        self
    }
    pub fn solid(mut self, color: Rgba, radius: f32) -> El {
        self.bg = Bg::Solid { color, radius };
        self
    }
    pub fn border(mut self, w: f32, c: Rgba) -> El {
        self.border = Some((w, c));
        self
    }
    pub fn shadow(mut self, blur: f32, dy: f32, c: Rgba) -> El {
        self.shadow = Some((blur, dy, c));
        self
    }
    pub fn on(mut self, a: Action) -> El {
        self.action = Some(a);
        self
    }
    pub fn disabled(mut self, d: bool) -> El {
        self.disabled = d;
        self
    }
    pub fn opacity(mut self, o: f32) -> El {
        self.opacity = o;
        self
    }
    pub fn child(mut self, c: El) -> El {
        self.children.push(c);
        self
    }
    pub fn children(mut self, c: impl IntoIterator<Item = El>) -> El {
        self.children.extend(c);
        self
    }
    /// Absolutely positioned inside the parent.
    pub fn abs(
        mut self,
        top: Option<f32>,
        right: Option<f32>,
        bottom: Option<f32>,
        left: Option<f32>,
    ) -> El {
        self.style.position = Position::Absolute;
        let f = |v: Option<f32>| v.map(length).unwrap_or(auto());
        self.style.inset = Rect {
            top: f(top),
            right: f(right),
            bottom: f(bottom),
            left: f(left),
        };
        self
    }
}

/// Clickable region produced by emission.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub action: Action,
    pub rect: [f32; 4], // physical px
    pub disabled: bool,
}

/// Per-element visual state supplied by the caller (press animation).
pub trait Visual {
    /// Scale applied to an element with this action (press feedback).
    fn press_scale(&self, a: Action) -> f32;
}

struct Ctx<'a> {
    text: &'a mut TextSys,
    dpr: f32,
}

fn text_style(t: &TextSpec, dpr: f32) -> TextStyle {
    TextStyle {
        size: t.size * dpr,
        weight: t.weight,
        spacing: t.spacing,
        line_height: 1.3,
    }
}

/// Lay out `root` in a box of `size` logical px at `origin`, then emit draw
/// commands into `layer` and clickable regions into `hits`.
#[allow(clippy::too_many_arguments)]
pub fn render(
    root: &El,
    origin: [f32; 2],
    size: [f32; 2],
    dpr: f32,
    opacity: f32,
    text: &mut TextSys,
    icons: &mut IconCache,
    vis: &dyn Visual,
    layer: &mut Layer,
    hits: &mut Vec<Hit>,
) {
    let mut tree: TaffyTree<usize> = TaffyTree::new();
    let mut flat: Vec<&El> = Vec::new();
    fn build<'e>(tree: &mut TaffyTree<usize>, flat: &mut Vec<&'e El>, el: &'e El) -> NodeId {
        let idx = flat.len();
        flat.push(el);
        let kids: Vec<NodeId> = el.children.iter().map(|c| build(tree, flat, c)).collect();
        let node = tree
            .new_with_children(el.style.clone(), &kids)
            .expect("taffy node");
        tree.set_node_context(node, Some(idx)).expect("taffy ctx");
        node
    }
    let root_id = build(&mut tree, &mut flat, root);
    let ctx = Ctx { text, dpr };
    let avail = Size {
        width: AvailableSpace::Definite(size[0]),
        height: AvailableSpace::Definite(size[1]),
    };
    tree.compute_layout_with_measure(root_id, avail, |input, _node, idx, _style| {
        let known = input.known_dimensions;
        let avail = input.available_space;
        let Some(&mut i) = idx else {
            return taffy::LayoutOutput::from_outer_size(Size::ZERO);
        };
        let el = flat[i];
        match &el.content {
            Content::Text(t) => {
                let st = text_style(t, ctx.dpr);
                let width = if t.wrap {
                    known.width.or(match avail.width {
                        AvailableSpace::Definite(w) => Some(w),
                        _ => None,
                    })
                } else {
                    None
                };
                let [w, h] = ctx.text.measure(&t.text, &st, width.map(|w| w * ctx.dpr));
                taffy::LayoutOutput::from_outer_size(Size {
                    width: known.width.unwrap_or(w / ctx.dpr + 0.5),
                    height: known.height.unwrap_or(h / ctx.dpr),
                })
            }
            _ => taffy::LayoutOutput::from_outer_size(Size {
                width: known.width.unwrap_or(0.0),
                height: known.height.unwrap_or(0.0),
            }),
        }
    })
    .expect("layout");

    struct Xf {
        origin: [f32; 2],
        center: [f32; 2],
        scale: f32,
        opacity: f32,
    }
    #[allow(clippy::too_many_arguments)]
    fn emit(
        tree: &TaffyTree<usize>,
        flat: &[&El],
        node: NodeId,
        parent: [f32; 2],
        xf: &Xf,
        dpr: f32,
        icons: &mut IconCache,
        vis: &dyn Visual,
        layer: &mut Layer,
        hits: &mut Vec<Hit>,
    ) {
        let l = tree.layout(node).expect("layout");
        let i = *tree.get_node_context(node).expect("ctx");
        let el = flat[i];
        let pos = [parent[0] + l.location.x, parent[1] + l.location.y];
        let sz = [l.size.width, l.size.height];
        let mut scale = xf.scale;
        let mut center = xf.center;
        let opacity = xf.opacity * el.opacity * if el.disabled { 0.45 } else { 1.0 };
        if let Some(a) = el.action {
            let s = vis.press_scale(a);
            if s != 1.0 {
                // nested scale about this element's centre
                let c = [pos[0] + sz[0] * 0.5, pos[1] + sz[1] * 0.5];
                let tc = map_pt(c, xf);
                center = tc;
                scale = xf.scale * s;
            }
        }
        let xf2 = Xf {
            origin: xf.origin,
            center,
            scale,
            opacity,
        };
        // physical rect
        let p0 = map_pt2(pos, &xf2, xf);
        let p1 = map_pt2([pos[0] + sz[0], pos[1] + sz[1]], &xf2, xf);
        let rect = [
            p0[0] * dpr,
            p0[1] * dpr,
            (p1[0] - p0[0]) * dpr,
            (p1[1] - p0[1]) * dpr,
        ];
        let k = dpr * scale;
        if let Some((blur, dy, c)) = el.shadow {
            let r = match el.bg {
                Bg::Glass { radius } | Bg::Solid { radius, .. } => radius,
                Bg::None => 0.0,
            };
            layer.quads.push(Quad::shadow(
                [rect[0], rect[1] + dy * k, rect[2], rect[3]],
                r * k,
                blur * 0.5 * k,
                with_alpha(c, opacity),
            ));
        }
        match &el.bg {
            Bg::None => {
                if let Some((w, c)) = el.border {
                    layer.quads.push(
                        Quad::solid(rect, 0.0, [0.0; 4]).with_border(w * k, with_alpha(c, opacity)),
                    );
                }
            }
            Bg::Glass { radius } => {
                let mut q = Quad::glass(rect, radius * k, k).faded(opacity);
                if let Some((w, c)) = el.border {
                    q = q.with_border(w * k, with_alpha(c, opacity));
                }
                layer.quads.push(q);
            }
            Bg::Solid { color, radius } => {
                let mut q = Quad::solid(rect, radius * k, with_alpha(*color, opacity));
                if let Some((w, c)) = el.border {
                    q = q.with_border(w * k, with_alpha(c, opacity));
                }
                layer.quads.push(q);
            }
        }
        match &el.content {
            Content::None => {}
            Content::Text(t) => {
                let st = TextStyle {
                    size: t.size * k,
                    weight: t.weight,
                    spacing: t.spacing,
                    line_height: 1.3,
                };
                layer.texts.push(TextItem {
                    text: t.text.clone(),
                    style: st,
                    width: if t.wrap { Some(rect[2] + 1.0) } else { None },
                    center: t.center,
                    pos: [rect[0], rect[1]],
                    color: with_alpha(t.color, opacity),
                    clip: None,
                });
            }
            Content::Icon {
                icon,
                size,
                stroke,
                color,
            } => {
                let s = size * k;
                let at = [rect[0] + (rect[2] - s) * 0.5, rect[1] + (rect[3] - s) * 0.5];
                layer.icon(icons, *icon, at, s, stroke * k, with_alpha(*color, opacity));
            }
            Content::Logo { size } => {
                let s = size * k;
                let (circle, wave) = super::icons::logo_meshes(s);
                let at = [rect[0] + (rect[2] - s) * 0.5, rect[1] + (rect[3] - s) * 0.5];
                layer.mesh(&circle, at, 1.0, with_alpha([1.0, 1.0, 1.0, 0.55], opacity));
                layer.mesh(&wave, at, 1.0, with_alpha(theme::ACCENT, opacity));
            }
        }
        if let Some(a) = el.action {
            hits.push(Hit {
                action: a,
                rect,
                disabled: el.disabled,
            });
        }
        for &c in tree.children(node).expect("children").iter() {
            emit(tree, flat, c, pos, &xf2, dpr, icons, vis, layer, hits);
        }
    }
    // layout coordinates are relative; `origin` is in logical px
    fn map_pt(p: [f32; 2], xf: &Xf) -> [f32; 2] {
        let q = [p[0] + xf.origin[0], p[1] + xf.origin[1]];
        [
            xf.center[0] + (q[0] - xf.center[0]) * xf.scale,
            xf.center[1] + (q[1] - xf.center[1]) * xf.scale,
        ]
    }
    fn map_pt2(p: [f32; 2], xf: &Xf, _parent: &Xf) -> [f32; 2] {
        map_pt(p, xf)
    }
    let xf = Xf {
        origin,
        center: [0.0, 0.0],
        scale: 1.0,
        opacity,
    };
    emit(
        &tree,
        &flat,
        root_id,
        [0.0, 0.0],
        &xf,
        dpr,
        icons,
        vis,
        layer,
        hits,
    );
}
