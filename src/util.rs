//! Shared math, camera and drawing helpers.

use macroquad::prelude::*;
use serde::{Deserialize, Serialize};

pub const MAP_W: i32 = 96;
pub const MAP_H: i32 = 96;

/// Wall-clock seconds since the process started.
/// Browsers (wasm) have no OS clock exposed to std, so use macroquad's timer there.
pub fn now_secs() -> u64 {
    #[cfg(target_arch = "wasm32")]
    {
        macroquad::time::get_time() as u64
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }
}

/// Isometric tile footprint (2:1 diamonds).
pub const TILE_W: f32 = 64.0;
pub const TILE_H: f32 = 32.0;

// ---------------------------------------------------------------------------
// Deterministic RNG (xorshift64*) so maps and tests are reproducible.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Rng(pub u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        let s = (seed ^ 0x9E37_79B9_7F4A_7C15).wrapping_mul(0xBF58_476D_1CE4_E5B9) | 1;
        Rng(s)
    }

    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32) as u32
    }

    /// Uniform float in [0, 1).
    pub fn f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / 16_777_216.0
    }

    /// Uniform integer in [a, b).
    pub fn range(&mut self, a: i32, b: i32) -> i32 {
        if b <= a {
            return a;
        }
        a + (self.next_u32() % (b - a) as u32) as i32
    }

    /// Uniform float in [a, b).
    pub fn range_f32(&mut self, a: f32, b: f32) -> f32 {
        a + self.f32() * (b - a)
    }

    pub fn chance(&mut self, p: f32) -> bool {
        self.f32() < p
    }

    /// Random point inside a circle of the given radius.
    pub fn in_circle(&mut self, radius: f32) -> Vec2 {
        let angle = self.f32() * std::f32::consts::TAU;
        let r = self.f32().sqrt() * radius;
        vec2(angle.cos() * r, angle.sin() * r)
    }
}

// ---------------------------------------------------------------------------
// Isometric camera
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    /// World-space point shown in the middle of the viewport.
    pub center: Vec2,
    pub zoom: f32,
    pub viewport: Vec2,
}

impl Camera {
    pub fn new() -> Self {
        Self {
            center: vec2(MAP_W as f32 / 2.0, MAP_H as f32 / 2.0),
            zoom: 1.0,
            viewport: vec2(1280.0, 800.0),
        }
    }

    /// World (tile units) -> unzoomed isometric screen offset.
    pub fn iso(p: Vec2) -> Vec2 {
        vec2((p.x - p.y) * TILE_W * 0.5, (p.x + p.y) * TILE_H * 0.5)
    }

    /// Inverse of [`Camera::iso`].
    pub fn un_iso(p: Vec2) -> Vec2 {
        let a = p.x / (TILE_W * 0.5);
        let b = p.y / (TILE_H * 0.5);
        vec2((a + b) * 0.5, (b - a) * 0.5)
    }

    pub fn world_to_screen(&self, p: Vec2) -> Vec2 {
        (Self::iso(p) - Self::iso(self.center)) * self.zoom + self.viewport * 0.5
    }

    pub fn screen_to_world(&self, s: Vec2) -> Vec2 {
        Self::un_iso((s - self.viewport * 0.5) / self.zoom + Self::iso(self.center))
    }

    pub fn clamp(&mut self) {
        self.center.x = self.center.x.clamp(0.0, MAP_W as f32);
        self.center.y = self.center.y.clamp(0.0, MAP_H as f32);
    }
}

impl Default for Camera {
    fn default() -> Self {
        Self::new()
    }
}

/// Inclusive range of tiles that can be on screen, with a small margin.
pub fn visible_tile_bounds(cam: &Camera) -> (i32, i32, i32, i32) {
    let corners = [
        vec2(0.0, 0.0),
        vec2(cam.viewport.x, 0.0),
        vec2(0.0, cam.viewport.y),
        cam.viewport,
    ];
    let mut min = vec2(f32::MAX, f32::MAX);
    let mut max = vec2(f32::MIN, f32::MIN);
    for c in corners {
        let w = cam.screen_to_world(c);
        min = min.min(w);
        max = max.max(w);
    }
    (
        (min.x.floor() as i32 - 1).max(0),
        (min.y.floor() as i32 - 1).max(0),
        (max.x.ceil() as i32 + 1).min(MAP_W - 1),
        (max.y.ceil() as i32 + 1).min(MAP_H - 1),
    )
}

// ---------------------------------------------------------------------------
// Palette
// ---------------------------------------------------------------------------

pub fn gold() -> Color {
    Color::new(0.92, 0.78, 0.35, 1.0)
}

pub fn parchment() -> Color {
    Color::new(0.91, 0.86, 0.73, 1.0)
}

pub fn panel() -> Color {
    Color::new(0.09, 0.08, 0.06, 0.96)
}

pub fn player_color(id: u32) -> Color {
    match id {
        0 => Color::new(0.35, 0.55, 0.92, 1.0),
        1 => Color::new(0.88, 0.32, 0.26, 1.0),
        2 => Color::new(0.36, 0.68, 0.30, 1.0),
        3 => Color::new(0.85, 0.67, 0.22, 1.0),
        _ => Color::new(0.75, 0.75, 0.7, 1.0),
    }
}

// ---------------------------------------------------------------------------
// Drawing helpers
// ---------------------------------------------------------------------------

/// Filled isometric diamond centred at `c`.
pub fn draw_diamond(c: Vec2, hw: f32, hh: f32, color: Color) {
    draw_triangle(
        vec2(c.x, c.y - hh),
        vec2(c.x + hw, c.y),
        vec2(c.x, c.y + hh),
        color,
    );
    draw_triangle(
        vec2(c.x, c.y - hh),
        vec2(c.x - hw, c.y),
        vec2(c.x, c.y + hh),
        color,
    );
}

/// Outline of an ellipse, approximated with line segments.
pub fn draw_ellipse_ring(c: Vec2, rx: f32, ry: f32, thickness: f32, color: Color) {
    let segments = 32;
    let mut prev = vec2(c.x + rx, c.y);
    for i in 1..=segments {
        let a = i as f32 / segments as f32 * std::f32::consts::TAU;
        let p = vec2(c.x + a.cos() * rx, c.y + a.sin() * ry);
        draw_line(prev.x, prev.y, p.x, p.y, thickness, color);
        prev = p;
    }
}

/// Filled ellipse via a horizontal-line approximation (works with any zoom).
pub fn draw_ellipse_fill(c: Vec2, rx: f32, ry: f32, color: Color) {
    let steps = 18;
    for i in 0..steps {
        let t = (i as f32 + 0.5) / steps as f32; // 0..1 vertical
        let y = c.y - ry + t * 2.0 * ry;
        let k = 1.0 - ((y - c.y) / ry).powi(2);
        if k <= 0.0 {
            continue;
        }
        let half = rx * k.sqrt();
        draw_line(c.x - half, y, c.x + half, y, 1.5, color);
    }
}

/// Stable per-tile hash used for terrain variation.
pub fn hash2(x: i32, y: i32) -> u32 {
    let mut h = (x as u32).wrapping_mul(374_761_393) ^ (y as u32).wrapping_mul(668_265_263);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^ (h >> 16)
}

pub fn format_time(t: f32) -> String {
    let secs = t.max(0.0) as u32;
    format!("{:02}:{:02}", secs / 60, secs % 60)
}
