//! Procedural 3D models for people, horses, siege engines and ships.

use macroquad::prelude::*;

use crate::entity::*;
use crate::game::Game;
use crate::model::{Model, mix, rgb, shade};
use crate::util::{gold, hash2, player_color};

const WOOD: Color = Color::new(0.52, 0.36, 0.21, 1.0);
const WOOD_DARK: Color = Color::new(0.33, 0.22, 0.13, 1.0);
const WOOD_LIT: Color = Color::new(0.68, 0.51, 0.31, 1.0);
const STEEL: Color = Color::new(0.74, 0.77, 0.82, 1.0);
const IRON: Color = Color::new(0.42, 0.44, 0.48, 1.0);
const LEATHER: Color = Color::new(0.38, 0.25, 0.15, 1.0);
const LINEN: Color = Color::new(0.86, 0.80, 0.66, 1.0);
const ROPE: Color = Color::new(0.74, 0.66, 0.48, 1.0);

/// Builds the model of any unit. The caller adds shadow, bars and markers.
pub fn unit_model(g: &Game, e: &Entity, origin: Vec2, zoom: f32) -> Model {
    let mut m = Model::new(origin, zoom, e.facing);
    // Brief flash on each hit; the timer restarts at 5 seconds.
    let hurt = ((e.attacked_timer - 4.75) * 4.0).clamp(0.0, 1.0);
    m.tint = Color::new(1.0, 0.30, 0.20, hurt * 0.45);
    let team = player_color(e.owner.unwrap_or(0));
    match e.kind {
        Kind::Knight | Kind::HorseArcher | Kind::Mangudai => cavalry(&mut m, e, team),
        Kind::Chariot => carriage(&mut m, g, e, team),
        Kind::BatteringRam => ram(&mut m, g, e, team),
        Kind::Catapult => catapult(&mut m, g, e, team),
        k if k.is_naval() => ship(&mut m, g, e, team),
        _ => foot(&mut m, g, e, team),
    }
    m
}

/// Height of the health bar above the unit's feet.
pub fn unit_height(kind: Kind) -> f32 {
    match kind {
        Kind::Knight | Kind::HorseArcher | Kind::Mangudai => 42.0,
        Kind::Chariot => 44.0,
        Kind::BatteringRam => 38.0,
        Kind::Catapult => 40.0,
        Kind::FishingBoat => 34.0,
        Kind::TransportShip => 46.0,
        Kind::WarShip => 58.0,
        Kind::Galleon => 88.0,
        _ => 32.0,
    }
}

/// Radii of the patch of ground a unit covers on screen.
pub fn unit_base(kind: Kind) -> (f32, f32) {
    match kind {
        Kind::Knight | Kind::HorseArcher | Kind::Mangudai => (17.0, 8.0),
        Kind::Chariot => (26.0, 12.0),
        Kind::BatteringRam | Kind::Catapult => (22.0, 11.0),
        Kind::FishingBoat => (18.0, 8.5),
        Kind::TransportShip => (30.0, 13.0),
        Kind::WarShip => (32.0, 13.0),
        Kind::Galleon => (45.0, 18.0),
        _ => (10.0, 5.0),
    }
}

fn walking(e: &Entity) -> bool {
    e.path_i < e.path.len()
}

/// Standing still and fighting.
fn fighting(e: &Entity) -> bool {
    !walking(e) && e.task.kind == TaskKind::Attack
}

/// Attack cycle: 1 right after a blow lands, falling to 0 when ready again.
fn recovery(e: &Entity) -> f32 {
    (e.cooldown / stats(e.kind).interval).clamp(0.0, 1.0)
}

/// Blends rest -> raised -> struck poses through the attack cycle.
fn strike(e: &Entity, rest: f32, raised: f32, struck: f32) -> f32 {
    if !fighting(e) {
        return rest;
    }
    let k = recovery(e);
    if k > 0.55 {
        rest + (struck - rest) * (k - 0.55) / 0.45
    } else {
        raised + (rest - raised) * k / 0.55
    }
}

// ---------------------------------------------------------------------------
// People
// ---------------------------------------------------------------------------

struct Look {
    skin: Color,
    hair: Color,
    shirt: Color,
    legs: Color,
}

fn look(id: u32, shirt: Color) -> Look {
    let h = hash2(id as i32, 911);
    let skins = [rgb(0.90, 0.71, 0.56), rgb(0.80, 0.59, 0.42), rgb(0.62, 0.43, 0.30), rgb(0.94, 0.77, 0.63)];
    let hairs = [rgb(0.26, 0.17, 0.10), rgb(0.12, 0.10, 0.09), rgb(0.58, 0.40, 0.20), rgb(0.45, 0.22, 0.12)];
    let legs = [rgb(0.36, 0.28, 0.20), rgb(0.42, 0.38, 0.30), rgb(0.28, 0.26, 0.26)];
    Look {
        skin: skins[(h % 4) as usize],
        hair: hairs[((h >> 4) % 4) as usize],
        legs: legs[((h >> 8) % 3) as usize],
        shirt,
    }
}

/// A person standing at `o`. Hands are relative to `o`; `stride` swings the legs.
fn person(m: &mut Model, o: Vec3, l: &Look, stride: f32, seated: bool, right: Vec3, left: Vec3) {
    for side in [-1.0f32, 1.0] {
        let hip = o + vec3(0.0, side * 1.9, 9.0);
        let (knee, foot) = if seated {
            (o + vec3(3.5, side * 5.2, 6.5), o + vec3(1.5, side * 5.6, 0.5))
        } else {
            let s = stride * side;
            (
                o + vec3(s * 0.55 + 0.6, side * 2.0, 4.8),
                o + vec3(s, side * 2.1, (s * 0.35).max(0.0) + 1.0),
            )
        };
        m.tube(hip, knee, 2.0, 1.7, l.legs);
        m.tube(knee, foot, 1.7, 1.4, l.legs);
        m.ball(foot + vec3(0.7, 0.0, 0.0), vec3(2.2, 1.4, 1.3), LEATHER);
    }
    // Tunic skirt, belt, chest and shoulders.
    m.tube(o + vec3(0.0, 0.0, 6.8), o + vec3(0.0, 0.0, 11.5), 4.3, 3.3, shade(l.shirt, 0.88));
    m.bias += 1.0;
    m.tube(o + vec3(0.0, 0.0, 10.6), o + vec3(0.0, 0.0, 11.9), 3.6, 3.6, LEATHER);
    m.bias += 1.0;
    m.tube(o + vec3(0.0, 0.0, 11.7), o + vec3(0.0, 0.0, 17.4), 3.4, 3.9, l.shirt);
    m.ball(o + vec3(0.0, 0.0, 17.2), vec3(3.2, 4.4, 1.9), l.shirt);
    m.bias -= 2.0;
    for (side, hand) in [(1.0f32, right), (-1.0, left)] {
        let shoulder = o + vec3(0.0, side * 4.4, 16.8);
        let hand = o + hand;
        let elbow = (shoulder + hand) * 0.5 + vec3(-1.0, side * 0.9, -1.2);
        m.tube(shoulder, elbow, 1.8, 1.5, shade(l.shirt, 1.06));
        m.tube(elbow, hand, 1.3, 1.1, l.skin);
        m.ball(hand, vec3(1.4, 1.4, 1.4), l.skin);
    }
    // Neck, head, nose and hair.
    m.tube(o + vec3(0.0, 0.0, 17.5), o + vec3(0.2, 0.0, 20.0), 1.5, 1.5, l.skin);
    m.bias += 3.0;
    m.ball(o + vec3(0.4, 0.0, 22.0), vec3(3.1, 2.9, 3.4), l.skin);
    m.ball(o + vec3(3.6, 0.0, 21.8), vec3(0.8, 0.6, 0.8), shade(l.skin, 0.95));
    m.ball(o + vec3(-0.6, 0.0, 23.2), vec3(3.2, 3.2, 3.0), l.hair);
    m.bias -= 3.0;
}

fn helmet(m: &mut Model, o: Vec3, crest: Option<Color>) {
    m.bias += 6.0;
    m.tube(o + vec3(0.1, 0.0, 22.6), o + vec3(0.1, 0.0, 24.6), 3.7, 3.4, STEEL);
    m.tube(o + vec3(0.1, 0.0, 24.6), o + vec3(0.1, 0.0, 28.0), 3.4, 0.4, STEEL);
    m.tube(o + vec3(3.6, 0.0, 23.0), o + vec3(3.6, 0.0, 20.6), 0.6, 0.5, STEEL);
    if let Some(c) = crest {
        for k in 0..4 {
            let x = 2.4 - k as f32 * 1.8;
            m.ball(o + vec3(x, 0.0, 27.6 - (x * x) * 0.10), vec3(1.4, 0.7, 1.9), c);
        }
    }
    m.bias -= 6.0;
}

/// Round shield facing forward and to the left of the bearer.
fn shield(m: &mut Model, at: Vec3, r: f32, team: Color) {
    let n = vec3(0.55, -0.83, 0.0);
    m.bias += 3.0;
    m.tube(at, at + n * 0.9, r, r, gold());
    m.bias += 1.0;
    m.tube(at + n * 0.9, at + n * 1.4, r * 0.84, r * 0.78, team);
    m.bias += 1.0;
    m.tube(at + n * 1.4, at + n * 2.6, r * 0.32, r * 0.12, STEEL);
    m.bias -= 5.0;
}

/// Weapon in the forward plane of the bearer, tilted by `ang` above level.
fn aim(hand: Vec3, ang: f32, len: f32) -> Vec3 {
    hand + vec3(ang.cos() * len, 0.0, ang.sin() * len)
}

fn sword(m: &mut Model, hand: Vec3, ang: f32) {
    m.tube(aim(hand, ang, -2.0), aim(hand, ang, 1.4), 0.7, 0.7, LEATHER);
    let g = aim(hand, ang, 1.6);
    m.tube(g - vec3(0.0, 2.0, 0.0), g + vec3(0.0, 2.0, 0.0), 0.6, 0.6, gold());
    m.tube(g, aim(hand, ang, 12.5), 1.0, 0.35, STEEL);
}

fn axe(m: &mut Model, hand: Vec3, ang: f32) {
    let top = aim(hand, ang, 9.0);
    m.tube(aim(hand, ang, -3.0), top, 0.7, 0.7, WOOD_DARK);
    let edge = vec3(-ang.sin(), 0.0, ang.cos());
    m.tube(top - edge * 2.0, top - edge * 4.6, 1.2, 2.6, STEEL);
}

fn spear(m: &mut Model, hand: Vec3, ang: f32, back: f32, front: f32) {
    m.tube(aim(hand, ang, -back), aim(hand, ang, front), 0.6, 0.5, WOOD_LIT);
    m.tube(aim(hand, ang, front), aim(hand, ang, front + 4.5), 1.4, 0.1, STEEL);
}

/// Bow held in the left hand; `pull` draws the string and nocks an arrow.
fn bow(m: &mut Model, hand: Vec3, pull: f32) {
    let p = |k: i32| {
        let t = k as f32 / 3.0;
        hand + vec3(1.0 - t * t * (3.4 + pull * 0.8), 0.0, t * 8.5)
    };
    m.bias += 2.0;
    for k in -3..3 {
        m.tube(p(k), p(k + 1), 0.75, 0.75, rgb(0.62, 0.38, 0.18));
    }
    let nock = hand + vec3(-2.4 - pull * 5.0, 0.0, 0.0);
    m.tube(p(-3), nock, 0.22, 0.22, LINEN);
    m.tube(nock, p(3), 0.22, 0.22, LINEN);
    if pull > 0.05 {
        m.tube(nock, hand + vec3(4.0, 0.0, 0.0), 0.35, 0.35, WOOD_LIT);
        m.tube(hand + vec3(4.0, 0.0, 0.0), hand + vec3(6.4, 0.0, 0.0), 0.9, 0.1, STEEL);
    }
    m.bias -= 2.0;
}

fn quiver(m: &mut Model, o: Vec3, team: Color) {
    m.tube(o + vec3(-4.0, 2.4, 10.0), o + vec3(-4.6, -1.4, 18.0), 1.6, 1.8, LEATHER);
    for k in 0..3 {
        let p = o + vec3(-4.6 + (k as f32 - 1.0) * 0.8, -1.5, 18.0);
        m.tube(p, p + vec3(0.0, -1.2, 2.8), 0.5, 0.8, if k == 1 { team } else { LINEN });
    }
}

/// How far an archer has drawn the bow.
fn draw_pull(e: &Entity) -> f32 {
    if fighting(e) { 1.0 - (recovery(e) * 1.4).min(1.0) } else { 0.0 }
}

fn foot(m: &mut Model, g: &Game, e: &Entity, team: Color) {
    let go = walking(e);
    let gait = e.anim * 11.0 + e.id as f32;
    let stride = if go { gait.sin() * 4.2 } else { 0.0 };
    let bob = if go {
        gait.cos().abs() * 1.0
    } else {
        (e.anim * 2.2 + e.id as f32).sin() * 0.2
    };
    let o = vec3(0.0, 0.0, bob);
    let l = look(e.id, team);
    // Arms swing against the legs unless a task uses them.
    let swing_r = vec3(1.5 - stride * 0.7, 5.6, 10.6);
    let swing_l = vec3(1.5 + stride * 0.7, -5.6, 10.6);
    match e.kind {
        Kind::Villager => villager(m, g, e, o, &l, stride, swing_r, swing_l),
        Kind::Berserker | Kind::AxeThrower => {
            let a = strike(e, -0.75, 1.25, -0.25);
            let d = strike(e, 0.95, 2.35, -0.15);
            let hand = vec3(a.cos() * 7.0, 5.0, 16.0 + a.sin() * 7.0);
            let raider = e.kind == Kind::Berserker;
            // Berserkers swing an axe in each hand, throwers carry a shield.
            let left = if raider { vec3(hand.x * 0.8, -5.6, hand.z - 2.0) } else { vec3(3.5, -5.6, 12.0) };
            person(m, o, &l, stride, false, hand, left);
            let fur = rgb(0.42, 0.31, 0.21);
            m.bias += 4.0;
            m.tube(o + vec3(0.0, 0.0, 14.6), o + vec3(0.0, 0.0, 18.8), 5.4, 3.2, if raider { fur } else { LEATHER });
            m.bias -= 4.0;
            helmet(m, o, (!raider).then_some(team));
            axe(m, o + hand, d);
            if raider {
                axe(m, o + left, d);
                // Horns.
                for y in [-1.0f32, 1.0] {
                    m.tube(o + vec3(0.0, y * 3.2, 24.5), o + vec3(0.6, y * 6.0, 28.5), 0.9, 0.2, LINEN);
                }
            } else {
                shield(m, o + vec3(4.4, -6.4, 12.4), 4.6, team);
            }
        }
        Kind::Militia => {
            let a = strike(e, -0.75, 1.25, -0.25);
            let d = strike(e, 0.95, 2.35, -0.15);
            let hand = vec3(a.cos() * 7.0, 5.0, 16.0 + a.sin() * 7.0);
            person(m, o, &l, stride, false, hand, vec3(3.5, -5.6, 12.0));
            mail(m, o, team);
            helmet(m, o, None);
            shield(m, o + vec3(4.4, -6.4, 12.4), 5.2, team);
            sword(m, o + hand, d);
        }
        Kind::Spearman => {
            let thrust = strike(e, 0.0, -3.0, 7.0);
            let ang = if fighting(e) { 0.10 } else { 1.38 };
            let hand = vec3(4.0 + thrust, 5.2, 12.5);
            person(m, o, &l, stride, false, hand, vec3(3.5, -5.6, 12.0));
            mail(m, o, team);
            helmet(m, o, Some(team));
            shield(m, o + vec3(4.2, -6.4, 12.4), 4.4, team);
            spear(m, o + hand, ang, 11.0, 17.0);
        }
        Kind::Archer | Kind::Longbowman => {
            let pull = draw_pull(e);
            let ready = fighting(e);
            let left = if ready { vec3(8.0, -2.0, 16.5) } else { vec3(4.5, -6.0, 11.5) };
            let right = if ready { left + vec3(-2.6 - pull * 5.0, 0.6, 0.0) } else { swing_r };
            person(m, o, &l, stride, false, right, left);
            let hood = if e.kind == Kind::Archer { rgb(0.24, 0.38, 0.22) } else { shade(team, 1.15) };
            m.bias += 5.0;
            m.ball(o + vec3(-0.8, 0.0, 22.8), vec3(3.6, 3.6, 3.7), hood);
            m.tube(o + vec3(-2.6, 0.0, 24.0), o + vec3(-6.0, 0.0, 22.6), 2.2, 0.3, hood);
            m.bias -= 5.0;
            m.tube(o + vec3(0.0, 0.0, 16.2), o + vec3(0.0, 0.0, 19.2), 5.0, 2.8, hood);
            quiver(m, o, team);
            bow(m, o + left, pull);
            if e.kind == Kind::Longbowman {
                // Tall yew stave.
                let grip = o + left;
                m.tube(grip - vec3(0.0, 0.0, 11.0), grip + vec3(0.0, 0.0, 12.0), 0.7, 0.7, WOOD_LIT);
            }
        }
        Kind::Preacher => {
            let casting = matches!(e.task.kind, TaskKind::Heal | TaskKind::Convert) && !go;
            let lift = if casting { 5.0 + (e.anim * 4.0).sin() } else { 0.0 };
            let hand = vec3(5.0, 5.2, 12.0 + lift);
            let left = if casting { vec3(6.0, -4.0, 17.0 + lift * 0.5) } else { vec3(3.5, -3.0, 12.0) };
            person(m, o, &l, stride * 0.5, false, hand, left);
            // Long robe with a pale stole and hood.
            m.bias += 1.5;
            m.tube(o + vec3(0.0, 0.0, 0.8 - bob), o + vec3(0.0, 0.0, 12.0), 5.4, 3.7, team);
            m.bias += 2.0;
            m.tube(o + vec3(0.0, 0.0, 11.8), o + vec3(0.0, 0.0, 17.6), 3.8, 4.1, team);
            m.bias += 2.0;
            for y in [-1.8f32, 1.8] {
                m.sheet(
                    [
                        o + vec3(4.4, y - 0.8, 17.6),
                        o + vec3(4.4, y + 0.8, 17.6),
                        o + vec3(5.4, y + 0.9, 5.0),
                        o + vec3(5.4, y - 0.9, 5.0),
                    ],
                    LINEN,
                );
            }
            m.ball(o + vec3(-0.9, 0.0, 22.8), vec3(3.5, 3.6, 3.8), shade(team, 1.12));
            m.bias -= 5.5;
            let staff = o + hand;
            m.tube(staff - vec3(0.0, 0.0, 12.0 + lift), staff + vec3(0.0, 0.0, 15.0), 0.7, 0.7, WOOD_LIT);
            let top = staff + vec3(0.0, 0.0, 17.5);
            for k in 0..6 {
                let (a, b) = (k as f32 * 1.047, (k + 1) as f32 * 1.047);
                m.tube(
                    top + vec3(0.0, a.cos(), a.sin()) * 2.6,
                    top + vec3(0.0, b.cos(), b.sin()) * 2.6,
                    0.6,
                    0.6,
                    gold(),
                );
            }
            m.ball(top, vec3(1.3, 1.3, 1.3), rgb(1.0, 0.98, 0.80));
        }
        _ => {}
    }
}

/// Chain shirt under a team tabard.
fn mail(m: &mut Model, o: Vec3, team: Color) {
    m.bias += 3.5;
    m.tube(o + vec3(0.0, 0.0, 15.2), o + vec3(0.0, 0.0, 18.4), 4.6, 3.0, IRON);
    for side in [-1.0f32, 1.0] {
        m.ball(o + vec3(0.0, side * 4.6, 17.0), vec3(2.1, 1.9, 1.7), STEEL);
    }
    m.bias += 0.5;
    m.sheet(
        [
            o + vec3(3.7, -2.0, 15.4),
            o + vec3(3.7, 2.0, 15.4),
            o + vec3(4.7, 2.4, 6.0),
            o + vec3(4.7, -2.4, 6.0),
        ],
        shade(team, 1.15),
    );
    m.bias -= 4.0;
}

#[allow(clippy::too_many_arguments)]
fn villager(m: &mut Model, g: &Game, e: &Entity, o: Vec3, l: &Look, stride: f32, mut right: Vec3, mut left: Vec3) {
    let target = e.task.target.and_then(|id| g.entity(id)).map(|t| t.kind);
    let busy = !walking(e) && matches!(e.task.kind, TaskKind::Gather | TaskKind::Build | TaskKind::Repair);
    let armed = fighting(e);
    // Slow lift, quick chop.
    let t = (e.anim * 1.25 + e.id as f32 * 0.31).fract();
    let lift = if t < 0.7 { t / 0.7 } else { 1.0 - (t - 0.7) / 0.3 };
    let lift = if armed { strike(e, 0.3, 1.0, 0.0) } else { lift };
    let picking = busy && matches!(target, Some(Kind::BerryBush));
    let fishing = busy && target.is_some_and(|k| k.is_fish());
    let mut tool = 1.1;
    if picking {
        right = vec3(7.0, 2.5, 8.0 + lift * 5.0);
        left = vec3(6.0, -4.0, 9.0);
    } else if fishing {
        right = vec3(7.0, 3.0, 13.0);
        left = vec3(7.0, -3.0, 13.0);
    } else if busy || armed {
        let a = -0.35 + lift * 1.35;
        right = vec3(a.cos() * 7.5, 3.0, 15.0 + a.sin() * 7.0);
        left = right + vec3(-1.0, -4.0, -1.5);
        tool = -0.10 + lift * 1.9;
    }
    person(m, o, l, stride, false, right, left);
    // Apron.
    m.bias += 2.5;
    m.sheet(
        [
            o + vec3(4.0, -2.4, 13.0),
            o + vec3(4.0, 2.4, 13.0),
            o + vec3(4.7, 2.8, 6.2),
            o + vec3(4.7, -2.8, 6.2),
        ],
        LINEN,
    );
    // Straw hat or headscarf.
    m.bias += 4.0;
    if e.id % 3 == 0 {
        m.ball(o + vec3(-0.6, 0.0, 23.4), vec3(3.5, 3.4, 3.1), mix(LINEN, l.shirt, 0.35));
    } else {
        let straw = rgb(0.86, 0.72, 0.40);
        m.tube(o + vec3(0.0, 0.0, 24.0), o + vec3(0.0, 0.0, 24.9), 6.2, 5.6, straw);
        m.bias += 1.0;
        m.tube(o + vec3(0.0, 0.0, 24.8), o + vec3(0.0, 0.0, 28.0), 3.2, 1.8, straw);
        m.bias -= 1.0;
    }
    m.bias -= 6.5;

    let hand = o + right;
    if !picking && !fishing {
        let head = aim(hand, tool, 9.5);
        let up = vec3(-tool.sin(), 0.0, tool.cos());
        m.tube(aim(hand, tool, -3.5), aim(hand, tool, 10.5), 0.7, 0.7, WOOD_LIT);
        match (e.task.kind, target) {
            (TaskKind::Build | TaskKind::Repair, _) => {
                m.tube(head - up * 2.4, head + up * 2.4, 1.6, 1.6, IRON);
            }
            (_, Some(Kind::GoldMine | Kind::StoneMine)) => {
                m.tube(head, head - up * 5.0 + vec3(0.0, 0.0, -0.6), 1.1, 0.2, STEEL);
                m.tube(head, head + up * 5.0 + vec3(0.0, 0.0, -0.6), 1.1, 0.2, STEEL);
            }
            (_, Some(Kind::Farm)) => m.tube(head, head - up * 4.0, 1.2, 1.4, STEEL),
            _ => m.hexa(
                [head - vec3(0.0, 0.5, 0.0), head + vec3(0.0, 0.5, 0.0), head + (aim(Vec3::ZERO, tool, 1.6)), head + (aim(Vec3::ZERO, tool, 1.6))],
                [
                    head - up * 4.2 + aim(Vec3::ZERO, tool, -1.8),
                    head - up * 4.2 + aim(Vec3::ZERO, tool, -1.8),
                    head - up * 4.2 + aim(Vec3::ZERO, tool, 2.8),
                    head - up * 4.2 + aim(Vec3::ZERO, tool, 2.8),
                ],
                STEEL,
            ),
        }
    }
    // The load on the villager's back.
    if e.carry > 0 {
        let b = o + vec3(-5.4, 0.0, 14.0);
        match e.carry_res {
            Some(Res::Wood) => {
                for (y, z) in [(-1.3f32, 0.0f32), (1.3, 0.0), (0.0, 2.1)] {
                    let c = b + vec3(-y.abs() * 0.2, 0.0, y + z);
                    m.tube(c - vec3(0.0, 6.0, 0.0), c + vec3(0.0, 6.0, 0.0), 1.4, 1.4, WOOD);
                }
            }
            Some(res) => {
                m.tube(b - vec3(0.0, 0.0, 4.0), b + vec3(0.0, 0.0, 2.0), 2.8, 3.8, rgb(0.62, 0.46, 0.26));
                m.bias += 2.0;
                for k in 0..4 {
                    let a = k as f32 * 1.57;
                    m.ball(b + vec3(a.cos() * 1.7, a.sin() * 1.7, 2.6), vec3(1.7, 1.7, 1.6), res.color());
                }
                m.bias -= 2.0;
            }
            None => {}
        }
    }
}

// ---------------------------------------------------------------------------
// Horses and wagons
// ---------------------------------------------------------------------------

fn horse(m: &mut Model, o: Vec3, id: u32, gait: Option<f32>, cloth: Color, armoured: bool) {
    let coats = [rgb(0.46, 0.30, 0.18), rgb(0.30, 0.20, 0.14), rgb(0.66, 0.50, 0.34), rgb(0.74, 0.72, 0.69)];
    let coat = coats[(hash2(id as i32, 53) % 4) as usize];
    let dark = shade(coat, 0.45);
    let bob = gait.map_or(0.0, |t| t.sin().abs() * 1.4);
    let b = o + vec3(0.0, 0.0, bob);
    for (x, y, phase) in [(7.0f32, 2.4f32, 0.0f32), (7.0, -2.4, 0.9), (-7.5, 2.4, 3.1), (-7.5, -2.4, 4.0)] {
        let s = gait.map_or(0.0, |t| (t + phase).sin()) * 5.0;
        let raise = gait.map_or(0.0, |t| (t + phase).cos().max(0.0)) * 2.4;
        let knee = o + vec3(x + s * 0.5 + 0.6, y, 6.2 + raise * 0.6);
        let hoof = o + vec3(x + s, y, 1.0 + raise);
        m.tube(b + vec3(x, y, 12.0), knee, 2.4, 1.4, coat);
        m.tube(knee, hoof, 1.25, 1.1, shade(coat, 0.8));
        m.tube(hoof, hoof - vec3(0.0, 0.0, 1.2), 1.4, 1.6, dark);
    }
    // Barrel, chest, rump.
    m.ball(b + vec3(0.0, 0.0, 13.8), vec3(9.5, 4.5, 4.7), coat);
    m.ball(b + vec3(6.8, 0.0, 14.4), vec3(4.6, 4.2, 4.8), coat);
    m.ball(b + vec3(-6.8, 0.0, 14.6), vec3(4.9, 4.5, 4.9), coat);
    // Neck, head, muzzle, ears.
    let nod = gait.map_or(0.0, |t| (t * 2.0).sin() * 0.6);
    let poll = b + vec3(14.0 + nod, 0.0, 24.0);
    m.tube(b + vec3(8.0, 0.0, 16.0), poll, 3.8, 2.3, coat);
    m.tube(poll + vec3(-0.6, 0.0, 0.2), poll + vec3(6.6, 0.0, -4.0), 2.4, 1.5, if armoured { STEEL } else { coat });
    m.ball(poll + vec3(6.6, 0.0, -4.1), vec3(1.7, 1.5, 1.6), shade(coat, 0.7));
    for y in [-1.3f32, 1.3] {
        m.tube(poll + vec3(-0.6, y, 1.6), poll + vec3(-0.2, y * 1.2, 4.6), 0.9, 0.1, coat);
    }
    // Mane and tail.
    for k in 0..5 {
        let p = (b + vec3(6.0, 0.0, 19.5)).lerp(poll + vec3(-2.2, 0.0, 1.6), k as f32 / 4.0);
        m.ball(p, vec3(1.7, 1.0, 2.2), dark);
    }
    let flick = (gait.unwrap_or(0.0) * 0.5).sin() * 1.6;
    m.tube(b + vec3(-11.0, 0.0, 16.6), b + vec3(-14.4, flick * 0.5, 13.0), 1.2, 1.7, dark);
    m.tube(b + vec3(-14.4, flick * 0.5, 13.0), b + vec3(-15.6, flick, 6.0), 1.7, 0.5, dark);
    // Saddle cloth.
    m.bias += 2.0;
    let len = if armoured { 8.0 } else { 4.4 };
    for side in [-1.0f32, 1.0] {
        let hem = if armoured { 7.0 } else { 10.5 };
        let p = |x: f32, y: f32, z: f32| b + vec3(x, side * y, z);
        m.sheet([p(-len, 0.0, 18.9), p(len, 0.0, 18.9), p(len, 4.3, 16.2), p(-len, 4.3, 16.2)], cloth);
        m.sheet2(
            [p(-len, 4.3, 16.2), p(len, 4.3, 16.2), p(len + 0.4, 5.3, hem), p(-len - 0.4, 5.3, hem)],
            cloth,
            shade(cloth, 0.75),
        );
        m.sheet(
            [p(-len - 0.4, 5.35, hem + 1.2), p(len + 0.4, 5.35, hem + 1.2), p(len + 0.4, 5.4, hem), p(-len - 0.4, 5.4, hem)],
            gold(),
        );
    }
    m.ball(b + vec3(-1.0, 0.0, 19.2), vec3(3.6, 2.8, 1.2), LEATHER);
    m.bias -= 2.0;
}

fn gait_of(e: &Entity) -> Option<f32> {
    walking(e).then(|| e.anim * 12.0 + e.id as f32)
}

fn cavalry(m: &mut Model, e: &Entity, team: Color) {
    let gait = gait_of(e);
    let knight = e.kind == Kind::Knight;
    horse(m, Vec3::ZERO, e.id, gait, team, knight);
    let bob = gait.map_or(0.0, |t| t.sin().abs() * 1.8);
    let o = vec3(-1.5, 0.0, 11.0 + bob);
    let l = look(e.id, team);
    m.bias += 8.0;
    if knight {
        let thrust = strike(e, 0.0, -3.0, 6.0);
        let ang = if fighting(e) { -0.12 } else { 1.05 };
        let hand = vec3(4.0 + thrust, 5.6, 13.0);
        person(m, o, &l, 0.0, true, hand, vec3(5.0, -4.4, 12.5));
        mail(m, o, team);
        helmet(m, o, Some(team));
        shield(m, o + vec3(4.0, -6.6, 11.5), 5.0, team);
        spear(m, o + hand, ang, 8.0, 21.0);
        // Cloak.
        m.sheet2(
            [
                o + vec3(-3.6, -3.6, 17.4),
                o + vec3(-3.6, 3.6, 17.4),
                o + vec3(-9.0 - bob, 4.6, 5.0),
                o + vec3(-9.0 - bob, -4.6, 5.0),
            ],
            team,
            shade(team, 0.7),
        );
    } else {
        let pull = draw_pull(e);
        let left = if fighting(e) { vec3(8.0, -3.0, 16.0) } else { vec3(5.0, -5.4, 12.5) };
        let right = if fighting(e) { left + vec3(-2.6 - pull * 5.0, 1.4, 0.0) } else { vec3(4.5, 3.0, 11.5) };
        person(m, o, &l, 0.0, true, right, left);
        quiver(m, o, team);
        bow(m, o + left, pull);
        if e.kind == Kind::Mangudai {
            mail(m, o, team);
        }
        // Fur-trimmed cap.
        m.bias += 6.0;
        m.tube(o + vec3(0.0, 0.0, 23.0), o + vec3(0.0, 0.0, 24.8), 3.8, 3.8, rgb(0.50, 0.38, 0.26));
        m.tube(o + vec3(0.0, 0.0, 24.8), o + vec3(-0.8, 0.0, 29.0), 3.2, 0.4, shade(team, 1.1));
        m.bias -= 6.0;
    }
    m.bias -= 8.0;
}

/// Spoked wheel on the side (`y` sign) of a wagon.
fn wheel(m: &mut Model, c: Vec3, r: f32, spin: f32) {
    let out = vec3(0.0, c.y.signum(), 0.0);
    let p = |a: f32, r: f32| c + vec3(a.cos() * r, 0.0, a.sin() * r);
    m.bias += 1.0;
    m.tube(c - out * 0.6, c + out * 0.2, r * 0.86, r * 0.86, shade(WOOD_DARK, 0.55));
    m.bias += 1.0;
    for k in 0..4 {
        let a = spin + k as f32 * std::f32::consts::FRAC_PI_4;
        m.tube(p(a, r) + out * 0.7, p(a, -r) + out * 0.7, 0.65, 0.65, WOOD_LIT);
    }
    m.bias += 1.0;
    for k in 0..10 {
        let (a, b) = (k as f32 * 0.628_32, (k + 1) as f32 * 0.628_32);
        m.tube(p(a, r) + out * 0.7, p(b, r) + out * 0.7, 1.1, 1.1, WOOD);
    }
    m.tube(c, c + out * 2.2, 1.5, 1.2, IRON);
    m.bias -= 3.0;
}

fn spin(e: &Entity, r: f32) -> f32 {
    if walking(e) { -e.anim * stats(e.kind).speed * crate::model::TILE / r } else { e.id as f32 }
}

/// Pole with a cloth flag that ripples in the wind.
pub fn flag(m: &mut Model, foot: Vec3, h: f32, size: f32, team: Color, time: f32) {
    let top = foot + vec3(0.0, 0.0, h);
    m.tube(foot, top, 0.8, 0.6, WOOD_DARK);
    m.ball(top, vec3(1.2, 1.2, 1.2), gold());
    // Always streams towards screen right, whatever the bearer's heading.
    let wind = m.unturn(vec2(1.0, 0.25));
    let p = |k: f32| {
        let w = (time * 5.0 - k * 1.9 + foot.x).sin() * k * 0.5;
        top + vec3(wind.x, wind.y, 0.0) * k * size / 3.0 + vec3(0.0, 0.0, w)
    };
    let drop = vec3(0.0, 0.0, size * 0.6);
    for k in 0..3 {
        let (a, b) = (p(k as f32), p(k as f32 + 1.0));
        let c = shade(team, 1.12 - 0.12 * (k % 2) as f32);
        m.sheet([a, b, b - drop, a - drop], c);
    }
}

fn carriage(m: &mut Model, g: &Game, e: &Entity, team: Color) {
    let gait = gait_of(e);
    horse(m, vec3(15.0, 0.0, 0.0), e.id, gait, team, true);
    let j = gait.map_or(0.0, |t| (t * 1.3).sin() * 0.5);
    let s = spin(e, 6.5);
    for x in [-22.0f32, -5.5] {
        for y in [-9.0f32, 9.0] {
            wheel(m, vec3(x, y, 6.5), 6.5, s);
        }
    }
    // Shafts to the horse.
    for y in [-5.6f32, 5.6] {
        m.tube(vec3(-4.0, y, 9.0), vec3(20.0, y, 12.5), 0.9, 0.7, WOOD_LIT);
    }
    // Planked body with iron bands and a row of shields.
    let floor = 7.0 + j;
    m.block(vec3(-27.0, -7.5, floor), vec3(-1.0, 7.5, floor + 9.0), WOOD);
    m.bias += 4.0;
    for y in [-7.7f32, 7.7] {
        m.sheet(
            [vec3(-27.0, y, floor + 9.0), vec3(-1.0, y, floor + 9.0), vec3(-1.0, y, floor + 7.2), vec3(-27.0, y, floor + 7.2)],
            team,
        );
        for k in 0..3 {
            let c = vec3(-22.5 + k as f32 * 8.4, y, floor + 4.6);
            let out = vec3(0.0, y.signum(), 0.0);
            m.tube(c, c + out * 0.8, 3.7, 3.7, STEEL);
            m.bias += 1.0;
            m.tube(c + out * 0.8, c + out * 1.2, 2.9, 2.7, team);
            m.bias -= 1.0;
        }
    }
    m.bias += 4.0;
    // Driver in front, spearman behind.
    let l = look(e.id, team);
    let o = vec3(-6.0, 0.0, floor + 5.0);
    person(m, o, &l, 0.0, false, vec3(6.0, 2.0, 12.0), vec3(6.0, -2.0, 12.0));
    helmet(m, o, None);
    for y in [-2.0f32, 2.0] {
        m.tube(o + vec3(6.0, y, 12.0), vec3(28.0, y, 22.0), 0.3, 0.3, LEATHER);
    }
    let thrust = strike(e, 0.0, -3.0, 7.0);
    let o = vec3(-19.0, 0.0, floor + 5.0);
    let hand = vec3(4.0 + thrust, 5.0, 13.0);
    person(m, o, &look(e.id + 1, team), 0.0, false, hand, vec3(3.5, -5.6, 12.0));
    mail(m, o, team);
    helmet(m, o, Some(team));
    spear(m, o + hand, if fighting(e) { 0.05 } else { 1.2 }, 9.0, 20.0);
    flag(m, vec3(-26.0, -6.0, floor + 8.0), 24.0, 11.0, team, g.time);
    m.bias -= 8.0;
}

fn ram(m: &mut Model, g: &Game, e: &Entity, team: Color) {
    let s = spin(e, 5.0);
    for x in [-14.0f32, 13.0] {
        for y in [-10.0f32, 10.0] {
            wheel(m, vec3(x, y, 5.0), 5.0, s);
        }
    }
    // Frame.
    for y in [-8.0f32, 8.0] {
        m.tube(vec3(-20.0, y, 7.0), vec3(20.0, y, 7.0), 1.6, 1.6, WOOD);
        for x in [-18.0f32, 0.0, 18.0] {
            m.tube(vec3(x, y, 7.0), vec3(x, y, 20.0), 1.3, 1.3, WOOD);
        }
    }
    // The ram swings on ropes and lunges when a blow lands.
    let lunge = strike(e, 0.0, -7.0, 11.0);
    let log = |x: f32| vec3(x + lunge, 0.0, 12.0 - lunge.abs() * 0.08);
    m.tube(log(-20.0), log(25.0), 3.0, 3.0, shade(WOOD_LIT, 0.85));
    m.bias += 3.0;
    for x in [-10.0f32, 8.0] {
        m.tube(log(x - 1.0), log(x + 1.0), 3.4, 3.4, IRON);
        m.tube(log(x) + vec3(0.0, 0.0, 3.0), vec3(x, 0.0, 26.0), 0.4, 0.4, ROPE);
    }
    m.tube(log(24.0), log(28.0), 3.9, 3.7, IRON);
    m.tube(log(28.0), log(34.0), 3.7, 0.8, STEEL);
    m.bias += 3.0;
    // Pitched hide roof in patched strips, hemmed in the owner's colour.
    let ridge = 31.0;
    for side in [-1.0f32, 1.0] {
        for k in 0..5 {
            let (x0, x1) = (-21.0 + k as f32 * 8.4, -12.6 + k as f32 * 8.4);
            let hide = shade(rgb(0.60, 0.45, 0.29), 0.92 + 0.08 * ((k * 7 + e.id as usize) % 3) as f32);
            m.sheet2(
                [vec3(x0, 0.0, ridge), vec3(x1, 0.0, ridge), vec3(x1, side * 11.5, 18.0), vec3(x0, side * 11.5, 18.0)],
                hide,
                shade(hide, 0.75),
            );
        }
        m.sheet(
            [vec3(-21.0, side * 11.6, 18.2), vec3(21.0, side * 11.6, 18.2), vec3(21.0, side * 12.2, 14.6), vec3(-21.0, side * 12.2, 14.6)],
            team,
        );
        for x in [-21.0f32, 21.0] {
            m.tube(vec3(x, side * 11.5, 18.0), vec3(x, 0.0, ridge), 1.0, 1.0, WOOD_LIT);
        }
    }
    m.tube(vec3(-22.0, 0.0, ridge), vec3(22.0, 0.0, ridge), 1.2, 1.2, WOOD);
    flag(m, vec3(-18.0, 0.0, ridge), 11.0, 9.0, team, g.time);
    m.bias -= 6.0;
}

fn catapult(m: &mut Model, g: &Game, e: &Entity, team: Color) {
    let s = spin(e, 5.0);
    for x in [-13.0f32, 13.0] {
        for y in [-9.5f32, 9.5] {
            wheel(m, vec3(x, y, 5.0), 5.0, s);
        }
        m.tube(vec3(x, -9.0, 5.0), vec3(x, 9.0, 5.0), 1.0, 1.0, WOOD_DARK);
    }
    // Chassis, uprights and padded crossbar.
    for y in [-6.5f32, 6.5] {
        m.block(vec3(-20.0, y - 1.5, 6.0), vec3(20.0, y + 1.5, 9.5), WOOD);
        m.tube(vec3(3.0, y, 9.0), vec3(3.0, y, 25.0), 1.7, 1.5, WOOD);
        m.tube(vec3(15.0, y, 9.0), vec3(3.5, y, 22.0), 1.2, 1.2, WOOD_LIT);
        m.tube(vec3(-8.0, y, 9.0), vec3(2.5, y, 18.0), 1.1, 1.1, WOOD_LIT);
        m.sheet(
            [vec3(-20.0, y * 1.25, 9.4), vec3(20.0, y * 1.25, 9.4), vec3(20.0, y * 1.25, 7.8), vec3(-20.0, y * 1.25, 7.8)],
            team,
        );
    }
    for x in [-19.0f32, 19.0] {
        m.block(vec3(x - 1.2, -7.0, 6.0), vec3(x + 1.2, 7.0, 9.0), WOOD_DARK);
    }
    m.tube(vec3(3.0, -8.0, 24.5), vec3(3.0, 8.0, 24.5), 2.2, 2.2, LEATHER);
    // Twisted rope spring and winch.
    m.tube(vec3(0.0, -7.0, 11.0), vec3(0.0, 7.0, 11.0), 2.4, 2.4, ROPE);
    m.tube(vec3(-16.0, -8.5, 11.5), vec3(-16.0, 8.5, 11.5), 1.7, 1.7, WOOD_DARK);
    // Arm: slams into the crossbar on release, then is winched back down.
    let k = if fighting(e) { recovery(e) } else { 0.0 };
    let a = 2.85 - 1.35 * ((k - 0.35) / 0.65).clamp(0.0, 1.0);
    let root = vec3(0.0, 0.0, 11.0);
    let tip = aim(root, a, 23.0);
    m.bias += 4.0;
    m.tube(root, tip, 1.8, 1.3, WOOD_LIT);
    let cup = vec3(-a.sin(), 0.0, a.cos()) * -1.0;
    m.tube(tip - cup * 0.5, tip + cup * 2.6, 2.4, 4.0, WOOD);
    if k < 0.45 {
        m.bias += 2.0;
        m.ball(tip + cup * 3.6, vec3(3.0, 3.0, 2.8), rgb(0.58, 0.57, 0.55));
        m.bias -= 2.0;
    }
    m.tube(vec3(-16.0, 0.0, 11.5), aim(root, a, 17.0), 0.4, 0.4, ROPE);
    m.bias -= 4.0;
    // Spare shot.
    for (x, y) in [(11.0f32, -2.5f32), (11.0, 2.5), (14.5, 0.0)] {
        m.ball(vec3(x, y, 9.0), vec3(2.4, 2.4, 2.3), rgb(0.54, 0.53, 0.51));
    }
    flag(m, vec3(18.0, -6.5, 9.0), 20.0, 10.0, team, g.time);
}

// ---------------------------------------------------------------------------
// Ships
// ---------------------------------------------------------------------------

struct Hull {
    len: f32,
    beam: f32,
    side: f32,
    /// Extra height of bow and stern.
    sheer: f32,
}

impl Hull {
    /// Half-width and gunwale height at `t` from -1 (stern) to 1 (bow).
    fn at(&self, t: f32) -> (f32, f32) {
        let taper = if t > 0.0 { 1.0 - t.powf(2.4) } else { 1.0 - 0.45 * t.abs().powf(3.0) };
        (self.beam * taper.max(0.02), self.side + self.sheer * t * t)
    }

    fn build(&self, m: &mut Model, paint: Color, team: Color) {
        const N: usize = 10;
        let t = |i: usize| i as f32 / N as f32 * 2.0 - 1.0;
        m.bias -= 400.0;
        // Far bulwark, deck, then the near planking.
        for pass in 0..3 {
            for i in 0..N {
                let (t0, t1) = (t(i), t(i + 1));
                let ((w0, h0), (w1, h1)) = (self.at(t0), self.at(t1));
                let (x0, x1) = (t0 * self.len, t1 * self.len);
                if pass == 1 {
                    let d = |h: f32| h - 2.5;
                    let c = shade(WOOD_LIT, if i % 2 == 0 { 0.95 } else { 1.05 });
                    m.sheet([vec3(x0, -w0, d(h0)), vec3(x1, -w1, d(h1)), vec3(x1, w1, d(h1)), vec3(x0, w0, d(h0))], c);
                    m.bias += 0.5;
                    continue;
                }
                for y in [-1.0f32, 1.0] {
                    let near = m.faces_viewer(vec3((w0 - w1) / (x1 - x0) * 1.0, y, 0.0));
                    if near != (pass == 2) {
                        continue;
                    }
                    // Strakes from the waterline up, with a painted band.
                    let band = |f: f32, g: f32, c: Color, m: &mut Model| {
                        let p = |x: f32, w: f32, h: f32, f: f32| {
                            vec3(x * (0.86 + 0.14 * f), y * w * (0.62 + 0.38 * f), h * f)
                        };
                        m.sheet([p(x0, w0, h0, f), p(x1, w1, h1, f), p(x1, w1, h1, g), p(x0, w0, h0, g)], c);
                    };
                    band(0.0, 0.34, shade(paint, 0.62), m);
                    band(0.34, 0.62, shade(paint, 0.95), m);
                    band(0.62, 0.84, if near { team } else { shade(paint, 0.7) }, m);
                    band(0.84, 1.0, WOOD_LIT, m);
                }
            }
            m.bias += 100.0;
        }
        // Transom, stem post.
        let (w, h) = self.at(-1.0);
        let x = -self.len;
        m.sheet(
            [vec3(x, -w, h), vec3(x, w, h), vec3(x * 0.86, w * 0.62, 0.0), vec3(x * 0.86, -w * 0.62, 0.0)],
            shade(paint, 0.85),
        );
        let (_, h) = self.at(1.0);
        m.tube(vec3(self.len * 0.86, 0.0, 0.0), vec3(self.len + 1.0, 0.0, h + 3.0), 1.2, 1.0, WOOD_DARK);
        m.bias += 94.9;
    }
}

/// Square sail bellying forward, with team-coloured stripes.
fn sail(m: &mut Model, x: f32, foot: f32, top: f32, half: f32, team: Color, time: f32) {
    let belly = 5.0 + (time * 1.3 + x).sin() * 0.9;
    m.tube(vec3(x, -half - 1.5, top), vec3(x, half + 1.5, top), 0.9, 0.9, WOOD);
    const COLS: usize = 5;
    const ROWS: usize = 4;
    let p = |i: usize, j: usize| {
        let (u, v) = (i as f32 / COLS as f32, j as f32 / ROWS as f32);
        let bulge = (1.0 - (2.0 * u - 1.0).powi(2) * 0.6) * (v * 2.2).sin().max(0.0);
        vec3(x + 1.0 + belly * bulge, (u * 2.0 - 1.0) * half * (1.0 + 0.08 * v), top + (foot - top) * v)
    };
    for i in 0..COLS {
        for j in 0..ROWS {
            let c = if i % 2 == 1 { team } else { rgb(0.94, 0.90, 0.80) };
            m.sheet([p(i, j), p(i + 1, j), p(i + 1, j + 1), p(i, j + 1)], c);
        }
    }
}

fn mast(m: &mut Model, x: f32, deck: f32, h: f32, half: f32, team: Color, time: f32) {
    m.tube(vec3(x, 0.0, deck), vec3(x, 0.0, h), 1.5, 0.9, WOOD_DARK);
    sail(m, x, deck + (h - deck) * 0.28, h * 0.90, half, team, time);
    for y in [-1.0f32, 1.0] {
        m.tube(vec3(x, 0.0, h * 0.92), vec3(x - 7.0, y * half * 0.8, deck), 0.25, 0.25, ROPE);
    }
}

fn ship(m: &mut Model, g: &Game, e: &Entity, team: Color) {
    let id = e.id;
    let l = look(id, team);
    match e.kind {
        Kind::FishingBoat => {
            let h = Hull { len: 16.0, beam: 6.2, side: 6.0, sheer: 3.4 };
            h.build(m, WOOD, team);
            m.tube(vec3(2.0, 0.0, 3.0), vec3(2.0, 0.0, 29.0), 0.9, 0.6, WOOD_DARK);
            // Little lateen sail.
            m.sheet(
                [vec3(3.0, 0.0, 28.0), vec3(3.0, 0.0, 28.0), vec3(2.0, 6.0, 11.0), vec3(13.0, -3.0, 11.0)],
                rgb(0.93, 0.88, 0.76),
            );
            let pull = if walking(e) { 0.0 } else { (e.anim * 3.0).sin() * 2.0 };
            let o = vec3(-6.0, 0.0, 1.5);
            person(m, o, &l, 0.0, false, vec3(4.0, 6.0 + pull, 11.0), vec3(4.0, -4.0, 11.0));
            m.bias += 6.0;
            m.tube(o + vec3(0.0, 0.0, 24.0), o + vec3(0.0, 0.0, 25.0), 5.6, 5.0, rgb(0.86, 0.72, 0.40));
            m.tube(o + vec3(0.0, 0.0, 25.0), o + vec3(0.0, 0.0, 27.6), 3.0, 1.8, rgb(0.86, 0.72, 0.40));
            m.bias -= 6.0;
            // Net over the side, and the catch.
            for k in 0..4 {
                let x = -9.0 + k as f32 * 2.6;
                m.tube(vec3(x, 5.6, 7.0), vec3(x - 2.0, 12.0 + pull, 0.5), 0.35, 0.35, ROPE);
            }
            for k in 0..(e.carry / 3).min(4) {
                m.ball(vec3(7.0 + k as f32 * 1.6, (k % 2) as f32 * 2.0 - 1.0, 6.5), vec3(2.2, 0.9, 1.0), rgb(0.66, 0.80, 0.88));
            }
        }
        Kind::TransportShip => {
            let h = Hull { len: 27.0, beam: 11.0, side: 8.0, sheer: 3.5 };
            h.build(m, shade(WOOD, 0.95), team);
            for (k, pid) in e.passengers.iter().enumerate().take(10) {
                let o = vec3(16.0 - (k / 2) as f32 * 7.0, if k % 2 == 0 { -4.5 } else { 4.5 }, 5.0);
                person(m, o, &look(*pid, team), 0.0, false, vec3(2.0, 5.0, 11.0), vec3(2.0, -5.0, 11.0));
                helmet(m, o, None);
            }
            mast(m, -4.0, 5.0, 42.0, 13.0, team, g.time);
            for y in [-6.0f32, 6.0] {
                m.block(vec3(-22.0, y - 2.5, 7.0), vec3(-17.0, y + 2.5, 12.0), WOOD_LIT);
            }
        }
        Kind::Galleon => {
            let h = Hull { len: 40.0, beam: 12.5, side: 14.0, sheer: 6.0 };
            h.build(m, shade(WOOD, 0.80), team);
            // Gun ports along both sides.
            m.bias -= 4.0;
            for k in 0..6 {
                let x = -23.0 + k as f32 * 8.5;
                let (w, _) = h.at(x / h.len);
                for y in [-1.0f32, 1.0] {
                    if m.faces_viewer(vec3(0.0, y, 0.0)) {
                        let q = vec3(x, y * w * 0.90, 7.2);
                        m.tube(q, q + vec3(0.0, y * 3.4, 0.0), 1.5, 1.3, rgb(0.20, 0.20, 0.22));
                    }
                }
            }
            m.bias += 4.0;
            // Stern castle with glowing cabin windows.
            m.block(vec3(-40.0, -8.8, 15.0), vec3(-23.0, 8.8, 26.0), WOOD);
            m.bias += 3.0;
            m.block(vec3(-41.0, -9.4, 26.0), vec3(-22.0, 9.4, 27.6), gold());
            for k in 0..3 {
                let y = -5.4 + k as f32 * 5.4;
                if m.faces_viewer(vec3(-1.0, 0.0, 0.0)) {
                    m.glow([vec3(-40.2, y - 1.5, 24.0), vec3(-40.2, y + 1.5, 24.0), vec3(-40.2, y + 1.5, 19.5), vec3(-40.2, y - 1.5, 19.5)], rgb(1.0, 0.84, 0.48));
                }
            }
            m.bias += 3.0;
            let o = vec3(-28.0, 0.0, 27.0);
            person(m, o, &l, 0.0, false, vec3(4.0, 5.0, 11.0), vec3(4.0, -5.0, 11.0));
            helmet(m, o, Some(team));
            m.bias -= 6.0;
            m.tube(vec3(36.0, 0.0, 18.0), vec3(56.0, 0.0, 29.0), 1.4, 0.7, WOOD_DARK);
            m.sheet([vec3(20.0, 0.0, 58.0), vec3(20.0, 0.0, 58.0), vec3(24.0, 0.0, 26.0), vec3(53.0, 0.0, 28.0)], rgb(0.94, 0.90, 0.80));
            mast(m, 20.0, 12.0, 64.0, 15.0, team, g.time);
            mast(m, 0.0, 12.0, 78.0, 18.0, team, g.time);
            mast(m, -19.0, 14.0, 60.0, 13.0, team, g.time);
            flag(m, vec3(0.0, 0.0, 76.0), 9.0, 14.0, team, g.time);
        }
        _ => {
            let h = Hull { len: 28.0, beam: 8.0, side: 9.0, sheer: 6.0 };
            h.build(m, WOOD, team);
            // Oars beat while under way.
            let beat = if walking(e) { e.anim * 5.0 } else { 0.6 };
            for k in 0..6 {
                let x = -15.0 + k as f32 * 5.6;
                for y in [-1.0f32, 1.0] {
                    let tip = vec3(x - 3.0 + beat.sin() * 4.0, y * 19.0, 0.6 + beat.cos().max(0.0) * 3.0);
                    m.tube(vec3(x, y * 6.8, 7.0), tip, 0.5, 0.9, WOOD_LIT);
                }
            }
            mast(m, 1.0, 7.0, 52.0, 14.0, team, g.time);
            // Bow fighting platform with an archer, and a bronze ram.
            m.block(vec3(13.0, -4.5, 8.0), vec3(21.0, 4.5, 14.0), WOOD);
            let o = vec3(16.5, 0.0, 14.0);
            m.bias += 3.0;
            let left = vec3(6.5, -2.0, 16.0);
            let pull = draw_pull(e);
            person(m, o, &l, 0.0, false, left + vec3(-3.0 - pull * 4.0, 1.5, 0.0), left);
            helmet(m, o, None);
            bow(m, o + left, pull);
            m.bias -= 3.0;
            m.tube(vec3(25.0, 0.0, 3.0), vec3(36.0, 0.0, 2.0), 2.0, 0.5, rgb(0.80, 0.58, 0.26));
            m.tube(vec3(-26.0, 0.0, 14.0), vec3(-31.0, 0.0, 24.0), 1.4, 0.8, gold());
            flag(m, vec3(1.0, 0.0, 50.0), 8.0, 11.0, team, g.time);
        }
    }
}
