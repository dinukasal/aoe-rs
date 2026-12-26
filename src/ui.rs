//! HUD, menus and overlays.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use macroquad::prelude::*;

use crate::ai::Difficulty;
use crate::entity::*;
use crate::game::{Game, HOLD_TIME, MapKind, Outcome, SaveEntry, player_name};
use crate::levels::{CampaignProgress, LEVELS, Level};
use crate::net;
use crate::player::{Civ, Player, TRADE_LOT, Tech};
use crate::model::alpha;
use crate::util::{
    Camera as IsoCamera, MAP_H, MAP_W, draw_diamond, gold, panel, parchment, player_color,
};

#[derive(Clone, Debug)]
pub enum UiAction {
    Train(Kind),
    Build(Kind),
    AdvanceAge,
    Research(Tech),
    /// Buy (true) or sell one lot of a resource at the Market.
    Trade(Res, bool),
    Stop,
    /// Destroy the selection, or cancel it if it is still being built.
    Delete,
    /// Lock or unlock the selected gates.
    LockGate,
    Speed(f32),
    Pause,
    Menu,
    Help,
    JumpCamera(Vec2),
    /// Multiply the camera zoom by this factor (about the visible map centre).
    Zoom(f32),
    /// Show a notice in the HUD (e.g. why a command was refused).
    Notify(String),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MenuChoice {
    None,
    Campaign,
    Skirmish,
    Multiplayer,
    LoadGame,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SettingsChoice {
    None,
    Back,
    ToggleSound,
    ToggleMusic,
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
    Civ(Civ),
    Start(MapKind),
    Random,
}

/// Multiplayer screen, before and inside a lobby.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum NetChoice {
    None,
    Back,
    Civ(Civ),
    Map(MapKind),
    Create,
    Digit(char),
    Erase,
    CopyInvite,
    Begin,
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
    if compact() {
        66.0
    } else {
        36.0 * hud_scale()
    }
}

/// Height of the bottom command panel.
pub fn bottom_h() -> f32 {
    if compact() {
        // Three rows of five buttons fit the villager build menu.
        174.0
    } else {
        168.0 * hud_scale()
    }
}

/// Height of the objective strip under the top bar.
pub fn objective_h() -> f32 {
    if compact() {
        24.0
    } else {
        26.0 * hud_scale()
    }
}

/// Floating minimap rect for phones (the bottom panel is full of buttons).
fn phone_minimap_rect() -> Rect {
    let w = ui_size().x;
    Rect::new(w - 8.0 - 84.0, top_bar_h() + objective_h() + 6.0, 84.0, 84.0)
}

/// HUD text, drawn at the current scale.
fn hud_text(t: &str, x: f32, y: f32, size: f32, color: Color) {
    draw_text(t, x, y, size * hud_scale(), color);
}

pub fn mouse_over_ui(p: Vec2) -> bool {
    let p = p / ui_scale();
    if p.y <= top_bar_h() || p.y >= ui_size().y - bottom_h() {
        return true;
    }
    compact() && contains(phone_minimap_rect(), p)
}

fn contains(r: Rect, p: Vec2) -> bool {
    p.x >= r.x && p.x <= r.x + r.w && p.y >= r.y && p.y <= r.y + r.h
}

// ---------------------------------------------------------------------------
// Responsive UI space
// ---------------------------------------------------------------------------

/// Cached layout facts, recomputed by [`refresh_layout`].
static UI_SCALE_BITS: AtomicU32 = AtomicU32::new(1.0f32.to_bits());
static COMPACT: AtomicBool = AtomicBool::new(false);

/// Extra scale applied to the UI on phones.
///
/// `screen_width()` / `mouse_position()` are already in CSS pixels (macroquad
/// divides the physical framebuffer by the DPI). A phone has only ~360-430
/// CSS pixels across, so the design canvas is scaled by a fixed factor to get
/// a ~256-344 unit layout with comfortable text and tap targets. Independent
/// of the device pixel ratio. On desktop this is 1.0 and nothing changes.
pub fn ui_scale() -> f32 {
    f32::from_bits(UI_SCALE_BITS.load(Ordering::Relaxed))
}

/// Recompute the UI scale from the current window size. Called once per
/// frame by the main loop (and cheap enough to call on every resize).
pub fn refresh_layout() {
    let css_w = screen_width();
    let css_h = screen_height();
    let phone = css_w.min(css_h) < 600.0;
    let scale: f32 = if phone { 1.25 } else { 1.0 };
    UI_SCALE_BITS.store(scale.to_bits(), Ordering::Relaxed);
    COMPACT.store(phone, Ordering::Relaxed);
}

/// Size of the UI in design units (the screen divided by [`ui_scale`]).
pub fn ui_size() -> Vec2 {
    let s = ui_scale();
    vec2(screen_width() / s, screen_height() / s)
}

/// Mouse position in design units, for hit-testing scaled UI.
pub fn ui_mouse() -> Vec2 {
    let m: Vec2 = mouse_position().into();
    m / ui_scale()
}

/// True when the layout is narrow enough to need the phone layout.
pub fn compact() -> bool {
    COMPACT.load(Ordering::Relaxed)
}

/// Centre of the map area (between the HUD bars) in CSS pixels.
pub fn map_center_screen() -> Vec2 {
    let s = ui_scale();
    let top = (top_bar_h() + if compact() { objective_h() } else { 0.0 }) * s;
    let bot = bottom_h() * s;
    let map_h = (screen_height() - top - bot).max(1.0);
    vec2(screen_width() * 0.5, top + map_h * 0.5)
}

/// Scopes the scaled UI camera to one draw call, restoring the default
/// camera on drop (including early returns).
struct UiCamera;

impl UiCamera {
    fn new() -> Self {
        if (ui_scale() - 1.0).abs() > 0.01 {
            let size = ui_size();
            // Camera2D is y-up; flip its vertical zoom so design-space
            // coordinates keep the screen's y-down orientation.
            let mut cam = Camera2D::from_display_rect(Rect::new(0.0, 0.0, size.x, size.y));
            cam.zoom.y = -cam.zoom.y;
            set_camera(&cam);
        }
        UiCamera
    }
}

impl Drop for UiCamera {
    fn drop(&mut self) {
        if (ui_scale() - 1.0).abs() > 0.01 {
            set_default_camera();
        }
    }
}

/// Largest text size (down to `min`) at which `text` fits `max_w`.
fn fit_text_size(text: &str, max_w: f32, size: f32, min: f32) -> f32 {
    let mut s = size;
    while s > min && measure_text(text, None, s as u16, 1.0).width > max_w {
        s -= 1.0;
    }
    s
}

/// Greedy word wrap at the given text size.
fn wrap_text(text: &str, max_w: f32, size: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let candidate = if line.is_empty() {
            word.to_string()
        } else {
            format!("{line} {word}")
        };
        if !line.is_empty() && measure_text(&candidate, None, size as u16, 1.0).width > max_w {
            lines.push(line);
            line = word.to_string();
        } else {
            line = candidate;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// Centred, word-wrapped text. Returns the y just below the last line.
fn center_wrapped(
    text: &str,
    cx: f32,
    y: f32,
    max_w: f32,
    size: f32,
    line_h: f32,
    color: Color,
) -> f32 {
    let mut yy = y;
    for line in wrap_text(text, max_w, size) {
        center_text(&line, cx, yy, size, color);
        yy += line_h;
    }
    yy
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
    if compact() {
        // Phones: no hotkey, a fitted title and a small cost line.
        let ts = fit_text_size(title, r.w - 8.0, 12.0, 8.0);
        center_text(title, r.x + r.w / 2.0, r.y + 18.0, ts, fg);
        if !cost.iter().all(|c| *c == 0) {
            center_text(
                &cost_text(cost),
                r.x + r.w / 2.0,
                r.y + r.h - 5.0,
                fit_text_size(&cost_text(cost), r.w - 4.0, 9.0, 5.0),
                if enabled {
                    Color::new(0.78, 0.74, 0.62, 1.0)
                } else {
                    Color::new(0.6, 0.3, 0.25, 1.0)
                },
            );
        }
        return hover && clicked && enabled;
    }
    let s = hud_scale();
    let title_size = fit_text_size(title, r.w - 10.0 * s, 15.0 * s, 8.0 * s);
    center_text(title, r.x + r.w / 2.0, r.y + 22.0 * s, title_size, fg);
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

thread_local! {
    /// Left-button press bookkeeping for UI clicks: (press position, drag flag).
    static POINTER: std::cell::Cell<(Option<Vec2>, bool)> = const { std::cell::Cell::new((None, false)) };
}

/// Call once per frame before drawing UI: remembers where the left button
/// went down and whether the pointer then moved (a map drag must never end as
/// a button click on the HUD underneath the finger).
pub fn tick_pointer() {
    let m: Vec2 = mouse_position().into();
    POINTER.with(|c| {
        let (start, dragged) = c.get();
        if is_mouse_button_pressed(MouseButton::Left) {
            c.set((Some(m), false));
        } else if is_mouse_button_down(MouseButton::Left) {
            if let Some(s) = start {
                if !dragged && s.distance(m) > 10.0 {
                    c.set((Some(s), true));
                }
            }
        }
    });
}

/// A left-button release that was a tap on UI: the press started within
/// 12 px of where it was released and never became a drag.
fn ui_clicked() -> bool {
    if !is_mouse_button_released(MouseButton::Left) {
        return false;
    }
    let m: Vec2 = mouse_position().into();
    POINTER.with(|c| {
        let (start, dragged) = c.get();
        start.map_or(false, |s| !dragged && s.distance(m) <= 12.0)
    })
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
    let cost = p.cost(kind);
    let enabled = p.can_afford(&cost) && pop_ok;
    if draw_btn(r, s.name, hot, &cost, enabled, mouse, clicked) {
        actions.push(UiAction::Train(kind));
    } else if !enabled && contains(r, mouse) && clicked {
        actions.push(UiAction::Notify(format!(
            "Cannot train {}: {}",
            s.name,
            why_cannot(p, &cost, !pop_ok)
        )));
    }
}

/// Build button: on a refused click it explains what is missing.
fn build_btn(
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
    let cost = p.cost(kind);
    let locked = g.build_locked(kind, g.player);
    let enabled = p.can_afford(&cost) && locked.is_none();
    if draw_btn(r, s.name, hot, &cost, enabled, mouse, clicked) {
        actions.push(UiAction::Build(kind));
    } else if let (Some(why), true) = (locked, contains(r, mouse) && clicked) {
        actions.push(UiAction::Notify(why.to_string()));
    } else if !enabled && contains(r, mouse) && clicked {
        actions.push(UiAction::Notify(format!(
            "Cannot build {}: {}",
            s.name,
            why_cannot(p, &cost, false)
        )));
    }
}

/// Research button for the next level of an improvement.
fn research_btn(
    actions: &mut Vec<UiAction>,
    p: &Player,
    tech: Tech,
    hot: &str,
    r: Rect,
    mouse: Vec2,
    clicked: bool,
) {
    let level = p.level(tech);
    let done = level >= Tech::MAX_LEVEL;
    let cost = if done { [0; 4] } else { tech.cost(level) };
    let title = match p.research {
        Some((t, left)) if t == tech => format!("{} {left:.0}s", tech.name()),
        _ => format!("{} {}/{}", tech.name(), level, Tech::MAX_LEVEL),
    };
    let ready = !done && p.research.is_none() && p.age.idx() > level as usize;
    if draw_btn(r, &title, hot, &cost, ready && p.can_afford(&cost), mouse, clicked) {
        actions.push(UiAction::Research(tech));
    } else if contains(r, mouse) && clicked {
        actions.push(UiAction::Notify(if done {
            format!("{} are fully improved", tech.name())
        } else if p.research.is_some() {
            "Research is already under way".to_string()
        } else if !ready {
            let age = [Age::Feudal, Age::Castle, Age::Imperial][level as usize];
            format!("{} ({}) needs the {}", tech.name(), tech.effect(), age.name())
        } else {
            format!("{} ({}): {}", tech.name(), tech.effect(), why_cannot(p, &cost, false))
        }));
    }
}

// ---------------------------------------------------------------------------
// In-game HUD
// ---------------------------------------------------------------------------

pub fn draw_ui(g: &Game, cam: &IsoCamera) -> Vec<UiAction> {
    let _ui = UiCamera::new();
    let mouse = ui_mouse();
    let clicked = ui_clicked();
    let mut actions = Vec::new();

    draw_top_bar(g, mouse, clicked, &mut actions);
    draw_objective(g);
    draw_holds(g);
    draw_notices(g);
    draw_bottom_panel(g, cam, mouse, clicked, &mut actions);
    if compact() {
        let mr = phone_minimap_rect();
        if let Some(pos) = draw_minimap(g, cam, mr, mouse, clicked) {
            actions.push(UiAction::JumpCamera(pos));
        }
    }

    actions
}

fn draw_objective(g: &Game) {
    let Some(idx) = g.level_id else { return };
    let Some(level) = LEVELS.get(idx) else { return };
    let w = ui_size().x;
    let s = hud_scale();
    let h = objective_h();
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
    let text = format!("{}  /  {}", level.name, g.objective_text());
    if compact() {
        let size = fit_text_size(&text, w - 16.0, 12.0, 7.5);
        draw_text(&text, 8.0, y0 + 16.0, size, parchment());
    } else {
        hud_text(&text, 14.0 * s, y0 + 18.0 * s, 15.0, parchment());
    }
}

/// Countdown strips for a standing Wonder or a full set of relics.
fn draw_holds(g: &Game) {
    let s = if compact() { 0.8 } else { hud_scale() };
    let mut y = top_bar_h() + 6.0 * s;
    for p in &g.players {
        for (what, t) in [("Wonder", p.wonder_time), ("relics", p.relic_time)] {
            if t <= 0.0 {
                continue;
            }
            let left = crate::util::format_time((HOLD_TIME - t).max(0.0));
            let whose = if p.id == g.player { "Your" } else { player_name(p.id) };
            let text = format!("{whose} {what}: victory in {left}");
            let size = 16.0 * s;
            let w = measure_text(&text, None, size as u16, 1.0).width + 24.0 * s;
            draw_rectangle(8.0, y, w, 24.0 * s, Color::new(0.05, 0.04, 0.03, 0.8));
            draw_rectangle(8.0, y, w * (t / HOLD_TIME).min(1.0), 24.0 * s, alpha(player_color(p.id), 0.45));
            draw_text(&text, 8.0 + 12.0 * s, y + 17.0 * s, size, parchment());
            y += 28.0 * s;
        }
    }
}

fn draw_top_bar(g: &Game, mouse: Vec2, clicked: bool, actions: &mut Vec<UiAction>) {
    let w = ui_size().x;
    let s = hud_scale();
    let bar = top_bar_h();
    draw_rectangle(0.0, 0.0, w, bar, Color::new(0.10, 0.08, 0.05, 0.97));
    draw_line(0.0, bar, w, bar, 2.0, Color::new(0.45, 0.36, 0.18, 1.0));

    let p = &g.players[g.player as usize];
    if compact() {
        draw_top_bar_compact(g, p, w, mouse, clicked, actions);
        return;
    }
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
    let age = match p.civ {
        Some(c) => format!("{}  /  {}", p.age.name(), c.name()),
        None => p.age.name().to_string(),
    };
    hud_text(&age, x, 24.0 * s, 18.0, gold());

    // Right side: clock + speed + pause + menu.
    let mut rx = w - 10.0 * s;
    let bw = 30.0 * s;
    let bh = 22.0 * s;
    let by = 7.0 * s;
    let pause_rect = Rect::new(rx - bw, by, bw, bh);
    let shared = g.outbox.is_some();
    if !shared && small_btn(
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
    // Nobody may pause or speed up a match shared with other people.
    for sp in if shared { &[][..] } else { &[3.0f32, 2.0, 1.0][..] } {
        let sp = *sp;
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

/// Two-row top bar for narrow screens: resources on top, camera controls
/// (speed, menu, pause) below, with buttons big enough to tap.
fn draw_top_bar_compact(
    g: &Game,
    p: &Player,
    w: f32,
    mouse: Vec2,
    clicked: bool,
    actions: &mut Vec<UiAction>,
) {
    // Row 1: resources on the left; population and age right-aligned.
    let mut x = 6.0;
    for res in Res::ALL {
        res_icon(res, vec2(x + 4.5, 14.0), 4.5);
        let amt = p.amount(res).to_string();
        draw_text(&amt, x + 12.0, 19.0, 13.0, parchment());
        let tw = measure_text(&amt, None, 13, 1.0).width;
        x += 12.0 + tw + 7.0;
    }
    let age = p.age.name().replace(" Age", "");
    let pop = format!(
        "Pop {}/{}",
        g.population(g.player),
        g.pop_cap(g.player)
    );
    let age_w = measure_text(&age, None, 11, 1.0).width;
    let pop_w = measure_text(&pop, None, 11, 1.0).width;
    let age_x = w - 6.0 - age_w;
    let pop_x = age_x - 8.0 - pop_w;
    if pop_x > x + 2.0 {
        draw_text(&pop, pop_x, 19.0, 11.0, parchment());
        draw_text(&age, age_x, 19.0, 11.0, gold());
    } else if w - 6.0 - pop_w > x + 2.0 {
        draw_text(&pop, w - 6.0 - pop_w, 19.0, 11.0, parchment());
    }

    // Row 2: clock, zoom and speed on the left; pause and menu on the right.
    let by = 31.0;
    let bh = 29.0;
    let clock = g.clock();
    draw_text(
        &clock,
        8.0,
        by + 19.0,
        13.0,
        Color::new(0.75, 0.72, 0.62, 1.0),
    );
    let cw = measure_text(&clock, None, 13, 1.0).width;
    let mut x = (8.0 + cw + 5.0).max(44.0);
    if small_btn_sized(
        Rect::new(x, by, 28.0, bh),
        "-",
        false,
        mouse,
        clicked,
        16.0,
    ) {
        actions.push(UiAction::Zoom(1.0 / 1.25));
    }
    x += 30.0;
    if small_btn_sized(
        Rect::new(x, by, 28.0, bh),
        "+",
        false,
        mouse,
        clicked,
        16.0,
    ) {
        actions.push(UiAction::Zoom(1.25));
    }
    x += 32.0;
    let next = if g.speed < 1.5 {
        2.0
    } else if g.speed < 2.5 {
        3.0
    } else {
        1.0
    };
    let shared = g.outbox.is_some();
    if !shared && small_btn_sized(
        Rect::new(x, by, 34.0, bh),
        &format!("{:.0}x", g.speed),
        false,
        mouse,
        clicked,
        12.0,
    ) {
        actions.push(UiAction::Speed(next));
    }

    let bw = 34.0;
    let pause_rect = Rect::new(w - 8.0 - bw, by, bw, bh);
    if !shared && small_btn_sized(
        pause_rect,
        if g.paused { ">" } else { "||" },
        g.paused,
        mouse,
        clicked,
        12.0,
    ) {
        actions.push(UiAction::Pause);
    }
    let menu_rect = Rect::new(pause_rect.x - 4.0 - bw, by, bw, bh);
    // Controls/help button: phones have no F1 key.
    let help_x = x + 38.0;
    if help_x + 26.0 <= menu_rect.x - 4.0
        && small_btn_sized(
            Rect::new(help_x, by, 26.0, bh),
            "?",
            false,
            mouse,
            clicked,
            14.0,
        )
    {
        actions.push(UiAction::Help);
    }
    if small_btn_sized(menu_rect, "", false, mouse, clicked, 12.0) {
        actions.push(UiAction::Menu);
    }
    for k in 0..3 {
        let ly = menu_rect.y + 9.0 + k as f32 * 5.5;
        draw_line(
            menu_rect.x + 10.0,
            ly,
            menu_rect.x + menu_rect.w - 10.0,
            ly,
            1.5,
            parchment(),
        );
    }
}

fn small_btn(r: Rect, label: &str, active: bool, mouse: Vec2, clicked: bool) -> bool {
    small_btn_sized(r, label, active, mouse, clicked, 14.0 * hud_scale())
}

fn small_btn_sized(
    r: Rect,
    label: &str,
    active: bool,
    mouse: Vec2,
    clicked: bool,
    size: f32,
) -> bool {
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
    center_text(
        label,
        r.x + r.w / 2.0,
        r.y + r.h / 2.0 + size * 0.35,
        size,
        parchment(),
    );
    hover && clicked
}

fn draw_notices(g: &Game) {
    let s = hud_scale();
    let mut y = top_bar_h()
        + if compact() {
            if g.level_id.is_some() { objective_h() + 12.0 } else { 8.0 }
        } else if g.level_id.is_some() {
            46.0 * s
        } else {
            20.0 * s
        };
    for n in g.notices.iter().rev() {
        let a = (n.ttl / 0.6).min(1.0);
        let w = measure_text(&n.text, None, (16.0 * s) as u16, 1.0).width + 24.0 * s;
        let cx = ui_size().x / 2.0;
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
    let w = ui_size().x;
    let h = ui_size().y;
    let s = hud_scale();
    let phone = compact();
    let y0 = h - bottom_h();
    draw_rectangle(0.0, y0, w, bottom_h(), panel());
    draw_line(0.0, y0, w, y0, 2.0, Color::new(0.45, 0.36, 0.18, 1.0));

    if phone {
        draw_selection_info_compact(g, vec2(10.0, y0 + 4.0), w);
    } else {
        draw_selection_info(g, vec2(14.0 * s, y0 + 10.0 * s));
    }

    // Commands. On phones the buttons form a tight 5-column grid that holds
    // the largest command panel (villager builds) in two rows.
    let many = g.primary_selected().is_some_and(|e| {
        e.owner == Some(g.player) && matches!(e.kind, Kind::Villager | Kind::Market)
    });
    let (bw, bh, gap, x0_btn, max_x, by0) = if phone {
        let gap = 4.0;
        // Three rows have to hold the largest panel.
        let cols = if many { 6.0 } else { 5.0 };
        let bw = (w - 16.0 - gap * (cols - 1.0)) / cols;
        (bw, 38.0, gap, 8.0, w - 8.0 + 0.01, y0 + 46.0)
    } else if many {
        // Two lower rows, clear of the minimap.
        (84.0 * s, 40.0 * s, 4.0 * s, 12.0, w - 176.0, y0 + 78.0 * s)
    } else {
        (84.0 * s, 52.0 * s, 6.0 * s, 12.0, w, y0 + 78.0 * s)
    };
    let mut bx = x0_btn;
    let mut by = by0;
    let p = &g.players[g.player as usize];
    let mut next = || next_rect(&mut bx, &mut by, bw, bh, gap, x0_btn, max_x);

    if let Some(primary) = g.primary_selected() {
        if primary.owner == Some(g.player) {
            match primary.kind {
                Kind::Villager => {
                    for (kind, hot) in [
                        (Kind::House, "Q"),
                        (Kind::Farm, "F"),
                        (Kind::Barracks, "W"),
                        (Kind::ArcheryRange, "A"),
                        (Kind::Stable, "S"),
                        (Kind::SiegeWorkshop, "D"),
                        (Kind::TownCenter, "E"),
                        (Kind::WatchTower, "R"),
                        (Kind::Dock, "T"),
                        (Kind::Wall, "G"),
                        (Kind::Gate, "B"),
                        (Kind::Temple, "V"),
                        (Kind::Blacksmith, "C"),
                        (Kind::Market, "Z"),
                        (Kind::Wonder, "N"),
                    ] {
                        build_btn(actions, g, p, kind, hot, next(), mouse, clicked);
                    }
                    if draw_btn(next(), "Stop", "X", &[0; 4], true, mouse, clicked) {
                        actions.push(UiAction::Stop);
                    }
                }
                Kind::TownCenter => {
                    train_btn(actions, g, p, Kind::Villager, "Q", next(), mouse, clicked);
                    if let Some((cost, next_age)) = p.next_age() {
                        let label = next_age.name().replace(" Age", "");
                        let enabled = p.can_afford(&cost) && p.age_target.is_none();
                        let r = next();
                        if draw_btn(r, &label, "F", &cost, enabled, mouse, clicked) {
                            actions.push(UiAction::AdvanceAge);
                        } else if !enabled && contains(r, mouse) && clicked {
                            let why = if p.age_target.is_some() {
                                "Already advancing to the next age".to_string()
                            } else {
                                format!(
                                    "Cannot advance to the {}: {}",
                                    next_age.name(),
                                    why_cannot(p, &cost, false)
                                )
                            };
                            actions.push(UiAction::Notify(why));
                        }
                    } else {
                        let r = next();
                        draw_btn(r, "Max Age", "F", &[0; 4], false, mouse, clicked);
                        if contains(r, mouse) && clicked {
                            actions.push(UiAction::Notify(
                                "You are already in the Imperial Age".to_string(),
                            ));
                        }
                    }
                }
                Kind::Barracks => {
                    for (kind, hot) in [
                        (Kind::Militia, "Q"),
                        (Kind::Spearman, "W"),
                    ] {
                        train_btn(actions, g, p, kind, hot, next(), mouse, clicked);
                    }
                }
                Kind::ArcheryRange => {
                    for (kind, hot) in [
                        (Kind::Archer, "Q"),
                        (Kind::HorseArcher, "W"),
                    ] {
                        train_btn(actions, g, p, kind, hot, next(), mouse, clicked);
                    }
                }
                Kind::Stable => {
                    for (kind, hot) in [
                        (Kind::Knight, "Q"),
                        (Kind::Chariot, "W"),
                    ] {
                        train_btn(actions, g, p, kind, hot, next(), mouse, clicked);
                    }
                }
                Kind::SiegeWorkshop => {
                    for (kind, hot) in [
                        (Kind::BatteringRam, "Q"),
                        (Kind::Catapult, "W"),
                    ] {
                        train_btn(actions, g, p, kind, hot, next(), mouse, clicked);
                    }
                }
                Kind::Dock => {
                    for (kind, hot) in [
                        (Kind::FishingBoat, "Q"),
                        (Kind::WarShip, "W"),
                        (Kind::TransportShip, "E"),
                        (Kind::Galleon, "R"),
                    ] {
                        train_btn(actions, g, p, kind, hot, next(), mouse, clicked);
                    }
                }
                Kind::Blacksmith => {
                    for (tech, hot) in [(Tech::Weapons, "Q"), (Tech::Arrows, "W"), (Tech::Armour, "E")] {
                        research_btn(actions, p, tech, hot, next(), mouse, clicked);
                    }
                }
                Kind::Market => {
                    research_btn(actions, p, Tech::Carts, "Q", next(), mouse, clicked);
                    for res in [Res::Food, Res::Wood, Res::Stone] {
                        for buy in [true, false] {
                            let (word, cost, note) = if buy {
                                let mut c = [0; 4];
                                c[Res::Gold.idx()] = p.buy_price(res);
                                ("Buy", c, String::new())
                            } else {
                                let mut c = [0; 4];
                                c[res.idx()] = TRADE_LOT;
                                ("Sell", c, format!(" +{}G", p.sell_price(res)))
                            };
                            let title = format!("{word} {}{note}", res.name());
                            let r = next();
                            let ok = p.can_afford(&cost);
                            if draw_btn(r, &title, "", &cost, ok, mouse, clicked) {
                                actions.push(UiAction::Trade(res, buy));
                            } else if !ok && contains(r, mouse) && clicked {
                                actions.push(UiAction::Notify(why_cannot(p, &cost, false)));
                            }
                        }
                    }
                }
                Kind::Temple => {
                    train_btn(actions, g, p, Kind::Preacher, "Q", next(), mouse, clicked);
                }
                _ => {}
            }
            // The people's own unit, trained beside the ordinary ones.
            if let Some((unit, hall)) = p.civ.map(|c| c.unique()) {
                if hall == primary.kind {
                    if p.age.idx() >= Age::Castle.idx() {
                        train_btn(actions, g, p, unit, "E", next(), mouse, clicked);
                    } else {
                        let r = next();
                        draw_btn(r, unit.name(), "E", &p.cost(unit), false, mouse, clicked);
                        if contains(r, mouse) && clicked {
                            let why = format!("{} needs the Castle Age", unit.name());
                            actions.push(UiAction::Notify(why));
                        }
                    }
                }
            }
            if primary.kind.is_unit() && primary.kind != Kind::Villager {
                if draw_btn(next(), "Stop", "X", &[0; 4], true, mouse, clicked) {
                    actions.push(UiAction::Stop);
                }
            }
            if primary.kind == Kind::Gate && primary.is_complete_building() {
                let label = if primary.locked { "Unlock" } else { "Lock" };
                if draw_btn(next(), label, "L", &[0; 4], true, mouse, clicked) {
                    actions.push(UiAction::LockGate);
                }
            }
            let label = if primary.is_foundation() { "Cancel" } else { "Delete" };
            if draw_btn(next(), label, "Del", &[0; 4], true, mouse, clicked) {
                actions.push(UiAction::Delete);
            }
        }
    } else if phone {
        let mut y = by + 12.0;
        for l in [
            "Tap to select  /  drag to box-select  /  double-tap to command",
            "Two-finger drag pans  /  pinch or - + zooms",
        ] {
            y = center_wrapped(
                l,
                w / 2.0,
                y,
                w - 24.0,
                11.0,
                15.0,
                Color::new(0.68, 0.65, 0.55, 1.0),
            );
            y += 4.0;
        }
    } else {
        hud_text(
            "Left-click to select  /  Drag to box-select  /  Right-click to command",
            16.0 * s,
            by + 22.0 * s,
            17.0,
            Color::new(0.76, 0.72, 0.62, 1.0),
        );
        hud_text(
            "WASD / edge / space-drag pan  /  Wheel to zoom  /  H Town Center  /  . idle villager  /  P pause  /  F1 help",
            16.0 * s,
            by + 46.0 * s,
            15.0,
            Color::new(0.55, 0.52, 0.45, 1.0),
        );
    }

    // Minimap (desktop/tablet; phones draw a floating one in draw_ui).
    if !phone {
        let mm = 150.0f32.min(bottom_h() - 18.0);
        let mmr = Rect::new(w - 12.0 - mm, y0 + (bottom_h() - mm) / 2.0, mm, mm);
        if let Some(pos) = draw_minimap(g, cam, mmr, mouse, clicked) {
            actions.push(UiAction::JumpCamera(pos));
        }
    }
}

/// Place the next command button, wrapping to a new row when the current one
/// is full. Returns the button's rect.
fn next_rect(
    bx: &mut f32,
    by: &mut f32,
    bw: f32,
    bh: f32,
    gap: f32,
    x0: f32,
    max_x: f32,
) -> Rect {
    if *bx + bw > max_x && *bx > x0 + 1.0 {
        *bx = x0;
        *by += bh + gap;
    }
    let r = Rect::new(*bx, *by, bw, bh);
    *bx += bw + gap;
    r
}

fn draw_selection_info(g: &Game, pos: Vec2) {
    if compact() {
        draw_selection_info_compact(g, pos, ui_size().x);
        return;
    }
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
        Some(o) => format!("{} (enemy)", player_name(o)),
        None if first.kind == Kind::Relic => "Holy relic".to_string(),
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
    } else if first.kind == Kind::Relic {
        hud_text(
            "Send a Preacher to carry it to your Temple. Hold every relic to win.",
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
        if first.kind.is_transport() {
            hud_text(
                &format!(
                    "Aboard {}/{}  /  right-click soldiers to board, land to unload",
                    first.passengers.len(),
                    stats(first.kind).capacity
                ),
                pos.x + 258.0 * s,
                pos.y + 38.0 * s,
                13.0,
                Color::new(0.8, 0.78, 0.68, 1.0),
            );
        }
        if first.owner == Some(g.player) && first.is_repairable() && first.hp < first.max_hp {
            hud_text(
                "Right-click with villagers to repair",
                pos.x,
                pos.y + 58.0 * s,
                12.0,
                Color::new(0.72, 0.68, 0.55, 1.0),
            );
        }
        if first.kind == Kind::Preacher && first.owner == Some(g.player) {
            let hint = if first.convert_cooldown > 0.0 {
                format!(
                    "Converting ready in {:.0}s",
                    first.convert_cooldown.ceil()
                )
            } else {
                "Right-click a wounded ally to heal, an enemy to convert, a relic to fetch".to_string()
            };
            hud_text(
                &hint,
                pos.x,
                pos.y + 58.0 * s,
                12.0,
                Color::new(0.72, 0.68, 0.55, 1.0),
            );
        }
        if first.kind == Kind::Temple && first.owner == Some(g.player) {
            let (held, total) = g.relics_held(g.player);
            if total > 0 {
                hud_text(
                    &format!("Relics {held}/{total}: each earns gold, all of them win the game"),
                    pos.x,
                    pos.y + 58.0 * s,
                    12.0,
                    Color::new(0.72, 0.68, 0.55, 1.0),
                );
            }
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
            &format!("Advancing to {}...", target.name()),
            pos.x + 198.0 * s,
            pos.y + 51.0 * s,
            13.0,
            gold(),
        );
    }
}

/// Condensed selection line for the phone HUD: name, health and queue on a
/// single row so the command buttons below stay reachable.
fn draw_selection_info_compact(g: &Game, pos: Vec2, w: f32) {
    let sel = g.selected_entities();
    if sel.is_empty() {
        draw_text("Nothing selected", pos.x, pos.y + 15.0, 13.0, parchment());
        return;
    }
    let first = sel[0];
    let nq = first.queue.len();
    let qw = if nq > 0 { nq as f32 * 17.0 - 3.0 } else { 0.0 };
    let qx = (w - 10.0 - qw).max(pos.x + 80.0);

    let name = if sel.len() > 1 {
        format!("{} x{}", stats(first.kind).name, sel.len())
    } else {
        stats(first.kind).name.to_string()
    };
    let max_name_w = if first.kind.is_resource() {
        w - pos.x * 2.0 - 64.0
    } else {
        (qx - pos.x - 8.0).max(40.0)
    };
    let name_size = fit_text_size(&name, max_name_w, 13.0, 8.0);
    draw_text(&name, pos.x, pos.y + 14.0, name_size, parchment());

    if first.kind == Kind::Relic {
        return;
    }
    if first.kind.is_resource() {
        let left = format!("{} left", first.amount);
        let lw = measure_text(&left, None, 11, 1.0).width;
        draw_text(
            &left,
            w - 10.0 - lw,
            pos.y + 14.0,
            11.0,
            Color::new(0.8, 0.78, 0.66, 1.0),
        );
        return;
    }

    let f = first.hp_frac();
    draw_rectangle(
        pos.x,
        pos.y + 20.0,
        84.0,
        7.0,
        Color::new(0.05, 0.04, 0.03, 1.0),
    );
    draw_rectangle(
        pos.x,
        pos.y + 20.0,
        84.0 * f,
        7.0,
        if f > 0.6 {
            Color::new(0.35, 0.75, 0.32, 1.0)
        } else if f > 0.3 {
            Color::new(0.9, 0.7, 0.25, 1.0)
        } else {
            Color::new(0.85, 0.25, 0.2, 1.0)
        },
    );
    draw_text(
        &format!("{:.0}/{:.0}", first.hp, first.max_hp),
        pos.x + 89.0,
        pos.y + 27.0,
        10.0,
        Color::new(0.8, 0.78, 0.68, 1.0),
    );

    // Production queue to the right of the health bar.
    for (i, q) in first.queue.iter().enumerate() {
        let r = Rect::new(qx + i as f32 * 17.0, pos.y + 5.0, 14.0, 14.0);
        draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.12, 0.10, 0.07, 1.0));
        draw_rectangle_lines(r.x, r.y, r.w, r.h, 1.0, Color::new(0.5, 0.4, 0.2, 1.0));
        let prog = 1.0 - (q.remaining / q.total).clamp(0.0, 1.0);
        draw_rectangle(r.x, r.y + r.h - 3.0, r.w * prog, 3.0, gold());
    }

    let p = &g.players[g.player as usize];
    if let Some(target) = p.age_target {
        let f = (p.age_elapsed / p.age_total).clamp(0.0, 1.0);
        draw_rectangle(
            pos.x,
            pos.y + 31.0,
            84.0,
            4.0,
            Color::new(0.05, 0.04, 0.03, 1.0),
        );
        draw_rectangle(pos.x, pos.y + 31.0, 84.0 * f, 4.0, gold());
        let label = format!("-> {}", target.name());
        let size = fit_text_size(&label, w - pos.x - 89.0 - 10.0, 10.0, 7.0);
        draw_text(&label, pos.x + 89.0, pos.y + 36.0, size, gold());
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
        if e.dead || (e.kind == Kind::Relic && e.aboard.is_some()) {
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
        } else if e.kind == Kind::Relic {
            (WHITE, 4.0)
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
    let _ui = UiCamera::new();
    let w = ui_size().x;
    let h = ui_size().y;
    menu_background(w, h);
    let mouse = ui_mouse();
    let clicked = ui_clicked();
    let mut choice = MenuChoice::None;

    if compact() {
        let mw = w - 24.0;
        let title = fit_text_size("AGE OF RUST", mw, 64.0, 22.0);
        center_text("AGE OF RUST", w / 2.0, h * 0.12, title, gold());
        let mut y = center_wrapped(
            "A real-time strategy homage to Age of Empires, written in Rust",
            w / 2.0,
            h * 0.12 + title * 0.55,
            mw,
            13.0,
            17.0,
            parchment(),
        );
        y += 18.0;
        let bw = (w - 80.0).min(300.0);
        let bh = 46.0;
        for (label, c) in [
            ("CAMPAIGN", MenuChoice::Campaign),
            ("SKIRMISH", MenuChoice::Skirmish),
            ("MULTIPLAYER", MenuChoice::Multiplayer),
            ("LOAD GAME", MenuChoice::LoadGame),
            ("SETTINGS", MenuChoice::Settings),
        ] {
            if big_button(Rect::new((w - bw) / 2.0, y, bw, bh), label, mouse, clicked) {
                choice = c;
            }
            y += bh + 10.0;
        }
        if h - y > 60.0 {
            y += 6.0;
            for l in [
                "Tap to select  /  drag to box-select  /  double-tap to command",
                "Two-finger drag pans the map  /  pinch to zoom",
                "The top-bar menu has save, load, stats and settings",
            ] {
                y = center_wrapped(
                    l,
                    w / 2.0,
                    y,
                    mw,
                    11.0,
                    14.0,
                    Color::new(0.62, 0.60, 0.50, 1.0),
                );
            }
        }
        if is_key_pressed(KeyCode::Enter) {
            choice = MenuChoice::Campaign;
        }
        return choice;
    }

    center_text("AGE OF RUST", w / 2.0, h * 0.28, 86.0, gold());
    center_text(
        "A real-time strategy homage to Age of Empires, written in Rust",
        w / 2.0,
        h * 0.28 + 42.0,
        22.0,
        parchment(),
    );

    for (i, (label, c)) in [
        ("CAMPAIGN", MenuChoice::Campaign),
        ("SKIRMISH", MenuChoice::Skirmish),
        ("MULTIPLAYER", MenuChoice::Multiplayer),
        ("LOAD GAME", MenuChoice::LoadGame),
        ("SETTINGS", MenuChoice::Settings),
    ]
    .into_iter()
    .enumerate()
    {
        let r = Rect::new(w / 2.0 - 130.0, h * 0.40 + i as f32 * 60.0, 260.0, 50.0);
        if big_button(r, label, mouse, clicked) {
            choice = c;
        }
    }
    center_text(
        &format!(
            "{} campaign levels  /  skirmish against the computer  /  play with friends online",
            LEVELS.len()
        ),
        w / 2.0,
        h * 0.40 + 320.0,
        16.0,
        Color::new(0.7, 0.67, 0.56, 1.0),
    );

    let lines = [
        "Left-click select  /  drag box-select  /  right-click move / gather / attack",
        "WASD / edge / space-drag pan  /  mouse wheel zoom  /  H Town Center  /  . idle villager",
        "P pause  /  M mute  /  F5 / F9 save & load  /  F1 controls",
    ];
    for (i, l) in lines.iter().enumerate() {
        center_text(
            l,
            w / 2.0,
            h * 0.86 + i as f32 * 24.0,
            15.0,
            Color::new(0.62, 0.60, 0.50, 1.0),
        );
    }

    if is_key_pressed(KeyCode::Enter) {
        choice = MenuChoice::Campaign;
    }
    choice
}

/// Settings page reached from the main menu. Returns a toggle when the
/// player clicks a sound option.
pub fn draw_settings(sound_on: bool, music_on: bool) -> SettingsChoice {
    let _ui = UiCamera::new();
    let w = ui_size().x;
    let h = ui_size().y;
    menu_background(w, h);

    let mouse = ui_mouse();
    let clicked = ui_clicked();
    let mut choice = SettingsChoice::None;

    if compact() {
        let mw = w - 24.0;
        let title = fit_text_size("SETTINGS", mw, 46.0, 20.0);
        center_text("SETTINGS", w / 2.0, h * 0.16, title, gold());
        let mut y = center_wrapped(
            "Turn audio on or off. M toggles everything while playing.",
            w / 2.0,
            h * 0.16 + 22.0,
            mw,
            13.0,
            17.0,
            parchment(),
        );
        y += 18.0;
        let bw = (w - 40.0).min(300.0);
        let bh = 46.0;
        let bx = (w - bw) / 2.0;
        if big_button(
            Rect::new(bx, y, bw, bh),
            &format!("SOUND EFFECTS: {}", if sound_on { "ON" } else { "OFF" }),
            mouse,
            clicked,
        ) {
            choice = SettingsChoice::ToggleSound;
        }
        y += bh + 10.0;
        if big_button(
            Rect::new(bx, y, bw, bh),
            &format!("MUSIC: {}", if music_on { "ON" } else { "OFF" }),
            mouse,
            clicked,
        ) {
            choice = SettingsChoice::ToggleMusic;
        }
        y += bh + 16.0;
        if big_button(Rect::new(bx, y, bw, bh), "BACK", mouse, clicked)
            || is_key_pressed(KeyCode::Escape)
            || is_key_pressed(KeyCode::Backspace)
        {
            choice = SettingsChoice::Back;
        }
        return choice;
    }

    center_text("SETTINGS", w / 2.0, h * 0.24, 64.0, gold());
    center_text(
        "Turn audio on or off. M toggles everything while playing.",
        w / 2.0,
        h * 0.24 + 38.0,
        20.0,
        parchment(),
    );

    let sound = Rect::new(w / 2.0 - 180.0, h * 0.42, 360.0, 56.0);
    let music = Rect::new(w / 2.0 - 180.0, h * 0.42 + 74.0, 360.0, 56.0);
    let back = Rect::new(w / 2.0 - 130.0, h * 0.42 + 170.0, 260.0, 56.0);
    if big_button(
        sound,
        &format!("SOUND EFFECTS: {}", if sound_on { "ON" } else { "OFF" }),
        mouse,
        clicked,
    ) {
        choice = SettingsChoice::ToggleSound;
    }
    if big_button(
        music,
        &format!("MUSIC: {}", if music_on { "ON" } else { "OFF" }),
        mouse,
        clicked,
    ) {
        choice = SettingsChoice::ToggleMusic;
    }
    if big_button(back, "BACK", mouse, clicked)
        || is_key_pressed(KeyCode::Escape)
        || is_key_pressed(KeyCode::Backspace)
    {
        choice = SettingsChoice::Back;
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
    let size = fit_text_size(label, r.w - 16.0, 28.0, 10.0);
    center_text(
        label,
        r.x + r.w / 2.0,
        r.y + r.h / 2.0 + size * 0.35,
        size,
        parchment(),
    );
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
    let size = fit_text_size(label, r.w - 10.0, 17.0, 8.0);
    center_text(
        label,
        r.x + r.w / 2.0,
        r.y + r.h / 2.0 + size * 0.35,
        size,
        parchment(),
    );
    hover && clicked
}

pub fn draw_level_select(progress: &CampaignProgress) -> LevelChoice {
    let _ui = UiCamera::new();
    let w = ui_size().x;
    let h = ui_size().y;
    let phone = compact();
    menu_background(w, h);
    center_text(
        "CAMPAIGN",
        w / 2.0,
        h * 0.09,
        fit_text_size("CAMPAIGN", w - 20.0, 46.0, 20.0),
        gold(),
    );
    center_text(
        "Choose a mission",
        w / 2.0,
        h * 0.09 + 24.0,
        17.0,
        parchment(),
    );

    let mouse = ui_mouse();
    let clicked = ui_clicked();

    let panel_w = (w - if phone { 20.0 } else { 120.0 }).min(1160.0);
    let x0 = (w - panel_w) / 2.0;
    let top = h * if phone { 0.16 } else { 0.20 };
    // Two columns wherever the screen is wide enough.
    let cols = if w > h { 2 } else { 1 };
    let rows = LEVELS.len().div_ceil(cols);
    let row_h = ((h - top - 52.0) / rows as f32).min(86.0);
    let col_w = panel_w / cols as f32;

    for (i, level) in LEVELS.iter().enumerate() {
        let r = Rect::new(
            x0 + (i / rows) as f32 * col_w,
            top + (i % rows) as f32 * row_h,
            col_w - if cols > 1 { 10.0 } else { 0.0 },
            row_h - (row_h * 0.12).min(10.0),
        );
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

        let num_size = (r.h * 0.32).clamp(10.0, 24.0);
        let name_size = (r.h * 0.27).clamp(10.0, 21.0);
        let desc_size = (r.h * 0.19).clamp(8.0, 14.0);
        let status_size = (r.h * 0.2).clamp(8.0, 15.0);

        center_text(
            &format!("{:02}", i + 1),
            r.x + num_size * 0.9,
            r.y + r.h / 2.0 + num_size * 0.35,
            num_size,
            if unlocked {
                gold()
            } else {
                Color::new(0.4, 0.38, 0.32, 1.0)
            },
        );
        let text_x = r.x + num_size * 2.2 + 8.0;

        let status = if done {
            "COMPLETED"
        } else if unlocked {
            "PLAY  >"
        } else {
            "LOCKED"
        };
        let sw = measure_text(status, None, status_size as u16, 1.0).width;
        draw_text(
            status,
            r.x + r.w - 10.0 - sw,
            r.y + r.h / 2.0 + status_size * 0.35,
            status_size,
            if done {
                gold()
            } else if unlocked {
                Color::new(0.6, 0.85, 0.5, 1.0)
            } else {
                Color::new(0.4, 0.38, 0.33, 1.0)
            },
        );

        let max_text = (r.x + r.w - 10.0 - sw - 8.0 - text_x).max(40.0);
        let name_size = fit_text_size(level.name, max_text, name_size, 7.0);
        draw_text(
            level.name,
            text_x,
            r.y + r.h * 0.42,
            name_size,
            if unlocked {
                parchment()
            } else {
                Color::new(0.45, 0.42, 0.36, 1.0)
            },
        );
        let desc_size = fit_text_size(level.desc, max_text, desc_size, 6.0);
        draw_text(
            level.desc,
            text_x,
            r.y + r.h * 0.8,
            desc_size,
            if unlocked {
                Color::new(0.7, 0.67, 0.56, 1.0)
            } else {
                Color::new(0.4, 0.38, 0.33, 1.0)
            },
        );

        if hover && clicked {
            return LevelChoice::Start(i);
        }
    }

    let back = Rect::new(x0, h - 42.0, 130.0, 32.0);
    if small_text_button(back, "< BACK", mouse, clicked) {
        return LevelChoice::Back;
    }
    if is_key_pressed(KeyCode::Escape) {
        return LevelChoice::Back;
    }
    LevelChoice::None
}

/// A centred row of equal buttons with one lit. Returns the one clicked.
fn pick_row(labels: &[&str], lit: usize, y: f32, max_w: f32, mouse: Vec2, clicked: bool) -> Option<usize> {
    let gap = 8.0;
    let n = labels.len() as f32;
    let bw = ((max_w - gap * (n - 1.0)) / n).min(130.0);
    let x0 = (ui_size().x - (bw * n + gap * (n - 1.0))) / 2.0;
    let mut hit = None;
    for (i, label) in labels.iter().enumerate() {
        let r = Rect::new(x0 + i as f32 * (bw + gap), y, bw, 30.0);
        let size = fit_text_size(label, bw - 8.0, 15.0, 8.0);
        if small_btn_sized(r, label, i == lit, mouse, clicked, size) {
            hit = Some(i);
        }
        if i == lit {
            draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, gold());
        }
    }
    hit
}

/// People picker with the chosen people's bonuses below it (54 px tall).
fn pick_civ(civ: Civ, y: f32, mouse: Vec2, clicked: bool) -> Option<Civ> {
    let w = ui_size().x;
    let lit = Civ::ALL.iter().position(|c| *c == civ).unwrap_or(0);
    let hit = pick_row(&Civ::ALL.map(Civ::name), lit, y, (w - 20.0).min(560.0), mouse, clicked);
    let size = fit_text_size(civ.desc(), w - 20.0, 15.0, 7.0);
    center_text(civ.desc(), w / 2.0, y + 46.0, size, parchment());
    hit.map(|i| Civ::ALL[i])
}

/// Multiplayer: set up or join a game, then wait in its lobby.
pub fn draw_multiplayer(
    lobby: Option<&net::Lobby>,
    message: &str,
    civ: Civ,
    map: MapKind,
    code: &str,
) -> NetChoice {
    let _ui = UiCamera::new();
    let (w, h) = (ui_size().x, ui_size().y);
    let phone = compact();
    menu_background(w, h);
    let mouse = ui_mouse();
    let clicked = ui_clicked();
    let mut choice = NetChoice::None;
    let row_w = (w - 20.0).min(560.0);
    let mut y = if phone { 34.0 } else { h * 0.10 };
    center_text("MULTIPLAYER", w / 2.0, y, fit_text_size("MULTIPLAYER", w - 20.0, 46.0, 20.0), gold());
    y += 26.0;
    if !message.is_empty() {
        let size = fit_text_size(message, w - 20.0, 17.0, 8.0);
        center_text(message, w / 2.0, y, size, Color::new(0.95, 0.72, 0.45, 1.0));
    }
    y += if phone { 20.0 } else { 36.0 };

    if !net::AVAILABLE {
        center_wrapped(
            "Multiplayer runs in the browser version of the game. Open the game's web page to play with friends.",
            w / 2.0, y + 20.0, row_w, 18.0, 24.0, parchment(),
        );
    } else {
        center_text("Your people", w / 2.0, y, 15.0, gray());
        if let Some(c) = pick_civ(civ, y + 8.0, mouse, clicked) {
            choice = NetChoice::Civ(c);
        }
        y += 82.0;
        if let Some(l) = lobby {
            let head = format!("Game code  {}", l.code);
            center_text(&head, w / 2.0, y + 14.0, fit_text_size(&head, w - 20.0, 40.0, 18.0), parchment());
            y += 34.0;
            if small_text_button(Rect::new(w / 2.0 - 100.0, y, 200.0, 34.0), "COPY INVITE LINK", mouse, clicked) {
                choice = NetChoice::CopyInvite;
            }
            y += 62.0;
            center_text(l.map.name(), w / 2.0, y, 17.0, gray());
            y += 14.0;
            for i in 0..4 {
                let r = Rect::new((w - row_w.min(420.0)) / 2.0, y, row_w.min(420.0), 32.0);
                draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.15, 0.13, 0.09, 0.97));
                draw_rectangle(r.x, r.y, 8.0, r.h, player_color(i as u32));
                let (text, col) = match l.civs.get(i) {
                    Some(c) => {
                        let tag = if i == l.you { "  (you)" } else if i == 0 { "  (host)" } else { "" };
                        (format!("{}  /  {}{tag}", player_name(i as u32), c.name()), parchment())
                    }
                    None => ("Open seat".to_string(), gray()),
                };
                draw_text(&text, r.x + 20.0, r.y + 21.0, 17.0, col);
                y += 37.0;
            }
            y += 10.0;
            if l.you == 0 && l.civs.len() > 1 {
                if big_button(Rect::new(w / 2.0 - 130.0, y, 260.0, 46.0), "START GAME", mouse, clicked) {
                    choice = NetChoice::Begin;
                }
            } else {
                let wait = if l.you == 0 { "Waiting for someone to join..." } else { "Waiting for the host to start..." };
                center_text(wait, w / 2.0, y + 22.0, 18.0, parchment());
            }
        } else {
            center_text("Start a new game on", w / 2.0, y, 15.0, gray());
            let maps = MapKind::ALL.map(MapKind::name);
            let lit = MapKind::ALL.iter().position(|m| *m == map).unwrap_or(0);
            if let Some(i) = pick_row(&maps, lit, y + 8.0, row_w, mouse, clicked) {
                choice = NetChoice::Map(MapKind::ALL[i]);
            }
            y += 48.0;
            if big_button(Rect::new(w / 2.0 - 130.0, y, 260.0, 44.0), "CREATE GAME", mouse, clicked) {
                choice = NetChoice::Create;
            }
            y += 74.0;
            center_text("or type a friend's game code to join", w / 2.0, y, 15.0, gray());
            y += 30.0;
            let shown: String = (0..6).map(|i| code.chars().nth(i).unwrap_or('-')).flat_map(|c| [c, ' ']).collect();
            center_text(shown.trim_end(), w / 2.0, y, 34.0, parchment());
            y += 14.0;
            // Keypad, for screens without a keyboard.
            let (bw, bh) = (44.0, 34.0);
            for (i, key) in ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "<"].iter().enumerate() {
                let (row, col, cols) = if i < 6 { (0, i, 6.0) } else { (1, i - 6, 5.0) };
                let x = w / 2.0 - (bw + 6.0) * cols / 2.0 + col as f32 * (bw + 6.0) + 3.0;
                let r = Rect::new(x, y + row as f32 * (bh + 6.0), bw, bh);
                if small_text_button(r, key, mouse, clicked) {
                    choice = key.chars().next().filter(char::is_ascii_digit).map_or(NetChoice::Erase, NetChoice::Digit);
                }
            }
            while let Some(c) = get_char_pressed() {
                if c.is_ascii_digit() {
                    choice = NetChoice::Digit(c);
                }
            }
            if is_key_pressed(KeyCode::Backspace) {
                choice = NetChoice::Erase;
            }
        }
    }
    let label = if lobby.is_some() { "LEAVE" } else { "< BACK" };
    if small_text_button(Rect::new(w / 2.0 - 65.0, h - 46.0, 130.0, 34.0), label, mouse, clicked)
        || is_key_pressed(KeyCode::Escape)
    {
        choice = NetChoice::Back;
    }
    choice
}

pub fn draw_map_select(selected_diff: Difficulty, opponents: u32, civ: Civ) -> MapChoice {
    let _ui = UiCamera::new();
    let w = ui_size().x;
    let h = ui_size().y;
    let phone = compact();
    menu_background(w, h);
    let head = if phone { 32.0 } else { h * 0.07 };
    center_text(
        "SKIRMISH",
        w / 2.0,
        head,
        fit_text_size("SKIRMISH", w - 20.0, 46.0, 20.0),
        gold(),
    );
    center_text(
        "Choose your people, then a map",
        w / 2.0,
        head + 22.0,
        if phone { 14.0 } else { 17.0 },
        parchment(),
    );
    center_text(
        selected_diff.desc(),
        w / 2.0,
        head + 39.0,
        fit_text_size(selected_diff.desc(), w - 20.0, if phone { 13.0 } else { 15.0 }, 8.0),
        gray(),
    );

    let mouse = ui_mouse();
    let clicked = ui_clicked();

    let panel_w = (w - if phone { 20.0 } else { 120.0 }).min(880.0);
    let x0 = (w - panel_w) / 2.0;
    let civ_y = if phone { 84.0 } else { head + 56.0 };
    if let Some(c) = pick_civ(civ, civ_y, mouse, clicked) {
        return MapChoice::Civ(c);
    }
    let top = civ_y + 64.0;
    let controls_h = if phone { 150.0 } else { 168.0 };
    let entries: Vec<(&str, &str, MapChoice)> = std::iter::once((
        "Random Map",
        "Surprise me: a random map is picked for this skirmish.",
        MapChoice::Random,
    ))
    .chain(MapKind::ALL.iter().map(|k| (k.name(), k.desc(), MapChoice::Start(*k))))
    .collect();
    let row_h = ((h - top - controls_h) / entries.len() as f32).min(96.0);

    for (i, (name, desc, choice)) in entries.iter().enumerate() {
        let r = Rect::new(x0, top + i as f32 * row_h, panel_w, row_h - 8.0);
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
        let name_size = (r.h * 0.3).clamp(10.0, 22.0);
        let desc_size = (r.h * 0.2).clamp(8.0, 15.0);
        let label = "SET SAIL >";
        let label_size = (r.h * 0.2).clamp(8.0, 15.0);
        let lw = measure_text(label, None, label_size as u16, 1.0).width;
        let max_text = r.w - 52.0 - lw - 20.0;
        draw_text(name, r.x + 14.0, r.y + r.h * 0.45, name_size, parchment());
        let desc_size = fit_text_size(desc, max_text, desc_size, 6.0);
        draw_text(
            desc,
            r.x + 14.0,
            r.y + r.h * 0.8,
            desc_size,
            Color::new(0.7, 0.67, 0.56, 1.0),
        );
        draw_text(
            label,
            r.x + r.w - 14.0 - lw,
            r.y + r.h / 2.0 + label_size * 0.35,
            label_size,
            Color::new(0.6, 0.85, 0.5, 1.0),
        );
        if hover && clicked {
            return *choice;
        }
    }

    // Bottom controls are stacked with fixed gaps so the opponent count,
    // difficulty picker and Back button never overlap on any window size.
    let diff_top = if phone { h - 80.0 } else { h - 96.0 };
    let oy = diff_top - 50.0;
    // Opponent count picker.
    center_text("Computer opponents", w / 2.0, oy, 14.0, gray());
    let ow = 56.0;
    let oh = 28.0;
    let ogap = 8.0;
    let ox = (w - (ow * 3.0 + ogap * 2.0)) / 2.0;
    for k in 1..=3u32 {
        let r = Rect::new(ox + (k - 1) as f32 * (ow + ogap), oy + 8.0, ow, oh);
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
    let n = Difficulty::ALL.len() as f32;
    let dgap = 8.0;
    let dw = if phone {
        (w - 20.0 - dgap * (n - 1.0)) / n
    } else {
        108.0
    };
    let dh = 34.0;
    let dx = (w - (dw * n + dgap * (n - 1.0))) / 2.0;
    for (i, d) in Difficulty::ALL.iter().enumerate() {
        let r = Rect::new(dx + i as f32 * (dw + dgap), diff_top, dw, dh);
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
        let size = fit_text_size(d.name(), r.w - 8.0, 15.0, 8.0);
        center_text(
            d.name(),
            r.x + r.w / 2.0,
            r.y + r.h / 2.0 + size * 0.35,
            size,
            if sel { gold() } else { parchment() },
        );
        if hover && clicked {
            return MapChoice::Difficulty(*d);
        }
    }

    let back = if phone {
        Rect::new((w - 120.0) / 2.0, h - 38.0, 120.0, 30.0)
    } else {
        Rect::new(x0, h - 52.0, 130.0, 34.0)
    };
    // (Back sits below the difficulty row; diff_top leaves at least a gap.)
    if small_text_button(back, "< BACK", mouse, clicked) {
        return MapChoice::Back;
    }
    if is_key_pressed(KeyCode::Escape) {
        return MapChoice::Back;
    }
    MapChoice::None
}

pub fn draw_saves_menu(entries: &[SaveEntry]) -> SavesChoice {
    let _ui = UiCamera::new();
    let w = ui_size().x;
    let h = ui_size().y;
    menu_background(w, h);
    center_text(
        "SAVED GAMES",
        w / 2.0,
        h * 0.09,
        fit_text_size("SAVED GAMES", w - 20.0, 46.0, 20.0),
        gold(),
    );
    center_text(
        "Choose a save to load",
        w / 2.0,
        h * 0.09 + 24.0,
        17.0,
        parchment(),
    );

    let mouse = ui_mouse();
    let clicked = ui_clicked();

    let panel_w = (w - if compact() { 20.0 } else { 120.0 }).min(880.0);
    let x0 = (w - panel_w) / 2.0;
    let top = h * if compact() { 0.16 } else { 0.20 };
    let row_h = 72.0;
    let max_rows = (((h - top - if compact() { 64.0 } else { 80.0 }) / row_h) as usize).max(1);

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
        let label = "LOAD >";
        let label_size = (r.h * 0.22).clamp(8.0, 15.0);
        let lw = measure_text(label, None, label_size as u16, 1.0).width;
        let summary_size = fit_text_size(&e.summary, r.w - 40.0 - lw, 20.0, 8.0);
        draw_text(&e.summary, r.x + 12.0, r.y + r.h * 0.45, summary_size, parchment());
        let detail_size = fit_text_size(&e.detail, r.w - 40.0, 14.0, 7.0);
        draw_text(
            &e.detail,
            r.x + 12.0,
            r.y + r.h * 0.78,
            detail_size,
            gray(),
        );
        draw_text(
            label,
            r.x + r.w - 12.0 - lw,
            r.y + r.h / 2.0 + label_size * 0.35,
            label_size,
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
    let _ui = UiCamera::new();
    let w = ui_size().x;
    let h = ui_size().y;
    draw_rectangle(0.0, 0.0, w, h, Color::new(0.0, 0.0, 0.0, 0.62));
    let (title, col) = match g.outcome {
        Some(Outcome::Victory) => ("VICTORY", gold()),
        Some(Outcome::Defeat) => ("DEFEAT", Color::new(0.9, 0.3, 0.25, 1.0)),
        None => return OutcomeChoice::None,
    };
    let phone = compact();
    let top = h * 0.30;
    center_text(
        title,
        w / 2.0,
        top,
        fit_text_size(title, w - 24.0, 80.0, 28.0),
        col,
    );
    let level_name = g
        .level_id
        .and_then(|i| LEVELS.get(i))
        .map(|l| l.name)
        .unwrap_or(if g.outbox.is_some() { "Multiplayer" } else { "Skirmish" });
    center_text(
        level_name,
        w / 2.0,
        top + if phone { 30.0 } else { 38.0 },
        fit_text_size(level_name, w - 20.0, if phone { 18.0 } else { 22.0 }, 10.0),
        parchment(),
    );
    let stats_line = format!(
        "Game time {}  /  Units lost {}  /  Enemies slain {}",
        g.clock(),
        g.losses,
        g.kills
    );
    center_text(
        &stats_line,
        w / 2.0,
        top + if phone { 54.0 } else { 68.0 },
        fit_text_size(&stats_line, w - 20.0, if phone { 14.0 } else { 18.0 }, 8.0),
        parchment(),
    );

    let mouse = ui_mouse();
    let clicked = ui_clicked();

    let mut labels: Vec<(&str, OutcomeChoice)> = Vec::new();
    if g.outbox.is_none() {
        labels.push(("REPLAY", OutcomeChoice::Replay));
    }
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

    let mut picked = OutcomeChoice::None;
    if phone {
        let bw = (w - 48.0).min(280.0);
        let bh = 46.0;
        let gap = 10.0;
        let total = labels.len() as f32 * bh + (labels.len() - 1) as f32 * gap;
        let mut y = (h * 0.52).min(h - 12.0 - total);
        let x = (w - bw) / 2.0;
        for (label, choice) in labels {
            if big_button(Rect::new(x, y, bw, bh), label, mouse, clicked) {
                picked = choice;
            }
            y += bh + gap;
        }
    } else {
        let gap = 14.0;
        let bw = 178.0;
        let total = labels.len() as f32 * bw + (labels.len() - 1) as f32 * gap;
        let mut x = w / 2.0 - total / 2.0;
        let y = h * 0.56;
        for (label, choice) in labels {
            let r = Rect::new(x, y, bw, 50.0);
            if small_text_button(r, label, mouse, clicked) {
                picked = choice;
            }
            x += bw + gap;
        }
    }

    if is_key_pressed(KeyCode::R) && g.outbox.is_none() {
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
    let _ui = UiCamera::new();
    let w = ui_size().x;
    let h = ui_size().y;
    draw_rectangle(0.0, 0.0, w, h, Color::new(0.0, 0.0, 0.0, 0.45));
    center_text(
        "PAUSED",
        w / 2.0,
        h / 2.0,
        fit_text_size("PAUSED", w - 20.0, 56.0, 20.0),
        gold(),
    );
    center_text(
        "Press P to resume",
        w / 2.0,
        h / 2.0 + 36.0,
        fit_text_size("Press P to resume", w - 20.0, 20.0, 9.0),
        parchment(),
    );
}

/// In-game Escape menu: resume, load a saved game (with the save list) or
/// inspect the player's stats.
pub fn draw_escape_menu(g: &Game, entries: &[SaveEntry], view: EscapeView) -> EscapeChoice {
    let _ui = UiCamera::new();
    let w = ui_size().x;
    let h = ui_size().y;
    let phone = compact();
    draw_rectangle(0.0, 0.0, w, h, Color::new(0.0, 0.0, 0.0, 0.62));
    let mouse = ui_mouse();
    let clicked = ui_clicked();
    let mission = g
        .level_id
        .and_then(|i| LEVELS.get(i))
        .map(|l| l.name)
        .unwrap_or(if g.outbox.is_some() { "Multiplayer" } else { "Skirmish" });

    match view {
        EscapeView::Main => {
            let pw = if phone { (w - 24.0).min(360.0) } else { 360.0 };
            let bh = if phone { 44.0 } else { 48.0 };
            let ph = if phone {
                70.0 + 5.0 * (bh + 10.0) - 10.0 + 28.0
            } else {
                454.0
            };
            let x = (w - pw) / 2.0;
            let y = (h - ph) / 2.0;
            draw_rectangle(x, y, pw, ph, Color::new(0.09, 0.08, 0.06, 0.98));
            draw_rectangle_lines(x, y, pw, ph, 2.0, gold());
            let title_size = fit_text_size(
                "GAME MENU",
                pw - 24.0,
                if phone { 26.0 } else { 32.0 },
                14.0,
            );
            center_text(
                "GAME MENU",
                w / 2.0,
                y + if phone { 32.0 } else { 48.0 },
                title_size,
                gold(),
            );
            let sub = format!("{mission}  /  {}", g.clock());
            center_text(
                &sub,
                w / 2.0,
                y + if phone { 52.0 } else { 74.0 },
                fit_text_size(&sub, pw - 20.0, if phone { 12.0 } else { 16.0 }, 8.0),
                gray(),
            );

            let mut choice = EscapeChoice::None;
            let pad = if phone { 16.0 } else { 36.0 };
            let bw = pw - pad * 2.0;
            let mut by = y + if phone { 68.0 } else { 102.0 };
            let buttons = [
                ("RESUME", EscapeChoice::Resume),
                ("SAVE GAME", EscapeChoice::Save),
                ("LOAD GAME", EscapeChoice::OpenSaves),
                ("STATS", EscapeChoice::OpenStats),
                ("MAIN MENU", EscapeChoice::MainMenu),
            ];
            let shared = g.outbox.is_some();
            for (label, c) in buttons {
                // A match with other people cannot be saved or reloaded.
                if shared && matches!(c, EscapeChoice::Save | EscapeChoice::OpenSaves) {
                    continue;
                }
                let label = if shared && c == EscapeChoice::MainMenu { "RESIGN AND LEAVE" } else { label };
                if big_button(Rect::new(x + pad, by, bw, bh), label, mouse, clicked) {
                    choice = c;
                }
                by += bh + 10.0;
            }
            center_text(
                if phone { "Tap RESUME to continue" } else { "Esc resumes" },
                w / 2.0,
                y + ph - 14.0,
                if phone { 12.0 } else { 14.0 },
                gray(),
            );
            choice
        }
        EscapeView::Saves => {
            let pad = if phone { 24.0 } else { 80.0 };
            let pw = (w - pad).min(760.0);
            let ph = (h - pad).min(560.0);
            let x = (w - pw) / 2.0;
            let y = (h - ph) / 2.0;
            draw_rectangle(x, y, pw, ph, Color::new(0.09, 0.08, 0.06, 0.98));
            draw_rectangle_lines(x, y, pw, ph, 2.0, gold());
            let tsize = fit_text_size(
                "SAVED GAMES",
                pw - 20.0,
                if phone { 22.0 } else { 30.0 },
                12.0,
            );
            center_text(
                "SAVED GAMES",
                w / 2.0,
                y + if phone { 28.0 } else { 44.0 },
                tsize,
                gold(),
            );

            let top = y + if phone { 46.0 } else { 72.0 };
            let row_h = if phone { 50.0 } else { 64.0 };
            let max_rows = (((ph - (top - y) - 52.0) / row_h) as usize).max(1);
            if entries.is_empty() {
                center_text(
                    "No saved games yet",
                    w / 2.0,
                    top + 36.0,
                    fit_text_size(
                        "No saved games yet",
                        pw - 20.0,
                        if phone { 18.0 } else { 22.0 },
                        10.0,
                    ),
                    parchment(),
                );
                center_text(
                    "Use SAVE GAME (or F5) to save one.",
                    w / 2.0,
                    top + 62.0,
                    fit_text_size(
                        "Use SAVE GAME (or F5) to save one.",
                        pw - 20.0,
                        if phone { 12.0 } else { 15.0 },
                        8.0,
                    ),
                    gray(),
                );
            }
            let inset = if phone { 10.0 } else { 24.0 };
            for (i, e) in entries.iter().take(max_rows).enumerate() {
                let r = Rect::new(
                    x + inset,
                    top + i as f32 * row_h,
                    pw - inset * 2.0,
                    row_h - 6.0,
                );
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
                let label = "LOAD >";
                let lsize = if phone { 12.0 } else { 15.0 };
                let lw = measure_text(label, None, lsize as u16, 1.0).width;
                let max_t = (r.w - 24.0 - lw).max(40.0);
                let ssize = fit_text_size(
                    &e.summary,
                    max_t,
                    if phone { 15.0 } else { 18.0 },
                    8.0,
                );
                draw_text(&e.summary, r.x + 10.0, r.y + r.h * 0.48, ssize, parchment());
                let dsize = fit_text_size(
                    &e.detail,
                    r.w - 20.0,
                    if phone { 12.0 } else { 13.0 },
                    7.0,
                );
                draw_text(&e.detail, r.x + 10.0, r.y + r.h * 0.82, dsize, gray());
                draw_text(
                    label,
                    r.x + r.w - 10.0 - lw,
                    r.y + r.h / 2.0 + lsize * 0.35,
                    lsize,
                    Color::new(0.6, 0.85, 0.5, 1.0),
                );
                if hover && clicked {
                    return EscapeChoice::Load(i);
                }
            }

            let back = Rect::new(
                x + inset,
                y + ph - (if phone { 42.0 } else { 48.0 }),
                if phone { 104.0 } else { 130.0 },
                if phone { 30.0 } else { 32.0 },
            );
            if small_text_button(back, "< BACK", mouse, clicked) {
                return EscapeChoice::Back;
            }
            EscapeChoice::None
        }
        EscapeView::Stats => {
            let pad = if phone { 24.0 } else { 80.0 };
            let pw = (w - pad).min(540.0);
            let ph = (h - pad).min(560.0);
            let x = (w - pw) / 2.0;
            let y = (h - ph) / 2.0;
            draw_rectangle(x, y, pw, ph, Color::new(0.09, 0.08, 0.06, 0.98));
            draw_rectangle_lines(x, y, pw, ph, 2.0, gold());
            let tsize = fit_text_size(
                "STATS",
                pw - 20.0,
                if phone { 22.0 } else { 30.0 },
                12.0,
            );
            center_text(
                "STATS",
                w / 2.0,
                y + if phone { 28.0 } else { 44.0 },
                tsize,
                gold(),
            );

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
            let fsize = if phone { 12.0 } else { 17.0 };
            let step = if phone { 25.0 } else { 31.0 };
            let mut ry = y + if phone { 62.0 } else { 90.0 };
            let inset = if phone { 16.0 } else { 36.0 };
            for (label, value) in rows {
                draw_text(label, x + inset, ry, fsize, gray());
                let vw = measure_text(&value, None, fsize as u16, 1.0).width;
                draw_text(&value, x + pw - inset - vw, ry, fsize, parchment());
                ry += step;
            }

            let back = Rect::new(
                x + inset,
                y + ph - (if phone { 42.0 } else { 48.0 }),
                if phone { 104.0 } else { 130.0 },
                if phone { 30.0 } else { 32.0 },
            );
            if small_text_button(back, "< BACK", mouse, clicked) {
                return EscapeChoice::Back;
            }
            EscapeChoice::None
        }
    }
}

/// A mission's story and goal, shown before it starts.
pub fn draw_briefing(level: &Level, objective: &str) {
    let _ui = UiCamera::new();
    let w = ui_size().x;
    let h = ui_size().y;
    let (size, line_h) = if compact() { (13.0, 18.0) } else { (18.0, 26.0) };
    let pw = (w - 24.0).min(640.0);
    let story = wrap_text(level.story, pw - 40.0, size);
    let goal = wrap_text(&format!("Objective: {objective}"), pw - 40.0, size);
    let ph = (story.len() + goal.len()) as f32 * line_h + 120.0;
    let r = Rect::new((w - pw) / 2.0, (h - ph) / 2.0, pw, ph);
    draw_rectangle(0.0, 0.0, w, h, Color::new(0.0, 0.0, 0.0, 0.55));
    draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.09, 0.08, 0.06, 0.98));
    draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, gold());
    let title = fit_text_size(level.name, pw - 40.0, 30.0, 14.0);
    center_text(level.name, w / 2.0, r.y + 40.0, title, gold());
    let mut y = r.y + 72.0;
    for (lines, color, gap) in [(story, parchment(), 12.0), (goal, gold(), 0.0)] {
        for l in lines {
            draw_text(&l, r.x + 20.0, y, size, color);
            y += line_h;
        }
        y += gap;
    }
    center_text("Click or tap to begin", w / 2.0, r.y + r.h - 14.0, 13.0, gray());
}

pub fn draw_help() {
    let _ui = UiCamera::new();
    let w = ui_size().x;
    let h = ui_size().y;
    let panel_w = (w - 32.0).min(680.0);
    let r = Rect::new((w - panel_w) / 2.0, 18.0, panel_w, (h - 36.0).min(720.0));
    draw_rectangle(0.0, 0.0, w, h, Color::new(0.0, 0.0, 0.0, 0.55));
    draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.09, 0.08, 0.06, 0.98));
    draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, gold());
    if compact() {
        let tsize = fit_text_size("CONTROLS", r.w - 20.0, 22.0, 12.0);
        center_text("CONTROLS", w / 2.0, r.y + 34.0, tsize, gold());
        let lines = [
            "Tap a unit or building to select it. Drag on the map to box-select your units.",
            "Double-tap the map to move there; double-tap a resource, enemy or damaged building to gather, attack, build or repair.",
            "Pan the map by dragging with two fingers; pinch with two fingers or use the - + buttons to zoom.",
            "Tap the ? button in the top bar for these controls again.",
            "Villagers gather berries, wood, gold and stone; drop at the Town Center. Build houses for population, barracks for infantry, an archery range for archers, a stable for cavalry, a siege workshop for siege engines and towers to defend.",
            "Advance ages at the Town Center to strengthen your army. Complete the mission objective to win; if your Town Center falls you are defeated.",
            "The game autosaves while you play and when you open the menu: choose LOAD GAME to continue from the latest save.",
            "Top-bar buttons: pause ||, speed, menu (save / load / stats), zoom - + and ? help.",
        ];
        let max_w = r.w - 24.0;
        let line_h = 13.0;
        let size = 10.5;
        let mut y = r.y + 52.0;
        for l in lines {
            for line in wrap_text(l, max_w, size) {
                draw_text(&line, r.x + 12.0, y, size, parchment());
                y += line_h;
            }
            y += 4.0;
        }
        center_text(
            "Tap anywhere to close",
            w / 2.0,
            r.y + r.h - 14.0,
            11.0,
            Color::new(0.7, 0.66, 0.55, 1.0),
        );
        return;
    }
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
        "Space / middle drag pan the map",
        "Mouse wheel           zoom",
        "H                     select all Town Centers",
        ".                     cycle idle villagers",
        "Q / W / E / R         command-panel hotkeys",
        "A then click          attack-move with soldiers",
        "X                     stop selected units",
        "Delete / Backspace    delete selection, or cancel a construction",
        "L                     lock / unlock selected gates",
        "P                     pause      M  mute      Esc  menu      F1  this help",
        "F5 / F9               save / load game  (also Cmd/Ctrl+S / O)",
        "Autosave              every few seconds; latest appears in LOAD GAME",
        "Esc                   cancel placement / clear selection",
        "",
        "Villagers gather food from berries, wood from trees,",
        "gold and stone from mines, and drop it at the Town Center.",
        "Build houses for population, barracks for infantry, an archery",
        "range for archers, a stable for cavalry, a siege workshop for",
        "siege engines, and watch towers to defend; advance through the ages to",
        "strengthen your army. Rally a Town Center onto a resource",
        "and new villagers start gathering it. Damaged buildings and",
        "military vehicles can be repaired: select a villager and right-click",
        "the target (costs half of its original price per full repair).",
        "Preachers heal wounded allies and convert enemy units: right-click",
        "an enemy unit to channel; moving or taking damage interrupts it.",
        "Outside the campaign, a Wonder that stands for 3:20 wins the game. So",
        "does keeping every relic in your Temples: Preachers carry them home.",
        "",
        "Complete the mission objective to win.",
        "If your Town Center is destroyed, you are defeated.",
    ];
    let line_h = ((r.h - 100.0) / lines.len() as f32).clamp(10.0, 21.0);
    let size = (line_h * 0.8).min(16.0);
    let mut y = r.y + 74.0;
    for l in lines {
        let size = fit_text_size(l, r.w - 48.0, size, 8.0);
        draw_text(l, r.x + 24.0, y, size, parchment());
        y += line_h;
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
