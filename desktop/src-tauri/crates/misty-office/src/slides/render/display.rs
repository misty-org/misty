use crate::slides::model::shape::ObjectId;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affine {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl Affine {
    pub const IDENTITY: Affine = Affine {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    pub fn translate(x: f64, y: f64) -> Affine {
        Affine {
            e: x,
            f: y,
            ..Self::IDENTITY
        }
    }

    pub fn scale(x: f64, y: f64) -> Affine {
        Affine {
            a: x,
            d: y,
            ..Self::IDENTITY
        }
    }

    pub fn rotate_degrees(degrees: f64) -> Affine {
        let (s, c) = degrees.to_radians().sin_cos();
        Affine {
            a: c,
            b: s,
            c: -s,
            d: c,
            e: 0.0,
            f: 0.0,
        }
    }

    #[must_use]
    pub fn then_after(&self, inner: &Affine) -> Affine {
        Affine {
            a: self.a * inner.a + self.c * inner.b,
            b: self.b * inner.a + self.d * inner.b,
            c: self.a * inner.c + self.c * inner.d,
            d: self.b * inner.c + self.d * inner.d,
            e: self.a * inner.e + self.c * inner.f + self.e,
            f: self.b * inner.e + self.d * inner.f + self.f,
        }
    }

    pub fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        (
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PathCmd {
    MoveTo(f64, f64),
    LineTo(f64, f64),
    QuadTo(f64, f64, f64, f64),
    CubicTo(f64, f64, f64, f64, f64, f64),
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stop {
    pub offset: f64,
    pub color: Rgba,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Paint {
    Solid(Rgba),
    Linear {
        start: (f64, f64),
        end: (f64, f64),
        stops: Vec<Stop>,
    },
    Radial {
        center: (f64, f64),
        radius: f64,
        stops: Vec<Stop>,
    },
    Picture {
        part: String,
        frame: (f64, f64, f64, f64),
        alpha: f64,
        tile: Option<Tile>,
    },
    Pattern {
        fg: Rgba,
        bg: Rgba,
        bits: [u8; 8],
    },
}

pub const PATTERN_CELL: f64 = 9_525.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tile {
    pub offset: (f64, f64),
    pub scale: (f64, f64),
    pub flip: (bool, bool),
    pub align: (f64, f64),
    pub dpi: f64,
}

impl Paint {
    pub fn representative(&self) -> Option<Rgba> {
        match self {
            Paint::Solid(c) => Some(*c),
            Paint::Linear { stops, .. } | Paint::Radial { stops, .. } => {
                stops.first().map(|s| s.color)
            }
            Paint::Picture { .. } => None,
            Paint::Pattern { fg, bg, bits } => {
                let set: u32 = bits.iter().map(|b| b.count_ones()).sum();
                let w = f64::from(set) / 64.0;
                let mix =
                    |x: u8, y: u8| (f64::from(x) * w + f64::from(y) * (1.0 - w)).round() as u8;
                Some(Rgba {
                    r: mix(fg.r, bg.r),
                    g: mix(fg.g, bg.g),
                    b: mix(fg.b, bg.b),
                    a: mix(fg.a, bg.a),
                })
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cap {
    Butt,
    Round,
    Square,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Join {
    Round,
    Bevel,
    Miter(f64),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stroke {
    pub paint: Paint,
    pub width: f64,
    pub dash: Vec<f64>,
    pub cap: Cap,
    pub join: Join,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glyph {
    pub id: u32,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Layer {
    Background,
    Master,
    Layout,
    Slide,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DisplayItem {
    Path {
        object: Option<ObjectId>,
        layer: Layer,
        transform: Affine,
        path: Vec<PathCmd>,
        fill: Option<Paint>,
        stroke: Option<Stroke>,
    },
    GlyphRun {
        object: Option<ObjectId>,
        layer: Layer,
        transform: Affine,
        face: String,
        size: f64,
        glyphs: Vec<Glyph>,
        fill: Paint,
        text: String,
    },
    Blurred {
        object: Option<ObjectId>,
        layer: Layer,
        transform: Affine,
        path: Vec<PathCmd>,
        color: Rgba,
        filled: bool,
        grow: f64,
        sigma: f64,
    },
}

const BLUR_STEPS: usize = 6;

impl DisplayItem {
    #[must_use]
    pub fn stepped(&self) -> Vec<DisplayItem> {
        let DisplayItem::Blurred {
            object,
            layer,
            transform,
            path,
            color,
            filled,
            grow,
            sigma,
        } = self
        else {
            return vec![self.clone()];
        };
        let reach = grow.max(0.0) + 2.0 * sigma.max(0.0);
        let alpha = f64::from(color.a);
        let tint = |a: f64| {
            Paint::Solid(Rgba {
                a: a.round().clamp(0.0, 255.0) as u8,
                ..*color
            })
        };
        let item = |fill: Option<Paint>, stroke: Option<Stroke>| DisplayItem::Path {
            object: *object,
            layer: *layer,
            transform: *transform,
            path: path.clone(),
            fill,
            stroke,
        };
        let mut out = Vec::with_capacity(BLUR_STEPS + 1);
        if *filled {
            out.push(item(Some(tint(alpha * 0.5)), None));
        }
        for k in (1..=BLUR_STEPS).rev() {
            out.push(item(
                None,
                Some(Stroke {
                    paint: tint(alpha / (BLUR_STEPS as f64 * 0.9)),
                    width: 2.0 * reach * k as f64 / BLUR_STEPS as f64,
                    dash: Vec::new(),
                    cap: Cap::Round,
                    join: Join::Round,
                }),
            ));
        }
        out
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DisplayList {
    pub width: f64,
    pub height: f64,
    pub items: Vec<DisplayItem>,
}
