//! Age of Rust - an isometric RTS in the spirit of Age of Empires.

mod ai;
mod buildings;
mod entity;
mod game;
mod ground;
mod levels;
mod map;
mod model;
mod music;
mod net;
mod player;
mod render;
mod sfx;
mod storage;
mod ui;
mod units;
mod util;

use macroquad::prelude::*;

use ai::Difficulty;
use entity::Kind;
use game::{Command, Game, MapKind, Order, Outcome, SaveEntry};
use levels::{CampaignProgress, LEVELS, PROGRESS_FILE};
use music::{Music, Track};
use net::Net;
use player::{Civ, Tech};
use sfx::{Sfx, SfxEvent};
use ui::{
    EscapeChoice, EscapeView, LevelChoice, MapChoice, MenuChoice, OutcomeChoice, SavesChoice,
    SettingsChoice, UiAction, NetChoice,
};
use util::{Camera, MAP_H, MAP_W, Rng};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Menu,
    Levels,
    Maps,
    Multiplayer,
    Saves,
    Settings,
    Playing,
}

fn window_conf() -> Conf {
    Conf {
        window_title: "Age of Rust".to_owned(),
        window_width: 1280,
        window_height: 800,
        high_dpi: true,
        window_resizable: true,
        sample_count: 4,
        ..Default::default()
    }
}

fn random_seed() -> u64 {
    // AOE_SEED pins the world seed so renders and tests are reproducible.
    if let Ok(v) = std::env::var("AOE_SEED") {
        if let Ok(seed) = v.parse::<u64>() {
            return seed;
        }
    }
    // No OS clock in the browser; now_secs falls back to macroquad's timer there.
    let t = util::now_secs();
    t ^ 0x9E37_79B9_7F4A_7C15
}

/// Fills the start area with one of everything (see AOE_SCREEN).
fn gallery(game: &mut Game, cam: &mut Camera) {
    let c = vec2(MAP_W as f32 / 2.0, MAP_H as f32 / 2.0).floor();
    let sea = std::env::var("AOE_SCREEN").is_ok_and(|v| v == "gallery-sea");
    let zoom = std::env::var("AOE_ZOOM").ok().and_then(|v| v.parse().ok());
    *game = Game::new_with_opponents(1, game::MapKind::ALL[0], 3);
    // Keep the rival bases so that nobody has won yet.
    game.entities.retain(|e| e.kind == Kind::TownCenter);
    game.ais.clear();
    game.selected.clear();
    for y in 0..MAP_H {
        for x in 0..MAP_W {
            let wet = sea && (y as f32) < c.y + 4.0;
            game.map.set(x, y, if wet { map::Terrain::Water } else { map::Terrain::Grass });
        }
    }
    game.ford.fill(false);
    // Rows run across the screen: +x -y is right, +x +y is down.
    let at = |right: f32, down: f32| c + vec2(right + down, down - right);
    if sea {
        for (i, kind) in [Kind::FishingBoat, Kind::TransportShip, Kind::WarShip, Kind::Galleon].into_iter().enumerate() {
            for turn in 0..3 {
                let id = game.spawn_unit(kind, turn, at(i as f32 * 2.6 - 4.0, turn as f32 * 2.2 - 4.5));
                game.entity_mut(id).unwrap().facing = turn as f32 * 2.1;
            }
        }
        game.spawn_building_at_center(Kind::Dock, 0, at(-2.0, 3.0), true);
    } else {
        use Kind::*;
        let troops = [Villager, Militia, Spearman, Archer, Preacher, Longbowman, AxeThrower, Berserker, Knight, HorseArcher, Mangudai, Chariot, BatteringRam, Catapult];
        for (i, kind) in troops.into_iter().enumerate() {
            for turn in 0..3 {
                let id = game.spawn_unit(kind, turn, at(i as f32 * 1.05 - 6.8, turn as f32 * 1.1 + 2.6));
                game.entity_mut(id).unwrap().facing = turn as f32 * 2.1 + 0.4;
            }
        }
        let halls = [TownCenter, Barracks, ArcheryRange, Stable, SiegeWorkshop, Temple, House, WatchTower, Farm, Gate, Wall, House, Blacksmith, Market, Wonder];
        for (i, kind) in halls.into_iter().enumerate() {
            let (col, row) = ((i % 8) as f32, (i / 8) as f32);
            let id = game.spawn_building_at_center(kind, 0, at(col * 2.4 - 8.4, row * 2.8 - 3.0), i != 11);
            if i == 11 {
                game.entity_mut(id).unwrap().build_progress = 0.6;
            }
        }
        for (i, kind) in [Relic, Tree, Tree, Tree, BerryBush, GoldMine, StoneMine].into_iter().enumerate() {
            game.spawn_resource(kind, at(i as f32 - 3.0, 6.2));
        }
    }
    cam.center = if zoom.is_some() && !sea { at(0.0, 3.6) } else { c };
    cam.zoom = zoom.unwrap_or(1.0);
}

/// Save the running game into a timestamped autosave slot, replacing the
/// previous autosave. Works on desktop (files) and in the browser
/// (localStorage) through `storage`.
fn write_autosave(game: &Game) -> bool {
    let path = format!("savegame-auto-{}.json", storage::now_secs());
    if game.save_to_file(&path).is_err() {
        return false;
    }
    // Keep only the newest autosave, including autosaves left behind by
    // earlier browser sessions.
    for (name, _) in storage::list_files() {
        if name != path && name.contains("-auto-") {
            storage::remove_file(&name);
        }
    }
    true
}

#[macroquad::main(window_conf)]
async fn main() {
    ui::refresh_layout();
    let smoke = std::env::var("AOE_SMOKE").is_ok();
    let screenshot = std::env::var("AOE_SCREENSHOT").ok();
    let mut game = Game::new(random_seed());
    let mut sfx = Sfx::new().await;
    let mut music = Music::new().await;
    if storage::start_muted() {
        sfx.toggle_mute();
        music.set_muted(true);
    }
    let mut cam = Camera::new();
    cam.center = game.bases[game.player as usize];
    if ui::compact() {
        // Phones have tiny CSS pixels; start a bit closer in.
        cam.zoom = 1.6;
    }
    // AOE_SCREEN=gallery lines up every unit and building for a visual check.
    if std::env::var("AOE_SCREEN").is_ok_and(|v| v.starts_with("gallery")) {
        gallery(&mut game, &mut cam);
    }
    let mut saves: Vec<SaveEntry> = Vec::new();
    let mut difficulty = Difficulty::Medium;
    let mut opponents = 1u32;
    let mut civ = Civ::Britons;
    let mut net_map = MapKind::Lakes;
    let mut net_message = String::new();
    // An invitation link goes straight to its lobby.
    let mut code = net::invited_room().unwrap_or_default();
    let mut net = (!code.is_empty()).then(|| Net::join(&code, civ));
    let screen_env = std::env::var("AOE_SCREEN").ok();
    let mut screen = if smoke || screenshot.is_some() {
        match screen_env.as_deref() {
            Some("menu") => Screen::Menu,
            Some("levels") => Screen::Levels,
            Some("maps") => Screen::Maps,
            Some("multiplayer") => Screen::Multiplayer,
            Some("saves") => Screen::Saves,
            Some("settings") => Screen::Settings,
            _ => Screen::Playing,
        }
    } else if !code.is_empty() {
        Screen::Multiplayer
    } else {
        Screen::Menu
    };
    if screen == Screen::Saves {
        saves = Game::list_saves();
    }
    let mut progress = CampaignProgress::load(PROGRESS_FILE);
    let mut help = false;
    // The story of a mission, shown before it starts.
    let mut briefing = screen_env.as_deref() == Some("briefing");
    if briefing {
        game = Game::new_level_with_seed(LEVELS.len() - 1, 0);
    }
    let mut escape: Option<EscapeView> = match screen_env.as_deref() {
        Some("escape") => Some(EscapeView::Main),
        Some("loadgame") => Some(EscapeView::Saves),
        Some("stats") => Some(EscapeView::Stats),
        _ => None,
    };
    let mut drag_start: Option<Vec2> = None;
    let mut attack_move = false;
    let mut last_click: Option<(f64, Vec2, u32)> = None;
    let mut last_tap: Option<(f64, Vec2, Vec<u32>)> = None;
    let mut last_pinch: Option<(Vec2, f32)> = None;
    let mut last_touch: f64 = -10.0;
    let mut last_group_tap: Option<(f64, usize)> = None;
    let mut last_mouse: Vec2 = mouse_position().into();
    let mut last_autosave: f64 = macroquad::time::get_time();
    let mut frames = 0u32;

    loop {
        ui::refresh_layout();
        ui::tick_pointer();
        let dt = get_frame_time().min(0.05);
        let now_t = macroquad::time::get_time();
        // Periodic autosave while a mission / skirmish is in progress.
        // Skipped for automated smoke/screenshot runs so they leave no files.
        if screen == Screen::Playing
            && !smoke
            && screenshot.is_none()
            && game.outcome.is_none()
            && !help
            && net.is_none()
            && now_t - last_autosave >= 6.0
        {
            write_autosave(&game);
            last_autosave = now_t;
        }
        if !touches().is_empty() {
            last_touch = macroquad::time::get_time();
        }
        let mouse: Vec2 = mouse_position().into();
        cam.viewport = vec2(screen_width(), screen_height());
        music.play(if screen == Screen::Playing {
            Track::Battle
        } else {
            Track::Menu
        });
        if is_key_pressed(KeyCode::M) {
            let muted = sfx.toggle_mute();
            music.set_muted(muted);
            if screen == Screen::Playing {
                game.notify(if muted { "Sound muted" } else { "Sound on" });
            }
        }

        if let Some(n) = &mut net {
            let (started, alive) = n.poll(&mut game);
            if let Some(g) = started {
                game = g;
                cam = Camera::new();
                cam.center = game.bases[game.player as usize];
                drag_start = None;
                attack_move = false;
                help = false;
                escape = None;
                screen = Screen::Playing;
            }
            net_message = n.message.clone();
            if !alive {
                let playing = screen == Screen::Playing;
                if net_message.is_empty() || net_message == net::CONNECTING {
                    net_message = if playing || n.lobby.is_some() {
                        "The connection to the game was lost".to_string()
                    } else {
                        "Could not reach the multiplayer server".to_string()
                    };
                }
                net = None;
                // A finished match can still show its result.
                if playing && game.outcome.is_none() {
                    screen = Screen::Multiplayer;
                }
            }
        }

        if screen == Screen::Multiplayer {
            let lobby = net.as_ref().and_then(|n| n.lobby.as_ref());
            let choice = ui::draw_multiplayer(lobby, &net_message, civ, net_map, &code);
            if choice != NetChoice::None {
                sfx.play(SfxEvent::Click);
            }
            match choice {
                NetChoice::Civ(c) => {
                    civ = c;
                    if let Some(n) = &net {
                        n.set_civ(c);
                    }
                }
                NetChoice::Map(m) => net_map = m,
                NetChoice::Create => {
                    // Hang up first: there is only one line.
                    drop(net.take());
                    net = Some(Net::create(net_map, civ));
                }
                NetChoice::Digit(d) if code.len() < 6 => {
                    code.push(d);
                    if code.len() == 6 {
                        drop(net.take());
                        net = Some(Net::join(&code, civ));
                    }
                }
                NetChoice::Erase => {
                    code.pop();
                }
                NetChoice::CopyInvite => {
                    if let Some(l) = lobby {
                        net::copy_invite(&l.code);
                    }
                }
                NetChoice::Begin => {
                    if let Some(n) = &net {
                        n.begin();
                    }
                }
                NetChoice::Back => {
                    net_message.clear();
                    code.clear();
                    if net.take().is_none_or(|n| n.lobby.is_none()) {
                        screen = Screen::Menu;
                    }
                }
                NetChoice::Digit(_) | NetChoice::None => {}
            }
        } else if screen == Screen::Menu {
            match ui::draw_menu() {
                MenuChoice::Multiplayer => {
                    sfx.play(SfxEvent::Click);
                    screen = Screen::Multiplayer;
                }
                MenuChoice::Campaign => {
                    sfx.play(SfxEvent::Click);
                    screen = Screen::Levels;
                }
                MenuChoice::Skirmish => {
                    sfx.play(SfxEvent::Click);
                    screen = Screen::Maps;
                }
                MenuChoice::LoadGame => {
                    sfx.play(SfxEvent::Click);
                    saves = Game::list_saves();
                    screen = Screen::Saves;
                }
                MenuChoice::Settings => {
                    sfx.play(SfxEvent::Click);
                    screen = Screen::Settings;
                }
                MenuChoice::None => {}
            }
        } else if screen == Screen::Settings {
            match ui::draw_settings(!sfx.muted, !music.is_muted()) {
                SettingsChoice::ToggleSound => {
                    let muted = sfx.toggle_mute();
                    if !muted {
                        sfx.play(SfxEvent::Click);
                    }
                }
                SettingsChoice::ToggleMusic => {
                    music.set_muted(!music.is_muted());
                    sfx.play(SfxEvent::Click);
                }
                SettingsChoice::Back => {
                    sfx.play(SfxEvent::Click);
                    screen = Screen::Menu;
                }
                SettingsChoice::None => {}
            }
        } else if screen == Screen::Saves {
            match ui::draw_saves_menu(&saves) {
                SavesChoice::Load(i) => {
                    if let Some(entry) = saves.get(i) {
                        match Game::load_from_file(&entry.path) {
                            Ok(mut loaded) => {
                                sfx.play(SfxEvent::Click);
                                loaded.notify("Game loaded");
                                cam = Camera::new();
                                cam.center = loaded.selection_center().unwrap_or(loaded.bases[loaded.player as usize]);
                                cam.clamp();
                                game = loaded;
                                briefing = false;
                                drag_start = None;
                                attack_move = false;
                                screen = Screen::Playing;
                            }
                            Err(e) => {
                                game.notify(format!("Load failed: {e}"));
                                saves = Game::list_saves();
                            }
                        }
                    }
                }
                SavesChoice::Back => {
                    sfx.play(SfxEvent::Click);
                    screen = Screen::Menu;
                }
                SavesChoice::None => {}
            }
        } else if screen == Screen::Levels {
            match ui::draw_level_select(&progress) {
                LevelChoice::Start(i) => {
                    sfx.play(SfxEvent::Click);
                    game = Game::new_level_with_seed(i, random_seed());
                    briefing = true;
                    cam = Camera::new();
                    cam.center = game.bases[game.player as usize];
                    drag_start = None;
                    attack_move = false;
                    screen = Screen::Playing;
                }
                LevelChoice::Back => {
                    sfx.play(SfxEvent::Click);
                    screen = Screen::Menu;
                }
                LevelChoice::None => {}
            }
        } else if screen == Screen::Maps {
            match ui::draw_map_select(difficulty, opponents, civ) {
                MapChoice::Start(kind) => {
                    sfx.play(SfxEvent::Click);
                    game = Game::new_skirmish(random_seed(), kind, opponents, civ);
                    game.set_ai_difficulty(difficulty);
                    cam = Camera::new();
                    cam.center = game.bases[game.player as usize];
                    drag_start = None;
                    attack_move = false;
                    screen = Screen::Playing;
                }
                MapChoice::Random => {
                    sfx.play(SfxEvent::Click);
                    let seed = random_seed();
                    let mut rng = Rng::new(seed ^ 0xA5A5_5A5A_C3C3_3C3C);
                    let kind =
                        game::MapKind::ALL[rng.range(0, game::MapKind::ALL.len() as i32) as usize];
                    game = Game::new_skirmish(seed, kind, opponents, civ);
                    game.set_ai_difficulty(difficulty);
                    game.notify(format!("Map: {}", kind.name()));
                    cam = Camera::new();
                    cam.center = game.bases[game.player as usize];
                    drag_start = None;
                    attack_move = false;
                    screen = Screen::Playing;
                }
                MapChoice::Civ(c) => {
                    sfx.play(SfxEvent::Click);
                    civ = c;
                }
                MapChoice::Difficulty(d) => {
                    sfx.play(SfxEvent::Click);
                    difficulty = d;
                }
                MapChoice::Opponents(n) => {
                    sfx.play(SfxEvent::Click);
                    opponents = n;
                }
                MapChoice::Back => {
                    sfx.play(SfxEvent::Click);
                    screen = Screen::Menu;
                }
                MapChoice::None => {}
            }
        } else {
            let mod_key = is_key_down(KeyCode::LeftSuper)
                || is_key_down(KeyCode::RightSuper)
                || is_key_down(KeyCode::LeftControl)
                || is_key_down(KeyCode::RightControl);
            if net.is_none() && (is_key_pressed(KeyCode::F5) || (mod_key && is_key_pressed(KeyCode::S))) {
                let path = Game::new_save_path();
                match game.save_to_file(&path) {
                    Ok(()) => {
                        sfx.play(SfxEvent::Click);
                        game.notify("Game saved");
                    }
                    Err(e) => game.notify(format!("Save failed: {e}")),
                }
            }
            if net.is_none() && (is_key_pressed(KeyCode::F9) || (mod_key && is_key_pressed(KeyCode::O))) {
                match Game::newest_save() {
                    Some(path) => match Game::load_from_file(&path) {
                        Ok(mut loaded) => {
                            sfx.play(SfxEvent::Click);
                            loaded.notify("Game loaded");
                            cam.center = loaded.selection_center().unwrap_or(loaded.bases[loaded.player as usize]);
                            cam.clamp();
                            game = loaded;
                            briefing = false;
                            drag_start = None;
                            attack_move = false;
                        }
                        Err(e) => game.notify(format!("Load failed: {e}")),
                    },
                    None => game.notify("No saved games"),
                }
            }
            if is_key_pressed(KeyCode::F1) {
                help = !help;
            } else if is_key_pressed(KeyCode::Escape) {
                if help {
                    help = false;
                } else if briefing {
                    briefing = false;
                } else if let Some(view) = escape {
                    escape = if view == EscapeView::Main {
                        None
                    } else {
                        Some(EscapeView::Main)
                    };
                } else if game.placement.is_some() {
                    game.placement = None;
                } else if attack_move {
                    attack_move = false;
                } else if game.outcome.is_none() {
                    if net.is_none() {
                        write_autosave(&game);
                    }
                    last_autosave = macroquad::time::get_time();
                    saves = Game::list_saves();
                    escape = Some(EscapeView::Main);
                }
            }

            // A shared match runs on whatever menu this player has open.
            if let Some(n) = &mut net {
                n.advance(&mut game, dt);
            }
            if !help && !briefing {
                if escape.is_none() {
                    pan_camera(&mut cam, dt, mouse);
                    zoom_camera(&mut cam, mouse);
                    // Hold Space and drag to pan the map, hand-tool style.
                    if is_key_down(KeyCode::Space) && is_mouse_button_down(MouseButton::Left) {
                        cam.center -= Camera::un_iso((mouse - last_mouse) / cam.zoom);
                        drag_start = None;
                    }
                    // Drag with the middle mouse button to pan the map too.
                    if is_mouse_button_down(MouseButton::Middle) {
                        cam.center -= Camera::un_iso((mouse - last_mouse) / cam.zoom);
                        drag_start = None;
                    }
                    // Two fingers: drag to pan (follow the midpoint, the
                    // simulated mouse jumps between fingers) and spread or
                    // pinch to zoom around that midpoint.
                    let ts = touches();
                    if ts.len() >= 2 {
                        let mid = ts.iter().map(|t| t.position).sum::<Vec2>() / ts.len() as f32;
                        let spread = ts[0].position.distance(ts[1].position);
                        if let Some((prev_mid, prev_spread)) = last_pinch {
                            cam.center -= Camera::un_iso((mid - prev_mid) / cam.zoom);
                            if prev_spread > 1.0 && spread > 1.0 {
                                let before = cam.screen_to_world(mid);
                                cam.zoom =
                                    (cam.zoom * (spread / prev_spread)).clamp(min_zoom(), 2.6);
                                let after = cam.screen_to_world(mid);
                                cam.center += before - after;
                            }
                        }
                        last_pinch = Some((mid, spread));
                        drag_start = None;
                    } else {
                        last_pinch = None;
                    }
                    cam.clamp();
                    game.mouse_world = cam.screen_to_world(mouse);

                    if net.is_none() && is_key_pressed(KeyCode::P) {
                        game.paused = !game.paused;
                    }
                    if !game.paused && game.outcome.is_none() {
                        let steps = game.speed.round().max(1.0) as i32;
                        if net.is_none() {
                            for _ in 0..steps {
                                game.update(dt);
                            }
                        }
                        handle_game_input(
                            &mut game,
                            &cam,
                            mouse,
                            &mut drag_start,
                            &mut attack_move,
                            &mut last_click,
                            &mut last_tap,
                            &mut last_touch,
                        );
                        handle_hotkeys(&mut game, &mut cam, &mut attack_move);
                        handle_control_groups(&mut game, &mut cam, &mut last_group_tap);
                    }
                }
            }

            render::draw_game(&game, &cam);
            if let Some(start) = drag_start {
                if game.placement == Some(Kind::Wall) {
                    render::draw_wall_preview(&game, &cam, start, mouse);
                } else {
                    render::draw_drag_box(start, mouse);
                }
            }
            if attack_move {
                draw_circle(mouse.x, mouse.y, 6.0, Color::new(0.9, 0.25, 0.2, 0.75));
                draw_text(
                    "Attack-move",
                    mouse.x + 12.0,
                    mouse.y - 8.0,
                    16.0,
                    Color::new(0.95, 0.85, 0.7, 1.0),
                );
            }

            if help {
                ui::draw_help();
                if is_mouse_button_released(MouseButton::Left) {
                    help = false;
                }
            } else if let (true, Some(i)) = (briefing, game.level_id) {
                ui::draw_briefing(&LEVELS[i], &game.objective_text());
                if is_mouse_button_released(MouseButton::Left) || is_key_pressed(KeyCode::Enter) {
                    briefing = false;
                }
            } else {
                let actions = ui::draw_ui(&game, &cam);
                if !actions.is_empty() {
                    sfx.play(SfxEvent::Click);
                }
                if game.outcome.is_none() {
                    for a in actions {
                        match a {
                            UiAction::Menu => {
                                if net.is_none() {
                                    write_autosave(&game);
                                }
                                last_autosave = macroquad::time::get_time();
                                saves = Game::list_saves();
                                escape = Some(EscapeView::Main);
                            }
                            UiAction::Help => {
                                help = true;
                            }
                            other => apply_ui(other, &mut game, &mut cam),
                        }
                    }
                }
                if game.paused && escape.is_none() {
                    ui::draw_paused();
                }
                if let Some(view) = escape {
                    match ui::draw_escape_menu(&game, &saves, view) {
                        EscapeChoice::Resume => escape = None,
                        EscapeChoice::Save => {
                            let path = Game::new_save_path();
                            match game.save_to_file(&path) {
                                Ok(()) => {
                                    sfx.play(SfxEvent::Click);
                                    saves = Game::list_saves();
                                    escape = Some(EscapeView::Saves);
                                }
                                Err(e) => game.notify(format!("Save failed: {e}")),
                            }
                        }
                        EscapeChoice::OpenSaves => escape = Some(EscapeView::Saves),
                        EscapeChoice::OpenStats => escape = Some(EscapeView::Stats),
                        EscapeChoice::Back => escape = Some(EscapeView::Main),
                        EscapeChoice::MainMenu => {
                            sfx.play(SfxEvent::Click);
                            escape = None;
                            net = None;
                            screen = Screen::Menu;
                        }
                        EscapeChoice::Load(i) => {
                            if let Some(entry) = saves.get(i) {
                                match Game::load_from_file(&entry.path) {
                                    Ok(mut loaded) => {
                                        sfx.play(SfxEvent::Click);
                                        loaded.notify("Game loaded");
                                        cam = Camera::new();
                                        cam.center =
                                            loaded.selection_center().unwrap_or(loaded.bases[loaded.player as usize]);
                                        cam.clamp();
                                        game = loaded;
                                        briefing = false;
                                        drag_start = None;
                                        attack_move = false;
                                        escape = None;
                                    }
                                    Err(e) => game.notify(format!("Load failed: {e}")),
                                }
                            }
                        }
                        EscapeChoice::None => {}
                    }
                }
                if game.outcome.is_some() {
                    if game.outcome == Some(Outcome::Victory) {
                        if let Some(idx) = game.level_id {
                            if !progress.is_completed(idx) {
                                progress.complete(idx);
                                let _ = progress.save(PROGRESS_FILE);
                            }
                        }
                    }
                    let can_next = game.level_id.map(|i| i + 1 < LEVELS.len()).unwrap_or(false);
                    match ui::draw_outcome(&game, can_next) {
                        OutcomeChoice::Replay => {
                            sfx.play(SfxEvent::Click);
                            game = match game.level_id {
                                Some(i) => Game::new_level_with_seed(i, random_seed()),
                                None => {
                                    let mut g = Game::new_skirmish(random_seed(), game.map_kind, opponents, civ);
                                    g.set_ai_difficulty(difficulty);
                                    g
                                }
                            };
                            cam = Camera::new();
                            cam.center = game.bases[game.player as usize];
                            drag_start = None;
                            attack_move = false;
                        }
                        OutcomeChoice::Next => {
                            sfx.play(SfxEvent::Click);
                            if let Some(i) = game.level_id {
                                if i + 1 < LEVELS.len() {
                                    game = Game::new_level_with_seed(i + 1, random_seed());
                                    briefing = true;
                                    cam = Camera::new();
                                    cam.center = game.bases[game.player as usize];
                                    drag_start = None;
                                    attack_move = false;
                                }
                            }
                        }
                        OutcomeChoice::Menu => {
                            sfx.play(SfxEvent::Click);
                            net = None;
                            screen = if game.level_id.is_some() {
                                Screen::Levels
                            } else {
                                Screen::Menu
                            };
                        }
                        OutcomeChoice::None => {}
                    }
                }
            }

            for ev in game.drain_sounds() {
                sfx.play(ev);
            }
        }

        frames += 1;
        if let Some(path) = &screenshot {
            if frames == 25 {
                let img = get_screen_data();
                img.export_png(path);
                std::process::exit(0);
            }
        }
        if smoke && frames > 30 {
            std::process::exit(0);
        }
        last_mouse = mouse;
        next_frame().await;
    }
}

// ---------------------------------------------------------------------------
// Camera
// ---------------------------------------------------------------------------

/// Phones get a wider zoom-out range so the whole base fits on screen.
fn min_zoom() -> f32 {
    if ui::compact() {
        0.25
    } else {
        0.45
    }
}

fn pan_camera(cam: &mut Camera, dt: f32, mouse: Vec2) {
    let mut sx = 0.0;
    let mut sy = 0.0;
    if is_key_down(KeyCode::W) || is_key_down(KeyCode::Up) {
        sy -= 1.0;
    }
    if is_key_down(KeyCode::S) || is_key_down(KeyCode::Down) {
        sy += 1.0;
    }
    if is_key_down(KeyCode::A) || is_key_down(KeyCode::Left) {
        sx -= 1.0;
    }
    if is_key_down(KeyCode::D) || is_key_down(KeyCode::Right) {
        sx += 1.0;
    }
    if touches().is_empty() && !ui::compact() && !ui::mouse_over_ui(mouse) {
        // Top/bottom bar heights are in design units; the mouse and viewport
        // are in CSS pixels, so convert through the UI scale.
        let scale = ui::ui_scale();
        let top_h = ui::top_bar_h() * scale;
        let bot_h = ui::bottom_h() * scale;
        let edge = 10.0;
        if mouse.x < edge {
            sx -= 1.0;
        }
        if mouse.x > cam.viewport.x - edge {
            sx += 1.0;
        }
        if mouse.y > top_h + edge && mouse.y < cam.viewport.y - bot_h - edge {
            if mouse.y < top_h + edge * 2.0 {
                sy -= 1.0;
            }
            if mouse.y > cam.viewport.y - bot_h - edge * 2.0 {
                sy += 1.0;
            }
        }
    }
    if sx != 0.0 || sy != 0.0 {
        let world_dir = Camera::un_iso(vec2(sx, sy));
        // Hold Shift to sweep across the map quickly.
        let shift = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
        let speed = if shift { 1050.0 } else { 420.0 };
        cam.center += world_dir * speed * dt / cam.zoom;
    }
}

fn zoom_camera(cam: &mut Camera, mouse: Vec2) {
    let (_, wy) = mouse_wheel();
    if wy.abs() > 0.001 {
        let before = cam.screen_to_world(mouse);
        cam.zoom = (cam.zoom * 1.12f32.powf(wy)).clamp(min_zoom(), 2.6);
        let after = cam.screen_to_world(mouse);
        cam.center += before - after;
    }
}

// ---------------------------------------------------------------------------
// World input
// ---------------------------------------------------------------------------

fn handle_game_input(
    game: &mut Game,
    cam: &Camera,
    mouse: Vec2,
    drag_start: &mut Option<Vec2>,
    attack_move: &mut bool,
    last_click: &mut Option<(f64, Vec2, u32)>,
    last_tap: &mut Option<(f64, Vec2, Vec<u32>)>,
    last_touch: &mut f64,
) {
    let over_ui = ui::mouse_over_ui(mouse);
    let shift = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
    let space_held = is_key_down(KeyCode::Space);

    // Placement mode.
    if let Some(kind) = game.placement {
        if is_mouse_button_pressed(MouseButton::Right) {
            game.placement = None;
            return;
        }
        if kind == Kind::Wall {
            // Walls are painted: drag a line or a box to enclose an area.
            if is_mouse_button_pressed(MouseButton::Left) && !over_ui {
                *drag_start = Some(mouse);
            }
            if is_mouse_button_released(MouseButton::Left) {
                if let Some(start) = drag_start.take() {
                    let tiles =
                        game::wall_tiles_between(cam.screen_to_world(start), game.mouse_world);
                    let builders = builder_ids(game);
                    game.order(Order::Place { kind, tiles, builders });
                    if !shift {
                        game.placement = None;
                    }
                }
            }
            return;
        }
        if is_mouse_button_pressed(MouseButton::Left) && !over_ui {
            let tile = game.placement_tile();
            let p = &game.players[game.player as usize];
            if !game.can_place(kind, tile) {
                game.notify_error("Cannot build there");
            } else if !p.can_afford(&p.cost(kind)) {
                game.notify_error("Not enough resources");
            } else {
                let builders = builder_ids(game);
                game.order(Order::Place { kind, tiles: vec![tile], builders });
                if !shift {
                    game.placement = None;
                }
            }
        }
        return;
    }

    // Attack-move pending.
    if *attack_move {
        if is_mouse_button_pressed(MouseButton::Right) {
            *attack_move = false;
        } else if is_mouse_button_pressed(MouseButton::Left) && !over_ui {
            let ids = game.selected.clone();
            command(game, &ids, Command::AttackMove(game.mouse_world));
            *attack_move = false;
        }
        return;
    }

    if !space_held && is_mouse_button_pressed(MouseButton::Left) && !over_ui {
        *drag_start = Some(mouse);
    }
    if is_mouse_button_released(MouseButton::Left) {
        if let Some(start) = drag_start.take() {
            if !over_ui && !space_held {
                if start.distance(mouse) < 6.0 {
                    // Touch has no right button: a double tap gives the
                    // right-click command, using the selection from before
                    // the first tap (which may have changed it).
                    let now = macroquad::time::get_time();
                    if !touches().is_empty() || now - *last_touch < 0.2 {
                        *last_touch = -10.0;
                        if let Some((t, p, prev)) = last_tap.take() {
                            if now - t < 0.35 && p.distance(mouse) < 30.0 {
                                game.selected = prev;
                                right_click(game, cam, mouse);
                                return;
                            }
                        }
                        *last_tap = Some((now, mouse, game.selected.clone()));
                    }
                    let picked = game.pick(game.mouse_world, cam, mouse);
                    let now = macroquad::time::get_time();
                    let double_click = match (picked, *last_click) {
                        (Some(id), Some((t, p, last_id))) => {
                            id == last_id && now - t < 0.4 && p.distance(mouse) < 12.0
                        }
                        _ => false,
                    };
                    if double_click {
                        if let Some(id) = picked {
                            game.select_same_kind_on_screen(id, cam);
                        }
                    } else {
                        game.click_select(game.mouse_world, cam, mouse, shift);
                    }
                    *last_click = picked.map(|id| (now, mouse, id));
                } else {
                    let min = start.min(mouse);
                    let size = (mouse - start).abs();
                    game.box_select(Rect::new(min.x, min.y, size.x, size.y), cam, shift);
                }
            }
        }
    }
    if is_mouse_button_pressed(MouseButton::Right) && !over_ui {
        right_click(game, cam, mouse);
    }
}

/// Selected villagers that can build.
fn builder_ids(game: &Game) -> Vec<u32> {
    game.selected
        .iter()
        .copied()
        .filter(|id| {
            game.entity(*id)
                .map(|e| e.kind == Kind::Villager && e.owner == Some(game.player))
                .unwrap_or(false)
        })
        .collect()
}

fn command(game: &mut Game, ids: &[u32], cmd: Command) {
    game.order(Order::Units { ids: ids.to_vec(), cmd });
}

fn right_click(game: &mut Game, cam: &Camera, mouse: Vec2) {
    let selected = game.selected.clone();
    if selected.is_empty() {
        return;
    }
    let target = game.pick_target(game.mouse_world, cam, mouse);

    // Right-clicking the ground (or a resource) with a building selected sets
    // its rally point; a rally on a resource sends trained villagers there.
    let has_building = selected.iter().any(|id| {
        game.entity(*id)
            .map(|e| e.owner == Some(game.player) && e.kind.is_building())
            .unwrap_or(false)
    });
    if has_building {
        let target_info = target.and_then(|tid| game.entity(tid).map(|e| (e.kind, e.pos)));
        match target_info {
            None => {
                for id in &selected {
                    game.order(Order::Rally { building: *id, pos: game.mouse_world });
                }
                return;
            }
            Some((kind, pos)) if kind.is_resource() => {
                for id in &selected {
                    game.order(Order::Rally { building: *id, pos: pos });
                }
                return;
            }
            _ => {}
        }
    }

    // Soldiers board a friendly transport, and a loaded transport unloads
    // when told to go ashore. Both take priority over plain move orders.
    let target_info = target.and_then(|tid| game.entity(tid).map(|e| (tid, e.kind, e.owner)));
    let has_soldier = selected.iter().any(|id| {
        game.entity(*id)
            .map(|e| e.owner == Some(game.player) && e.kind.is_unit() && !e.kind.is_naval())
            .unwrap_or(false)
    });
    if let Some((tid, kind, owner)) = target_info {
        if owner == Some(game.player) && kind.is_transport() && has_soldier {
            command(game, &selected, Command::Board(tid));
            return;
        }
    }
    let transport = selected.iter().copied().find(|id| {
        game.entity(*id)
            .map(|e| e.owner == Some(game.player) && e.kind.is_transport() && !e.passengers.is_empty())
            .unwrap_or(false)
    });
    if let Some(tid) = transport {
        let clicked_transport = target_info.map(|(_, k, _)| k.is_transport()).unwrap_or(false);
        if game.is_land_point(game.mouse_world) && !clicked_transport {
            command(game, &[tid], Command::Unload(game.mouse_world));
            return;
        }
    }

    // Preachers fetch relics and bring them to a Temple.
    if let Some((tid, kind, owner)) = target_info {
        let fetch = kind == Kind::Relic;
        let home = kind == Kind::Temple && owner == Some(game.player);
        let preachers: Vec<u32> = selected_ids_of(game, Kind::Preacher)
            .into_iter()
            .filter(|id| fetch || (home && game.carried_relic(*id).is_some()))
            .collect();
        if !preachers.is_empty() {
            command(game, &preachers, Command::Relic(tid));
            return;
        }
        if fetch {
            game.notify_error("Only a Preacher can carry a relic");
        }
    }

    // Preachers convert enemy units. If soldiers are selected too, split the
    // order: Preachers channel while the rest attack.
    if let Some((tid, t)) = target.and_then(|tid| game.entity(tid).map(|e| (tid, e))) {
        if t.owner.is_some() && t.owner != Some(game.player) && t.kind.is_unit() && !t.kind.is_naval() {
            let preachers: Vec<u32> = selected
                .iter()
                .copied()
                .filter(|id| {
                    game.entity(*id)
                        .map(|e| e.owner == Some(game.player) && e.kind == Kind::Preacher)
                        .unwrap_or(false)
                })
                .collect();
            if !preachers.is_empty() {
                let others: Vec<u32> = selected
                    .iter()
                    .copied()
                    .filter(|id| !preachers.contains(id))
                    .collect();
                command(game, &preachers, Command::Convert(tid));
                if !others.is_empty() {
                    command(game, &others, Command::Attack(tid));
                }
                return;
            }
        }
        if t.owner.is_some()
            && t.owner != Some(game.player)
            && t.kind.is_building()
            && selected.iter().all(|id| {
                game.entity(*id)
                    .map(|e| e.kind == Kind::Preacher)
                    .unwrap_or(false)
            })
        {
            game.notify("Preachers convert enemy units, not buildings");
            return;
        }
    }

    let cmd = match target.and_then(|tid| game.entity(tid).map(|e| (tid, e))) {
        Some((tid, t)) if t.owner.is_some() && t.owner != Some(game.player) => Command::Attack(tid),
        Some((tid, t))
            if t.owner == Some(game.player)
                && t.kind.is_unit()
                && !t.dead
                && selected.iter().any(|id| {
                    game.entity(*id)
                        .map(|e| e.kind == Kind::Preacher)
                        .unwrap_or(false)
                }) =>
        {
            Command::Heal(tid)
        }
        Some((tid, t)) if t.kind.is_resource() => Command::Gather(tid),
        Some((tid, t))
            if t.owner == Some(game.player)
                && t.is_repairable()
                && t.hp < t.max_hp
                && selected.iter().any(|id| {
                    game.entity(*id)
                        .map(|e| e.kind == Kind::Villager)
                        .unwrap_or(false)
                }) =>
        {
            Command::Repair(tid)
        }
        Some((tid, t)) if t.owner == Some(game.player) && t.is_foundation() => Command::Build(tid),
        Some((tid, t)) if t.owner == Some(game.player) && t.kind == Kind::Farm => Command::Gather(tid),
        _ => Command::Move(game.mouse_world),
    };
    command(game, &selected, cmd);
}

// ---------------------------------------------------------------------------
// Hotkeys
// ---------------------------------------------------------------------------

fn handle_hotkeys(game: &mut Game, cam: &mut Camera, attack_move: &mut bool) {
    if is_key_pressed(KeyCode::X) {
        let ids = game.selected.clone();
        command(game, &ids, Command::Stop);
    }
    // Mac laptops label Backspace "delete".
    if is_key_pressed(KeyCode::Delete) || is_key_pressed(KeyCode::Backspace) {
        game.order(Order::Delete(game.selected.clone()));
    }
    if is_key_pressed(KeyCode::L) {
        toggle_gates(game);
    }
    if is_key_pressed(KeyCode::A) {
        let has_military = game.selected.iter().any(|id| {
            game.entity(*id)
                .map(|e| e.kind.is_military() && e.owner == Some(game.player))
                .unwrap_or(false)
        });
        if has_military {
            *attack_move = true;
        }
    }
    if is_key_pressed(KeyCode::H) {
        game.select_all_town_centers();
        if let Some(c) = game.selection_center() {
            cam.center = c;
            cam.clamp();
        }
    }
    if is_key_pressed(KeyCode::Period) {
        if let Some(id) = game.select_idle_villager() {
            if let Some(e) = game.entity(id) {
                cam.center = e.pos;
                cam.clamp();
            }
        }
    }

    // HUD text size.
    let mod_key = is_key_down(KeyCode::LeftControl)
        || is_key_down(KeyCode::RightControl)
        || is_key_down(KeyCode::LeftSuper)
        || is_key_down(KeyCode::RightSuper);
    if mod_key && is_key_pressed(KeyCode::Equal) {
        ui::bump_hud_scale(0.1);
        game.notify(format!("HUD text size: {:.0}%", ui::hud_scale() * 100.0));
    }
    if mod_key && is_key_pressed(KeyCode::Minus) {
        ui::bump_hud_scale(-0.1);
        game.notify(format!("HUD text size: {:.0}%", ui::hud_scale() * 100.0));
    }

    let (kind, owner) = match game.primary_selected() {
        Some(e) => (e.kind, e.owner),
        None => return,
    };
    if owner != Some(game.player) {
        return;
    }
    let unique = game.players[game.player as usize].civ.map(|c| c.unique());
    if let Some((unit, hall)) = unique {
        if hall == kind && is_key_pressed(KeyCode::E) {
            let b = selected_ids_of(game, hall)[0];
            game.order(Order::Train { building: b, kind: unit });
        }
    }
    match kind {
        Kind::Villager => {
            if is_key_pressed(KeyCode::Q) {
                game.placement = Some(Kind::House);
            }
            if is_key_pressed(KeyCode::W) {
                game.placement = Some(Kind::Barracks);
            }
            if is_key_pressed(KeyCode::A) {
                game.placement = Some(Kind::ArcheryRange);
            }
            if is_key_pressed(KeyCode::S) {
                game.placement = Some(Kind::Stable);
            }
            if is_key_pressed(KeyCode::D) {
                game.placement = Some(Kind::SiegeWorkshop);
            }
            if is_key_pressed(KeyCode::E) {
                game.placement = Some(Kind::TownCenter);
            }
            if is_key_pressed(KeyCode::R) {
                game.placement = Some(Kind::WatchTower);
            }
            if is_key_pressed(KeyCode::T) {
                game.placement = Some(Kind::Dock);
            }
            if is_key_pressed(KeyCode::F) {
                game.placement = Some(Kind::Farm);
            }
            if is_key_pressed(KeyCode::G) {
                game.placement = Some(Kind::Wall);
            }
            if is_key_pressed(KeyCode::B) {
                game.placement = Some(Kind::Gate);
            }
            for (key, kind) in [
                (KeyCode::V, Kind::Temple),
                (KeyCode::C, Kind::Blacksmith),
                (KeyCode::Z, Kind::Market),
                (KeyCode::N, Kind::Wonder),
            ] {
                if is_key_pressed(key) {
                    match game.build_locked(kind, game.player) {
                        Some(why) => game.notify_error(why),
                        None => game.placement = Some(kind),
                    }
                }
            }
        }
        Kind::TownCenter => {
            if is_key_pressed(KeyCode::Q) {
                if let Some(tc) = selected_ids_of(game, Kind::TownCenter).first().copied() {
                    game.order(Order::Train { building: tc, kind: Kind::Villager });
                }
            }
            if is_key_pressed(KeyCode::F) {
                if let Some(tc) = selected_ids_of(game, Kind::TownCenter).first().copied() {
                    game.order(Order::AdvanceAge(tc));
                }
            }
        }
        Kind::Barracks => {
            if is_key_pressed(KeyCode::Q) {
                if let Some(b) = selected_ids_of(game, Kind::Barracks).first().copied() {
                    game.order(Order::Train { building: b, kind: Kind::Militia });
                }
            }
            if is_key_pressed(KeyCode::W) {
                if let Some(b) = selected_ids_of(game, Kind::Barracks).first().copied() {
                    game.order(Order::Train { building: b, kind: Kind::Spearman });
                }
            }
        }
        Kind::ArcheryRange => {
            if is_key_pressed(KeyCode::Q) {
                if let Some(b) = selected_ids_of(game, Kind::ArcheryRange).first().copied() {
                    game.order(Order::Train { building: b, kind: Kind::Archer });
                }
            }
            if is_key_pressed(KeyCode::W) {
                if let Some(b) = selected_ids_of(game, Kind::ArcheryRange).first().copied() {
                    game.order(Order::Train { building: b, kind: Kind::HorseArcher });
                }
            }
        }
        Kind::Stable => {
            if is_key_pressed(KeyCode::Q) {
                if let Some(b) = selected_ids_of(game, Kind::Stable).first().copied() {
                    game.order(Order::Train { building: b, kind: Kind::Knight });
                }
            }
            if is_key_pressed(KeyCode::W) {
                if let Some(b) = selected_ids_of(game, Kind::Stable).first().copied() {
                    game.order(Order::Train { building: b, kind: Kind::Chariot });
                }
            }
        }
        Kind::SiegeWorkshop => {
            if is_key_pressed(KeyCode::Q) {
                if let Some(b) = selected_ids_of(game, Kind::SiegeWorkshop).first().copied() {
                    game.order(Order::Train { building: b, kind: Kind::BatteringRam });
                }
            }
            if is_key_pressed(KeyCode::W) {
                if let Some(b) = selected_ids_of(game, Kind::SiegeWorkshop).first().copied() {
                    game.order(Order::Train { building: b, kind: Kind::Catapult });
                }
            }
        }
        Kind::Blacksmith => {
            for (key, tech) in [
                (KeyCode::Q, Tech::Weapons),
                (KeyCode::W, Tech::Arrows),
                (KeyCode::E, Tech::Armour),
            ] {
                if is_key_pressed(key) {
                    game.order(Order::Research(tech));
                }
            }
        }
        Kind::Market => {
            if is_key_pressed(KeyCode::Q) {
                game.order(Order::Research(Tech::Carts));
            }
        }
        Kind::Temple => {
            if is_key_pressed(KeyCode::Q) {
                if let Some(b) = selected_ids_of(game, Kind::Temple).first().copied() {
                    game.order(Order::Train { building: b, kind: Kind::Preacher });
                }
            }
        }
        Kind::Dock => {
            if is_key_pressed(KeyCode::Q) {
                if let Some(b) = selected_ids_of(game, Kind::Dock).first().copied() {
                    game.order(Order::Train { building: b, kind: Kind::FishingBoat });
                }
            }
            if is_key_pressed(KeyCode::W) {
                if let Some(b) = selected_ids_of(game, Kind::Dock).first().copied() {
                    game.order(Order::Train { building: b, kind: Kind::WarShip });
                }
            }
            if is_key_pressed(KeyCode::E) {
                if let Some(b) = selected_ids_of(game, Kind::Dock).first().copied() {
                    game.order(Order::Train { building: b, kind: Kind::TransportShip });
                }
            }
            if is_key_pressed(KeyCode::R) {
                if let Some(b) = selected_ids_of(game, Kind::Dock).first().copied() {
                    game.order(Order::Train { building: b, kind: Kind::Galleon });
                }
            }
        }
        _ => {}
    }
}

fn handle_control_groups(game: &mut Game, cam: &mut Camera, last_tap: &mut Option<(f64, usize)>) {
    let mod_key = is_key_down(KeyCode::LeftControl)
        || is_key_down(KeyCode::RightControl)
        || is_key_down(KeyCode::LeftSuper)
        || is_key_down(KeyCode::RightSuper);
    let keys = [
        (KeyCode::Key1, 0usize),
        (KeyCode::Key2, 1),
        (KeyCode::Key3, 2),
        (KeyCode::Key4, 3),
        (KeyCode::Key5, 4),
        (KeyCode::Key6, 5),
        (KeyCode::Key7, 6),
        (KeyCode::Key8, 7),
        (KeyCode::Key9, 8),
        (KeyCode::Key0, 9),
    ];
    for (key, slot) in keys {
        if !is_key_pressed(key) {
            continue;
        }
        if mod_key {
            let ids = game.selected.clone();
            game.assign_control_group(slot, &ids);
        } else if game.recall_control_group(slot) {
            // Tapping the same number twice centres the camera on the group.
            let now = macroquad::time::get_time();
            let double_tap = last_tap.map_or(false, |(t, last)| last == slot && now - t < 0.4);
            if double_tap {
                if let Some(c) = game.selection_center() {
                    cam.center = c;
                    cam.clamp();
                }
            }
            *last_tap = Some((now, slot));
        }
    }
}

fn selected_ids_of(game: &Game, kind: Kind) -> Vec<u32> {
    game.selected
        .iter()
        .copied()
        .filter(|id| {
            game.entity(*id)
                .map(|e| e.kind == kind && e.owner == Some(game.player))
                .unwrap_or(false)
        })
        .collect()
}

/// Locks the selected gates, or unlocks them if the first is locked.
fn toggle_gates(game: &mut Game) {
    let gates = selected_ids_of(game, Kind::Gate);
    if let Some(first) = gates.first().and_then(|id| game.entity(*id)) {
        let locked = !first.locked;
        game.order(Order::Lock { gates, locked });
    }
}

// ---------------------------------------------------------------------------
// UI actions
// ---------------------------------------------------------------------------

fn apply_ui(action: UiAction, game: &mut Game, cam: &mut Camera) {
    match action {
        UiAction::Train(kind) => {
            let bids: Vec<u32> = game
                .selected
                .iter()
                .copied()
                .filter(|id| {
                    game.entity(*id)
                        .map(|e| {
                            e.owner == Some(game.player)
                                && e.is_complete_building()
                                && matches!(
                                    e.kind,
                                    Kind::TownCenter
                                        | Kind::Barracks
                                        | Kind::ArcheryRange
                                        | Kind::Stable
                                        | Kind::SiegeWorkshop
                                        | Kind::Dock
                                        | Kind::Temple
                                )
                        })
                        .unwrap_or(false)
                })
                .collect();
            if let Some(b) = bids.first() {
                game.order(Order::Train { building: *b, kind });
            }
        }
        UiAction::Build(kind) => game.placement = Some(kind),
        UiAction::AdvanceAge => {
            if let Some(tc) = selected_ids_of(game, Kind::TownCenter).first().copied() {
                game.order(Order::AdvanceAge(tc));
            }
        }
        UiAction::Research(tech) => game.order(Order::Research(tech)),
        UiAction::Trade(res, buy) => game.order(Order::Trade { res, buy }),
        UiAction::Stop => {
            let ids = game.selected.clone();
            command(game, &ids, Command::Stop);
        }
        UiAction::Delete => game.order(Order::Delete(game.selected.clone())),
        UiAction::LockGate => toggle_gates(game),
        UiAction::Speed(s) => game.speed = s,
        UiAction::Pause => game.paused = !game.paused,
        // The menu needs to touch app-level state (saves, overlay view), so
        // it is handled by the caller instead.
        UiAction::Menu | UiAction::Help => {}
        UiAction::JumpCamera(p) => {
            cam.center = p;
            cam.clamp();
        }
        UiAction::Zoom(f) => {
            let mid = ui::map_center_screen();
            let before = cam.screen_to_world(mid);
            cam.zoom = (cam.zoom * f).clamp(min_zoom(), 2.6);
            let after = cam.screen_to_world(mid);
            cam.center += before - after;
            cam.clamp();
        }
        UiAction::Notify(msg) => game.notify_error(msg),
    }
}

// Keep the map size constants referenced from this module for clarity.
#[allow(dead_code)]
fn map_extent() -> (i32, i32) {
    (MAP_W, MAP_H)
}
