//! HUD, menus and overlays.

use std::sync::atomic::{AtomicU32, Ordering};

use macroquad::prelude::*;

use crate::ai::Difficulty;
use crate::entity::*;
use crate::game::{Game, MapKind, Outcome, SaveEntry};
use crate::levels::{CampaignProgress, LEVELS};
use crate::player::Player;
use crate::util::{
    Camera as IsoCamera, MAP_H, MAP_W, draw_diamond, gold, panel, parchment, player_color,
};

#[derive(Clone, Debug)]
pub enum UiAction {
    Train(Kind),
    Build(Kind),
    AdvanceAge,
    Stop,
    Speed(f32),
    Pause,
    Menu,
    JumpCamera(Vec2),
    /// Show a notice in the HUD (e.g. why a command was refused).
    Notify(String),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MenuChoice {
    None,
    Campaign,
    Skirmish,
    LoadGame,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LevelChoice {
    None,
    Back,
    Start(usize),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MapChoice {
    None,
    Back,
    Difficulty(Difficulty),
    Opponents(u32),
    Start(MapKind),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SavesChoice {
    None,
    Back,
    Load(usize),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OutcomeChoice {
    None,
    Replay,
    Next,
    Menu,
}

/// Which page of the in-game Escape menu is showing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EscapeView {
    Main,
    Saves,
    Stats,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EscapeChoice {
    None,
    Resume,
    Save,
    OpenSaves,
    OpenStats,
    Back,
    MainMenu,
    Load(usize),
}

// ---------------------------------------------------------------------------
// HUD text scale
// ---------------------------------------------------------------------------

/// Text scale of the in-game HUD in percent (100 = default).
static HUD_SCALE_PCT: AtomicU32 = AtomicU32::new(100);

/// Current HUD text scale (1.0 = default, up to 1.5).
pub fn hud_scale() -> f32 {
    HUD_SCALE_PCT.load(Ordering::Relaxed) as f32 / 100.0
}

pub fn set_hud_scale(scale: f32) {
    let pct = (scale.clamp(1.0, 1.5) * 100.0).round() as u32;
    HUD_SCALE_PCT.store(pct, Ordering::Relaxed);
}

pub fn bump_hud_scale(delta: f32) {
    set_hud_scale(hud_scale() + delta);
}

/// Height of the top resource bar.
pub fn top_bar_h() -> f32 {
    36.0 * hud_scale()
}

/// Height of the bottom command panel.
pub fn bottom_h() -> f32 {
    168.0 * hud_scale()
}

/// HUD text, drawn at the current scale.
fn hud_text(t: &str, x: f32, y: f32, size: f32, color: Color) {
    draw_text(t, x, y, size * hud_scale(), color);
}

pub fn mouse_over_ui(p: Vec2) -> bool {
    p.y <= top_bar_h() || p.y >= screen_height() - bottom_h()
}

fn contains(r: Rect, p: Vec2) -> bool {
    p.x >= r.x && p.x <= r.x + r.w && p.y >= r.y && p.y <= r.y + r.h
}

fn center_text(text: &str, cx: f32, y: f32, size: f32, color: Color) {
    let w = measure_text(text, None, size as u16, 1.0).width;
    draw_text(text, cx - w / 2.0, y, size, color);
}

fn res_icon(res: Res, p: Vec2, s: f32) {
    match res {
        Res::Food => {
            draw_circle(p.x, p.y, s, Color::new(0.76, 0.30, 0.26, 1.0));
            draw_line(
                p.x - s,
                p.y + s * 0.6,
                p.x + s,
                p.y - s * 0.6,
                s * 0.5,
                Color::new(0.92, 0.86, 0.75, 1.0),
            );
        }
        Res::Wood => {
            draw_rectangle(
                p.x - s * 0.35,
                p.y - s * 0.2,
                s * 0.7,
                s * 1.2,
                Color::new(0.42, 0.28, 0.16, 1.0),
            );
            draw_triangle(
                vec2(p.x - s, p.y - s * 0.1),
                vec2(p.x + s, p.y - s * 0.1),
                vec2(p.x, p.y - s * 1.5),
                Color::new(0.30, 0.58, 0.28, 1.0),
            );
        }
        Res::Gold => {
            draw_circle(p.x, p.y, s, Color::new(0.92, 0.76, 0.22, 1.0));
            draw_circle_lines(p.x, p.y, s, 1.0, Color::new(0.65, 0.50, 0.10, 1.0));
            draw_circle(
                p.x - s * 0.3,
                p.y - s * 0.3,
                s * 0.3,
                Color::new(1.0, 0.92, 0.55, 1.0),
            );
        }
        Res::Stone => {
            draw_triangle(
                vec2(p.x - s, p.y + s * 0.8),
                vec2(p.x + s, p.y + s * 0.8),
                vec2(p.x, p.y - s),
                Color::new(0.62, 0.62, 0.60, 1.0),
            );
        }
    }
}

fn cost_text(cost: &[u32; 4]) -> String {
    let mut parts = Vec::new();
    let letters = ["F", "W", "G", "S"];
    for i in 0..4 {
        if cost[i] > 0 {
            parts.push(format!("{}{}", cost[i], letters[i]));
        }
    }
    parts.join(" ")
}

fn draw_btn(
    r: Rect,
    title: &str,
    hot: &str,
    cost: &[u32; 4],
    enabled: bool,
    mouse: Vec2,
    clicked: bool,
) -> bool {
    let hover = contains(r, mouse);
    let bg = if !enabled {
        Color::new(0.16, 0.12, 0.09, 1.0)
    } else if hover {
        Color::new(0.32, 0.26, 0.16, 1.0)
    } else {
        Color::new(0.22, 0.18, 0.12, 1.0)
    };
    draw_rectangle(r.x, r.y, r.w, r.h, bg);
    let border = if hover && enabled {
        gold()
    } else {
        Color::new(0.42, 0.35, 0.22, 1.0)
    };
    draw_rectangle_lines(r.x, r.y, r.w, r.h, 1.5, border);

    let fg = if enabled {
        parchment()
    } else {
        Color::new(0.5, 0.45, 0.38, 1.0)
    };
    let s = hud_scale();
    center_text(title, r.x + r.w / 2.0, r.y + 22.0 * s, 15.0 * s, fg);
    draw_text(
        hot,
        r.x + 5.0 * s,
        r.y + 13.0 * s,
        11.0 * s,
        Color::new(0.75, 0.65, 0.4, 1.0),
    );
    if !cost.iter().all(|c| *c == 0) {
        center_text(
            &cost_text(cost),
            r.x + r.w / 2.0,
            r.y + r.h - 7.0 * s,
            11.0 * s,
            if enabled {
                Color::new(0.78, 0.74, 0.62, 1.0)
            } else {
                Color::new(0.6, 0.3, 0.25, 1.0)
            },
        );
    }
    hover && clicked && enabled
}

/// Human-readable reason a command is unavailable, e.g.
/// "Need 75 wood and more housing".
fn why_cannot(p: &Player, cost: &[u32; 4], pop_blocked: bool) -> String {
    let mut parts: Vec<String> = Vec::new();
    for (i, res) in Res::ALL.iter().enumerate() {
        let need = cost[i].saturating_sub(p.amount(*res));
        if need > 0 {
            parts.push(format!("{} {}", need, res.name().to_lowercase()));
        }
    }
    if pop_blocked {
        parts.push("more housing".to_string());
    }
    if parts.is_empty() {
        "not available".to_string()
    } else {
        format!("Need {}", parts.join(" and "))
    }
}

/// Training button: on a refused click it explains what is missing.
fn train_btn(
    actions: &mut Vec<UiAction>,
    g: &Game,
    p: &Player,
    kind: Kind,
    hot: &str,
    r: Rect,
    mouse: Vec2,
    clicked: bool,
) {
    let s = stats(kind);
    let pop_ok = g.population(g.player) + g.queued_pop(g.player) + s.pop <= g.pop_cap(g.player);
    let enabled = p.can_afford(&s.cost) && pop_ok;
    if draw_btn(r, s.name, hot, &s.cost, enabled, mouse, clicked) {
        actions.push(UiAction::Train(kind));
    } else if !enabled && contains(r, mouse) && clicked {
        actions.push(UiAction::Notify(format!(
            "Cannot train {}: {}",
            s.name,
            why_cannot(p, &s.cost, !pop_ok)
        )));
    }
}

/// Build button: on a refused click it explains what is missing.
fn build_btn(
    actions: &mut Vec<UiAction>,
    p: &Player,
    kind: Kind,
    hot: &str,
    r: Rect,
    mouse: Vec2,
    clicked: bool,
) {
    let s = stats(kind);
    let enabled = p.can_afford(&s.cost);
    if draw_btn(r, s.name, hot, &s.cost, enabled, mouse, clicked) {
        actions.push(UiAction::Build(kind));
    } else if !enabled && contains(r, mouse) && clicked {
        actions.push(UiAction::Notify(format!(
            "Cannot build {}: {}",
            s.name,
            why_cannot(p, &s.cost, false)
        )));
    }
}

// ---------------------------------------------------------------------------
// In-game HUD
// ---------------------------------------------------------------------------

pub fn draw_ui(g: &Game, cam: &IsoCamera) -> Vec<UiAction> {
    let mouse: Vec2 = mouse_position().into();
    let clicked = is_mouse_button_released(MouseButton::Left);
    let mut actions = Vec::new();

    draw_top_bar(g, mouse, clicked, &mut actions);
    draw_objective(g);
    draw_notices(g);
    draw_bottom_panel(g, cam, mouse, clicked, &mut actions);

    actions
}

fn draw_objective(g: &Game) {
    let Some(idx) = g.level_id else { return };
    let Some(level) = LEVELS.get(idx) else { return };
    let w = screen_width();
    let s = hud_scale();
    let h = 26.0 * s;
    let y0 = top_bar_h();
    draw_rectangle(0.0, y0, w, h, Color::new(0.05, 0.05, 0.03, 0.62));
    draw_line(
        0.0,
        y0 + h,
        w,
        y0 + h,
        1.0,
        Color::new(0.35, 0.29, 0.15, 0.8),
    );
    hud_text(
        &format!("{}  •  {}", level.name, g.objective_text()),
        14.0 * s,
        y0 + 18.0 * s,
        15.0,
        parchment(),
    );
}

fn draw_top_bar(g: &Game, mouse: Vec2, clicked: bool, actions: &mut Vec<UiAction>) {
    let w = screen_width();
    let s = hud_scale();
    let bar = top_bar_h();
    draw_rectangle(0.0, 0.0, w, bar, Color::new(0.10, 0.08, 0.05, 0.97));
    draw_line(0.0, bar, w, bar, 2.0, Color::new(0.45, 0.36, 0.18, 1.0));

    let p = &g.players[g.player as usize];
    let mut x = 14.0 * s;
    for res in Res::ALL {
        res_icon(res, vec2(x + 7.0 * s, 19.0 * s), 6.0 * s);
        hud_text(
            &p.amount(res).to_string(),
            x + 20.0 * s,
            24.0 * s,
            18.0,
            parchment(),
        );
        x += 88.0 * s;
    }

    let pop = g.population(g.player);
    let cap = g.pop_cap(g.player);
    hud_text(&format!("Pop {pop}/{cap}"), x, 24.0 * s, 18.0, parchment());
    x += 92.0 * s;
    hud_text(p.age.name(), x, 24.0 * s, 18.0, gold());

    // Right side: clock + speed + pause + menu.
    let mut rx = w - 10.0 * s;
    let bw = 30.0 * s;
    let bh = 22.0 * s;
    let by = 7.0 * s;
    let pause_rect = Rect::new(rx - bw, by, bw, bh);
    if small_btn(
        pause_rect,
        if g.paused { ">" } else { "||" },
        g.paused,
        mouse,
        clicked,
    ) {
        actions.push(UiAction::Pause);
    }
    rx -= 36.0 * s;
    let menu_rect = Rect::new(rx - bw, by, bw, bh);
    if small_btn(menu_rect, "", false, mouse, clicked) {
        actions.push(UiAction::Menu);
    }
    for k in 0..3 {
        let ly = menu_rect.y + 7.0 * s + k as f32 * 4.0 * s;
        draw_line(
            menu_rect.x + 9.0 * s,
            ly,
            menu_rect.x + menu_rect.w - 9.0 * s,
            ly,
            1.5,
            parchment(),
        );
    }
    rx -= 36.0 * s;
    for sp in [3.0f32, 2.0, 1.0] {
        let r = Rect::new(rx - 30.0 * s, by, 28.0 * s, bh);
        if small_btn(
            r,
            &format!("{}x", sp as i32),
            (g.speed - sp).abs() < 0.01,
            mouse,
            clicked,
        ) {
            actions.push(UiAction::Speed(sp));
        }
        rx -= 32.0 * s;
    }
    let clock = g.clock();
    let cw = measure_text(&clock, None, (16.0 * s) as u16, 1.0).width;
    hud_text(
        &clock,
        rx - cw - 8.0 * s,
        24.0 * s,
        16.0,
        Color::new(0.75, 0.72, 0.62, 1.0),
    );
}

fn small_btn(r: Rect, label: &str, active: bool, mouse: Vec2, clicked: bool) -> bool {
    let hover = contains(r, mouse);
    let bg = if active {
        Color::new(0.40, 0.32, 0.14, 1.0)
    } else if hover {
        Color::new(0.28, 0.23, 0.14, 1.0)
    } else {
        Color::new(0.18, 0.15, 0.10, 1.0)
    };
    draw_rectangle(r.x, r.y, r.w, r.h, bg);
    draw_rectangle_lines(r.x, r.y, r.w, r.h, 1.0, Color::new(0.45, 0.38, 0.22, 1.0));
    let s = hud_scale();
    center_text(
        label,
        r.x + r.w / 2.0,
        r.y + 16.0 * s,
        14.0 * s,
        parchment(),
    );
    hover && clicked
}

fn draw_notices(g: &Game) {
    let s = hud_scale();
    let mut y = top_bar_h()
        + if g.level_id.is_some() {
            46.0 * s
        } else {
            20.0 * s
        };
    for n in g.notices.iter().rev() {
        let a = (n.ttl / 0.6).min(1.0);
        let w = measure_text(&n.text, None, (16.0 * s) as u16, 1.0).width + 24.0 * s;
        let cx = screen_width() / 2.0;
        draw_rectangle(
            cx - w / 2.0,
            y - 15.0 * s,
            w,
            22.0 * s,
            Color::new(0.05, 0.04, 0.03, 0.75 * a),
        );
        center_text(&n.text, cx, y, 16.0 * s, Color::new(0.95, 0.88, 0.7, a));
        y += 25.0 * s;
    }
}

fn draw_bottom_panel(
    g: &Game,
    cam: &IsoCamera,
    mouse: Vec2,
    clicked: bool,
    actions: &mut Vec<UiAction>,
) {
    let w = screen_width();
    let h = screen_height();
    let s = hud_scale();
    let y0 = h - bottom_h();
    draw_rectangle(0.0, y0, w, bottom_h(), panel());
    draw_line(0.0, y0, w, y0, 2.0, Color::new(0.45, 0.36, 0.18, 1.0));

    draw_selection_info(g, vec2(14.0 * s, y0 + 10.0 * s));

    // Commands.
    let mut bx = 14.0 * s;
    let by = y0 + 78.0 * s;
    let bw = 84.0 * s;
    let bh = 52.0 * s;
    let gap = 6.0 * s;
    let p = &g.players[g.player as usize];

    if let Some(primary) = g.primary_selected() {
        if primary.owner == Some(g.player) {
            match primary.kind {
                Kind::Villager => {
                    for (kind, hot) in [
                        (Kind::House, "Q"),
                        (Kind::Farm, "F"),
                        (Kind::Barracks, "W"),
                        (Kind::TownCenter, "E"),
                        (Kind::WatchTower, "R"),
                        (Kind::Dock, "T"),
                        (Kind::Wall, "G"),
                        (Kind::Gate, "B"),
                        (Kind::Temple, "V"),
                    ] {
                        build_btn(
                            actions,
                            p,
                            kind,
                            hot,
                            Rect::new(bx, by, bw, bh),
                            mouse,
                            clicked,
                        );
                        bx += bw + gap;
                    }
                    if draw_btn(
                        Rect::new(bx, by, bw, bh),
                        "Stop",
                        "X",
                        &[0; 4],
                        true,
                        mouse,
                        clicked,
                    ) {
                        actions.push(UiAction::Stop);
                    }
                }
                Kind::TownCenter => {
                    train_btn(
                        actions,
                        g,
                        p,
                        Kind::Villager,
                        "Q",
                        Rect::new(bx, by, bw, bh),
                        mouse,
                        clicked,
                    );
                    bx += bw + gap;
                    if let Some((cost, next)) = p.next_age() {
                        let label = next.name().replace(" Age", "");
                        let enabled = p.can_afford(&cost) && p.age_target.is_none();
                        if draw_btn(
                            Rect::new(bx, by, bw, bh),
                            &label,
                            "F",
                            &cost,
                            enabled,
                            mouse,
                            clicked,
                        ) {
                            actions.push(UiAction::AdvanceAge);
                        } else if !enabled && contains(Rect::new(bx, by, bw, bh), mouse) && clicked
                        {
                            let why = if p.age_target.is_some() {
                                "Already advancing to the next age".to_string()
                            } else {
                                format!(
                                    "Cannot advance to the {}: {}",
                                    next.name(),
                                    why_cannot(p, &cost, false)
                                )
                            };
                            actions.push(UiAction::Notify(why));
                        }
                    } else {
                        let r = Rect::new(bx, by, bw, bh);
                        draw_btn(r, "Max Age", "F", &[0; 4], false, mouse, clicked);
                        if contains(r, mouse) && clicked {
                            actions.push(UiAction::Notify(
                                "You are already in the Imperial Age".to_string(),
                            ));
                        }
                    }
                    bx += bw + gap;
                }
                Kind::Barracks => {
                    for (kind, hot) in [
                        (Kind::Militia, "Q"),
                        (Kind::Archer, "W"),
                        (Kind::Spearman, "E"),
                        (Kind::Knight, "R"),
                        (Kind::HorseArcher, "T"),
                        (Kind::Chariot, "Y"),
                        (Kind::BatteringRam, "U"),
                        (Kind::Catapult, "I"),
                    ] {
                        train_btn(
                            actions,
                            g,
                            p,
                            kind,
                            hot,
                            Rect::new(bx, by, bw, bh),
                            mouse,
                            clicked,
                        );
                        bx += bw + gap;
                    }
                }
                Kind::Dock => {
                    for (kind, hot) in [(Kind::FishingBoat, "Q"), (Kind::WarShip, "W")] {
                        train_btn(
                            actions,
                            g,
                            p,
                            kind,
                            hot,
                            Rect::new(bx, by, bw, bh),
                            mouse,
                            clicked,
                        );
                        bx += bw + gap;
                    }
                }
                Kind::Temple => {
                    train_btn(
                        actions,
                        g,
                        p,
                        Kind::Preacher,
                        "Q",
                        Rect::new(bx, by, bw, bh),
                        mouse,
                        clicked,
                    );
                    bx += bw + gap;
                }
                _ => {}
            }
            if primary.kind.is_unit() && primary.kind != Kind::Villager {
                if draw_btn(
                    Rect::new(bx, by, bw, bh),
                    "Stop",
                    "X",
                    &[0; 4],
                    true,
                    mouse,
                    clicked,
                ) {
                    actions.push(UiAction::Stop);
                }
            }
        }
    } else {
        hud_text(
            "Left-click to select  •  Drag to box-select  •  Right-click to command",
            16.0 * s,
            by + 22.0 * s,
            17.0,
            Color::new(0.76, 0.72, 0.62, 1.0),
        );
        hud_text(
            "WASD / edge / space-drag pan  •  Wheel to zoom  •  H Town Center  •  . idle villager  •  P pause  •  F1 help",
            16.0 * s,
            by + 46.0 * s,
            15.0,
            Color::new(0.55, 0.52, 0.45, 1.0),
        );
    }

    // Minimap.
    let mm = 150.0f32.min(bottom_h() - 18.0);
    let mmr = Rect::new(w - 14.0 - mm, y0 + (bottom_h() - mm) / 2.0, mm, mm);
    if let Some(pos) = draw_minimap(g, cam, mmr, mouse, clicked) {
        actions.push(UiAction::JumpCamera(pos));
    }
}

fn draw_selection_info(g: &Game, pos: Vec2) {
    let s = hud_scale();
    let sel = g.selected_entities();
    if sel.is_empty() {
        hud_text(
            "Nothing selected",
            pos.x,
            pos.y + 18.0 * s,
            20.0,
            parchment(),
        );
        return;
    }
    let first = sel[0];
    let name = if sel.len() > 1 {
        format!("{}  x{}", stats(first.kind).name, sel.len())
    } else {
        stats(first.kind).name.to_string()
    };
    hud_text(&name, pos.x, pos.y + 18.0 * s, 20.0, parchment());

    let owner_txt = match first.owner {
        Some(o) if o == g.player => "Your empire".to_string(),
        Some(_) => "Enemy".to_string(),
        None => "Resource".to_string(),
    };
    hud_text(
        &owner_txt,
        pos.x + 220.0 * s,
        pos.y + 18.0 * s,
        15.0,
        Color::new(0.7, 0.66, 0.55, 1.0),
    );

    if first.kind.is_resource() {
        let res = first
            .kind
            .resource()
            .map(|r| r.name())
            .unwrap_or("Resource");
        hud_text(
            &format!("{} remaining: {}", res, first.amount),
            pos.x,
            pos.y + 40.0 * s,
            15.0,
            Color::new(0.8, 0.78, 0.66, 1.0),
        );
    } else {
        // HP bar.
        let f = first.hp_frac();
        draw_rectangle(
            pos.x,
            pos.y + 28.0 * s,
            190.0 * s,
            10.0 * s,
            Color::new(0.05, 0.04, 0.03, 1.0),
        );
        draw_rectangle(
            pos.x,
            pos.y + 28.0 * s,
            190.0 * s * f,
            10.0 * s,
            if f > 0.6 {
                Color::new(0.35, 0.75, 0.32, 1.0)
            } else if f > 0.3 {
                Color::new(0.9, 0.7, 0.25, 1.0)
            } else {
                Color::new(0.85, 0.25, 0.2, 1.0)
            },
        );
        hud_text(
            &format!("{:.0} / {:.0}", first.hp, first.max_hp),
            pos.x + 198.0 * s,
            pos.y + 38.0 * s,
            13.0,
            Color::new(0.8, 0.78, 0.68, 1.0),
        );
        if first.carry > 0 {
            if let Some(res) = first.carry_res {
                res_icon(res, vec2(pos.x + 260.0 * s, pos.y + 33.0 * s), 5.0 * s);
                hud_text(
                    &format!("Carrying {}", first.carry),
                    pos.x + 272.0 * s,
                    pos.y + 38.0 * s,
                    13.0,
                    Color::new(0.8, 0.78, 0.68, 1.0),
                );
            }
        }
        if first.owner == Some(g.player) && first.is_complete_building() && first.hp < first.max_hp
        {
            hud_text(
                "Right-click with villagers to repair",
                pos.x,
                pos.y + 58.0 * s,
                12.0,
                Color::new(0.72, 0.68, 0.55, 1.0),
            );
        }
        // Production queue.
        if !first.queue.is_empty() {
            let mut qx = pos.x + 330.0 * s;
            for q in &first.queue {
                let r = Rect::new(qx, pos.y + 24.0 * s, 22.0 * s, 22.0 * s);
                draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.12, 0.10, 0.07, 1.0));
                draw_rectangle_lines(r.x, r.y, r.w, r.h, 1.0, Color::new(0.5, 0.4, 0.2, 1.0));
                let prog = 1.0 - (q.remaining / q.total).clamp(0.0, 1.0);
                draw_rectangle(r.x, r.y + r.h - 4.0 * s, r.w * prog, 4.0 * s, gold());
                center_text(
                    &stats(q.kind).name.chars().next().unwrap_or('?').to_string(),
                    r.x + r.w / 2.0,
                    r.y + 16.0 * s,
                    13.0 * s,
                    parchment(),
                );
                qx += 26.0 * s;
            }
        }
    }

    // Age progress.
    let p = &g.players[g.player as usize];
    if let Some(target) = p.age_target {
        let f = (p.age_elapsed / p.age_total).clamp(0.0, 1.0);
        draw_rectangle(
            pos.x,
            pos.y + 44.0 * s,
            190.0 * s,
            6.0 * s,
            Color::new(0.05, 0.04, 0.03, 1.0),
        );
        draw_rectangle(pos.x, pos.y + 44.0 * s, 190.0 * s * f, 6.0 * s, gold());
        hud_text(
            &format!("Advancing to {}…", target.name()),
            pos.x + 198.0 * s,
            pos.y + 51.0 * s,
            13.0,
            gold(),
        );
    }
}

fn draw_minimap(g: &Game, cam: &IsoCamera, r: Rect, mouse: Vec2, clicked: bool) -> Option<Vec2> {
    draw_rectangle(
        r.x - 3.0,
        r.y - 3.0,
        r.w + 6.0,
        r.h + 6.0,
        Color::new(0.05, 0.04, 0.03, 1.0),
    );
    draw_rectangle_lines(
        r.x - 3.0,
        r.y - 3.0,
        r.w + 6.0,
        r.h + 6.0,
        1.5,
        Color::new(0.45, 0.36, 0.18, 1.0),
    );
    let cw = r.w / MAP_W as f32;
    let ch = r.h / MAP_H as f32;
    for y in 0..MAP_H {
        for x in 0..MAP_W {
            let explored = g.tile_explored(x, y);
            let visible = g.tile_visible(x, y);
            let col = if !explored {
                Color::new(0.02, 0.02, 0.02, 1.0)
            } else {
                let base = match g.map.get(x, y) {
                    crate::map::Terrain::Grass => Color::new(0.20, 0.32, 0.18, 1.0),
                    crate::map::Terrain::Dirt => Color::new(0.30, 0.26, 0.18, 1.0),
                    crate::map::Terrain::Water => Color::new(0.12, 0.24, 0.36, 1.0),
                };
                if visible {
                    base
                } else {
                    Color::new(base.r * 0.55, base.g * 0.55, base.b * 0.55, 1.0)
                }
            };
            draw_rectangle(
                r.x + x as f32 * cw,
                r.y + y as f32 * ch,
                cw + 0.4,
                ch + 0.4,
                col,
            );
        }
    }
    for e in &g.entities {
        if e.dead {
            continue;
        }
        let seen = e.owner == Some(g.player) || g.visible_at_pos(e.pos);
        if !seen && !g.tile_explored(e.pos.x as i32, e.pos.y as i32) {
            continue;
        }
        let px = r.x + e.pos.x / MAP_W as f32 * r.w;
        let py = r.y + e.pos.y / MAP_H as f32 * r.h;
        let (col, sz) = if let Some(o) = e.owner {
            (player_color(o), 2.2)
        } else if e.kind.is_resource() {
            (e.kind.resource().map(|x| x.color()).unwrap_or(gray()), 1.0)
        } else {
            (gray(), 1.0)
        };
        if seen || g.tile_explored(e.pos.x as i32, e.pos.y as i32) {
            draw_rectangle(px - sz / 2.0, py - sz / 2.0, sz, sz, col);
        }
    }

    // Viewport rectangle.
    let a = cam.screen_to_world(vec2(0.0, 0.0));
    let b = cam.screen_to_world(cam.viewport);
    let min = vec2(
        a.x.min(b.x).clamp(0.0, MAP_W as f32),
        a.y.min(b.y).clamp(0.0, MAP_H as f32),
    );
    let max = vec2(
        a.x.max(b.x).clamp(0.0, MAP_W as f32),
        a.y.max(b.y).clamp(0.0, MAP_H as f32),
    );
    draw_rectangle_lines(
        r.x + min.x / MAP_W as f32 * r.w,
        r.y + min.y / MAP_H as f32 * r.h,
        (max.x - min.x) / MAP_W as f32 * r.w,
        (max.y - min.y) / MAP_H as f32 * r.h,
        1.2,
        Color::new(0.95, 0.92, 0.8, 0.85),
    );

    if contains(r, mouse) && clicked {
        return Some(vec2(
            (mouse.x - r.x) / r.w * MAP_W as f32,
            (mouse.y - r.y) / r.h * MAP_H as f32,
        ));
    }
    None
}

fn gray() -> Color {
    Color::new(0.55, 0.55, 0.5, 1.0)
}

// ---------------------------------------------------------------------------
// Menus & overlays
// ---------------------------------------------------------------------------

pub fn draw_menu() -> MenuChoice {
    let w = screen_width();
    let h = screen_height();
    menu_background(w, h);

    center_text("AGE OF RUST", w / 2.0, h * 0.28, 86.0, gold());
    center_text(
        "A real-time strategy homage to Age of Empires, written in Rust",
        w / 2.0,
        h * 0.28 + 42.0,
        22.0,
        parchment(),
    );

    let mouse: Vec2 = mouse_position().into();
    let clicked = is_mouse_button_released(MouseButton::Left);
    let mut choice = MenuChoice::None;

    let campaign = Rect::new(w / 2.0 - 130.0, h * 0.42, 260.0, 56.0);
    let skirmish = Rect::new(w / 2.0 - 130.0, h * 0.42 + 74.0, 260.0, 56.0);
    let load = Rect::new(w / 2.0 - 130.0, h * 0.42 + 148.0, 260.0, 56.0);
    if big_button(campaign, "CAMPAIGN", mouse, clicked) {
        choice = MenuChoice::Campaign;
    }
    if big_button(skirmish, "SKIRMISH", mouse, clicked) {
        choice = MenuChoice::Skirmish;
    }
    if big_button(load, "LOAD GAME", mouse, clicked) {
        choice = MenuChoice::LoadGame;
    }
    center_text(
        &format!(
            "{} campaign levels  •  skirmish on a random map  •  saved games",
            LEVELS.len()
        ),
        w / 2.0,
        h * 0.42 + 232.0,
        16.0,
        Color::new(0.7, 0.67, 0.56, 1.0),
    );

    let lines = [
        "Left-click select  •  drag box-select  •  right-click move / gather / attack",
        "WASD / edge / space-drag pan  •  mouse wheel zoom  •  H Town Center  •  . idle villager",
        "P pause  •  M mute  •  F5 / F9 save & load  •  F1 controls",
    ];
    for (i, l) in lines.iter().enumerate() {
        center_text(
            l,
            w / 2.0,
            h * 0.74 + i as f32 * 24.0,
            15.0,
            Color::new(0.62, 0.60, 0.50, 1.0),
        );
    }

    if is_key_pressed(KeyCode::Enter) {
        choice = MenuChoice::Campaign;
    }
    choice
}

fn menu_background(w: f32, h: f32) {
    clear_background(Color::new(0.05, 0.09, 0.06, 1.0));
    let cols = (w / 64.0) as i32 + 3;
    let rows = (h / 32.0) as i32 + 2;
    for y in 0..rows {
        for x in -2..cols {
            let p = vec2(x as f32 * 64.0, y as f32 * 32.0 + 10.0);
            let c = if (x + y) % 5 == 0 {
                Color::new(0.08, 0.14, 0.08, 1.0)
            } else {
                Color::new(0.06, 0.11, 0.06, 1.0)
            };
            draw_diamond(p, 32.0, 16.0, c);
        }
    }
    draw_rectangle(0.0, 0.0, w, h, Color::new(0.02, 0.05, 0.03, 0.55));
}

fn big_button(r: Rect, label: &str, mouse: Vec2, clicked: bool) -> bool {
    let hover = contains(r, mouse);
    draw_rectangle(
        r.x,
        r.y,
        r.w,
        r.h,
        if hover {
            Color::new(0.42, 0.33, 0.14, 1.0)
        } else {
            Color::new(0.26, 0.21, 0.11, 1.0)
        },
    );
    draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, gold());
    center_text(label, r.x + r.w / 2.0, r.y + 38.0, 28.0, parchment());
    hover && clicked
}

fn small_text_button(r: Rect, label: &str, mouse: Vec2, clicked: bool) -> bool {
    let hover = contains(r, mouse);
    draw_rectangle(
        r.x,
        r.y,
        r.w,
        r.h,
        if hover {
            Color::new(0.36, 0.29, 0.14, 1.0)
        } else {
            Color::new(0.20, 0.17, 0.10, 1.0)
        },
    );
    draw_rectangle_lines(r.x, r.y, r.w, r.h, 1.5, Color::new(0.5, 0.42, 0.22, 1.0));
    center_text(
        label,
        r.x + r.w / 2.0,
        r.y + r.h / 2.0 + 6.0,
        17.0,
        parchment(),
    );
    hover && clicked
}

pub fn draw_level_select(progress: &CampaignProgress) -> LevelChoice {
    let w = screen_width();
    let h = screen_height();
    menu_background(w, h);
    center_text("CAMPAIGN", w / 2.0, h * 0.09, 46.0, gold());
    center_text(
        "Choose a mission",
        w / 2.0,
        h * 0.09 + 28.0,
        17.0,
        parchment(),
    );

    let mouse: Vec2 = mouse_position().into();
    let clicked = is_mouse_button_released(MouseButton::Left);

    let panel_w = (w - 120.0).min(880.0);
    let x0 = (w - panel_w) / 2.0;
    let top = h * 0.20;
    let row_h = ((h * 0.66) / LEVELS.len() as f32).min(86.0);

    for (i, level) in LEVELS.iter().enumerate() {
        let r = Rect::new(x0, top + i as f32 * row_h, panel_w, row_h - 10.0);
        let unlocked = progress.is_unlocked(i);
        let done = progress.is_completed(i);
        let hover = contains(r, mouse) && unlocked;

        draw_rectangle(
            r.x,
            r.y,
            r.w,
            r.h,
            if hover {
                Color::new(0.24, 0.20, 0.11, 1.0)
            } else if unlocked {
                Color::new(0.15, 0.13, 0.09, 0.97)
            } else {
                Color::new(0.10, 0.09, 0.07, 0.92)
            },
        );
        draw_rectangle_lines(
            r.x,
            r.y,
            r.w,
            r.h,
            1.5,
            if done {
                gold()
            } else if unlocked {
                Color::new(0.42, 0.35, 0.20, 1.0)
            } else {
                Color::new(0.22, 0.20, 0.16, 1.0)
            },
        );

        center_text(
            &format!("{:02}", i + 1),
            r.x + 32.0,
            r.y + r.h / 2.0 + 8.0,
            24.0,
            if unlocked {
                gold()
            } else {
                Color::new(0.4, 0.38, 0.32, 1.0)
            },
        );
        draw_text(
            level.name,
            r.x + 66.0,
            r.y + 28.0,
            21.0,
            if unlocked {
                parchment()
            } else {
                Color::new(0.45, 0.42, 0.36, 1.0)
            },
        );
        draw_text(
            level.desc,
            r.x + 66.0,
            r.y + 50.0,
            14.0,
            if unlocked {
                Color::new(0.7, 0.67, 0.56, 1.0)
            } else {
                Color::new(0.4, 0.38, 0.33, 1.0)
            },
        );

        let status = if done {
            "COMPLETED"
        } else if unlocked {
            "PLAY  >"
        } else {
            "LOCKED"
        };
        let sw = measure_text(status, None, 15, 1.0).width;
        draw_text(
            status,
            r.x + r.w - 20.0 - sw,
            r.y + r.h / 2.0 + 5.0,
            15.0,
            if done {
                gold()
            } else if unlocked {
                Color::new(0.6, 0.85, 0.5, 1.0)
            } else {
                Color::new(0.4, 0.38, 0.33, 1.0)
            },
        );

        if hover && clicked {
            return LevelChoice::Start(i);
        }
    }

    let back = Rect::new(x0, h - 52.0, 130.0, 34.0);
    if small_text_button(back, "< BACK", mouse, clicked) {
        return LevelChoice::Back;
    }
    if is_key_pressed(KeyCode::Escape) {
        return LevelChoice::Back;
    }
    LevelChoice::None
}

pub fn draw_map_select(selected_diff: Difficulty, opponents: u32) -> MapChoice {
    let w = screen_width();
    let h = screen_height();
    menu_background(w, h);
    center_text("SKIRMISH", w / 2.0, h * 0.09, 46.0, gold());
    center_text("Choose a map", w / 2.0, h * 0.09 + 28.0, 17.0, parchment());
    center_text(selected_diff.desc(), w / 2.0, h * 0.09 + 52.0, 15.0, gray());

    let mouse: Vec2 = mouse_position().into();
    let clicked = is_mouse_button_released(MouseButton::Left);

    let panel_w = (w - 120.0).min(880.0);
    let x0 = (w - panel_w) / 2.0;
    let top = h * 0.20;
    let row_h = ((h * 0.66) / MapKind::ALL.len() as f32).min(96.0);

    for (i, kind) in MapKind::ALL.iter().enumerate() {
        let r = Rect::new(x0, top + i as f32 * row_h, panel_w, row_h - 10.0);
        let hover = contains(r, mouse);
        draw_rectangle(
            r.x,
            r.y,
            r.w,
            r.h,
            if hover {
                Color::new(0.24, 0.20, 0.11, 1.0)
            } else {
                Color::new(0.15, 0.13, 0.09, 0.97)
            },
        );
        draw_rectangle_lines(
            r.x,
            r.y,
            r.w,
            r.h,
            1.5,
            if hover {
                gold()
            } else {
                Color::new(0.42, 0.35, 0.20, 1.0)
            },
        );
        draw_text(kind.name(), r.x + 26.0, r.y + 30.0, 22.0, parchment());
        draw_text(
            kind.desc(),
            r.x + 26.0,
            r.y + 56.0,
            15.0,
            Color::new(0.7, 0.67, 0.56, 1.0),
        );
        let label = "SET SAIL >";
        let lw = measure_text(label, None, 15, 1.0).width;
        draw_text(
            label,
            r.x + r.w - 20.0 - lw,
            r.y + r.h / 2.0 + 5.0,
            15.0,
            Color::new(0.6, 0.85, 0.5, 1.0),
        );
        if hover && clicked {
            return MapChoice::Start(*kind);
        }
    }

    let back = Rect::new(x0, h - 52.0, 130.0, 34.0);
    if small_text_button(back, "< BACK", mouse, clicked) {
        return MapChoice::Back;
    }

    // Opponent count picker.
    center_text("Computer opponents", w / 2.0, h - 112.0, 14.0, gray());
    let ow = 56.0;
    let oh = 28.0;
    let ogap = 8.0;
    let ox = (w - (ow * 3.0 + ogap * 2.0)) / 2.0;
    for k in 1..=3u32 {
        let r = Rect::new(ox + (k - 1) as f32 * (ow + ogap), h - 104.0, ow, oh);
        let hover = contains(r, mouse);
        let sel = k == opponents;
        draw_rectangle(
            r.x,
            r.y,
            r.w,
            r.h,
            if sel {
                Color::new(0.40, 0.32, 0.14, 1.0)
            } else if hover {
                Color::new(0.28, 0.23, 0.14, 1.0)
            } else {
                Color::new(0.18, 0.15, 0.10, 1.0)
            },
        );
        draw_rectangle_lines(
            r.x,
            r.y,
            r.w,
            r.h,
            1.5,
            if sel {
                gold()
            } else {
                Color::new(0.45, 0.38, 0.22, 1.0)
            },
        );
        center_text(
            &k.to_string(),
            r.x + r.w / 2.0,
            r.y + 20.0,
            16.0,
            if sel { gold() } else { parchment() },
        );
        if hover && clicked {
            return MapChoice::Opponents(k);
        }
    }

    // Difficulty picker.
    let dw = 108.0;
    let dh = 34.0;
    let dgap = 8.0;
    let n = Difficulty::ALL.len() as f32;
    let dx = (w - (dw * n + dgap * (n - 1.0))) / 2.0;
    for (i, d) in Difficulty::ALL.iter().enumerate() {
        let r = Rect::new(dx + i as f32 * (dw + dgap), h - 52.0, dw, dh);
        let hover = contains(r, mouse);
        let sel = *d == selected_diff;
        draw_rectangle(
            r.x,
            r.y,
            r.w,
            r.h,
            if sel {
                Color::new(0.40, 0.32, 0.14, 1.0)
            } else if hover {
                Color::new(0.28, 0.23, 0.14, 1.0)
            } else {
                Color::new(0.18, 0.15, 0.10, 1.0)
            },
        );
        draw_rectangle_lines(
            r.x,
            r.y,
            r.w,
            r.h,
            1.5,
            if sel {
                gold()
            } else {
                Color::new(0.45, 0.38, 0.22, 1.0)
            },
        );
        center_text(
            d.name(),
            r.x + r.w / 2.0,
            r.y + 22.0,
            15.0,
            if sel { gold() } else { parchment() },
        );
        if hover && clicked {
            return MapChoice::Difficulty(*d);
        }
    }

    if is_key_pressed(KeyCode::Escape) {
        return MapChoice::Back;
    }
    MapChoice::None
}

pub fn draw_saves_menu(entries: &[SaveEntry]) -> SavesChoice {
    let w = screen_width();
    let h = screen_height();
    menu_background(w, h);
    center_text("SAVED GAMES", w / 2.0, h * 0.09, 46.0, gold());
    center_text(
        "Choose a save to load",
        w / 2.0,
        h * 0.09 + 28.0,
        17.0,
        parchment(),
    );

    let mouse: Vec2 = mouse_position().into();
    let clicked = is_mouse_button_released(MouseButton::Left);

    let panel_w = (w - 120.0).min(880.0);
    let x0 = (w - panel_w) / 2.0;
    let top = h * 0.20;
    let row_h = 72.0;
    let max_rows = (((h - top - 80.0) / row_h) as usize).max(1);

    if entries.is_empty() {
        center_text("No saved games yet", w / 2.0, h * 0.36, 26.0, parchment());
        center_text(
            "Press F5 (or Cmd+S) during a game to save one.",
            w / 2.0,
            h * 0.36 + 34.0,
            16.0,
            gray(),
        );
    }

    for (i, e) in entries.iter().take(max_rows).enumerate() {
        let r = Rect::new(x0, top + i as f32 * row_h, panel_w, row_h - 10.0);
        let hover = contains(r, mouse);
        draw_rectangle(
            r.x,
            r.y,
            r.w,
            r.h,
            if hover {
                Color::new(0.24, 0.20, 0.11, 1.0)
            } else {
                Color::new(0.15, 0.13, 0.09, 0.97)
            },
        );
        draw_rectangle_lines(
            r.x,
            r.y,
            r.w,
            r.h,
            1.5,
            if hover {
                gold()
            } else {
                Color::new(0.42, 0.35, 0.20, 1.0)
            },
        );
        draw_text(&e.summary, r.x + 20.0, r.y + 26.0, 20.0, parchment());
        draw_text(&e.detail, r.x + 20.0, r.y + 48.0, 14.0, gray());
        let label = "LOAD >";
        let lw = measure_text(label, None, 15, 1.0).width;
        draw_text(
            label,
            r.x + r.w - 20.0 - lw,
            r.y + r.h / 2.0 + 5.0,
            15.0,
            Color::new(0.6, 0.85, 0.5, 1.0),
        );
        if hover && clicked {
            return SavesChoice::Load(i);
        }
    }

    let back = Rect::new(x0, h - 52.0, 130.0, 34.0);
    if small_text_button(back, "< BACK", mouse, clicked) {
        return SavesChoice::Back;
    }
    if is_key_pressed(KeyCode::Escape) {
        return SavesChoice::Back;
    }
    SavesChoice::None
}

pub fn draw_outcome(g: &Game, can_next: bool) -> OutcomeChoice {
    let w = screen_width();
    let h = screen_height();
    draw_rectangle(0.0, 0.0, w, h, Color::new(0.0, 0.0, 0.0, 0.62));
    let (title, col) = match g.outcome {
        Some(Outcome::Victory) => ("VICTORY", gold()),
        Some(Outcome::Defeat) => ("DEFEAT", Color::new(0.9, 0.3, 0.25, 1.0)),
        None => return OutcomeChoice::None,
    };
    center_text(title, w / 2.0, h * 0.34, 80.0, col);
    let level_name = g
        .level_id
        .and_then(|i| LEVELS.get(i))
        .map(|l| l.name)
        .unwrap_or("Skirmish");
    center_text(level_name, w / 2.0, h * 0.34 + 38.0, 22.0, parchment());
    center_text(
        &format!(
            "Game time {}  •  Units lost {}  •  Enemies slain {}",
            g.clock(),
            g.losses,
            g.kills
        ),
        w / 2.0,
        h * 0.34 + 68.0,
        18.0,
        parchment(),
    );

    let mouse: Vec2 = mouse_position().into();
    let clicked = is_mouse_button_released(MouseButton::Left);

    let mut labels: Vec<(&str, OutcomeChoice)> = vec![("REPLAY", OutcomeChoice::Replay)];
    if g.outcome == Some(Outcome::Victory) && can_next {
        labels.push(("NEXT LEVEL", OutcomeChoice::Next));
    }
    labels.push((
        if g.level_id.is_some() {
            "LEVEL SELECT"
        } else {
            "MAIN MENU"
        },
        OutcomeChoice::Menu,
    ));

    let bw = 178.0;
    let gap = 14.0;
    let total = labels.len() as f32 * bw + (labels.len() - 1) as f32 * gap;
    let mut x = w / 2.0 - total / 2.0;
    let y = h * 0.56;
    let mut picked = OutcomeChoice::None;
    for (label, choice) in labels {
        let r = Rect::new(x, y, bw, 50.0);
        if small_text_button(r, label, mouse, clicked) {
            picked = choice;
        }
        x += bw + gap;
    }

    if is_key_pressed(KeyCode::R) {
        picked = OutcomeChoice::Replay;
    }
    if can_next && is_key_pressed(KeyCode::N) {
        picked = OutcomeChoice::Next;
    }
    if is_key_pressed(KeyCode::Escape) {
        picked = OutcomeChoice::Menu;
    }
    picked
}

pub fn draw_paused() {
    let w = screen_width();
    let h = screen_height();
    draw_rectangle(0.0, 0.0, w, h, Color::new(0.0, 0.0, 0.0, 0.45));
    center_text("PAUSED", w / 2.0, h / 2.0, 56.0, gold());
    center_text(
        "Press P to resume",
        w / 2.0,
        h / 2.0 + 36.0,
        20.0,
        parchment(),
    );
}

/// In-game Escape menu: resume, load a saved game (with the save list) or
/// inspect the player's stats.
pub fn draw_escape_menu(g: &Game, entries: &[SaveEntry], view: EscapeView) -> EscapeChoice {
    let w = screen_width();
    let h = screen_height();
    draw_rectangle(0.0, 0.0, w, h, Color::new(0.0, 0.0, 0.0, 0.62));
    let mouse: Vec2 = mouse_position().into();
    let clicked = is_mouse_button_released(MouseButton::Left);
    let mission = g
        .level_id
        .and_then(|i| LEVELS.get(i))
        .map(|l| l.name)
        .unwrap_or("Skirmish");

    match view {
        EscapeView::Main => {
            let pw = 360.0;
            let ph = 454.0;
            let x = (w - pw) / 2.0;
            let y = (h - ph) / 2.0;
            draw_rectangle(x, y, pw, ph, Color::new(0.09, 0.08, 0.06, 0.98));
            draw_rectangle_lines(x, y, pw, ph, 2.0, gold());
            center_text("GAME MENU", w / 2.0, y + 48.0, 32.0, gold());
            center_text(
                &format!("{mission}  •  {}", g.clock()),
                w / 2.0,
                y + 74.0,
                16.0,
                gray(),
            );

            let mut choice = EscapeChoice::None;
            let bw = pw - 72.0;
            let bh = 48.0;
            let mut by = y + 102.0;
            let buttons = [
                ("RESUME", EscapeChoice::Resume),
                ("SAVE GAME", EscapeChoice::Save),
                ("LOAD GAME", EscapeChoice::OpenSaves),
                ("STATS", EscapeChoice::OpenStats),
                ("MAIN MENU", EscapeChoice::MainMenu),
            ];
            for (label, c) in buttons {
                if big_button(Rect::new(x + 36.0, by, bw, bh), label, mouse, clicked) {
                    choice = c;
                }
                by += bh + 10.0;
            }
            center_text("Esc resumes", w / 2.0, y + ph - 18.0, 14.0, gray());
            choice
        }
        EscapeView::Saves => {
            let pw = (w - 80.0).min(760.0);
            let ph = (h - 80.0).min(560.0);
            let x = (w - pw) / 2.0;
            let y = (h - ph) / 2.0;
            draw_rectangle(x, y, pw, ph, Color::new(0.09, 0.08, 0.06, 0.98));
            draw_rectangle_lines(x, y, pw, ph, 2.0, gold());
            center_text("SAVED GAMES", w / 2.0, y + 44.0, 30.0, gold());

            let top = y + 72.0;
            let row_h = 64.0;
            let max_rows = (((ph - 150.0) / row_h) as usize).max(1);
            if entries.is_empty() {
                center_text("No saved games yet", w / 2.0, top + 42.0, 22.0, parchment());
                center_text(
                    "Use SAVE GAME in the game menu (or F5) to save one.",
                    w / 2.0,
                    top + 72.0,
                    15.0,
                    gray(),
                );
            }
            for (i, e) in entries.iter().take(max_rows).enumerate() {
                let r = Rect::new(x + 24.0, top + i as f32 * row_h, pw - 48.0, row_h - 8.0);
                let hover = contains(r, mouse);
                draw_rectangle(
                    r.x,
                    r.y,
                    r.w,
                    r.h,
                    if hover {
                        Color::new(0.24, 0.20, 0.11, 1.0)
                    } else {
                        Color::new(0.15, 0.13, 0.09, 0.97)
                    },
                );
                draw_rectangle_lines(
                    r.x,
                    r.y,
                    r.w,
                    r.h,
                    1.5,
                    if hover {
                        gold()
                    } else {
                        Color::new(0.42, 0.35, 0.20, 1.0)
                    },
                );
                draw_text(&e.summary, r.x + 16.0, r.y + 24.0, 18.0, parchment());
                draw_text(&e.detail, r.x + 16.0, r.y + 44.0, 13.0, gray());
                let label = "LOAD >";
                let lw = measure_text(label, None, 15, 1.0).width;
                draw_text(
                    label,
                    r.x + r.w - 16.0 - lw,
                    r.y + r.h / 2.0 + 5.0,
                    15.0,
                    Color::new(0.6, 0.85, 0.5, 1.0),
                );
                if hover && clicked {
                    return EscapeChoice::Load(i);
                }
            }

            let back = Rect::new(x + 24.0, y + ph - 48.0, 130.0, 32.0);
            if small_text_button(back, "< BACK", mouse, clicked) {
                return EscapeChoice::Back;
            }
            EscapeChoice::None
        }
        EscapeView::Stats => {
            let pw = (w - 80.0).min(540.0);
            let ph = (h - 80.0).min(560.0);
            let x = (w - pw) / 2.0;
            let y = (h - ph) / 2.0;
            draw_rectangle(x, y, pw, ph, Color::new(0.09, 0.08, 0.06, 0.98));
            draw_rectangle_lines(x, y, pw, ph, 2.0, gold());
            center_text("STATS", w / 2.0, y + 44.0, 30.0, gold());

            let p = &g.players[g.player as usize];
            let villagers = g.count_kind(g.player, Kind::Villager);
            let army = g
                .entities
                .iter()
                .filter(|e| !e.dead && e.owner == Some(g.player) && e.kind.is_military())
                .count();
            let buildings = g
                .entities
                .iter()
                .filter(|e| {
                    !e.dead
                        && e.owner == Some(g.player)
                        && e.kind.is_building()
                        && !e.is_foundation()
                })
                .count();
            let rows = [
                ("Game time", g.clock()),
                ("Mission", mission.to_string()),
                ("Age", p.age.name().to_string()),
                (
                    "Population",
                    format!("{} / {}", g.population(g.player), g.pop_cap(g.player)),
                ),
                ("Villagers", villagers.to_string()),
                ("Army", army.to_string()),
                ("Buildings", buildings.to_string()),
                (
                    "Food / Wood",
                    format!("{} / {}", p.amount(Res::Food), p.amount(Res::Wood)),
                ),
                (
                    "Gold / Stone",
                    format!("{} / {}", p.amount(Res::Gold), p.amount(Res::Stone)),
                ),
                ("Units lost", g.losses.to_string()),
                ("Enemies slain", g.kills.to_string()),
            ];
            let mut ry = y + 90.0;
            for (label, value) in rows {
                draw_text(label, x + 36.0, ry, 17.0, gray());
                let vw = measure_text(&value, None, 17, 1.0).width;
                draw_text(&value, x + pw - 36.0 - vw, ry, 17.0, parchment());
                ry += 31.0;
            }

            let back = Rect::new(x + 24.0, y + ph - 48.0, 130.0, 32.0);
            if small_text_button(back, "< BACK", mouse, clicked) {
                return EscapeChoice::Back;
            }
            EscapeChoice::None
        }
    }
}

pub fn draw_help() {
    let w = screen_width();
    let h = screen_height();
    let r = Rect::new(w / 2.0 - 340.0, 18.0, 680.0, (h - 36.0).min(720.0));
    draw_rectangle(0.0, 0.0, w, h, Color::new(0.0, 0.0, 0.0, 0.55));
    draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.09, 0.08, 0.06, 0.98));
    draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, gold());
    center_text("CONTROLS", w / 2.0, r.y + 40.0, 30.0, gold());
    let lines = [
        "Left click            select unit / building",
        "Double click          select all of that type on screen",
        "Drag                  box-select your units",
        "Right click           move, gather, attack, build, repair, set rally",
        "Shift + click         add to selection",
        "Ctrl/ Cmd + 1-9       assign control group",
        "1-9 (tap twice)       select group (and jump camera)",
        "WASD / arrows / edge  pan camera",
        "Shift + WASD/arrows   pan faster",
        "Ctrl + = / Ctrl + -   HUD text size",
        "Space + drag          pan the map",
        "Mouse wheel           zoom",
        "H                     select all Town Centers",
        ".                     cycle idle villagers",
        "Q / W / E / R         command-panel hotkeys",
        "A then click          attack-move with soldiers",
        "X                     stop selected units",
        "P                     pause      M  mute      Esc  menu      F1  this help",
        "F5 / F9               save / load game  (also Cmd/Ctrl+S / O)",
        "Esc                   cancel placement / clear selection",
        "",
        "Villagers gather food from berries, wood from trees,",
        "gold and stone from mines, and drop it at the Town Center.",
        "Build houses for population, barracks for soldiers, and",
        "watch towers to defend; advance through the ages to",
        "strengthen your army. Rally a Town Center onto a resource",
        "and new villagers start gathering it. Damaged buildings can",
        "be repaired: select a villager and right-click the building",
        "(costs wood, half the building's original price per full repair).",
        "",
        "Complete the mission objective to win.",
        "If your Town Center is destroyed, you are defeated.",
    ];
    let mut y = r.y + 74.0;
    for l in lines {
        draw_text(l, r.x + 40.0, y, 16.0, parchment());
        y += 21.0;
    }
    center_text(
        "Press F1 or Esc to close",
        w / 2.0,
        r.y + r.h - 18.0,
        14.0,
        Color::new(0.7, 0.66, 0.55, 1.0),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hud_scale_is_clamped_and_roundtrips() {
        set_hud_scale(1.3);
        assert!((hud_scale() - 1.3).abs() < 0.01);
        assert!((top_bar_h() - 36.0 * 1.3).abs() < 0.1);
        set_hud_scale(2.0);
        assert!((hud_scale() - 1.5).abs() < 0.01);
        set_hud_scale(0.1);
        assert!((hud_scale() - 1.0).abs() < 0.01);
        set_hud_scale(1.0);
    }
}
