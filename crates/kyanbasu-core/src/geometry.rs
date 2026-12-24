use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vec2 {
    pub x: f64,
    pub y: f64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}
impl Default for Affine {
    fn default() -> Self {
        Self::IDENTITY
    }
}
impl Affine {
    pub const IDENTITY: Self = Self {
        a: 1.,
        b: 0.,
        c: 0.,
        d: 1.,
        e: 0.,
        f: 0.,
    };
    pub fn translate(x: f64, y: f64) -> Self {
        Self {
            e: x,
            f: y,
            ..Self::IDENTITY
        }
    }
    pub fn scale(x: f64, y: f64) -> Self {
        Self {
            a: x,
            d: y,
            ..Self::IDENTITY
        }
    }
    pub fn det(self) -> f64 {
        self.a * self.d - self.b * self.c
    }
    /// Canonical O(2) factorization as rotation followed (on the right) by an X flip.
    pub fn decompose_o2(self) -> (f64, bool) {
        if self.det() < 0. {
            ((-self.b).atan2(-self.a).to_degrees(), true)
        } else {
            (self.b.atan2(self.a).to_degrees(), false)
        }
    }
    pub fn rotate_deg(degrees: f64) -> Self {
        let r = degrees.to_radians();
        let (sin, cos) = r.sin_cos();
        Self {
            a: cos,
            b: sin,
            c: -sin,
            d: cos,
            e: 0.,
            f: 0.,
        }
    }
    /// Composition in drawing order. `self.mul(rhs)` applies rhs first.
    pub fn mul(self, rhs: Self) -> Self {
        Self {
            a: self.a * rhs.a + self.c * rhs.b,
            b: self.b * rhs.a + self.d * rhs.b,
            c: self.a * rhs.c + self.c * rhs.d,
            d: self.b * rhs.c + self.d * rhs.d,
            e: self.a * rhs.e + self.c * rhs.f + self.e,
            f: self.b * rhs.e + self.d * rhs.f + self.f,
        }
    }
    pub fn inverse(self) -> Option<Self> {
        let det = self.det();
        if !det.is_finite() || det.abs() <= f64::EPSILON {
            return None;
        }
        let inv = 1. / det;
        Some(Self {
            a: self.d * inv,
            b: -self.b * inv,
            c: -self.c * inv,
            d: self.a * inv,
            e: (self.c * self.f - self.d * self.e) * inv,
            f: (self.b * self.e - self.a * self.f) * inv,
        })
    }
    pub fn apply(self, p: Point) -> Point {
        Point {
            x: self.a * p.x + self.c * p.y + self.e,
            y: self.b * p.x + self.d * p.y + self.f,
        }
    }
    pub fn linear_apply(self, v: Vec2) -> Vec2 {
        Vec2 {
            x: self.a * v.x + self.c * v.y,
            y: self.b * v.x + self.d * v.y,
        }
    }
    pub fn rotation_deg(self) -> f64 {
        self.decompose_o2().0
    }
    pub fn is_translation(self) -> bool {
        (self.a - 1.).abs() <= 1e-9
            && self.b.abs() <= 1e-9
            && self.c.abs() <= 1e-9
            && (self.d - 1.).abs() <= 1e-9
    }
    pub fn coefficients(self) -> [f64; 6] {
        [self.a, self.b, self.c, self.d, self.e, self.f]
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}
impl Rect {
    pub fn contains(self, p: Point) -> bool {
        self.width > 0.
            && self.height > 0.
            && p.x >= self.x
            && p.y >= self.y
            && p.x <= self.x + self.width
            && p.y <= self.y + self.height
    }
    pub fn intersection(self, b: Self) -> Self {
        let x = self.x.max(b.x);
        let y = self.y.max(b.y);
        Self {
            x,
            y,
            width: ((self.x + self.width).min(b.x + b.width) - x).max(0.),
            height: ((self.y + self.height).min(b.y + b.height) - y).max(0.),
        }
    }
    pub fn union(self, b: Self) -> Self {
        let x = self.x.min(b.x);
        let y = self.y.min(b.y);
        Self {
            x,
            y,
            width: (self.x + self.width).max(b.x + b.width) - x,
            height: (self.y + self.height).max(b.y + b.height) - y,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Viewport {
    pub width: f64,
    pub height: f64,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Camera {
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
}
impl Default for Camera {
    fn default() -> Self {
        Self {
            x: 0.,
            y: 0.,
            zoom: 1.,
        }
    }
}
impl Camera {
    pub fn new(x: f64, y: f64, zoom: f64) -> Self {
        Self {
            x,
            y,
            zoom: zoom.clamp(0.02, 256.),
        }
    }
    pub fn world_to_view(self, p: Point) -> Point {
        Point {
            x: p.x * self.zoom + self.x,
            y: p.y * self.zoom + self.y,
        }
    }
    pub fn view_to_world(self, p: Point) -> Point {
        Point {
            x: (p.x - self.x) / self.zoom,
            y: (p.y - self.y) / self.zoom,
        }
    }
    pub fn anchored_zoom(self, anchor: Point, delta: f64) -> Self {
        let p = self.view_to_world(anchor);
        let z = (self.zoom * (1. + delta)).clamp(0.02, 256.);
        Self::new(anchor.x - p.x * z, anchor.y - p.y * z, z)
    }
    pub fn zoom_to_fit(bounds: Rect, viewport: Viewport) -> Self {
        let z = (viewport.width / bounds.width)
            .min(viewport.height / bounds.height)
            .clamp(0.02, 256.);
        Self::new(
            viewport.width / 2. - (bounds.x + bounds.width / 2.) * z,
            viewport.height / 2. - (bounds.y + bounds.height / 2.) * z,
            z,
        )
    }
}

impl crate::NodeInit {
    pub(crate) fn orientation(&self) -> Affine {
        Affine::rotate_deg(self.rotation).mul(Affine::scale(
            if self.flip_x { -1. } else { 1. },
            if self.flip_y { -1. } else { 1. },
        ))
    }
    pub(crate) fn set_orientation(&mut self, transform: Affine) -> crate::ResultOf<()> {
        // Retain the Y flag when changing bases to avoid spurious instance overrides.
        let (angle, reflected) = transform.decompose_o2();
        self.rotation =
            crate::model::normalize_rotation(if self.flip_y { angle + 180. } else { angle })?;
        self.flip_x = reflected ^ self.flip_y;
        Ok(())
    }
}
