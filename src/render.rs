//! Isometric rendering. Everything is drawn procedurally with macroquad shapes.

use macroquad::prelude::*;

use crate::entity::*;
use crate::game::{CONVERT_TIME, Game};
use crate::map::Terrain;
use crate::util::{
    Camera as IsoCamera, TILE_H, TILE_W, draw_diamond, draw_ellipse_fill, draw_ellipse_ring, gold,
    hash2, player_color, visible_tile_bounds,
};

pub fn draw_game(g: &Game, cam: &IsoCamera) {
    clear_background(Color::new(0.02, 0.025, 0.05, 1.0));
    draw_terrain(g, cam);
    draw_entities(g, cam);
    // Units hidden behind tall buildings get a translucent silhouette over
    // the building so they never disappear completely or pop in and out.
    draw_occluded_units(g, cam);
    draw_conversion_channels(g, cam);
    draw_projectiles(g, cam);
    draw_fog(g, cam);
    draw_placement(g, cam);
    draw_selection_markers(g, cam);
    draw_target_highlights(g, cam);
    draw_atmosphere(cam);
}

fn shade(c: Color, k: f32) -> Color {
    Color::new(
        (c.r * k).clamp(0.0, 1.0),
        (c.g * k).clamp(0.0, 1.0),
        (c.b * k).clamp(0.0, 1.0),
        c.a,
    )
}

fn alpha(c: Color, a: f32) -> Color {
    Color::new(c.r, c.g, c.b, a)
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::new(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

fn fill_poly(pts: &[Vec2], color: Color) {
    if pts.len() < 3 {
        return;
    }
    for i in 1..pts.len() - 1 {
        draw_triangle(pts[0], pts[i], pts[i + 1], color);
    }
}

/// Smooth value noise on the integer lattice (deterministic).
fn vnoise(x: f32, y: f32) -> f32 {
    let xi = x.floor();
    let yi = y.floor();
    let xf = x - xi;
    let yf = y - yi;
    let sx = xf * xf * (3.0 - 2.0 * xf);
    let sy = yf * yf * (3.0 - 2.0 * yf);
    let h = |a: i32, b: i32| (hash2(a, b) % 1024) as f32 / 1023.0;
    let (ix, iy) = (xi as i32, yi as i32);
    let a = h(ix, iy);
    let b = h(ix + 1, iy);
    let c = h(ix, iy + 1);
    let d = h(ix + 1, iy + 1);
    let top = a + (b - a) * sx;
    let bot = c + (d - c) * sx;
    top + (bot - top) * sy
}

/// Two octaves of value noise.
fn fbm(x: f32, y: f32) -> f32 {
    0.65 * vnoise(x, y) + 0.35 * vnoise(x * 2.03 + 11.3, y * 2.03 - 7.1)
}

// ---------------------------------------------------------------------------
// Terrain
// ---------------------------------------------------------------------------

fn draw_terrain(g: &Game, cam: &IsoCamera) {
    let (x0, y0, x1, y1) = visible_tile_bounds(cam);
    let z = cam.zoom;
    let hw = TILE_W * 0.5 * z;
    let hh = TILE_H * 0.5 * z;
    // Tile colours for the visible range plus a one-tile margin.
    let (gx0, gy0) = (x0 - 1, y0 - 1);
    let gw = (x1 - gx0 + 2) as usize;
    let gh = (y1 - gy0 + 2) as usize;
    let mut cols = vec![None; gw * gh];
    for ty in 0..gh {
        for tx in 0..gw {
            let (x, y) = (gx0 + tx as i32, gy0 + ty as i32);
            if g.map.in_bounds(x, y) {
                cols[ty * gw + tx] = Some(tile_color(g, x, y));
            }
        }
    }
    // Corner colour: average of the in-map tiles touching it, lit by a soft
    // rolling height field on land so the ground reads as gentle hills.
    let corner = |cx: i32, cy: i32| -> Color {
        let (mut acc, mut n, mut land) = (Color::new(0.0, 0.0, 0.0, 1.0), 0.0, 0.0);
        for (dx, dy) in [(-1, -1), (0, -1), (-1, 0), (0, 0)] {
            let (tx, ty) = (cx + dx - gx0, cy + dy - gy0);
            if let Some(c) = cols[ty as usize * gw + tx as usize] {
                acc.r += c.r;
                acc.g += c.g;
                acc.b += c.b;
                n += 1.0;
                if g.map.get(cx + dx, cy + dy) != Terrain::Water {
                    land += 1.0;
                }
            }
        }
        let h = |x: i32, y: i32| fbm(x as f32 * 0.16 + 5.0, y as f32 * 0.16 - 9.0);
        let slope = (h(cx - 1, cy) - h(cx + 1, cy)) + (h(cx, cy - 1) - h(cx, cy + 1));
        let light = 1.0 + slope * 0.7 * (land / 4.0);
        shade(Color::new(acc.r / n, acc.g / n, acc.b / n, 1.0), light)
    };
    let mut mesh = Mesh { vertices: Vec::new(), indices: Vec::new(), texture: None };
    for y in y0..=y1 {
        for x in x0..=x1 {
            let c = cam.world_to_screen(vec2(x as f32 + 0.5, y as f32 + 0.5));
            if c.x + hw < 0.0
                || c.x - hw > cam.viewport.x
                || c.y + hh < 0.0
                || c.y - hh > cam.viewport.y
            {
                continue;
            }
            let pad = 0.4;
            push_quad(
                &mut mesh,
                [
                    (vec2(c.x, c.y - hh - pad), corner(x, y)),
                    (vec2(c.x + hw + pad, c.y), corner(x + 1, y)),
                    (vec2(c.x, c.y + hh + pad), corner(x + 1, y + 1)),
                    (vec2(c.x - hw - pad, c.y), corner(x, y + 1)),
                ],
            );
        }
    }
    draw_mesh(&mesh);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let c = cam.world_to_screen(vec2(x as f32 + 0.5, y as f32 + 0.5));
            if c.x + hw < 0.0
                || c.x - hw > cam.viewport.x
                || c.y + hh < 0.0
                || c.y - hh > cam.viewport.y
            {
                continue;
            }
            draw_shore(g, x, y, c, hw, hh, z);
            draw_tile_detail(g, cam, x, y, z);
        }
    }
}

/// Appends a quad with per-corner colours (smooth gradients) to `mesh`.
fn push_quad(mesh: &mut Mesh, pts: [(Vec2, Color); 4]) {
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

/// Base terrain colour: patchy grass/dirt, depth-shaded animated water and
/// slowly drifting cloud shadows over everything.
fn tile_color(g: &Game, x: i32, y: i32) -> Color {
    let t = g.time;
    let n = fbm(x as f32 * 0.13, y as f32 * 0.13);
    let fine = vnoise(x as f32 * 0.9 + 3.1, y as f32 * 0.9 - 1.7);
    let col = match g.map.get(x, y) {
        Terrain::Grass => {
            // Lush meadow blending into sun-dried patches.
            let k = 0.86 + 0.26 * n;
            let dry = ((fbm(x as f32 * 0.07 + 40.0, y as f32 * 0.07 - 13.0) - 0.45) * 2.2)
                .clamp(0.0, 1.0);
            let lush = Color::new(0.25, 0.48, 0.19, 1.0);
            let sun = Color::new(0.55, 0.60, 0.25, 1.0);
            let c = mix(lush, sun, dry * 0.75);
            Color::new(c.r * k + 0.02 * fine, c.g * k + 0.03 * fine, c.b * k, 1.0)
        }
        Terrain::Dirt => {
            let k = 0.86 + 0.26 * n;
            Color::new(0.58 * k, 0.44 * k, 0.28 * k, 1.0)
        }
        Terrain::Water => {
            if is_ford(g, x, y) {
                // A wooden ford/bridge: warm planks instead of blue water.
                let k = 0.86 + 0.22 * n;
                Color::new(0.46 * k, 0.33 * k, 0.18 * k, 1.0)
            } else {
                let mut land = 0;
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        if g.map.get(x + dx, y + dy) != Terrain::Water {
                            land += 1;
                        }
                    }
                }
                let shore = (land as f32 / 8.0).min(1.0);
                let wave = ((x as f32 * 0.55 + t * 0.9).sin() * (y as f32 * 0.4 - t * 0.6).cos())
                    * 0.5
                    + 0.5;
                let deep = Color::new(0.05, 0.20, 0.40, 1.0);
                let shallow = Color::new(0.14, 0.52, 0.60, 1.0);
                let c = mix(deep, shallow, shore * 0.8 + wave * 0.10);
                shade(c, 0.94 + wave * 0.10)
            }
        }
    };
    // Drifting cloud shadows.
    let cl = fbm(x as f32 * 0.045 + t * 0.012, y as f32 * 0.045 - t * 0.008);
    let shadow = ((cl - 0.52) / 0.48).clamp(0.0, 1.0);
    shade(col, 1.0 - 0.18 * shadow)
}

/// True when a water tile is a ford (walkable by land units, still water).
fn is_ford(g: &Game, x: i32, y: i32) -> bool {
    g.ford.get(g.map.idx(x, y)).copied().unwrap_or(false)
}

/// Shoreline treatment: wet sand on land, foam on water.
fn draw_shore(g: &Game, x: i32, y: i32, c: Vec2, hw: f32, hh: f32, z: f32) {
    let top = vec2(c.x, c.y - hh);
    let right = vec2(c.x + hw, c.y);
    let bottom = vec2(c.x, c.y + hh);
    let left = vec2(c.x - hw, c.y);
    // Each neighbour and the shared edge of this diamond.
    let neighbors = [
        ((0, -1), [top, right]),
        ((1, 0), [right, bottom]),
        ((0, 1), [bottom, left]),
        ((-1, 0), [left, top]),
    ];
    let water = g.map.get(x, y) == Terrain::Water;
    for ((dx, dy), edge) in neighbors {
        let other = g.map.get(x + dx, y + dy);
        if water && other != Terrain::Water {
            let pulse = 0.5 + 0.5 * (g.time * 1.8 + (x * 3 + y * 5) as f32 * 0.17).sin();
            let a = edge[0] + (c - edge[0]) * 0.07;
            let b = edge[1] + (c - edge[1]) * 0.07;
            draw_line(
                a.x,
                a.y,
                b.x,
                b.y,
                2.4 * z,
                Color::new(0.86, 0.94, 0.96, 0.16 + 0.18 * pulse),
            );
            let a2 = edge[0] + (c - edge[0]) * 0.18;
            let b2 = edge[1] + (c - edge[1]) * 0.18;
            draw_line(
                a2.x,
                a2.y,
                b2.x,
                b2.y,
                1.2 * z,
                Color::new(0.80, 0.90, 0.94, 0.08 + 0.10 * pulse),
            );
        } else if !water && other == Terrain::Water {
            let inset = 0.22;
            let a = edge[0];
            let b = edge[1];
            let a2 = a + (c - a) * inset;
            let b2 = b + (c - b) * inset;
            fill_poly(&[a, b, b2, a2], Color::new(0.56, 0.51, 0.33, 0.55));
            draw_line(
                a.x,
                a.y,
                b.x,
                b.y,
                1.4 * z,
                Color::new(0.40, 0.42, 0.28, 0.55),
            );
        }
    }
}

/// Scatter of small details: grass tufts, flowers, pebbles, water sparkles.
fn draw_tile_detail(g: &Game, cam: &IsoCamera, x: i32, y: i32, z: f32) {
    let h = hash2(x, y);
    let h2 = hash2(x * 7 + 3, y * 13 - 5);
    let u = (h2 % 1000) as f32 / 1000.0;
    let v = ((h2 >> 10) % 1000) as f32 / 1000.0;
    let p = cam.world_to_screen(vec2(x as f32 + u, y as f32 + v));
    match g.map.get(x, y) {
        Terrain::Grass => {
            if h % 6 == 0 {
                let sway = (g.time * 1.6 + x as f32 * 0.7 + y as f32).sin() * 0.8 * z;
                let tint = Color::new(0.22, 0.36, 0.17, 0.85);
                for k in -1i32..=1 {
                    draw_line(
                        p.x + k as f32 * 1.3 * z,
                        p.y,
                        p.x + k as f32 * 1.9 * z + sway,
                        p.y - (3.5 + k.abs() as f32) * z,
                        1.0 * z,
                        tint,
                    );
                }
            }
            if h % 37 == 0 {
                let petal = match h % 3 {
                    0 => Color::new(0.95, 0.90, 0.55, 1.0),
                    1 => Color::new(0.92, 0.62, 0.75, 1.0),
                    _ => Color::new(0.85, 0.88, 0.95, 1.0),
                };
                draw_circle(p.x, p.y - 2.0 * z, 1.6 * z, petal);
                draw_circle(
                    p.x,
                    p.y - 2.0 * z,
                    0.7 * z,
                    Color::new(0.95, 0.75, 0.25, 1.0),
                );
            }
            if h % 61 == 0 {
                draw_ellipse_fill(p, 3.0 * z, 1.6 * z, Color::new(0.36, 0.35, 0.32, 1.0));
                draw_ellipse_fill(
                    p + vec2(-0.6 * z, -0.5 * z),
                    1.4 * z,
                    0.7 * z,
                    Color::new(0.52, 0.51, 0.47, 1.0),
                );
            }
        }
        Terrain::Dirt => {
            if h % 9 == 0 {
                draw_ellipse_fill(p, 2.2 * z, 1.1 * z, Color::new(0.34, 0.28, 0.18, 0.9));
            }
            if h % 23 == 0 {
                draw_ellipse_fill(
                    p + vec2(1.0 * z, -1.0 * z),
                    1.2 * z,
                    0.8 * z,
                    Color::new(0.60, 0.53, 0.38, 0.9),
                );
            }
        }
        Terrain::Water => {
            if is_ford(g, x, y) {
                // Planks across the ford.
                let wood = Color::new(0.60, 0.44, 0.24, 0.95);
                let dark = Color::new(0.34, 0.24, 0.12, 0.9);
                for k in -1i32..=1 {
                    let yy = p.y + k as f32 * 2.6 * z;
                    draw_line(p.x - 7.0 * z, yy, p.x + 7.0 * z, yy, 1.8 * z, wood);
                    draw_line(
                        p.x - 7.0 * z,
                        yy + 1.0 * z,
                        p.x + 7.0 * z,
                        yy + 1.0 * z,
                        0.8 * z,
                        dark,
                    );
                }
                return;
            }
            if h % 4 == 0 {
                let shimmer = (g.time * 1.5 + h as f32 * 0.01).sin() * 0.5 + 0.5;
                draw_line(
                    p.x - 6.0 * z,
                    p.y,
                    p.x + 6.0 * z,
                    p.y,
                    1.4 * z,
                    Color::new(0.65, 0.82, 0.95, 0.18 + 0.22 * shimmer),
                );
            }
            if h % 29 == 0 {
                let glint = (g.time * 2.2 + h as f32 * 0.05).sin();
                if glint > 0.3 {
                    draw_circle(p.x, p.y, 1.4 * z, Color::new(0.95, 0.98, 1.0, 0.35 * glint));
                }
            }
        }
    }
}

/// Soft vignette and a warm sunlight grade over the finished world.
fn draw_atmosphere(cam: &IsoCamera) {
    let vp = cam.viewport;
    draw_rectangle(0.0, 0.0, vp.x, vp.y, Color::new(1.0, 0.86, 0.55, 0.025));
    let d = vp.x.min(vp.y) * 0.22;
    let dark = Color::new(0.02, 0.01, 0.0, 0.38);
    let clear = Color::new(0.02, 0.01, 0.0, 0.0);
    let (o, i) = (
        [vec2(0.0, 0.0), vec2(vp.x, 0.0), vp, vec2(0.0, vp.y)],
        [vec2(d, d), vec2(vp.x - d, d), vp - vec2(d, d), vec2(d, vp.y - d)],
    );
    let mut mesh = Mesh { vertices: Vec::new(), indices: Vec::new(), texture: None };
    for k in 0..4 {
        let n = (k + 1) % 4;
        push_quad(&mut mesh, [(o[k], dark), (o[n], dark), (i[n], clear), (i[k], clear)]);
    }
    draw_mesh(&mesh);
}

// ---------------------------------------------------------------------------
// Entities
// ---------------------------------------------------------------------------

/// Layered contact shadow plus a pulsing selection ring in the owner's
/// colours. Used by every drawable entity so the whole game shares one look.
fn ground_deco(g: &Game, s: Vec2, z: f32, owner: u32, selected: bool, rx: f32, ry: f32) {
    draw_ellipse_fill(
        vec2(s.x + 2.0 * z, s.y + 1.0 * z),
        rx * 1.08,
        ry * 1.05,
        Color::new(0.0, 0.0, 0.0, 0.15),
    );
    draw_ellipse_fill(s, rx * 0.72, ry * 0.72, Color::new(0.0, 0.0, 0.0, 0.22));
    if selected {
        let pulse = 0.5 + 0.5 * (g.time * 3.0).sin();
        draw_ellipse_ring(s, rx * 1.4, ry * 1.7, 1.5, alpha(player_color(owner), 0.30));
        draw_ellipse_ring(
            s,
            rx * 1.25 + 1.5 * pulse * z,
            ry * 1.45 + 0.8 * pulse * z,
            2.0,
            alpha(gold(), 0.72 + 0.28 * pulse),
        );
    }
}

fn entity_depth(e: &Entity) -> f32 {
    let mut depth = e.pos.x + e.pos.y;
    if e.kind.is_building() {
        let (w, h) = stats(e.kind).foot;
        depth += (w + h) as f32 * 0.5;
    }
    depth
}

fn draw_entities(g: &Game, cam: &IsoCamera) {
    let mut list: Vec<(f32, usize)> = Vec::new();
    for (i, e) in g.entities.iter().enumerate() {
        if e.dead {
            continue;
        }
        if e.aboard.is_some() {
            continue;
        }
        if e.owner != Some(g.player) && !g.visible_at_pos(e.pos) {
            continue;
        }
        list.push((entity_depth(e), i));
    }
    list.sort_by(|a, b| {
        a.0.partial_cmp(&b.0)
            .unwrap()
            .then(a.1.cmp(&b.1))
    });
    for (_, i) in list {
        let e = &g.entities[i];
        if e.kind.is_resource() {
            draw_resource(g, cam, e);
        } else if e.kind.is_building() {
            draw_building(g, cam, e);
        } else {
            draw_unit(g, cam, e);
        }
    }
}

/// Approximate pixel height of a building's rendered sprite, matching the
/// click hitbox used in game.rs.
fn building_sprite_height(kind: Kind) -> f32 {
    match kind {
        Kind::House => 60.0,
        Kind::Barracks => 72.0,
        Kind::ArcheryRange => 68.0,
        Kind::Stable => 70.0,
        Kind::SiegeWorkshop => 76.0,
        Kind::TownCenter => 100.0,
        Kind::Temple => 84.0,
        Kind::WatchTower => 124.0,
        Kind::Dock => 46.0,
        Kind::Farm => 28.0,
        Kind::Wall | Kind::Gate => 40.0,
        _ => 50.0,
    }
}

/// True if the building's rendered walls/roof cover the given screen point.
fn building_covers_screen_point(b: &Entity, cam: &IsoCamera, screen: Vec2) -> bool {
    let min = b.footprint_min();
    let max = b.footprint_max();
    let w = max.x - min.x;
    let h = max.y - min.y;
    let z = cam.zoom;
    let c = cam.world_to_screen(b.pos);
    let rx = ((w + h) * 0.5 * TILE_W * 0.5 * z).max(1.0);
    let ry = ((w + h) * 0.5 * TILE_H * 0.5 * z).max(1.0);
    let dx = (screen.x - c.x).abs();
    let budget = 1.0 - dx / rx;
    if budget <= 0.0 {
        return false;
    }
    let height_px = building_sprite_height(b.kind) * z;
    let diamond_low = c.y - budget * ry;
    let diamond_high = c.y + budget * ry;
    screen.y + height_px >= diamond_low && screen.y <= diamond_high
}

/// A Unit is considered hidden when a building is drawn after it (greater
/// depth) and its sprite covers the unit's screen position.
fn unit_is_occluded(g: &Game, cam: &IsoCamera, e: &Entity, screen: Vec2) -> bool {
    let depth = e.pos.x + e.pos.y;
    g.entities.iter().any(|b| {
        if b.dead || !b.kind.is_building() || entity_depth(b) <= depth {
            return false;
        }
        building_covers_screen_point(b, cam, screen)
    })
}

fn draw_occluded_units(g: &Game, cam: &IsoCamera) {
    let z = cam.zoom;
    for e in &g.entities {
        if e.dead || !e.kind.is_unit() || e.aboard.is_some() {
            continue;
        }
        if e.owner != Some(g.player) && !g.visible_at_pos(e.pos) {
            continue;
        }
        let s = cam.world_to_screen(e.pos);
        if !unit_is_occluded(g, cam, e, s) {
            continue;
        }
        let owner = e.owner.unwrap_or(0);
        let col = player_color(owner);
        let selected = g.selected.contains(&e.id);
        let naval = e.kind.is_naval();
        let scale = if naval { 1.35 } else { 1.0 };
        let body_h = 17.0 * z * scale;
        let body_w = 5.5 * z * scale;
        let ghost = alpha(col, 0.72);
        let outline = alpha(Color::new(1.0, 0.96, 0.82, 1.0), 0.78);

        // Soft halo so the silhouette reads clearly over busy wall textures.
        draw_ellipse_fill(s, 11.0 * z * scale, 5.5 * z * scale, alpha(col, 0.20));
        // Simple translucent body and head, in the owner's colour.
        fill_poly(
            &[
                vec2(s.x - body_w, s.y - 1.0 * z),
                vec2(s.x + body_w, s.y - 1.0 * z),
                vec2(s.x + body_w * 0.78, s.y - body_h),
                vec2(s.x - body_w * 0.78, s.y - body_h),
            ],
            ghost,
        );
        draw_line(
            s.x - body_w,
            s.y - 1.0 * z,
            s.x - body_w * 0.78,
            s.y - body_h,
            1.3 * z,
            outline,
        );
        draw_line(
            s.x + body_w,
            s.y - 1.0 * z,
            s.x + body_w * 0.78,
            s.y - body_h,
            1.3 * z,
            outline,
        );
        let head = vec2(s.x, s.y - body_h - 4.0 * z * scale);
        draw_circle(head.x, head.y, 4.2 * z * scale, ghost);
        draw_circle_lines(head.x, head.y, 4.2 * z * scale, 1.3 * z, outline);
        draw_ellipse_ring(
            s,
            10.0 * z * scale,
            5.0 * z * scale,
            if selected { 1.8 } else { 1.0 },
            if selected {
                alpha(gold(), 0.85)
            } else {
                alpha(Color::new(1.0, 1.0, 1.0, 1.0), 0.32)
            },
        );
        draw_hp_bar(e, s, z, selected, 34.0 * z * scale);
    }
}

/// Glowing channel beam from a converting Preacher to its target, with a
/// conversion progress bar over the victim.
fn draw_conversion_channels(g: &Game, cam: &IsoCamera) {
    let z = cam.zoom;
    for e in &g.entities {
        if e.dead || e.kind != Kind::Preacher || e.task.kind != TaskKind::Convert {
            continue;
        }
        if e.owner != Some(g.player) && !g.visible_at_pos(e.pos) {
            continue;
        }
        let Some(tid) = e.task.target else { continue };
        let Some(t) = g.entity(tid) else { continue };
        if t.dead {
            continue;
        }
        let a = cam.world_to_screen(e.pos) + vec2(0.0, -20.0 * z);
        let b = cam.world_to_screen(t.pos) + vec2(0.0, -10.0 * z);
        let pulse = 0.5 + 0.5 * (g.time * 7.0 + e.id as f32).sin();
        draw_line(
            a.x,
            a.y,
            b.x,
            b.y,
            3.2 * z,
            Color::new(1.0, 0.86, 0.36, 0.20 + 0.16 * pulse),
        );
        draw_line(
            a.x,
            a.y,
            b.x,
            b.y,
            1.4 * z,
            Color::new(1.0, 0.95, 0.70, 0.72),
        );
        let ring = (6.0 + pulse * 3.0) * z;
        draw_circle_lines(b.x, b.y, ring, 1.6 * z, Color::new(1.0, 0.88, 0.42, 0.85));
        let frac = (e.convert_progress / CONVERT_TIME).clamp(0.0, 1.0);
        let w = 30.0 * z;
        let y = b.y - 28.0 * z;
        draw_rectangle(b.x - w / 2.0 - 1.5, y - 1.5, w + 3.0, 7.0 * z + 3.0, Color::new(0.0, 0.0, 0.0, 0.65));
        draw_rectangle(b.x - w / 2.0, y, w, 7.0 * z, Color::new(0.16, 0.12, 0.08, 0.95));
        draw_rectangle(
            b.x - w / 2.0,
            y,
            w * frac,
            7.0 * z,
            Color::new(1.0, 0.86, 0.35, 1.0),
        );
    }
}

/// Outline the resource, building or farm that a selected villager was just
/// sent to work on, so the assigned target is easy to spot.
fn draw_target_highlights(g: &Game, cam: &IsoCamera) {
    let z = cam.zoom;
    let mut seen: Vec<u32> = Vec::new();
    for e in &g.entities {
        if e.dead || e.kind != Kind::Villager || e.owner != Some(g.player) {
            continue;
        }
        if !g.selected.contains(&e.id) {
            continue;
        }
        if !matches!(
            e.task.kind,
            TaskKind::Gather | TaskKind::Build | TaskKind::Repair
        ) {
            continue;
        }
        let Some(tid) = e.task.target else { continue };
        if seen.contains(&tid) {
            continue;
        }
        let Some(t) = g.entity(tid) else { continue };
        if t.dead {
            continue;
        }
        seen.push(tid);
        let c = footprint_corners(cam, t);
        let pulse = 0.5 + 0.5 * (g.time * 3.5).sin();
        let col = if e.task.kind == TaskKind::Repair {
            Color::new(0.48, 0.92, 0.52, 1.0)
        } else {
            gold()
        };
        fill_poly(&c, alpha(col, 0.07 + 0.06 * pulse));
        for k in 0..4 {
            let a = c[k];
            let b = c[(k + 1) % 4];
            draw_line(a.x, a.y, b.x, b.y, 3.4 * z, alpha(col, 0.28 + 0.18 * pulse));
            draw_line(a.x, a.y, b.x, b.y, 1.7 * z, alpha(col, 0.80 + 0.20 * pulse));
        }
        // Corner ticks make the boundary pop on busy terrain.
        for p in c {
            draw_circle(p.x, p.y, 2.2 * z, alpha(col, 0.85));
        }
    }
}

fn draw_unit(g: &Game, cam: &IsoCamera, e: &Entity) {
    if e.kind.is_naval() {
        draw_boat(g, cam, e);
        return;
    }
    if e.kind == Kind::Chariot {
        draw_chariot(g, cam, e);
        return;
    }
    if e.kind == Kind::BatteringRam {
        draw_battering_ram(g, cam, e);
        return;
    }
    if e.kind == Kind::Catapult {
        draw_catapult(g, cam, e);
        return;
    }
    if e.kind.is_cavalry() {
        draw_cavalry(g, cam, e);
        return;
    }
    let s = cam.world_to_screen(e.pos);
    let z = cam.zoom;
    let owner = e.owner.unwrap_or(0);
    let selected = g.selected.contains(&e.id);
    let walking = e.path_i < e.path.len();
    let attacking =
        matches!(e.task.kind, TaskKind::Attack | TaskKind::AttackMove) && e.path_i >= e.path.len();
    let phase = e.anim + e.id as f32 * 0.37;
    let bob = if walking {
        (e.anim * 11.0).sin().abs() * 2.0 * z
    } else {
        ((g.time * 2.2 + phase).sin() * 0.5 + 0.5) * 0.7 * z
    };
    let lean = if attacking {
        (phase * 14.0).sin() * 1.3 * z
    } else {
        0.0
    };
    let base = vec2(s.x + lean, s.y - bob);
    let skin = Color::new(0.85, 0.68, 0.52, 1.0);
    let hurt = (e.attacked_timer * 5.0).clamp(0.0, 1.0);
    let col = mix(
        player_color(owner),
        Color::new(1.0, 0.35, 0.25, 1.0),
        hurt * 0.55,
    );
    let dark = shade(col, 0.45);

    // Dust kicked up while walking.
    if walking {
        let ph = (e.anim * 2.2).fract();
        for k in 0..2 {
            let t = (ph + k as f32 * 0.5).fract();
            draw_circle(
                s.x - 4.0 * z + k as f32 * 8.0 * z,
                s.y - 1.0 * z,
                (1.8 + 3.2 * t) * z,
                Color::new(0.58, 0.51, 0.38, 0.20 * (1.0 - t)),
            );
        }
    }

    ground_deco(g, s, z, owner, selected, 12.0 * z, 5.0 * z);

    // Legs.
    let stride = if walking {
        (e.anim * 11.0).sin() * 2.5 * z
    } else {
        0.0
    };
    let leg = shade(Color::new(0.28, 0.22, 0.16, 1.0), 1.0);
    draw_line(
        base.x - 3.0 * z,
        base.y,
        base.x - 2.0 * z + stride,
        base.y - 8.0 * z,
        2.5 * z,
        leg,
    );
    draw_line(
        base.x + 3.0 * z,
        base.y,
        base.x + 2.0 * z - stride,
        base.y - 8.0 * z,
        2.5 * z,
        leg,
    );

    // Torso.
    let torso_top = base.y - 17.0 * z;
    draw_rectangle(base.x - 5.5 * z, torso_top, 11.0 * z, 10.0 * z, col);
    draw_rectangle(
        base.x - 5.5 * z,
        torso_top,
        2.2 * z,
        10.0 * z,
        shade(col, 1.16),
    );
    draw_rectangle(
        base.x + 3.3 * z,
        torso_top,
        2.2 * z,
        10.0 * z,
        shade(col, 0.72),
    );
    draw_rectangle(
        base.x - 5.5 * z,
        torso_top,
        11.0 * z,
        1.8 * z,
        shade(col, 1.30),
    );
    draw_rectangle(
        base.x - 5.5 * z,
        torso_top + 8.2 * z,
        11.0 * z,
        1.8 * z,
        shade(col, 0.62),
    );

    // Belt.
    draw_line(
        base.x - 5.0 * z,
        base.y - 9.0 * z,
        base.x + 5.0 * z,
        base.y - 9.0 * z,
        1.5 * z,
        dark,
    );

    // Head.
    let head = vec2(base.x, torso_top - 4.0 * z);
    draw_circle(head.x, head.y, 4.0 * z, skin);
    draw_circle(
        head.x - 1.2 * z,
        head.y - 1.3 * z,
        1.6 * z,
        shade(skin, 1.10),
    );
    draw_circle(
        head.x + 1.4 * z,
        head.y + 1.2 * z,
        1.5 * z,
        shade(skin, 0.78),
    );

    match e.kind {
        Kind::Villager => {
            // Straw hat.
            draw_triangle(
                vec2(head.x - 6.0 * z, head.y - 2.0 * z),
                vec2(head.x + 6.0 * z, head.y - 2.0 * z),
                vec2(head.x, head.y - 7.0 * z),
                Color::new(0.72, 0.60, 0.34, 1.0),
            );
            // Tool.
            let swing = if walking {
                0.0
            } else {
                (e.anim * 3.0).sin() * 2.0 * z
            };
            draw_line(
                base.x + 6.0 * z,
                base.y - 13.0 * z,
                base.x + 10.0 * z + swing,
                base.y - 20.0 * z,
                1.6 * z,
                Color::new(0.5, 0.35, 0.2, 1.0),
            );
        }
        Kind::Militia => {
            // Helmet.
            draw_rectangle(
                head.x - 4.0 * z,
                head.y - 5.0 * z,
                8.0 * z,
                3.0 * z,
                Color::new(0.55, 0.58, 0.62, 1.0),
            );
            // Shield.
            draw_circle(
                base.x - 7.0 * z,
                base.y - 12.0 * z,
                4.5 * z,
                shade(col, 0.8),
            );
            draw_circle_lines(base.x - 7.0 * z, base.y - 12.0 * z, 4.5 * z, 1.0, gold());
            // Sword.
            draw_line(
                base.x + 6.0 * z,
                base.y - 13.0 * z,
                base.x + 12.0 * z,
                base.y - 22.0 * z,
                1.8 * z,
                Color::new(0.82, 0.84, 0.88, 1.0),
            );
        }
        Kind::Spearman => {
            // Helmet with a short crest.
            draw_rectangle(
                head.x - 4.0 * z,
                head.y - 5.0 * z,
                8.0 * z,
                3.0 * z,
                Color::new(0.55, 0.58, 0.62, 1.0),
            );
            draw_line(
                head.x,
                head.y - 5.0 * z,
                head.x,
                head.y - 9.0 * z,
                1.4 * z,
                Color::new(0.75, 0.30, 0.22, 1.0),
            );
            // Small shield.
            draw_circle(
                base.x - 7.0 * z,
                base.y - 12.0 * z,
                3.6 * z,
                shade(col, 0.8),
            );
            draw_circle_lines(base.x - 7.0 * z, base.y - 12.0 * z, 3.6 * z, 1.0, gold());
            // Long spear.
            let thrust = if walking {
                0.0
            } else {
                (e.anim * 6.0).sin() * 1.5 * z
            };
            draw_line(
                base.x + 4.0 * z,
                base.y - 8.0 * z,
                base.x + 13.0 * z + thrust,
                base.y - 30.0 * z + thrust,
                1.6 * z,
                Color::new(0.5, 0.35, 0.2, 1.0),
            );
            draw_triangle(
                vec2(base.x + 12.0 * z + thrust, base.y - 31.0 * z + thrust),
                vec2(base.x + 15.0 * z + thrust, base.y - 29.0 * z + thrust),
                vec2(base.x + 12.5 * z + thrust, base.y - 27.0 * z + thrust),
                Color::new(0.82, 0.84, 0.88, 1.0),
            );
        }
        Kind::Archer => {
            // Hood.
            draw_circle(
                head.x,
                head.y - 1.0 * z,
                4.6 * z,
                Color::new(0.25, 0.38, 0.24, 1.0),
            );
            // Bow.
            let bx = base.x + 7.0 * z;
            let by = base.y - 13.0 * z;
            for k in 0..5 {
                let a0 = -1.2 + k as f32 * 0.5;
                let a1 = -1.2 + (k + 1) as f32 * 0.5;
                draw_line(
                    bx + a0.cos() * 6.0 * z,
                    by + a0.sin() * 8.0 * z,
                    bx + a1.cos() * 6.0 * z,
                    by + a1.sin() * 8.0 * z,
                    1.2 * z,
                    Color::new(0.55, 0.38, 0.2, 1.0),
                );
            }
            draw_line(
                bx,
                by - 7.0 * z,
                bx,
                by + 7.0 * z,
                0.8 * z,
                Color::new(0.85, 0.85, 0.8, 0.8),
            );
        }
        Kind::Preacher => {
            // Long robe over the legs.
            fill_poly(
                &[
                    vec2(base.x - 6.5 * z, base.y - 1.0 * z),
                    vec2(base.x + 6.5 * z, base.y - 1.0 * z),
                    vec2(base.x + 4.5 * z, base.y - 18.0 * z),
                    vec2(base.x - 4.5 * z, base.y - 18.0 * z),
                ],
                shade(col, 0.92),
            );
            draw_line(
                base.x,
                base.y - 3.0 * z,
                base.x,
                base.y - 17.0 * z,
                1.0 * z,
                Color::new(0.95, 0.87, 0.55, 0.9),
            );
            // Hood.
            draw_circle(head.x, head.y - 1.0 * z, 4.8 * z, shade(col, 1.18));
            // Staff with a softly pulsing orb.
            let sx = base.x + 8.0 * z;
            draw_line(
                sx,
                base.y + 1.0 * z,
                sx,
                base.y - 24.0 * z,
                1.6 * z,
                Color::new(0.50, 0.35, 0.20, 1.0),
            );
            let glow = 0.5 + 0.5 * (e.anim * 3.0).sin();
            draw_circle(
                sx,
                base.y - 25.0 * z,
                (3.2 + glow) * z,
                Color::new(1.0, 0.92, 0.55, 0.45 + 0.25 * glow),
            );
            draw_circle(
                sx,
                base.y - 25.0 * z,
                1.9 * z,
                Color::new(1.0, 0.97, 0.78, 1.0),
            );
            // Expanding heal ring while tending a wounded ally, or a golden
            // conversion halo while channeling an enemy.
            if e.task.kind == TaskKind::Heal {
                let t = (e.anim * 1.6).fract();
                draw_circle_lines(
                    base.x,
                    base.y - 10.0 * z,
                    (7.0 + t * 11.0) * z,
                    1.5,
                    Color::new(1.0, 0.95, 0.60, 1.0 - t),
                );
            } else if e.task.kind == TaskKind::Convert {
                let t = (e.anim * 1.6).fract();
                draw_circle_lines(
                    base.x,
                    base.y - 10.0 * z,
                    (8.0 + t * 12.0) * z,
                    1.7,
                    Color::new(1.0, 0.82, 0.30, 1.0 - t),
                );
            }
        }
        _ => {}
    }

    // Fish net: a villager netting a shoal from the shore.
    if e.kind == Kind::Villager && e.task.kind == TaskKind::Gather {
        if let Some(t) = e.task.target.and_then(|id| g.entity(id)) {
            if t.kind.is_fish() {
                let hand = vec2(base.x + 6.0 * z, base.y - 16.0 * z);
                let dir = (cam.world_to_screen(t.pos) - hand).normalize_or_zero();
                let side = vec2(-dir.y, dir.x);
                let cx = hand.x + dir.x * 15.0 * z;
                let cy = hand.y + dir.y * 15.0 * z;
                // Line from the hand out to the net.
                draw_line(
                    hand.x,
                    hand.y,
                    cx,
                    cy,
                    1.0 * z,
                    Color::new(0.85, 0.85, 0.8, 0.8),
                );
                // Mesh: a fan of strands closing on the water.
                for k in 0..4 {
                    let f = k as f32 / 3.0 - 0.5;
                    draw_line(
                        cx + side.x * f * 9.0 * z - dir.x * 3.0 * z,
                        cy + side.y * f * 9.0 * z - dir.y * 3.0 * z,
                        cx + side.x * f * 5.0 * z + dir.x * 4.0 * z,
                        cy + side.y * f * 5.0 * z + dir.y * 4.0 * z,
                        1.0 * z,
                        Color::new(0.80, 0.82, 0.78, 0.85),
                    );
                }
                // Rim of the net.
                draw_line(
                    cx - side.x * 9.0 * z,
                    cy - side.y * 9.0 * z,
                    cx + side.x * 9.0 * z,
                    cy + side.y * 9.0 * z,
                    1.2 * z,
                    Color::new(0.70, 0.72, 0.68, 0.9),
                );
                // Ripples where the net meets the water.
                let t01 = (e.anim * 1.4).fract();
                draw_circle_lines(
                    cx + dir.x * 2.0 * z,
                    cy + dir.y * 2.0 * z,
                    (3.0 + t01 * 5.0) * z,
                    1.0,
                    Color::new(0.85, 0.95, 1.0, 0.7 * (1.0 - t01)),
                );
            }
        }
    }

    // Carrying indicator.
    if e.carry > 0 {
        if let Some(res) = e.carry_res {
            let p = vec2(base.x - 7.0 * z, torso_top - 1.0 * z);
            draw_circle(p.x, p.y, 3.2 * z, res.color());
            draw_circle_lines(p.x, p.y, 3.2 * z, 0.8, Color::new(0.0, 0.0, 0.0, 0.5));
        }
    }

    draw_hp_bar(e, s, z, selected, 31.0 * z);
}

/// The horse under (or in front of) a mounted unit.
fn draw_horse(base: Vec2, z: f32, stride: f32, horse: Color, horse_dark: Color, saddle: Color) {
    // Four legs, alternating stride.
    for (dx, phase) in [(-8.0, 1.0), (-4.0, -1.0), (5.0, -1.0), (8.0, 1.0)] {
        draw_line(
            base.x + dx * z,
            base.y - 8.0 * z,
            base.x + (dx + stride * phase) * z,
            base.y,
            2.2 * z,
            horse_dark,
        );
    }

    // Body, neck, head and tail.
    draw_ellipse_fill(vec2(base.x, base.y - 11.0 * z), 11.0 * z, 5.0 * z, horse);
    draw_line(
        base.x + 8.0 * z,
        base.y - 13.0 * z,
        base.x + 12.0 * z,
        base.y - 20.0 * z,
        4.0 * z,
        horse,
    );
    draw_circle(base.x + 13.0 * z, base.y - 21.0 * z, 2.8 * z, horse);
    draw_line(
        base.x - 10.0 * z,
        base.y - 12.0 * z,
        base.x - 14.0 * z,
        base.y - 5.0 * z,
        2.0 * z,
        horse_dark,
    );
    // Saddle blanket in the owner's colour.
    draw_rectangle(
        base.x - 4.0 * z,
        base.y - 17.0 * z,
        8.0 * z,
        3.0 * z,
        saddle,
    );
}

fn draw_cavalry(g: &Game, cam: &IsoCamera, e: &Entity) {
    let s = cam.world_to_screen(e.pos);
    let z = cam.zoom;
    let owner = e.owner.unwrap_or(0);
    let col = player_color(owner);
    let selected = g.selected.contains(&e.id);
    let walking = e.path_i < e.path.len();
    let stride = if walking {
        (e.anim * 11.0).sin() * 3.0 * z
    } else {
        0.0
    };
    let bob = if walking {
        (e.anim * 11.0).sin().abs() * 1.5 * z
    } else {
        0.0
    };
    let base = vec2(s.x, s.y - bob);
    let horse = Color::new(0.42, 0.30, 0.20, 1.0);
    let horse_dark = shade(horse, 0.7);
    let skin = Color::new(0.85, 0.68, 0.52, 1.0);

    ground_deco(g, s, z, owner, selected, 15.0 * z, 6.0 * z);

    // Four legs, alternating stride.
    draw_horse(base, z, stride, horse, horse_dark, col);

    // Rider.
    let torso_top = base.y - 30.0 * z;
    draw_rectangle(base.x - 4.5 * z, torso_top, 9.0 * z, 9.0 * z, col);
    let head = vec2(base.x, torso_top - 4.0 * z);
    draw_circle(head.x, head.y, 3.6 * z, skin);
    draw_rectangle(
        head.x - 3.6 * z,
        head.y - 4.0 * z,
        7.2 * z,
        2.5 * z,
        Color::new(0.55, 0.58, 0.62, 1.0),
    );

    if e.kind == Kind::Knight {
        // Lance and shield.
        draw_line(
            base.x + 4.0 * z,
            base.y - 26.0 * z,
            base.x + 17.0 * z,
            base.y - 37.0 * z,
            1.8 * z,
            Color::new(0.82, 0.84, 0.88, 1.0),
        );
        draw_circle(
            base.x - 5.0 * z,
            base.y - 24.0 * z,
            4.0 * z,
            shade(col, 0.8),
        );
        draw_circle_lines(base.x - 5.0 * z, base.y - 24.0 * z, 4.0 * z, 1.0, gold());
    } else {
        // Recurve bow.
        let bx = base.x + 5.0 * z;
        let by = base.y - 25.0 * z;
        for k in 0..5 {
            let a0 = -1.2 + k as f32 * 0.5;
            let a1 = -1.2 + (k + 1) as f32 * 0.5;
            draw_line(
                bx + a0.cos() * 5.0 * z,
                by + a0.sin() * 7.0 * z,
                bx + a1.cos() * 5.0 * z,
                by + a1.sin() * 7.0 * z,
                1.1 * z,
                Color::new(0.55, 0.38, 0.2, 1.0),
            );
        }
    }

    draw_hp_bar(e, s, z, selected, 34.0 * z);
}

/// A horse pulling a covered cart: the "horse carriage".
fn draw_chariot(g: &Game, cam: &IsoCamera, e: &Entity) {
    let s = cam.world_to_screen(e.pos);
    let z = cam.zoom;
    let owner = e.owner.unwrap_or(0);
    let col = player_color(owner);
    let selected = g.selected.contains(&e.id);
    let walking = e.path_i < e.path.len();
    let stride = if walking {
        (e.anim * 11.0).sin() * 3.0 * z
    } else {
        0.0
    };
    let bob = if walking {
        (e.anim * 11.0).sin().abs() * 1.5 * z
    } else {
        0.0
    };
    let base = vec2(s.x, s.y - bob);
    let horse = Color::new(0.42, 0.30, 0.20, 1.0);
    let horse_dark = shade(horse, 0.7);
    let skin = Color::new(0.85, 0.68, 0.52, 1.0);
    let wood = Color::new(0.47, 0.31, 0.17, 1.0);

    ground_deco(g, s, z, owner, selected, 18.0 * z, 6.5 * z);

    // Cart body behind the horse.
    let cx = base.x - 9.0 * z;
    let cart_top = base.y - 20.0 * z;
    draw_rectangle(cx - 12.0 * z, cart_top, 24.0 * z, 13.0 * z, wood);
    draw_rectangle(
        cx - 12.0 * z,
        cart_top,
        24.0 * z,
        3.0 * z,
        shade(wood, 1.35),
    );
    // Canopy in the owner's colour.
    draw_triangle(
        vec2(cx - 12.0 * z, cart_top),
        vec2(cx + 12.0 * z, cart_top),
        vec2(cx, cart_top - 11.0 * z),
        shade(col, 0.95),
    );

    // Wheels with turning spokes.
    for wx in [-16.0f32, -2.0] {
        let wc = vec2(cx + wx * z, base.y - 3.0 * z);
        draw_circle(wc.x, wc.y, 5.5 * z, Color::new(0.28, 0.19, 0.11, 1.0));
        draw_circle(wc.x, wc.y, 3.6 * z, Color::new(0.56, 0.41, 0.24, 1.0));
        for k in 0..4 {
            let a = k as f32 * std::f32::consts::FRAC_PI_4 + e.anim * 1.2;
            draw_line(
                wc.x - a.cos() * 4.6 * z,
                wc.y - a.sin() * 4.6 * z,
                wc.x + a.cos() * 4.6 * z,
                wc.y + a.sin() * 4.6 * z,
                1.0,
                Color::new(0.28, 0.19, 0.11, 1.0),
            );
        }
    }

    // The horse pulls from the front.
    draw_horse(base, z, stride, horse, horse_dark, col);

    // Driver standing in the cart.
    let torso_top = cart_top - 15.0 * z;
    draw_rectangle(cx - 4.0 * z, torso_top, 8.0 * z, 10.0 * z, col);
    let head = vec2(cx, torso_top - 4.0 * z);
    draw_circle(head.x, head.y, 3.6 * z, skin);
    draw_rectangle(
        head.x - 4.2 * z,
        head.y - 4.2 * z,
        8.4 * z,
        2.4 * z,
        shade(col, 1.25),
    );
    // Reins to the horse.
    draw_line(
        cx + 4.0 * z,
        torso_top + 4.0 * z,
        base.x + 13.0 * z,
        base.y - 21.0 * z,
        1.0,
        Color::new(0.25, 0.18, 0.10, 0.9),
    );

    draw_hp_bar(e, s, z, selected, 40.0 * z);
}

/// A wheeled timber shed with a swinging iron-headed ram.
fn draw_battering_ram(g: &Game, cam: &IsoCamera, e: &Entity) {
    let s = cam.world_to_screen(e.pos);
    let z = cam.zoom;
    let owner = e.owner.unwrap_or(0);
    let col = player_color(owner);
    let selected = g.selected.contains(&e.id);
    let walking = e.path_i < e.path.len();
    let attacking = matches!(e.task.kind, TaskKind::Attack) && !walking;
    let swing = if attacking {
        (e.anim * 9.0).sin().abs() * 6.0 * z
    } else {
        (e.anim * 2.0).sin() * 0.6 * z
    };
    ground_deco(g, s, z, owner, selected, 16.0 * z, 6.0 * z);

    // Wheels with turning spokes.
    for wx in [-10.0f32, 10.0] {
        let wc = vec2(s.x + wx * z, s.y - 2.0 * z);
        draw_circle(wc.x, wc.y, 5.0 * z, Color::new(0.26, 0.17, 0.10, 1.0));
        draw_circle(wc.x, wc.y, 3.2 * z, Color::new(0.55, 0.40, 0.23, 1.0));
        let a = e.anim * 3.0 + wx * 0.13;
        draw_line(
            wc.x - a.cos() * 3.0 * z,
            wc.y - a.sin() * 3.0 * z,
            wc.x + a.cos() * 3.0 * z,
            wc.y + a.sin() * 3.0 * z,
            1.0,
            Color::new(0.26, 0.17, 0.10, 1.0),
        );
    }

    // Timber body and roof.
    let top = s.y - 22.0 * z;
    draw_rectangle(
        s.x - 14.0 * z,
        top,
        28.0 * z,
        16.0 * z,
        Color::new(0.45, 0.32, 0.18, 1.0),
    );
    draw_rectangle(
        s.x - 14.0 * z,
        top,
        28.0 * z,
        3.0 * z,
        Color::new(0.58, 0.43, 0.25, 1.0),
    );
    // Hide canopy in the owner's colour.
    fill_poly(
        &[
            vec2(s.x - 15.0 * z, top),
            vec2(s.x + 15.0 * z, top),
            vec2(s.x + 12.0 * z, top - 9.0 * z),
            vec2(s.x - 12.0 * z, top - 9.0 * z),
        ],
        shade(col, 0.9),
    );
    for k in -1i32..=1 {
        draw_line(
            s.x + k as f32 * 7.0 * z,
            top - 8.5 * z,
            s.x + k as f32 * 7.0 * z,
            top,
            0.8,
            shade(col, 0.65),
        );
    }

    // The ram itself: a log slung on ropes.
    let log_y = s.y - 8.0 * z;
    draw_line(
        s.x - 12.0 * z,
        top,
        s.x - 10.0 * z + swing,
        log_y - 2.0 * z,
        1.0,
        Color::new(0.30, 0.25, 0.16, 1.0),
    );
    draw_line(
        s.x + 12.0 * z,
        top,
        s.x + 10.0 * z + swing,
        log_y - 2.0 * z,
        1.0,
        Color::new(0.30, 0.25, 0.16, 1.0),
    );
    draw_rectangle(
        s.x - 13.0 * z + swing,
        log_y - 1.5 * z,
        26.0 * z,
        3.5 * z,
        Color::new(0.40, 0.28, 0.15, 1.0),
    );
    draw_line(
        s.x - 13.0 * z + swing,
        log_y,
        s.x + 13.0 * z + swing,
        log_y,
        0.8,
        Color::new(0.55, 0.40, 0.22, 1.0),
    );
    fill_poly(
        &[
            vec2(s.x + 13.0 * z + swing, log_y - 3.0 * z),
            vec2(s.x + 17.0 * z + swing, log_y - 1.5 * z),
            vec2(s.x + 17.0 * z + swing, log_y + 2.0 * z),
            vec2(s.x + 13.0 * z + swing, log_y + 2.0 * z),
        ],
        Color::new(0.60, 0.62, 0.66, 1.0),
    );

    // Pennant.
    let wave = (g.time * 5.0 + e.id as f32).sin() * 0.3;
    draw_line(
        s.x,
        top - 9.0 * z,
        s.x,
        top - 20.0 * z,
        1.2,
        Color::new(0.25, 0.20, 0.14, 1.0),
    );
    fill_poly(
        &[
            vec2(s.x, top - 20.0 * z),
            vec2(s.x + (8.0 + wave * 4.0) * z, top - 18.0 * z),
            vec2(s.x, top - 15.0 * z),
        ],
        col,
    );

    // Impact dust.
    if attacking {
        let p = (e.anim * 2.0).fract();
        draw_circle(
            s.x + 18.0 * z,
            s.y - 6.0 * z,
            (2.0 + p * 4.0) * z,
            Color::new(0.70, 0.64, 0.50, 0.25 * (1.0 - p)),
        );
    }
    draw_hp_bar(e, s, z, selected, 36.0 * z);
}

/// A wooden torsion catapult with a throwing arm and sling.
fn draw_catapult(g: &Game, cam: &IsoCamera, e: &Entity) {
    let s = cam.world_to_screen(e.pos);
    let z = cam.zoom;
    let owner = e.owner.unwrap_or(0);
    let col = player_color(owner);
    let selected = g.selected.contains(&e.id);
    let walking = e.path_i < e.path.len();
    let attacking = matches!(e.task.kind, TaskKind::Attack | TaskKind::AttackMove) && !walking;
    ground_deco(g, s, z, owner, selected, 15.0 * z, 6.0 * z);

    let wood = Color::new(0.47, 0.33, 0.19, 1.0);
    let wood_lit = Color::new(0.60, 0.45, 0.26, 1.0);
    let wood_dark = Color::new(0.31, 0.21, 0.12, 1.0);

    // Wheels.
    for wx in [-9.0f32, 9.0] {
        let wc = vec2(s.x + wx * z, s.y - 2.0 * z);
        draw_circle(wc.x, wc.y, 4.6 * z, wood_dark);
        draw_circle(wc.x, wc.y, 2.8 * z, wood);
        let a = e.anim * 2.4 + wx * 0.15;
        draw_line(
            wc.x - a.cos() * 2.6 * z,
            wc.y - a.sin() * 2.6 * z,
            wc.x + a.cos() * 2.6 * z,
            wc.y + a.sin() * 2.6 * z,
            0.9,
            wood_dark,
        );
    }

    // Base beam.
    draw_rectangle(s.x - 13.0 * z, s.y - 6.0 * z, 26.0 * z, 4.0 * z, wood);
    draw_rectangle(s.x - 13.0 * z, s.y - 6.0 * z, 26.0 * z, 1.2 * z, wood_lit);

    // A-frame.
    let pivot = vec2(s.x, s.y - 15.0 * z);
    draw_line(
        s.x - 9.0 * z,
        s.y - 5.0 * z,
        pivot.x - 1.0 * z,
        pivot.y,
        2.2 * z,
        wood,
    );
    draw_line(
        s.x + 9.0 * z,
        s.y - 5.0 * z,
        pivot.x + 1.0 * z,
        pivot.y,
        2.2 * z,
        wood,
    );
    draw_line(
        s.x - 5.0 * z,
        s.y - 10.0 * z,
        s.x + 5.0 * z,
        s.y - 10.0 * z,
        1.2 * z,
        wood_dark,
    );

    // Arm: cocked back while idle, snapping forward on the attack.
    let throw = if attacking {
        let t = (e.anim * 2.6).fract();
        if t < 0.15 {
            -0.85
        } else {
            -0.85 + ((t - 0.15) / 0.35).min(1.0) * 1.9
        }
    } else {
        -0.75 + (e.anim * 0.8).sin() * 0.05
    };
    let arm_len = 20.0 * z;
    let tip = pivot + vec2(throw.sin(), -throw.cos()) * arm_len;
    let back = pivot - vec2(throw.sin(), -throw.cos()) * 8.0 * z;
    draw_line(pivot.x, pivot.y, tip.x, tip.y, 2.4 * z, wood_lit);
    // Counterweight.
    draw_rectangle(
        back.x - 3.0 * z,
        back.y - 2.0 * z,
        6.0 * z,
        6.0 * z,
        wood_dark,
    );
    // Sling and stone.
    draw_line(
        tip.x,
        tip.y,
        tip.x - 4.0 * z,
        tip.y + 6.0 * z,
        0.8,
        Color::new(0.75, 0.72, 0.60, 0.9),
    );
    draw_circle(
        tip.x - 4.0 * z,
        tip.y + 6.0 * z,
        2.0 * z,
        Color::new(0.45, 0.44, 0.42, 1.0),
    );
    // Rope winch.
    draw_circle(s.x - 8.0 * z, s.y - 8.0 * z, 2.2 * z, wood_dark);
    draw_circle_lines(
        s.x - 8.0 * z,
        s.y - 8.0 * z,
        1.4 * z,
        0.8,
        Color::new(0.7, 0.68, 0.6, 1.0),
    );

    // Owner banner.
    draw_line(
        s.x + 11.0 * z,
        s.y - 6.0 * z,
        s.x + 11.0 * z,
        s.y - 20.0 * z,
        1.1,
        wood_dark,
    );
    fill_poly(
        &[
            vec2(s.x + 11.0 * z, s.y - 20.0 * z),
            vec2(s.x + 19.0 * z, s.y - 18.5 * z),
            vec2(s.x + 11.0 * z, s.y - 16.0 * z),
        ],
        col,
    );
    draw_hp_bar(e, s, z, selected, 32.0 * z);
}

fn draw_boat(g: &Game, cam: &IsoCamera, e: &Entity) {
    let s = cam.world_to_screen(e.pos);
    let z = cam.zoom;
    let owner = e.owner.unwrap_or(0);
    let col = player_color(owner);
    let selected = g.selected.contains(&e.id);
    let warship = matches!(e.kind, Kind::WarShip | Kind::Galleon);
    let galleon = e.kind == Kind::Galleon;
    let transport = e.kind.is_transport();
    let scale = if galleon {
        2.45
    } else if transport {
        1.45
    } else if warship {
        1.65
    } else {
        0.95
    };
    // Gentle bobbing on the waves.
    let bob = (e.anim * 2.2 + e.id as f32).sin() * 1.2 * z;
    let c = vec2(s.x, s.y + bob);

    // Wake rings on the water.
    let wake = (g.time * 1.4 + e.id as f32).fract();
    draw_ellipse_ring(
        vec2(s.x, s.y + 2.0 * z),
        (14.0 + wake * 8.0) * z * scale,
        (5.0 + wake * 3.0) * z,
        1.0,
        Color::new(0.85, 0.93, 0.97, 0.22 * (1.0 - wake)),
    );
    ground_deco(g, s, z, owner, selected, 15.0 * z * scale, 6.0 * z);

    // Hull.
    let hl = 14.0 * z * scale;
    let hh = 5.0 * z * scale;
    fill_poly(
        &[
            vec2(c.x - hl, c.y),
            vec2(c.x - hl * 0.55, c.y - hh),
            vec2(c.x + hl * 0.7, c.y - hh),
            vec2(c.x + hl, c.y + 1.0 * z),
            vec2(c.x + hl * 0.6, c.y + hh),
            vec2(c.x - hl * 0.6, c.y + hh),
        ],
        Color::new(0.42, 0.28, 0.16, 1.0),
    );
    // Deck.
    fill_poly(
        &[
            vec2(c.x - hl * 0.7, c.y - hh * 0.45),
            vec2(c.x + hl * 0.6, c.y - hh * 0.45),
            vec2(c.x + hl * 0.5, c.y + hh * 0.35),
            vec2(c.x - hl * 0.6, c.y + hh * 0.35),
        ],
        Color::new(0.60, 0.44, 0.26, 1.0),
    );
    // Stripe in the owner's colours.
    draw_line(
        c.x - hl * 0.75,
        c.y + hh * 0.8,
        c.x + hl * 0.7,
        c.y + hh * 0.8,
        2.0 * z,
        col,
    );

    // Mast and sail.
    let mast_h = if galleon {
        42.0
    } else if warship {
        30.0
    } else if transport {
        18.0
    } else {
        15.0
    };
    draw_line(
        c.x,
        c.y - hh * 0.3,
        c.x,
        c.y - mast_h * z,
        1.6 * z,
        Color::new(0.30, 0.22, 0.12, 1.0),
    );
    fill_poly(
        &[
            vec2(c.x + 1.0 * z, c.y - mast_h * z + 1.0 * z),
            vec2(c.x + 11.0 * z * scale, c.y - mast_h * z + 7.0 * z),
            vec2(c.x + 1.0 * z, c.y - 6.0 * z),
        ],
        Color::new(0.88, 0.84, 0.72, 1.0),
    );
    fill_poly(
        &[
            vec2(c.x + 2.0 * z, c.y - mast_h * z + 2.0 * z),
            vec2(c.x + 9.0 * z * scale, c.y - mast_h * z + 6.5 * z),
            vec2(c.x + 2.0 * z, c.y - 7.0 * z),
        ],
        shade(col, 1.05),
    );

    if warship {
        // A little archer platform and a shield at the prow.
        draw_rectangle(
            c.x - hl * 0.5,
            c.y - hh - 5.0 * z * scale,
            6.0 * z * scale,
            4.0 * z * scale,
            Color::new(0.50, 0.36, 0.20, 1.0),
        );
        let shield_r = 3.5 * z * scale;
        draw_circle(c.x + hl * 0.55, c.y - hh * 0.2, shield_r, shade(col, 0.9));
        draw_circle_lines(c.x + hl * 0.55, c.y - hh * 0.2, shield_r, 1.0, gold());
        // Oars.
        let oars = if galleon { 6 } else { 4 };
        let span = hl * 1.35;
        for k in 0..oars {
            let ox = c.x - span * 0.5
                + k as f32 * span / (oars as f32 - 1.0).max(1.0);
            draw_line(
                ox,
                c.y + hh * 0.4,
                ox - 3.0 * z * scale,
                c.y + hh * 1.6,
                1.0 * z,
                Color::new(0.35, 0.26, 0.15, 1.0),
            );
        }
        if galleon {
            // A second mast and a stern castle mark the flagship.
            let mast2_h = 26.0 * z * scale;
            draw_line(
                c.x - hl * 0.45,
                c.y - hh * 0.3,
                c.x - hl * 0.45,
                c.y - mast2_h,
                1.4 * z,
                Color::new(0.30, 0.22, 0.12, 1.0),
            );
            fill_poly(
                &[
                    vec2(c.x - hl * 0.45, c.y - mast2_h + 1.0 * z),
                    vec2(c.x - hl * 0.45 + 8.0 * z * scale, c.y - mast2_h + 6.0 * z),
                    vec2(c.x - hl * 0.45, c.y - hh * 1.4),
                ],
                shade(col, 1.1),
            );
            draw_rectangle(
                c.x + hl * 0.35,
                c.y - hh - 9.0 * z * scale,
                9.0 * z * scale,
                6.0 * z * scale,
                Color::new(0.55, 0.40, 0.22, 1.0),
            );
        }
    } else if transport {
        // Open cargo deck with a boarding ramp at the bow.
        draw_rectangle(
            c.x - hl * 0.4,
            c.y - hh * 0.2,
            hl * 0.8,
            hh * 0.7,
            Color::new(0.36, 0.24, 0.13, 1.0),
        );
        draw_line(
            c.x + hl * 0.85,
            c.y + hh * 0.5,
            c.x + hl * 1.25,
            c.y + hh * 1.2,
            2.0 * z,
            Color::new(0.55, 0.40, 0.22, 1.0),
        );
        // The soldiers stand on deck.
        for k in 0..e.passengers.len().min(6) {
            let px = c.x - 7.0 * z + k as f32 * 2.8 * z * scale;
            draw_circle(px, c.y - 1.5 * z, 1.4 * z, shade(col, 1.0));
            draw_circle(px, c.y - 3.0 * z, 0.9 * z, Color::new(0.86, 0.72, 0.55, 1.0));
        }
    } else {
        // Fishing net trailing behind the boat.
        draw_line(
            c.x - hl,
            c.y + hh * 0.3,
            c.x - hl - 7.0 * z,
            c.y + hh * 1.4,
            1.0 * z,
            Color::new(0.75, 0.72, 0.6, 0.8),
        );
        draw_line(
            c.x - hl,
            c.y - hh * 0.2,
            c.x - hl - 6.0 * z,
            c.y + hh * 1.2,
            1.0 * z,
            Color::new(0.75, 0.72, 0.6, 0.8),
        );
    }

    // Carrying indicator.
    if e.carry > 0 {
        if let Some(res) = e.carry_res {
            let p = vec2(c.x - 6.0 * z, c.y - hh - 4.0 * z);
            draw_circle(p.x, p.y, 3.2 * z, res.color());
            draw_circle_lines(p.x, p.y, 3.2 * z, 0.8, Color::new(0.0, 0.0, 0.0, 0.5));
        }
    }

    draw_hp_bar(e, s, z, selected, 34.0 * z * scale);
}

fn draw_hp_bar(e: &Entity, s: Vec2, z: f32, selected: bool, height: f32) {
    if !selected && e.hp >= e.max_hp {
        return;
    }
    let w = 22.0 * z;
    let bh = 4.0 * z;
    let y = s.y - height;
    let f = e.hp_frac().clamp(0.0, 1.0);
    // Frame and backing.
    draw_rectangle(
        s.x - w / 2.0 - 1.5,
        y - 1.5,
        w + 3.0,
        bh + 3.0,
        Color::new(0.0, 0.0, 0.0, 0.70),
    );
    draw_rectangle(
        s.x - w / 2.0 - 0.5,
        y - 0.5,
        w + 1.0,
        bh + 1.0,
        Color::new(0.14, 0.12, 0.09, 0.9),
    );
    let col = if f > 0.6 {
        Color::new(0.35, 0.82, 0.35, 1.0)
    } else if f > 0.3 {
        Color::new(0.95, 0.75, 0.25, 1.0)
    } else {
        Color::new(0.9, 0.25, 0.2, 1.0)
    };
    draw_rectangle(s.x - w / 2.0, y, w * f, bh, col);
    // Glossy top highlight.
    draw_rectangle(s.x - w / 2.0, y, w * f, bh * 0.4, shade(col, 1.28));
    // Quarter ticks.
    for k in 1..4 {
        let tx = s.x - w / 2.0 + w * k as f32 / 4.0;
        draw_line(tx, y, tx, y + bh, 1.0, Color::new(0.0, 0.0, 0.0, 0.28));
    }
    // Rounded caps.
    draw_circle(s.x - w / 2.0, y + bh / 2.0, bh / 2.0, col);
    draw_circle(s.x - w / 2.0 + w * f, y + bh / 2.0, bh / 2.0, col);
}

/// Rising smoke puffs for inhabited buildings.
fn draw_smoke(origin: Vec2, z: f32, time: f32, seed: f32) {
    for k in 0..3 {
        let p = (time * 0.22 + k as f32 / 3.0 + seed * 0.137).fract();
        let x = origin.x + (p * 5.0 + seed).sin() * 3.0 * z + p * 7.0 * z;
        let y = origin.y - p * 34.0 * z;
        let r = (2.0 + p * 6.0) * z;
        draw_circle(x, y, r, Color::new(0.80, 0.80, 0.78, 0.20 * (1.0 - p)));
        draw_circle(
            x - r * 0.3,
            y - r * 0.3,
            r * 0.55,
            Color::new(0.90, 0.90, 0.88, 0.12 * (1.0 - p)),
        );
    }
}

// ---------------------------------------------------------------------------
// Resources
// ---------------------------------------------------------------------------

fn draw_resource(g: &Game, cam: &IsoCamera, e: &Entity) {
    let s = cam.world_to_screen(e.pos);
    let z = cam.zoom;
    let selected = g.selected.contains(&e.id);
    ground_deco(g, s, z, e.owner.unwrap_or(0), selected, 12.0 * z, 5.0 * z);
    let frac = if e.kind.is_resource() {
        (e.amount as f32 / resource_amount(e.kind).max(1) as f32).clamp(0.25, 1.0)
    } else {
        1.0
    };
    match e.kind {
        Kind::Tree => {
            let h = 26.0 * z * (0.72 + 0.28 * frac);
            let th = hash2(e.id as i32, 77);
            let sway = (g.time * 1.1 + e.id as f32 * 0.9).sin() * 0.7 * z;
            let trunk = Color::new(0.34, 0.22, 0.12, 1.0);
            let trunk_lit = Color::new(0.48, 0.33, 0.19, 1.0);
            fill_poly(
                &[
                    vec2(s.x - 3.0 * z, s.y),
                    vec2(s.x + 3.0 * z, s.y),
                    vec2(s.x + 2.0 * z, s.y - h * 0.6),
                    vec2(s.x - 2.0 * z, s.y - h * 0.6),
                ],
                trunk,
            );
            draw_line(
                s.x - 1.6 * z,
                s.y,
                s.x - 1.2 * z,
                s.y - h * 0.55,
                1.0 * z,
                trunk_lit,
            );
            let cx = s.x + sway;
            let cy = s.y - h * 0.72;
            let leaf_dark = Color::new(0.10, 0.26, 0.11, 1.0);
            let leaf_mid = Color::new(0.16, 0.36, 0.15, 1.0);
            let leaf_lit = Color::new(0.29, 0.50, 0.22, 1.0);
            let jitter = |k: usize| ((th >> (k * 3)) % 7) as f32 * 0.6 * z - 2.0 * z;
            for (dx, dy, r, c) in [
                (-8.0, 2.0, 8.0, leaf_dark),
                (8.0, 2.5, 8.5, leaf_dark),
                (0.0, 4.5, 9.0, leaf_dark),
                (-6.0, -2.0, 8.0, leaf_mid),
                (6.0, -1.5, 8.0, leaf_mid),
                (0.0, -6.0, 9.5, leaf_mid),
                (-3.0, -8.5, 6.5, leaf_lit),
                (3.0, -8.0, 6.0, leaf_lit),
            ] {
                draw_circle(cx + dx * z + jitter(dx as usize), cy + dy * z, r * z, c);
            }
            for k in 0..5 {
                let a = k as f32 * 2.4 + th as f32 * 0.01;
                draw_circle(
                    cx + a.cos() * 6.0 * z,
                    cy + a.sin() * 5.0 * z - 2.0 * z,
                    0.9 * z,
                    Color::new(0.38, 0.60, 0.28, 0.8),
                );
            }
        }
        Kind::BerryBush => {
            let sway = (g.time * 1.4 + e.id as f32).sin() * 0.5 * z;
            let dark = Color::new(0.14, 0.30, 0.14, 1.0);
            let mid = Color::new(0.22, 0.42, 0.20, 1.0);
            let lit = Color::new(0.32, 0.52, 0.24, 1.0);
            draw_circle(s.x + sway, s.y - 7.0 * z, 10.0 * z, dark);
            draw_circle(s.x - 6.0 * z + sway, s.y - 4.0 * z, 7.0 * z, mid);
            draw_circle(s.x + 6.0 * z + sway, s.y - 4.0 * z, 7.0 * z, mid);
            draw_circle(s.x - 3.0 * z + sway, s.y - 9.0 * z, 5.0 * z, lit);
            draw_circle(s.x + 3.5 * z + sway, s.y - 8.0 * z, 4.0 * z, lit);
            for k in 0..7 {
                let a = k as f32 * 1.7 + e.id as f32;
                let p = vec2(
                    s.x + sway + a.cos() * 7.0 * z,
                    s.y - 7.0 * z + a.sin() * 5.0 * z,
                );
                draw_circle(p.x, p.y, 1.9 * z, Color::new(0.72, 0.13, 0.20, 1.0));
                draw_circle(
                    p.x - 0.5 * z,
                    p.y - 0.5 * z,
                    0.7 * z,
                    Color::new(0.95, 0.45, 0.45, 0.9),
                );
            }
        }
        Kind::GoldMine => {
            fill_poly(
                &[
                    vec2(s.x - 13.0 * z, s.y),
                    vec2(s.x - 8.0 * z, s.y - 13.0 * z),
                    vec2(s.x - 1.0 * z, s.y - 16.0 * z),
                    vec2(s.x + 7.0 * z, s.y - 11.0 * z),
                    vec2(s.x + 13.0 * z, s.y),
                ],
                Color::new(0.30, 0.29, 0.28, 1.0),
            );
            fill_poly(
                &[
                    vec2(s.x - 8.0 * z, s.y - 13.0 * z),
                    vec2(s.x - 1.0 * z, s.y - 16.0 * z),
                    vec2(s.x + 2.0 * z, s.y - 8.0 * z),
                    vec2(s.x - 5.0 * z, s.y - 7.0 * z),
                ],
                Color::new(0.45, 0.44, 0.42, 1.0),
            );
            fill_poly(
                &[
                    vec2(s.x + 7.0 * z, s.y - 11.0 * z),
                    vec2(s.x + 13.0 * z, s.y),
                    vec2(s.x + 5.0 * z, s.y),
                    vec2(s.x + 2.0 * z, s.y - 8.0 * z),
                ],
                Color::new(0.24, 0.23, 0.22, 1.0),
            );
            for k in 0..5 {
                let a = k as f32 * 1.4 + e.id as f32 * 0.7;
                let p = vec2(s.x + a.cos() * 5.0 * z, s.y - 7.0 * z + a.sin() * 3.0 * z);
                draw_circle(p.x, p.y, 2.0 * z, Color::new(0.95, 0.78, 0.20, 1.0));
                draw_circle(
                    p.x - 0.5 * z,
                    p.y - 0.5 * z,
                    0.8 * z,
                    Color::new(1.0, 0.95, 0.65, 1.0),
                );
            }
            let sp = (g.time * 2.0 + e.id as f32).fract();
            if sp < 0.35 {
                let a = 1.0 - sp / 0.35;
                let p = vec2(s.x + 3.0 * z, s.y - 10.0 * z);
                draw_line(
                    p.x - 3.0 * z * a,
                    p.y,
                    p.x + 3.0 * z * a,
                    p.y,
                    1.0,
                    Color::new(1.0, 0.95, 0.6, a),
                );
                draw_line(
                    p.x,
                    p.y - 3.0 * z * a,
                    p.x,
                    p.y + 3.0 * z * a,
                    1.0,
                    Color::new(1.0, 0.95, 0.6, a),
                );
            }
        }
        Kind::StoneMine => {
            fill_poly(
                &[
                    vec2(s.x - 12.0 * z, s.y),
                    vec2(s.x - 7.0 * z, s.y - 11.0 * z),
                    vec2(s.x, s.y - 14.0 * z),
                    vec2(s.x + 8.0 * z, s.y - 9.0 * z),
                    vec2(s.x + 12.0 * z, s.y),
                ],
                Color::new(0.40, 0.40, 0.39, 1.0),
            );
            fill_poly(
                &[
                    vec2(s.x - 7.0 * z, s.y - 11.0 * z),
                    vec2(s.x, s.y - 14.0 * z),
                    vec2(s.x + 3.0 * z, s.y - 6.0 * z),
                    vec2(s.x - 4.0 * z, s.y - 5.0 * z),
                ],
                Color::new(0.56, 0.56, 0.54, 1.0),
            );
            fill_poly(
                &[
                    vec2(s.x + 8.0 * z, s.y - 9.0 * z),
                    vec2(s.x + 12.0 * z, s.y),
                    vec2(s.x + 4.0 * z, s.y),
                    vec2(s.x + 3.0 * z, s.y - 6.0 * z),
                ],
                Color::new(0.30, 0.30, 0.29, 1.0),
            );
            draw_line(
                s.x - 5.0 * z,
                s.y - 10.0 * z,
                s.x + 1.0 * z,
                s.y - 12.5 * z,
                1.0 * z,
                Color::new(0.70, 0.70, 0.68, 0.9),
            );
        }
        Kind::Fish | Kind::Tuna => {
            let big = e.kind == Kind::Tuna;
            let body = if big {
                Color::new(0.28, 0.42, 0.62, 1.0)
            } else {
                Color::new(0.62, 0.78, 0.86, 1.0)
            };
            let scale = if big { 1.35 } else { 1.0 };
            // Ripple on the surface above the shoal.
            let rp = (g.time * 1.1 + e.id as f32).fract();
            draw_ellipse_ring(
                vec2(s.x, s.y - 2.0 * z),
                (7.0 + rp * 7.0) * z,
                (2.6 + rp * 2.4) * z,
                1.0,
                Color::new(0.85, 0.93, 0.97, 0.20 * (1.0 - rp)),
            );
            // A little school: three fish swimming around the shoal.
            for k in 0..3 {
                let ph = g.time * (1.4 + k as f32 * 0.3) + e.id as f32 + k as f32 * 2.1;
                let cx = s.x + ph.cos() * 7.0 * z;
                let cy = s.y - 4.0 * z + ph.sin() * 3.0 * z;
                let dir = if ph.sin() >= 0.0 { 1.0 } else { -1.0 };
                let l = 5.0 * z * scale;
                draw_ellipse_fill(
                    vec2(cx, cy),
                    l,
                    l * 0.45,
                    Color::new(body.r, body.g, body.b, 0.9),
                );
                fill_poly(
                    &[
                        vec2(cx - dir * l, cy),
                        vec2(cx - dir * l * 1.8, cy - l * 0.6),
                        vec2(cx - dir * l * 1.8, cy + l * 0.6),
                    ],
                    Color::new(body.r * 0.8, body.g * 0.8, body.b * 0.8, 0.9),
                );
                fill_poly(
                    &[
                        vec2(cx, cy - l * 0.3),
                        vec2(cx - dir * l * 0.8, cy - l * 0.9),
                        vec2(cx - dir * l * 0.2, cy - l * 0.2),
                    ],
                    Color::new(body.r * 0.9, body.g * 0.9, body.b * 0.9, 0.85),
                );
                draw_circle(
                    cx + dir * l * 0.55,
                    cy - l * 0.1,
                    0.7 * z,
                    Color::new(0.05, 0.05, 0.08, 0.9),
                );
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Buildings
// ---------------------------------------------------------------------------

fn footprint_corners(cam: &IsoCamera, e: &Entity) -> [Vec2; 4] {
    let min = e.footprint_min();
    let max = e.footprint_max();
    [
        cam.world_to_screen(vec2(min.x, min.y)),
        cam.world_to_screen(vec2(max.x, min.y)),
        cam.world_to_screen(vec2(max.x, max.y)),
        cam.world_to_screen(vec2(min.x, max.y)),
    ]
}

fn draw_farm(g: &Game, cam: &IsoCamera, e: &Entity) {
    let z = cam.zoom;
    let c = footprint_corners(cam, e);
    let center = (c[0] + c[1] + c[2] + c[3]) / 4.0;
    let selected = g.selected.contains(&e.id);

    // Tilled soil.
    fill_poly(&c, Color::new(0.36, 0.25, 0.15, 1.0));
    // Fence around the edge.
    for k in 0..4 {
        let a = c[k];
        let b = c[(k + 1) % 4];
        draw_line(
            a.x,
            a.y,
            b.x,
            b.y,
            1.6 * z,
            Color::new(0.50, 0.36, 0.20, 1.0),
        );
    }
    // Crop rows with little green shoots.
    let rows = 4;
    for r in 1..rows {
        let t = r as f32 / rows as f32;
        let a = c[3].lerp(c[2], t);
        let b = c[0].lerp(c[1], t);
        draw_line(
            a.x,
            a.y,
            b.x,
            b.y,
            2.5 * z,
            Color::new(0.28, 0.18, 0.10, 0.9),
        );
        for k in 1..5 {
            let p = a.lerp(b, k as f32 / 5.0);
            let sway = (g.time * 1.8 + k as f32 * 1.3 + r as f32).sin() * 0.8 * z;
            draw_circle(
                p.x,
                p.y - 2.0 * z,
                1.4 * z,
                Color::new(0.45, 0.62, 0.25, 1.0),
            );
            draw_line(
                p.x,
                p.y,
                p.x + sway,
                p.y - 4.0 * z,
                1.0 * z,
                Color::new(0.36, 0.55, 0.20, 0.95),
            );
        }
    }
    // Owner-coloured corner post.
    let post = c[2];
    draw_line(
        post.x,
        post.y,
        post.x,
        post.y - 10.0 * z,
        1.5 * z,
        Color::new(0.30, 0.22, 0.14, 1.0),
    );
    fill_poly(
        &[
            vec2(post.x, post.y - 10.0 * z),
            vec2(post.x + 9.0 * z, post.y - 8.0 * z),
            vec2(post.x, post.y - 5.0 * z),
        ],
        player_color(e.owner.unwrap_or(0)),
    );

    if selected {
        draw_ellipse_ring(center, 30.0 * z, 15.0 * z, 2.0, gold());
    }
    draw_hp_bar(e, center, z, selected, 30.0 * z);
}

fn draw_building(g: &Game, cam: &IsoCamera, e: &Entity) {
    if e.is_foundation() {
        draw_foundation(g, cam, e);
        return;
    }
    if e.kind == Kind::Dock {
        draw_dock(g, cam, e);
        return;
    }
    if matches!(e.kind, Kind::Wall | Kind::Gate) {
        draw_wall(g, cam, e);
        return;
    }
    if e.kind == Kind::Farm {
        draw_farm(g, cam, e);
        return;
    }
    let z = cam.zoom;
    let selected = g.selected.contains(&e.id);
    let owner = e.owner.unwrap_or(0);
    let ocol = player_color(owner);
    let c = footprint_corners(cam, e);
    let (wall_h, roof_h) = match e.kind {
        Kind::House => (20.0, 16.0),
        Kind::Barracks => (28.0, 20.0),
        Kind::ArcheryRange => (24.0, 16.0),
        Kind::Stable => (24.0, 18.0),
        Kind::SiegeWorkshop => (30.0, 18.0),
        Kind::TownCenter => (42.0, 26.0),
        Kind::Temple => (36.0, 24.0),
        Kind::WatchTower => (82.0, 16.0),
        _ => (20.0, 14.0),
    };
    let wall_h = wall_h * z;
    let roof_h = roof_h * z;

    // Contact shadow cast by the building.
    let shadow: Vec<Vec2> = c.iter().map(|p| *p + vec2(4.0 * z, 3.0 * z)).collect();
    fill_poly(&shadow, Color::new(0.0, 0.0, 0.0, 0.16));
    let long: Vec<Vec2> = c.iter().map(|p| *p + vec2(9.0 * z, 5.0 * z)).collect();
    fill_poly(&long, Color::new(0.0, 0.0, 0.05, 0.10));

    // Ground plinth. Watch towers sit on a slimmer base so they read as
    // tall and narrow rather than wide and bulky.
    fill_poly(&c, Color::new(0.30, 0.26, 0.20, 1.0));
    let inset = if e.kind == Kind::WatchTower {
        0.30
    } else {
        0.12
    };
    let center = (c[0] + c[1] + c[2] + c[3]) / 4.0;
    let inset_pts: Vec<Vec2> = c.iter().map(|p| *p + (center - *p) * inset).collect();
    fill_poly(&inset_pts, Color::new(0.42, 0.38, 0.30, 1.0));

    if selected {
        draw_ellipse_ring(center, 30.0 * z, 15.0 * z, 2.0, gold());
    }

    // Wall faces (front-left and front-right).
    let up = vec2(0.0, -wall_h);
    let left = inset_pts[3];
    let front = inset_pts[2];
    let right = inset_pts[1];
    let back = inset_pts[0];
    let wall_col = match e.kind {
        Kind::House => Color::new(0.78, 0.64, 0.44, 1.0),
        Kind::Barracks => Color::new(0.58, 0.48, 0.36, 1.0),
        Kind::ArcheryRange => Color::new(0.66, 0.56, 0.38, 1.0),
        Kind::Stable => Color::new(0.68, 0.50, 0.34, 1.0),
        Kind::SiegeWorkshop => Color::new(0.56, 0.54, 0.50, 1.0),
        Kind::TownCenter => Color::new(0.80, 0.74, 0.62, 1.0),
        Kind::Temple => Color::new(0.88, 0.84, 0.74, 1.0),
        Kind::WatchTower => Color::new(0.66, 0.62, 0.54, 1.0),
        _ => Color::new(0.55, 0.5, 0.42, 1.0),
    };
    // Faces are lit from the upper left and darken towards the ground.
    let mut walls = Mesh { vertices: Vec::new(), indices: Vec::new(), texture: None };
    for (a, b, k) in [(right, back, 0.62), (left, front, 0.80), (front, right, 1.0)] {
        let top_c = shade(wall_col, k * 1.06);
        let base_c = shade(wall_col, k * 0.66);
        push_quad(&mut walls, [(a, base_c), (b, base_c), (b + up, top_c), (a + up, top_c)]);
    }
    draw_mesh(&walls);
    // Masonry courses and corner edge highlight.
    let courses = (wall_h / (6.0 * z)) as i32;
    for (a, b, k) in [(left, front, 0.62), (front, right, 0.78)] {
        for i in 1..courses {
            let o = up * (i as f32 / courses as f32);
            draw_line(a.x + o.x, a.y + o.y, b.x + o.x, b.y + o.y, 0.8 * z.max(0.8), alpha(shade(wall_col, k), 0.55));
        }
    }
    draw_line(front.x, front.y, front.x, front.y - wall_h, 1.2 * z, shade(wall_col, 1.25));
    // Owner-coloured trim under the eaves.
    let trim = 3.0 * z;
    let tv = vec2(0.0, trim);
    fill_poly(&[left + up, front + up, front + up + tv, left + up + tv], shade(ocol, 0.75));
    fill_poly(&[front + up, right + up, right + up + tv, front + up + tv], ocol);

    // Door.
    let door_p = left.lerp(front, 0.55) + up * 0.05;
    draw_rectangle(
        door_p.x - 4.0 * z,
        door_p.y - 11.0 * z,
        8.0 * z,
        11.0 * z,
        Color::new(0.24, 0.16, 0.10, 1.0),
    );

    // Windows.
    let win = front.lerp(right, 0.5) + up * 0.55;
    draw_rectangle(
        win.x - 3.0 * z,
        win.y - 4.0 * z,
        6.0 * z,
        6.0 * z,
        Color::new(0.22, 0.18, 0.12, 1.0),
    );
    let flicker = 0.82 + 0.18 * ((g.time * 7.0 + e.id as f32 * 1.7).sin() * 0.5 + 0.5);
    draw_rectangle(
        win.x - 2.0 * z,
        win.y - 3.0 * z,
        4.0 * z,
        4.0 * z,
        Color::new(0.98, 0.82, 0.45, 0.55 * flicker),
    );
    draw_rectangle(
        win.x - 2.0 * z,
        win.y - 3.0 * z,
        4.0 * z,
        1.6 * z,
        Color::new(1.0, 0.93, 0.70, 0.80 * flicker),
    );

    // Roof: hip roof from the four wall tops to an apex.
    let top = up;
    let apex = center + up + vec2(0.0, -roof_h);
    let roof_col = match e.kind {
        Kind::House => Color::new(0.70, 0.34, 0.20, 1.0),
        Kind::Barracks => Color::new(0.56, 0.26, 0.18, 1.0),
        Kind::ArcheryRange => Color::new(0.24, 0.42, 0.28, 1.0),
        Kind::Stable => Color::new(0.58, 0.42, 0.20, 1.0),
        Kind::SiegeWorkshop => Color::new(0.32, 0.32, 0.36, 1.0),
        Kind::TownCenter => Color::new(0.30, 0.38, 0.52, 1.0),
        Kind::Temple => Color::new(0.66, 0.50, 0.22, 1.0),
        Kind::WatchTower => Color::new(0.34, 0.36, 0.46, 1.0),
        _ => Color::new(0.62, 0.34, 0.2, 1.0),
    };
    let edges = [(back, right), (right, front), (front, left), (left, back)];
    for (i, (a, b)) in edges.iter().enumerate() {
        let k = match i {
            0 => 0.75,
            1 => 1.1,
            2 => 0.95,
            _ => 0.62,
        };
        fill_poly(&[*a + top, *b + top, apex], shade(roof_col, k));
        // Rows of roof tiles.
        for r in 1..4 {
            let t = r as f32 / 4.0;
            let p0 = (*a + top).lerp(apex, t);
            let p1 = (*b + top).lerp(apex, t);
            draw_line(p0.x, p0.y, p1.x, p1.y, 0.9 * z.max(0.8), shade(roof_col, k * 0.72));
        }
        draw_line(apex.x, apex.y, a.x + top.x, a.y + top.y, 1.0 * z, shade(roof_col, k * 1.25));
    }

    // Ridge line.
    draw_line(
        apex.x,
        apex.y,
        apex.x,
        apex.y + roof_h * 0.2,
        1.0,
        shade(roof_col, 0.5),
    );

    // Owner banner.
    let pole_top = apex + vec2(0.0, -22.0 * z);
    draw_line(
        apex.x,
        apex.y,
        pole_top.x,
        pole_top.y,
        1.5 * z,
        Color::new(0.25, 0.2, 0.15, 1.0),
    );
    fill_poly(
        &[
            pole_top,
            pole_top + vec2(13.0 * z, 3.0 * z),
            pole_top + vec2(0.0, 8.0 * z),
        ],
        ocol,
    );

    // Town centre gets a second tower roof for grandeur.
    if e.kind == Kind::TownCenter {
        let tower_base = center + up * 0.65;
        let tw = 7.0 * z;
        draw_rectangle(
            tower_base.x - tw / 2.0,
            tower_base.y - 18.0 * z,
            tw,
            18.0 * z,
            shade(wall_col, 1.1),
        );
        fill_poly(
            &[
                tower_base + vec2(-tw, -18.0 * z),
                tower_base + vec2(tw, -18.0 * z),
                tower_base + vec2(0.0, -30.0 * z),
            ],
            shade(roof_col, 1.15),
        );
    }

    // Archery Range: painted target roundel on the front wall.
    if e.kind == Kind::ArcheryRange {
        let t = front.lerp(right, 0.48) + up * 0.50;
        draw_circle(t.x, t.y, 6.0 * z, Color::new(0.90, 0.86, 0.74, 1.0));
        draw_circle(t.x, t.y, 4.2 * z, Color::new(0.76, 0.24, 0.20, 1.0));
        draw_circle(t.x, t.y, 2.4 * z, Color::new(0.92, 0.88, 0.78, 1.0));
        draw_circle(t.x, t.y, 1.0 * z, Color::new(0.76, 0.24, 0.20, 1.0));
    }

    // Stable: hay bale and fenced doorway.
    if e.kind == Kind::Stable {
        let hay = left.lerp(front, 0.18) + up * 0.22;
        draw_rectangle(
            hay.x - 6.0 * z,
            hay.y - 5.0 * z,
            12.0 * z,
            6.0 * z,
            Color::new(0.78, 0.66, 0.28, 1.0),
        );
        draw_line(
            hay.x - 6.0 * z,
            hay.y - 2.0 * z,
            hay.x + 6.0 * z,
            hay.y - 2.0 * z,
            1.0 * z,
            Color::new(0.50, 0.40, 0.16, 1.0),
        );
    }

    // Siege Workshop: heavy timber wheel on the front face.
    if e.kind == Kind::SiegeWorkshop {
        let wheel = front.lerp(right, 0.30) + up * 0.45;
        let r = 5.0 * z;
        draw_circle_lines(wheel.x, wheel.y, r, 2.0 * z, Color::new(0.30, 0.22, 0.14, 1.0));
        for k in 0..4 {
            let a = k as f32 * std::f32::consts::FRAC_PI_4;
            draw_line(
                wheel.x - a.cos() * r,
                wheel.y - a.sin() * r,
                wheel.x + a.cos() * r,
                wheel.y + a.sin() * r,
                1.0 * z,
                Color::new(0.30, 0.22, 0.14, 1.0),
            );
        }
        draw_circle(wheel.x, wheel.y, 1.6 * z, Color::new(0.76, 0.68, 0.48, 1.0));
    }

    // Temple: a golden dome, a finial and columns along the front.
    if e.kind == Kind::Temple {
        for k in 0..3 {
            let p = left.lerp(front, 0.22 + k as f32 * 0.28);
            draw_rectangle(
                p.x - 1.6 * z,
                p.y - wall_h * 0.85,
                3.2 * z,
                wall_h * 0.85,
                Color::new(0.84, 0.80, 0.70, 1.0),
            );
        }
        let dome = center + up + vec2(0.0, -roof_h * 0.55);
        draw_circle(dome.x, dome.y, 9.0 * z, Color::new(0.85, 0.70, 0.25, 1.0));
        draw_circle_lines(
            dome.x,
            dome.y,
            9.0 * z,
            1.5,
            Color::new(0.55, 0.42, 0.14, 1.0),
        );
        // Finial.
        draw_line(
            dome.x,
            dome.y - 9.0 * z,
            dome.x,
            dome.y - 16.0 * z,
            1.5,
            Color::new(0.92, 0.82, 0.42, 1.0),
        );
        draw_line(
            dome.x - 3.0 * z,
            dome.y - 13.0 * z,
            dome.x + 3.0 * z,
            dome.y - 13.0 * z,
            1.5,
            Color::new(0.92, 0.82, 0.42, 1.0),
        );
    }

    if matches!(
        e.kind,
        Kind::House
            | Kind::Barracks
            | Kind::ArcheryRange
            | Kind::Stable
            | Kind::SiegeWorkshop
            | Kind::TownCenter
            | Kind::Temple
    ) {
        draw_smoke(apex + vec2(0.0, -6.0 * z), z, g.time, e.id as f32);
    }

    draw_hp_bar(e, center, z, selected, wall_h + roof_h + 14.0 * z);
}

fn draw_dock(g: &Game, cam: &IsoCamera, e: &Entity) {
    let z = cam.zoom;
    let c = footprint_corners(cam, e);
    let center = (c[0] + c[1] + c[2] + c[3]) / 4.0;
    let col = player_color(e.owner.unwrap_or(0));
    let selected = g.selected.contains(&e.id);

    // Ripples lapping at the pilings.
    let rp = (g.time * 0.9 + e.id as f32).fract();
    draw_ellipse_ring(
        center + vec2(0.0, 4.0 * z),
        (22.0 + rp * 10.0) * z,
        (8.0 + rp * 4.0) * z,
        1.0,
        Color::new(0.85, 0.93, 0.97, 0.22 * (1.0 - rp)),
    );
    // Pilings rising out of the water.
    for k in 0..4 {
        let p = c[k].lerp(center, 0.45);
        draw_line(
            p.x,
            p.y + 4.0 * z,
            p.x,
            p.y - 8.0 * z,
            2.5 * z,
            Color::new(0.30, 0.22, 0.13, 1.0),
        );
    }
    // Wooden deck.
    let inset = 0.10;
    let deck: Vec<Vec2> = c.iter().map(|p| *p + (center - *p) * inset).collect();
    fill_poly(&deck, Color::new(0.52, 0.38, 0.22, 1.0));
    fill_poly(
        &[
            deck[3],
            deck[2],
            deck[2] + vec2(0.0, -4.0 * z),
            deck[3] + vec2(0.0, -4.0 * z),
        ],
        Color::new(0.38, 0.27, 0.15, 1.0),
    );
    fill_poly(
        &[
            deck[0],
            deck[1],
            deck[1] + vec2(0.0, -2.0 * z),
            deck[0] + vec2(0.0, -2.0 * z),
        ],
        Color::new(0.64, 0.49, 0.30, 1.0),
    );
    // Planks.
    for k in 1..4 {
        let t = k as f32 / 4.0;
        let a = deck[0].lerp(deck[1], t);
        let b = deck[3].lerp(deck[2], t);
        draw_line(a.x, a.y, b.x, b.y, 1.0, Color::new(0.40, 0.29, 0.16, 0.8));
    }
    // A small crane and crates.
    draw_line(
        center.x,
        center.y,
        center.x,
        center.y - 18.0 * z,
        2.0 * z,
        Color::new(0.34, 0.24, 0.13, 1.0),
    );
    draw_line(
        center.x,
        center.y - 18.0 * z,
        center.x + 10.0 * z,
        center.y - 14.0 * z,
        1.5 * z,
        Color::new(0.34, 0.24, 0.13, 1.0),
    );
    draw_line(
        center.x + 10.0 * z,
        center.y - 14.0 * z,
        center.x + 10.0 * z,
        center.y - 8.0 * z,
        1.0 * z,
        Color::new(0.7, 0.68, 0.6, 0.8),
    );
    draw_rectangle(
        center.x - 12.0 * z,
        center.y - 5.0 * z,
        6.0 * z,
        5.0 * z,
        Color::new(0.46, 0.34, 0.20, 1.0),
    );
    draw_rectangle(
        center.x - 5.0 * z,
        center.y - 4.0 * z,
        5.0 * z,
        4.0 * z,
        Color::new(0.40, 0.30, 0.18, 1.0),
    );
    // Owner flag.
    draw_line(
        center.x,
        center.y - 18.0 * z,
        center.x,
        center.y - 27.0 * z,
        1.4 * z,
        Color::new(0.25, 0.2, 0.15, 1.0),
    );
    fill_poly(
        &[
            vec2(center.x, center.y - 27.0 * z),
            vec2(center.x + 10.0 * z, center.y - 24.5 * z),
            vec2(center.x, center.y - 22.0 * z),
        ],
        col,
    );

    if selected {
        draw_ellipse_ring(center, 30.0 * z, 15.0 * z, 2.0, gold());
    }
    draw_hp_bar(e, center, z, selected, 34.0 * z);
}

fn draw_wall(g: &Game, cam: &IsoCamera, e: &Entity) {
    let z = cam.zoom;
    let c = footprint_corners(cam, e);
    let center = (c[0] + c[1] + c[2] + c[3]) / 4.0;
    let col = player_color(e.owner.unwrap_or(0));
    let selected = g.selected.contains(&e.id);
    let stone = Color::new(0.56, 0.54, 0.50, 1.0);
    let h = 20.0 * z;
    let up = vec2(0.0, -h);

    // Ground plinth with a contact shadow.
    let shadow: Vec<Vec2> = c.iter().map(|p| *p + vec2(3.0 * z, 2.5 * z)).collect();
    fill_poly(&shadow, Color::new(0.0, 0.0, 0.0, 0.16));
    fill_poly(&c, Color::new(0.30, 0.26, 0.20, 1.0));

    // Faces and top.
    fill_poly(&[c[3], c[2], c[2] + up, c[3] + up], shade(stone, 0.78));
    fill_poly(&[c[2], c[1], c[1] + up, c[2] + up], shade(stone, 1.0));
    fill_poly(&[c[1], c[0], c[0] + up, c[1] + up], shade(stone, 0.7));
    fill_poly(
        &[c[0] + up, c[1] + up, c[2] + up, c[3] + up],
        shade(stone, 1.12),
    );

    // Stone joints.
    for k in 1..3 {
        let t = k as f32 / 3.0;
        let a = c[3].lerp(c[2], t);
        let b = c[2].lerp(c[1], t);
        draw_line(a.x, a.y, b.x, b.y, 1.0, shade(stone, 0.6));
        draw_line(
            a.x,
            a.y + up.y * 0.5,
            b.x,
            b.y + up.y * 0.5,
            1.0,
            shade(stone, 0.65),
        );
    }

    // Crenellations along the front edges.
    for k in 0..3 {
        let t = (k as f32 + 0.5) / 3.0;
        let p = c[3].lerp(c[2], t) + up;
        draw_rectangle(
            p.x - 2.0 * z,
            p.y - 4.0 * z,
            4.0 * z,
            4.0 * z,
            shade(stone, 0.85),
        );
        let q = c[2].lerp(c[1], t) + up;
        draw_rectangle(
            q.x - 2.0 * z,
            q.y - 4.0 * z,
            4.0 * z,
            4.0 * z,
            shade(stone, 1.05),
        );
    }

    // Owner stripe along the parapet.
    fill_poly(
        &[
            c[3] + up,
            c[2] + up,
            c[2] + up + vec2(0.0, -3.0 * z),
            c[3] + up + vec2(0.0, -3.0 * z),
        ],
        col,
    );

    if e.kind == Kind::Gate {
        // Arched doorway.
        let p = c[2];
        let w = (c[1] - c[2]).length() * 0.3;
        let ah = h * 0.7;
        let dark = Color::new(0.10, 0.08, 0.06, 1.0);
        draw_rectangle(p.x - w, p.y - ah, w * 2.0, ah, dark);
        draw_circle(p.x, p.y - ah, w, dark);
        draw_rectangle_lines(p.x - w, p.y - ah, w * 2.0, ah, 1.2, shade(stone, 0.75));
        draw_circle_lines(p.x, p.y - ah, w, 1.2, shade(stone, 0.75));
    }

    if selected {
        draw_ellipse_ring(center, 14.0 * z, 7.0 * z, 2.0, gold());
    }
    draw_hp_bar(e, center, z, selected, 28.0 * z);
}

fn draw_foundation(g: &Game, cam: &IsoCamera, e: &Entity) {
    let z = cam.zoom;
    let owner = e.owner.unwrap_or(0);
    let ocol = player_color(owner);
    let c = footprint_corners(cam, e);
    let prog = e.build_progress;
    fill_poly(&c, alpha(ocol, 0.28));
    for p in c {
        draw_line(p.x, p.y, p.x, p.y - 14.0 * z, 2.0 * z, alpha(ocol, 0.85));
    }
    // Scaffolding poles and cross-braces.
    let center = (c[0] + c[1] + c[2] + c[3]) / 4.0;
    let pole = Color::new(0.52, 0.40, 0.24, 0.95);
    for k in 0..4 {
        let a = c[k];
        let b = c[(k + 1) % 4];
        let top_a = a + vec2(0.0, -18.0 * z * prog.max(0.15));
        let top_b = b + vec2(0.0, -18.0 * z * prog.max(0.15));
        draw_line(a.x, a.y, top_a.x, top_a.y, 1.2 * z, pole);
        draw_line(b.x, b.y, top_b.x, top_b.y, 1.2 * z, pole);
        draw_line(a.x, a.y, b.x, b.y, 1.2 * z, pole);
        draw_line(top_a.x, top_a.y, top_b.x, top_b.y, 1.2 * z, pole);
        draw_line(a.x, a.y, top_b.x, top_b.y, 1.0 * z, alpha(pole, 0.7));
    }
    // Hammering dust.
    let ph = (g.time * 1.7 + e.id as f32).fract();
    draw_circle(
        center.x + (ph * 12.0).sin() * 6.0 * z,
        center.y - 6.0 * z,
        (1.5 + ph * 3.0) * z,
        Color::new(0.72, 0.64, 0.48, 0.25 * (1.0 - ph)),
    );
    // Partial walls.
    let up = vec2(0.0, -24.0 * z * prog);
    let center = (c[0] + c[1] + c[2] + c[3]) / 4.0;
    fill_poly(&[c[3], c[2], c[2] + up, c[3] + up], alpha(ocol, 0.45));
    fill_poly(&[c[2], c[1], c[1] + up, c[2] + up], alpha(ocol, 0.6));

    // Progress bar.
    let w = 34.0 * z;
    let y = center.y - 34.0 * z;
    draw_rectangle(
        center.x - w / 2.0,
        y,
        w,
        5.0 * z,
        Color::new(0.0, 0.0, 0.0, 0.6),
    );
    draw_rectangle(center.x - w / 2.0, y, w * prog, 5.0 * z, ocol);
}

// ---------------------------------------------------------------------------
// Projectiles, fog, placement, selection
// ---------------------------------------------------------------------------

fn draw_projectiles(g: &Game, cam: &IsoCamera) {
    for p in &g.projectiles {
        let s = cam.world_to_screen(p.pos);
        let z = cam.zoom;
        let end = if let Some(t) = g.entity(p.target) {
            cam.world_to_screen(t.pos)
        } else {
            s + vec2(0.0, -10.0)
        };
        let dir = (end - s).normalize_or_zero();
        let perp = vec2(-dir.y, dir.x);
        if p.fire {
            // Glowing ember with a short trail.
            draw_circle(s.x, s.y, 6.0 * z, Color::new(1.0, 0.55, 0.15, 0.18));
            draw_circle(s.x, s.y, 3.4 * z, Color::new(1.0, 0.72, 0.25, 0.85));
            draw_circle(s.x, s.y, 1.6 * z, Color::new(1.0, 0.97, 0.78, 1.0));
            for k in 0..3 {
                let t = (k as f32 + 1.0) / 4.0;
                let q = s - dir * t * 15.0 * z;
                draw_circle(
                    q.x,
                    q.y,
                    (2.8 - t * 2.0) * z,
                    Color::new(1.0, 0.45, 0.12, 0.5 * (1.0 - t)),
                );
            }
        } else {
            let tail = s - dir * 14.0 * z;
            // Shaft.
            draw_line(
                tail.x,
                tail.y,
                s.x,
                s.y,
                1.8 * z,
                Color::new(0.62, 0.46, 0.26, 1.0),
            );
            // Arrowhead.
            draw_triangle(
                s + dir * 4.0 * z,
                s + perp * 2.2 * z,
                s - perp * 2.2 * z,
                Color::new(0.86, 0.88, 0.91, 1.0),
            );
            // Fletching in the owner's colour.
            let f = tail + dir * 2.0 * z;
            let fc = player_color(p.owner);
            draw_line(
                f.x,
                f.y,
                f.x - dir.x * 3.0 * z + perp.x * 2.4 * z,
                f.y - dir.y * 3.0 * z + perp.y * 2.4 * z,
                1.2 * z,
                fc,
            );
            draw_line(
                f.x,
                f.y,
                f.x - dir.x * 3.0 * z - perp.x * 2.4 * z,
                f.y - dir.y * 3.0 * z - perp.y * 2.4 * z,
                1.2 * z,
                fc,
            );
        }
    }
}

fn draw_fog(g: &Game, cam: &IsoCamera) {
    let (x0, y0, x1, y1) = visible_tile_bounds(cam);
    let hw = TILE_W * 0.5 * cam.zoom;
    let hh = TILE_H * 0.5 * cam.zoom;
    let fog = |x: i32, y: i32| -> f32 {
        if g.tile_visible(x, y) {
            0.0
        } else if g.tile_explored(x, y) {
            0.48
        } else {
            1.0
        }
    };
    // Corner darkness averages the four tiles around it: soft, round edges.
    let corner = |cx: i32, cy: i32| -> Color {
        let a = (fog(cx - 1, cy - 1) + fog(cx, cy - 1) + fog(cx - 1, cy) + fog(cx, cy)) * 0.25;
        Color::new(0.02, 0.025, 0.05, a)
    };
    let mut mesh = Mesh { vertices: Vec::new(), indices: Vec::new(), texture: None };
    for y in y0..=y1 {
        for x in x0..=x1 {
            let (a, b, c4, d) = (corner(x, y), corner(x + 1, y), corner(x + 1, y + 1), corner(x, y + 1));
            if a.a + b.a + c4.a + d.a == 0.0 {
                continue;
            }
            let c = cam.world_to_screen(vec2(x as f32 + 0.5, y as f32 + 0.5));
            push_quad(
                &mut mesh,
                [
                    (vec2(c.x, c.y - hh), a),
                    (vec2(c.x + hw, c.y), b),
                    (vec2(c.x, c.y + hh), c4),
                    (vec2(c.x - hw, c.y), d),
                ],
            );
        }
    }
    draw_mesh(&mesh);
}

fn draw_placement(g: &Game, cam: &IsoCamera) {
    let Some(kind) = g.placement else { return };
    let tile = g.placement_tile();
    let (w, h) = stats(kind).foot;
    let ok = g.can_place(kind, tile);
    let min = vec2(tile.0 as f32, tile.1 as f32);
    let max = min + vec2(w as f32, h as f32);
    let c = [
        cam.world_to_screen(vec2(min.x, min.y)),
        cam.world_to_screen(vec2(max.x, min.y)),
        cam.world_to_screen(vec2(max.x, max.y)),
        cam.world_to_screen(vec2(min.x, max.y)),
    ];
    let pulse = 0.78 + 0.22 * (g.time * 4.0).sin();
    let col = if ok {
        Color::new(0.35, 0.9, 0.4, 0.30 * pulse)
    } else {
        Color::new(0.95, 0.3, 0.25, 0.35 * pulse)
    };
    let z0 = cam.zoom;
    let hw = TILE_W * 0.5 * z0;
    let hh = TILE_H * 0.5 * z0;
    for ty in 0..h as i32 {
        for tx in 0..w as i32 {
            let tc =
                cam.world_to_screen(vec2((tile.0 + tx) as f32 + 0.5, (tile.1 + ty) as f32 + 0.5));
            draw_diamond(tc, hw, hh, alpha(col, 0.10));
        }
    }
    fill_poly(&c, col);
    let center = (c[0] + c[1] + c[2] + c[3]) / 4.0;
    let z = cam.zoom;
    let up = vec2(0.0, -26.0 * z);
    fill_poly(&[c[3], c[2], c[2] + up, c[3] + up], alpha(col, 0.5));
    fill_poly(&[c[2], c[1], c[1] + up, c[2] + up], alpha(col, 0.7));
    fill_poly(
        &[c[0] + up, c[1] + up, center + up + vec2(0.0, -16.0 * z)],
        alpha(col, 0.5),
    );
    fill_poly(
        &[c[3] + up, c[0] + up, center + up + vec2(0.0, -16.0 * z)],
        alpha(col, 0.4),
    );
}

pub fn draw_wall_preview(g: &Game, cam: &IsoCamera, start: Vec2, cur: Vec2) {
    let tiles =
        crate::game::wall_tiles_between(cam.screen_to_world(start), cam.screen_to_world(cur));
    let hw = TILE_W * 0.5 * cam.zoom;
    let hh = TILE_H * 0.5 * cam.zoom;
    for t in tiles {
        let center = cam.world_to_screen(vec2(t.0 as f32 + 0.5, t.1 as f32 + 0.5));
        let col = if g.can_place(Kind::Wall, t) {
            Color::new(0.35, 0.9, 0.4, 0.35)
        } else {
            Color::new(0.95, 0.3, 0.25, 0.45)
        };
        draw_diamond(center, hw, hh, col);
    }
}

fn draw_selection_markers(g: &Game, cam: &IsoCamera) {
    let z = cam.zoom;
    for id in &g.selected {
        let Some(e) = g.entity(*id) else { continue };
        if matches!(e.task.kind, TaskKind::Move | TaskKind::AttackMove) {
            let s = cam.world_to_screen(e.task.dest);
            let wave = (g.time * 6.0 + e.id as f32).sin() * 0.35;
            draw_line(s.x, s.y, s.x, s.y - 14.0 * z, 2.0 * z, alpha(gold(), 0.8));
            fill_poly(
                &[
                    vec2(s.x, s.y - 14.0 * z),
                    vec2(s.x + (9.0 + wave * 4.0) * z, s.y - 11.0 * z),
                    vec2(s.x, s.y - 8.0 * z),
                ],
                alpha(gold(), 0.8),
            );
        }
        if e.kind.is_building() && e.rally != e.pos {
            let s = cam.world_to_screen(e.rally);
            let wave = (g.time * 6.0 + e.id as f32).sin() * 0.35;
            let col = player_color(e.owner.unwrap_or(0));
            draw_ellipse_ring(s, 6.0 * z, 3.0 * z, 1.0, alpha(gold(), 0.45));
            draw_line(s.x, s.y, s.x, s.y - 16.0 * z, 2.0 * z, alpha(col, 0.9));
            fill_poly(
                &[
                    vec2(s.x, s.y - 16.0 * z),
                    vec2(s.x + (10.0 + wave * 4.0) * z, s.y - 13.0 * z),
                    vec2(s.x, s.y - 10.0 * z),
                ],
                alpha(col, 0.9),
            );
        }
    }
}

pub fn draw_drag_box(start: Vec2, cur: Vec2) {
    let min = start.min(cur);
    let size = (cur - start).abs();
    if size.x < 4.0 && size.y < 4.0 {
        return;
    }
    draw_rectangle(
        min.x,
        min.y,
        size.x,
        size.y,
        Color::new(0.8, 0.9, 1.0, 0.10),
    );
    draw_rectangle_lines(
        min.x,
        min.y,
        size.x,
        size.y,
        1.5,
        Color::new(0.8, 0.9, 1.0, 0.8),
    );
}
