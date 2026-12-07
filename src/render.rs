//! Isometric rendering. Everything is drawn procedurally with macroquad shapes.

use macroquad::prelude::*;

use crate::entity::*;
use crate::game::Game;
use crate::map::Terrain;
use crate::util::{
    Camera as IsoCamera, TILE_H, TILE_W, draw_diamond, draw_ellipse_fill, draw_ellipse_ring, gold,
    hash2, player_color, visible_tile_bounds,
};

pub fn draw_game(g: &Game, cam: &IsoCamera) {
    clear_background(Color::new(0.04, 0.06, 0.04, 1.0));
    draw_terrain(g, cam);
    draw_entities(g, cam);
    draw_projectiles(g, cam);
    draw_fog(g, cam);
    draw_placement(g, cam);
    draw_selection_markers(g, cam);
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

fn fill_poly(pts: &[Vec2], color: Color) {
    if pts.len() < 3 {
        return;
    }
    for i in 1..pts.len() - 1 {
        draw_triangle(pts[0], pts[i], pts[i + 1], color);
    }
}

// ---------------------------------------------------------------------------
// Terrain
// ---------------------------------------------------------------------------

fn draw_terrain(g: &Game, cam: &IsoCamera) {
    let (x0, y0, x1, y1) = visible_tile_bounds(cam);
    let hw = TILE_W * 0.5 * cam.zoom;
    let hh = TILE_H * 0.5 * cam.zoom;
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
            let col = g.terrain_color(x, y, g.time);
            draw_diamond(c, hw, hh, col);

            let h = hash2(x, y);
            match g.map.get(x, y) {
                Terrain::Grass if h % 5 == 0 => {
                    let u = (h % 100) as f32 / 100.0;
                    let v = ((h >> 8) % 100) as f32 / 100.0;
                    let p = cam.world_to_screen(vec2(x as f32 + u, y as f32 + v));
                    let s = cam.zoom;
                    let tint = Color::new(0.24, 0.38, 0.20, 0.8);
                    draw_line(p.x, p.y, p.x - 2.0 * s, p.y - 4.0 * s, 1.2 * s, tint);
                    draw_line(p.x, p.y, p.x + 2.0 * s, p.y - 4.0 * s, 1.2 * s, tint);
                }
                Terrain::Water if h % 3 == 0 => {
                    let u = (h % 100) as f32 / 100.0;
                    let v = ((h >> 8) % 100) as f32 / 100.0;
                    let p = cam.world_to_screen(vec2(x as f32 + u, y as f32 + v));
                    let s = cam.zoom;
                    let shimmer = (g.time * 1.5 + h as f32 * 0.01).sin() * 0.5 + 0.5;
                    draw_line(
                        p.x - 6.0 * s,
                        p.y,
                        p.x + 6.0 * s,
                        p.y,
                        1.4 * s,
                        Color::new(0.65, 0.82, 0.95, 0.25 + 0.25 * shimmer),
                    );
                }
                _ => {}
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Entities
// ---------------------------------------------------------------------------

fn draw_entities(g: &Game, cam: &IsoCamera) {
    let mut list: Vec<(f32, usize)> = Vec::new();
    for (i, e) in g.entities.iter().enumerate() {
        if e.dead {
            continue;
        }
        if e.owner != Some(g.player) && !g.visible_at_pos(e.pos) {
            continue;
        }
        let mut depth = e.pos.x + e.pos.y;
        if e.kind.is_building() {
            let (w, h) = stats(e.kind).foot;
            depth += (w + h) as f32 * 0.5;
        }
        list.push((depth, i));
    }
    list.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap().then(a.1.cmp(&b.1)));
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

fn draw_unit(g: &Game, cam: &IsoCamera, e: &Entity) {
    if e.kind.is_naval() {
        draw_boat(g, cam, e);
        return;
    }
    if e.kind == Kind::Chariot {
        draw_chariot(g, cam, e);
        return;
    }
    if e.kind.is_cavalry() {
        draw_cavalry(g, cam, e);
        return;
    }
    let s = cam.world_to_screen(e.pos);
    let z = cam.zoom;
    let owner = e.owner.unwrap_or(0);
    let col = player_color(owner);
    let dark = shade(col, 0.45);
    let selected = g.selected.contains(&e.id);
    let walking = e.path_i < e.path.len();
    let bob = if walking {
        (e.anim * 11.0).sin().abs() * 2.0 * z
    } else {
        0.0
    };
    let base = vec2(s.x, s.y - bob);
    let skin = Color::new(0.85, 0.68, 0.52, 1.0);

    // Shadow.
    draw_ellipse_fill(
        vec2(s.x, s.y),
        12.0 * z,
        5.0 * z,
        Color::new(0.0, 0.0, 0.0, 0.25),
    );

    if selected {
        draw_ellipse_ring(vec2(s.x, s.y), 16.0 * z, 8.0 * z, 2.0, gold());
    }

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
        11.0 * z,
        2.0 * z,
        shade(col, 1.25),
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
            draw_circle(
                head.x,
                head.y - 1.0 * z,
                4.8 * z,
                shade(col, 1.18),
            );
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
            // Expanding heal ring while tending a wounded ally.
            if e.task.kind == TaskKind::Heal {
                let t = (e.anim * 1.6).fract();
                draw_circle_lines(
                    base.x,
                    base.y - 10.0 * z,
                    (7.0 + t * 11.0) * z,
                    1.5,
                    Color::new(1.0, 0.95, 0.60, 1.0 - t),
                );
            }
        }
        _ => {}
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
    draw_ellipse_fill(
        vec2(base.x, base.y - 11.0 * z),
        11.0 * z,
        5.0 * z,
        horse,
    );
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
    draw_rectangle(base.x - 4.0 * z, base.y - 17.0 * z, 8.0 * z, 3.0 * z, saddle);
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

    // Shadow and selection.
    draw_ellipse_fill(
        vec2(s.x, s.y),
        16.0 * z,
        6.0 * z,
        Color::new(0.0, 0.0, 0.0, 0.25),
    );
    if selected {
        draw_ellipse_ring(vec2(s.x, s.y), 20.0 * z, 9.0 * z, 2.0, gold());
    }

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
        draw_circle(base.x - 5.0 * z, base.y - 24.0 * z, 4.0 * z, shade(col, 0.8));
        draw_circle_lines(
            base.x - 5.0 * z,
            base.y - 24.0 * z,
            4.0 * z,
            1.0,
            gold(),
        );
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

    // Shadow and selection ring.
    draw_ellipse_fill(
        vec2(s.x, s.y),
        19.0 * z,
        6.5 * z,
        Color::new(0.0, 0.0, 0.0, 0.25),
    );
    if selected {
        draw_ellipse_ring(vec2(s.x, s.y), 23.0 * z, 10.0 * z, 2.0, gold());
    }

    // Cart body behind the horse.
    let cx = base.x - 9.0 * z;
    let cart_top = base.y - 20.0 * z;
    draw_rectangle(cx - 12.0 * z, cart_top, 24.0 * z, 13.0 * z, wood);
    draw_rectangle(cx - 12.0 * z, cart_top, 24.0 * z, 3.0 * z, shade(wood, 1.35));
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

fn draw_boat(g: &Game, cam: &IsoCamera, e: &Entity) {
    let s = cam.world_to_screen(e.pos);
    let z = cam.zoom;
    let owner = e.owner.unwrap_or(0);
    let col = player_color(owner);
    let selected = g.selected.contains(&e.id);
    let warship = e.kind == Kind::WarShip;
    let scale = if warship { 1.25 } else { 0.95 };
    // Gentle bobbing on the waves.
    let bob = (e.anim * 2.2 + e.id as f32).sin() * 1.2 * z;
    let c = vec2(s.x, s.y + bob);

    // Wake / shadow.
    draw_ellipse_fill(
        vec2(s.x, s.y + 3.0 * z),
        16.0 * z * scale,
        6.0 * z,
        Color::new(0.0, 0.0, 0.0, 0.22),
    );
    if selected {
        draw_ellipse_ring(vec2(s.x, s.y), 20.0 * z * scale, 9.0 * z, 2.0, gold());
    }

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
    let mast_h = if warship { 22.0 } else { 15.0 };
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
            c.y - hh - 5.0 * z,
            6.0 * z,
            4.0 * z,
            Color::new(0.50, 0.36, 0.20, 1.0),
        );
        draw_circle(c.x + hl * 0.55, c.y - hh * 0.2, 3.5 * z, shade(col, 0.9));
        draw_circle_lines(c.x + hl * 0.55, c.y - hh * 0.2, 3.5 * z, 1.0, gold());
        // Oars.
        for k in 0..3 {
            let ox = c.x - 6.0 * z + k as f32 * 6.0 * z;
            draw_line(
                ox,
                c.y + hh * 0.4,
                ox - 3.0 * z,
                c.y + hh * 1.6,
                1.0 * z,
                Color::new(0.35, 0.26, 0.15, 1.0),
            );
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

    draw_hp_bar(e, s, z, selected, 34.0 * z);
}

fn draw_hp_bar(e: &Entity, s: Vec2, z: f32, selected: bool, height: f32) {
    if !selected && e.hp >= e.max_hp {
        return;
    }
    let w = 22.0 * z;
    let y = s.y - height;
    let f = e.hp_frac();
    draw_rectangle(
        s.x - w / 2.0 - 1.0,
        y - 1.0,
        w + 2.0,
        4.0 * z + 2.0,
        Color::new(0.0, 0.0, 0.0, 0.65),
    );
    let col = if f > 0.6 {
        Color::new(0.35, 0.82, 0.35, 1.0)
    } else if f > 0.3 {
        Color::new(0.95, 0.75, 0.25, 1.0)
    } else {
        Color::new(0.9, 0.25, 0.2, 1.0)
    };
    draw_rectangle(s.x - w / 2.0, y, w * f, 4.0 * z, col);
}

// ---------------------------------------------------------------------------
// Resources
// ---------------------------------------------------------------------------

fn draw_resource(g: &Game, cam: &IsoCamera, e: &Entity) {
    let s = cam.world_to_screen(e.pos);
    let z = cam.zoom;
    let selected = g.selected.contains(&e.id);
    draw_ellipse_fill(
        vec2(s.x, s.y),
        12.0 * z,
        5.0 * z,
        Color::new(0.0, 0.0, 0.0, 0.22),
    );
    if selected {
        draw_ellipse_ring(vec2(s.x, s.y), 16.0 * z, 8.0 * z, 2.0, gold());
    }
    let frac = if e.kind.is_resource() {
        (e.amount as f32 / resource_amount(e.kind).max(1) as f32).clamp(0.25, 1.0)
    } else {
        1.0
    };
    match e.kind {
        Kind::Tree => {
            let h = 26.0 * z * (0.7 + 0.3 * frac);
            draw_rectangle(
                s.x - 2.5 * z,
                s.y - h * 0.55,
                5.0 * z,
                h * 0.55,
                Color::new(0.36, 0.24, 0.14, 1.0),
            );
            draw_circle(
                s.x,
                s.y - h * 0.75,
                12.0 * z,
                Color::new(0.16, 0.34, 0.16, 1.0),
            );
            draw_circle(
                s.x - 7.0 * z,
                s.y - h * 0.55,
                8.0 * z,
                Color::new(0.20, 0.40, 0.18, 1.0),
            );
            draw_circle(
                s.x + 7.0 * z,
                s.y - h * 0.58,
                8.0 * z,
                Color::new(0.19, 0.38, 0.17, 1.0),
            );
            draw_circle(
                s.x + 2.0 * z,
                s.y - h * 0.88,
                8.0 * z,
                Color::new(0.26, 0.47, 0.22, 1.0),
            );
            draw_circle(
                s.x - 3.0 * z,
                s.y - h * 0.78,
                6.0 * z,
                Color::new(0.24, 0.45, 0.20, 1.0),
            );
        }
        Kind::BerryBush => {
            draw_circle(
                s.x,
                s.y - 7.0 * z,
                10.0 * z,
                Color::new(0.22, 0.40, 0.20, 1.0),
            );
            draw_circle(
                s.x - 6.0 * z,
                s.y - 4.0 * z,
                7.0 * z,
                Color::new(0.25, 0.44, 0.22, 1.0),
            );
            draw_circle(
                s.x + 6.0 * z,
                s.y - 4.0 * z,
                7.0 * z,
                Color::new(0.20, 0.38, 0.18, 1.0),
            );
            for k in 0..6 {
                let a = k as f32 * 1.7 + e.id as f32;
                let p = vec2(s.x + a.cos() * 7.0 * z, s.y - 7.0 * z + a.sin() * 5.0 * z);
                draw_circle(p.x, p.y, 1.8 * z, Color::new(0.75, 0.15, 0.22, 1.0));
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
                Color::new(0.34, 0.33, 0.32, 1.0),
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
            for k in 0..5 {
                let a = k as f32 * 1.4 + e.id as f32 * 0.7;
                draw_circle(
                    s.x + a.cos() * 5.0 * z,
                    s.y - 7.0 * z + a.sin() * 3.0 * z,
                    2.0 * z,
                    Color::new(0.95, 0.78, 0.20, 1.0),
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
                Color::new(0.42, 0.42, 0.40, 1.0),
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
        }
        Kind::Fish | Kind::Tuna => {
            let big = e.kind == Kind::Tuna;
            let body = if big {
                Color::new(0.28, 0.42, 0.62, 1.0)
            } else {
                Color::new(0.62, 0.78, 0.86, 1.0)
            };
            let scale = if big { 1.35 } else { 1.0 };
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
        draw_line(a.x, a.y, b.x, b.y, 1.6 * z, Color::new(0.50, 0.36, 0.20, 1.0));
    }
    // Crop rows with little green shoots.
    let rows = 4;
    for r in 1..rows {
        let t = r as f32 / rows as f32;
        let a = c[3].lerp(c[2], t);
        let b = c[0].lerp(c[1], t);
        draw_line(a.x, a.y, b.x, b.y, 2.5 * z, Color::new(0.28, 0.18, 0.10, 0.9));
        for k in 1..5 {
            let p = a.lerp(b, k as f32 / 5.0);
            draw_circle(p.x, p.y - 2.0 * z, 1.4 * z, Color::new(0.45, 0.62, 0.25, 1.0));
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
        Kind::TownCenter => (42.0, 26.0),
        Kind::Temple => (36.0, 24.0),
        Kind::WatchTower => (82.0, 16.0),
        _ => (20.0, 14.0),
    };
    let wall_h = wall_h * z;
    let roof_h = roof_h * z;

    // Ground plinth. Watch towers sit on a slimmer base so they read as
    // tall and narrow rather than wide and bulky.
    fill_poly(&c, Color::new(0.30, 0.26, 0.20, 1.0));
    let inset = if e.kind == Kind::WatchTower { 0.30 } else { 0.12 };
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
        Kind::House => Color::new(0.62, 0.52, 0.38, 1.0),
        Kind::Barracks => Color::new(0.48, 0.42, 0.34, 1.0),
        Kind::TownCenter => Color::new(0.62, 0.60, 0.54, 1.0),
        Kind::Temple => Color::new(0.68, 0.64, 0.56, 1.0),
        Kind::WatchTower => Color::new(0.58, 0.56, 0.50, 1.0),
        _ => Color::new(0.55, 0.5, 0.42, 1.0),
    };
    fill_poly(&[left, front, front + up, left + up], shade(wall_col, 0.78));
    fill_poly(
        &[front, right, right + up, front + up],
        shade(wall_col, 1.0),
    );
    fill_poly(&[right, back, back + up, right + up], shade(wall_col, 0.7));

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
    draw_rectangle(
        win.x - 2.0 * z,
        win.y - 3.0 * z,
        4.0 * z,
        4.0 * z,
        Color::new(0.95, 0.80, 0.45, 0.7),
    );

    // Roof: hip roof from the four wall tops to an apex.
    let top = up;
    let apex = center + up + vec2(0.0, -roof_h);
    let roof_col = match e.kind {
        Kind::House => Color::new(0.52, 0.30, 0.20, 1.0),
        Kind::Barracks => Color::new(0.42, 0.24, 0.18, 1.0),
        Kind::TownCenter => Color::new(0.36, 0.34, 0.42, 1.0),
        Kind::Temple => Color::new(0.52, 0.42, 0.22, 1.0),
        Kind::WatchTower => Color::new(0.30, 0.30, 0.36, 1.0),
        _ => Color::new(0.5, 0.3, 0.2, 1.0),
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

    draw_hp_bar(e, center, z, selected, wall_h + roof_h + 14.0 * z);
}

fn draw_dock(g: &Game, cam: &IsoCamera, e: &Entity) {
    let z = cam.zoom;
    let c = footprint_corners(cam, e);
    let center = (c[0] + c[1] + c[2] + c[3]) / 4.0;
    let col = player_color(e.owner.unwrap_or(0));
    let selected = g.selected.contains(&e.id);

    // Pilings rising out of the water.
    for k in 0..4 {
        let p = c[k].lerp(center, 0.45);
        draw_line(p.x, p.y + 4.0 * z, p.x, p.y - 8.0 * z, 2.5 * z, Color::new(0.30, 0.22, 0.13, 1.0));
    }
    // Wooden deck.
    let inset = 0.10;
    let deck: Vec<Vec2> = c.iter().map(|p| *p + (center - *p) * inset).collect();
    fill_poly(&deck, Color::new(0.52, 0.38, 0.22, 1.0));
    fill_poly(
        &[deck[3], deck[2], deck[2] + vec2(0.0, -4.0 * z), deck[3] + vec2(0.0, -4.0 * z)],
        Color::new(0.38, 0.27, 0.15, 1.0),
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

    // Ground plinth.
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

fn draw_foundation(_g: &Game, cam: &IsoCamera, e: &Entity) {
    let z = cam.zoom;
    let owner = e.owner.unwrap_or(0);
    let ocol = player_color(owner);
    let c = footprint_corners(cam, e);
    let prog = e.build_progress;
    fill_poly(&c, alpha(ocol, 0.28));
    for p in c {
        draw_line(p.x, p.y, p.x, p.y - 14.0 * z, 2.0 * z, alpha(ocol, 0.85));
    }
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
        let col = player_color(p.owner);
        let end = if let Some(t) = g.entity(p.target) {
            cam.world_to_screen(t.pos)
        } else {
            s + vec2(0.0, -10.0)
        };
        let dir = (end - s).normalize_or_zero();
        let tail = s - dir * 12.0 * z;
        if p.fire {
            draw_line(tail.x, tail.y, s.x, s.y, 3.0 * z, Color::new(0.95, 0.45, 0.12, 0.9));
            draw_circle(s.x, s.y, 3.5 * z, Color::new(1.0, 0.75, 0.25, 0.95));
            draw_circle(s.x, s.y, 1.8 * z, Color::new(1.0, 0.95, 0.7, 1.0));
        } else {
            draw_line(tail.x, tail.y, s.x, s.y, 2.0 * z, shade(col, 1.2));
            draw_line(
                s.x,
                s.y,
                s.x + dir.x * 4.0 * z,
                s.y + dir.y * 4.0 * z,
                3.0 * z,
                gold(),
            );
        }
    }
}

fn draw_fog(g: &Game, cam: &IsoCamera) {
    let (x0, y0, x1, y1) = visible_tile_bounds(cam);
    let hw = TILE_W * 0.5 * cam.zoom;
    let hh = TILE_H * 0.5 * cam.zoom;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let explored = g.tile_explored(x, y);
            let visible = g.tile_visible(x, y);
            if visible {
                continue;
            }
            let c = cam.world_to_screen(vec2(x as f32 + 0.5, y as f32 + 0.5));
            if explored {
                draw_diamond(c, hw + 0.5, hh + 0.5, Color::new(0.02, 0.03, 0.05, 0.48));
            } else {
                draw_diamond(c, hw + 0.5, hh + 0.5, Color::new(0.01, 0.01, 0.02, 1.0));
            }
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
    let col = if ok {
        Color::new(0.35, 0.9, 0.4, 0.35)
    } else {
        Color::new(0.95, 0.3, 0.25, 0.4)
    };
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
    // Destination flags for selected units.
    for id in &g.selected {
        if let Some(e) = g.entity(*id) {
            if matches!(e.task.kind, TaskKind::Move | TaskKind::AttackMove) {
                let s = cam.world_to_screen(e.task.dest);
                let z = cam.zoom;
                draw_line(s.x, s.y, s.x, s.y - 14.0 * z, 2.0 * z, alpha(gold(), 0.8));
                draw_triangle(
                    vec2(s.x, s.y - 14.0 * z),
                    vec2(s.x + 9.0 * z, s.y - 11.0 * z),
                    vec2(s.x, s.y - 8.0 * z),
                    alpha(gold(), 0.8),
                );
            }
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
