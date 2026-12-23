//! Tiny software 3D: lit solids projected onto the isometric view.
//!
//! Local axes: x = forward, y = right-hand side, z = up. One unit is one pixel
//! at zoom 1, and [`TILE`] units span a map tile.

use macroquad::prelude::*;

/// Length of a tile edge in model units.
pub const TILE: f32 = 45.254_83;

const LIGHT: Vec3 = vec3(-0.55, 0.38, 0.74);
/// Direction towards the viewer in (right, front, up) view space.
const EYE: Vec3 = vec3(0.0, 2.0, 1.0);

#[derive(Clone, Copy)]
struct Vtx {
    p: Vec2,
    /// Screen direction in which the dark outline grows.
    out: Vec2,
    c: Color,
}

pub struct Model {
    origin: Vec2,
    zoom: f32,
    dir: Vec2,
    /// Added to the depth of the parts that follow (to settle close calls).
    pub bias: f32,
    /// Colour everything is blended towards, with the amount in alpha.
    pub tint: Color,
    /// Nothing is drawn above this height (unfinished buildings).
    pub max_h: f32,
    quads: Vec<[Vtx; 4]>,
    parts: Vec<(f32, usize, usize)>,
}

pub fn shade(c: Color, k: f32) -> Color {
    Color::new(
        (c.r * k).clamp(0.0, 1.0),
        (c.g * k).clamp(0.0, 1.0),
        (c.b * k).clamp(0.0, 1.0),
        c.a,
    )
}

pub fn alpha(c: Color, a: f32) -> Color {
    Color::new(c.r, c.g, c.b, a)
}

pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::new(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

pub fn rgb(r: f32, g: f32, b: f32) -> Color {
    Color::new(r, g, b, 1.0)
}

/// Appends a quad with per-corner colours (smooth gradients) to `mesh`.
pub fn push_quad(mesh: &mut Mesh, pts: [(Vec2, Color); 4]) {
    // macroquad clamps a draw call at 5000 indices, so flush in chunks.
    if mesh.indices.len() + 6 >= 4800 {
        draw_mesh(mesh);
        mesh.vertices.clear();
        mesh.indices.clear();
    }
    let base = mesh.vertices.len() as u16;
    for (p, c) in pts {
        mesh.vertices.push(Vertex::new(p.x, p.y, 0.0, 0.0, 0.0, c));
    }
    mesh.indices
        .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

impl Model {
    /// `facing` is the heading as an angle in world (tile) space.
    pub fn new(origin: Vec2, zoom: f32, facing: f32) -> Self {
        Self {
            origin,
            zoom,
            dir: Vec2::from_angle(facing),
            bias: 0.0,
            tint: Color::new(0.0, 0.0, 0.0, 0.0),
            max_h: f32::MAX,
            quads: Vec::new(),
            parts: Vec::new(),
        }
    }

    /// Local direction -> (right, front, up) view space.
    fn turn(&self, p: Vec3) -> Vec3 {
        let wx = p.x * self.dir.x - p.y * self.dir.y;
        let wy = p.x * self.dir.y + p.y * self.dir.x;
        let s = std::f32::consts::FRAC_1_SQRT_2;
        vec3((wx - wy) * s, (wx + wy) * s, p.z)
    }

    /// Local ground direction that points along a (right, front) view direction.
    pub fn unturn(&self, v: Vec2) -> Vec2 {
        let s = std::f32::consts::FRAC_1_SQRT_2;
        let w = vec2(v.x + v.y, v.y - v.x) * s;
        vec2(w.dot(self.dir), w.dot(self.dir.perp()))
    }

    /// True when a surface with this local normal can be seen.
    pub fn faces_viewer(&self, n: Vec3) -> bool {
        self.turn(n).dot(EYE) > 0.0
    }

    fn view(&self, p: Vec3) -> Vec3 {
        self.turn(p.min(vec3(f32::MAX, f32::MAX, self.max_h)))
    }

    fn flat(v: Vec3) -> Vec2 {
        vec2(v.x, v.y * 0.5 - v.z)
    }

    /// Screen position of a local point.
    pub fn at(&self, p: Vec3) -> Vec2 {
        self.origin + Self::flat(self.view(p)) * self.zoom
    }

    fn vtx(&self, v: Vec3, n: Vec3, out: Vec3, c: Color) -> Vtx {
        // Sunlight, a little sky light, and darkening towards the ground.
        let ground = 0.80 + 0.20 * (v.z / 14.0).clamp(0.0, 1.0);
        let k = (0.56 + 0.58 * n.dot(LIGHT).max(0.0) + 0.10 * n.z) * ground;
        let lit = Color::new(c.r * k, c.g * k, c.b * (k * 0.92 + 0.07), 1.0);
        Vtx {
            p: self.origin + Self::flat(v) * self.zoom,
            out: Self::flat(out).normalize_or_zero(),
            c: alpha(mix(lit, alpha(self.tint, 1.0), self.tint.a), c.a),
        }
    }

    fn part(&mut self, start: usize, centre: Vec3) {
        if self.quads.len() > start {
            let key = centre.dot(EYE) + self.bias;
            self.parts.push((key, start, self.quads.len()));
        }
    }

    /// Convex solid between two four-cornered rings; either may collapse to an
    /// edge or point, which gives wedges, gables and pyramids.
    pub fn hexa(&mut self, lo: [Vec3; 4], hi: [Vec3; 4], c: Color) {
        if lo[0].z >= self.max_h {
            return;
        }
        let a = lo.map(|p| self.view(p));
        let b = hi.map(|p| self.view(p));
        let mid = (a.iter().sum::<Vec3>() + b.iter().sum::<Vec3>()) / 8.0;
        let start = self.quads.len();
        let mut faces = vec![a, b];
        for i in 0..4 {
            let j = (i + 1) % 4;
            faces.push([a[i], a[j], b[j], b[i]]);
        }
        for f in faces {
            let mut n = (f[2] - f[0]).cross(f[3] - f[1]).normalize_or_zero();
            if n.dot(f.iter().sum::<Vec3>() / 4.0 - mid) < 0.0 {
                n = -n;
            }
            if n.dot(EYE) > 0.001 {
                let q = f.map(|p| self.vtx(p, n, p - mid, c));
                self.quads.push(q);
            }
        }
        self.part(start, mid);
    }

    /// Axis-aligned block between two corners.
    pub fn block(&mut self, a: Vec3, b: Vec3, c: Color) {
        let ring = |z: f32| [vec3(a.x, a.y, z), vec3(b.x, a.y, z), vec3(b.x, b.y, z), vec3(a.x, b.y, z)];
        self.hexa(ring(a.z), ring(b.z), c);
    }

    /// Smooth-shaded cone, cylinder or limb from `a` to `b`.
    pub fn tube(&mut self, a: Vec3, b: Vec3, ra: f32, rb: f32, c: Color) {
        if a.z.min(b.z) >= self.max_h {
            return;
        }
        let (a, b) = (self.view(a), self.view(b));
        let axis = (b - a).normalize_or_zero();
        if axis == Vec3::ZERO {
            return;
        }
        let u = axis.any_orthonormal_vector();
        let w = axis.cross(u);
        let sides = if ra.max(rb) > 1.2 { 8 } else { 4 };
        let ring: Vec<Vec3> = (0..sides)
            .map(|i| {
                let t = i as f32 / sides as f32 * std::f32::consts::TAU;
                u * t.cos() + w * t.sin()
            })
            .collect();
        let start = self.quads.len();
        for i in 0..sides {
            let (n, m) = (ring[i], ring[(i + 1) % sides]);
            // Slanted sides of a cone also face along the axis.
            let slant = axis * ((ra - rb) / a.distance(b).max(0.01));
            if (n + m + slant * 2.0).dot(EYE) > 0.0 {
                let (ln, lm) = ((n + slant).normalize(), (m + slant).normalize());
                self.quads.push([
                    self.vtx(a + n * ra, ln, n, c),
                    self.vtx(a + m * ra, lm, m, c),
                    self.vtx(b + m * rb, lm, m, c),
                    self.vtx(b + n * rb, ln, n, c),
                ]);
            }
        }
        for (o, r, n) in [(a, ra, -axis), (b, rb, axis)] {
            if n.dot(EYE) > 0.0 && r > 0.3 {
                for i in (1..sides - 1).step_by(2) {
                    let q = [0, i, i + 1, i + 2]
                        .map(|k| self.vtx(o + ring[k % sides] * r, n, ring[k % sides], c));
                    self.quads.push(q);
                }
            }
        }
        self.part(start, (a + b) * 0.5);
    }

    /// Smooth-shaded ellipsoid with radii along the local axes.
    pub fn ball(&mut self, o: Vec3, r: Vec3, c: Color) {
        if o.z - r.z >= self.max_h {
            return;
        }
        let (rows, cols) = if r.max_element() > 1.8 { (5, 8) } else { (2, 5) };
        let point = |i: usize, j: usize| {
            let (s, h) = (i as f32 / rows as f32 * std::f32::consts::PI).sin_cos();
            let (y, x) = (j as f32 / cols as f32 * std::f32::consts::TAU).sin_cos();
            vec3(x * s, y * s, h)
        };
        let start = self.quads.len();
        for i in 0..rows {
            for j in 0..cols {
                let q = [(i, j), (i, j + 1), (i + 1, j + 1), (i + 1, j)].map(|(i, j)| point(i, j));
                let n = q.map(|p| self.turn(p / r).normalize_or_zero());
                if n.iter().sum::<Vec3>().dot(EYE) > 0.0 {
                    let v = [0, 1, 2, 3].map(|k| self.vtx(self.view(o + q[k] * r), n[k], n[k], c));
                    self.quads.push(v);
                }
            }
        }
        let mid = self.view(o);
        self.part(start, mid);
    }

    /// Two-sided sheet: cloth, sails, roof slopes and painted-on details.
    pub fn sheet(&mut self, p: [Vec3; 4], c: Color) {
        self.sheet2(p, c, c);
    }

    /// Sheet fading from `c0` (first two corners) to `c1` (last two).
    pub fn sheet2(&mut self, p: [Vec3; 4], c0: Color, c1: Color) {
        if p.iter().all(|p| p.z >= self.max_h) {
            return;
        }
        let v = p.map(|p| self.view(p));
        let mid = v.iter().sum::<Vec3>() / 4.0;
        let mut n = (v[2] - v[0]).cross(v[3] - v[1]).normalize_or_zero();
        if n.dot(EYE) < 0.0 {
            n = -n;
        }
        let start = self.quads.len();
        let cols = [c0, c0, c1, c1];
        let q = [0, 1, 2, 3].map(|i| self.vtx(v[i], n, v[i] - mid, cols[i]));
        self.quads.push(q);
        self.part(start, mid);
    }

    /// Unlit sheet for things that glow.
    pub fn glow(&mut self, p: [Vec3; 4], c: Color) {
        if p.iter().all(|p| p.z >= self.max_h) {
            return;
        }
        let start = self.quads.len();
        let q = p.map(|p| Vtx { p: self.at(p), out: Vec2::ZERO, c });
        self.quads.push(q);
        let mid = self.view(p.iter().sum::<Vec3>() / 4.0);
        self.part(start, mid);
    }

    /// Draws back to front. `outline` is the width of the dark contour.
    pub fn draw_sorted(mut self, outline: f32) {
        self.parts.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.draw(outline);
    }

    /// Draws parts in the order they were added.
    pub fn draw(self, outline: f32) {
        let mut mesh = Mesh { vertices: Vec::new(), indices: Vec::new(), texture: None };
        if outline > 0.0 {
            let ink = Color::new(0.07, 0.05, 0.04, 0.85);
            let w = outline * self.zoom;
            for q in &self.quads {
                push_quad(&mut mesh, q.map(|v| (v.p + v.out * w, ink)));
            }
        }
        for (_, start, end) in &self.parts {
            for q in &self.quads[*start..*end] {
                push_quad(&mut mesh, q.map(|v| (v.p, v.c)));
            }
        }
        draw_mesh(&mesh);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projection_matches_the_map_camera() {
        // A tile along world +x must land where the isometric camera puts it.
        let m = Model::new(Vec2::ZERO, 1.0, 0.0);
        let want = crate::util::Camera::iso(vec2(1.0, 0.0));
        assert!(m.at(vec3(TILE, 0.0, 0.0)).distance(want) < 0.01);
        // Turning a quarter faces world +y.
        let m = Model::new(Vec2::ZERO, 1.0, std::f32::consts::FRAC_PI_2);
        let want = crate::util::Camera::iso(vec2(0.0, 1.0));
        assert!(m.at(vec3(TILE, 0.0, 0.0)).distance(want) < 0.01);
    }

    #[test]
    fn unfinished_models_stay_below_their_height_limit() {
        let mut m = Model::new(Vec2::ZERO, 1.0, 0.0);
        m.max_h = 10.0;
        m.block(vec3(-5.0, -5.0, 0.0), vec3(5.0, 5.0, 40.0), WHITE);
        let cut = m.quads.len();
        assert!(cut > 0);
        assert!(m.quads.iter().flatten().all(|v| v.p.y >= -10.0 - 3.6));
        m.block(vec3(-5.0, -5.0, 20.0), vec3(5.0, 5.0, 40.0), WHITE);
        assert_eq!(m.quads.len(), cut, "part above the limit was drawn");
    }
}
