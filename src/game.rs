//! Core simulation: world generation, economy, combat, production and selection.

use macroquad::prelude::*;
use serde::{Deserialize, Serialize};

use crate::ai::{AiState, Difficulty};
use crate::entity::*;
use crate::levels::{LEVELS, Objective};
use crate::map::{GameMap, Terrain};
use crate::player::{Civ, Player, Tech};
use crate::sfx::SfxEvent;
use crate::units::{unit_base, unit_height};
use crate::util::{Camera, MAP_H, MAP_W, Rng, TILE_H, TILE_W, format_time};

pub const CARRY_CAP: u32 = 10;
pub const MAX_POP: u32 = 100;
const GATHER_TIME: f32 = 0.8;
const AGE_TIME: f32 = 25.0;
/// A full repair costs this fraction of the building's original wood cost.
const REPAIR_COST_FRAC: f32 = 0.5;
/// How long and from how far a Preacher converts an enemy unit.
pub const CONVERT_TIME: f32 = 5.0;
pub const CONVERT_RANGE: f32 = 4.0;
pub const CONVERT_COOLDOWN: f32 = 10.0;
/// A Wonder must stand, or all relics be held, this long to win.
pub const HOLD_TIME: f32 = 200.0;
const RELICS: usize = 3;

// ---------------------------------------------------------------------------
// Commands & small types
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum Command {
    Move(Vec2),
    Gather(u32),
    Attack(u32),
    AttackMove(Vec2),
    Build(u32),
    Repair(u32),
    Heal(u32),
    /// Preacher: turn the enemy unit with this id to our side.
    Convert(u32),
    /// Preacher: fetch this relic, or carry the held one to this Temple.
    Relic(u32),
    /// Soldiers: board the friendly transport with this id.
    Board(u32),
    /// Transport: sail toward this point and unload on the nearest shore.
    Unload(Vec2),
    Stop,
}

/// Everything a player can do to the world. In a multiplayer match orders
/// travel through the server and reach every copy of the game on the same
/// tick; otherwise they apply at once.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Order {
    Units { ids: Vec<u32>, cmd: Command },
    Train { building: u32, kind: Kind },
    AdvanceAge(u32),
    Rally { building: u32, pos: Vec2 },
    Place { kind: Kind, tiles: Vec<(i32, i32)>, builders: Vec<u32> },
    Research(Tech),
    Trade { res: Res, buy: bool },
    /// Destroy your own units and buildings, or cancel foundations.
    Delete(Vec<u32>),
    Lock { gates: Vec<u32>, locked: bool },
    /// Sent by the server when a player leaves.
    Resign,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Outcome {
    Victory,
    Defeat,
}

#[derive(Clone, Debug)]
pub struct Notice {
    pub text: String,
    pub ttl: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Projectile {
    pub pos: Vec2,
    pub target: u32,
    pub speed: f32,
    pub attack: f32,
    pub owner: u32,
    pub ttl: f32,
    /// Blazing arrow (warships in the Castle Age and later): splashes on hit.
    #[serde(default)]
    pub fire: bool,
    /// Catapult shot rather than an arrow.
    #[serde(default)]
    pub stone: bool,
    /// Where it was fired from.
    #[serde(default = "vec2_zero")]
    pub from: Vec2,
}

// ---------------------------------------------------------------------------
// Map variants
// ---------------------------------------------------------------------------

/// Skirmish map shapes, each with its own seas and fish.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum MapKind {
    Lakes,
    GreatLake,
    Archipelago,
    River,
}

impl MapKind {
    pub const ALL: [MapKind; 4] = [
        MapKind::Lakes,
        MapKind::GreatLake,
        MapKind::Archipelago,
        MapKind::River,
    ];

    pub fn name(self) -> &'static str {
        match self {
            MapKind::Lakes => "Twin Lakes",
            MapKind::GreatLake => "The Great Sea",
            MapKind::Archipelago => "Archipelago",
            MapKind::River => "Riverlands",
        }
    }

    pub fn desc(self) -> &'static str {
        match self {
            MapKind::Lakes => "Rolling grassland with small ponds full of fish.",
            MapKind::GreatLake => "A vast central sea: rich tuna waters, open shores.",
            MapKind::Archipelago => "Scattered islands and deep channels teeming with fish.",
            MapKind::River => {
                "A long winding river cuts across the land, with branches reaching every region; a ford links the banks and the waters teem with shoals."
            }
        }
    }
}

fn default_map_kind() -> MapKind {
    MapKind::Lakes
}

// ---------------------------------------------------------------------------
// Game
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize)]
pub struct Game {
    pub map: GameMap,
    pub entities: Vec<Entity>,
    pub players: Vec<Player>,
    pub selected: Vec<u32>,
    pub next_id: u32,
    pub time: f32,

    #[serde(skip, default)]
    pub blocked: Vec<bool>,
    #[serde(skip, default)]
    pub water_blocked: Vec<bool>,
    /// Water tiles that are shallow enough for land units to cross. The tile
    /// stays water (ships can still use it); only the land grid is opened.
    #[serde(default)]
    pub ford: Vec<bool>,
    #[serde(skip, default = "default_true")]
    blocked_dirty: bool,

    #[serde(skip, default)]
    pub visible: Vec<bool>,
    pub explored: Vec<bool>,
    #[serde(skip, default)]
    vis_timer: f32,

    pub projectiles: Vec<Projectile>,
    #[serde(skip, default)]
    pub notices: Vec<Notice>,
    #[serde(default)]
    pub ais: Vec<AiState>,
    pub outcome: Option<Outcome>,
    #[serde(skip, default)]
    pub paused: bool,
    #[serde(skip, default = "default_speed")]
    pub speed: f32,

    pub rng: Rng,
    pub player: u32,
    pub bases: Vec<Vec2>,
    pub level_id: Option<usize>,
    pub objective: Objective,
    #[serde(default = "default_map_kind")]
    pub map_kind: MapKind,

    // Input / view state owned here so rendering can read it.
    #[serde(skip, default)]
    pub placement: Option<Kind>,
    #[serde(skip, default = "vec2_zero")]
    pub mouse_world: Vec2,

    pub kills: u32,
    pub losses: u32,
    #[serde(skip, default)]
    pub sound_events: Vec<SfxEvent>,

    /// Number-key groups, persisted with the save so they survive a reload.
    #[serde(default = "empty_control_groups")]
    pub control_groups: [Vec<u32>; 10],
    /// Rotates through idle villagers so `.` doesn't always pick the same one.
    #[serde(skip, default)]
    idle_cycle: usize,
    /// Set in a multiplayer match: orders waiting to be sent to the server.
    #[serde(skip, default)]
    pub outbox: Option<Vec<Order>>,
}

impl Game {
    pub fn new(seed: u64) -> Self {
        Self::new_with_map(seed, MapKind::Lakes)
    }

    pub fn new_with_map(seed: u64, map_kind: MapKind) -> Self {
        Self::new_with_opponents(seed, map_kind, 1)
    }

    /// A skirmish setup with `opponents` computer players (clamped to 1-3).
    pub fn new_with_opponents(seed: u64, map_kind: MapKind, opponents: u32) -> Self {
        let players = (0..=opponents.clamp(1, 3)).map(|i| Player::new(i, i > 0)).collect();
        Self::with_players(seed, map_kind, players, 0)
    }

    /// A skirmish between peoples, with relics to fight over.
    pub fn new_skirmish(seed: u64, map_kind: MapKind, opponents: u32, civ: Civ) -> Self {
        let mut g = Self::new_with_opponents(seed, map_kind, opponents);
        let mut rng = Rng::new(seed ^ 0xC1F1);
        let mut civs = vec![civ];
        civs.extend((0..opponents).map(|_| Civ::ALL[rng.range(0, 4) as usize]));
        g.start_match(seed, &civs);
        g
    }

    /// A match between people. Every client builds the same world; `me` only
    /// decides whose eyes this copy looks through.
    pub fn new_multiplayer(seed: u64, map_kind: MapKind, civs: &[Civ], me: u32) -> Self {
        let players = (0..civs.len() as u32).map(|i| Player::new(i, false)).collect();
        let mut g = Self::with_players(seed, map_kind, players, me);
        g.start_match(seed, civs);
        g.outbox = Some(Vec::new());
        g
    }

    fn start_match(&mut self, seed: u64, civs: &[Civ]) {
        for (p, civ) in self.players.iter_mut().zip(civs) {
            p.civ = Some(*civ);
            if *civ == Civ::Mongols {
                p.add(Res::Food, 100);
            }
        }
        // Relics lie in the open, away from every base and each other.
        let mut rng = Rng::new(seed ^ 0x5E1C);
        let Some(home) = self.nearest_walkable_tile(self.bases[0]) else { return };
        let mut spots: Vec<Vec2> = Vec::new();
        for _ in 0..600 {
            if spots.len() == RELICS {
                break;
            }
            let t = (rng.range(4, MAP_W - 4), rng.range(4, MAP_H - 4));
            let p = vec2(t.0 as f32 + 0.5, t.1 as f32 + 0.5);
            if self.near_any_base(p, 18.0)
                || spots.iter().any(|s| s.distance(p) < 15.0)
                || !self.map.walkable(&self.blocked, t.0, t.1)
                || self.map.find_path(&self.blocked, home, t).is_none()
            {
                continue;
            }
            spots.push(p);
        }
        for p in spots {
            self.spawn_resource(Kind::Relic, p);
        }
    }

    fn with_players(seed: u64, map_kind: MapKind, players: Vec<Player>, me: u32) -> Self {
        let ais = players
            .iter()
            .filter(|p| p.is_ai)
            .map(|p| AiState::for_player(seed.wrapping_add(p.id as u64 * 7919), p.id))
            .collect();
        let mut g = Self {
            map: GameMap::new(),
            entities: Vec::new(),
            players,
            selected: Vec::new(),
            next_id: 1,
            time: 0.0,
            blocked: Vec::new(),
            water_blocked: Vec::new(),
            ford: vec![false; (MAP_W * MAP_H) as usize],
            blocked_dirty: true,
            visible: vec![false; (MAP_W * MAP_H) as usize],
            explored: vec![false; (MAP_W * MAP_H) as usize],
            vis_timer: 0.0,
            projectiles: Vec::new(),
            notices: Vec::new(),
            ais,
            outcome: None,
            paused: false,
            speed: 1.0,
            rng: Rng::new(seed),
            player: me,
            bases: Vec::new(),
            level_id: None,
            objective: Objective::Conquest,
            map_kind,
            placement: None,
            mouse_world: Vec2::ZERO,
            kills: 0,
            losses: 0,
            sound_events: Vec::new(),
            control_groups: empty_control_groups(),
            idle_cycle: 0,
            outbox: None,
        };
        g.generate(seed);
        g.rebuild_blocked();
        g.update_visibility();
        g.selected = g.units_of(me, Kind::Villager).into_iter().take(3).collect();
        g
    }

    /// Applies a skirmish difficulty preset to every computer opponent.
    pub fn set_ai_difficulty(&mut self, difficulty: Difficulty) {
        for ai in &mut self.ais {
            ai.apply_difficulty(difficulty);
        }
    }

    /// Creates a campaign level on its canonical map layout. Extra starting
    /// forces are placed around the two bases on the level's fixed map seed.
    #[cfg(test)]
    pub fn new_level(idx: usize) -> Self {
        Self::new_level_with_seed(idx, 0)
    }

    /// Creates a campaign level on a map varied by `seed`, so replaying a
    /// mission or starting a fresh game does not show the same terrain. Pass
    /// `0` for the level's canonical layout (used by tests and fixed seeds).
    pub fn new_level_with_seed(idx: usize, seed: u64) -> Self {
        let level = LEVELS[idx];
        let map_seed = level
            .seed
            .wrapping_add(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut g = Self::new_with_map(map_seed, level.map);
        g.level_id = Some(idx);
        g.objective = level.objective;
        g.players[0].resources = level.player_res;
        g.players[1].resources = level.enemy_res;
        g.players[0].age = level.player_age;
        g.players[1].age = level.enemy_age;
        g.players[0].civ = level.civs.0;
        g.players[1].civ = level.civs.1;
        g.players[0].age_target = None;
        g.players[1].age_target = None;
        g.ais[0].set_difficulty(
            level.ai_villager_cap,
            level.ai_army_threshold,
            level.ai_attack_interval,
        );
        g.add_level_buildings(0, level.player_buildings);
        g.add_level_buildings(1, level.enemy_buildings);
        g.add_level_units(0, level.player_units);
        g.add_level_units(1, level.enemy_units);
        // Starting buildings can wall off a narrow crossing, so check again.
        let bases = g.bases.clone();
        for b in bases.iter().skip(1) {
            g.ensure_reachable(bases[0], *b);
        }
        g.rebuild_blocked();
        g.update_visibility();
        g.selected = g.units_of(0, Kind::Villager);
        g
    }

    fn add_level_units(&mut self, owner: u32, list: &[(Kind, u32)]) {
        let base = self.bases[owner as usize];
        for (kind, n) in list {
            for _ in 0..*n {
                let mut rng = self.rng;
                let pos = self.find_spawn_spot(base, 5.0, &mut rng);
                self.rng = rng;
                self.spawn_unit(*kind, owner, pos);
            }
        }
    }

    fn add_level_buildings(&mut self, owner: u32, list: &[(Kind, u32)]) {
        let base = self.bases[owner as usize];
        let mut rng = self.rng;
        for (kind, n) in list {
            for _ in 0..*n {
                let mut spot = None;
                for _ in 0..30 {
                    let center = base + rng.in_circle(7.0);
                    if let Some(tile) = self.find_spot_near(*kind, center) {
                        spot = Some(tile);
                        break;
                    }
                }
                if let Some(tile) = spot {
                    self.spawn_building(*kind, owner, tile, true);
                    self.rebuild_blocked();
                }
            }
        }
        self.rng = rng;
    }

    // -----------------------------------------------------------------
    // World generation
    // -----------------------------------------------------------------

    fn generate(&mut self, seed: u64) {
        let mut rng = Rng::new(seed);

        // A little terrain variation.
        for _ in 0..28 {
            let x = rng.range(2, MAP_W - 2);
            let y = rng.range(2, MAP_H - 2);
            let r = rng.range(1, 4);
            self.paint_blob(x, y, r, Terrain::Dirt);
        }

        // One base per player, spread around the map. Shuffle the spots so
        // every game starts from a different corner.
        self.bases = base_positions(self.players.len());
        for i in (1..self.bases.len()).rev() {
            let j = rng.range(0, (i + 1) as i32) as usize;
            self.bases.swap(i, j);
        }

        // Small water ponds, kept away from both bases.
        match self.map_kind {
            MapKind::Lakes => {
                let mut placed = 0;
                let mut tries = 0;
                while placed < 6 && tries < 180 {
                    tries += 1;
                    let x = rng.range(3, MAP_W - 3);
                    let y = rng.range(3, MAP_H - 3);
                    let p = vec2(x as f32 + 0.5, y as f32 + 0.5);
                    if self.near_any_base(p, 11.0) {
                        continue;
                    }
                    let r = rng.range(1, 3);
                    for q in [p, mirror(p)] {
                        self.paint_blob(q.x as i32, q.y as i32, r, Terrain::Water);
                    }
                    placed += 1;
                }
            }
            MapKind::GreatLake => {
                // One big central sea plus a couple of inlets.
                let c = vec2(MAP_W as f32 / 2.0, MAP_H as f32 / 2.0);
                self.paint_blob(c.x as i32, c.y as i32, 15, Terrain::Water);
                self.paint_blob(c.x as i32 - 9, c.y as i32 + 12, 8, Terrain::Water);
                self.paint_blob(c.x as i32 + 12, c.y as i32 - 8, 7, Terrain::Water);
                let mut placed = 0;
                let mut tries = 0;
                while placed < 2 && tries < 80 {
                    tries += 1;
                    let x = rng.range(4, MAP_W - 4);
                    let y = rng.range(4, MAP_H - 4);
                    let p = vec2(x as f32 + 0.5, y as f32 + 0.5);
                    if self.near_any_base(p, 11.0) {
                        continue;
                    }
                    self.paint_blob(x, y, rng.range(2, 4), Terrain::Water);
                    placed += 1;
                }
            }
            MapKind::Archipelago => {
                for _ in 0..14 {
                    let x = rng.range(4, MAP_W - 4);
                    let y = rng.range(4, MAP_H - 4);
                    let p = vec2(x as f32 + 0.5, y as f32 + 0.5);
                    // Keep ponds well outside the base's starting ring so
                    // they never turn the local gold/stone/berries into
                    // unreachable islets.
                    if self.near_any_base(p, 17.0) {
                        continue;
                    }
                    self.paint_blob(x, y, rng.range(3, 6), Terrain::Water);
                }
                // A ring of sea around the playfield edge.
                for (x, y) in edge_tiles() {
                    if rng.chance(0.55) {
                        self.map.set(x, y, Terrain::Water);
                    }
                }
            }
            MapKind::River => {
                // The long river network below replaces the old central
                // strip: it winds from one edge to the other and branches
                // out to every corner so ships can reach every region.
            }
        }

        // Every map gets a long, winding river network. It crosses the whole
        // board, sends tributaries to the top and bottom edges, and reaches
        // toward every starting base, so warships can sail between regions
        // (and threaten the enemy's shore) on every map and campaign level.
        self.carve_river_network();

        // Flat, clear starting areas.
        for b in self.bases.clone() {
            self.clear_terrain_around(b, 5.0, Terrain::Grass);
        }

        // Town centres.
        for (owner, b) in self.bases.clone().iter().enumerate() {
            let tc = self.spawn_building_at_center(Kind::TownCenter, owner as u32, *b, true);
            if let Some(e) = self.entity_mut(tc) {
                e.rally = *b + vec2(2.0, 1.0);
            }
        }
        self.rebuild_blocked();

        // Starting villagers (3 per player, like AoE).
        for owner in 0..self.players.len() as u32 {
            let b = self.bases[owner as usize];
            for k in 0..3 {
                let ang = k as f32 * 2.1 + owner as f32 * 0.7;
                let desired = b + vec2(ang.cos(), ang.sin()) * 2.4;
                let t = (desired.x.floor() as i32, desired.y.floor() as i32);
                let pos = if self.map.walkable(&self.blocked, t.0, t.1) {
                    vec2(t.0 as f32 + 0.5, t.1 as f32 + 0.5)
                } else {
                    self.find_spawn_spot(b, 4.0, &mut rng)
                };
                self.spawn_unit(Kind::Villager, owner, pos);
            }
        }

        self.gen_resources(&mut rng);
        self.gen_fish(&mut rng);
        let bases = self.bases.clone();
        for b in bases.iter().skip(1) {
            self.ensure_reachable(bases[0], *b);
        }
        self.rng = rng;
    }

    /// Scatters shoals of fish over the seas. Each map variant has its own mix.
    fn gen_fish(&mut self, rng: &mut Rng) {
        let (small, big) = match self.map_kind {
            MapKind::Lakes => (15, 0),
            MapKind::GreatLake => (18, 9),
            MapKind::Archipelago => (24, 12),
            MapKind::River => (15, 6),
        };
        let mut water: Vec<(i32, i32)> = Vec::new();
        for y in 1..MAP_H - 1 {
            for x in 1..MAP_W - 1 {
                if self.map.get(x, y) == Terrain::Water {
                    water.push((x, y));
                }
            }
        }
        if water.is_empty() {
            return;
        }
        let mut used: Vec<(i32, i32)> = Vec::new();
        for (kind, count) in [(Kind::Fish, small), (Kind::Tuna, big)] {
            for _ in 0..count {
                for _ in 0..40 {
                    let t = water[rng.range(0, water.len() as i32) as usize];
                    // Keep shoals apart from each other.
                    if used
                        .iter()
                        .any(|u| (u.0 - t.0).abs() + (u.1 - t.1).abs() < 3)
                    {
                        continue;
                    }
                    if self.resource_spot_ok_water(t) {
                        used.push(t);
                        self.spawn_resource(kind, vec2(t.0 as f32 + 0.5, t.1 as f32 + 0.5));
                        break;
                    }
                }
            }
        }
    }

    /// Like `resource_spot_ok` but for a water tile.
    fn resource_spot_ok_water(&self, t: (i32, i32)) -> bool {
        if !self.map.in_bounds(t.0, t.1) || self.map.get(t.0, t.1) != Terrain::Water {
            return false;
        }
        for b in self.bases.clone() {
            if vec2(t.0 as f32 + 0.5, t.1 as f32 + 0.5).distance(b) < 4.2 {
                return false;
            }
        }
        let p = vec2(t.0 as f32, t.1 as f32);
        for e in &self.entities {
            if e.dead {
                continue;
            }
            let min = e.footprint_min();
            let max = e.footprint_max();
            if p.x >= min.x && p.x < max.x && p.y >= min.y && p.y < max.y {
                return false;
            }
        }
        true
    }

    fn gen_resources(&mut self, rng: &mut Rng) {
        // Roll the local layout once and stamp it around every base, so all
        // players start with identical nearby resources.
        let berry_clusters: Vec<Vec2> = (0..2)
            .map(|_| {
                let ang = rng.f32() * std::f32::consts::TAU;
                vec2(ang.cos(), ang.sin()) * rng.range_f32(5.5, 7.0)
            })
            .collect();
        let berry_bushes: Vec<Vec2> = (0..7).map(|_| rng.in_circle(1.3)).collect();
        let gold_spots: Vec<Vec2> = (0..3)
            .map(|_| rng.in_circle(2.0) + vec2(6.5, -2.5))
            .collect();
        let stone_spots: Vec<Vec2> = (0..2)
            .map(|_| rng.in_circle(2.0) + vec2(-3.0, -7.0))
            .collect();

        for base in self.bases.clone() {
            for c in &berry_clusters {
                for d in &berry_bushes {
                    self.place_resource_at(Kind::BerryBush, base + *c + *d);
                }
            }
            // The random gold/stone spots can overlap each other, a berry
            // bush, or a building. Keep rolling nearby open tiles until the
            // base has its full cluster, otherwise a mission objective (e.g.
            // Gold Rush's 500 gold) can become impossible on that seed.
            let mut placed_gold = 0;
            for o in &gold_spots {
                if self.place_resource_at(Kind::GoldMine, base + *o) {
                    placed_gold += 1;
                }
            }
            let mut tries = 0;
            while placed_gold < 3 && tries < 80 {
                tries += 1;
                if self.place_resource_at(Kind::GoldMine, base + vec2(6.5, -2.5) + rng.in_circle(2.5)) {
                    placed_gold += 1;
                }
            }
            let mut placed_stone = 0;
            for o in &stone_spots {
                if self.place_resource_at(Kind::StoneMine, base + *o) {
                    placed_stone += 1;
                }
            }
            let mut tries = 0;
            while placed_stone < 2 && tries < 80 {
                tries += 1;
                if self.place_resource_at(Kind::StoneMine, base + vec2(-3.0, -7.0) + rng.in_circle(2.5)) {
                    placed_stone += 1;
                }
            }
        }

        // Forests.
        for _ in 0..14 {
            let c = vec2(
                rng.range(6, MAP_W - 6) as f32,
                rng.range(6, MAP_H - 6) as f32,
            );
            if self.near_any_base(c, 8.0) {
                continue;
            }
            let n = rng.range(10, 20);
            for _ in 0..n {
                self.place_resource_at(Kind::Tree, c + rng.in_circle(2.4));
            }
        }

        // Extra contested gold/stone in the middle.
        for _ in 0..3 {
            let c = vec2(
                rng.range(20, MAP_W - 20) as f32,
                rng.range(20, MAP_H - 20) as f32,
            );
            for _ in 0..3 {
                self.place_resource_at(Kind::GoldMine, c + rng.in_circle(1.2));
            }
        }
        for _ in 0..3 {
            let c = vec2(
                rng.range(20, MAP_W - 20) as f32,
                rng.range(20, MAP_H - 20) as f32,
            );
            for _ in 0..2 {
                self.place_resource_at(Kind::StoneMine, c + rng.in_circle(1.2));
            }
        }

        // A belt of trees around the map edge for atmosphere.
        for (x, y) in edge_tiles() {
            if rng.chance(0.25) && self.map.get(x, y) != Terrain::Water {
                let t = (x, y);
                if self.resource_spot_ok(t) {
                    self.spawn_resource(Kind::Tree, vec2(x as f32 + 0.5, y as f32 + 0.5));
                }
            }
        }
    }

    fn place_resource_at(&mut self, kind: Kind, p: Vec2) -> bool {
        let t = (p.x.floor() as i32, p.y.floor() as i32);
        if self.resource_spot_ok(t) {
            self.spawn_resource(kind, vec2(t.0 as f32 + 0.5, t.1 as f32 + 0.5));
            true
        } else {
            false
        }
    }

    fn near_any_base(&self, p: Vec2, margin: f32) -> bool {
        self.bases.iter().any(|b| p.distance(*b) < margin)
    }

    fn resource_spot_ok(&self, t: (i32, i32)) -> bool {
        if !self.map.in_bounds(t.0, t.1) || self.map.get(t.0, t.1) == Terrain::Water {
            return false;
        }
        for b in self.bases.clone() {
            if vec2(t.0 as f32 + 0.5, t.1 as f32 + 0.5).distance(b) < 4.2 {
                return false;
            }
        }
        let p = vec2(t.0 as f32, t.1 as f32);
        for e in &self.entities {
            if e.dead {
                continue;
            }
            let min = e.footprint_min();
            let max = e.footprint_max();
            if p.x >= min.x && p.x < max.x && p.y >= min.y && p.y < max.y {
                return false;
            }
        }
        true
    }

    fn ensure_reachable(&mut self, a: Vec2, b: Vec2) {
        self.rebuild_blocked();
        let s = self.nearest_walkable_tile(a);
        let g = self.nearest_walkable_tile(b);
        if let (Some(s), Some(g)) = (s, g) {
            if self.map.find_path(&self.blocked, s, g).is_some() {
                return;
            }
        }

        // No route: find one that goes around buildings by treating only
        // entities as obstacles, then open the route. Land becomes grass;
        // water becomes a ford so the sea stays one connected body while
        // land units can still cross it.
        let mut soft = self.blocked.clone();
        for y in 0..MAP_H {
            for x in 0..MAP_W {
                if self.map.get(x, y) == Terrain::Water {
                    soft[(y * MAP_W + x) as usize] = false;
                }
            }
        }
        let routed = match (s, g) {
            (Some(s), Some(g)) => self.map.find_path(&soft, s, g),
            _ => None,
        };
        // Walk every segment of the route, not just its waypoints, so the
        // whole corridor is cleared.
        let mut points: Vec<Vec2> = Vec::new();
        if let Some(s) = s {
            points.push(vec2(s.0 as f32 + 0.5, s.1 as f32 + 0.5));
        }
        match routed {
            Some(path) => points.extend(path),
            // Last resort: a straight corridor.
            None => points.extend([a, b]),
        }
        for pair in points.windows(2) {
            let (p0, p1) = (pair[0], pair[1]);
            let steps = (p0.distance(p1) * 2.0).ceil().max(1.0) as i32;
            for k in 0..=steps {
                let p = p0.lerp(p1, k as f32 / steps as f32);
                let (x, y) = (p.x.floor() as i32, p.y.floor() as i32);
                // A plus-shaped brush keeps the corridor orthogonally
                // connected, so units can actually walk it.
                for (dx, dy) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let (cx, cy) = (x + dx, y + dy);
                    if !self.map.in_bounds(cx, cy) {
                        continue;
                    }
                    if self.map.get(cx, cy) == Terrain::Water {
                        // Keep the water: just make this tile crossable on foot.
                        let idx = (cy * MAP_W + cx) as usize;
                        if idx >= self.ford.len() {
                            self.ford.resize((MAP_W * MAP_H) as usize, false);
                        }
                        self.ford[idx] = true;
                        self.entities.retain(|e| {
                            !(e.kind.is_resource() && e.pos.floor() == vec2(cx as f32, cy as f32))
                        });
                    } else if dx == 0 && dy == 0 {
                        // Only touch the corridor's own land tile; clearing
                        // the wide plus-shaped brush here would delete nearby
                        // mines and berry bushes that the route avoided.
                        self.map.set(cx, cy, Terrain::Grass);
                    }
                }
            }
        }
        self.rebuild_blocked();
    }

    fn nearest_walkable_tile(&self, p: Vec2) -> Option<(i32, i32)> {
        self.nearest_tile_on(&self.blocked, p)
    }

    /// Nearest water tile for ships.
    fn nearest_water_tile(&self, p: Vec2) -> Option<(i32, i32)> {
        self.nearest_tile_on(&self.water_blocked, p)
    }

    fn nearest_tile_on(&self, grid: &[bool], p: Vec2) -> Option<(i32, i32)> {
        let t = (
            (p.x.floor() as i32).clamp(0, MAP_W - 1),
            (p.y.floor() as i32).clamp(0, MAP_H - 1),
        );
        if self.map.walkable(grid, t.0, t.1) {
            return Some(t);
        }
        for r in 1..12 {
            if let Some(g) = self.map.nearest_walkable_around(
                grid,
                (t.0 - r, t.1 - r),
                (t.0 + r + 1, t.1 + r + 1),
                p,
            ) {
                return Some(g);
            }
        }
        None
    }

    fn find_spawn_spot(&mut self, center: Vec2, radius: f32, rng: &mut Rng) -> Vec2 {
        for _ in 0..80 {
            let p = center + rng.in_circle(radius);
            let t = (p.x.floor() as i32, p.y.floor() as i32);
            if self.map.walkable(&self.blocked, t.0, t.1) {
                return vec2(t.0 as f32 + 0.5, t.1 as f32 + 0.5);
            }
        }
        center
    }

    fn paint_blob(&mut self, cx: i32, cy: i32, r: i32, t: Terrain) {
        for y in cy - r..=cy + r {
            for x in cx - r..=cx + r {
                if (x - cx) * (x - cx) + (y - cy) * (y - cy) <= r * r {
                    self.map.set(x, y, t);
                }
            }
        }
    }

    /// Half-width of the carved rivers, in tiles. Wide enough for the largest
    /// warships to turn around and pass each other.
    const RIVER_HALF: f32 = 2.6;
    /// Rivers never carve into this radius around a starting base, so the
    /// clear starting area stays intact and a shoreline remains for a Dock.
    const BASE_WATER_CLEARANCE: f32 = 5.8;

    /// Carves a circular brush of water along a polyline. Tiles inside the
    /// starting bases' clearing radius are left untouched.
    fn carve_water_polyline(&mut self, points: &[Vec2]) {
        if points.len() < 2 {
            return;
        }
        let r = Self::RIVER_HALF.ceil() as i32;
        for pair in points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let steps = (a.distance(b) * 2.0).ceil().max(1.0) as i32;
            for k in 0..=steps {
                let p = a.lerp(b, k as f32 / steps as f32);
                let cx = p.x.floor() as i32;
                let cy = p.y.floor() as i32;
                for dy in -r..=r {
                    for dx in -r..=r {
                        if (dx * dx + dy * dy) as f32 > Self::RIVER_HALF * Self::RIVER_HALF {
                            continue;
                        }
                        let x = cx + dx;
                        let y = cy + dy;
                        if !self.map.in_bounds(x, y) {
                            continue;
                        }
                        let tile = vec2(x as f32 + 0.5, y as f32 + 0.5);
                        if self
                            .bases
                            .iter()
                            .any(|base| tile.distance(*base) < Self::BASE_WATER_CLEARANCE)
                        {
                            continue;
                        }
                        self.map.set(x, y, Terrain::Water);
                    }
                }
            }
        }
    }

    /// Connects two points with a water channel, routing around the starting
    /// bases so the brush never cuts into a base's cleared area.
    fn carve_water_channel(&mut self, from: Vec2, to: Vec2) {
        let guard_r = Self::RIVER_HALF + Self::BASE_WATER_CLEARANCE;
        let mut guard = vec![false; (MAP_W * MAP_H) as usize];
        for y in 0..MAP_H {
            for x in 0..MAP_W {
                let p = vec2(x as f32 + 0.5, y as f32 + 0.5);
                if self.bases.iter().any(|b| p.distance(*b) < guard_r) {
                    guard[(y * MAP_W + x) as usize] = true;
                }
            }
        }
        let s = (
            (from.x.floor() as i32).clamp(0, MAP_W - 1),
            (from.y.floor() as i32).clamp(0, MAP_H - 1),
        );
        let g = (
            (to.x.floor() as i32).clamp(0, MAP_W - 1),
            (to.y.floor() as i32).clamp(0, MAP_H - 1),
        );
        let start_blocked = guard[(s.1 * MAP_W + s.0) as usize];
        let goal_blocked = guard[(g.1 * MAP_W + g.0) as usize];
        if !start_blocked && !goal_blocked {
            if let Some(path) = self.map.find_path(&guard, s, g) {
                let mut poly = vec![vec2(s.0 as f32 + 0.5, s.1 as f32 + 0.5)];
                poly.extend(path);
                self.carve_water_polyline(&poly);
                return;
            }
        }
        self.carve_water_polyline(&[from, to]);
    }

    /// The centerline of the main river: a winding diagonal crossing the map
    /// from the left edge to the right edge, kept clear of base clearings.
    fn main_river_y(x: f32) -> f32 {
        let t = x / (MAP_W - 1) as f32;
        let line = 72.0 - 0.5 * x;
        let wave = (t * std::f32::consts::TAU).sin() * 2.0;
        line + wave
    }

    fn carve_river_network(&mut self) {
        // Main river: full width, longer than a straight crossing because of
        // its diagonal course and gentle S-bend.
        let mut main_pts = Vec::new();
        let mut x = -4.0;
        while x <= MAP_W as f32 + 4.0 {
            main_pts.push(vec2(x, Self::main_river_y(x)));
            x += 2.0;
        }
        self.carve_water_polyline(&main_pts);

        // Long tributaries reach the top and bottom edges, doubling the
        // navigable length and opening the other two quarters of the map.
        let nearest_main = |p: Vec2| -> Vec2 {
            *main_pts
                .iter()
                .min_by(|a, b| {
                    a.distance_squared(p)
                        .partial_cmp(&b.distance_squared(p))
                        .unwrap()
                })
                .unwrap()
        };
        let top_target = vec2(MAP_W as f32 * 0.28, 1.0);
        let bottom_target = vec2(MAP_W as f32 * 0.72, MAP_H as f32 - 2.0);
        self.carve_water_channel(nearest_main(top_target), top_target);
        self.carve_water_channel(nearest_main(bottom_target), bottom_target);

        // A short inlet toward every base puts navigable water within
        // striking distance of each starting region.
        for base in self.bases.clone() {
            let anchor = nearest_main(base);
            let d = anchor.distance(base);
            if d > 9.0 {
                let dir = (anchor - base).normalize_or_zero();
                let mouth = base + dir * 9.0;
                self.carve_water_channel(anchor, mouth);
            }
        }
    }

    fn clear_terrain_around(&mut self, center: Vec2, radius: f32, t: Terrain) {
        let r = radius.ceil() as i32;
        for y in center.y as i32 - r..=center.y as i32 + r {
            for x in center.x as i32 - r..=center.x as i32 + r {
                if vec2(x as f32 + 0.5, y as f32 + 0.5).distance(center) <= radius {
                    self.map.set(x, y, t);
                }
            }
        }
    }

    // -----------------------------------------------------------------
    // Spawning
    // -----------------------------------------------------------------

    pub fn spawn_unit(&mut self, kind: Kind, owner: u32, pos: Vec2) -> u32 {
        let p = &self.players[owner as usize];
        let age = p.age.idx() as f32;
        let civ_hp = p.hp_bonus(kind);
        let id = self.next_id;
        self.next_id += 1;
        let mut e = Entity::new(id, kind, Some(owner), pos);
        let mul = (1.0 + 0.10 * age) * civ_hp;
        e.max_hp *= mul;
        e.hp = e.max_hp;
        e.atk += age;
        self.entities.push(e);
        id
    }

    pub fn spawn_building_at_center(
        &mut self,
        kind: Kind,
        owner: u32,
        center: Vec2,
        complete: bool,
    ) -> u32 {
        let (w, h) = stats(kind).foot;
        let tile = (
            (center.x - w as f32 / 2.0).round() as i32,
            (center.y - h as f32 / 2.0).round() as i32,
        );
        self.spawn_building(kind, owner, tile, complete)
    }

    pub fn spawn_building(
        &mut self,
        kind: Kind,
        owner: u32,
        tile: (i32, i32),
        complete: bool,
    ) -> u32 {
        let (w, h) = stats(kind).foot;
        let pos = vec2(
            tile.0 as f32 + w as f32 / 2.0,
            tile.1 as f32 + h as f32 / 2.0,
        );
        let id = self.next_id;
        self.next_id += 1;
        let mut e = Entity::new(id, kind, Some(owner), pos);
        if !complete {
            e.build_progress = 0.0;
            e.hp = e.max_hp * 0.1;
        }
        e.rally = pos + vec2(1.5, 1.5);
        self.entities.push(e);
        self.blocked_dirty = true;
        id
    }

    pub fn spawn_resource(&mut self, kind: Kind, pos: Vec2) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        self.entities.push(Entity::new(id, kind, None, pos));
        id
    }

    // -----------------------------------------------------------------
    // Access helpers
    // -----------------------------------------------------------------

    pub fn entity(&self, id: u32) -> Option<&Entity> {
        self.entities.iter().find(|e| e.id == id && !e.dead)
    }

    pub fn entity_mut(&mut self, id: u32) -> Option<&mut Entity> {
        self.entities.iter_mut().find(|e| e.id == id && !e.dead)
    }

    pub fn index_of(&self, id: u32) -> Option<usize> {
        self.entities.iter().position(|e| e.id == id && !e.dead)
    }

    pub fn units_of(&self, owner: u32, kind: Kind) -> Vec<u32> {
        self.entities
            .iter()
            .filter(|e| !e.dead && e.owner == Some(owner) && e.kind == kind)
            .map(|e| e.id)
            .collect()
    }

    pub fn buildings_of(&self, owner: u32, kind: Kind) -> Vec<u32> {
        self.entities
            .iter()
            .filter(|e| {
                !e.dead && e.owner == Some(owner) && e.kind == kind && e.build_progress >= 1.0
            })
            .map(|e| e.id)
            .collect()
    }

    pub fn count_kind(&self, owner: u32, kind: Kind) -> usize {
        self.entities
            .iter()
            .filter(|e| !e.dead && e.owner == Some(owner) && e.kind == kind)
            .count()
    }

    pub fn has_foundation(&self, owner: u32, kind: Kind) -> bool {
        self.entities
            .iter()
            .any(|e| !e.dead && e.owner == Some(owner) && e.kind == kind && e.is_foundation())
    }

    pub fn population(&self, owner: u32) -> u32 {
        self.entities
            .iter()
            .filter(|e| !e.dead && e.owner == Some(owner) && e.kind.is_unit())
            .map(|e| stats(e.kind).pop)
            .sum()
    }

    pub fn queued_pop(&self, owner: u32) -> u32 {
        self.entities
            .iter()
            .filter(|e| !e.dead && e.owner == Some(owner))
            .flat_map(|e| e.queue.iter())
            .map(|q| stats(q.kind).pop)
            .sum()
    }

    pub fn pop_cap(&self, owner: u32) -> u32 {
        let cap: u32 = self
            .entities
            .iter()
            .filter(|e| !e.dead && e.owner == Some(owner) && e.is_complete_building())
            .map(|e| match e.kind {
                Kind::TownCenter => 10,
                Kind::House => 5,
                _ => 0,
            })
            .sum();
        cap.min(MAX_POP)
    }

    pub fn player_tc_pos(&self) -> Option<Vec2> {
        self.entities
            .iter()
            .find(|e| !e.dead && e.owner == Some(self.player) && e.kind == Kind::TownCenter)
            .map(|e| e.pos)
    }

    pub fn notify(&mut self, text: impl Into<String>) {
        self.notices.push(Notice {
            text: text.into(),
            ttl: 3.5,
        });
        if self.notices.len() > 6 {
            self.notices.remove(0);
        }
    }

    /// A refusal notice with the error chime, used when a command is unavailable.
    pub fn notify_error(&mut self, text: impl Into<String>) {
        self.notify(text);
        self.play_sfx(SfxEvent::Error);
    }

    fn play_sfx(&mut self, ev: SfxEvent) {
        if self.sound_events.len() < 64 {
            self.sound_events.push(ev);
        }
    }

    /// Takes the sound effects queued since the last call.
    pub fn drain_sounds(&mut self) -> Vec<SfxEvent> {
        std::mem::take(&mut self.sound_events)
    }

    // -----------------------------------------------------------------
    // Main update
    // -----------------------------------------------------------------

    pub fn update(&mut self, dt: f32) {
        if self.outcome.is_some() || self.paused {
            return;
        }
        let dt = dt.clamp(0.0, 0.05);
        self.time += dt;

        self.update_ages(dt);
        self.update_research(dt);
        self.update_relics(dt);
        self.update_holds(dt);

        self.vis_timer -= dt;
        if self.vis_timer <= 0.0 {
            self.update_visibility();
            self.vis_timer = 0.2;
        }

        self.update_production(dt);

        let ids: Vec<u32> = self
            .entities
            .iter()
            .filter(|e| !e.dead)
            .map(|e| e.id)
            .collect();
        for id in ids {
            self.update_entity(id, dt);
        }

        self.separate_units();
        self.update_projectiles(dt);

        // Run each computer opponent without holding a borrow of `self.ais`.
        let mut ais = std::mem::take(&mut self.ais);
        for ai in &mut ais {
            ai.update(self, dt);
        }
        self.ais = ais;

        let before_count = self.entities.len();
        self.entities.retain(|e| !e.dead);
        if self.blocked_dirty || self.entities.len() != before_count {
            self.blocked_dirty = true;
            self.rebuild_blocked();
        }
        let alive: Vec<u32> = self.entities.iter().map(|e| e.id).collect();
        self.selected.retain(|id| alive.contains(id));
        for group in &mut self.control_groups {
            group.retain(|id| alive.contains(id));
        }

        for n in &mut self.notices {
            n.ttl -= dt;
        }
        self.notices.retain(|n| n.ttl > 0.0);

        self.check_outcome();
    }

    fn update_ages(&mut self, dt: f32) {
        let mut completed = Vec::new();
        for p in &mut self.players {
            if let Some(target) = p.age_target {
                p.age_elapsed += dt;
                if p.age_elapsed >= p.age_total {
                    p.age = target;
                    p.age_target = None;
                    completed.push((p.id, target));
                }
            }
        }
        for (owner, age) in completed {
            if owner == self.player {
                self.notify(format!("You advanced to the {}", age.name()));
                self.play_sfx(SfxEvent::AgeUp);
            }
        }
    }

    fn update_research(&mut self, dt: f32) {
        for i in 0..self.players.len() {
            let Some((tech, left)) = self.players[i].research else { continue };
            if left > dt {
                self.players[i].research = Some((tech, left - dt));
                continue;
            }
            self.players[i].research = None;
            self.players[i].tech[tech as usize] += 1;
            if i as u32 == self.player {
                self.notify(format!("{} improved: {}", tech.name(), tech.effect()));
                self.play_sfx(SfxEvent::BuildDone);
            }
        }
    }

    /// Relics follow whoever holds them and drop where the holder falls.
    /// Each one kept in a Temple earns its owner gold.
    fn update_relics(&mut self, dt: f32) {
        let payday = (self.time / 2.0).floor() > ((self.time - dt) / 2.0).floor();
        for i in 0..self.entities.len() {
            if self.entities[i].kind != Kind::Relic {
                continue;
            }
            let Some(holder) = self.entities[i].aboard else { continue };
            match self.entity(holder).map(|h| (h.pos, h.kind, h.owner)) {
                Some((pos, kind, owner)) => {
                    self.entities[i].pos = pos;
                    if let (Kind::Temple, true, Some(o)) = (kind, payday, owner) {
                        self.players[o as usize].add(Res::Gold, 1);
                    }
                }
                None => {
                    self.entities[i].aboard = None;
                    // A fallen Temple leaves clear ground, a Preacher at sea
                    // does not: always drop it where it can be reached again.
                    if let Some(t) = self.nearest_walkable_tile(self.entities[i].pos) {
                        self.entities[i].pos = vec2(t.0 as f32 + 0.5, t.1 as f32 + 0.5);
                    }
                }
            }
        }
    }

    /// The relic a Preacher carries, if any.
    pub fn carried_relic(&self, holder: u32) -> Option<u32> {
        self.entities
            .iter()
            .find(|e| e.kind == Kind::Relic && e.aboard == Some(holder))
            .map(|e| e.id)
    }

    /// Relics kept in this player's Temples, and relics in the world.
    pub fn relics_held(&self, owner: u32) -> (usize, usize) {
        let mut held = 0;
        let mut total = 0;
        for r in self.entities.iter().filter(|e| e.kind == Kind::Relic) {
            total += 1;
            let safe = r
                .aboard
                .and_then(|id| self.entity(id))
                .is_some_and(|h| h.kind == Kind::Temple && h.owner == Some(owner));
            held += safe as usize;
        }
        (held, total)
    }

    /// Runs the Wonder and relic countdowns and announces them to everyone.
    fn update_holds(&mut self, dt: f32) {
        if self.level_id.is_some() {
            return;
        }
        for i in 0..self.players.len() {
            let owner = i as u32;
            let (held, total) = self.relics_held(owner);
            let wonder = self
                .entities
                .iter()
                .any(|e| {
                    !e.dead
                        && e.kind == Kind::Wonder
                        && e.owner == Some(owner)
                        && e.is_complete_building()
                });
            let p = &mut self.players[i];
            let fresh = [
                (wonder && p.wonder_time == 0.0, "built a Wonder!"),
                (total > 0 && held == total && p.relic_time == 0.0, "hold every relic!"),
            ];
            p.wonder_time = if wonder { p.wonder_time + dt } else { 0.0 };
            p.relic_time = if total > 0 && held == total { p.relic_time + dt } else { 0.0 };
            for (_, what) in fresh.into_iter().filter(|(now, _)| *now) {
                let who = if owner == self.player { "You" } else { player_name(owner) };
                self.notify(format!("{who} {what}"));
                self.play_sfx(SfxEvent::Alert);
            }
        }
    }

    fn update_entity(&mut self, id: u32, dt: f32) {
        let Some(i) = self.index_of(id) else { return };
        // Units aboard a transport are frozen: the ship carries them.
        if self.entities[i].aboard.is_some() {
            return;
        }
        {
            let e = &mut self.entities[i];
            e.cooldown = (e.cooldown - dt).max(0.0);
            e.acquire_timer = (e.acquire_timer - dt).max(0.0);
            e.attacked_timer = (e.attacked_timer - dt).max(0.0);
            e.convert_cooldown = (e.convert_cooldown - dt).max(0.0);
            e.anim += dt;
        }
        let kind = self.entities[i].kind;
        if kind.is_building() {
            self.update_building(i, dt);
            return;
        }
        if !kind.is_unit() {
            return;
        }
        if kind == Kind::Berserker {
            // Berserkers shrug off their wounds.
            let e = &mut self.entities[i];
            e.hp = (e.hp + dt).min(e.max_hp);
        }
        self.turn_unit(i, dt);
        let task = self.entities[i].task;
        match task.kind {
            TaskKind::Idle => self.auto_acquire(i),
            TaskKind::Move => {
                self.move_unit(i, dt);
                if self.path_done(i) {
                    self.set_idle(i);
                }
            }
            TaskKind::AttackMove => {
                if self.entities[i].acquire_timer <= 0.0 {
                    self.entities[i].acquire_timer = 0.4;
                    let pos = self.entities[i].pos;
                    let owner = self.entities[i].owner.unwrap_or(0);
                    if let Some(t) = self.find_enemy_near(pos, 5.0, owner) {
                        self.start_attack(i, t);
                        return;
                    }
                }
                self.move_unit(i, dt);
                if self.path_done(i) {
                    self.set_idle(i);
                }
            }
            TaskKind::Attack => self.update_attack(i, dt),
            TaskKind::Gather => self.update_gather(i, dt),
            TaskKind::Return => self.update_return(i, dt),
            TaskKind::Build => self.update_build(i, dt),
            TaskKind::Repair => self.update_repair(i, dt),
            TaskKind::Heal => self.update_heal(i, dt),
            TaskKind::Convert => self.update_convert(i, dt),
            TaskKind::Relic => self.update_relic_task(i, dt),
            TaskKind::Board => self.update_board(i, dt),
            TaskKind::Unload => self.update_unload(i, dt),
        }
    }

    // -----------------------------------------------------------------
    // Movement & pathing
    // -----------------------------------------------------------------

    /// Swings a unit's heading towards where it walks or what it works on.
    fn turn_unit(&mut self, i: usize, dt: f32) {
        let e = &self.entities[i];
        let want = e.path_dir().or_else(|| {
            let t = self.entity(e.task.target?)?;
            (t.pos - e.pos).try_normalize()
        });
        let Some(want) = want else { return };
        // Heavy hulls and engines come about slowly.
        let rate = if e.kind.is_naval() || e.kind.is_military_vehicle() { 4.0 } else { 12.0 };
        let e = &mut self.entities[i];
        let off = Vec2::from_angle(e.facing).angle_between(want);
        e.facing += off * (rate * dt).min(1.0);
    }

    fn path_done(&self, i: usize) -> bool {
        self.entities[i].path_i >= self.entities[i].path.len()
    }

    fn set_idle(&mut self, i: usize) {
        let e = &mut self.entities[i];
        e.task = Task::idle();
        e.path.clear();
        e.path_i = 0;
        e.build_queue.clear();
        e.convert_progress = 0.0;
    }

    fn move_unit(&mut self, i: usize, dt: f32) {
        let start = self.entities[i].pos;
        let kind = self.entities[i].kind;
        let owner = self.entities[i].owner.unwrap_or(0) as usize;
        let speed = stats(kind).speed * self.players[owner].speed_bonus(kind);
        let mut budget = speed * dt;
        {
            let e = &mut self.entities[i];
            while budget > 0.0 && e.path_i < e.path.len() {
                let target = e.path[e.path_i];
                let delta = target - e.pos;
                let dist = delta.length();
                if dist <= budget {
                    e.pos = target;
                    e.path_i += 1;
                    budget -= dist;
                } else if dist > 0.0001 {
                    e.pos += delta / dist * budget;
                    budget = 0.0;
                } else {
                    e.path_i += 1;
                }
            }
        }
        let moved = self.entities[i].pos.distance(start);
        if self.entities[i].path_i < self.entities[i].path.len() && moved < speed * dt * 0.15 {
            self.entities[i].stuck_timer += dt;
        } else {
            self.entities[i].stuck_timer = 0.0;
        }
        if self.entities[i].stuck_timer > 2.0 {
            self.entities[i].stuck_timer = 0.0;
            self.entities[i].path.clear();
            self.entities[i].path_i = 0;
            if self.entities[i].task.kind == TaskKind::Move {
                self.set_idle(i);
            }
        }
    }

    /// Sets a path to a walkable goal tile, escaping the unit's tile if it is
    /// standing inside a building footprint. Ships path on water instead.
    fn set_path_to_tile(&mut self, i: usize, gt: (i32, i32)) -> bool {
        let naval = self.entities[i].kind.is_naval();
        let pos = self.entities[i].pos;
        let raw = (pos.x.floor() as i32, pos.y.floor() as i32);
        let found = {
            let grid: &[bool] = if naval {
                &self.water_blocked
            } else {
                &self.blocked
            };
            let start_walkable = self.map.walkable(grid, raw.0, raw.1);
            let st = if start_walkable {
                raw
            } else {
                match self.nearest_tile_on(grid, pos) {
                    Some(t) => t,
                    None => return false,
                }
            };
            self.map.find_path(grid, st, gt).map(|mut path| {
                if !start_walkable {
                    path.insert(0, vec2(st.0 as f32 + 0.5, st.1 as f32 + 0.5));
                } else if path.is_empty() {
                    // Already on the goal tile: still walk to its centre. The
                    // unit may have been shoved to the tile's edge by unit
                    // separation, and standing there can leave it just out of
                    // reach of what it wants to gather or drop at.
                    path.push(vec2(gt.0 as f32 + 0.5, gt.1 as f32 + 0.5));
                }
                path
            })
        };
        match found {
            Some(path) => {
                self.entities[i].path = path;
                self.entities[i].path_i = 0;
                true
            }
            None => false,
        }
    }

    fn path_unit_to_point(&mut self, i: usize, dest: Vec2) -> bool {
        let naval = self.entities[i].kind.is_naval();
        let mut gt = (
            (dest.x.floor() as i32).clamp(0, MAP_W - 1),
            (dest.y.floor() as i32).clamp(0, MAP_H - 1),
        );
        {
            let grid: &[bool] = if naval {
                &self.water_blocked
            } else {
                &self.blocked
            };
            if !self.map.walkable(grid, gt.0, gt.1) {
                match self.nearest_tile_on(grid, dest) {
                    Some(t) => gt = t,
                    None => return false,
                }
            }
        }
        self.set_path_to_tile(i, gt)
    }

    fn path_unit_to_entity(&mut self, i: usize, tid: u32) -> bool {
        let Some(t) = self.entity(tid) else {
            return false;
        };
        let naval = self.entities[i].kind.is_naval();
        let actor = self.entities[i].pos;
        if t.dist_to(actor) <= 1.5 {
            self.entities[i].path.clear();
            self.entities[i].path_i = 0;
            return true;
        }
        let min = t.footprint_min();
        let max = t.footprint_max();
        let min_t = (min.x.floor() as i32, min.y.floor() as i32);
        let max_t = (max.x.ceil() as i32, max.y.ceil() as i32);
        let goal = {
            let grid: &[bool] = if naval {
                &self.water_blocked
            } else {
                &self.blocked
            };
            self.map.nearest_walkable_around(grid, min_t, max_t, actor)
        };
        let Some(goal) = goal else {
            return false;
        };
        self.set_path_to_tile(i, goal)
    }

    // -----------------------------------------------------------------
    // Combat
    // -----------------------------------------------------------------

    pub fn find_enemy_near(&self, pos: Vec2, radius: f32, owner: u32) -> Option<u32> {
        let mut best_unit: Option<(f32, u32)> = None;
        let mut best_building: Option<(f32, u32)> = None;
        for e in &self.entities {
            if e.dead || e.kind.is_resource() {
                continue;
            }
            if e.aboard.is_some() {
                continue;
            }
            let Some(o) = e.owner else { continue };
            if o == owner {
                continue;
            }
            let d = e.dist_to(pos);
            if d > radius {
                continue;
            }
            if e.kind.is_unit() {
                if best_unit.map_or(true, |(bd, _)| d < bd) {
                    best_unit = Some((d, e.id));
                }
            } else if best_building.map_or(true, |(bd, _)| d < bd) {
                best_building = Some((d, e.id));
            }
        }
        best_unit.or(best_building).map(|(_, id)| id)
    }

    fn auto_acquire(&mut self, i: usize) {
        if self.entities[i].acquire_timer > 0.0 {
            return;
        }
        self.entities[i].acquire_timer = 0.35;
        let pos = self.entities[i].pos;
        let owner = self.entities[i].owner.unwrap_or(0);
        let kind = self.entities[i].kind;
        if kind == Kind::Preacher {
            // Preachers look for wounded allies instead of enemies.
            if let Some(t) = self.nearest_wounded_ally(pos, 6.0, owner) {
                self.start_heal(i, t);
            }
            return;
        }
        let aggro = stats(kind).aggro;
        if let Some(t) = self.find_enemy_near(pos, aggro, owner) {
            self.start_attack(i, t);
        }
    }

    fn start_attack(&mut self, i: usize, tid: u32) {
        self.entities[i].task = Task::attacking(tid);
        self.entities[i].path.clear();
        self.entities[i].path_i = 0;
        self.entities[i].last_goal = self.entity(tid).map(|t| t.pos).unwrap_or(Vec2::ZERO);
        self.path_unit_to_entity(i, tid);
    }

    fn update_attack(&mut self, i: usize, dt: f32) {
        let Some(tid) = self.entities[i].task.target else {
            self.set_idle(i);
            return;
        };
        let (tpos, tdead) = match self.entity(tid) {
            Some(t) => (t.pos, t.dead),
            None => {
                self.set_idle(i);
                return;
            }
        };
        if tdead {
            self.set_idle(i);
            return;
        }
        let dist = self
            .entity(tid)
            .map(|t| t.dist_to(self.entities[i].pos))
            .unwrap_or(f32::MAX);
        let s = stats(self.entities[i].kind);
        if dist <= s.range + 0.25 {
            self.entities[i].path.clear();
            self.entities[i].path_i = 0;
            if self.entities[i].cooldown <= 0.0 {
                self.entities[i].cooldown = s.interval;
                let owner = self.entities[i].owner.unwrap_or(0);
                let age = self.players[owner as usize].age.idx();
                // Ships improve with the ages: fire arrows from Castle,
                // heavier arrows against buildings from Imperial.
                let kind = self.entities[i].kind;
                let mut atk =
                    self.entities[i].atk + self.players[owner as usize].attack_bonus(kind);
                // Spearmen brace their long weapons: double damage to cavalry.
                let target_cavalry = self
                    .entity(tid)
                    .map(|t| t.kind.is_cavalry())
                    .unwrap_or(false);
                if self.entities[i].kind == Kind::Spearman && target_cavalry {
                    atk *= 2.0;
                }
                // Siege engines are built to break walls, not people.
                let target_building = self
                    .entity(tid)
                    .map(|t| t.kind.is_building())
                    .unwrap_or(false);
                if s.siege && target_building {
                    atk *= 3.5;
                }
                let fire = self.entities[i].kind == Kind::WarShip && age >= 2;
                if self.entities[i].kind == Kind::WarShip && age >= 3 {
                    if self
                        .entity(tid)
                        .map(|t| t.kind.is_building())
                        .unwrap_or(false)
                    {
                        atk *= 1.75;
                    }
                }
                let from = self.entities[i].pos;
                if s.projectile {
                    self.spawn_projectile(from, tid, atk, owner, fire, s.siege);
                } else {
                    self.damage(tid, atk, owner);
                }
                if self.visible_at_pos(from) {
                    self.play_sfx(if s.projectile {
                        SfxEvent::Arrow
                    } else {
                        SfxEvent::Melee
                    });
                }
            }
        } else {
            let need_repath =
                self.path_done(i) || tpos.distance_squared(self.entities[i].last_goal) > 1.0;
            if need_repath {
                self.entities[i].last_goal = tpos;
                self.path_unit_to_entity(i, tid);
            }
            self.move_unit(i, dt);
        }
    }

    // -----------------------------------------------------------------
    // Healing
    // -----------------------------------------------------------------

    /// Nearest friendly unit below full health, for a Preacher to heal.
    pub fn nearest_wounded_ally(&self, pos: Vec2, radius: f32, owner: u32) -> Option<u32> {
        let mut best: Option<(f32, u32)> = None;
        for e in &self.entities {
            if e.dead
                || e.aboard.is_some()
                || !e.kind.is_unit()
                || e.owner != Some(owner)
                || e.hp >= e.max_hp
            {
                continue;
            }
            let d = e.dist_to(pos);
            if d <= radius && best.map_or(true, |(bd, _)| d < bd) {
                best = Some((d, e.id));
            }
        }
        best.map(|(_, id)| id)
    }

    fn start_heal(&mut self, i: usize, tid: u32) {
        self.entities[i].task = Task::healing(tid);
        self.entities[i].path.clear();
        self.entities[i].path_i = 0;
        self.entities[i].last_goal = self.entity(tid).map(|t| t.pos).unwrap_or(Vec2::ZERO);
        self.path_unit_to_entity(i, tid);
    }

    fn update_heal(&mut self, i: usize, dt: f32) {
        let Some(tid) = self.entities[i].task.target else {
            self.set_idle(i);
            return;
        };
        let (tpos, tdead, tfull) = match self.entity(tid) {
            Some(t) => (t.pos, t.dead, t.hp >= t.max_hp),
            None => {
                self.set_idle(i);
                return;
            }
        };
        if tdead || tfull {
            self.set_idle(i);
            return;
        }
        let dist = self
            .entity(tid)
            .map(|t| t.dist_to(self.entities[i].pos))
            .unwrap_or(f32::MAX);
        let s = stats(self.entities[i].kind);
        if dist <= s.range + 0.25 {
            self.entities[i].path.clear();
            self.entities[i].path_i = 0;
            if self.entities[i].cooldown <= 0.0 {
                self.entities[i].cooldown = s.interval;
                let amount = self.entities[i].atk;
                if let Some(t) = self.entity_mut(tid) {
                    t.hp = (t.hp + amount).min(t.max_hp);
                }
                if self.visible_at_pos(tpos) {
                    self.play_sfx(SfxEvent::Heal);
                }
            }
        } else {
            let need_repath =
                self.path_done(i) || tpos.distance_squared(self.entities[i].last_goal) > 1.0;
            if need_repath {
                self.entities[i].last_goal = tpos;
                self.path_unit_to_entity(i, tid);
            }
            self.move_unit(i, dt);
        }
    }

    // -----------------------------------------------------------------
    // Conversion
    // -----------------------------------------------------------------

    /// True when the unit can be converted by a Preacher.
    pub fn can_be_converted(&self, tid: u32, owner: u32) -> bool {
        match self.entity(tid) {
            Some(t) => {
                !t.dead
                    && t.aboard.is_none()
                    && t.kind.is_unit()
                    && !t.kind.is_naval()
                    && t.owner.is_some()
                    && t.owner != Some(owner)
            }
            None => false,
        }
    }

    fn start_convert(&mut self, i: usize, tid: u32) {
        self.entities[i].task = Task::converting(tid);
        self.entities[i].path.clear();
        self.entities[i].path_i = 0;
        self.entities[i].convert_progress = 0.0;
        self.entities[i].last_goal = self.entity(tid).map(|t| t.pos).unwrap_or(Vec2::ZERO);
        self.path_unit_to_entity(i, tid);
    }

    fn update_convert(&mut self, i: usize, dt: f32) {
        let Some(tid) = self.entities[i].task.target else {
            self.set_idle(i);
            return;
        };
        let owner = self.entities[i].owner.unwrap_or(0);
        if !self.can_be_converted(tid, owner) {
            self.set_idle(i);
            return;
        }
        if self.entities[i].convert_cooldown > 0.0 {
            self.set_idle(i);
            return;
        }
        let tpos = match self.entity(tid) {
            Some(t) => t.pos,
            None => {
                self.set_idle(i);
                return;
            }
        };
        let dist = self
            .entity(tid)
            .map(|t| t.dist_to(self.entities[i].pos))
            .unwrap_or(f32::MAX);
        if dist <= CONVERT_RANGE {
            self.entities[i].path.clear();
            self.entities[i].path_i = 0;
            self.entities[i].convert_progress += dt;
            if self.entities[i].convert_progress >= CONVERT_TIME {
                self.entities[i].convert_progress = 0.0;
                self.entities[i].convert_cooldown = CONVERT_COOLDOWN;
                if let Some(t) = self.entity_mut(tid) {
                    t.owner = Some(owner);
                    t.task = Task::idle();
                    t.path.clear();
                    t.path_i = 0;
                    t.build_queue.clear();
                    t.attacked_timer = 0.0;
                    t.convert_progress = 0.0;
                }
                if owner == self.player {
                    self.notify("Enemy converted to your side!");
                    self.play_sfx(SfxEvent::Heal);
                }
                self.set_idle(i);
            }
        } else {
            // Moving or chasing breaks the channel.
            self.entities[i].convert_progress = 0.0;
            let need_repath =
                self.path_done(i) || tpos.distance_squared(self.entities[i].last_goal) > 1.0;
            if need_repath {
                self.entities[i].last_goal = tpos;
                self.path_unit_to_entity(i, tid);
            }
            self.move_unit(i, dt);
        }
    }

    /// Fetches a relic, then carries it to the nearest Temple (or the one the
    /// Preacher was sent to).
    fn update_relic_task(&mut self, i: usize, dt: f32) {
        let id = self.entities[i].id;
        let owner = self.entities[i].owner;
        let pos = self.entities[i].pos;
        let held = self.carried_relic(id);
        let target = self.entities[i].task.target.and_then(|t| self.entity(t)).filter(|t| match held {
            Some(_) => t.kind == Kind::Temple && t.owner == owner && t.is_complete_building(),
            None => t.kind == Kind::Relic && t.aboard.is_none(),
        });
        let Some((tid, dist)) = target.map(|t| (t.id, t.dist_to(pos))) else {
            self.set_idle(i);
            return;
        };
        if dist > 1.6 {
            if self.path_done(i) && !self.path_unit_to_entity(i, tid) {
                self.set_idle(i);
                return;
            }
            self.move_unit(i, dt);
            return;
        }
        let mine = owner == Some(self.player);
        if let Some(relic) = held {
            self.entity_mut(relic).unwrap().aboard = Some(tid);
            if mine {
                self.notify("Relic placed in the Temple");
            }
            self.set_idle(i);
        } else {
            self.entity_mut(tid).unwrap().aboard = Some(id);
            let temple = self
                .buildings_of(owner.unwrap_or(0), Kind::Temple)
                .into_iter()
                .filter_map(|t| self.entity(t))
                .min_by(|a, b| a.dist_to(pos).total_cmp(&b.dist_to(pos)))
                .map(|t| t.id);
            if mine {
                self.notify(if temple.is_some() {
                    "Relic found: taking it to the Temple"
                } else {
                    "Relic found: build a Temple to keep it"
                });
            }
            self.set_idle(i);
            if let Some(t) = temple {
                self.entities[i].task = Task::relic(t);
            }
        }
        if mine {
            self.play_sfx(SfxEvent::Heal);
        }
    }

    /// Walks a soldier to a friendly transport and puts it aboard.
    fn update_board(&mut self, i: usize, dt: f32) {
        let Some(sid) = self.entities[i].task.target else {
            self.set_idle(i);
            return;
        };
        let Some((skind, spos, cargo)) = self
            .entity(sid)
            .map(|s| (s.kind, s.pos, s.passengers.len()))
        else {
            self.set_idle(i);
            return;
        };
        if !skind.is_transport() {
            self.set_idle(i);
            return;
        }
        if cargo >= stats(skind).capacity as usize {
            if self.entities[i].owner == Some(self.player) {
                self.notify("The transport is full");
                self.play_sfx(SfxEvent::Error);
            }
            self.set_idle(i);
            return;
        }
        if self.entities[i].pos.distance(spos) <= 4.0 {
            let uid = self.entities[i].id;
            self.entities[i].aboard = Some(sid);
            self.set_idle(i);
            if let Some(sm) = self.entity_mut(sid) {
                sm.passengers.push(uid);
            }
            if self.entities[i].owner == Some(self.player) {
                self.play_sfx(SfxEvent::Command);
            }
            return;
        }
        self.move_unit(i, dt);
        if self.path_done(i) {
            if self.entities[i].owner == Some(self.player) {
                self.notify("The transport is out of reach");
                self.play_sfx(SfxEvent::Error);
            }
            self.set_idle(i);
        }
    }

    /// Sails a transport to a shore and puts its passengers on land.
    fn update_unload(&mut self, i: usize, dt: f32) {
        if self.entities[i].passengers.is_empty() {
            self.set_idle(i);
            return;
        }
        if !self.path_done(i) {
            self.move_unit(i, dt);
            return;
        }
        let n = self.entities[i].passengers.len();
        let mut spots = self.land_spots_near(self.entities[i].pos, n, 3);
        if spots.is_empty() {
            spots = self.land_spots_near(self.entities[i].task.dest, n, 3);
        }
        if spots.is_empty() {
            if self.entities[i].owner == Some(self.player) {
                self.notify("No shore nearby to unload at");
                self.play_sfx(SfxEvent::Error);
            }
            self.set_idle(i);
            return;
        }
        let passengers = std::mem::take(&mut self.entities[i].passengers);
        let mut remaining = Vec::new();
        let mut landed = 0;
        for pid in passengers {
            if let Some(spot) = spots.get(landed) {
                if let Some(pe) = self.entity_mut(pid) {
                    pe.aboard = None;
                    pe.pos = *spot;
                    pe.task = Task::idle();
                    pe.path.clear();
                    pe.path_i = 0;
                }
                landed += 1;
            } else {
                remaining.push(pid);
            }
        }
        self.entities[i].passengers = remaining;
        if self.entities[i].owner == Some(self.player) {
            self.notify(format!("Unloaded {} soldier(s)", landed));
            self.play_sfx(SfxEvent::Command);
        }
        self.set_idle(i);
    }

    /// A transport was destroyed: dump its cargo on the nearest shore, or
    /// drown the soldiers when there is no land to reach.
    fn lose_transport_cargo(&mut self, ship_id: u32) {
        let (owner, pos, passengers) = match self.entities.iter_mut().find(|e| e.id == ship_id) {
            Some(e) => (e.owner, e.pos, std::mem::take(&mut e.passengers)),
            None => return,
        };
        let mut spots = self.land_spots_near(pos, passengers.len(), 4);
        let mut lost = 0u32;
        for pid in passengers {
            if let Some(pe) = self.entity_mut(pid) {
                if let Some(spot) = spots.pop() {
                    pe.aboard = None;
                    pe.pos = spot;
                    pe.task = Task::idle();
                    pe.path.clear();
                    pe.path_i = 0;
                } else {
                    pe.dead = true;
                    lost += 1;
                }
            }
        }
        if owner == Some(self.player) {
            if lost > 0 {
                self.notify(format!("Your transport sank! {} soldier(s) were lost", lost));
            } else {
                self.notify("Your transport sank! The soldiers made it ashore");
            }
            self.play_sfx(SfxEvent::Alert);
        }
    }

    /// Walkable land tiles around a point, nearest rings first.
    fn land_spots_near(&self, center: Vec2, max: usize, radius: i32) -> Vec<Vec2> {
        let mut spots = Vec::new();
        if max == 0 {
            return spots;
        }
        let t = (center.x.floor() as i32, center.y.floor() as i32);
        for r in 0..=radius {
            for dy in -r..=r {
                for dx in -r..=r {
                    if r > 0 && dx.abs() != r && dy.abs() != r {
                        continue;
                    }
                    let x = t.0 + dx;
                    let y = t.1 + dy;
                    if self.map.walkable(&self.blocked, x, y) {
                        spots.push(vec2(x as f32 + 0.5, y as f32 + 0.5));
                        if spots.len() >= max {
                            return spots;
                        }
                    }
                }
            }
        }
        spots
    }

    fn damage(&mut self, target: u32, atk: f32, _attacker_owner: u32) {
        let Some(t) = self.entity(target) else { return };
        let target_owner = t.owner;
        let armor = stats(t.kind).armor
            + target_owner.map_or(0.0, |o| self.players[o as usize].armour_bonus(t.kind));
        let target_kind = t.kind;
        let target_pos = t.pos;
        let was_complete_building = t.is_complete_building();
        let was_recently_hit = t.attacked_timer > 0.0;
        let dmg = (atk - armor).max(1.0);
        let mut killed = false;
        if let Some(tm) = self.entity_mut(target) {
            tm.hp -= dmg;
            tm.attacked_timer = 5.0;
            if tm.hp <= 0.0 {
                tm.dead = true;
                killed = true;
            }
        }
        if killed {
            if target_kind.is_building() && self.visible_at_pos(target_pos) {
                self.play_sfx(SfxEvent::Crumble);
            }
            if target_owner == Some(self.player) {
                self.losses += 1;
            } else if target_owner.is_some() {
                self.kills += 1;
            }
            if target_kind.is_transport() {
                self.lose_transport_cargo(target);
            }
        }
        // Taking a hit breaks a Preacher's conversion channel.
        if target_kind == Kind::Preacher {
            if let Some(p) = self.entity_mut(target) {
                if p.task.kind == TaskKind::Convert {
                    p.task = Task::idle();
                    p.path.clear();
                    p.path_i = 0;
                    p.convert_progress = 0.0;
                }
            }
        }
        // Warn once per target every few seconds, like the classic "under
        // attack" alarm, instead of spamming a notice for every arrow.
        if target_owner == Some(self.player) && !was_recently_hit {
            if was_complete_building {
                self.notify(format!("Your {} is under attack!", target_kind.name()));
                self.play_sfx(SfxEvent::Alert);
            } else if target_kind.is_unit() {
                self.notify("Your units are under attack!");
                self.play_sfx(SfxEvent::Attack);
            }
        }
    }

    fn spawn_projectile(
        &mut self,
        from: Vec2,
        target: u32,
        attack: f32,
        owner: u32,
        fire: bool,
        stone: bool,
    ) {
        self.projectiles.push(Projectile {
            pos: from,
            target,
            speed: 12.0,
            attack,
            owner,
            ttl: 3.0,
            fire,
            stone,
            from,
        });
    }

    fn update_projectiles(&mut self, dt: f32) {
        let targets: std::collections::HashMap<u32, Vec2> = self
            .entities
            .iter()
            .filter(|e| !e.dead)
            .map(|e| (e.id, e.pos))
            .collect();
        let mut hits: Vec<(u32, f32, u32, bool)> = Vec::new();
        for p in &mut self.projectiles {
            p.ttl -= dt;
            if let Some(tp) = targets.get(&p.target) {
                let to = *tp - p.pos;
                let d = to.length();
                let step = p.speed * dt;
                if d <= step + 0.25 {
                    hits.push((p.target, p.attack, p.owner, p.fire));
                    p.ttl = 0.0;
                } else if d > 0.0001 {
                    p.pos += to / d * step;
                }
            } else {
                p.ttl = 0.0;
            }
        }
        for (t, a, o, fire) in hits {
            self.damage(t, a, o);
            if fire {
                let tp = self.entity(t).map(|e| e.pos);
                if let Some(tp) = tp {
                    let splash: Vec<u32> = self
                        .entities
                        .iter()
                        .filter(|e| {
                            !e.dead
                                && e.id != t
                                && e.owner != Some(o)
                                && !e.kind.is_resource()
                                && e.pos.distance(tp) <= 1.2
                        })
                        .map(|e| e.id)
                        .collect();
                    for id in splash {
                        self.damage(id, a * 0.5, o);
                    }
                }
            }
        }
        self.projectiles.retain(|p| p.ttl > 0.0);
    }

    fn update_building(&mut self, i: usize, dt: f32) {
        let _ = dt;
        if self.entities[i].is_foundation() {
            return;
        }
        let kind = self.entities[i].kind;
        let s = stats(kind);
        if s.attack > 0.0 && self.entities[i].cooldown <= 0.0 {
            let pos = self.entities[i].pos;
            let owner = self.entities[i].owner.unwrap_or(0);
            if let Some(t) = self.find_enemy_near(pos, s.range + 1.0, owner) {
                let atk = self.entities[i].atk + self.players[owner as usize].attack_bonus(kind);
                self.entities[i].cooldown = s.interval;
                if s.projectile {
                    self.spawn_projectile(pos, t, atk, owner, false, false);
                } else {
                    self.damage(t, atk, owner);
                }
                if self.visible_at_pos(pos) {
                    self.play_sfx(SfxEvent::Arrow);
                }
            }
        }
    }

    // -----------------------------------------------------------------
    // Gathering
    // -----------------------------------------------------------------

    fn update_gather(&mut self, i: usize, dt: f32) {
        let carts = self.players[self.entities[i].owner.unwrap_or(0) as usize].level(Tech::Carts);
        let cap = CARRY_CAP + 4 * carts as u32;
        if self.entities[i].carry >= cap {
            self.entities[i].task = Task::returning(self.entities[i].task.target);
            return;
        }
        let Some(tid) = self.entities[i].task.target else {
            self.entities[i].task = Task::returning(None);
            return;
        };
        let (_node_pos, node_ok) = match self.entity(tid) {
            Some(n) => {
                let owner = self.entities[i].owner;
                let naval = self.entities[i].kind.is_naval();
                let netter = self.entities[i].kind == Kind::Villager;
                let fish = n.kind.is_fish();
                // Resource nodes, or one of your own completed farms.
                let fits = n.amount > 0
                    && (fish == naval || (fish && netter && self.fish_near_shore(n.id)))
                    && (n.kind.is_resource()
                        || (n.kind == Kind::Farm
                            && n.is_complete_building()
                            && n.owner == owner
                            && !naval));
                (n.pos, fits)
            }
            None => (Vec2::ZERO, false),
        };
        if !node_ok {
            if self.entities[i].carry > 0 {
                self.entities[i].task = Task::returning(Some(tid));
            } else {
                self.retarget_gather(i);
            }
            return;
        }
        let dist = self
            .entity(tid)
            .map(|n| n.dist_to(self.entities[i].pos))
            .unwrap_or(f32::MAX);
        if dist <= 1.55 {
            self.entities[i].path.clear();
            self.entities[i].path_i = 0;
            self.entities[i].gather_timer += dt;
            while self.entities[i].gather_timer >= GATHER_TIME {
                self.entities[i].gather_timer -= GATHER_TIME;
                let Some(ni) = self.index_of(tid) else { break };
                let space = cap - self.entities[i].carry;
                if space == 0 {
                    break;
                }
                let amt = self.entities[ni].amount.min(space);
                if amt == 0 {
                    self.entities[ni].dead = true;
                    break;
                }
                self.entities[ni].amount -= amt;
                self.entities[i].carry += amt;
                self.entities[i].carry_res = self.entities[ni].kind.resource();
                if self.entities[i].owner == Some(self.player) {
                    let mine = matches!(self.entities[ni].kind, Kind::GoldMine | Kind::StoneMine);
                    self.play_sfx(if mine { SfxEvent::Mine } else { SfxEvent::Chop });
                }
                if self.entities[ni].amount == 0 {
                    self.entities[ni].dead = true;
                }
            }
            if self.entities[i].carry >= cap {
                self.entities[i].task = Task::returning(Some(tid));
            }
        } else {
            if self.path_done(i) && !self.path_unit_to_entity(i, tid) {
                // This node can't be reached - try another one nearby.
                self.retarget_gather_excluding(i, Some(tid));
                return;
            }
            self.move_unit(i, dt);
        }
    }

    /// Back to work after a drop-off. A villager keeps the farm it was given,
    /// or a node of a new resource; otherwise the nearest node will do.
    fn resume_gather(&mut self, i: usize) {
        let e = &self.entities[i];
        let assigned = e.task.target.and_then(|t| self.entity(t)).filter(|t| {
            t.kind.resource().is_some()
                && if t.kind == Kind::Farm {
                    t.owner == e.owner && t.is_complete_building()
                } else {
                    t.kind.resource() != e.carry_res
                }
        });
        match assigned.map(|t| t.id) {
            Some(tid) => {
                self.entities[i].task = Task::gather(tid);
                self.path_unit_to_entity(i, tid);
            }
            None => self.retarget_gather(i),
        }
    }

    fn retarget_gather(&mut self, i: usize) {
        self.retarget_gather_excluding(i, None);
    }

    fn retarget_gather_excluding(&mut self, i: usize, exclude: Option<u32>) {
        let res = self.entities[i].carry_res;
        let pos = self.entities[i].pos;
        let naval = self.entities[i].kind.is_naval();
        let netter = self.entities[i].kind == Kind::Villager;
        let owner = self.entities[i].owner;
        let mut candidates: Vec<(u32, f32)> = self
            .entities
            .iter()
            .filter(|e| {
                !e.dead
                    && e.amount > 0
                    && Some(e.id) != exclude
                    && (e.kind.is_fish() == naval
                        || (netter && e.kind.is_fish() && self.fish_near_shore(e.id)))
                    && (e.kind.is_resource()
                        || (e.kind == Kind::Farm
                            && e.owner == owner
                            && e.is_complete_building()
                            && !naval))
                    && res.map_or(true, |r| e.kind.resource() == Some(r))
            })
            .map(|e| (e.id, e.pos.distance_squared(pos)))
            .collect();
        candidates.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
        // Try nearby nodes first. Once the local patch is exhausted, walk to
        // the nearest matching node anywhere rather than going idle: a
        // villager sent to a berry cluster should keep working after it runs
        // dry, not stop because the next cluster is more than 16 tiles away.
        let (near, far): (Vec<_>, Vec<_>) =
            candidates.into_iter().partition(|(_, d)| *d <= 16.0 * 16.0);
        // Far fallback: land work before swimming for it, so villagers don't
        // abandon the berry patch to net a shoal across the map.
        let (far_land, far_water): (Vec<_>, Vec<_>) = far.into_iter().partition(|(tid, _)| {
            !self
                .entity(*tid)
                .map(|e| e.kind.is_fish())
                .unwrap_or(false)
        });
        let far_ordered = far_land.into_iter().chain(far_water);
        for (tid, _) in near.into_iter().chain(far_ordered.take(6)) {
            if self.path_unit_to_entity(i, tid) {
                self.entities[i].task = Task::gather(tid);
                return;
            }
        }
        self.entities[i].carry_res = None;
        self.set_idle(i);
    }

    /// Resource node whose footprint covers a world point, if any.
    pub fn resource_at(&self, p: Vec2) -> Option<u32> {
        self.entities
            .iter()
            .find(|e| {
                !e.dead
                    && e.kind.is_resource()
                    && e.amount > 0
                    && p.x >= e.footprint_min().x
                    && p.x < e.footprint_max().x
                    && p.y >= e.footprint_min().y
                    && p.y < e.footprint_max().y
            })
            .map(|e| e.id)
    }

    /// True when a shoal is close enough to the shore for a villager to net
    /// it: at least one walkable land tile touches the shoal's footprint.
    pub fn fish_near_shore(&self, id: u32) -> bool {
        let Some(f) = self.entity(id) else {
            return false;
        };
        if !f.kind.is_fish() {
            return false;
        }
        let min = f.footprint_min();
        let max = f.footprint_max();
        let min_t = (min.x.floor() as i32, min.y.floor() as i32);
        let max_t = (max.x.ceil() as i32, max.y.ceil() as i32);
        self.map
            .nearest_walkable_around(&self.blocked, min_t, max_t, f.pos)
            .is_some()
    }

    fn nearest_dropoff(&self, owner: u32, pos: Vec2, naval: bool) -> Option<u32> {
        self.entities
            .iter()
            .filter(|e| {
                !e.dead
                    && e.owner == Some(owner)
                    && e.is_complete_building()
                    && stats(e.kind).dropoff
                    && (!naval || self.touches_water(e))
            })
            .map(|e| (e.id, e.pos.distance_squared(pos)))
            .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
            .map(|(id, _)| id)
    }

    /// True when a building's footprint borders water, so boats can dock there.
    fn touches_water(&self, e: &Entity) -> bool {
        let min = e.footprint_min();
        let max = e.footprint_max();
        for y in min.y.floor() as i32 - 1..=max.y.ceil() as i32 {
            for x in min.x.floor() as i32 - 1..=max.x.ceil() as i32 {
                if self.map.get(x, y) == Terrain::Water {
                    return true;
                }
            }
        }
        false
    }

    fn update_return(&mut self, i: usize, dt: f32) {
        if self.entities[i].carry == 0 {
            self.resume_gather(i);
            return;
        }
        let owner = self.entities[i].owner.unwrap_or(0);
        let pos = self.entities[i].pos;
        let naval = self.entities[i].kind.is_naval();
        let Some(drop) = self.nearest_dropoff(owner, pos, naval) else {
            if owner == self.player {
                self.notify(if naval {
                    "No Dock to drop off fish!"
                } else {
                    "No Town Center to drop off resources!"
                });
            }
            self.set_idle(i);
            return;
        };
        let dist = self
            .entity(drop)
            .map(|d| d.dist_to(pos))
            .unwrap_or(f32::MAX);
        if dist <= 1.7 {
            let res = self.entities[i].carry_res.unwrap_or(Res::Wood);
            let n = self.entities[i].carry;
            self.players[owner as usize].add(res, n);
            self.entities[i].carry = 0;
            if owner == self.player {
                self.play_sfx(SfxEvent::Deposit);
            }
            self.resume_gather(i);
        } else {
            if self.path_done(i) && !self.path_unit_to_entity(i, drop) {
                self.set_idle(i);
                return;
            }
            self.move_unit(i, dt);
        }
    }

    // -----------------------------------------------------------------
    // Construction
    // -----------------------------------------------------------------

    fn update_build(&mut self, i: usize, dt: f32) {
        let Some(fid) = self.entities[i].task.target else {
            self.set_idle(i);
            return;
        };
        let (is_foundation, btime) = match self.entity(fid) {
            Some(f) if f.is_foundation() => (true, stats(f.kind).build_time),
            _ => (false, 0.0),
        };
        if !is_foundation {
            // Finished by someone else or cancelled: on to the next order.
            let e = &mut self.entities[i];
            if e.build_queue.is_empty() {
                self.set_idle(i);
            } else {
                e.task = Task::building(e.build_queue.remove(0));
                e.path.clear();
                e.path_i = 0;
            }
            return;
        }
        let dist = self
            .entity(fid)
            .map(|f| f.dist_to(self.entities[i].pos))
            .unwrap_or(f32::MAX);
        if dist <= 1.8 {
            self.entities[i].path.clear();
            self.entities[i].path_i = 0;
            let Some(fi) = self.index_of(fid) else { return };
            self.entities[i].gather_timer += dt;
            if self.entities[i].gather_timer >= 0.5 {
                self.entities[i].gather_timer -= 0.5;
                if self.entities[fi].owner == Some(self.player) {
                    self.play_sfx(SfxEvent::Build);
                }
            }
            let inc = dt / btime.max(1.0);
            self.entities[fi].build_progress = (self.entities[fi].build_progress + inc).min(1.0);
            self.entities[fi].hp =
                self.entities[fi].max_hp * (0.1 + 0.9 * self.entities[fi].build_progress);
            if self.entities[fi].build_progress >= 1.0 {
                self.entities[fi].hp = self.entities[fi].max_hp;
                if self.entities[fi].owner == Some(self.player) {
                    let name = self.entities[fi].kind.name();
                    self.notify(format!("{} completed", name));
                    self.play_sfx(SfxEvent::BuildDone);
                }
                let finished_kind = self.entities[fi].kind;
                let finished_id = self.entities[fi].id;
                let owner = self.entities[i].owner;
                // A villager that finishes a building moves on to any queued
                // construction orders, then to the nearest unfinished
                // foundation. Walls and shift-placed buildings all benefit.
                if self.entities[i].kind == Kind::Villager {
                    let mut next: Option<u32> = None;
                    while let Some(qid) = self.entities[i].build_queue.first().copied() {
                        self.entities[i].build_queue.remove(0);
                        let ok = self
                            .entity(qid)
                            .map(|e| !e.dead && e.is_foundation() && e.owner == owner)
                            .unwrap_or(false);
                        if ok {
                            next = Some(qid);
                            break;
                        }
                    }
                    // A newly finished farm is immediately put to work by its
                    // builder, before it wanders off to some unrelated nearby
                    // foundation. Explicit shift-queued orders still win.
                    if next.is_none() && finished_kind == Kind::Farm {
                        self.entities[i].task = Task::gather(finished_id);
                        self.path_unit_to_entity(i, finished_id);
                        return;
                    }
                    if next.is_none() {
                        let pos = self.entities[i].pos;
                        next = self
                            .entities
                            .iter()
                            .filter(|e| {
                                !e.dead
                                    && e.owner == owner
                                    && e.is_foundation()
                            })
                            .map(|e| (e.id, e.dist_to(pos)))
                            .filter(|(_, d)| *d <= 14.0)
                            .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
                            .map(|(id, _)| id);
                    }
                    if let Some(nid) = next {
                        self.entities[i].task = Task::building(nid);
                        self.path_unit_to_entity(i, nid);
                        return;
                    }
                }
                self.set_idle(i);
            }
        } else {
            if self.path_done(i) && !self.path_unit_to_entity(i, fid) {
                self.set_idle(i);
                return;
            }
            self.move_unit(i, dt);
        }
    }

    // -----------------------------------------------------------------
    // Repairs
    // -----------------------------------------------------------------

    /// Villagers restore the health of a damaged friendly building or
    /// military vehicle. The work costs half of the target's original price
    /// for a full repair (across every resource it cost) and cannot continue
    /// once the owner runs out.
    fn update_repair(&mut self, i: usize, dt: f32) {
        let Some(tid) = self.entities[i].task.target else {
            self.set_idle(i);
            return;
        };
        let owner = self.entities[i].owner.unwrap_or(0);
        let (valid, full, tpos, tkind) = match self.entity(tid) {
            Some(t) => (
                t.owner == Some(owner) && !t.dead && t.is_repairable(),
                t.hp >= t.max_hp,
                t.pos,
                t.kind,
            ),
            None => {
                self.set_idle(i);
                return;
            }
        };
        if !valid || full {
            self.set_idle(i);
            return;
        }
        let dist = self
            .entity(tid)
            .map(|t| t.dist_to(self.entities[i].pos))
            .unwrap_or(f32::MAX);
        if dist <= 1.8 {
            self.entities[i].path.clear();
            self.entities[i].path_i = 0;
            let max_hp = self.entity(tid).map(|t| t.max_hp).unwrap_or(1.0);
            let missing = self
                .entity(tid)
                .map(|t| (t.max_hp - t.hp).max(0.0))
                .unwrap_or(0.0);
            let s = stats(tkind);
            let work_time = if tkind.is_building() {
                s.build_time
            } else {
                s.train_time
            }
            .max(1.0);
            let hp = ((max_hp / work_time) * dt).min(missing);

            // Charge each resource gradually: a full repair costs half of the
            // target's original price.
            let max_hp = max_hp.max(1.0);
            let mut due = [0u32; 4];
            for r in 0..4 {
                let per_hp = s.cost[r] as f32 * REPAIR_COST_FRAC / max_hp;
                let debt = self.entities[i].repair_debt[r] + hp * per_hp;
                due[r] = debt.floor() as u32;
                self.entities[i].repair_debt[r] = debt - due[r] as f32;
            }
            if due.iter().any(|&d| d > 0) {
                if !self.players[owner as usize].pay(&due) {
                    for r in 0..4 {
                        self.entities[i].repair_debt[r] += due[r] as f32;
                    }
                    if owner == self.player {
                        self.notify("Not enough resources to repair");
                        self.play_sfx(SfxEvent::Error);
                    }
                    self.set_idle(i);
                    return;
                }
            }
            if let Some(t) = self.entity_mut(tid) {
                t.hp = (t.hp + hp).min(t.max_hp);
            }
            self.entities[i].gather_timer += dt;
            if self.entities[i].gather_timer >= 0.5 {
                self.entities[i].gather_timer -= 0.5;
                if owner == self.player {
                    self.play_sfx(SfxEvent::Build);
                }
            }
        } else {
            let need_repath =
                self.path_done(i) || tpos.distance_squared(self.entities[i].last_goal) > 1.0;
            if need_repath {
                self.entities[i].last_goal = tpos;
                self.path_unit_to_entity(i, tid);
            }
            self.move_unit(i, dt);
        }
    }

    // -----------------------------------------------------------------
    // Production & ages
    // -----------------------------------------------------------------

    fn update_production(&mut self, dt: f32) {
        let mut spawns: Vec<(Kind, u32, usize)> = Vec::new();
        for i in 0..self.entities.len() {
            if self.entities[i].dead
                || !self.entities[i].kind.is_building()
                || self.entities[i].is_foundation()
                || self.entities[i].queue.is_empty()
            {
                continue;
            }
            let owner = self.entities[i].owner.unwrap_or(0);
            let needed = stats(self.entities[i].queue[0].kind).pop;
            if self.population(owner) + needed > self.pop_cap(owner) {
                continue;
            }
            self.entities[i].queue[0].remaining -= dt;
            if self.entities[i].queue[0].remaining <= 0.0 {
                let kind = self.entities[i].queue.remove(0).kind;
                spawns.push((kind, owner, i));
            }
        }
        for (kind, owner, bi) in spawns {
            let pos = self.spawn_spot_near_building(bi, kind);
            let rally = self.entities[bi].rally;
            let id = self.spawn_unit(kind, owner, pos);
            // A rally point on a resource sends new villagers straight to work.
            let gather_target = if kind == Kind::Villager {
                self.resource_at(rally)
            } else {
                None
            };
            if let Some(rid) = gather_target {
                if let Some(ui) = self.index_of(id) {
                    self.entities[ui].task = Task::gather(rid);
                    self.path_unit_to_entity(ui, rid);
                }
            } else if pos.distance(rally) > 2.0 {
                if let Some(ui) = self.index_of(id) {
                    self.entities[ui].task = Task::moving(rally);
                    self.path_unit_to_point(ui, rally);
                }
            }
            if owner == self.player {
                self.play_sfx(SfxEvent::Train);
            }
        }
    }

    fn spawn_spot_near_building(&mut self, bi: usize, kind: Kind) -> Vec2 {
        let center = self.entities[bi].pos;
        let rally = self.entities[bi].rally;
        let dir = {
            let d = rally - center;
            if d.length() > 0.001 {
                d.normalize()
            } else {
                vec2(1.0, 0.0)
            }
        };
        let naval = kind.is_naval();
        for k in 0..80 {
            let radius = 1.6 + k as f32 * 0.06;
            let p = center + dir * radius + self.rng.in_circle(1.2);
            let t = (p.x.floor() as i32, p.y.floor() as i32);
            let grid: &[bool] = if naval {
                &self.water_blocked
            } else {
                &self.blocked
            };
            if self.map.walkable(grid, t.0, t.1) {
                return vec2(t.0 as f32 + 0.5, t.1 as f32 + 0.5);
            }
        }
        let fallback = if naval {
            self.nearest_water_tile(center)
        } else {
            self.nearest_walkable_tile(center)
        };
        match fallback {
            Some(t) => vec2(t.0 as f32 + 0.5, t.1 as f32 + 0.5),
            None => center,
        }
    }

    pub fn train(&mut self, bid: u32, kind: Kind) -> bool {
        let (owner, bkind, qlen) = match self.entity(bid) {
            Some(b) if b.is_complete_building() => (b.owner.unwrap_or(0), b.kind, b.queue.len()),
            _ => return false,
        };
        let allowed = match bkind {
            Kind::TownCenter => kind == Kind::Villager,
            Kind::Barracks => matches!(kind, Kind::Militia | Kind::Spearman),
            Kind::ArcheryRange => matches!(kind, Kind::Archer | Kind::HorseArcher),
            Kind::Stable => matches!(kind, Kind::Knight | Kind::Chariot),
            Kind::SiegeWorkshop => matches!(kind, Kind::BatteringRam | Kind::Catapult),
            Kind::Temple => kind == Kind::Preacher,
            Kind::Dock => matches!(
                kind,
                Kind::FishingBoat | Kind::WarShip | Kind::Galleon | Kind::TransportShip
            ),
            _ => false,
        };
        let unique = self.players[owner as usize].civ.is_some_and(|c| c.unique() == (kind, bkind));
        if !allowed && !unique {
            return false;
        }
        if unique && self.players[owner as usize].age.idx() < Age::Castle.idx() {
            if owner == self.player {
                self.notify_error(format!("{} needs the Castle Age", kind.name()));
            }
            return false;
        }
        if qlen >= 5 {
            if owner == self.player {
                self.notify("Production queue is full");
                self.play_sfx(SfxEvent::Error);
            }
            return false;
        }
        let s = stats(kind);
        let cost = self.players[owner as usize].cost(kind);
        if !self.players[owner as usize].can_afford(&cost) {
            if owner == self.player {
                self.notify("Not enough resources");
                self.play_sfx(SfxEvent::Error);
            }
            return false;
        }
        if self.population(owner) + self.queued_pop(owner) + s.pop > self.pop_cap(owner) {
            if owner == self.player {
                self.notify("Need more houses (population limit)");
                self.play_sfx(SfxEvent::Error);
            }
            return false;
        }
        self.players[owner as usize].pay(&cost);
        if let Some(be) = self.entity_mut(bid) {
            be.queue.push(QueueItem {
                kind,
                remaining: s.train_time,
                total: s.train_time,
            });
        }
        true
    }

    pub fn advance_age(&mut self, tc: u32) -> bool {
        let Some(t) = self.entity(tc) else {
            return false;
        };
        if t.kind != Kind::TownCenter || !t.is_complete_building() {
            return false;
        }
        let owner = t.owner.unwrap_or(0) as usize;
        if self.players[owner].age_target.is_some() {
            return false;
        }
        let Some((cost, target)) = self.players[owner].next_age() else {
            if owner as u32 == self.player {
                self.notify("You are already in the Imperial Age");
                self.play_sfx(SfxEvent::Error);
            }
            return false;
        };
        if !self.players[owner].can_afford(&cost) {
            if owner as u32 == self.player {
                self.notify("Not enough resources to advance age");
                self.play_sfx(SfxEvent::Error);
            }
            return false;
        }
        self.players[owner].pay(&cost);
        let p = &mut self.players[owner];
        p.age_target = Some(target);
        p.age_elapsed = 0.0;
        p.age_total = AGE_TIME;
        true
    }

    // -----------------------------------------------------------------
    // Player commands & selection
    // -----------------------------------------------------------------

    /// Starts the next level of an improvement for `owner`.
    pub fn research(&mut self, tech: Tech, owner: u32) -> bool {
        let p = &self.players[owner as usize];
        let level = p.level(tech);
        let cost = tech.cost(level);
        let why = if self.buildings_of(owner, tech.building()).is_empty() {
            "The building for that research is gone"
        } else if p.research.is_some() {
            "Research is already under way"
        } else if level >= Tech::MAX_LEVEL {
            "Already fully improved"
        } else if p.age.idx() < level as usize + 1 {
            "That research needs a later age"
        } else if !p.can_afford(&cost) {
            "Not enough resources"
        } else {
            let p = &mut self.players[owner as usize];
            p.pay(&cost);
            p.research = Some((tech, Tech::TIME));
            return true;
        };
        if owner == self.player {
            self.notify_error(why);
        }
        false
    }

    /// Gives an order for the local player.
    pub fn order(&mut self, order: Order) {
        match &mut self.outbox {
            Some(out) => out.push(order),
            None => self.apply_order(self.player, order),
        }
    }

    /// Carries out an order. It may come from another player's computer, so
    /// nothing in it is trusted: `owner` is vouched for by the server.
    pub fn apply_order(&mut self, owner: u32, order: Order) {
        if owner as usize >= self.players.len() {
            return;
        }
        let owns = |g: &Self, id: u32| g.entity(id).is_some_and(|e| e.owner == Some(owner));
        match order {
            Order::Units { mut ids, cmd } => {
                ids.truncate(MAX_POP as usize);
                self.issue_command(&ids, cmd, owner);
            }
            Order::Train { building, kind } if owns(self, building) => {
                self.train(building, kind);
            }
            Order::AdvanceAge(tc) if owns(self, tc) => {
                self.advance_age(tc);
            }
            Order::Rally { building, pos } if owns(self, building) => {
                self.set_rally(building, pos);
            }
            Order::Place { kind, tiles, builders } if kind.is_building() => {
                let mut placed = Vec::new();
                for t in tiles.into_iter().take(400) {
                    if let Some(id) = self.place_building(kind, owner, t) {
                        placed.push(id);
                    } else if !self.players[owner as usize].can_afford(&self.players[owner as usize].cost(kind)) {
                        break;
                    }
                }
                if let [only] = placed[..] {
                    self.issue_command(&builders, Command::Build(only), owner);
                } else if !builders.is_empty() {
                    // Share a long wall out between the builders.
                    for (k, id) in placed.into_iter().enumerate() {
                        self.issue_command(&[builders[k % builders.len()]], Command::Build(id), owner);
                    }
                }
            }
            Order::Research(tech) => {
                self.research(tech, owner);
            }
            Order::Trade { res, buy } => {
                let ok = !self.buildings_of(owner, Kind::Market).is_empty()
                    && self.players[owner as usize].trade(res, buy);
                if owner == self.player {
                    if ok {
                        self.play_sfx(SfxEvent::Deposit);
                    } else {
                        self.notify_error("Cannot make that trade");
                    }
                }
            }
            Order::Delete(ids) => {
                for id in ids.into_iter().take(400) {
                    self.delete(id, owner);
                }
            }
            Order::Lock { gates, locked } => {
                for id in gates.into_iter().take(400) {
                    if let Some(g) = self.entity_mut(id) {
                        if g.owner == Some(owner) && g.kind == Kind::Gate && g.is_complete_building() {
                            g.locked = locked;
                        }
                    }
                }
                self.rebuild_blocked();
                self.reroute_blocked_units();
                if owner == self.player {
                    self.play_sfx(SfxEvent::Command);
                }
            }
            Order::Resign => {
                for e in &mut self.entities {
                    if e.owner == Some(owner) {
                        e.dead = true;
                    }
                }
                self.notify(format!("{} left the game", player_name(owner)));
            }
            _ => {}
        }
    }

    /// Destroys one of `owner`'s units or buildings. A foundation gives back
    /// the unbuilt share of its price, and queued training is refunded.
    fn delete(&mut self, id: u32, owner: u32) {
        let Some(i) = self.index_of(id) else { return };
        let e = &self.entities[i];
        if e.owner != Some(owner) || e.aboard.is_some() {
            return;
        }
        let kind = e.kind;
        if kind == Kind::TownCenter && self.count_kind(owner, kind) == 1 {
            if owner == self.player {
                self.notify_error("You cannot delete your last Town Center");
            }
            return;
        }
        let p = &mut self.players[owner as usize];
        let mut refund = p.cost(kind).map(|c| (c as f32 * (1.0 - e.build_progress)).round() as u32);
        for q in &e.queue {
            let cost = p.cost(q.kind);
            for (r, c) in refund.iter_mut().zip(cost) {
                *r += c;
            }
        }
        for res in Res::ALL {
            p.add(res, refund[res.idx()]);
        }
        self.entities[i].dead = true;
        if kind.is_transport() {
            self.lose_transport_cargo(id);
        }
        if owner == self.player {
            self.play_sfx(if kind.is_building() { SfxEvent::Crumble } else { SfxEvent::Command });
        }
    }

    /// Sends walkers whose way was just shut (by a locked gate) around it.
    fn reroute_blocked_units(&mut self) {
        let tile = |p: Vec2| (p.x.floor() as i32, p.y.floor() as i32);
        for i in 0..self.entities.len() {
            let e = &self.entities[i];
            let Some(dest) = e.path.last().copied() else { continue };
            if e.dead || e.path_i >= e.path.len() || e.kind.is_naval() {
                continue;
            }
            let mut from = e.pos;
            let clear = e.path[e.path_i..].iter().all(|p| {
                let ok = self.map.line_clear(&self.blocked, tile(from), tile(*p));
                from = *p;
                ok
            });
            if !clear {
                self.entities[i].path.clear();
                self.entities[i].path_i = 0;
                self.path_unit_to_point(i, dest);
            }
        }
    }

    /// Fingerprint of the shared world, to notice when two players' copies
    /// of a multiplayer match have drifted apart.
    pub fn checksum(&self) -> u32 {
        let mut h = 0x811C_9DC5u32;
        let mut eat = |v: u32| h = (h ^ v).wrapping_mul(0x0100_0193);
        eat(self.rng.0 as u32);
        for p in &self.players {
            p.resources.iter().for_each(|r| eat(*r));
        }
        for e in &self.entities {
            eat(e.id);
            eat(e.pos.x.to_bits());
            eat(e.pos.y.to_bits());
            eat(e.hp.to_bits());
        }
        h
    }

    pub fn issue_command(&mut self, ids: &[u32], cmd: Command, owner: u32) {
        let mut k = 0usize;
        let mut applied = false;
        for id in ids {
            let Some(i) = self.index_of(*id) else {
                continue;
            };
            if self.entities[i].owner != Some(owner) || !self.entities[i].kind.is_unit() {
                continue;
            }
            if self.entities[i].aboard.is_some() {
                continue;
            }
            let offset = formation_offset(k);
            k += 1;
            if !matches!(&cmd, Command::Build(_)) {
                self.entities[i].build_queue.clear();
            }
            if !matches!(&cmd, Command::Convert(_)) {
                self.entities[i].convert_progress = 0.0;
            }
            match cmd {
                Command::Move(dest) => {
                    let d = dest + offset;
                    self.entities[i].task = Task::moving(d);
                    self.entities[i].path.clear();
                    self.entities[i].path_i = 0;
                    self.path_unit_to_point(i, d);
                    applied = true;
                }
                Command::Gather(tid) => {
                    let kind = self.entities[i].kind;
                    let naval = kind.is_naval();
                    let fish = self.entity(tid).map(|t| t.kind.is_fish()).unwrap_or(false);
                    // Fishing boats work the water; villagers work the land and
                    // can also net shoals that come in close to the shore.
                    let nets = fish && kind == Kind::Villager && self.fish_near_shore(tid);
                    if stats(kind).gather && (naval == fish || nets) {
                        if nets && !self.path_unit_to_entity(i, tid) {
                            if owner == self.player {
                                self.notify("Cannot reach those fish from the shore");
                                self.play_sfx(SfxEvent::Error);
                            }
                            continue;
                        }
                        self.entities[i].task = Task::gather(tid);
                        self.path_unit_to_entity(i, tid);
                        applied = true;
                    } else if fish && stats(kind).gather && !nets && owner == self.player {
                        self.notify("Those fish are too far from the shore");
                        self.play_sfx(SfxEvent::Error);
                    }
                }
                Command::Attack(tid) => {
                    if self.entities[i].kind != Kind::Preacher {
                        self.start_attack(i, tid);
                        applied = true;
                    }
                }
                Command::AttackMove(dest) => {
                    if stats(self.entities[i].kind).military {
                        self.entities[i].task = Task::attack_moving(dest);
                        self.path_unit_to_point(i, dest);
                    } else {
                        self.entities[i].task = Task::moving(dest);
                        self.path_unit_to_point(i, dest);
                    }
                    applied = true;
                }
                Command::Build(fid) => {
                    if self.entities[i].kind == Kind::Villager {
                        let busy = self.entities[i].task.kind == TaskKind::Build
                            && self.entities[i].task.target != Some(fid);
                        if busy {
                            if !self.entities[i].build_queue.contains(&fid) {
                                self.entities[i].build_queue.push(fid);
                            }
                        } else {
                            self.entities[i].task = Task::building(fid);
                            self.path_unit_to_entity(i, fid);
                        }
                        applied = true;
                    }
                }
                Command::Repair(tid) => {
                    let target = self.entity(tid).map(|t| {
                        (
                            t.owner == Some(owner) && !t.dead && t.is_repairable(),
                            t.hp < t.max_hp,
                            stats(t.kind).name,
                        )
                    });
                    let repairable = self.entities[i].kind == Kind::Villager
                        && target.map(|t| t.0 && t.1).unwrap_or(false);
                    if repairable {
                        self.entities[i].task = Task::repairing(tid);
                        self.path_unit_to_entity(i, tid);
                        applied = true;
                    } else if self.entities[i].kind == Kind::Villager
                        && owner == self.player
                        && target.map(|t| t.0 && !t.1).unwrap_or(false)
                    {
                        let name = target.map(|t| t.2).unwrap_or("Target");
                        self.notify(format!("{} is already at full health", name));
                        self.play_sfx(SfxEvent::Error);
                    }
                }
                Command::Heal(tid) => {
                    let can_heal = self.entities[i].kind == Kind::Preacher
                        && tid != *id
                        && self
                            .entity(tid)
                            .map(|t| t.owner == Some(owner) && t.kind.is_unit() && !t.dead)
                            .unwrap_or(false);
                    if can_heal {
                        self.start_heal(i, tid);
                        applied = true;
                    }
                }
                Command::Convert(tid) => {
                    if self.entities[i].kind == Kind::Preacher
                        && tid != *id
                        && self.can_be_converted(tid, owner)
                    {
                        if self.entities[i].convert_cooldown > 0.0 {
                            if owner == self.player {
                                self.notify("Preacher is not ready to convert yet");
                                self.play_sfx(SfxEvent::Error);
                            }
                            continue;
                        }
                        self.start_convert(i, tid);
                        applied = true;
                    }
                }
                Command::Relic(tid) => {
                    if self.entities[i].kind == Kind::Preacher {
                        self.set_idle(i);
                        self.entities[i].task = Task::relic(tid);
                        self.path_unit_to_entity(i, tid);
                        applied = true;
                    }
                }
                Command::Stop => {
                    self.set_idle(i);
                    applied = true;
                }
                Command::Board(tid) => {
                    let kind = self.entities[i].kind;
                    let ok = !kind.is_naval()
                        && *id != tid
                        && self
                            .entity(tid)
                            .map(|t| t.owner == Some(owner) && t.kind.is_transport())
                            .unwrap_or(false);
                    if ok {
                        self.entities[i].task = Task::boarding(tid);
                        self.entities[i].path.clear();
                        self.entities[i].path_i = 0;
                        // Soldiers path to the nearest shore rather than to the
                        // hull itself, which sits out on the water.
                        let ship_pos = self.entity(tid).map(|t| t.pos).unwrap_or(Vec2::ZERO);
                        let spots = self.land_spots_near(ship_pos, 24, 8);
                        let shore = spots.into_iter().min_by(|a, b| {
                            a.distance_squared(ship_pos)
                                .partial_cmp(&b.distance_squared(ship_pos))
                                .unwrap_or(std::cmp::Ordering::Equal)
                        });
                        match shore {
                            Some(shore) => {
                                self.path_unit_to_point(i, shore);
                            }
                            None => {
                                self.path_unit_to_entity(i, tid);
                            }
                        }
                        applied = true;
                    }
                }
                Command::Unload(dest) => {
                    if self.entities[i].kind.is_transport() {
                        self.entities[i].task = Task::unloading(dest);
                        self.entities[i].path.clear();
                        self.entities[i].path_i = 0;
                        self.path_unit_to_point(i, dest);
                        applied = true;
                    }
                }
            }
        }
        if applied && owner == self.player {
            self.play_sfx(SfxEvent::Command);
        }
    }

    pub fn set_rally(&mut self, bid: u32, pos: Vec2) {
        let mut owner = None;
        if let Some(b) = self.entity_mut(bid) {
            if b.kind.is_building() {
                b.rally = pos;
                owner = b.owner;
            }
        }
        if owner == Some(self.player) {
            self.play_sfx(SfxEvent::Command);
        }
    }

    pub fn selection_center(&self) -> Option<Vec2> {
        let mut sum = Vec2::ZERO;
        let mut n = 0;
        for id in &self.selected {
            if let Some(e) = self.entity(*id) {
                sum += e.pos;
                n += 1;
            }
        }
        if n == 0 { None } else { Some(sum / n as f32) }
    }

    pub fn select_all_town_centers(&mut self) {
        self.selected = self.buildings_of(self.player, Kind::TownCenter);
        if !self.selected.is_empty() {
            self.play_sfx(SfxEvent::Select);
        }
    }

    pub fn select_idle_villager(&mut self) -> Option<u32> {
        let mut idle: Vec<u32> = self
            .entities
            .iter()
            .filter(|e| {
                !e.dead
                    && e.owner == Some(self.player)
                    && e.kind == Kind::Villager
                    && e.task.kind == TaskKind::Idle
            })
            .map(|e| e.id)
            .collect();
        if idle.is_empty() {
            idle = self.units_of(self.player, Kind::Villager);
        }
        if idle.is_empty() {
            return None;
        }
        let picked = idle[self.idle_cycle % idle.len()];
        self.idle_cycle = (self.idle_cycle + 1) % idle.len();
        self.selected = vec![picked];
        self.play_sfx(SfxEvent::Select);
        Some(picked)
    }

    /// Stores the current selection (alive units only) under a number key.
    pub fn assign_control_group(&mut self, slot: usize, ids: &[u32]) {
        if slot >= self.control_groups.len() {
            return;
        }
        self.control_groups[slot] = ids
            .iter()
            .copied()
            .filter(|id| self.entity(*id).is_some())
            .collect();
        if !self.control_groups[slot].is_empty() {
            self.play_sfx(SfxEvent::Click);
        }
    }

    /// Selects a control group. Returns false when the group is empty.
    pub fn recall_control_group(&mut self, slot: usize) -> bool {
        let Some(group) = self.control_groups.get(slot) else {
            return false;
        };
        let ids: Vec<u32> = group
            .iter()
            .copied()
            .filter(|id| self.entity(*id).is_some())
            .collect();
        if ids.is_empty() {
            return false;
        }
        self.selected = ids;
        self.play_sfx(SfxEvent::Select);
        true
    }

    /// Double-click behaviour: selects every unit of the same type that is
    /// currently on screen.
    pub fn select_same_kind_on_screen(&mut self, id: u32, cam: &Camera) -> bool {
        let Some(e) = self.entity(id) else {
            return false;
        };
        let kind = e.kind;
        if !kind.is_unit() {
            return false;
        }
        let ids: Vec<u32> = self
            .entities
            .iter()
            .filter(|e| !e.dead && e.owner == Some(self.player) && e.kind == kind)
            .filter(|e| e.aboard.is_none())
            .filter(|e| {
                let s = cam.world_to_screen(e.pos);
                s.x >= 0.0 && s.x <= cam.viewport.x && s.y >= 0.0 && s.y <= cam.viewport.y
            })
            .map(|e| e.id)
            .collect();
        if ids.is_empty() {
            return false;
        }
        self.selected = ids;
        self.play_sfx(SfxEvent::Select);
        true
    }

    pub fn click_select(&mut self, world: Vec2, cam: &Camera, mouse: Vec2, additive: bool) {
        let before = self.selected.clone();
        if let Some(id) = self.pick(world, cam, mouse) {
            if additive {
                if let Some(p) = self.selected.iter().position(|s| *s == id) {
                    self.selected.remove(p);
                } else {
                    self.selected.push(id);
                }
            } else {
                self.selected = vec![id];
            }
        } else if !additive {
            self.selected.clear();
        }
        if self.selected != before && !self.selected.is_empty() {
            self.play_sfx(SfxEvent::Select);
        }
    }

    pub fn box_select(&mut self, rect: Rect, cam: &Camera, additive: bool) {
        let mut hits = Vec::new();
        for e in &self.entities {
            if e.dead || e.owner != Some(self.player) || !e.kind.is_unit() {
                continue;
            }
            if e.aboard.is_some() {
                continue;
            }
            let s = cam.world_to_screen(e.pos);
            if s.x >= rect.x && s.x <= rect.x + rect.w && s.y >= rect.y && s.y <= rect.y + rect.h {
                hits.push(e.id);
            }
        }
        if additive {
            for id in hits {
                if !self.selected.contains(&id) {
                    self.selected.push(id);
                }
            }
        } else {
            self.selected = hits;
        }
        if !self.selected.is_empty() {
            self.play_sfx(SfxEvent::Select);
        }
    }

    /// What a left click selects: the figure under the cursor, else a
    /// building or resource, else the nearest unit.
    pub fn pick(&self, world: Vec2, cam: &Camera, mouse: Vec2) -> Option<u32> {
        self.pick_with(world, cam, mouse, |_| true)
    }

    /// What a right click orders the selection onto. Own units standing around
    /// a building must not steal the order, unless a Preacher could heal them;
    /// then the wounded win over healthy units and the Preacher itself.
    pub fn pick_target(&self, world: Vec2, cam: &Camera, mouse: Vec2) -> Option<u32> {
        let healing = self
            .selected
            .iter()
            .any(|id| self.entity(*id).is_some_and(|e| e.kind == Kind::Preacher));
        self.pick_with(world, cam, mouse, |e| {
            e.owner != Some(self.player)
                || (healing && e.hp < e.max_hp && self.selected != [e.id])
        })
    }

    /// `figure_first` tells which units win over a building drawn behind or in
    /// front of them (hidden units show through as silhouettes), and over
    /// other units near the cursor.
    fn pick_with(
        &self,
        world: Vec2,
        cam: &Camera,
        mouse: Vec2,
        figure_first: impl Fn(&Entity) -> bool,
    ) -> Option<u32> {
        let mut best_figure: Option<(f32, u32)> = None;
        let mut best_unit: Option<(f32, u32)> = None;
        let mut best_obj: Option<(f32, u32)> = None;
        let mut inside_obj: Option<(f32, u32)> = None;
        for e in &self.entities {
            if e.dead {
                continue;
            }
            if e.aboard.is_some() {
                continue;
            }
            if e.owner != Some(self.player) && !self.visible_at_pos(e.pos) {
                continue;
            }
            if e.kind.is_unit() {
                let s = cam.world_to_screen(e.pos + vec2(0.0, -0.15));
                let d = s.distance(mouse);
                let reach = 22.0 * cam.zoom;
                let first = figure_first(e);
                let rank = if first { d } else { d + reach };
                if d < reach && best_unit.map_or(true, |(bd, _)| rank < bd) {
                    best_unit = Some((rank, e.id));
                }
                if first {
                    if let Some(d) = figure_hit(e, cam, mouse) {
                        if best_figure.map_or(true, |(bd, _)| d < bd) {
                            best_figure = Some((d, e.id));
                        }
                    }
                }
            } else {
                let min = e.footprint_min();
                let max = e.footprint_max();
                let world_hit = world.x >= min.x - 0.2
                    && world.x <= max.x + 0.2
                    && world.y >= min.y - 0.2
                    && world.y <= max.y + 0.2;
                // Tall buildings are drawn well above their ground footprint,
                // so also hit-test the vertical prism of their sprite. Without
                // this, clicking the visible body of a Town Center misses it.
                let sprite_hit = if e.kind.is_building() {
                    building_sprite_hit(e, cam, mouse)
                } else {
                    resource_sprite_hit(e, cam, mouse)
                };
                if world_hit || sprite_hit {
                    let depth = e.pos.x + e.pos.y;
                    if best_obj.map_or(true, |(bd, _)| depth > bd) {
                        best_obj = Some((depth, e.id));
                    }
                    let strict_world = world.x >= min.x
                        && world.x <= max.x
                        && world.y >= min.y
                        && world.y <= max.y;
                    if (strict_world || sprite_hit) && inside_obj.map_or(true, |(bd, _)| depth > bd) {
                        inside_obj = Some((depth, e.id));
                    }
                }
            }
        }
        // A building or resource tile under the cursor wins over units that
        // are merely near the cursor. Units cannot stand inside footprints,
        // so this makes large buildings like a Town Center easy to click for
        // selection and right-click repairs even when villagers mill around.
        best_figure
            .or(inside_obj)
            .map(|(_, id)| id)
            .or_else(|| best_unit.map(|(_, id)| id))
            .or_else(|| best_obj.map(|(_, id)| id))
    }

    pub fn visible_at_pos(&self, p: Vec2) -> bool {
        let x = p.x.floor() as i32;
        let y = p.y.floor() as i32;
        if x < 0 || y < 0 || x >= MAP_W || y >= MAP_H {
            return false;
        }
        self.visible[(y * MAP_W + x) as usize]
    }

    // -----------------------------------------------------------------
    // Placement
    // -----------------------------------------------------------------

    pub fn placement_tile(&self) -> (i32, i32) {
        let kind = self.placement.unwrap_or(Kind::House);
        let (w, h) = stats(kind).foot;
        let p = self.mouse_world;
        (
            (p.x - w as f32 / 2.0).floor() as i32,
            (p.y - h as f32 / 2.0).floor() as i32,
        )
    }

    pub fn can_place(&self, kind: Kind, tile: (i32, i32)) -> bool {
        let (w, h) = stats(kind).foot;
        // Docks straddle the shoreline: their footprint may cover water, but
        // they need water for the boats and reachable land for the builders.
        let shoreline = kind == Kind::Dock;
        let mut has_water = false;
        let mut has_land = false;
        for dy in 0..h {
            for dx in 0..w {
                let x = tile.0 + dx;
                let y = tile.1 + dy;
                if !self.map.in_bounds(x, y) {
                    return false;
                }
                let idx = (y * MAP_W + x) as usize;
                if self.map.get(x, y) == Terrain::Water {
                    if !shoreline {
                        return false;
                    }
                    has_water = true;
                    if self.water_blocked[idx] {
                        return false;
                    }
                } else {
                    has_land = true;
                    if self.blocked[idx] {
                        return false;
                    }
                }
            }
        }
        if shoreline && (!has_water || !has_land) {
            return false;
        }
        true
    }

    /// Why this player may not build `kind` yet, if so.
    pub fn build_locked(&self, kind: Kind, owner: u32) -> Option<&'static str> {
        if kind != Kind::Wonder {
            return None;
        }
        if self.level_id.is_some() {
            Some("Wonders are for skirmish and multiplayer games")
        } else if self.players[owner as usize].age != Age::Imperial {
            Some("A Wonder needs the Imperial Age")
        } else {
            None
        }
    }

    pub fn place_building(&mut self, kind: Kind, owner: u32, tile: (i32, i32)) -> Option<u32> {
        if !self.can_place(kind, tile) {
            if owner == self.player {
                self.notify("Cannot build there");
                self.play_sfx(SfxEvent::Error);
            }
            return None;
        }
        if let Some(why) = self.build_locked(kind, owner) {
            if owner == self.player {
                self.notify_error(why);
            }
            return None;
        }
        let s = stats(kind);
        let cost = self.players[owner as usize].cost(kind);
        if !self.players[owner as usize].can_afford(&cost) {
            if owner == self.player {
                self.notify("Not enough resources");
                self.play_sfx(SfxEvent::Error);
            }
            return None;
        }
        self.players[owner as usize].pay(&cost);
        let id = self.spawn_building(kind, owner, tile, false);
        self.rebuild_blocked();

        // Push any units that were standing on the foundation.
        let (w, h) = s.foot;
        let trapped: Vec<u32> = self
            .entities
            .iter()
            .filter(|e| {
                e.kind.is_unit()
                    && e.pos.x >= tile.0 as f32
                    && e.pos.x < (tile.0 + w) as f32
                    && e.pos.y >= tile.1 as f32
                    && e.pos.y < (tile.1 + h) as f32
            })
            .map(|e| e.id)
            .collect();
        for uid in trapped {
            let Some(i) = self.index_of(uid) else {
                continue;
            };
            let p = self.entities[i].pos;
            let naval = self.entities[i].kind.is_naval();
            let goal = if naval {
                self.map.nearest_walkable_around(
                    &self.water_blocked,
                    tile,
                    (tile.0 + w, tile.1 + h),
                    p,
                )
            } else {
                self.map
                    .nearest_walkable_around(&self.blocked, tile, (tile.0 + w, tile.1 + h), p)
            };
            if let Some(goal) = goal {
                let dest = vec2(goal.0 as f32 + 0.5, goal.1 as f32 + 0.5);
                self.entities[i].task = Task::moving(dest);
                self.path_unit_to_point(i, dest);
            }
        }
        Some(id)
    }

    pub fn find_spot_near(&self, kind: Kind, center: Vec2) -> Option<(i32, i32)> {
        let (w, h) = stats(kind).foot;
        for r in 1i32..14 {
            for dy in -r..=r {
                for dx in -r..=r {
                    if dx.abs() != r && dy.abs() != r {
                        continue;
                    }
                    let cx = center.x as i32 + dx;
                    let cy = center.y as i32 + dy;
                    let tile = (cx - w / 2, cy - h / 2);
                    if self.can_place(kind, tile) {
                        return Some(tile);
                    }
                }
            }
        }
        None
    }

    // -----------------------------------------------------------------
    // Physics
    // -----------------------------------------------------------------

    fn separate_units(&mut self) {
        let n = self.entities.len();
        for a in 0..n {
            let (pa, ra, ua, ka, wa) = {
                let e = &self.entities[a];
                (
                    e.pos,
                    stats(e.kind).radius,
                    e.kind.is_unit() && !e.dead && e.aboard.is_none(),
                    e.kind,
                    e.path_dir(),
                )
            };
            if !ua {
                continue;
            }
            for b in a + 1..n {
                let (pb, rb, ub, kb, wb) = {
                    let e = &self.entities[b];
                    (
                        e.pos,
                        stats(e.kind).radius,
                        e.kind.is_unit() && !e.dead && e.aboard.is_none(),
                        e.kind,
                        e.path_dir(),
                    )
                };
                if !ub {
                    continue;
                }
                let delta = pb - pa;
                let dist = delta.length();
                let min = ra + rb;
                if dist < min && dist > 0.0001 {
                    let push = (min - dist) * 0.5;
                    let dir = delta / dist;
                    let na = pa - dir * push;
                    let nb = pb + dir * push;
                    // Never shove a walker backwards along its path: a crowd
                    // pushing everyone back the way they came is how groups
                    // of villagers deadlock in place and stop working.
                    let ok_a = wa.map_or(true, |w| (na - pa).dot(w) >= 0.0);
                    let ok_b = wb.map_or(true, |w| (nb - pb).dot(w) >= 0.0);
                    if ok_a && self.tile_walkable_for(ka, na) {
                        self.entities[a].pos = na;
                    }
                    if ok_b && self.tile_walkable_for(kb, nb) {
                        self.entities[b].pos = nb;
                    }
                } else if dist <= 0.0001 {
                    self.entities[b].pos += vec2(0.05, 0.0);
                }
            }
        }
        for e in &mut self.entities {
            if e.kind.is_unit() {
                e.pos.x = e.pos.x.clamp(0.5, MAP_W as f32 - 0.5);
                e.pos.y = e.pos.y.clamp(0.5, MAP_H as f32 - 0.5);
            }
        }
    }

    fn tile_walkable_for(&self, kind: Kind, p: Vec2) -> bool {
        let x = p.x.floor() as i32;
        let y = p.y.floor() as i32;
        let grid: &[bool] = if kind.is_naval() {
            &self.water_blocked
        } else {
            &self.blocked
        };
        self.map.walkable(grid, x, y)
    }

    /// True when land units could stand at this point (used to tell a
    /// transport's right-click "unload here" from "sail here").
    pub fn is_land_point(&self, p: Vec2) -> bool {
        self.tile_walkable_for(Kind::Villager, p)
    }

    // -----------------------------------------------------------------
    // Visibility, blocking, outcome
    // -----------------------------------------------------------------

    pub fn rebuild_blocked(&mut self) {
        let mut land = self.map.base_blocked();
        // A ford is water that land units may walk over (a bridge/shallow).
        for (idx, is_ford) in self.ford.iter().enumerate() {
            if *is_ford && idx < land.len() {
                land[idx] = false;
            }
        }
        let mut water: Vec<bool> = self
            .map
            .terrain
            .iter()
            .map(|t| *t != Terrain::Water)
            .collect();
        for e in &self.entities {
            if e.dead || !(e.kind.blocks() || e.locked) {
                continue;
            }
            let min = e.footprint_min();
            let (w, h) = stats(e.kind).foot;
            for dy in 0..h {
                for dx in 0..w {
                    let x = min.x as i32 + dx;
                    let y = min.y as i32 + dy;
                    if self.map.in_bounds(x, y) {
                        let idx = (y * MAP_W + x) as usize;
                        land[idx] = true;
                        water[idx] = true;
                    }
                }
            }
        }
        self.blocked = land;
        self.water_blocked = water;
        self.blocked_dirty = false;
    }

    pub fn update_visibility(&mut self) {
        let mut vis = vec![false; (MAP_W * MAP_H) as usize];
        for e in &self.entities {
            if e.dead || e.owner != Some(self.player) {
                continue;
            }
            if e.aboard.is_some() {
                continue;
            }
            if e.is_foundation() {
                continue;
            }
            let r = match e.kind {
                Kind::TownCenter => 9.0,
                Kind::House => 5.0,
                Kind::Barracks | Kind::ArcheryRange | Kind::Stable | Kind::SiegeWorkshop => 6.5,
                Kind::WatchTower => 8.0,
                Kind::Dock => 7.0,
                _ => 6.0,
            };
            let r2 = r * r;
            let minx = (e.pos.x - r).floor().max(0.0) as i32;
            let maxx = (e.pos.x + r).ceil().min(MAP_W as f32) as i32;
            let miny = (e.pos.y - r).floor().max(0.0) as i32;
            let maxy = (e.pos.y + r).ceil().min(MAP_H as f32) as i32;
            for y in miny..maxy {
                for x in minx..maxx {
                    let c = vec2(x as f32 + 0.5, y as f32 + 0.5);
                    if c.distance_squared(e.pos) <= r2 {
                        vis[(y * MAP_W + x) as usize] = true;
                    }
                }
            }
        }
        for i in 0..vis.len() {
            if vis[i] {
                self.explored[i] = true;
            }
        }
        self.visible = vis;
    }

    fn check_outcome(&mut self) {
        if self.outcome.is_some() {
            return;
        }
        let holder = self
            .players
            .iter()
            .find(|p| p.wonder_time >= HOLD_TIME || p.relic_time >= HOLD_TIME)
            .map(|p| p.id);
        if let Some(winner) = holder {
            let won = winner == self.player;
            self.outcome = Some(if won { Outcome::Victory } else { Outcome::Defeat });
            self.play_sfx(if won { SfxEvent::Victory } else { SfxEvent::Defeat });
            return;
        }
        let player_tc = self.count_kind(self.player, Kind::TownCenter);
        if player_tc == 0 {
            self.outcome = Some(Outcome::Defeat);
            self.play_sfx(SfxEvent::Defeat);
            return;
        }
        let players = self.players.len() as u32;
        let enemy_tc: usize = (0..players)
            .filter(|o| *o != self.player)
            .map(|o| self.count_kind(o, Kind::TownCenter))
            .sum();
        let won = match self.objective {
            Objective::Conquest => enemy_tc == 0,
            Objective::Survive(t) => self.time >= t,
            Objective::Gather(res, n) => self.players[self.player as usize].amount(res) >= n,
        };
        if won {
            self.outcome = Some(Outcome::Victory);
            self.play_sfx(SfxEvent::Victory);
        }
    }

    // -----------------------------------------------------------------
    // Convenience for the UI / renderer
    // -----------------------------------------------------------------

    pub fn selected_entities(&self) -> Vec<&Entity> {
        self.selected
            .iter()
            .filter_map(|id| self.entity(*id))
            .collect()
    }

    pub fn primary_selected(&self) -> Option<&Entity> {
        self.selected.iter().find_map(|id| self.entity(*id))
    }

    pub fn clock(&self) -> String {
        format_time(self.time)
    }

    pub fn objective_text(&self) -> String {
        match self.objective {
            Objective::Conquest => "Destroy the enemy Town Center".to_string(),
            Objective::Survive(t) => format!(
                "Survive for {}  ({} left)",
                format_time(t),
                format_time((t - self.time).max(0.0))
            ),
            Objective::Gather(res, n) => format!(
                "Stockpile {} {}  ({}/{})",
                n,
                res.name(),
                self.players[self.player as usize].amount(res),
                n
            ),
        }
    }

    // -----------------------------------------------------------------
    // Save & load
    // -----------------------------------------------------------------

    pub fn save_to_file(&self, path: &str) -> Result<(), String> {
        let json = serde_json::to_string_pretty(self).map_err(|e| format!("serialize: {e}"))?;
        crate::storage::write_file(path, &json)
    }

    pub fn load_from_file(path: &str) -> Result<Game, String> {
        let data = crate::storage::read_file(path)?;
        let mut g: Game = serde_json::from_str(&data).map_err(|e| format!("parse: {e}"))?;
        // Saves made before the map was resized (or otherwise inconsistent)
        // cannot be loaded into the current grid; refuse them cleanly instead
        // of indexing out of bounds while rebuilding visibility.
        let tiles = (MAP_W * MAP_H) as usize;
        if g.map.w != MAP_W
            || g.map.h != MAP_H
            || g.map.terrain.len() != tiles
            || g.explored.len() != tiles
            || g.ford.len() != tiles
        {
            return Err("save was made for a different map size".to_string());
        }
        if g.ais.is_empty() {
            for (i, p) in g.players.iter().enumerate() {
                if p.is_ai {
                    g.ais.push(AiState::for_player(1 + i as u64, i as u32));
                }
            }
        }
        g.paused = false;
        g.blocked_dirty = true;
        g.rebuild_blocked();
        g.update_visibility();
        g.sound_events.clear();
        Ok(g)
    }

    /// Path for a fresh save file, so saves accumulate instead of overwriting.
    pub fn new_save_path() -> String {
        let secs = crate::storage::now_secs();
        format!("savegame-{secs}.json")
    }

    /// Newest save file on disk, if any.
    pub fn newest_save() -> Option<String> {
        save_files().first().map(|(path, _)| path.clone())
    }

    /// All saves on disk, newest first, ready to show in the load menu.
    pub fn list_saves() -> Vec<SaveEntry> {
        let now = crate::storage::now_secs();
        save_files()
            .into_iter()
            .map(|(path, modified)| {
                let ago = format_ago(now.saturating_sub(modified));
                let shown = path.strip_prefix("./").unwrap_or(&path);
                match Game::load_from_file(&path) {
                    Ok(g) => {
                        let mission = match g.level_id {
                            Some(i) => LEVELS
                                .get(i)
                                .map(|l| format!("Mission {}: {}", i + 1, l.name))
                                .unwrap_or_else(|| "Campaign".to_string()),
                            None => "Skirmish".to_string(),
                        };
                        let is_auto = shown.contains("-auto-");
                        let auto = if is_auto { "AUTO  /  " } else { "" };
                        SaveEntry {
                            summary: format!("{auto}{mission}  /  {}", format_time(g.time)),
                            detail: format!("saved {ago}  /  {shown}"),
                            path,
                        }
                    }
                    Err(_) => SaveEntry {
                        summary: "Unreadable save".to_string(),
                        detail: format!("saved {ago}  /  {shown}"),
                        path,
                    },
                }
            })
            .collect()
    }

    /// Cheap helper used by the minimap and AI.
    pub fn tile_visible(&self, x: i32, y: i32) -> bool {
        self.map.in_bounds(x, y) && self.visible[(y * MAP_W + x) as usize]
    }

    pub fn tile_explored(&self, x: i32, y: i32) -> bool {
        self.map.in_bounds(x, y) && self.explored[(y * MAP_W + x) as usize]
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// One entry in the load-game menu.
pub struct SaveEntry {
    pub path: String,
    /// e.g. "Mission 3: Gold Rush  /  04:12"
    pub summary: String,
    /// e.g. "saved 5 min ago  /  savegame-1234.json"
    pub detail: String,
}

/// Saved games, newest first, wherever this build keeps them (disk or
/// browser storage).
fn save_files() -> Vec<(String, u64)> {
    crate::storage::list_files()
}

fn format_ago(secs: u64) -> String {
    if secs < 60 {
        "just now".to_string()
    } else if secs < 3600 {
        format!("{} min ago", secs / 60)
    } else if secs < 86_400 {
        format!("{} h ago", secs / 3600)
    } else {
        format!("{} d ago", secs / 86_400)
    }
}

// ---------------------------------------------------------------------------
// Walls
// ---------------------------------------------------------------------------

/// Tiles along the perimeter of the rectangle spanned by two world points
/// (or the line itself when the drag is flat). Used by wall placement.
pub fn wall_tiles_between(a: Vec2, b: Vec2) -> Vec<(i32, i32)> {
    let x0 = a.x.floor() as i32;
    let y0 = a.y.floor() as i32;
    let x1 = b.x.floor() as i32;
    let y1 = b.y.floor() as i32;
    let (xmin, xmax) = (x0.min(x1), x0.max(x1));
    let (ymin, ymax) = (y0.min(y1), y0.max(y1));
    let mut tiles = Vec::new();
    if xmin == xmax && ymin == ymax {
        tiles.push((xmin, ymin));
    } else {
        for x in xmin..=xmax {
            tiles.push((x, ymin));
            if ymax != ymin {
                tiles.push((x, ymax));
            }
        }
        for y in ymin + 1..ymax {
            tiles.push((xmin, y));
            if xmax != xmin {
                tiles.push((xmax, y));
            }
        }
    }
    tiles
}

/// What other players call this player: the colour of their banners.
pub fn player_name(id: u32) -> &'static str {
    ["Blue", "Red", "Green", "Gold"].get(id as usize).copied().unwrap_or("Somebody")
}

fn mirror(p: Vec2) -> Vec2 {
    vec2(MAP_W as f32 - p.x, MAP_H as f32 - p.y)
}

/// Starting bases, one per player, spread around the map.
fn base_positions(n: usize) -> Vec<Vec2> {
    match n {
        // Classic duel: opposite corners.
        0 | 1 | 2 => {
            let p0 = vec2(15.5, 77.5);
            vec![p0, mirror(p0)]
        }
        // Three players: a triangle.
        3 => vec![vec2(21.5, 76.5), vec2(73.5, 76.5), vec2(48.5, 20.5)],
        // Four players: one per corner.
        _ => vec![
            vec2(20.5, 76.5),
            vec2(75.5, 76.5),
            vec2(75.5, 19.5),
            vec2(20.5, 19.5),
        ],
    }
}

fn default_true() -> bool {
    true
}

fn default_speed() -> f32 {
    1.0
}

fn empty_control_groups() -> [Vec<u32>; 10] {
    std::array::from_fn(|_| Vec::new())
}

fn vec2_zero() -> Vec2 {
    Vec2::ZERO
}

/// Approximate pixel height of a building's rendered walls, roof and banner.
fn building_pick_height(kind: Kind) -> f32 {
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

/// Screen-space hit test for a building drawn above its ground footprint.
fn building_sprite_hit(e: &Entity, cam: &Camera, mouse: Vec2) -> bool {
    let min = e.footprint_min();
    let max = e.footprint_max();
    let w = max.x - min.x;
    let h = max.y - min.y;
    let z = cam.zoom;
    let c = cam.world_to_screen(e.pos);
    let rx = ((w + h) * 0.5 * TILE_W * 0.5 * z).max(1.0);
    let ry = ((w + h) * 0.5 * TILE_H * 0.5 * z).max(1.0);
    let dx = (mouse.x - c.x).abs();
    let budget = 1.0 - dx / rx;
    if budget <= 0.0 {
        return false;
    }
    // The mouse can point at any height along the building's vertical prism:
    // equivalent ground points are mouse.y + hgt for hgt in [0, height_px].
    let height_px = building_pick_height(e.kind) * z;
    let diamond_low = c.y - budget * ry;
    let diamond_high = c.y + budget * ry;
    mouse.y + height_px >= diamond_low && mouse.y <= diamond_high
}

/// Whether the cursor is on the part of a tree, rock or bush that is drawn
/// above its ground tile.
fn resource_sprite_hit(e: &Entity, cam: &Camera, mouse: Vec2) -> bool {
    let (half_w, height) = match e.kind {
        Kind::Tree => (14.0, 42.0),
        Kind::GoldMine | Kind::StoneMine => (16.0, 24.0),
        Kind::BerryBush => (12.0, 20.0),
        _ => return false,
    };
    let d = (mouse - cam.world_to_screen(e.pos)) / cam.zoom;
    d.x.abs() <= half_w && d.y <= 0.0 && d.y >= -height
}

/// Distance from the cursor to the middle of a unit's drawn body, if on it.
fn figure_hit(e: &Entity, cam: &Camera, mouse: Vec2) -> Option<f32> {
    let half = vec2(unit_base(e.kind).0 * 0.75, unit_height(e.kind) * 0.5) * cam.zoom;
    let d = mouse - (cam.world_to_screen(e.pos) - vec2(0.0, half.y));
    (d.x.abs() <= half.x && d.y.abs() <= half.y).then(|| d.length())
}

fn formation_offset(k: usize) -> Vec2 {
    if k == 0 {
        return Vec2::ZERO;
    }
    let ring = (k as f32).sqrt().ceil();
    let angle = k as f32 * 2.399_963;
    vec2(angle.cos(), angle.sin()) * (0.3 + ring * 0.22)
}

fn edge_tiles() -> Vec<(i32, i32)> {
    let mut v = Vec::new();
    for x in 0..MAP_W {
        v.push((x, 0));
        v.push((x, MAP_H - 1));
    }
    for y in 1..MAP_H - 1 {
        v.push((0, y));
        v.push((MAP_W - 1, y));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(g: &mut Game, seconds: f32) {
        let mut t = 0.0;
        while t < seconds {
            g.update(1.0 / 30.0);
            t += 1.0 / 30.0;
        }
    }

    /// A point offset from the player's base toward the map centre, so a
    /// carved sea stays on the board wherever the shuffled base lands.
    fn sea_near_base(g: &Game, dx: f32, dy: f32) -> Vec2 {
        let b = g.bases[0];
        let sx = if b.x < MAP_W as f32 * 0.5 { dx } else { -dx };
        let sy = if b.y < MAP_H as f32 * 0.5 { dy } else { -dy };
        b + vec2(sx, sy)
    }

    #[test]
    fn units_turn_towards_where_they_walk() {
        let mut g = Game::new(7);
        let id = g.spawn_unit(Kind::Militia, 0, g.bases[0] + vec2(4.0, 0.0));
        for dir in [vec2(-1.0, 0.0), vec2(0.0, 1.0), vec2(0.0, -1.0)] {
            let i = g.index_of(id).unwrap();
            let pos = g.entities[i].pos;
            g.entities[i].path = vec![pos + dir * 5.0];
            g.entities[i].path_i = 0;
            for _ in 0..30 {
                g.turn_unit(i, 1.0 / 30.0);
            }
            assert!(Vec2::from_angle(g.entities[i].facing).dot(dir) > 0.99);
        }
    }

    #[test]
    fn campaign_maps_vary_per_play() {
        let canonical = Game::new_level(0);
        let varied = Game::new_level_with_seed(0, 0xC0FF_EE12_3456_789A);
        let changed = canonical
            .map
            .terrain
            .iter()
            .zip(&varied.map.terrain)
            .filter(|(a, b)| a != b)
            .count();
        assert!(changed > 10, "campaign replay reused the same map ({changed} tiles differ)");
        // The level keeps its terrain style even when the layout changes.
        let water = |g: &Game| g.map.terrain.iter().filter(|t| **t == Terrain::Water).count();
        assert!(water(&varied) > 0, "varied level lost its water");
    }

    #[test]
    fn map_is_reachable_between_bases() {
        for seed in 1..6 {
            let g = Game::new(seed);
            let s = g.nearest_walkable_tile(g.bases[0]).unwrap();
            let e = g.nearest_walkable_tile(g.bases[1]).unwrap();
            assert!(
                g.map.find_path(&g.blocked, s, e).is_some(),
                "seed {seed} unreachable"
            );
        }
    }

    #[test]
    fn starts_with_town_centers_and_villagers() {
        let g = Game::new(9);
        assert_eq!(g.count_kind(0, Kind::TownCenter), 1);
        assert_eq!(g.count_kind(1, Kind::TownCenter), 1);
        assert_eq!(g.units_of(0, Kind::Villager).len(), 3);
        assert_eq!(g.units_of(1, Kind::Villager).len(), 3);
    }

    #[test]
    fn villager_gathers_wood_and_deposits() {
        let mut g = Game::new(3);
        let v = g.units_of(0, Kind::Villager)[0];
        let tree = g
            .entities
            .iter()
            .filter(|e| e.kind == Kind::Tree && !e.dead)
            .min_by(|a, b| {
                a.pos
                    .distance(g.entity(v).map(|e| e.pos).unwrap_or(Vec2::ZERO))
                    .partial_cmp(
                        &b.pos
                            .distance(g.entity(v).map(|e| e.pos).unwrap_or(Vec2::ZERO)),
                    )
                    .unwrap()
            })
            .map(|e| e.id)
            .unwrap();
        let start = g.players[0].resources[Res::Wood.idx()];
        g.issue_command(&[v], Command::Gather(tree), 0);
        step(&mut g, 40.0);
        assert!(
            g.players[0].resources[Res::Wood.idx()] > start,
            "no wood was deposited"
        );
    }

    #[test]
    fn town_center_trains_villagers() {
        let mut g = Game::new(5);
        g.players[0].resources = [1000; 4];
        let tc = g.buildings_of(0, Kind::TownCenter)[0];
        let before = g.units_of(0, Kind::Villager).len();
        assert!(g.train(tc, Kind::Villager));
        step(&mut g, 14.0);
        assert!(g.units_of(0, Kind::Villager).len() > before);
    }

    #[test]
    fn population_cap_blocks_training() {
        let mut g = Game::new(5);
        g.players[0].resources = [1000; 4];
        let tc = g.buildings_of(0, Kind::TownCenter)[0];
        let cap = g.pop_cap(0);
        while g.population(0) < cap {
            let spot = g.nearest_walkable_tile(g.bases[0]).unwrap();
            g.spawn_unit(
                Kind::Militia,
                0,
                vec2(spot.0 as f32 + 0.5, spot.1 as f32 + 0.5),
            );
        }
        assert!(!g.train(tc, Kind::Villager));
    }

    #[test]
    fn militia_kills_enemy_villager() {
        let mut g = Game::new(8);
        let spot = g.nearest_walkable_tile(g.bases[0]).unwrap();
        let p = vec2(spot.0 as f32 + 0.5, spot.1 as f32 + 0.5);
        let attacker = g.spawn_unit(Kind::Militia, 0, p);
        let victim = g.spawn_unit(Kind::Villager, 1, p + vec2(1.0, 0.0));
        g.issue_command(&[attacker], Command::Attack(victim), 0);
        step(&mut g, 20.0);
        assert!(g.entity(victim).is_none(), "victim survived");
    }

    #[test]
    fn house_completes_and_raises_pop_cap() {
        let mut g = Game::new(12);
        g.players[0].resources = [1000; 4];
        let tc = g.buildings_of(0, Kind::TownCenter)[0];
        let tc_pos = g.entity(tc).unwrap().pos;
        let tile = g.find_spot_near(Kind::House, tc_pos).unwrap();
        let cap_before = g.pop_cap(0);
        let fid = g.place_building(Kind::House, 0, tile).unwrap();
        let v = g.units_of(0, Kind::Villager)[0];
        g.issue_command(&[v], Command::Build(fid), 0);
        step(&mut g, 20.0);
        assert!(
            g.entity(fid)
                .map(|e| e.build_progress >= 1.0)
                .unwrap_or(false)
        );
        assert!(g.pop_cap(0) > cap_before);
    }

    #[test]
    fn multiple_villagers_speed_up_construction() {
        fn progress_with(n: usize) -> f32 {
            let mut g = Game::new(12);
            g.players[0].resources = [1000; 4];
            let tc = g.buildings_of(0, Kind::TownCenter)[0];
            let tc_pos = g.entity(tc).unwrap().pos;
            let tile = g.find_spot_near(Kind::House, tc_pos).unwrap();
            let fid = g.place_building(Kind::House, 0, tile).unwrap();
            let v = g.units_of(0, Kind::Villager);
            g.issue_command(&v[..n], Command::Build(fid), 0);
            step(&mut g, 4.0);
            g.entity(fid).unwrap().build_progress
        }
        let one = progress_with(1);
        let three = progress_with(3);
        assert!(three > one * 1.5, "one={one} three={three}");
    }

    #[test]
    fn villagers_repair_damaged_buildings_with_wood() {
        let mut g = Game::new(21);
        g.players[0].resources = [1000; 4];
        let tc = g.buildings_of(0, Kind::TownCenter)[0];
        let max_hp = g.entity(tc).unwrap().max_hp;
        g.entity_mut(tc).unwrap().hp = 600.0;
        let v = g.units_of(0, Kind::Villager)[0];
        let wood_before = g.players[0].resources[Res::Wood.idx()];
        g.issue_command(&[v], Command::Repair(tc), 0);
        step(&mut g, 6.0);
        let hp = g.entity(tc).unwrap().hp;
        assert!(hp > 600.0, "building was not repaired: {hp}");
        assert!(hp <= max_hp, "repair overhealed the building");
        assert!(
            g.players[0].resources[Res::Wood.idx()] < wood_before,
            "repair cost no wood"
        );
    }

    #[test]
    fn repair_stops_when_out_of_wood() {
        let mut g = Game::new(22);
        g.players[0].resources = [1000; 4];
        let house = {
            let tc = g.buildings_of(0, Kind::TownCenter)[0];
            let pos = g.entity(tc).unwrap().pos;
            let tile = g.find_spot_near(Kind::House, pos).unwrap();
            let id = g.place_building(Kind::House, 0, tile).unwrap();
            g.entity_mut(id).unwrap().build_progress = 1.0;
            g.entity_mut(id).unwrap().hp = 100.0;
            id
        };
        g.players[0].resources[Res::Wood.idx()] = 0;
        let v = g.units_of(0, Kind::Villager)[0];
        g.issue_command(&[v], Command::Repair(house), 0);
        step(&mut g, 10.0);
        let hp = g.entity(house).unwrap().hp;
        assert!(hp > 100.0, "no repair happened before the wood ran out");
        assert!(hp < 550.0, "repair continued without wood: {hp}");
        assert_eq!(g.players[0].resources[Res::Wood.idx()], 0);
    }

    #[test]
    fn pick_hits_a_tall_town_center_by_its_visible_roof() {
        let g = Game::new(23);
        let tc = g.buildings_of(0, Kind::TownCenter)[0];
        let tc_pos = g.entity(tc).unwrap().pos;
        let mut cam = Camera::new();
        cam.center = tc_pos;
        let base = cam.world_to_screen(tc_pos);
        // Click well above the ground tile, on the visible wall/roof body.
        let mouse = vec2(base.x, base.y - 55.0);
        assert_eq!(
            g.pick(tc_pos, &cam, mouse),
            Some(tc),
            "clicking the Town Center sprite should pick the building"
        );
        // The same building can still be hit by its ground footprint.
        assert_eq!(g.pick(tc_pos, &cam, base), Some(tc));
    }

    #[test]
    fn right_click_hits_the_drawn_top_of_a_resource() {
        let mut g = Game::new(23);
        let spot = g.bases[0] + vec2(4.0, 0.0);
        g.entities.clear();
        let mut cam = Camera::new();
        cam.center = spot;
        for (kind, up) in [(Kind::Tree, 38.0), (Kind::GoldMine, 21.0), (Kind::StoneMine, 21.0), (Kind::BerryBush, 18.0)] {
            let id = g.spawn_resource(kind, spot);
            for zoom in [0.6, 1.0, 2.0] {
                cam.zoom = zoom;
                let top = cam.world_to_screen(spot) - vec2(0.0, up * zoom);
                assert_eq!(g.pick_target(cam.screen_to_world(top), &cam, top), Some(id), "{kind:?}");
                let above = top - vec2(0.0, 12.0 * zoom);
                assert_eq!(g.pick_target(cam.screen_to_world(above), &cam, above), None, "{kind:?}");
            }
            g.entities.clear();
        }
    }

    #[test]
    fn units_showing_through_a_building_can_be_clicked() {
        let mut g = Game::new(23);
        let tc = g.buildings_of(0, Kind::TownCenter)[0];
        let tc_pos = g.entity(tc).unwrap().pos;
        g.entities.retain(|e| !e.kind.is_unit());
        let behind = tc_pos - vec2(2.2, 2.2);
        let mut cam = Camera::new();
        cam.center = tc_pos;
        for zoom in [0.6, 1.0, 2.0] {
            cam.zoom = zoom;
            let body = cam.world_to_screen(behind) - vec2(0.0, 16.0 * zoom);
            let world = cam.screen_to_world(body);
            // Nothing there yet: the click lands on the building.
            assert_eq!(g.pick(world, &cam, body), Some(tc));
            let own = g.spawn_unit(Kind::Villager, 0, behind);
            assert_eq!(g.pick(world, &cam, body), Some(own));
            // A repair order still reaches the building...
            assert_eq!(g.pick_target(world, &cam, body), Some(tc));
            // ...as does a click beside the figure.
            let beside = body + vec2(20.0 * zoom, 0.0);
            assert_eq!(g.pick(cam.screen_to_world(beside), &cam, beside), Some(tc));
            // Enemies hiding there can be attacked, wounded allies healed.
            g.entities.retain(|e| e.id != own);
            let foe = g.spawn_unit(Kind::Militia, 1, behind);
            assert_eq!(g.pick_target(world, &cam, body), Some(foe));
            g.entities.retain(|e| e.id != foe);
            let hurt = g.spawn_unit(Kind::Militia, 0, behind);
            g.entity_mut(hurt).unwrap().hp = 20.0;
            let preacher = g.spawn_unit(Kind::Preacher, 0, tc_pos + vec2(6.0, 0.0));
            g.selected = vec![preacher];
            assert_eq!(g.pick_target(world, &cam, body), Some(hurt));
            g.entities.retain(|e| !e.kind.is_unit());
            g.selected.clear();
        }
    }

    #[test]
    fn full_health_buildings_are_not_repairable() {
        let mut g = Game::new(23);
        g.players[0].resources = [1000; 4];
        let tc = g.buildings_of(0, Kind::TownCenter)[0];
        let v = g.units_of(0, Kind::Villager)[0];
        g.issue_command(&[v], Command::Repair(tc), 0);
        assert_eq!(g.entity(v).unwrap().task.kind, TaskKind::Idle);
    }

    #[test]
    fn villagers_repair_damaged_military_vehicles_with_resources() {
        let mut g = Game::new(24);
        g.players[0].resources = [1000; 4];
        let spot = g.nearest_walkable_tile(g.bases[0]).unwrap();
        let p = vec2(spot.0 as f32 + 0.5, spot.1 as f32 + 0.5);
        let ram = g.spawn_unit(Kind::BatteringRam, 0, p);
        g.entity_mut(ram).unwrap().hp = 100.0;
        let v = g.units_of(0, Kind::Villager)[0];
        let wood = g.players[0].resources[Res::Wood.idx()];
        let gold = g.players[0].resources[Res::Gold.idx()];
        g.issue_command(&[v], Command::Repair(ram), 0);
        step(&mut g, 8.0);
        let hp = g.entity(ram).unwrap().hp;
        assert!(hp > 100.0, "vehicle was not repaired: {hp}");
        assert!(hp <= g.entity(ram).unwrap().max_hp);
        assert!(
            g.players[0].resources[Res::Wood.idx()] < wood,
            "repair cost no wood"
        );
        assert!(
            g.players[0].resources[Res::Gold.idx()] < gold,
            "repair cost no gold"
        );
    }

    #[test]
    fn preacher_right_click_picks_the_wounded_unit_in_a_crowd() {
        let mut g = Game::new(22);
        g.entities.clear();
        let spot = g.nearest_walkable_tile(g.bases[0]).unwrap();
        let p = vec2(spot.0 as f32 + 0.5, spot.1 as f32 + 0.5);
        let mut cam = Camera::new();
        cam.center = p;
        let hurt = g.spawn_unit(Kind::Militia, 0, p);
        g.entity_mut(hurt).unwrap().hp = 20.0;
        g.spawn_unit(Kind::Militia, 0, p + vec2(0.1, -0.1));
        let preacher = g.spawn_unit(Kind::Preacher, 0, p + vec2(0.2, -0.2));
        g.entity_mut(preacher).unwrap().hp = 20.0;
        g.selected = vec![preacher];
        // On the figures, and just beside their feet.
        for off in [vec2(6.0, -16.0), vec2(14.0, 2.0)] {
            let mouse = cam.world_to_screen(p) + off;
            let world = cam.screen_to_world(mouse);
            assert_eq!(g.pick_target(world, &cam, mouse), Some(hurt), "click at {off}");
        }
    }

    #[test]
    fn preacher_heals_wounded_people() {
        let mut g = Game::new(22);
        let spot = g.nearest_walkable_tile(g.bases[0]).unwrap();
        let p = vec2(spot.0 as f32 + 0.5, spot.1 as f32 + 0.5);
        let preacher = g.spawn_unit(Kind::Preacher, 0, p);
        let villager = g.spawn_unit(Kind::Villager, 0, p + vec2(0.8, 0.0));
        g.entity_mut(villager).unwrap().hp = 10.0;
        g.rebuild_blocked();
        g.issue_command(&[preacher], Command::Heal(villager), 0);
        step(&mut g, 2.0);
        assert!(
            g.entity(villager).unwrap().hp > 10.0,
            "preacher never healed the wounded villager"
        );
    }

    #[test]
    fn map_variants_have_seas_and_fish() {
        for (i, kind) in MapKind::ALL.iter().enumerate() {
            let g = Game::new_with_map(7 + i as u64, *kind);
            let water = g
                .map
                .terrain
                .iter()
                .filter(|t| **t == Terrain::Water)
                .count();
            assert!(water > 20, "{:?} has barely any water", kind);
            let fish = g
                .entities
                .iter()
                .filter(|e| e.kind.is_fish() && !e.dead)
                .count();
            assert!(fish > 0, "{:?} has no fish", kind);
        }
        // The archipelago and great sea should be richer in fish than the lakes.
        let lakes = Game::new_with_map(3, MapKind::Lakes);
        let arch = Game::new_with_map(3, MapKind::Archipelago);
        let count = |g: &Game| g.entities.iter().filter(|e| e.kind.is_fish()).count();
        assert!(count(&arch) > count(&lakes));
    }

    fn water_components(g: &Game) -> usize {
        let mut seen = vec![false; (MAP_W * MAP_H) as usize];
        let mut components = 0;
        for y in 0..MAP_H {
            for x in 0..MAP_W {
                let i = (y * MAP_W + x) as usize;
                if seen[i] || g.map.get(x, y) != Terrain::Water {
                    continue;
                }
                components += 1;
                seen[i] = true;
                let mut queue = vec![(x, y)];
                while let Some((cx, cy)) = queue.pop() {
                    for (dx, dy) in [
                        (1, 0),
                        (-1, 0),
                        (0, 1),
                        (0, -1),
                        (1, 1),
                        (1, -1),
                        (-1, 1),
                        (-1, -1),
                    ] {
                        let (nx, ny) = (cx + dx, cy + dy);
                        if !g.map.in_bounds(nx, ny) {
                            continue;
                        }
                        let j = (ny * MAP_W + nx) as usize;
                        if !seen[j] && g.map.get(nx, ny) == Terrain::Water {
                            seen[j] = true;
                            queue.push((nx, ny));
                        }
                    }
                }
            }
        }
        components
    }

    fn assert_ship_route_between_bases(g: &Game, label: &str) {
        let water_grid: Vec<bool> = g
            .map
            .terrain
            .iter()
            .map(|t| *t != Terrain::Water)
            .collect();
        let mut near = Vec::new();
        for base in &g.bases {
            let mut best: Option<((i32, i32), f32)> = None;
            for y in 0..MAP_H {
                for x in 0..MAP_W {
                    if g.map.get(x, y) != Terrain::Water {
                        continue;
                    }
                    let d = vec2(x as f32 + 0.5, y as f32 + 0.5).distance(*base);
                    if best.map_or(true, |(_, bd)| d < bd) {
                        best = Some(((x, y), d));
                    }
                }
            }
            let (tile, dist) = best.unwrap_or_else(|| panic!("{label}: no water at all"));
            assert!(
                dist <= 10.5,
                "{label}: nearest water is {dist:.1} tiles from base {base:?}"
            );
            near.push(tile);
        }
        for pair in near.windows(2) {
            assert!(
                g.map.find_path(&water_grid, pair[0], pair[1]).is_some(),
                "{label}: no navigable ship route between the bases"
            );
        }
    }

    #[test]
    fn long_rivers_link_every_region_for_warships() {
        for (i, kind) in MapKind::ALL.iter().enumerate() {
            for seed in [3u64, 17, 404] {
                let g = Game::new_with_map(seed + i as u64, *kind);
                assert_ship_route_between_bases(&g, &format!("{kind:?} seed {seed}"));
            }
            // The River map's long network carries far more water than the
            // old single central strip.
            let g = Game::new_with_map(404, *kind);
            let water = g
                .map
                .terrain
                .iter()
                .filter(|t| **t == Terrain::Water)
                .count();
            assert!(water > 600, "{kind:?} has only {water} water tiles");
            if *kind == MapKind::River {
                assert!(water > 900, "Riverlands river was not lengthened ({water})");
            }
        }
        // Every campaign level, including the advanced maps, lets ships sail
        // from one base's region to the enemy's.
        for i in 0..LEVELS.len() {
            let g = Game::new_level(i);
            assert_ship_route_between_bases(&g, &format!("campaign level {}", i + 1));
        }
    }

    #[test]
    fn river_map_keeps_one_connected_sea_with_a_ford() {
        for seed in [404, 7, 99] {
            let g = Game::new_with_map(seed, MapKind::River);
            assert_eq!(
                water_components(&g),
                1,
                "seed {seed}: river split into disconnected seas"
            );
        }
        // Campaign 4 uses the river map with extra starting buildings.
        let g = Game::new_level(3);
        assert_eq!(water_components(&g), 1, "campaign 4 split the river");
        let ford = g.ford.iter().enumerate().find(|(_, f)| **f).map(|(i, _)| i);
        let ford = ford.expect("river crossing has no ford");
        assert_eq!(
            g.map.terrain[ford],
            Terrain::Water,
            "ford should stay water"
        );
        assert!(!g.blocked[ford], "ford should be walkable");
    }

    #[test]
    fn fishing_boat_gathers_fish_and_deposits() {
        let mut g = Game::new(5);
        g.players[0].resources = [0; 4];
        // Carve a sea next to the player's base.
        let c = sea_near_base(&g, 10.0, -10.0);
        let (x0, y0) = (c.x as i32, c.y as i32);
        for y in y0..y0 + 7 {
            for x in x0..x0 + 7 {
                g.map.set(x, y, Terrain::Water);
            }
        }
        g.entities.retain(|e| {
            let p = e.pos;
            !(p.x >= x0 as f32
                && p.x < (x0 + 7) as f32
                && p.y >= y0 as f32
                && p.y < (y0 + 7) as f32)
        });
        g.rebuild_blocked();
        let fish = g.spawn_resource(Kind::Fish, vec2(x0 as f32 + 4.5, y0 as f32 + 4.5));
        // Dock straddling the west shore.
        let dock = g.spawn_building(Kind::Dock, 0, (x0 - 2, y0 + 2), true);
        g.rebuild_blocked();
        let boat = g.spawn_unit(Kind::FishingBoat, 0, vec2(x0 as f32 + 1.5, y0 as f32 + 3.5));
        g.issue_command(&[boat], Command::Gather(fish), 0);
        step(&mut g, 20.0);
        assert!(
            g.players[0].resources[0] > 0,
            "fishing boat never delivered food"
        );
        assert!(g.entity(dock).is_some());
    }

    #[test]
    fn villagers_net_fish_near_the_shore() {
        let mut g = Game::new(5);
        // Carve a pond next to the player's base.
        let c = sea_near_base(&g, 10.0, -10.0);
        let (x0, y0) = (c.x as i32, c.y as i32);
        for y in y0..y0 + 5 {
            for x in x0..x0 + 5 {
                g.map.set(x, y, Terrain::Water);
            }
        }
        g.entities.retain(|e| {
            let p = e.pos;
            !(p.x >= x0 as f32
                && p.x < (x0 + 5) as f32
                && p.y >= y0 as f32
                && p.y < (y0 + 5) as f32)
        });
        g.rebuild_blocked();
        // A shoal in the tile that touches the west shore.
        let fish = g.spawn_resource(Kind::Fish, vec2(x0 as f32 + 0.5, y0 as f32 + 2.5));
        assert!(g.fish_near_shore(fish), "shore shoal should be nettable");
        let v = g.spawn_unit(Kind::Villager, 0, vec2(x0 as f32 - 2.5, y0 as f32 + 2.5));
        g.issue_command(&[v], Command::Gather(fish), 0);
        // Walk to the shore (~0.5s) plus one 0.8s gather tick.
        step(&mut g, 2.0);
        let villager = g.entity(v).unwrap();
        assert_eq!(
            villager.carry_res,
            Some(Res::Food),
            "villager never worked the shore shoal"
        );
        assert!(villager.carry > 0, "villager caught no fish");
    }

    #[test]
    fn deep_water_fish_cannot_be_netted() {
        let mut g = Game::new(5);
        let c = sea_near_base(&g, 10.0, -10.0);
        let (x0, y0) = (c.x as i32, c.y as i32);
        for y in y0..y0 + 7 {
            for x in x0..x0 + 7 {
                g.map.set(x, y, Terrain::Water);
            }
        }
        g.entities.retain(|e| {
            let p = e.pos;
            !(p.x >= x0 as f32
                && p.x < (x0 + 7) as f32
                && p.y >= y0 as f32
                && p.y < (y0 + 7) as f32)
        });
        g.rebuild_blocked();
        let fish = g.spawn_resource(Kind::Fish, vec2(x0 as f32 + 3.5, y0 as f32 + 3.5));
        assert!(
            !g.fish_near_shore(fish),
            "deep shoal should be out of reach"
        );
        let v = g.spawn_unit(Kind::Villager, 0, vec2(x0 as f32 - 2.5, y0 as f32 + 3.5));
        g.issue_command(&[v], Command::Gather(fish), 0);
        assert_eq!(g.entity(v).unwrap().task.kind, TaskKind::Idle);
    }

    #[test]
    fn ships_stay_on_water() {
        let mut g = Game::new(8);
        let c = sea_near_base(&g, 10.0, -10.0);
        let (x0, y0) = (c.x as i32, c.y as i32);
        for y in y0..y0 + 6 {
            for x in x0..x0 + 6 {
                g.map.set(x, y, Terrain::Water);
            }
        }
        g.entities.retain(|e| {
            let p = e.pos;
            !(p.x >= x0 as f32
                && p.x < (x0 + 6) as f32
                && p.y >= y0 as f32
                && p.y < (y0 + 6) as f32)
        });
        g.rebuild_blocked();
        let boat = g.spawn_unit(Kind::WarShip, 0, vec2(x0 as f32 + 2.5, y0 as f32 + 2.5));
        // Try to sail to dry land.
        g.issue_command(
            &[boat],
            Command::Move(vec2(x0 as f32 + 20.0, y0 as f32 + 3.0)),
            0,
        );
        step(&mut g, 10.0);
        let p = g.entity(boat).unwrap().pos;
        assert_eq!(
            g.map.get(p.floor().x as i32, p.floor().y as i32),
            Terrain::Water,
            "ship left the water at {p:?}"
        );
    }

    #[test]
    fn warship_shoots_enemies() {
        let mut g = Game::new(17);
        let spot = g.nearest_walkable_tile(g.bases[0]).unwrap();
        let p = vec2(spot.0 as f32 + 0.5, spot.1 as f32 + 0.5);
        let ship = g.spawn_unit(Kind::WarShip, 0, p);
        let victim = g.spawn_unit(Kind::Villager, 1, p + vec2(3.0, 0.0));
        g.issue_command(&[ship], Command::Attack(victim), 0);
        step(&mut g, 20.0);
        assert!(
            g.entity(victim).is_none(),
            "warship failed to sink the villager"
        );
    }

    #[test]
    fn galleon_is_much_larger_and_stronger_than_the_galley() {
        let galley = stats(Kind::WarShip);
        let galleon = stats(Kind::Galleon);
        assert!(galleon.hp > galley.hp * 2.0, "galleon should be far tougher");
        assert!(galleon.attack > galley.attack * 2.0, "galleon should hit harder");
        assert!(galleon.radius > galley.radius, "galleon should be a bigger ship");
        assert!(galleon.range > galley.range);
        assert!(Kind::Galleon.is_naval() && Kind::Galleon.is_military());
        assert!(Kind::Galleon.is_unit());
    }

    fn carve_sea(g: &mut Game, x0: i32, y0: i32, w: i32, h: i32) {
        for y in y0..y0 + h {
            for x in x0..x0 + w {
                g.map.set(x, y, Terrain::Water);
            }
        }
        g.entities.retain(|e| {
            let p = e.pos;
            !(p.x >= x0 as f32
                && p.x < (x0 + w) as f32
                && p.y >= y0 as f32
                && p.y < (y0 + h) as f32)
        });
        g.rebuild_blocked();
    }

    #[test]
    fn transport_carries_soldiers_and_unloads_them() {
        let mut g = Game::new(31);
        let c = sea_near_base(&g, 10.0, -10.0);
        let (x0, y0) = (c.x as i32, c.y as i32);
        carve_sea(&mut g, x0, y0, 8, 8);
        let ship = g.spawn_unit(Kind::TransportShip, 0, vec2(x0 as f32 + 2.5, y0 as f32 + 3.5));
        let soldier = g.spawn_unit(Kind::Militia, 0, vec2(x0 as f32 - 2.5, y0 as f32 + 3.5));

        g.issue_command(&[soldier], Command::Board(ship), 0);
        step(&mut g, 8.0);
        assert_eq!(
            g.entity(soldier).unwrap().aboard,
            Some(ship),
            "soldier never boarded the transport"
        );
        assert_eq!(g.entity(ship).unwrap().passengers, vec![soldier]);

        // Order the loaded transport ashore; it drops the soldier on land.
        let shore = vec2(x0 as f32 - 2.5, y0 as f32 + 3.5);
        g.issue_command(&[ship], Command::Unload(shore), 0);
        step(&mut g, 8.0);
        let s = g.entity(soldier).unwrap();
        assert_eq!(s.aboard, None, "soldier was never unloaded");
        assert!(g.is_land_point(s.pos), "unloaded onto water at {:?}", s.pos);
        assert!(g.entity(ship).unwrap().passengers.is_empty());
    }

    #[test]
    fn transport_refuses_over_capacity() {
        let mut g = Game::new(32);
        let c = sea_near_base(&g, 10.0, -10.0);
        let (x0, y0) = (c.x as i32, c.y as i32);
        carve_sea(&mut g, x0, y0, 8, 8);
        let ship = g.spawn_unit(Kind::TransportShip, 0, vec2(x0 as f32 + 2.5, y0 as f32 + 3.5));
        let cap = stats(Kind::TransportShip).capacity as usize;
        for _ in 0..cap {
            let p = g.nearest_walkable_tile(vec2(x0 as f32 - 2.0, y0 as f32 + 3.5)).unwrap();
            let u = g.spawn_unit(Kind::Militia, 0, vec2(p.0 as f32 + 0.5, p.1 as f32 + 0.5));
            g.entity_mut(ship).unwrap().passengers.push(u);
            g.entity_mut(u).unwrap().aboard = Some(ship);
        }
        let extra = g.spawn_unit(Kind::Militia, 0, vec2(x0 as f32 - 2.5, y0 as f32 + 3.5));
        g.issue_command(&[extra], Command::Board(ship), 0);
        step(&mut g, 6.0);
        assert_eq!(g.entity(extra).unwrap().aboard, None);
        assert_eq!(g.entity(ship).unwrap().passengers.len(), cap);
    }

    #[test]
    fn dock_trains_ships() {
        let mut g = Game::new(6);
        g.players[0].resources = [1000; 4];
        // A little sea next to the player's base.
        let c = sea_near_base(&g, 10.0, -10.0);
        let (x0, y0) = (c.x as i32, c.y as i32);
        for y in y0..y0 + 6 {
            for x in x0..x0 + 6 {
                g.map.set(x, y, Terrain::Water);
            }
        }
        g.entities.retain(|e| {
            let p = e.pos;
            !(p.x >= x0 as f32
                && p.x < (x0 + 6) as f32
                && p.y >= y0 as f32
                && p.y < (y0 + 6) as f32)
        });
        g.rebuild_blocked();
        let dock = g.spawn_building(Kind::Dock, 0, (x0 - 2, y0 + 1), true);
        g.rebuild_blocked();
        assert!(g.train(dock, Kind::FishingBoat));
        assert!(g.train(dock, Kind::WarShip));
        assert!(!g.train(dock, Kind::Villager));
        step(&mut g, 40.0);
        let boats = g.units_of(0, Kind::FishingBoat);
        let ships = g.units_of(0, Kind::WarShip);
        assert_eq!(boats.len(), 1);
        assert_eq!(ships.len(), 1);
        for id in boats.iter().chain(ships.iter()) {
            let p = g.entity(*id).unwrap().pos;
            assert_eq!(
                g.map.get(p.floor().x as i32, p.floor().y as i32),
                Terrain::Water,
                "ship spawned on land"
            );
        }
    }

    #[test]
    fn ai_makes_an_army() {
        let mut g = Game::new(21);
        step(&mut g, 150.0);
        let army = g
            .entities
            .iter()
            .filter(|e| e.owner == Some(1) && e.kind.is_military())
            .count();
        assert!(army > 0, "AI never trained military");
    }

    #[test]
    fn ai_builds_the_full_military_production_line() {
        let mut g = Game::new(21);
        g.players[1].resources = [5000; 4];
        g.players[1].age = Age::Feudal;
        let base = g.bases[1];
        for _ in 0..5 {
            let t = g.nearest_walkable_tile(base).unwrap();
            g.spawn_unit(Kind::Villager, 1, vec2(t.0 as f32 + 0.5, t.1 as f32 + 0.5));
        }
        step(&mut g, 120.0);
        for kind in [
            Kind::Barracks,
            Kind::ArcheryRange,
            Kind::Stable,
            Kind::SiegeWorkshop,
        ] {
            assert!(
                !g.buildings_of(1, kind).is_empty(),
                "AI built no {kind:?}"
            );
        }
    }

    #[test]
    fn advancing_age_upgrades_new_units() {
        let mut g = Game::new(13);
        g.players[0].resources = [2000; 4];
        let tc = g.buildings_of(0, Kind::TownCenter)[0];
        assert!(g.advance_age(tc));
        step(&mut g, 26.0);
        assert_eq!(g.players[0].age, Age::Feudal);
        let spot = g.nearest_walkable_tile(g.bases[0]).unwrap();
        let v = g.spawn_unit(
            Kind::Villager,
            0,
            vec2(spot.0 as f32 + 0.5, spot.1 as f32 + 0.5),
        );
        assert!(g.entity(v).unwrap().max_hp > stats(Kind::Villager).hp);
    }

    #[test]
    fn fog_starts_around_town_center() {
        let g = Game::new(4);
        let tc = g.buildings_of(0, Kind::TownCenter)[0];
        let p = g.entity(tc).unwrap().pos;
        assert!(g.visible_at_pos(p));
        assert!(!g.visible_at_pos(g.bases[1]), "enemy base should be fogged");
    }

    #[test]
    fn cannot_place_on_town_center() {
        let g = Game::new(6);
        let tc = g.buildings_of(0, Kind::TownCenter)[0];
        let min = g.entity(tc).unwrap().footprint_min();
        assert!(!g.can_place(Kind::House, (min.x as i32, min.y as i32)));
    }

    #[test]
    fn archer_projectiles_kill_enemy() {
        let mut g = Game::new(17);
        let spot = g.nearest_walkable_tile(g.bases[0]).unwrap();
        let p = vec2(spot.0 as f32 + 0.5, spot.1 as f32 + 0.5);
        let attacker = g.spawn_unit(Kind::Archer, 0, p);
        let victim = g.spawn_unit(Kind::Villager, 1, p + vec2(3.0, 0.0));
        g.issue_command(&[attacker], Command::Attack(victim), 0);
        step(&mut g, 25.0);
        assert!(g.entity(victim).is_none(), "archer failed to kill villager");
    }

    #[test]
    fn barracks_trains_infantry() {
        let mut g = Game::new(6);
        g.players[0].resources = [2000; 4];
        let tc = g.buildings_of(0, Kind::TownCenter)[0];
        let tc_pos = g.entity(tc).unwrap().pos;
        let tile = g.find_spot_near(Kind::Barracks, tc_pos).unwrap();
        let b = g.spawn_building(Kind::Barracks, 0, tile, true);
        g.rebuild_blocked();
        assert!(g.train(b, Kind::Militia));
        assert!(g.train(b, Kind::Spearman));
        assert!(!g.train(b, Kind::Archer), "barracks should not train archers");
        assert!(!g.train(b, Kind::Knight), "barracks should not train cavalry");
        step(&mut g, 40.0);
        assert_eq!(g.units_of(0, Kind::Militia).len(), 1);
        assert_eq!(g.units_of(0, Kind::Spearman).len(), 1);
    }

    #[test]
    fn military_buildings_train_their_own_units() {
        let mut g = Game::new(7);
        g.players[0].resources = [5000; 4];
        let tc = g.buildings_of(0, Kind::TownCenter)[0];
        let tc_pos = g.entity(tc).unwrap().pos;
        let mut spawn = |kind: Kind| {
            let tile = g.find_spot_near(kind, tc_pos).unwrap();
            let id = g.spawn_building(kind, 0, tile, true);
            g.rebuild_blocked();
            id
        };
        for _ in 0..4 {
            spawn(Kind::House);
        }
        let range = spawn(Kind::ArcheryRange);
        let stable = spawn(Kind::Stable);
        let siege = spawn(Kind::SiegeWorkshop);
        assert!(g.train(range, Kind::Archer));
        assert!(g.train(range, Kind::HorseArcher));
        assert!(!g.train(range, Kind::Militia));
        assert!(g.train(stable, Kind::Knight));
        assert!(g.train(stable, Kind::Chariot));
        assert!(!g.train(stable, Kind::Archer));
        assert!(g.train(siege, Kind::BatteringRam));
        assert!(g.train(siege, Kind::Catapult));
        assert!(!g.train(siege, Kind::Knight));
        step(&mut g, 80.0);
        assert_eq!(g.units_of(0, Kind::Archer).len(), 1);
        assert_eq!(g.units_of(0, Kind::HorseArcher).len(), 1);
        assert_eq!(g.units_of(0, Kind::Knight).len(), 1);
        assert_eq!(g.units_of(0, Kind::Chariot).len(), 1);
        assert_eq!(g.units_of(0, Kind::BatteringRam).len(), 1);
        assert_eq!(g.units_of(0, Kind::Catapult).len(), 1);
    }

    #[test]
    fn spearmen_counter_cavalry() {
        let mut g = Game::new(8);
        let spot = g.nearest_walkable_tile(g.bases[0]).unwrap();
        let p = vec2(spot.0 as f32 + 0.5, spot.1 as f32 + 0.5);
        let spearman = g.spawn_unit(Kind::Spearman, 0, p);
        let knight = g.spawn_unit(Kind::Knight, 1, p + vec2(1.0, 0.0));
        let full_hp = g.entity(knight).unwrap().hp;
        g.issue_command(&[spearman], Command::Attack(knight), 0);
        step(&mut g, 1.5);
        let hp = g.entity(knight).unwrap().hp;
        // A normal hit would be 7 - 2 armor = 5; the counter doubles the
        // attack to 14, so 12 damage lands.
        assert!(
            hp <= full_hp - 10.0,
            "spearman did not counter cavalry (hp {hp} of {full_hp})"
        );
    }

    #[test]
    fn villagers_gather_food_from_farms() {
        let mut g = Game::new(6);
        g.players[0].resources = [1000; 4];
        let tc = g.buildings_of(0, Kind::TownCenter)[0];
        let tc_pos = g.entity(tc).unwrap().pos;
        let tile = g.find_spot_near(Kind::Farm, tc_pos).unwrap();
        let farm = g.spawn_building(Kind::Farm, 0, tile, true);
        g.rebuild_blocked();
        let v = g.units_of(0, Kind::Villager)[0];
        let before = g.players[0].resources[Res::Food.idx()];
        let amount_before = g.entity(farm).unwrap().amount;
        g.issue_command(&[v], Command::Gather(farm), 0);
        step(&mut g, 40.0);
        assert!(
            g.players[0].resources[Res::Food.idx()] > before,
            "no food was delivered from the farm"
        );
        let farm = g.entity(farm).expect("farm was consumed");
        assert!(farm.amount < amount_before, "farm was not worked");
        assert!(farm.amount > 0, "farm ran dry too quickly");
    }

    #[test]
    fn farm_builder_starts_farming_when_done() {
        let mut g = Game::new(12);
        g.players[0].resources = [1000; 4];
        let tc = g.buildings_of(0, Kind::TownCenter)[0];
        let tc_pos = g.entity(tc).unwrap().pos;
        let tile = g.find_spot_near(Kind::Farm, tc_pos).unwrap();
        let farm = g.place_building(Kind::Farm, 0, tile).unwrap();
        let v = g.units_of(0, Kind::Villager)[0];
        g.issue_command(&[v], Command::Build(farm), 0);
        let mut t = 0.0;
        while t < 40.0 {
            g.update(1.0 / 30.0);
            t += 1.0 / 30.0;
            if g.entity(farm)
                .map(|e| e.build_progress >= 1.0)
                .unwrap_or(false)
            {
                break;
            }
        }
        assert!(
            g.entity(farm)
                .map(|e| e.build_progress >= 1.0)
                .unwrap_or(false),
            "farm never finished"
        );
        let task = g.entity(v).unwrap().task;
        assert_eq!(task.kind, TaskKind::Gather, "builder did not start farming");
        assert_eq!(task.target, Some(farm));
        // Keep simulating: the new farmer must harvest and bank the food.
        let before = g.players[0].resources[Res::Food.idx()];
        let mut t = 0.0;
        while t < 60.0 {
            g.update(1.0 / 30.0);
            t += 1.0 / 30.0;
            if g.players[0].resources[Res::Food.idx()] > before {
                break;
            }
        }
        assert!(
            g.players[0].resources[Res::Food.idx()] > before,
            "builder did not harvest and deliver food from the completed farm"
        );
    }

    #[test]
    fn farm_builder_harvests_instead_of_taking_a_nearby_foundation() {
        let mut g = Game::new(13);
        g.players[0].resources = [1000; 4];
        let tc = g.buildings_of(0, Kind::TownCenter)[0];
        let tc_pos = g.entity(tc).unwrap().pos;
        let farm_tile = g.find_spot_near(Kind::Farm, tc_pos).unwrap();
        let farm = g.place_building(Kind::Farm, 0, farm_tile).unwrap();
        let house_tile = g.find_spot_near(Kind::House, tc_pos).unwrap();
        let house = g.place_building(Kind::House, 0, house_tile).unwrap();
        assert_ne!(farm, house);
        let v = g.units_of(0, Kind::Villager)[0];
        g.issue_command(&[v], Command::Build(farm), 0);
        step(&mut g, 30.0);
        let task = g.entity(v).unwrap().task;
        assert_eq!(task.kind, TaskKind::Gather, "builder left the finished farm");
        assert_eq!(task.target, Some(farm));
        assert!(
            g.entity(house).map(|e| e.is_foundation()).unwrap_or(false),
            "the unrelated house should remain unbuilt"
        );
    }

    #[test]
    fn builder_continues_to_queued_buildings() {
        let mut g = Game::new(13);
        g.players[0].resources = [1000; 4];
        let tc = g.buildings_of(0, Kind::TownCenter)[0];
        let tc_pos = g.entity(tc).unwrap().pos;
        let tile1 = g.find_spot_near(Kind::House, tc_pos).unwrap();
        let h1 = g.place_building(Kind::House, 0, tile1).unwrap();
        let tile2 = g.find_spot_near(Kind::House, tc_pos).unwrap();
        let h2 = g.place_building(Kind::House, 0, tile2).unwrap();
        assert_ne!(h1, h2);
        let v = g.units_of(0, Kind::Villager)[0];
        g.issue_command(&[v], Command::Build(h1), 0);
        g.issue_command(&[v], Command::Build(h2), 0);
        step(&mut g, 60.0);
        assert!(g.entity(h1).map(|e| e.is_complete_building()).unwrap_or(false), "first house never finished");
        assert!(g.entity(h2).map(|e| e.is_complete_building()).unwrap_or(false), "second queued house never finished");
        assert!(g.entity(v).unwrap().build_queue.is_empty());
    }

    #[test]
    fn walls_enclose_and_gates_let_units_through() {
        let mut g = Game::new(14);
        let c = g.bases[0];
        let (cx, cy) = (c.x as i32, c.y as i32);
        // Flatten and clear a 11x11 patch so only the walls block.
        for y in cy - 5..=cy + 5 {
            for x in cx - 5..=cx + 5 {
                g.map.set(x, y, Terrain::Grass);
            }
        }
        g.entities.retain(|e| {
            let p = e.pos;
            !(p.x >= (cx - 6) as f32
                && p.x < (cx + 6) as f32
                && p.y >= (cy - 6) as f32
                && p.y < (cy + 6) as f32)
        });
        g.rebuild_blocked();

        // Ring of walls at radius 3.
        let mut ring = Vec::new();
        for (x, y) in wall_tiles_between(
            vec2((cx - 3) as f32 + 0.5, (cy - 3) as f32 + 0.5),
            vec2((cx + 3) as f32 + 0.5, (cy + 3) as f32 + 0.5),
        ) {
            ring.push(g.spawn_building(Kind::Wall, 0, (x, y), true));
        }
        g.rebuild_blocked();
        let inside = (cx, cy);
        let outside = (cx + 5, cy + 5);
        assert!(
            g.map.find_path(&g.blocked, inside, outside).is_none(),
            "walls failed to enclose the area"
        );

        // Replace one segment with a gate: the doorway is passable.
        let gate_tile = ring
            .iter()
            .filter_map(|id| {
                g.entity(*id)
                    .map(|e| (e.id, (e.pos.x.floor() as i32, e.pos.y.floor() as i32)))
            })
            .find(|(_, t)| t.0 == cx + 3 && t.1 == cy)
            .map(|(id, _)| id)
            .unwrap();
        g.entities.retain(|e| e.id != gate_tile);
        g.spawn_building(Kind::Gate, 0, (cx + 3, cy), true);
        g.rebuild_blocked();
        assert!(
            g.map.find_path(&g.blocked, inside, outside).is_some(),
            "gate did not let a path through"
        );

        // Lock it while a soldier is on the way through: nobody gets out.
        let gate = g.buildings_of(0, Kind::Gate)[0];
        let centre = |t: (i32, i32)| vec2(t.0 as f32 + 0.5, t.1 as f32 + 0.5);
        let man = g.spawn_unit(Kind::Militia, 0, centre(inside));
        g.issue_command(&[man], Command::Move(centre(outside)), 0);
        g.apply_order(1, Order::Lock { gates: vec![gate], locked: true });
        assert!(!g.entity(gate).unwrap().locked, "an enemy locked the gate");
        g.apply_order(0, Order::Lock { gates: vec![gate], locked: true });
        assert!(g.map.find_path(&g.blocked, inside, outside).is_none());
        g.spawn_building_at_center(Kind::TownCenter, 0, g.bases[1] + vec2(0.0, 12.0), true);
        step(&mut g, 10.0);
        let p = g.entity(man).unwrap().pos;
        assert!(p.distance(centre(inside)) < 4.0, "walked through a locked gate to {p}");
        g.apply_order(0, Order::Lock { gates: vec![gate], locked: false });
        g.issue_command(&[man], Command::Move(centre(outside)), 0);
        step(&mut g, 10.0);
        assert!(g.entity(man).unwrap().pos.distance(centre(outside)) < 1.0);
    }

    #[test]
    fn farmers_keep_the_farm_they_were_given() {
        let mut g = Game::new(6);
        let base = g.bases[0];
        let near = g.find_spot_near(Kind::Farm, base).unwrap();
        g.spawn_building(Kind::Farm, 0, near, true);
        g.rebuild_blocked();
        let far = g.find_spot_near(Kind::Farm, base + vec2(6.0, 6.0)).unwrap();
        let far = g.spawn_building(Kind::Farm, 0, far, true);
        g.rebuild_blocked();
        let v = g.units_of(0, Kind::Villager)[0];
        // Even with a full load of wood on their back.
        g.entity_mut(v).unwrap().carry = 50;
        g.entity_mut(v).unwrap().carry_res = Some(Res::Wood);
        g.issue_command(&[v], Command::Gather(far), 0);
        let food = g.players[0].resources[Res::Food.idx()];
        for _ in 0..90 {
            step(&mut g, 1.0);
            assert_eq!(g.entity(v).unwrap().task.target, Some(far), "left the assigned farm");
        }
        assert!(g.players[0].resources[Res::Food.idx()] > food);
    }

    #[test]
    fn deleting_refunds_only_what_was_not_built() {
        let mut g = Game::new(12);
        g.players[0].resources = [1000; 4];
        let base = g.bases[0];
        let tile = g.find_spot_near(Kind::Barracks, base).unwrap();
        let b = g.place_building(Kind::Barracks, 0, tile).unwrap();
        g.apply_order(1, Order::Delete(vec![b]));
        assert!(g.entity(b).is_some(), "an enemy deleted it");
        // The same id twice must not pay twice.
        g.apply_order(0, Order::Delete(vec![b, b]));
        assert!(g.entity(b).is_none());
        assert_eq!(g.players[0].resources, [1000; 4], "cancelling was not refunded");
        g.update(1.0 / 30.0);
        assert!(g.can_place(Kind::Barracks, tile), "the ground was not cleared");

        let b = g.spawn_building(Kind::Barracks, 0, tile, true);
        assert!(g.train(b, Kind::Militia));
        let ship = g.spawn_unit(Kind::TransportShip, 0, base);
        let man = g.units_of(0, Kind::Villager)[0];
        g.apply_order(0, Order::Delete(vec![b, ship, man]));
        assert!([b, ship, man].iter().all(|id| g.entity(*id).is_none()));
        assert_eq!(g.players[0].resources, [1000; 4], "only the queued Militia is refunded");

        let tc = g.buildings_of(0, Kind::TownCenter)[0];
        g.apply_order(0, Order::Delete(vec![tc]));
        assert!(g.entity(tc).is_some(), "the last Town Center must stay");
    }

    #[test]
    fn builders_move_on_when_a_foundation_is_cancelled() {
        let mut g = Game::new(13);
        g.players[0].resources = [1000; 4];
        let base = g.bases[0];
        let mut houses = Vec::new();
        for _ in 0..2 {
            let tile = g.find_spot_near(Kind::House, base).unwrap();
            houses.push(g.place_building(Kind::House, 0, tile).unwrap());
        }
        let v = g.units_of(0, Kind::Villager)[0];
        g.issue_command(&[v], Command::Build(houses[0]), 0);
        g.issue_command(&[v], Command::Build(houses[1]), 0);
        g.apply_order(0, Order::Delete(vec![houses[0]]));
        step(&mut g, 40.0);
        assert!(g.entity(houses[1]).unwrap().is_complete_building());
    }

    #[test]
    fn wall_builder_chains_to_next_segment() {
        let mut g = Game::new(12);
        g.players[0].resources = [1000; 4];
        let v = g.units_of(0, Kind::Villager)[0];
        let vpos = g.entity(v).unwrap().pos;
        let (x0, y0) = (vpos.x as i32, vpos.y as i32);
        let mut pair = None;
        'search: for y in y0 - 6..=y0 + 6 {
            for x in x0 - 6..=x0 + 6 {
                if g.can_place(Kind::Wall, (x, y)) && g.can_place(Kind::Wall, (x + 1, y)) {
                    pair = Some(((x, y), (x + 1, y)));
                    break 'search;
                }
            }
        }
        let (t1, t2) = pair.expect("no clear wall pair");
        let w1 = g.place_building(Kind::Wall, 0, t1).unwrap();
        let w2 = g.place_building(Kind::Wall, 0, t2).unwrap();
        g.issue_command(&[v], Command::Build(w1), 0);
        let mut t = 0.0;
        while t < 30.0 {
            g.update(1.0 / 30.0);
            t += 1.0 / 30.0;
            if g.entity(w1)
                .map(|e| e.build_progress >= 1.0)
                .unwrap_or(false)
            {
                break;
            }
        }
        assert!(
            g.entity(w1)
                .map(|e| e.build_progress >= 1.0)
                .unwrap_or(false),
            "first wall never finished"
        );
        assert_eq!(
            g.entity(v).and_then(|e| e.task.target),
            Some(w2),
            "builder did not chain to the next wall segment"
        );
    }

    #[test]
    fn long_simulation_stays_stable() {
        let mut g = Game::new(31);
        step(&mut g, 300.0);
        assert!(g.entities.len() < 3000);
        for e in &g.entities {
            assert!(e.pos.x.is_finite() && e.pos.y.is_finite());
            assert!(e.pos.x >= -1.0 && e.pos.x <= MAP_W as f32 + 1.0);
            assert!(e.pos.y >= -1.0 && e.pos.y <= MAP_H as f32 + 1.0);
        }
        let ai_vills = g.units_of(1, Kind::Villager).len();
        assert!(ai_vills >= 3, "AI lost its whole economy");
        let ai_army = g
            .entities
            .iter()
            .filter(|e| e.owner == Some(1) && e.kind.is_military())
            .count();
        assert!(ai_army > 0, "AI never produced an army");
    }

    #[test]
    fn player_actions_emit_sound_events() {
        let mut g = Game::new(3);
        let v = g.units_of(0, Kind::Villager)[0];
        let tree = g
            .entities
            .iter()
            .filter(|e| e.kind == Kind::Tree && !e.dead)
            .min_by(|a, b| {
                let p = g.entity(v).map(|e| e.pos).unwrap_or(Vec2::ZERO);
                a.pos.distance(p).partial_cmp(&b.pos.distance(p)).unwrap()
            })
            .map(|e| e.id)
            .unwrap();
        g.drain_sounds();
        g.issue_command(&[v], Command::Gather(tree), 0);
        assert!(g.drain_sounds().contains(&SfxEvent::Command));
        step(&mut g, 15.0);
        assert!(g.drain_sounds().contains(&SfxEvent::Chop));
    }

    #[test]
    fn destroying_enemy_town_center_wins() {
        let mut g = Game::new(2);
        let etc = g.buildings_of(1, Kind::TownCenter)[0];
        g.entity_mut(etc).unwrap().dead = true;
        g.update(1.0 / 30.0);
        assert_eq!(g.outcome, Some(Outcome::Victory));
    }

    #[test]
    fn save_and_load_roundtrip_continues_identically() {
        let mut g = Game::new_level(3);
        step(&mut g, 25.0);
        let path = std::env::temp_dir().join(format!("aoe_roundtrip_{}.json", std::process::id()));
        let path = path.to_str().unwrap();
        g.save_to_file(path).unwrap();
        let mut loaded = Game::load_from_file(path).unwrap();
        crate::storage::remove_file(path);

        assert!((g.time - loaded.time).abs() < 1e-4);
        assert_eq!(g.next_id, loaded.next_id);
        assert_eq!(g.entities.len(), loaded.entities.len());
        assert_eq!(g.players[0].resources, loaded.players[0].resources);
        assert_eq!(g.players[1].resources, loaded.players[1].resources);
        assert_eq!(g.selected, loaded.selected);
        assert_eq!(g.level_id, loaded.level_id);
        assert_eq!(g.objective, loaded.objective);

        // The RNG and AI state are part of the save, so both worlds must
        // evolve identically after loading.
        step(&mut g, 15.0);
        step(&mut loaded, 15.0);
        assert!((g.time - loaded.time).abs() < 1e-4);
        assert_eq!(g.entities.len(), loaded.entities.len());
        assert_eq!(g.players[0].resources, loaded.players[0].resources);
        assert_eq!(g.players[1].resources, loaded.players[1].resources);
        let pa = g.entities.iter().find(|e| e.id == 1).map(|e| e.pos);
        let pb = loaded.entities.iter().find(|e| e.id == 1).map(|e| e.pos);
        assert_eq!(pa, pb);
    }

    #[test]
    fn mission_three_always_has_enough_reachable_gold() {
        for seed in 0..24u64 {
            let g = Game::new_level_with_seed(2, seed);
            let base_t = g.nearest_walkable_tile(g.bases[0]).unwrap();
            let mut reachable = 0u32;
            for e in g.entities.iter().filter(|e| e.kind == Kind::GoldMine && !e.dead) {
                if e.pos.distance(g.bases[0]) > 14.0 {
                    continue;
                }
                let Some(t) = g.nearest_walkable_tile(e.pos) else { continue };
                if g.map.find_path(&g.blocked, base_t, t).is_some() {
                    reachable += resource_amount(e.kind);
                }
            }
            assert!(
                reachable >= 600,
                "seed {seed}: only {reachable} local gold reachable, Gold Rush needs 500"
            );
        }
    }

    #[test]
    fn loading_a_missing_file_errors() {
        assert!(Game::load_from_file("definitely_not_a_save.json").is_err());
    }

    #[test]
    fn saves_from_an_older_map_size_are_rejected() {
        let g = Game::new(7);
        let mut v = serde_json::to_value(&g).unwrap();
        v["map"]["w"] = serde_json::json!(64);
        v["map"]["h"] = serde_json::json!(64);
        let path = format!("savegame-test-oldsize-{}.json", std::process::id());
        crate::storage::write_file(&path, &serde_json::to_string(&v).unwrap()).unwrap();
        assert!(Game::load_from_file(&path).is_err());
        crate::storage::remove_file(&path);
    }

    #[test]
    fn every_level_starts_playable() {
        for i in 0..LEVELS.len() {
            let g = Game::new_level(i);
            assert_eq!(g.level_id, Some(i));
            assert!(
                g.count_kind(0, Kind::TownCenter) >= 1,
                "level {i}: no player TC"
            );
            assert!(
                g.count_kind(1, Kind::TownCenter) >= 1,
                "level {i}: no enemy TC"
            );
            assert!(
                !g.units_of(0, Kind::Villager).is_empty(),
                "level {i}: no villagers"
            );
            let s = g.nearest_walkable_tile(g.bases[0]).unwrap();
            let e = g.nearest_walkable_tile(g.bases[1]).unwrap();
            assert!(
                g.map.find_path(&g.blocked, s, e).is_some(),
                "level {i}: bases unreachable"
            );
            assert_eq!(g.map_kind, LEVELS[i].map, "level {i}: ignored its map kind");
        }
    }

    #[test]
    fn survive_objective_wins_at_time_limit() {
        let mut g = Game::new_level(1);
        let Objective::Survive(t) = g.objective else {
            panic!("level 1 should be a survival level")
        };
        g.time = t + 0.1;
        g.update(1.0 / 30.0);
        assert_eq!(g.outcome, Some(Outcome::Victory));
    }

    #[test]
    fn gather_objective_wins_when_stockpiled() {
        let mut g = Game::new_level(2);
        let Objective::Gather(res, n) = g.objective else {
            panic!("level 2 should be a gather level")
        };
        g.players[0].resources[res.idx()] = n;
        g.update(1.0 / 30.0);
        assert_eq!(g.outcome, Some(Outcome::Victory));
    }

    #[test]
    fn survival_level_loses_when_town_center_falls() {
        let mut g = Game::new_level(1);
        let tc = g.buildings_of(0, Kind::TownCenter)[0];
        g.entity_mut(tc).unwrap().dead = true;
        g.update(1.0 / 30.0);
        assert_eq!(g.outcome, Some(Outcome::Defeat));
    }

    #[test]
    fn watch_tower_costs_stone() {
        let mut g = Game::new(12);
        g.players[0].resources = [1000; 4];
        let tc = g.buildings_of(0, Kind::TownCenter)[0];
        let pos = g.entity(tc).unwrap().pos;
        let tile = g.find_spot_near(Kind::WatchTower, pos).unwrap();
        let stone = g.players[0].resources[Res::Stone.idx()];
        assert!(g.place_building(Kind::WatchTower, 0, tile).is_some());
        assert_eq!(g.players[0].resources[Res::Stone.idx()], stone - 50);
    }

    #[test]
    fn watch_tower_shoots_enemies() {
        let mut g = Game::new(11);
        let spot = g.nearest_walkable_tile(g.bases[0]).unwrap();
        let tower = g.spawn_building(Kind::WatchTower, 0, (spot.0 + 2, spot.1), true);
        g.rebuild_blocked();
        let tpos = g.entity(tower).unwrap().pos;
        let enemy = g.spawn_unit(Kind::Militia, 1, tpos + vec2(3.0, 0.0));
        let hp = g.entity(enemy).unwrap().hp;
        step(&mut g, 4.0);
        assert!(
            g.entity(enemy).map(|e| e.hp).unwrap_or(0.0) < hp,
            "tower never damaged the enemy"
        );
    }

    #[test]
    fn rally_on_resource_makes_new_villagers_gather() {
        let mut g = Game::new(14);
        g.players[0].resources = [1000; 4];
        let tc = g.buildings_of(0, Kind::TownCenter)[0];
        let tc_pos = g.entity(tc).unwrap().pos;
        let tree = g
            .entities
            .iter()
            .filter(|e| !e.dead && e.kind == Kind::Tree)
            .min_by(|a, b| {
                a.pos
                    .distance(tc_pos)
                    .partial_cmp(&b.pos.distance(tc_pos))
                    .unwrap()
            })
            .map(|e| e.id)
            .unwrap();
        let tree_pos = g.entity(tree).unwrap().pos;
        g.set_rally(tc, tree_pos);
        assert!(g.train(tc, Kind::Villager));
        let wood = g.players[0].resources[Res::Wood.idx()];
        step(&mut g, 45.0);
        assert!(
            g.players[0].resources[Res::Wood.idx()] > wood,
            "rallied villager never gathered wood"
        );
    }

    #[test]
    fn control_groups_assign_and_recall() {
        let mut g = Game::new(15);
        let vills = g.units_of(0, Kind::Villager);
        assert!(!vills.is_empty());
        g.assign_control_group(3, &vills);
        g.selected.clear();
        assert!(g.recall_control_group(3));
        assert_eq!(g.selected, vills);
        assert!(!g.recall_control_group(4));
    }

    #[test]
    fn under_attack_alert_for_player_building() {
        let mut g = Game::new(16);
        let tc = g.buildings_of(0, Kind::TownCenter)[0];
        g.notices.clear();
        g.drain_sounds();
        g.damage(tc, 5.0, 1);
        assert!(g.notices.iter().any(|n| n.text.contains("under attack")));
        assert!(g.drain_sounds().contains(&SfxEvent::Alert));
    }

    #[test]
    fn double_click_selects_same_kind_on_screen() {
        let mut g = Game::new(18);
        let spot = g.nearest_walkable_tile(g.bases[0]).unwrap();
        let p = vec2(spot.0 as f32 + 0.5, spot.1 as f32 + 0.5);
        let a = g.spawn_unit(Kind::Militia, 0, p);
        let _b = g.spawn_unit(Kind::Militia, 0, p + vec2(1.0, 0.0));
        let _c = g.spawn_unit(Kind::Archer, 0, p + vec2(0.0, 1.0));
        let mut cam = Camera::new();
        cam.center = p;
        assert!(g.select_same_kind_on_screen(a, &cam));
        assert_eq!(g.selected.len(), 2);
        for id in &g.selected {
            assert_eq!(g.entity(*id).unwrap().kind, Kind::Militia);
        }
    }

    #[test]
    fn temple_trains_preachers() {
        let mut g = Game::new(21);
        g.players[0].resources = [1000; 4];
        let tc = g.buildings_of(0, Kind::TownCenter)[0];
        let pos = g.entity(tc).unwrap().pos;
        let tile = g.find_spot_near(Kind::Temple, pos).unwrap();
        let temple = g.spawn_building(Kind::Temple, 0, tile, true);
        g.rebuild_blocked();
        assert!(!g.train(temple, Kind::Militia), "temple trained a soldier");
        assert!(g.train(temple, Kind::Preacher), "temple refused a preacher");
        step(&mut g, 20.0);
        assert_eq!(g.count_kind(0, Kind::Preacher), 1);
    }

    #[test]
    fn preacher_converts_enemy_unit_and_has_a_cooldown() {
        let mut g = Game::new(22);
        let spot = g.nearest_walkable_tile(g.bases[0]).unwrap();
        let p = vec2(spot.0 as f32 + 0.5, spot.1 as f32 + 0.5);
        let preacher = g.spawn_unit(Kind::Preacher, 0, p);
        // A second Preacher has no auto-attack, so it stays put while converted.
        let target = g.spawn_unit(Kind::Preacher, 1, p + vec2(2.0, 0.0));
        let spare = g.spawn_unit(Kind::Preacher, 1, p + vec2(0.0, 2.0));
        g.rebuild_blocked();
        g.issue_command(&[preacher], Command::Convert(target), 0);
        assert_eq!(g.entity(preacher).unwrap().task.kind, TaskKind::Convert);
        step(&mut g, CONVERT_TIME + 0.5);
        assert_eq!(
            g.entity(target).unwrap().owner,
            Some(0),
            "enemy unit was not converted after the channel finished"
        );
        assert!(
            g.entity(preacher).unwrap().convert_cooldown > 0.0,
            "conversion did not start a cooldown"
        );
        // The cooldown blocks an immediate second conversion.
        g.issue_command(&[preacher], Command::Convert(spare), 0);
        assert_ne!(
            g.entity(preacher).unwrap().task.kind,
            TaskKind::Convert,
            "Preacher converted again during cooldown"
        );
        assert_eq!(g.entity(spare).unwrap().owner, Some(1));
    }

    #[test]
    fn damage_interrupts_preacher_conversion() {
        let mut g = Game::new(22);
        let spot = g.nearest_walkable_tile(g.bases[0]).unwrap();
        let p = vec2(spot.0 as f32 + 0.5, spot.1 as f32 + 0.5);
        let preacher = g.spawn_unit(Kind::Preacher, 0, p);
        let target = g.spawn_unit(Kind::Preacher, 1, p + vec2(2.0, 0.0));
        g.rebuild_blocked();
        g.issue_command(&[preacher], Command::Convert(target), 0);
        step(&mut g, 1.0);
        assert!(
            g.entity(preacher).unwrap().convert_progress > 0.0,
            "conversion never started channeling"
        );
        g.damage(preacher, 5.0, 1);
        assert_eq!(
            g.entity(preacher).unwrap().task.kind,
            TaskKind::Idle,
            "taking damage did not interrupt the channel"
        );
        assert_eq!(g.entity(target).unwrap().owner, Some(1));
    }

    #[test]
    fn preacher_heals_wounded_ally_and_ignores_enemies() {
        let mut g = Game::new(22);
        let spot = g.nearest_walkable_tile(g.bases[0]).unwrap();
        let p = vec2(spot.0 as f32 + 0.5, spot.1 as f32 + 0.5);
        let preacher = g.spawn_unit(Kind::Preacher, 0, p);
        let soldier = g.spawn_unit(Kind::Militia, 0, p + vec2(0.8, 0.0));
        let enemy = g.spawn_unit(Kind::Militia, 1, p + vec2(12.0, 0.0));
        g.entity_mut(soldier).unwrap().hp = 20.0;
        g.rebuild_blocked();
        g.issue_command(&[preacher], Command::Heal(soldier), 0);
        let enemy_hp = g.entity(enemy).unwrap().hp;
        step(&mut g, 2.0);
        assert!(
            g.entity(soldier).unwrap().hp > 20.0,
            "preacher never healed the wounded ally"
        );
        assert_eq!(
            g.entity(enemy).unwrap().hp,
            enemy_hp,
            "preacher attacked an enemy"
        );
    }

    #[test]
    fn stable_trains_horse_carriages() {
        let mut g = Game::new(23);
        g.players[0].resources = [1000; 4];
        let tc = g.buildings_of(0, Kind::TownCenter)[0];
        let pos = g.entity(tc).unwrap().pos;
        let tile = g.find_spot_near(Kind::Stable, pos).unwrap();
        let stable = g.spawn_building(Kind::Stable, 0, tile, true);
        g.rebuild_blocked();
        assert!(Kind::Chariot.is_cavalry());
        assert!(g.train(stable, Kind::Chariot));
        step(&mut g, 20.0);
        assert_eq!(g.units_of(0, Kind::Chariot).len(), 1);
    }

    #[test]
    fn siege_workshop_trains_siege_vehicles() {
        let mut g = Game::new(24);
        g.players[0].resources = [1000; 4];
        let tc = g.buildings_of(0, Kind::TownCenter)[0];
        let pos = g.entity(tc).unwrap().pos;
        let tile = g.find_spot_near(Kind::SiegeWorkshop, pos).unwrap();
        let siege = g.spawn_building(Kind::SiegeWorkshop, 0, tile, true);
        g.rebuild_blocked();
        assert!(Kind::BatteringRam.is_military());
        assert!(Kind::Catapult.is_military());
        assert!(g.train(siege, Kind::BatteringRam));
        g.players[0].resources = [1000; 4];
        assert!(g.train(siege, Kind::Catapult));
        step(&mut g, 60.0);
        assert_eq!(g.units_of(0, Kind::BatteringRam).len(), 1);
        assert_eq!(g.units_of(0, Kind::Catapult).len(), 1);
    }

    #[test]
    fn siege_engines_crush_buildings() {
        let mut g = Game::new(26);
        g.players[0].resources = [1000; 4];
        let tc = g.buildings_of(0, Kind::TownCenter)[0];
        let pos = g.entity(tc).unwrap().pos;
        let tile = g.find_spot_near(Kind::House, pos).unwrap();
        let house = g.spawn_building(Kind::House, 1, tile, true);
        let hpos = g.entity(house).unwrap().pos;
        let spot = g.nearest_walkable_tile(hpos - vec2(2.5, 0.0)).unwrap();
        let ram = g.spawn_unit(
            Kind::BatteringRam,
            0,
            vec2(spot.0 as f32 + 0.5, spot.1 as f32 + 0.5),
        );
        g.rebuild_blocked();
        let hp0 = g.entity(house).unwrap().hp;
        g.issue_command(&[ram], Command::Attack(house), 0);
        step(&mut g, 10.0);
        let hp1 = g.entity(house).map(|e| e.hp).unwrap_or(0.0);
        assert!(
            hp1 < hp0 - 30.0,
            "battering ram barely scratched the house: {hp0} -> {hp1}"
        );
    }

    #[test]
    fn skirmish_supports_up_to_three_opponents() {
        let g = Game::new_with_opponents(31, MapKind::Lakes, 3);
        assert_eq!(g.players.len(), 4);
        assert_eq!(g.ais.len(), 3);
        assert_eq!(g.bases.len(), 4);
        for owner in 0..4u32 {
            assert_eq!(
                g.count_kind(owner, Kind::TownCenter),
                1,
                "player {owner} has no Town Center"
            );
            assert!(
                !g.units_of(owner, Kind::Villager).is_empty(),
                "player {owner} has no villagers"
            );
        }
        let s = g.nearest_walkable_tile(g.bases[0]).unwrap();
        for b in g.bases.iter().skip(1) {
            let e = g.nearest_walkable_tile(*b).unwrap();
            assert!(
                g.map.find_path(&g.blocked, s, e).is_some(),
                "base at {b:?} is unreachable"
            );
        }
    }

    #[test]
    fn victory_needs_every_enemy_town_center() {
        let mut g = Game::new_with_opponents(32, MapKind::Lakes, 3);
        for owner in 1..=2u32 {
            for id in g.buildings_of(owner, Kind::TownCenter) {
                g.entity_mut(id).unwrap().dead = true;
            }
        }
        g.update(1.0 / 30.0);
        assert_eq!(g.outcome, None, "one enemy is still standing");
        for id in g.buildings_of(3, Kind::TownCenter) {
            g.entity_mut(id).unwrap().dead = true;
        }
        g.update(1.0 / 30.0);
        assert_eq!(g.outcome, Some(Outcome::Victory));
    }

    #[test]
    fn berry_patch_keeps_three_villagers_working() {
        // Three villagers on one berry patch used to deadlock: crowd
        // separation cancelled their movement, and units standing on the
        // edge of the goal tile never walked to its centre.
        let mut g = Game::new(14);
        let vs = g.units_of(0, Kind::Villager);
        let vpos = g.entity(vs[0]).unwrap().pos;
        let bush = g
            .entities
            .iter()
            .filter(|e| e.kind == Kind::BerryBush && !e.dead)
            .min_by(|a, b| {
                a.pos
                    .distance(vpos)
                    .partial_cmp(&b.pos.distance(vpos))
                    .unwrap()
            })
            .map(|e| e.id)
            .unwrap();
        let food0 = g.players[0].resources[Res::Food.idx()];
        g.issue_command(&vs, Command::Gather(bush), 0);
        step(&mut g, 200.0);
        let gained = g.players[0].resources[Res::Food.idx()] - food0;
        // Before the fix the crew managed ~260 food and then froze for the
        // rest of the match.
        assert!(gained >= 800, "villagers stopped harvesting berries (gained {gained})");
        let bushes_left = g
            .entities
            .iter()
            .filter(|e| e.kind == Kind::BerryBush && !e.dead && e.amount > 0)
            .count();
        assert_eq!(bushes_left, 0, "berry patch was not finished");
    }

    #[test]
    fn unit_still_walks_to_goal_tile_centre() {
        // A unit shoved to the edge of the goal tile by separation must still
        // walk to the tile centre instead of considering itself arrived.
        let mut g = Game::new(3);
        let t = g.nearest_walkable_tile(g.bases[0]).unwrap();
        let v = g.spawn_unit(
            Kind::Villager,
            0,
            vec2(t.0 as f32 + 0.05, t.1 as f32 + 0.05),
        );
        let i = g.index_of(v).unwrap();
        assert!(g.set_path_to_tile(i, t));
        let e = g.entity(v).unwrap();
        assert_eq!(
            e.path.last().copied(),
            Some(vec2(t.0 as f32 + 0.5, t.1 as f32 + 0.5)),
            "unit on the goal tile got an empty path"
        );
    }

    #[test]
    fn multiplayer_copies_stay_identical() {
        let civs = [Civ::Franks, Civ::Vikings, Civ::Mongols];
        let mut a = Game::new_multiplayer(77, MapKind::River, &civs, 0);
        let mut b = Game::new_multiplayer(77, MapKind::River, &civs, 1);
        assert_eq!(a.checksum(), b.checksum());
        assert_ne!(a.selected, b.selected, "each player starts with their own villagers");
        let send = |a: &mut Game, b: &mut Game, who: u32, o: Order| {
            // Orders cross the wire as JSON.
            let o: Order = serde_json::from_str(&serde_json::to_string(&o).unwrap()).unwrap();
            a.apply_order(who, o.clone());
            b.apply_order(who, o);
        };
        for who in 0..3u32 {
            a.players[who as usize].resources = [2000; 4];
            b.players[who as usize].resources = [2000; 4];
            let vills = a.units_of(who, Kind::Villager);
            let tc = a.buildings_of(who, Kind::TownCenter)[0];
            let base = a.bases[who as usize];
            let tile = a.find_spot_near(Kind::Barracks, base).unwrap();
            let place = Order::Place { kind: Kind::Barracks, tiles: vec![tile], builders: vills };
            send(&mut a, &mut b, who, place);
            send(&mut a, &mut b, who, Order::Train { building: tc, kind: Kind::Villager });
        }
        for k in 0..30 {
            step(&mut a, 2.0);
            step(&mut b, 2.0);
            // Hurt a building so somebody repairs it, and send armies about.
            if k == 14 {
                for g in [&mut a, &mut b] {
                    let tc = g.buildings_of(0, Kind::TownCenter)[0];
                    g.entity_mut(tc).unwrap().hp = 900.0;
                }
                let tc = a.buildings_of(0, Kind::TownCenter)[0];
                let ids = a.units_of(0, Kind::Villager);
                send(&mut a, &mut b, 0, Order::Units { ids, cmd: Command::Repair(tc) });
            }
            for who in 0..3u32 {
                if let Some(id) = a.buildings_of(who, Kind::Barracks).first().copied() {
                    send(&mut a, &mut b, who, Order::Train { building: id, kind: Kind::Militia });
                }
                let ids = a.units_of(who, Kind::Militia);
                let dest = a.bases[((who + 1) % 3) as usize];
                send(&mut a, &mut b, who, Order::Units { ids, cmd: Command::AttackMove(dest) });
            }
            assert_eq!(a.checksum(), b.checksum(), "copies drifted apart by round {k}");
        }
        send(&mut a, &mut b, 1, Order::Resign);
        send(&mut a, &mut b, 2, Order::Resign);
        step(&mut a, 0.1);
        step(&mut b, 0.1);
        assert_eq!(a.outcome, Some(Outcome::Victory));
        assert_eq!(b.outcome, Some(Outcome::Defeat));
    }

    #[test]
    fn orders_cannot_touch_another_players_things() {
        let mut g = Game::new_multiplayer(5, MapKind::Lakes, &[Civ::Franks, Civ::Franks], 0);
        g.players[0].resources = [2000; 4];
        let tc = g.buildings_of(0, Kind::TownCenter)[0];
        let v = g.units_of(0, Kind::Villager)[0];
        g.apply_order(1, Order::Train { building: tc, kind: Kind::Villager });
        g.apply_order(1, Order::AdvanceAge(tc));
        g.apply_order(1, Order::Rally { building: tc, pos: Vec2::ZERO });
        g.apply_order(1, Order::Units { ids: vec![v], cmd: Command::Move(Vec2::ZERO) });
        g.apply_order(1, Order::Place { kind: Kind::Tree, tiles: vec![(0, 0)], builders: vec![] });
        g.apply_order(1, Order::Place { kind: Kind::House, tiles: vec![(i32::MIN, i32::MAX - 1)], builders: vec![] });
        g.apply_order(9, Order::Resign);
        assert_eq!(g.players[0].resources, [2000; 4]);
        assert!(g.entity(tc).unwrap().queue.is_empty());
        assert_ne!(g.entity(tc).unwrap().rally, Vec2::ZERO);
        assert_eq!(g.entity(v).unwrap().task.kind, TaskKind::Idle);
    }

    #[test]
    fn unique_units_need_their_people_and_the_castle_age() {
        for civ in Civ::ALL {
            let mut g = Game::new_skirmish(9, MapKind::Lakes, 1, civ);
            g.players[0].resources = [2000; 4];
            let (unit, hall) = civ.unique();
            let tile = g.find_spot_near(hall, g.bases[0]).unwrap();
            let b = g.spawn_building(hall, 0, tile, true);
            assert!(!g.train(b, unit), "{civ:?}: too early");
            g.players[0].age = Age::Castle;
            assert!(g.train(b, unit), "{civ:?}: refused its own unit");
            g.players[0].civ = Civ::ALL.into_iter().find(|c| *c != civ);
            assert!(!g.train(b, unit), "{civ:?}: trained by another people");
        }
    }

    #[test]
    fn research_makes_existing_soldiers_stronger() {
        let mut g = Game::new_skirmish(9, MapKind::Lakes, 1, Civ::Franks);
        g.players[0].resources = [2000; 4];
        g.players[0].age = Age::Feudal;
        assert!(!g.research(Tech::Weapons, 0), "no Blacksmith yet");
        let tile = g.find_spot_near(Kind::Blacksmith, g.bases[0]).unwrap();
        g.spawn_building(Kind::Blacksmith, 0, tile, true);
        assert!(g.research(Tech::Weapons, 0));
        assert!(!g.research(Tech::Armour, 0), "one at a time");
        step(&mut g, Tech::TIME + 0.5);
        assert_eq!(g.players[0].attack_bonus(Kind::Militia), 1.0);
        assert_eq!(g.players[0].attack_bonus(Kind::Archer), 0.0);
        assert!(!g.research(Tech::Weapons, 0), "level 2 needs the Castle Age");
    }

    #[test]
    fn market_trades_at_a_loss_and_moves_the_price() {
        let mut p = Player::new(0, false);
        p.resources = [100, 0, 500, 0];
        let before = p.buy_price(Res::Food);
        assert!(p.trade(Res::Food, false) && p.trade(Res::Food, true));
        assert_eq!(p.resources[0], 100);
        assert!(p.resources[2] < 500, "a round trip must not make money");
        assert!(!p.trade(Res::Gold, true) && !p.trade(Res::Wood, false));
        p.trade(Res::Food, true);
        assert!(p.buy_price(Res::Food) > before);
    }

    #[test]
    fn standing_wonder_wins_and_a_fallen_one_resets() {
        let mut g = Game::new_skirmish(9, MapKind::Lakes, 1, Civ::Franks);
        g.ais.clear();
        assert!(g.build_locked(Kind::Wonder, 0).is_some());
        g.players[0].age = Age::Imperial;
        assert!(g.build_locked(Kind::Wonder, 0).is_none());
        let tile = g.find_spot_near(Kind::Wonder, g.bases[0]).unwrap();
        let w = g.spawn_building(Kind::Wonder, 0, tile, true);
        step(&mut g, 5.0);
        assert!(g.players[0].wonder_time > 4.0);
        g.entity_mut(w).unwrap().dead = true;
        step(&mut g, 0.1);
        assert_eq!(g.players[0].wonder_time, 0.0);
        g.spawn_building(Kind::Wonder, 0, tile, true);
        g.players[0].wonder_time = HOLD_TIME - 0.5;
        step(&mut g, 1.0);
        assert_eq!(g.outcome, Some(Outcome::Victory));
    }

    #[test]
    fn preacher_brings_relics_home_and_holding_all_wins() {
        for kind in MapKind::ALL {
            let g = Game::new_skirmish(9, kind, 3, Civ::Franks);
            assert_eq!(g.relics_held(0), (0, RELICS), "{kind:?}");
        }
        let mut g = Game::new_skirmish(9, MapKind::Lakes, 1, Civ::Franks);
        g.ais.clear();
        let tile = g.find_spot_near(Kind::Temple, g.bases[0]).unwrap();
        let temple = g.spawn_building(Kind::Temple, 0, tile, true);
        g.rebuild_blocked();
        let relics = g.entities.iter().filter(|e| e.kind == Kind::Relic).map(|e| e.id).collect::<Vec<_>>();
        let at = g.entity(relics[0]).unwrap().pos;
        let preacher = g.spawn_unit(Kind::Preacher, 0, at + vec2(1.0, 0.0));
        g.issue_command(&[preacher], Command::Relic(relics[0]), 0);
        step(&mut g, 1.0);
        assert_eq!(g.carried_relic(preacher), Some(relics[0]));
        step(&mut g, 60.0);
        assert_eq!(g.entity(relics[0]).unwrap().aboard, Some(temple));
        for r in &relics[1..] {
            g.entity_mut(*r).unwrap().aboard = Some(temple);
        }
        step(&mut g, 1.0);
        assert!(g.players[0].relic_time > 0.0);
        // Losing the Temple spills them all and stops the clock.
        g.entity_mut(temple).unwrap().dead = true;
        step(&mut g, 0.1);
        assert_eq!(g.relics_held(0).0, 0);
        assert_eq!(g.players[0].relic_time, 0.0);
        assert!(relics.iter().all(|r| g.entity(*r).unwrap().aboard.is_none()));
    }

    #[test]
    fn four_player_skirmish_runs() {
        let mut g = Game::new_with_opponents(33, MapKind::River, 3);
        step(&mut g, 20.0);
        assert_eq!(g.outcome, None);
        assert_eq!(g.players.len(), 4);
    }
}
