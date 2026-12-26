//! Procedural 3D models for buildings. These never turn, so parts are simply
//! added back to front: the visible faces are +x (lower right) and +y (lower left).

use macroquad::prelude::*;

use crate::entity::*;
use crate::model::{Model, mix, rgb, shade};
use crate::units::flag;
use crate::util::{gold, player_color};

const STONE: Color = Color::new(0.70, 0.67, 0.61, 1.0);
const PLASTER: Color = Color::new(0.90, 0.82, 0.66, 1.0);
const TIMBER: Color = Color::new(0.36, 0.24, 0.15, 1.0);
const PLANK: Color = Color::new(0.58, 0.42, 0.26, 1.0);
const THATCH: Color = Color::new(0.80, 0.65, 0.36, 1.0);
const TILES: Color = Color::new(0.72, 0.34, 0.22, 1.0);
const SLATE: Color = Color::new(0.38, 0.45, 0.58, 1.0);
const DARK: Color = Color::new(0.14, 0.10, 0.08, 1.0);
const GLOW: Color = Color::new(1.0, 0.82, 0.45, 1.0);
const HAY: Color = Color::new(0.88, 0.73, 0.34, 1.0);

#[derive(Clone, Copy)]
enum Side {
    /// Lower-left face, spanning x.
    Y(f32),
    /// Lower-right face, spanning y.
    X(f32),
}

/// Point on a wall: `a` along it, `z` up.
fn on(side: Side, a: f32, z: f32) -> Vec3 {
    match side {
        Side::Y(y) => vec3(a, y, z),
        Side::X(x) => vec3(x, a, z),
    }
}

fn patch(m: &mut Model, s: Side, a0: f32, a1: f32, z0: f32, z1: f32, c: Color) {
    m.sheet([on(s, a0, z1), on(s, a1, z1), on(s, a1, z0), on(s, a0, z0)], c);
}

fn window(m: &mut Model, s: Side, a: f32, z: f32, time: f32) {
    patch(m, s, a - 3.6, a + 3.6, z - 4.6, z + 4.6, TIMBER);
    let k = 0.86 + 0.14 * (time * 6.0 + a).sin();
    m.glow([on(s, a - 2.4, z + 3.4), on(s, a + 2.4, z + 3.4), on(s, a + 2.4, z - 3.4), on(s, a - 2.4, z - 3.4)], shade(GLOW, k));
    patch(m, s, a - 0.4, a + 0.4, z - 3.4, z + 3.4, TIMBER);
    patch(m, s, a - 2.4, a + 2.4, z - 0.4, z + 0.4, TIMBER);
}

/// Arched opening: `c` fills a rectangle topped by a half-round.
fn arch(m: &mut Model, s: Side, a: f32, half: f32, z0: f32, h: f32, c: Color) {
    let spring = z0 + h - half;
    patch(m, s, a - half, a + half, z0, spring, c);
    for k in 0..4 {
        let (t0, t1) = (k as f32 / 4.0 * std::f32::consts::PI, (k + 1) as f32 / 4.0 * std::f32::consts::PI);
        m.sheet(
            [
                on(s, a, spring),
                on(s, a, spring),
                on(s, a + t0.cos() * half, spring + t0.sin() * half),
                on(s, a + t1.cos() * half, spring + t1.sin() * half),
            ],
            c,
        );
    }
}

fn door(m: &mut Model, s: Side, a: f32, half: f32, z0: f32, h: f32, frame: Color) {
    arch(m, s, a, half + 1.8, z0, h + 1.8, frame);
    arch(m, s, a, half, z0, h, PLANK);
    for k in -1i32..=1 {
        patch(m, s, a + k as f32 * half * 0.5 - 0.3, a + k as f32 * half * 0.5 + 0.3, z0, z0 + h * 0.7, TIMBER);
    }
    patch(m, s, a - half, a + half, z0 + h * 0.3, z0 + h * 0.3 + 1.2, DARK);
}

/// Staggered stonework on a wall from `a0` to `a1`.
fn masonry(m: &mut Model, s: Side, a0: f32, a1: f32, z0: f32, z1: f32, c: Color) {
    let rows = ((z1 - z0) / 6.0).round().max(1.0) as i32;
    let h = (z1 - z0) / rows as f32;
    let cols = ((a1 - a0) / 11.0).round().max(1.0) as i32;
    let w = (a1 - a0) / cols as f32;
    for r in 0..rows {
        for k in 0..=cols {
            let left = a0 + (k as f32 - 0.5 * (r % 2) as f32) * w;
            let (l, e) = (left.max(a0), (left + w).min(a1));
            // Only some stones are drawn, tinted, over the plain wall.
            let tone = crate::util::hash2(r * 31 + k, (a0 + z0) as i32) % 5;
            if e - l < 2.0 || tone < 2 {
                continue;
            }
            let z = z0 + r as f32 * h;
            patch(m, s, l + 0.5, e - 0.5, z + 0.5, z + h - 0.5, shade(c, 0.84 + tone as f32 * 0.07));
        }
    }
}

/// Block with both visible faces in stonework.
fn stone_block(m: &mut Model, a: Vec3, b: Vec3, c: Color) {
    m.block(a, b, c);
    masonry(m, Side::Y(b.y), a.x, b.x, a.z, b.z, c);
    masonry(m, Side::X(b.x), a.y, b.y, a.z, b.z, c);
}

/// Plaster walls with exposed timber framing.
fn framed(m: &mut Model, a: Vec3, b: Vec3, c: Color) {
    m.block(a, b, c);
    for (s, l, r) in [(Side::Y(b.y), a.x, b.x), (Side::X(b.x), a.y, b.y)] {
        let n = ((r - l) / 18.0).round().max(1.0) as i32;
        for k in 0..=n {
            let p = l + (r - l - 2.4) * k as f32 / n as f32;
            patch(m, s, p, p + 2.4, a.z, b.z, TIMBER);
        }
        for z in [a.z, b.z - 2.4] {
            patch(m, s, l, r, z, z + 2.4, TIMBER);
        }
        // A brace in the first and last bay.
        let bay = (r - l) / n as f32;
        for (p, q) in [(l, l + bay), (r, r - bay)] {
            m.sheet([on(s, p, a.z + 3.0), on(s, p, a.z + 5.6), on(s, q, b.z - 2.4), on(s, q, b.z - 5.0)], TIMBER);
        }
    }
}

/// One roof slope as overlapping courses, from the eave edge to the ridge edge.
fn slope(m: &mut Model, eave: [Vec3; 2], ridge: [Vec3; 2], c: Color) {
    let rows = ((eave[0].distance(ridge[0]) + eave[1].distance(ridge[1])) / 13.0).round().max(3.0) as i32;
    let at = |t: f32| [eave[0].lerp(ridge[0], t), eave[1].lerp(ridge[1], t)];
    for r in 0..rows {
        let (lo, hi) = (at(r as f32 / rows as f32), at((r + 1) as f32 / rows as f32));
        let cols = 6;
        for k in 0..cols {
            let (u, v) = (k as f32 / cols as f32, (k + 1) as f32 / cols as f32);
            let tone = 0.94 + 0.05 * (crate::util::hash2(r * 17 + k, eave[0].x as i32) % 4) as f32;
            m.sheet2(
                [lo[0].lerp(lo[1], u), lo[0].lerp(lo[1], v), hi[0].lerp(hi[1], v), hi[0].lerp(hi[1], u)],
                shade(c, tone * 1.12),
                shade(c, tone * 0.72),
            );
        }
    }
}

/// Gabled roof with its end walls, ridge along x or y.
#[allow(clippy::too_many_arguments)]
fn gable(m: &mut Model, lo: Vec2, hi: Vec2, z0: f32, z1: f32, along_x: bool, wall: Color, roof: Color) {
    let over = 4.5;
    let p = |u: f32, v: f32, z: f32| if along_x { vec3(u, v, z) } else { vec3(v, u, z) };
    let (u0, v0, u1, v1) = if along_x { (lo.x, lo.y, hi.x, hi.y) } else { (lo.y, lo.x, hi.y, hi.x) };
    let mid = (v0 + v1) * 0.5;
    let drop = over * (z1 - z0) / (mid - v0);
    m.hexa(
        [p(u0, v0, z0), p(u1, v0, z0), p(u1, v1, z0), p(u0, v1, z0)],
        [p(u0, mid, z1 - 1.0), p(u1, mid, z1 - 1.0), p(u1, mid, z1 - 1.0), p(u0, mid, z1 - 1.0)],
        wall,
    );
    let ridge = [p(u0 - over, mid, z1), p(u1 + over, mid, z1)];
    slope(m, [p(u0 - over, v0 - over, z0 - drop), p(u1 + over, v0 - over, z0 - drop)], ridge, shade(roof, 0.8));
    slope(m, [p(u0 - over, v1 + over, z0 - drop), p(u1 + over, v1 + over, z0 - drop)], ridge, roof);
    m.tube(ridge[0], ridge[1], 1.5, 1.5, shade(roof, 0.8));
    for v in [v0 - over, v1 + over] {
        m.tube(p(u1 + over, v, z0 - drop), ridge[1], 1.3, 1.3, TIMBER);
    }
}

/// Hipped roof rising to a point.
fn hip(m: &mut Model, c: Vec2, half: f32, z0: f32, z1: f32, roof: Color) {
    let p = |x: f32, y: f32| vec3(c.x + x * half, c.y + y * half, z0);
    let top = vec3(c.x, c.y, z1);
    for (a, b, k) in [
        (p(-1.0, -1.0), p(1.0, -1.0), 0.8),
        (p(-1.0, -1.0), p(-1.0, 1.0), 0.8),
        (p(-1.0, 1.0), p(1.0, 1.0), 1.0),
        (p(1.0, -1.0), p(1.0, 1.0), 1.0),
    ] {
        slope(m, [a, b], [top, top], shade(roof, k));
    }
    for q in [p(-1.0, 1.0), p(1.0, 1.0), p(1.0, -1.0)] {
        m.tube(q, top, 1.0, 0.8, shade(roof, 0.8));
    }
    m.ball(top, vec3(1.8, 1.8, 2.2), gold());
}

/// Battlements around the top of a block.
fn merlons(m: &mut Model, lo: Vec2, hi: Vec2, z: f32, n: i32, size: f32, c: Color) {
    let at = |a: f32, b: f32, k: i32| a + size + (b - a - 2.0 * size) * k as f32 / (n - 1) as f32;
    let mut put = |x: f32, y: f32| {
        m.block(vec3(x - size, y - size, z), vec3(x + size, y + size, z + size * 1.8), shade(c, 1.05));
    };
    for k in 0..n {
        put(at(lo.x, hi.x, k), lo.y + size);
    }
    for k in 1..n - 1 {
        put(lo.x + size, at(lo.y, hi.y, k));
        put(hi.x - size, at(lo.y, hi.y, k));
    }
    for k in 0..n {
        put(at(lo.x, hi.x, k), hi.y - size);
    }
}

/// Cloth banner hung on a wall.
fn banner(m: &mut Model, s: Side, a: f32, top: f32, len: f32, team: Color) {
    patch(m, s, a - 4.4, a + 4.4, top - 0.6, top + 0.8, gold());
    patch(m, s, a - 3.8, a + 3.8, top - len, top, team);
    patch(m, s, a - 1.0, a + 1.0, top - len * 0.8, top - len * 0.2, shade(gold(), 1.05));
    m.sheet([on(s, a - 3.8, top - len), on(s, a, top - len), on(s, a - 3.8, top - len - 4.0), on(s, a - 3.8, top - len - 4.0)], team);
    m.sheet([on(s, a, top - len), on(s, a + 3.8, top - len), on(s, a + 3.8, top - len - 4.0), on(s, a + 3.8, top - len - 4.0)], team);
}

fn fence(m: &mut Model, a: Vec2, b: Vec2) {
    let n = (a.distance(b) / 12.0).round().max(1.0) as i32;
    for z in [4.0f32, 8.0] {
        m.tube(a.extend(z), b.extend(z), 0.7, 0.7, PLANK);
    }
    for k in 0..=n {
        let p = a.lerp(b, k as f32 / n as f32);
        m.tube(p.extend(0.0), p.extend(10.5), 1.2, 1.0, TIMBER);
    }
}

fn barrel(m: &mut Model, x: f32, y: f32, z: f32) {
    m.tube(vec3(x, y, z), vec3(x, y, z + 4.5), 3.0, 3.6, PLANK);
    m.tube(vec3(x, y, z + 4.5), vec3(x, y, z + 9.0), 3.6, 3.0, PLANK);
    m.tube(vec3(x, y, z + 4.0), vec3(x, y, z + 5.0), 3.8, 3.8, DARK);
}

fn crate_box(m: &mut Model, x: f32, y: f32, z: f32, h: f32) {
    m.block(vec3(x - h, y - h, z), vec3(x + h, y + h, z + 2.0 * h), PLANK);
    for (s, a) in [(Side::Y(y + h), x), (Side::X(x + h), y)] {
        patch(m, s, a - h, a + h, z + 2.0 * h - 1.2, z + 2.0 * h, TIMBER);
        patch(m, s, a - h, a + h, z, z + 1.2, TIMBER);
        m.sheet([on(s, a - h, z), on(s, a - h + 1.6, z), on(s, a + h, z + 2.0 * h), on(s, a + h - 1.6, z + 2.0 * h)], TIMBER);
    }
}

fn hay(m: &mut Model, x: f32, y: f32, z: f32) {
    m.tube(vec3(x - 5.0, y, z + 4.5), vec3(x + 5.0, y, z + 4.5), 4.5, 4.5, HAY);
    for k in [-2.5f32, 2.5] {
        m.tube(vec3(x + k - 0.4, y, z + 4.5), vec3(x + k + 0.4, y, z + 4.5), 4.8, 4.8, shade(HAY, 0.7));
    }
}

/// Overall height, used to raise a foundation course by course.
pub fn building_height(kind: Kind) -> f32 {
    match kind {
        Kind::House => 52.0,
        Kind::Barracks => 66.0,
        Kind::ArcheryRange => 60.0,
        Kind::Stable => 60.0,
        Kind::SiegeWorkshop => 64.0,
        Kind::TownCenter => 104.0,
        Kind::Temple => 78.0,
        Kind::Blacksmith => 56.0,
        Kind::Market => 52.0,
        Kind::Wonder => 170.0,
        Kind::WatchTower => 118.0,
        Kind::Dock => 44.0,
        Kind::Wall | Kind::Gate => 34.0,
        _ => 20.0,
    }
}

/// Where smoke rises from, for buildings with a hearth or forge.
pub fn chimney(kind: Kind) -> Option<Vec3> {
    match kind {
        Kind::House => Some(vec3(-18.0, -10.0, 54.0)),
        Kind::Blacksmith => Some(vec3(-24.0, -26.0, 60.0)),
        Kind::Barracks => Some(vec3(36.0, -46.0, 64.0)),
        Kind::TownCenter => Some(vec3(34.0, -20.0, 74.0)),
        Kind::SiegeWorkshop => Some(vec3(-44.0, -44.0, 66.0)),
        _ => None,
    }
}

pub fn building_model(e: &Entity, origin: Vec2, zoom: f32, time: f32) -> Model {
    let mut model = Model::new(origin, zoom, 0.0);
    if e.is_foundation() {
        model.max_h = 3.0 + building_height(e.kind) * e.build_progress;
    }
    let m = &mut model;
    let team = player_color(e.owner.unwrap_or(0));
    match e.kind {
        Kind::House => house(m, e.id, team, time),
        Kind::TownCenter => town_center(m, team, time),
        Kind::Barracks => barracks(m, team, time),
        Kind::ArcheryRange => archery_range(m, team, time),
        Kind::Stable => stable(m, team, time),
        Kind::SiegeWorkshop => siege_workshop(m, team, time),
        Kind::Temple => temple(m, team, time),
        Kind::Blacksmith => blacksmith(m, team, time),
        Kind::Market => market(m, team, time),
        Kind::Wonder => wonder(m, team, time),
        Kind::WatchTower => watch_tower(m, team, time),
        Kind::Dock => dock(m, team, time),
        Kind::Wall => wall(m, team),
        Kind::Gate => gate(m, team, e.locked),
        Kind::Farm => farm(m, team, time),
        _ => {}
    }
    model
}

fn yard(m: &mut Model, half: f32, c: Color) {
    m.block(vec3(-half, -half, 0.0), vec3(half, half, 1.5), c);
}

fn house(m: &mut Model, id: u32, team: Color, time: f32) {
    let roof = if id % 2 == 0 { THATCH } else { TILES };
    yard(m, 40.0, rgb(0.56, 0.48, 0.34));
    // Chimney stands behind the ridge.
    stone_block(m, vec3(-34.0, -27.0, 1.0), vec3(31.0, 23.0, 6.0), STONE);
    framed(m, vec3(-33.0, -26.0, 6.0), vec3(30.0, 22.0, 24.0), PLASTER);
    m.block(vec3(-22.0, -14.0, 24.0), vec3(-14.0, -6.0, 54.0), STONE);
    m.block(vec3(-23.0, -15.0, 52.0), vec3(-13.0, -5.0, 55.0), shade(STONE, 0.7));
    gable(m, vec2(-33.0, -26.0), vec2(30.0, 22.0), 24.0, 47.0, true, PLASTER, roof);
    // Gable-end window, front door and windows.
    window(m, Side::X(30.2), -2.0, 31.0, time);
    window(m, Side::X(30.2), 10.0, 15.5, time);
    window(m, Side::X(30.2), -14.0, 15.5, time);
    door(m, Side::Y(22.2), -4.0, 4.6, 1.5, 16.0, TIMBER);
    window(m, Side::Y(22.2), 17.0, 15.0, time);
    window(m, Side::Y(22.2), -24.0, 15.0, time);
    m.block(vec3(-10.0, 22.0, 0.0), vec3(2.0, 27.0, 2.6), STONE);
    barrel(m, 22.0, 30.0, 1.5);
    m.block(vec3(-34.0, 27.0, 1.5), vec3(-18.0, 34.0, 6.0), PLANK);
    for k in 0..4 {
        m.ball(vec3(-31.5 + k as f32 * 3.8, 30.5, 7.0), vec3(2.2, 2.6, 2.4), rgb(0.40, 0.60, 0.26));
    }
    flag(m, vec3(33.0, -2.0, 46.0), 12.0, 10.0, team, time);
}

fn town_center(m: &mut Model, team: Color, time: f32) {
    yard(m, 66.0, rgb(0.62, 0.57, 0.47));
    let hall = rgb(0.84, 0.78, 0.66);
    // Keep at the back corner.
    stone_block(m, vec3(-60.0, -60.0, 1.0), vec3(-22.0, -22.0, 78.0), STONE);
    m.block(vec3(-62.0, -62.0, 76.0), vec3(-20.0, -20.0, 80.0), shade(STONE, 0.85));
    merlons(m, vec2(-62.0, -62.0), vec2(-20.0, -20.0), 80.0, 5, 3.0, STONE);
    hip(m, vec2(-41.0, -41.0), 15.0, 82.0, 104.0, SLATE);
    window(m, Side::X(-21.8), -41.0, 66.0, time);
    window(m, Side::Y(-21.8), -41.0, 66.0, time);
    flag(m, vec3(-41.0, -41.0, 103.0), 16.0, 16.0, team, time);
    // Great hall, ridge along x.
    stone_block(m, vec3(-52.0, -42.0, 1.0), vec3(46.0, 24.0, 14.0), STONE);
    framed(m, vec3(-51.0, -41.0, 14.0), vec3(45.0, 23.0, 38.0), hall);
    m.block(vec3(30.0, -25.0, 38.0), vec3(39.0, -16.0, 74.0), STONE);
    m.block(vec3(29.0, -26.0, 72.0), vec3(40.0, -15.0, 75.0), shade(STONE, 0.7));
    gable(m, vec2(-51.0, -41.0), vec2(45.0, 23.0), 38.0, 68.0, true, hall, SLATE);
    window(m, Side::X(45.2), -9.0, 52.0, time);
    for a in [-30.0f32, 12.0] {
        banner(m, Side::X(45.2), a, 36.0, 18.0, team);
    }
    window(m, Side::X(45.2), -16.0, 26.0, time);
    window(m, Side::X(45.2), -2.0, 26.0, time);
    for a in [-42.0f32, 34.0] {
        window(m, Side::Y(23.2), a, 26.0, time);
    }
    // Gatehouse porch facing the viewer.
    stone_block(m, vec3(-26.0, 22.0, 1.0), vec3(16.0, 46.0, 32.0), STONE);
    gable(m, vec2(-26.0, 20.0), vec2(16.0, 46.0), 32.0, 52.0, false, STONE, SLATE);
    window(m, Side::Y(46.2), -5.0, 39.0, time);
    door(m, Side::Y(46.2), -5.0, 8.0, 1.5, 24.0, shade(STONE, 0.75));
    banner(m, Side::Y(46.2), -20.0, 28.0, 13.0, team);
    banner(m, Side::Y(46.2), 10.0, 28.0, 13.0, team);
    // Steps, stores and a well.
    m.block(vec3(-16.0, 46.0, 1.0), vec3(6.0, 53.0, 3.4), STONE);
    crate_box(m, 56.0, -30.0, 1.5, 5.0);
    crate_box(m, 56.0, -18.0, 1.5, 4.0);
    barrel(m, 56.0, 10.0, 1.5);
    m.tube(vec3(42.0, 46.0, 1.5), vec3(42.0, 46.0, 8.0), 8.0, 8.0, STONE);
    m.tube(vec3(42.0, 46.0, 8.0), vec3(42.0, 46.0, 8.4), 6.2, 6.2, rgb(0.20, 0.42, 0.56));
    for x in [35.0f32, 49.0] {
        m.tube(vec3(x, 46.0, 6.0), vec3(x, 46.0, 22.0), 1.0, 1.0, TIMBER);
    }
    gable(m, vec2(36.0, 41.0), vec2(48.0, 51.0), 21.0, 28.0, true, PLANK, THATCH);
}

fn barracks(m: &mut Model, team: Color, time: f32) {
    yard(m, 65.0, rgb(0.66, 0.55, 0.38));
    let c = rgb(0.64, 0.57, 0.48);
    // Armoury along the back.
    stone_block(m, vec3(-58.0, -58.0, 1.0), vec3(50.0, -14.0, 32.0), c);
    m.block(vec3(31.0, -51.0, 32.0), vec3(41.0, -41.0, 64.0), c);
    gable(m, vec2(-58.0, -58.0), vec2(50.0, -14.0), 32.0, 56.0, true, c, TILES);
    window(m, Side::X(50.2), -36.0, 42.0, time);
    banner(m, Side::X(50.2), -47.0, 29.0, 16.0, team);
    banner(m, Side::X(50.2), -25.0, 29.0, 16.0, team);
    door(m, Side::Y(-13.8), 26.0, 7.0, 1.5, 21.0, shade(c, 0.7));
    window(m, Side::Y(-13.8), 4.0, 19.0, time);
    // Corner tower.
    stone_block(m, vec3(-60.0, -18.0, 1.0), vec3(-28.0, 14.0, 48.0), c);
    m.block(vec3(-62.0, -20.0, 47.0), vec3(-26.0, 16.0, 50.0), shade(c, 0.85));
    merlons(m, vec2(-62.0, -20.0), vec2(-26.0, 16.0), 50.0, 4, 3.2, c);
    arch(m, Side::X(-27.8), -2.0, 2.0, 26.0, 11.0, DARK);
    arch(m, Side::Y(14.2), -44.0, 2.0, 26.0, 11.0, DARK);
    flag(m, vec3(-44.0, -2.0, 50.0), 22.0, 15.0, team, time);
    // Drill yard: weapon rack, dummies and a low wall.
    for x in [2.0f32, 20.0] {
        m.tube(vec3(x, 12.0, 1.5), vec3(x, 12.0, 16.0), 1.2, 1.2, TIMBER);
    }
    m.tube(vec3(0.0, 12.0, 14.0), vec3(22.0, 12.0, 14.0), 1.0, 1.0, TIMBER);
    for k in 0..4 {
        let x = 4.5 + k as f32 * 4.4;
        m.tube(vec3(x, 15.0, 1.5), vec3(x, 11.5, 22.0), 0.6, 0.6, PLANK);
        m.tube(vec3(x, 11.5, 22.0), vec3(x, 11.0, 26.5), 1.3, 0.1, rgb(0.76, 0.79, 0.84));
    }
    for (x, y) in [(40.0f32, 14.0f32), (22.0, 38.0)] {
        m.tube(vec3(x, y, 1.5), vec3(x, y, 14.0), 1.1, 1.1, TIMBER);
        m.tube(vec3(x - 4.0, y + 4.0, 17.0), vec3(x + 4.0, y - 4.0, 17.0), 1.2, 1.2, TIMBER);
        m.tube(vec3(x, y, 9.0), vec3(x, y, 19.0), 3.2, 3.6, HAY);
        m.ball(vec3(x, y, 22.0), vec3(2.8, 2.8, 3.0), HAY);
    }
    for (a, b) in [
        (vec3(54.0, -14.0, 1.0), vec3(60.0, 60.0, 11.0)),
        (vec3(-60.0, 54.0, 1.0), vec3(-22.0, 60.0, 11.0)),
        (vec3(6.0, 54.0, 1.0), vec3(60.0, 60.0, 11.0)),
    ] {
        stone_block(m, a, b, c);
    }
    for x in [-22.0f32, 6.0] {
        m.block(vec3(x - 4.0, 53.0, 1.0), vec3(x + 4.0, 61.0, 19.0), shade(c, 1.05));
        m.ball(vec3(x, 57.0, 21.5), vec3(3.2, 3.2, 3.2), team);
    }
}

fn target(m: &mut Model, x: f32, y: f32) {
    m.tube(vec3(x - 6.0, y + 4.0, 1.5), vec3(x, y, 20.0), 0.9, 0.9, TIMBER);
    m.tube(vec3(x + 4.0, y - 6.0, 1.5), vec3(x, y, 20.0), 0.9, 0.9, TIMBER);
    let n = vec3(0.70, 0.70, 0.12);
    let c = vec3(x, y, 13.0);
    m.tube(c - n * 2.0, c + n, 8.6, 8.6, HAY);
    for (i, (r, col)) in [
        (7.6, rgb(0.95, 0.92, 0.84)),
        (5.8, rgb(0.22, 0.40, 0.70)),
        (4.0, rgb(0.82, 0.22, 0.18)),
        (1.9, rgb(1.0, 0.84, 0.30)),
    ]
    .into_iter()
    .enumerate()
    {
        let o = c + n * (1.0 + i as f32 * 0.3);
        m.tube(o, o + n * 0.3, r, r, col);
    }
    m.tube(c + n * 2.4, c + n * 9.0 + vec3(0.0, 1.0, 1.5), 0.45, 0.45, PLANK);
}

fn archery_range(m: &mut Model, team: Color, time: f32) {
    yard(m, 65.0, rgb(0.46, 0.55, 0.28));
    let roof = rgb(0.38, 0.52, 0.32);
    // Long open-fronted lodge at the back.
    framed(m, vec3(-58.0, -58.0, 1.5), vec3(52.0, -24.0, 28.0), rgb(0.86, 0.76, 0.56));
    gable(m, vec2(-58.0, -58.0), vec2(52.0, -24.0), 28.0, 50.0, true, rgb(0.86, 0.76, 0.56), roof);
    window(m, Side::X(52.2), -41.0, 37.0, time);
    window(m, Side::X(52.2), -41.0, 15.0, time);
    door(m, Side::Y(-23.8), 32.0, 6.0, 1.5, 19.0, TIMBER);
    banner(m, Side::Y(-23.8), 14.0, 25.0, 13.0, team);
    // Lookout on the left wing.
    framed(m, vec3(-58.0, -24.0, 1.5), vec3(-28.0, 8.0, 34.0), rgb(0.86, 0.76, 0.56));
    hip(m, vec2(-43.0, -8.0), 20.0, 32.0, 56.0, roof);
    window(m, Side::Y(8.2), -43.0, 20.0, time);
    window(m, Side::X(-27.8), -8.0, 20.0, time);
    flag(m, vec3(-43.0, -8.0, 56.0), 15.0, 13.0, team, time);
    // Trodden shooting lane and butts.
    m.block(vec3(-20.0, -14.0, 1.4), vec3(54.0, 48.0, 1.8), rgb(0.62, 0.54, 0.34));
    target(m, 8.0, -2.0);
    target(m, 40.0, -4.0);
    target(m, 0.0, 34.0);
    hay(m, 34.0, 36.0, 1.5);
    hay(m, 34.0, 45.0, 1.5);
    fence(m, vec2(60.0, -22.0), vec2(60.0, 60.0));
    fence(m, vec2(-60.0, 14.0), vec2(-60.0, 60.0));
    fence(m, vec2(-60.0, 60.0), vec2(-26.0, 60.0));
    fence(m, vec2(-4.0, 60.0), vec2(60.0, 60.0));
}

fn stable(m: &mut Model, team: Color, time: f32) {
    yard(m, 65.0, rgb(0.64, 0.51, 0.33));
    let c = rgb(0.72, 0.46, 0.30);
    m.block(vec3(-58.0, -56.0, 1.5), vec3(54.0, 2.0, 28.0), c);
    // Vertical boarding.
    for k in 0..19 {
        let x = -57.0 + k as f32 * 5.9;
        patch(m, Side::Y(2.1), x, x + 0.7, 1.5, 28.0, shade(c, 0.6));
    }
    for k in 0..10 {
        let y = -55.0 + k as f32 * 5.9;
        patch(m, Side::X(54.1), y, y + 0.7, 1.5, 28.0, shade(c, 0.6));
    }
    // Stalls with half-doors; horses look out of two of them.
    for (k, x) in [-42.0f32, -14.0, 14.0, 41.0].into_iter().enumerate() {
        arch(m, Side::Y(2.2), x, 9.0, 1.5, 24.0, PLASTER);
        arch(m, Side::Y(2.3), x, 7.6, 1.5, 22.0, DARK);
        if k % 2 == 1 {
            let coat = if k == 1 { rgb(0.60, 0.42, 0.27) } else { rgb(0.78, 0.75, 0.70) };
            let nod = (time * 1.1 + x).sin() * 0.8;
            m.tube(vec3(x, 0.0, 12.0), vec3(x, 6.0, 19.0 + nod), 3.4, 2.6, coat);
            m.tube(vec3(x, 5.0, 20.0 + nod), vec3(x + 1.0, 11.0, 15.0 + nod), 2.6, 1.7, coat);
            m.ball(vec3(x, 3.4, 21.0 + nod), vec3(1.3, 2.2, 2.6), DARK);
            for s in [-1.5f32, 1.5] {
                m.tube(vec3(x + s, 4.6, 21.0 + nod), vec3(x + s, 4.6, 25.0 + nod), 0.9, 0.1, coat);
            }
        }
        m.block(vec3(x - 7.6, 2.2, 1.5), vec3(x + 7.6, 3.6, 11.0), PLANK);
        patch(m, Side::Y(3.7), x - 7.6, x + 7.6, 9.6, 11.0, TIMBER);
        m.sheet([vec3(x - 7.6, 3.7, 1.5), vec3(x - 5.6, 3.7, 1.5), vec3(x + 7.6, 3.7, 11.0), vec3(x + 5.6, 3.7, 11.0)], TIMBER);
    }
    gable(m, vec2(-58.0, -56.0), vec2(54.0, 2.0), 28.0, 54.0, true, c, THATCH);
    // Hayloft door in the gable end, horseshoe-gold trim.
    door(m, Side::X(54.2), -27.0, 8.0, 1.5, 22.0, PLASTER);
    arch(m, Side::X(54.2), -27.0, 5.0, 31.0, 13.0, DARK);
    m.ball(vec3(54.0, -27.0, 33.0), vec3(1.6, 4.4, 3.0), HAY);
    banner(m, Side::X(54.2), -46.0, 26.0, 15.0, team);
    banner(m, Side::X(54.2), -8.0, 26.0, 15.0, team);
    flag(m, vec3(56.0, -27.0, 53.0), 15.0, 13.0, team, time);
    // Paddock.
    hay(m, -44.0, 24.0, 1.5);
    hay(m, -44.0, 33.0, 1.5);
    hay(m, -44.0, 28.5, 9.0);
    m.block(vec3(0.0, 28.0, 1.5), vec3(26.0, 38.0, 8.0), PLANK);
    m.block(vec3(1.5, 29.5, 7.0), vec3(24.5, 36.5, 8.3), rgb(0.28, 0.52, 0.66));
    fence(m, vec2(60.0, 8.0), vec2(60.0, 60.0));
    fence(m, vec2(-60.0, 10.0), vec2(-60.0, 60.0));
    fence(m, vec2(-60.0, 60.0), vec2(-18.0, 60.0));
    fence(m, vec2(6.0, 60.0), vec2(60.0, 60.0));
}

fn siege_workshop(m: &mut Model, team: Color, time: f32) {
    yard(m, 65.0, rgb(0.55, 0.50, 0.42));
    let c = rgb(0.60, 0.58, 0.55);
    // Forge at the back with a glowing hearth.
    stone_block(m, vec3(-58.0, -58.0, 1.0), vec3(-10.0, 34.0, 30.0), c);
    m.block(vec3(-50.0, -50.0, 30.0), vec3(-38.0, -38.0, 66.0), c);
    m.block(vec3(-51.5, -51.5, 63.0), vec3(-36.5, -36.5, 66.0), shade(c, 0.7));
    gable(m, vec2(-58.0, -58.0), vec2(-10.0, 34.0), 30.0, 54.0, false, c, rgb(0.40, 0.40, 0.45));
    window(m, Side::Y(34.2), -34.0, 38.0, time);
    door(m, Side::Y(34.2), -34.0, 8.0, 1.5, 22.0, shade(c, 0.7));
    banner(m, Side::Y(34.2), -50.0, 26.0, 14.0, team);
    banner(m, Side::Y(34.2), -18.0, 26.0, 14.0, team);
    arch(m, Side::X(-9.8), 18.0, 9.0, 1.5, 20.0, DARK);
    let k = 0.8 + 0.2 * (time * 9.0).sin();
    m.glow(
        [vec3(-9.6, 12.0, 12.0), vec3(-9.6, 24.0, 12.0), vec3(-9.6, 25.0, 2.0), vec3(-9.6, 11.0, 2.0)],
        Color::new(1.0, 0.50 * k, 0.12, 1.0),
    );
    // Open work shed with a half-built engine under its roof.
    for (x, y) in [(2.0f32, -54.0f32), (54.0, -54.0)] {
        m.tube(vec3(x, y, 1.5), vec3(x, y, 34.0), 2.0, 2.0, TIMBER);
    }
    m.block(vec3(12.0, -40.0, 8.0), vec3(46.0, -34.0, 12.0), PLANK);
    m.block(vec3(12.0, -22.0, 8.0), vec3(46.0, -16.0, 12.0), PLANK);
    m.tube(vec3(20.0, -28.0, 12.0), vec3(44.0, -28.0, 27.0), 1.8, 1.4, HAY);
    for x in [18.0f32, 40.0] {
        cart_wheel(m, vec3(x, -14.0, 8.0), 7.0);
    }
    for (x, y) in [(2.0f32, -4.0f32), (54.0, -4.0)] {
        m.tube(vec3(x, y, 1.5), vec3(x, y, 34.0), 2.0, 2.0, TIMBER);
    }
    gable(m, vec2(0.0, -56.0), vec2(56.0, -2.0), 34.0, 52.0, true, PLANK, rgb(0.62, 0.50, 0.36));
    flag(m, vec3(58.0, -29.0, 51.0), 13.0, 13.0, team, time);
    // Yard: logs, finished wheels, shot.
    for (y, z) in [(14.0f32, 4.0f32), (21.0, 4.0), (28.0, 4.0), (17.5, 10.0), (24.5, 10.0)] {
        m.tube(vec3(12.0, y, z), vec3(52.0, y, z), 3.5, 3.5, rgb(0.50, 0.35, 0.21));
        m.tube(vec3(52.0, y, z), vec3(52.4, y, z), 2.8, 2.8, HAY);
    }
    cart_wheel(m, vec3(-6.0, 50.0, 9.0), 8.0);
    cart_wheel(m, vec3(-26.0, 52.0, 9.0), 8.0);
    for (x, y, z) in [(30.0f32, 46.0f32, 4.0f32), (38.0, 46.0, 4.0), (30.0, 54.0, 4.0), (38.0, 54.0, 4.0), (34.0, 50.0, 9.5)] {
        m.ball(vec3(x, y, z), vec3(4.0, 4.0, 3.8), rgb(0.62, 0.61, 0.58));
    }
}

/// Upright spoked wheel facing +y.
fn cart_wheel(m: &mut Model, c: Vec3, r: f32) {
    let p = |a: f32| c + vec3(a.cos() * r, 0.0, a.sin() * r);
    for k in 0..4 {
        let a = k as f32 * std::f32::consts::FRAC_PI_4;
        m.tube(p(a), p(a + std::f32::consts::PI), 0.8, 0.8, PLANK);
    }
    for k in 0..12 {
        let a = k as f32 * std::f32::consts::FRAC_PI_6;
        m.tube(p(a), p(a + std::f32::consts::FRAC_PI_6), 1.4, 1.4, TIMBER);
    }
    m.ball(c, vec3(2.0, 2.4, 2.0), DARK);
}

fn temple(m: &mut Model, team: Color, time: f32) {
    let marble = rgb(0.95, 0.91, 0.82);
    for (k, half) in [64.0f32, 59.0, 54.0].into_iter().enumerate() {
        let z = k as f32 * 3.5;
        m.block(vec3(-half, -half, z), vec3(half, half, z + 3.5), shade(marble, 0.86 + 0.05 * k as f32));
    }
    let z = 10.5;
    // Inner sanctum with a lit doorway.
    m.block(vec3(-40.0, -38.0, z), vec3(38.0, 34.0, 44.0), shade(marble, 0.84));
    arch(m, Side::Y(34.2), 0.0, 9.0, z, 27.0, shade(gold(), 0.9));
    arch(m, Side::Y(34.3), 0.0, 7.0, z, 24.0, DARK);
    let k = 0.85 + 0.15 * (time * 5.0).sin();
    m.glow(
        [vec3(-4.0, 34.5, z + 14.0), vec3(4.0, 34.5, z + 14.0), vec3(5.5, 34.5, z), vec3(-5.5, 34.5, z)],
        shade(GLOW, k),
    );
    banner(m, Side::X(38.2), -18.0, 41.0, 22.0, team);
    banner(m, Side::X(38.2), 14.0, 41.0, 22.0, team);
    // Colonnade on the two visible sides.
    let column = |m: &mut Model, x: f32, y: f32| {
        m.block(vec3(x - 4.2, y - 4.2, z), vec3(x + 4.2, y + 4.2, z + 2.0), marble);
        m.tube(vec3(x, y, z + 2.0), vec3(x, y, 41.0), 3.5, 2.9, marble);
        m.block(vec3(x - 4.2, y - 4.2, 41.0), vec3(x + 4.2, y + 4.2, 44.0), marble);
    };
    for k in 0..5 {
        column(m, 48.0, -48.0 + k as f32 * 24.0);
    }
    for k in 0..4 {
        column(m, -48.0 + k as f32 * 24.0, 48.0);
    }
    column(m, 48.0, 48.0);
    // Entablature with a team frieze, pediment roof and golden dome.
    m.block(vec3(-54.0, -54.0, 44.0), vec3(54.0, 54.0, 50.0), marble);
    for s in [Side::Y(54.2), Side::X(54.2)] {
        patch(m, s, -54.0, 54.0, 45.4, 48.6, team);
        for k in 0..9 {
            let a = -48.0 + k as f32 * 12.0;
            patch(m, s, a - 1.0, a + 1.0, 45.4, 48.6, gold());
        }
    }
    gable(m, vec2(-52.0, -52.0), vec2(52.0, 52.0), 50.0, 68.0, true, marble, rgb(0.78, 0.50, 0.32));
    m.tube(vec3(52.3, 0.0, 57.0), vec3(53.0, 0.0, 57.0), 5.0, 5.0, gold());
    m.tube(vec3(0.0, 0.0, 60.0), vec3(0.0, 0.0, 74.0), 16.0, 16.0, marble);
    m.tube(vec3(0.0, 0.0, 73.0), vec3(0.0, 0.0, 75.0), 17.5, 17.5, gold());
    let mut last = (17.0f32, 75.0f32);
    for k in 1..=5 {
        let a = k as f32 / 5.0 * std::f32::consts::FRAC_PI_2;
        let next = (17.0 * a.cos(), 75.0 + 15.0 * a.sin());
        m.tube(vec3(0.0, 0.0, last.1), vec3(0.0, 0.0, next.1), last.0, next.0, rgb(0.98, 0.78, 0.28));
        last = next;
    }
    m.tube(vec3(0.0, 0.0, 89.0), vec3(0.0, 0.0, 100.0), 1.0, 0.5, gold());
    m.ball(vec3(0.0, 0.0, 95.0), vec3(2.4, 2.4, 2.4), rgb(1.0, 0.94, 0.66));
}

fn blacksmith(m: &mut Model, team: Color, time: f32) {
    yard(m, 43.0, rgb(0.42, 0.37, 0.31));
    let c = rgb(0.58, 0.55, 0.52);
    m.block(vec3(-31.0, -34.0, 1.0), vec3(-17.0, -20.0, 60.0), shade(c, 0.85));
    stone_block(m, vec3(-36.0, -36.0, 1.0), vec3(30.0, 6.0, 26.0), c);
    gable(m, vec2(-36.0, -36.0), vec2(30.0, 6.0), 26.0, 46.0, true, c, SLATE);
    banner(m, Side::X(30.2), -15.0, 24.0, 14.0, team);
    // Open forge, breathing with the bellows.
    let k = 0.75 + 0.25 * (time * 3.0).sin();
    arch(m, Side::Y(6.2), -12.0, 9.0, 1.5, 19.0, DARK);
    m.glow(
        [vec3(-18.0, 6.5, 10.0), vec3(-6.0, 6.5, 10.0), vec3(-4.0, 6.5, 1.5), vec3(-20.0, 6.5, 1.5)],
        Color::new(1.0, 0.45 * k + 0.1, 0.12, 1.0),
    );
    // Anvil on its block, a quench barrel and blades cooling on a rack.
    m.tube(vec3(-6.0, 24.0, 1.5), vec3(-6.0, 24.0, 8.0), 4.0, 3.6, TIMBER);
    m.block(vec3(-12.0, 21.5, 8.0), vec3(0.0, 26.5, 12.0), rgb(0.36, 0.38, 0.42));
    m.tube(vec3(0.0, 24.0, 10.5), vec3(5.0, 24.0, 10.5), 2.0, 0.3, rgb(0.36, 0.38, 0.42));
    barrel(m, -28.0, 26.0, 1.5);
    for x in [16.0f32, 34.0] {
        m.tube(vec3(x, 24.0, 1.5), vec3(x, 24.0, 15.0), 1.1, 1.1, TIMBER);
    }
    m.tube(vec3(14.0, 24.0, 13.0), vec3(36.0, 24.0, 13.0), 0.9, 0.9, TIMBER);
    for k in 0..4 {
        let x = 18.5 + k as f32 * 4.4;
        m.tube(vec3(x, 26.5, 2.0), vec3(x, 24.0, 17.0), 0.9, 0.5, rgb(0.76, 0.79, 0.84));
    }
}

fn market(m: &mut Model, team: Color, time: f32) {
    yard(m, 64.0, rgb(0.72, 0.62, 0.45));
    // Counting house at the back.
    framed(m, vec3(-56.0, -56.0, 1.0), vec3(12.0, -18.0, 28.0), PLASTER);
    gable(m, vec2(-56.0, -56.0), vec2(12.0, -18.0), 28.0, 50.0, true, PLASTER, TILES);
    door(m, Side::Y(-17.8), -22.0, 6.0, 1.5, 19.0, TIMBER);
    window(m, Side::Y(-17.8), -44.0, 17.0, time);
    window(m, Side::X(12.2), -37.0, 17.0, time);
    // Striped stalls with goods laid out beneath.
    let stall = |m: &mut Model, x: f32, y: f32, cloth: Color, goods: Color| {
        for (px, py) in [(-15.0f32, -10.0f32), (15.0, -10.0), (-15.0, 10.0), (15.0, 10.0)] {
            let h = if py < 0.0 { 25.0 } else { 19.0 };
            m.tube(vec3(x + px, y + py, 1.5), vec3(x + px, y + py, h), 0.9, 0.9, TIMBER);
        }
        m.block(vec3(x - 14.0, y - 3.0, 1.5), vec3(x + 14.0, y + 9.0, 9.0), PLANK);
        for k in 0..6 {
            m.ball(vec3(x - 11.0 + k as f32 * 4.4, y + 4.0, 10.5), vec3(2.0, 2.0, 2.0), goods);
        }
        for k in 0..6 {
            let a = x - 18.0 + k as f32 * 6.0;
            let c = if k % 2 == 0 { cloth } else { rgb(0.94, 0.90, 0.80) };
            m.sheet2(
                [vec3(a, y + 14.0, 18.0), vec3(a + 6.0, y + 14.0, 18.0), vec3(a + 6.0, y - 12.0, 26.0), vec3(a, y - 12.0, 26.0)],
                c,
                shade(c, 0.7),
            );
        }
    };
    stall(m, 40.0, -30.0, rgb(0.80, 0.56, 0.20), rgb(0.45, 0.65, 0.28));
    crate_box(m, -48.0, 6.0, 1.5, 5.5);
    stall(m, -26.0, 34.0, team, rgb(0.86, 0.42, 0.20));
    stall(m, 32.0, 30.0, team, rgb(0.85, 0.72, 0.30));
    barrel(m, 4.0, 48.0, 1.5);
    flag(m, vec3(4.0, 6.0, 1.5), 40.0, 16.0, team, time);
}

/// A great domed hall on a stepped plinth, with a gilded spire at each corner.
fn wonder(m: &mut Model, team: Color, time: f32) {
    let marble = rgb(0.96, 0.93, 0.86);
    for (k, half) in [86.0f32, 79.0, 72.0].into_iter().enumerate() {
        let z = k as f32 * 5.0;
        m.block(vec3(-half, -half, z), vec3(half, half, z + 5.0), shade(marble, 0.82 + 0.06 * k as f32));
    }
    let spire = |m: &mut Model, x: f32, y: f32| {
        m.tube(vec3(x, y, 15.0), vec3(x, y, 92.0), 6.5, 5.0, marble);
        for z in [40.0f32, 66.0, 90.0] {
            m.tube(vec3(x, y, z), vec3(x, y, z + 3.0), 8.0, 8.0, gold());
        }
        m.tube(vec3(x, y, 93.0), vec3(x, y, 112.0), 6.0, 0.4, team);
        m.ball(vec3(x, y, 113.0), vec3(1.8, 1.8, 1.8), gold());
    };
    spire(m, -62.0, -62.0);
    spire(m, 62.0, -62.0);
    spire(m, -62.0, 62.0);
    m.block(vec3(-52.0, -52.0, 15.0), vec3(52.0, 52.0, 66.0), marble);
    for s in [Side::Y(52.2), Side::X(52.2)] {
        arch(m, s, 0.0, 15.0, 15.0, 42.0, gold());
        arch(m, s, 0.0, 12.0, 15.0, 37.0, DARK);
        for a in [-37.0f32, 37.0] {
            arch(m, s, a, 7.0, 20.0, 16.0, shade(marble, 0.6));
            arch(m, s, a, 7.0, 42.0, 15.0, shade(marble, 0.6));
        }
        patch(m, s, -52.0, 52.0, 60.0, 64.0, team);
    }
    let k = 0.85 + 0.15 * (time * 4.0).sin();
    m.glow([vec3(-7.0, 52.6, 36.0), vec3(7.0, 52.6, 36.0), vec3(9.0, 52.6, 15.0), vec3(-9.0, 52.6, 15.0)], shade(GLOW, k));
    m.block(vec3(-55.0, -55.0, 66.0), vec3(55.0, 55.0, 70.0), gold());
    m.tube(vec3(0.0, 0.0, 70.0), vec3(0.0, 0.0, 88.0), 34.0, 34.0, marble);
    m.tube(vec3(0.0, 0.0, 86.0), vec3(0.0, 0.0, 90.0), 36.5, 36.5, gold());
    let mut last = (37.0f32, 90.0f32);
    for k in 1..=8 {
        let a = k as f32 / 8.0 * std::f32::consts::FRAC_PI_2;
        let next = (37.0 * a.cos(), 90.0 + 46.0 * a.sin());
        m.tube(vec3(0.0, 0.0, last.1), vec3(0.0, 0.0, next.1), last.0, next.0, rgb(0.98, 0.80, 0.32));
        last = next;
    }
    m.tube(vec3(0.0, 0.0, 135.0), vec3(0.0, 0.0, 158.0), 1.8, 0.5, gold());
    m.ball(vec3(0.0, 0.0, 146.0), vec3(3.4, 3.4, 3.4), rgb(1.0, 0.95, 0.70));
    spire(m, 62.0, 62.0);
}

fn watch_tower(m: &mut Model, team: Color, time: f32) {
    m.block(vec3(-34.0, -34.0, 0.0), vec3(34.0, 34.0, 1.5), rgb(0.52, 0.47, 0.36));
    // Battered base, then a slightly tapering shaft.
    let ring = |h: f32, z: f32| [vec3(-h, -h, z), vec3(h, -h, z), vec3(h, h, z), vec3(-h, h, z)];
    m.hexa(ring(27.0, 0.0), ring(20.0, 16.0), shade(STONE, 0.85));
    stone_block(m, vec3(-19.0, -19.0, 16.0), vec3(19.0, 19.0, 74.0), STONE);
    for z in [16.0f32, 45.0] {
        m.block(vec3(-20.5, -20.5, z), vec3(20.5, 20.5, z + 3.0), shade(STONE, 1.08));
    }
    door(m, Side::Y(21.5), 0.0, 5.0, 3.0, 17.0, shade(STONE, 0.6));
    for s in [Side::Y(19.2), Side::X(19.2)] {
        arch(m, s, 0.0, 1.8, 28.0, 12.0, DARK);
        arch(m, s, 0.0, 1.8, 54.0, 12.0, DARK);
    }
    banner(m, Side::X(20.6), 0.0, 25.5, 15.0, team);
    // Timber fighting gallery on brackets.
    for a in [-15.0f32, 0.0, 15.0] {
        m.tube(vec3(a, 19.0, 64.0), vec3(a, 27.0, 74.0), 1.4, 1.4, TIMBER);
        m.tube(vec3(19.0, a, 64.0), vec3(27.0, a, 74.0), 1.4, 1.4, TIMBER);
    }
    m.block(vec3(-27.0, -27.0, 74.0), vec3(27.0, 27.0, 77.0), PLANK);
    // Watchman's brazier inside, posts, then the parapet and roof.
    m.block(vec3(-15.0, -15.0, 77.0), vec3(15.0, 15.0, 96.0), shade(TIMBER, 0.7));
    let k = 0.7 + 0.3 * (time * 8.0).sin().abs();
    for s in [Side::Y(15.2), Side::X(15.2)] {
        m.glow([on(s, -8.0, 95.0), on(s, 8.0, 95.0), on(s, 8.0, 80.0), on(s, -8.0, 80.0)], Color::new(1.0, 0.62 * k + 0.1, 0.2, 1.0));
    }
    for (x, y) in [(25.0f32, -25.0f32), (-25.0, 25.0), (25.0, 25.0)] {
        m.tube(vec3(x, y, 77.0), vec3(x, y, 98.0), 1.6, 1.6, TIMBER);
    }
    for (a, b) in [(vec3(-27.0, 25.0, 77.0), vec3(27.0, 27.0, 86.0)), (vec3(25.0, -27.0, 77.0), vec3(27.0, 27.0, 86.0))] {
        m.block(a, b, PLANK);
    }
    for s in [Side::Y(27.2), Side::X(27.2)] {
        patch(m, s, -27.0, 27.0, 83.6, 86.0, team);
        for k in 0..8 {
            let a = -25.0 + k as f32 * 7.0;
            patch(m, s, a, a + 0.7, 77.0, 83.6, TIMBER);
        }
    }
    hip(m, Vec2::ZERO, 31.0, 96.0, 118.0, SLATE);
    flag(m, vec3(0.0, 0.0, 117.0), 15.0, 14.0, team, time);
}

fn dock(m: &mut Model, team: Color, time: f32) {
    // Piles, decking, then everything standing on it.
    for k in 0..4 {
        for (x, y) in [(-54.0 + k as f32 * 36.0, 56.0), (56.0, -54.0 + k as f32 * 36.0)] {
            m.tube(vec3(x, y, -5.0), vec3(x, y, 6.0), 2.6, 2.6, TIMBER);
        }
    }
    m.block(vec3(-60.0, -60.0, 5.0), vec3(60.0, 60.0, 8.0), PLANK);
    for k in 0..12 {
        let y = -60.0 + k as f32 * 10.0;
        let c = shade(PLANK, 0.92 + 0.08 * ((k * 5) % 3) as f32);
        m.sheet([vec3(-60.0, y, 8.1), vec3(60.0, y, 8.1), vec3(60.0, y + 9.2, 8.1), vec3(-60.0, y + 9.2, 8.1)], c);
    }
    framed(m, vec3(-52.0, -52.0, 8.0), vec3(12.0, -8.0, 30.0), rgb(0.72, 0.80, 0.80));
    gable(m, vec2(-52.0, -52.0), vec2(12.0, -8.0), 30.0, 50.0, true, rgb(0.72, 0.80, 0.80), rgb(0.42, 0.52, 0.58));
    window(m, Side::X(12.2), -30.0, 38.0, time);
    window(m, Side::X(12.2), -30.0, 20.0, time);
    door(m, Side::Y(-7.8), -10.0, 7.0, 8.0, 18.0, TIMBER);
    window(m, Side::Y(-7.8), -36.0, 20.0, time);
    flag(m, vec3(14.0, -30.0, 49.0), 14.0, 14.0, team, time);
    // Treadwheel crane with a swaying load.
    m.tube(vec3(38.0, -26.0, 8.0), vec3(38.0, -26.0, 46.0), 2.2, 1.8, TIMBER);
    m.tube(vec3(38.0, -26.0, 44.0), vec3(58.0, -8.0, 54.0), 1.6, 1.1, TIMBER);
    m.tube(vec3(38.0, -26.0, 28.0), vec3(50.0, -15.0, 50.0), 1.0, 1.0, PLANK);
    let s = (time * 1.2).sin() * 1.5;
    m.tube(vec3(58.0, -8.0, 54.0), vec3(58.0 + s, -8.0, 30.0), 0.35, 0.35, HAY);
    m.block(vec3(54.0 + s, -12.0, 22.0), vec3(62.0 + s, -4.0, 30.0), PLANK);
    crate_box(m, -46.0, 14.0, 8.0, 6.0);
    crate_box(m, -32.0, 14.0, 8.0, 5.0);
    crate_box(m, -40.0, 14.0, 20.0, 4.5);
    for (x, y) in [(-10.0f32, 20.0f32), (-2.0, 24.0), (-10.0, 28.0)] {
        barrel(m, x, y, 8.0);
    }
    // Fish drying rack.
    for x in [14.0f32, 40.0] {
        m.tube(vec3(x, 36.0, 8.0), vec3(x, 36.0, 24.0), 1.1, 1.1, TIMBER);
    }
    m.tube(vec3(12.0, 36.0, 23.0), vec3(42.0, 36.0, 23.0), 0.8, 0.8, TIMBER);
    for k in 0..5 {
        m.ball(vec3(17.5 + k as f32 * 4.8, 36.4, 18.0), vec3(1.3, 0.8, 4.0), rgb(0.70, 0.80, 0.86));
    }
    for (x, y) in [(56.0f32, 56.0f32), (-20.0, 56.0), (56.0, 20.0), (-56.0, 56.0)] {
        m.tube(vec3(x, y, 8.0), vec3(x, y, 14.0), 2.4, 2.6, TIMBER);
        m.tube(vec3(x, y, 11.0), vec3(x, y, 12.4), 3.0, 3.0, HAY);
    }
}

fn wall(m: &mut Model, team: Color) {
    let h = crate::model::TILE * 0.5;
    stone_block(m, vec3(-h, -h, 0.0), vec3(h, h, 22.0), STONE);
    for s in [Side::Y(h + 0.1), Side::X(h + 0.1)] {
        patch(m, s, -h, h, 18.6, 21.4, mix(team, STONE, 0.15));
    }
    merlons(m, vec2(-h, -h), vec2(h, h), 22.0, 3, 5.0, STONE);
}

fn gate(m: &mut Model, team: Color, locked: bool) {
    let h = crate::model::TILE * 0.5;
    stone_block(m, vec3(-h, -h, 0.0), vec3(h, h, 27.0), STONE);
    // A passage on both visible faces with a raised portcullis.
    for s in [Side::Y(h + 0.2), Side::X(h + 0.2)] {
        arch(m, s, 0.0, 13.0, 0.0, 24.0, shade(STONE, 1.12));
        arch(m, s, 0.0, 10.5, 0.0, 21.5, if locked { PLANK } else { DARK });
        if locked {
            // Barred doors.
            for z in [4.0, 9.0] {
                patch(m, s, -10.0, 10.0, z, z + 1.6, TIMBER);
            }
            patch(m, s, -0.5, 0.5, 0.0, 20.0, DARK);
        }
        for k in -2i32..=2 {
            let a = k as f32 * 4.0;
            patch(m, s, a - 0.6, a + 0.6, 12.0, 21.0 - (k * k) as f32 * 1.4, rgb(0.50, 0.50, 0.54));
        }
        patch(m, s, -10.0, 10.0, 14.0, 15.2, rgb(0.50, 0.50, 0.54));
        patch(m, s, -h, h, 24.4, 27.0, team);
    }
    merlons(m, vec2(-h, -h), vec2(h, h), 27.0, 4, 3.6, STONE);
}

fn farm(m: &mut Model, team: Color, time: f32) {
    let h = 43.0;
    m.sheet(
        [vec3(-h, -h, 0.0), vec3(h, -h, 0.0), vec3(h, h, 0.0), vec3(-h, h, 0.0)],
        rgb(0.55, 0.39, 0.24),
    );
    fence(m, vec2(-h, -h), vec2(h, -h));
    fence(m, vec2(-h, -h), vec2(-h, h));
    // Raised furrows, half in ripe wheat and half in greens.
    for r in 0..8 {
        let y = -36.0 + r as f32 * 10.3;
        m.tube(vec3(-38.0, y, 0.0), vec3(38.0, y, 0.0), 2.6, 2.6, rgb(0.46, 0.31, 0.19));
        for k in 0..13 {
            let j = crate::util::hash2(r, k);
            let x = -36.0 + k as f32 * 6.0 + (j % 3) as f32;
            let wind = (time * 1.7 + x * 0.05 + y * 0.09).sin() * 1.8;
            if r < 5 {
                let c = mix(rgb(0.95, 0.76, 0.32), rgb(0.72, 0.68, 0.28), (j % 7) as f32 / 9.0);
                m.sheet2(
                    [
                        vec3(x + wind - 2.6, y + 1.0, 10.5),
                        vec3(x + wind + 2.6, y - 1.0, 11.5),
                        vec3(x + 1.6, y, 1.0),
                        vec3(x - 1.6, y, 1.0),
                    ],
                    shade(c, 1.15),
                    shade(c, 0.6),
                );
            } else if k % 2 == 0 {
                m.ball(vec3(x, y, 3.0), vec3(3.4, 3.4, 3.0), rgb(0.42, 0.64, 0.28));
                m.ball(vec3(x, y, 4.6), vec3(1.9, 1.9, 1.9), rgb(0.62, 0.78, 0.40));
            }
        }
    }
    // Scarecrow in the owner's colours.
    let s = vec3(4.0, 10.0, 0.0);
    m.tube(s, s + vec3(0.0, 0.0, 18.0), 0.9, 0.9, TIMBER);
    m.tube(s + vec3(-6.0, 6.0, 14.0), s + vec3(6.0, -6.0, 14.0), 1.3, 1.3, team);
    m.tube(s + vec3(0.0, 0.0, 7.0), s + vec3(0.0, 0.0, 16.0), 3.4, 2.6, team);
    m.ball(s + vec3(0.0, 0.0, 19.0), vec3(2.6, 2.6, 2.8), HAY);
    m.tube(s + vec3(0.0, 0.0, 20.6), s + vec3(0.0, 0.0, 21.2), 4.6, 4.2, TIMBER);
    m.tube(s + vec3(0.0, 0.0, 21.0), s + vec3(0.0, 0.0, 25.0), 2.6, 1.0, TIMBER);
    fence(m, vec2(h, -h), vec2(h, h));
    fence(m, vec2(-h, h), vec2(-12.0, h));
    fence(m, vec2(12.0, h), vec2(h, h));
}
