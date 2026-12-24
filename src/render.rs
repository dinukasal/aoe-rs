//! Isometric rendering. Everything is drawn procedurally with macroquad shapes.

use macroquad::prelude::*;

use crate::buildings::{building_height, building_model, chimney};
use crate::entity::*;
use crate::game::{CONVERT_TIME, Game};
use crate::ground::{draw_fog, draw_ground};
use crate::map::Terrain;
use crate::model::{Model, TILE, alpha, mix, push_quad, rgb, shade};
use crate::units::{unit_base, unit_height, unit_model};
use crate::util::{
    Camera as IsoCamera, TILE_H, TILE_W, draw_diamond, draw_ellipse_fill, draw_ellipse_ring, gold,
    hash2, player_color, visible_tile_bounds,
};

pub fn draw_game(g: &Game, cam: &IsoCamera) {
    clear_background(Color::new(0.02, 0.025, 0.05, 1.0));
    draw_ground(g, cam);
    draw_details(g, cam);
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

fn fill_poly(pts: &[Vec2], color: Color) {
    if pts.len() < 3 {
        return;
    }
    for i in 1..pts.len() - 1 {
        draw_triangle(pts[0], pts[i], pts[i + 1], color);
    }
}

/// Scatter of small details: grass tufts, flowers and pebbles.
fn draw_details(g: &Game, cam: &IsoCamera) {
    let (x0, y0, x1, y1) = visible_tile_bounds(cam);
    let z = cam.zoom;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let h = hash2(x * 7 + 3, y * 13 - 5);
            // Stay in the middle of the tile, clear of soft terrain borders.
            let u = 0.2 + 0.6 * (h % 1000) as f32 / 1000.0;
            let v = 0.2 + 0.6 * ((h >> 10) % 1000) as f32 / 1000.0;
            let p = cam.world_to_screen(vec2(x as f32 + u, y as f32 + v));
            if !on_screen(cam, p, 12.0 * z) || !g.tile_explored(x, y) {
                continue;
            }
            draw_tile_detail(g, x, y, p, z);
        }
    }
}

fn on_screen(cam: &IsoCamera, p: Vec2, margin: f32) -> bool {
    p.x > -margin && p.y > -margin && p.x < cam.viewport.x + margin && p.y < cam.viewport.y + margin
}

fn draw_tile_detail(g: &Game, x: i32, y: i32, p: Vec2, z: f32) {
    let h = hash2(x, y);
    let rock = |p: Vec2, r: f32| {
        draw_ellipse_fill(p + vec2(0.6, 0.4) * z, r * 1.25, r * 0.65, Color::new(0.0, 0.0, 0.0, 0.25));
        draw_ellipse_fill(p - vec2(0.0, r * 0.25), r, r * 0.62, rgb(0.44, 0.42, 0.38));
        draw_ellipse_fill(p - vec2(r * 0.22, r * 0.45), r * 0.6, r * 0.32, rgb(0.63, 0.61, 0.56));
    };
    match g.map.get(x, y) {
        Terrain::Grass => {
            if h % 5 == 0 {
                let sway = (g.time * 1.6 + x as f32 * 0.7 + y as f32).sin() * 1.1 * z;
                for k in -2i32..=2 {
                    let k = k as f32;
                    let len = (6.5 - k.abs() * 1.1 + (h >> 8) as f32 % 3.0) * z;
                    draw_triangle(
                        p + vec2(k * 1.3 - 0.7, 0.0) * z,
                        p + vec2(k * 1.3 + 0.7, 0.0) * z,
                        p + vec2(k * 2.3 * z + sway, -len),
                        if k < 0.0 { rgb(0.45, 0.60, 0.24) } else { rgb(0.24, 0.40, 0.14) },
                    );
                }
            }
            if h % 23 == 0 {
                let petal = match (h >> 6) % 4 {
                    0 => rgb(0.98, 0.86, 0.36),
                    1 => rgb(0.93, 0.50, 0.58),
                    2 => rgb(0.66, 0.60, 0.92),
                    _ => rgb(0.97, 0.97, 0.94),
                };
                for k in 0..4 {
                    let a = k as f32 * 1.9 + (h % 7) as f32;
                    let q = p + vec2(a.cos() * 5.0, a.sin() * 2.6) * z;
                    draw_line(q.x, q.y, q.x, q.y - 3.0 * z, 0.7 * z, rgb(0.24, 0.42, 0.16));
                    draw_circle(q.x, q.y - 3.4 * z, 1.3 * z, petal);
                    draw_circle(q.x, q.y - 3.4 * z, 0.5 * z, rgb(0.86, 0.60, 0.16));
                }
            }
            if h % 61 == 0 {
                rock(p, 3.6 * z);
                rock(p + vec2(4.4, 1.2) * z, 2.1 * z);
            }
        }
        Terrain::Dirt => {
            if h % 7 == 0 {
                rock(p, (1.6 + (h >> 5) as f32 % 3.0 * 0.7) * z);
            }
        }
        Terrain::Water => {}
    }
}

/// Soft vignette and a warm sunlight grade over the finished world.
fn draw_atmosphere(cam: &IsoCamera) {
    let vp = cam.viewport;
    draw_rectangle(0.0, 0.0, vp.x, vp.y, Color::new(1.0, 0.86, 0.55, 0.025));
    let d = vp.x.min(vp.y) * 0.22;
    let dark = Color::new(0.02, 0.01, 0.0, 0.30);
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

/// Soft shadow leaning away from the sun plus a pulsing selection ring in
/// the owner's colours. Shared by units and resources.
fn ground_deco(g: &Game, s: Vec2, z: f32, owner: u32, selected: bool, rx: f32, ry: f32) {
    soft_shadow(s + vec2(rx * 0.40, ry * 0.12), rx * 1.45, ry * 1.25, 0.34);
    soft_shadow(s, rx * 0.95, ry * 0.95, 0.38);
    if selected {
        let pulse = 0.5 + 0.5 * (g.time * 3.0).sin();
        draw_ellipse_fill(s, rx * 1.3, ry * 1.5, alpha(player_color(owner), 0.16));
        draw_ellipse_ring(s, rx * 1.4, ry * 1.65, 1.5, alpha(player_color(owner), 0.65));
        draw_ellipse_ring(
            s,
            rx * 1.25 + 1.5 * pulse * z,
            ry * 1.45 + 0.8 * pulse * z,
            2.0,
            alpha(gold(), 0.72 + 0.28 * pulse),
        );
    }
}

/// Elliptical shadow fading out towards its rim.
fn soft_shadow(c: Vec2, rx: f32, ry: f32, strength: f32) {
    let mut mesh = Mesh { vertices: Vec::new(), indices: Vec::new(), texture: None };
    let dark = Color::new(0.03, 0.03, 0.08, strength);
    let p = |k: i32| c + Vec2::from_angle(k as f32 * std::f32::consts::TAU / 16.0) * vec2(rx, ry);
    for k in (0..16).step_by(2) {
        push_quad(
            &mut mesh,
            [(c, dark), (p(k), alpha(dark, 0.0)), (p(k + 1), alpha(dark, 0.0)), (p(k + 2), alpha(dark, 0.0))],
        );
    }
    draw_mesh(&mesh);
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
        // Room for the tallest sprite standing below the screen edge.
        if !on_screen(cam, cam.world_to_screen(e.pos), 130.0 * cam.zoom) {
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
        if e.kind.is_resource() || e.kind == Kind::Relic {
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
        Kind::Blacksmith => 58.0,
        Kind::Market => 54.0,
        Kind::Wonder => 150.0,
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
    let s = cam.world_to_screen(e.pos);
    let z = cam.zoom;
    let owner = e.owner.unwrap_or(0);
    let selected = g.selected.contains(&e.id);
    let walking = e.path_i < e.path.len();
    let naval = e.kind.is_naval();
    let (rx, ry) = unit_base(e.kind);
    // Dust kicked up on land, foam at sea.
    if naval {
        draw_wake(g, s, z, e, walking, rx);
    } else if walking {
        for k in 0..3 {
            let t = (e.anim * 1.8 + k as f32 / 3.0).fract();
            let side = (k as f32 - 1.0) * rx * 0.35;
            draw_circle(
                s.x + side * z,
                s.y - t * 3.0 * z,
                (1.2 + rx * 0.22 * t) * z,
                Color::new(0.72, 0.64, 0.48, 0.24 * (1.0 - t)),
            );
        }
    }
    ground_deco(g, s, z, owner, selected, rx * z, ry * z);

    let bob = if naval { (e.anim * 1.8 + e.id as f32).sin() * 1.1 * z } else { 0.0 };
    unit_model(g, e, s + vec2(0.0, bob), z).draw_sorted(0.9);

    if e.kind == Kind::Villager && e.task.kind == TaskKind::Gather && !walking {
        if let Some(t) = e.task.target.and_then(|id| g.entity(id)) {
            if t.kind.is_fish() {
                draw_cast_net(s, cam.world_to_screen(t.pos), z, e.anim);
            }
        }
    }
    // Expanding ring while healing, or a golden halo while converting.
    if !walking && matches!(e.task.kind, TaskKind::Heal | TaskKind::Convert) {
        let t = (e.anim * 1.2).fract();
        let c = if e.task.kind == TaskKind::Heal { rgb(0.70, 1.0, 0.65) } else { rgb(1.0, 0.82, 0.30) };
        draw_ellipse_ring(s, (8.0 + t * 16.0) * z, (4.0 + t * 8.0) * z, 1.8 * z, alpha(c, 1.0 - t));
    }
    if e.kind == Kind::Preacher && g.carried_relic(e.id).is_some() {
        let mut m = Model::new(s + vec2(0.0, bob), z * 0.7, e.facing);
        relic(&mut m, vec3(-13.0, 0.0, 14.0));
        m.draw(0.7);
    }
    draw_hp_bar(e, s, z, selected, unit_height(e.kind) * z);
}

/// Foam around a hull, streaming out behind it while under way.
fn draw_wake(g: &Game, s: Vec2, z: f32, e: &Entity, walking: bool, len: f32) {
    let foam = Color::new(0.90, 0.97, 0.98, 1.0);
    let t = (g.time * 0.6 + e.id as f32 * 0.37).fract();
    draw_ellipse_ring(
        s,
        len * (0.9 + 0.3 * t) * z,
        len * (0.42 + 0.16 * t) * z,
        1.2 * z,
        alpha(foam, 0.35 * (1.0 - t)),
    );
    if !walking {
        return;
    }
    let m = Model::new(s, z, e.facing);
    for k in 0..7 {
        let t = (g.time * 0.8 + k as f32 / 7.0).fract();
        for side in [-1.0f32, 1.0] {
            let p = m.at(vec3(len * (0.8 - 2.4 * t), side * len * (0.12 + 0.42 * t), 0.0));
            let r = len * (0.07 + 0.09 * t) * z;
            draw_ellipse_fill(p, r * 1.5, r * 0.8, alpha(foam, 0.42 * (1.0 - t)));
        }
    }
}

/// A villager's net spread on the water at `fish`.
fn draw_cast_net(s: Vec2, fish: Vec2, z: f32, anim: f32) {
    let hand = s - vec2(0.0, 13.0 * z);
    let c = hand + (fish - hand).clamp_length_max(34.0 * z);
    let twine = Color::new(0.90, 0.86, 0.70, 0.9);
    draw_line(hand.x, hand.y, c.x, c.y, 1.0 * z, twine);
    let r = (8.0 + (anim * 2.0).sin()) * z;
    for k in 0..4 {
        let d = Vec2::from_angle(k as f32 * std::f32::consts::FRAC_PI_4) * vec2(r, r * 0.5);
        draw_line(c.x - d.x, c.y - d.y, c.x + d.x, c.y + d.y, 0.6 * z, alpha(twine, 0.7));
    }
    draw_ellipse_ring(c, r * 0.55, r * 0.28, 0.6 * z, alpha(twine, 0.7));
    draw_ellipse_ring(c, r, r * 0.5, 1.1 * z, twine);
    let t = (anim * 0.9).fract();
    draw_ellipse_ring(c, r * (1.0 + t), r * 0.5 * (1.0 + t), 1.0, Color::new(0.9, 0.97, 1.0, 0.6 * (1.0 - t)));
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
        Kind::Relic => {
            let glint = 0.5 + 0.5 * (g.time * 2.5).sin();
            draw_ellipse_fill(s, 20.0 * z, 10.0 * z, alpha(gold(), 0.10 + 0.12 * glint));
            let mut m = Model::new(s, z, 0.6);
            relic(&mut m, Vec3::ZERO);
            m.draw(0.8);
        }
        Kind::Tree => {
            let mut m = Model::new(s, z, (e.id % 63) as f32 * 0.1);
            tree(&mut m, e.id, frac, g.time);
            m.draw(0.7);
        }
        Kind::BerryBush => {
            let mut m = Model::new(s, z, (e.id % 63) as f32 * 0.1);
            let sway = (g.time * 1.4 + e.id as f32).sin() * 0.4;
            let leaf = rgb(0.26, 0.47, 0.20);
            for (x, y, h, r) in [(-6.0, 0.0, 5.0, 6.5), (6.0, -1.0, 5.0, 6.5), (0.0, -5.0, 6.0, 7.0), (0.5, 5.0, 5.0, 6.5), (0.0, 0.0, 9.5, 6.5)] {
                m.ball(vec3(x + sway, y, h), vec3(r, r, r * 0.9), leaf);
            }
            // Fewer berries are left as the bush is picked.
            for k in 0..(16.0 * frac) as i32 {
                let a = k as f32 * 2.4;
                let up = (k % 4) as f32;
                let r = 11.4 - up * 1.9;
                m.bias = 12.0;
                m.ball(vec3(a.cos() * r + sway, a.sin() * r, 4.5 + up * 3.4), vec3(1.7, 1.7, 1.7), rgb(0.86, 0.14, 0.24));
                m.bias = 0.0;
            }
            m.draw_sorted(0.7);
        }
        Kind::GoldMine | Kind::StoneMine => {
            let is_gold = e.kind == Kind::GoldMine;
            let mut m = Model::new(s, z, (e.id % 63) as f32 * 0.1);
            let c = if is_gold { rgb(0.50, 0.44, 0.38) } else { rgb(0.68, 0.68, 0.67) };
            let k = 0.6 + 0.4 * frac;
            for (i, (x, y, r, h)) in [(-7.0, -5.0, 8.5, 15.0), (6.0, -6.0, 8.0, 19.0), (0.0, 5.0, 9.0, 12.0), (-11.0, 5.0, 5.5, 7.0), (11.0, 4.0, 6.0, 9.0)]
                .into_iter()
                .enumerate()
            {
                boulder(&mut m, vec3(x, y, 0.0), r, h * k, e.id as i32 + i as i32, shade(c, 0.92 + 0.05 * (i % 4) as f32));
            }
            if is_gold {
                m.bias = 14.0;
                for k in 0..(14.0 * frac) as i32 {
                    let a = k as f32 * 2.4;
                    let up = (k % 4) as f32;
                    let r = 12.0 - up * 2.6;
                    m.ball(vec3(a.cos() * r, a.sin() * r, 3.0 + up * 4.0), vec3(2.3, 1.9, 1.9), rgb(1.0, 0.80, 0.22));
                }
            }
            m.draw_sorted(0.8);
            let t = (g.time * 0.7 + e.id as f32 * 0.37).fract();
            if is_gold && t < 0.3 {
                let r = (t / 0.3 * std::f32::consts::PI).sin() * 5.0 * z;
                let p = s + vec2((e.id % 9) as f32 - 4.0, -12.0) * z;
                for d in [vec2(r, 0.0), vec2(0.0, r)] {
                    draw_line(p.x - d.x, p.y - d.y, p.x + d.x, p.y + d.y, 1.2 * z, rgb(1.0, 0.97, 0.75));
                }
            }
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
/// Broadleaf or conifer, thinning out as it is felled.
/// A golden reliquary with a jewelled lid.
fn relic(m: &mut Model, o: Vec3) {
    let dark = shade(gold(), 0.7);
    m.block(o + vec3(-8.0, -5.5, 0.0), o + vec3(8.0, 5.5, 2.0), dark);
    m.block(o + vec3(-7.0, -4.5, 2.0), o + vec3(7.0, 4.5, 9.0), gold());
    m.block(o + vec3(-8.0, -5.5, 9.0), o + vec3(8.0, 5.5, 11.0), dark);
    m.tube(o + vec3(-6.5, 0.0, 11.0), o + vec3(6.5, 0.0, 11.0), 4.4, 4.4, gold());
    m.ball(o + vec3(0.0, 0.0, 17.0), vec3(2.2, 2.2, 2.2), rgb(0.85, 0.15, 0.25));
}

fn tree(m: &mut Model, id: u32, frac: f32, time: f32) {
    let h = hash2(id as i32, 77);
    let size = (0.88 + (h % 5) as f32 * 0.07) * (0.70 + 0.30 * frac);
    let sway = (time * 1.1 + id as f32 * 0.9).sin() * 0.8;
    let bark = rgb(0.42, 0.30, 0.20);
    let tone = 0.90 + ((h >> 4) % 5) as f32 * 0.05;
    let up = |z: f32| vec3(sway * z / 30.0, 0.0, z * size);
    if h % 5 < 2 {
        m.tube(Vec3::ZERO, up(12.0), 2.4 * size, 1.8 * size, bark);
        let c = shade(rgb(0.17, 0.38, 0.23), tone);
        for (z0, z1, r) in [(7.0, 23.0, 12.5), (15.0, 31.0, 10.5), (23.0, 39.0, 8.0), (31.0, 47.0, 5.2)] {
            m.tube(up(z0), up(z1), r * size, 0.3, shade(c, 0.80 + z0 * 0.013));
        }
    } else {
        m.tube(Vec3::ZERO, up(18.0), 3.0 * size, 2.0 * size, bark);
        let c = shade(mix(rgb(0.27, 0.46, 0.17), rgb(0.44, 0.52, 0.18), ((h >> 8) % 4) as f32 / 4.0), tone);
        // Lower and rear clumps first, crown last.
        let front = m.unturn(vec2(0.0, 1.0));
        let right = m.unturn(vec2(1.0, 0.0));
        for (r, f, z, s, k) in [
            (0.0, -7.0, 24.0, 10.0, 0.78),
            (-9.0, 0.0, 22.0, 9.0, 0.84),
            (9.0, 0.0, 23.0, 9.0, 0.80),
            (0.0, 7.0, 21.0, 10.0, 0.92),
            (-4.5, 2.0, 30.0, 8.5, 1.04),
            (4.5, 2.0, 31.0, 8.0, 1.0),
            (-0.5, 0.0, 36.0, 7.5, 1.14),
        ] {
            let o = (front * f + right * r) * size;
            m.ball(up(z) + o.extend(0.0), Vec3::splat(s * size) * vec3(1.0, 1.0, 0.88), shade(c, k));
        }
    }
}

/// Faceted rock standing on `o`.
fn boulder(m: &mut Model, o: Vec3, r: f32, h: f32, seed: i32, c: Color) {
    let j = |k: i32| 0.78 + (hash2(seed, k) % 100) as f32 * 0.0044;
    let ring = |r: f32, z: f32, s: i32| {
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, y): (f32, f32)| {
            let k = s + (x as i32) * 2 + y as i32;
            o + vec3(x * r * j(k), y * r * j(k + 9), z * j(k + 20))
        })
    };
    m.hexa(ring(r, 0.0, 0), ring(r * 0.92, h * 0.55, 30), shade(c, 0.9));
    m.bias += 3.0;
    m.hexa(ring(r * 0.92, h * 0.55, 30), ring(r * 0.45, h * 1.1, 60), c);
    m.bias -= 3.0;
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

fn draw_building(g: &Game, cam: &IsoCamera, e: &Entity) {
    let z = cam.zoom;
    let c = footprint_corners(cam, e);
    let center = cam.world_to_screen(e.pos);
    let selected = g.selected.contains(&e.id);
    let raised = e.build_progress.clamp(0.0, 1.0);
    let height = building_height(e.kind);

    // Shadow of the building sweeping away from the sun, lower right.
    if !matches!(e.kind, Kind::Farm | Kind::Dock) {
        let reach = vec2(0.50, 0.13) * height * raised * z;
        let k = if e.kind == Kind::WatchTower { 0.30 } else { 0.06 };
        let b = c.map(|p| p.lerp(center, k));
        let dark = Color::new(0.03, 0.03, 0.08, 0.30);
        fill_poly(&[b[3], b[0], b[0] + reach, b[1] + reach, b[2] + reach, b[2]], dark);
    }
    if selected {
        let pulse = 0.5 + 0.5 * (g.time * 3.0).sin();
        let ring = c.map(|p| center + (p - center) * (1.05 + 0.02 * pulse));
        for k in 0..4 {
            let (a, b) = (ring[k], ring[(k + 1) % 4]);
            draw_line(a.x, a.y, b.x, b.y, 2.4 * z, alpha(gold(), 0.75 + 0.25 * pulse));
        }
    }
    if e.is_foundation() {
        fill_poly(&c, Color::new(0.52, 0.42, 0.28, 0.9));
    }
    building_model(e, center, z, g.time).draw(0.8);
    if e.is_foundation() {
        draw_scaffold(g, e, center, z);
        return;
    }

    let model = Model::new(center, z, 0.0);
    if let Some(p) = chimney(e.kind) {
        draw_smoke(model.at(p), z, g.time, e.id as f32);
    }
    // Badly damaged buildings burn.
    let ruin = 1.0 - e.hp_frac();
    if ruin > 0.4 {
        let fires = if ruin > 0.7 { 4 } else { 2 };
        let half = stats(e.kind).foot.0 as f32 * TILE * 0.3;
        for k in 0..fires {
            let h = hash2(e.id as i32, k);
            let x = ((h % 100) as f32 / 50.0 - 1.0) * half;
            let y = ((h >> 8) % 100) as f32 / 100.0 * half;
            let p = model.at(vec3(x, y, height * (0.25 + 0.12 * k as f32)));
            draw_fire(p, z * (0.8 + ruin * 0.6), g.time + k as f32 * 0.7);
        }
    }
    draw_hp_bar(e, center, z, selected, (building_sprite_height(e.kind) + 4.0) * z);
}

/// Licking flames with a column of dark smoke.
fn draw_fire(p: Vec2, z: f32, time: f32) {
    for k in 0..4 {
        let t = (time * 0.35 + k as f32 / 4.0).fract();
        let q = p + vec2(t * 12.0 + (t * 6.0 + k as f32).sin() * 3.0, -10.0 - t * 44.0) * z;
        draw_circle(q.x, q.y, (3.0 + t * 8.0) * z, Color::new(0.13, 0.12, 0.12, 0.34 * (1.0 - t)));
    }
    draw_circle(p.x, p.y - 4.0 * z, 12.0 * z, Color::new(1.0, 0.45, 0.10, 0.14));
    for (w, h, c) in [(6.0, 17.0, rgb(0.93, 0.32, 0.08)), (4.2, 12.0, rgb(1.0, 0.62, 0.14)), (2.2, 7.0, rgb(1.0, 0.93, 0.55))] {
        for k in -1i32..=1 {
            let k = k as f32;
            let lick = 0.75 + 0.25 * (time * 11.0 + k * 2.1 + h).sin();
            let x = p.x + k * w * 0.8 * z;
            draw_triangle(
                vec2(x - w * 0.6 * z, p.y),
                vec2(x + w * 0.6 * z, p.y),
                vec2(x + (time * 7.0 + k).sin() * 2.0 * z, p.y - h * lick * (1.0 - 0.3 * k.abs()) * z),
                c,
            );
        }
    }
}

/// Poles, planks, hammering dust and a progress bar around a rising building.
fn draw_scaffold(g: &Game, e: &Entity, center: Vec2, z: f32) {
    let prog = e.build_progress.clamp(0.0, 1.0);
    let (w, h) = stats(e.kind).foot;
    let (hx, hy) = (w as f32 * TILE * 0.48, h as f32 * TILE * 0.48);
    let top = 6.0 + building_height(e.kind) * prog;
    let mut m = Model::new(center, z, 0.0);
    let (pole, plank) = (rgb(0.60, 0.44, 0.27), rgb(0.74, 0.58, 0.37));
    if e.kind != Kind::Farm {
        for (a, b) in [(vec2(-hx, hy), vec2(hx, hy)), (vec2(hx, -hy), vec2(hx, hy))] {
            let bays = w.max(1);
            for k in 0..=bays {
                let p = a.lerp(b, k as f32 / bays as f32);
                m.tube(p.extend(0.0), p.extend(top + 5.0), 1.1, 1.0, pole);
            }
            let mut lift = 14.0;
            while lift < top {
                m.tube(a.extend(lift), b.extend(lift), 1.4, 1.4, plank);
                lift += 18.0;
            }
            m.tube(a.extend(1.0), b.extend(top), 0.7, 0.7, pole);
        }
    }
    m.draw(0.6);
    let t = (g.time * 1.3 + e.id as f32).fract();
    draw_circle(
        center.x + (e.id as f32 + (g.time * 1.3).floor() * 2.4).sin() * hx * 0.7 * z,
        center.y - (4.0 + t * 8.0) * z,
        (2.0 + t * 6.0) * z,
        Color::new(0.80, 0.72, 0.56, 0.30 * (1.0 - t)),
    );
    let bw = 38.0 * z;
    let y = center.y - (top + 16.0) * z;
    draw_rectangle(center.x - bw / 2.0 - 1.5, y - 1.5, bw + 3.0, 5.0 * z + 3.0, Color::new(0.0, 0.0, 0.0, 0.7));
    draw_rectangle(center.x - bw / 2.0, y, bw * prog, 5.0 * z, player_color(e.owner.unwrap_or(0)));
    draw_rectangle(center.x - bw / 2.0, y, bw * prog, 1.8 * z, shade(player_color(e.owner.unwrap_or(0)), 1.35));
}


// ---------------------------------------------------------------------------
// Projectiles, fog, placement, selection
// ---------------------------------------------------------------------------

fn draw_projectiles(g: &Game, cam: &IsoCamera) {
    for p in &g.projectiles {
        let z = cam.zoom;
        let Some(target) = g.entity(p.target).map(|t| t.pos) else { continue };
        let ground = cam.world_to_screen(p.pos);
        // Shots fly in an arc between bow height and the target's chest.
        let (gone, left) = (p.from.distance(p.pos), p.pos.distance(target));
        let span = (gone + left).max(0.01);
        let peak = if p.stone { 26.0 } else { 9.0 } * span.min(9.0);
        let height = |t: f32| 14.0 + peak * t * (1.0 - t);
        let t = gone / span;
        let s = ground - vec2(0.0, height(t) * z);
        let step = (cam.world_to_screen(target) - cam.world_to_screen(p.from)) * 0.02;
        let dir = (step - vec2(0.0, (height(t + 0.02) - height(t)) * z)).normalize_or_zero();
        draw_ellipse_fill(ground, 4.0 * z, 2.0 * z, Color::new(0.0, 0.0, 0.0, 0.25));
        if p.stone {
            for k in 1..4 {
                let q = s - dir * k as f32 * 5.0 * z;
                draw_circle(q.x, q.y, (4.0 - k as f32 * 0.7) * z, Color::new(0.75, 0.70, 0.60, 0.16));
            }
            let mut m = Model::new(s, z, g.time * 9.0);
            boulder(&mut m, vec3(0.0, 0.0, -4.0), 4.2, 7.5, 3, rgb(0.60, 0.58, 0.55));
            m.draw(0.8);
            continue;
        }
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
