//! A simple computer opponent: manages its economy, construction, army and attacks.

use macroquad::prelude::*;
use serde::{Deserialize, Serialize};

use crate::entity::{Kind, Res, TaskKind};
use crate::game::{Command, Game};
use crate::player::Tech;
use crate::util::{MAP_H, MAP_W, Rng};

/// How hard the computer opponent plays.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Difficulty {
    Easy,
    Medium,
    Hard,
}

impl Difficulty {
    pub const ALL: [Difficulty; 3] = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard];

    pub fn name(self) -> &'static str {
        match self {
            Difficulty::Easy => "EASY",
            Difficulty::Medium => "MEDIUM",
            Difficulty::Hard => "HARD",
        }
    }

    pub fn desc(self) -> &'static str {
        match self {
            Difficulty::Easy => "The computer grows slowly and attacks rarely.",
            Difficulty::Medium => "A balanced opponent.",
            Difficulty::Hard => "A fast economy and frequent attacks.",
        }
    }

    /// (villager cap, army size before attacking, seconds between attack waves)
    pub fn ai_settings(self) -> (u32, u32, f32) {
        match self {
            Difficulty::Easy => (8, 10, 60.0),
            Difficulty::Medium => (14, 6, 35.0),
            Difficulty::Hard => (20, 4, 20.0),
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct AiState {
    /// Which player this controller commands.
    #[serde(default = "default_owner")]
    owner: u32,
    think: f32,
    wave: u32,
    attack_timer: f32,
    age_timer: f32,
    rng: Rng,
    villager_cap: u32,
    army_threshold: u32,
    attack_interval: f32,
}

fn default_owner() -> u32 {
    1
}

impl Default for AiState {
    fn default() -> Self {
        Self::new(1)
    }
}

impl AiState {
    pub fn new(seed: u64) -> Self {
        Self::for_player(seed, 1)
    }

    /// A controller for one computer player.
    pub fn for_player(seed: u64, owner: u32) -> Self {
        Self {
            owner,
            think: 1.0,
            wave: 0,
            attack_timer: 40.0,
            age_timer: 30.0,
            rng: Rng::new(
                seed.wrapping_add(0x51ED_2701)
                    .wrapping_add(owner as u64 * 0x9E37_79B9),
            ),
            villager_cap: 14,
            army_threshold: 6,
            attack_interval: 35.0,
        }
    }

    pub fn set_difficulty(&mut self, villager_cap: u32, army_threshold: u32, attack_interval: f32) {
        self.villager_cap = villager_cap;
        self.army_threshold = army_threshold;
        self.attack_interval = attack_interval;
        self.attack_timer = self.attack_timer.min(attack_interval * 0.6);
    }

    /// Applies one of the skirmish difficulty presets.
    pub fn apply_difficulty(&mut self, difficulty: Difficulty) {
        let (villager_cap, army_threshold, attack_interval) = difficulty.ai_settings();
        self.set_difficulty(villager_cap, army_threshold, attack_interval);
    }

    pub fn update(&mut self, g: &mut Game, dt: f32) {
        if g.players
            .get(self.owner as usize)
            .map_or(true, |p| !p.is_ai)
        {
            return;
        }
        self.think -= dt;
        self.attack_timer -= dt;
        self.age_timer -= dt;
        if self.think > 0.0 {
            return;
        }
        self.think = 0.9;

        let owner = self.owner;
        let age = g.players[owner as usize].age.idx();

        // --- Defence: if enemies are close to the base, send the idle army.
        let tcs = g.buildings_of(owner, Kind::TownCenter);
        if let Some(tc) = tcs.first().copied() {
            if let Some(tp) = g.entity(tc).map(|e| e.pos) {
                if let Some(enemy) = g.find_enemy_near(tp, 9.0, owner) {
                    let defenders: Vec<u32> = g
                        .entities
                        .iter()
                        .filter(|e| {
                            !e.dead
                                && e.owner == Some(owner)
                                && e.kind.is_military()
                                && !matches!(e.task.kind, TaskKind::Attack)
                        })
                        .map(|e| e.id)
                        .collect();
                    if !defenders.is_empty() {
                        g.issue_command(&defenders, Command::Attack(enemy), owner);
                    }
                }
            }
        }

        // --- Repairs: spare villagers mend the most damaged building.
        if g.players[owner as usize].resources[Res::Wood.idx()] >= 20 {
            let hurt = g
                .entities
                .iter()
                .filter(|e| {
                    !e.dead
                        && e.owner == Some(owner)
                        && e.is_complete_building()
                        && e.hp < e.max_hp * 0.6
                })
                .min_by(|a, b| a.hp_frac().partial_cmp(&b.hp_frac()).unwrap())
                .map(|e| e.id);
            if let Some(bid) = hurt {
                let repairers: Vec<u32> = g
                    .entities
                    .iter()
                    .filter(|e| {
                        !e.dead
                            && e.owner == Some(owner)
                            && e.kind == Kind::Villager
                            && e.task.kind == TaskKind::Idle
                    })
                    .map(|e| e.id)
                    .take(2)
                    .collect();
                if !repairers.is_empty() {
                    g.issue_command(&repairers, Command::Repair(bid), owner);
                }
            }
        }

        // --- Idle villagers go back to work.
        let villagers = g.units_of(owner, Kind::Villager);
        for v in &villagers {
            if g.entity(*v)
                .map(|e| e.task.kind == TaskKind::Idle)
                .unwrap_or(false)
            {
                self.assign_villager(g, *v);
            }
        }

        // --- Housing.
        let wood = g.players[owner as usize].resources[Res::Wood.idx()];
        let pop = g.population(owner);
        let cap = g.pop_cap(owner);
        let houses = g.buildings_of(owner, Kind::House).len();
        if cap.saturating_sub(pop) <= 2
            && wood >= 30
            && !g.has_foundation(owner, Kind::House)
            && houses < 16
        {
            self.build(g, Kind::House);
        }

        // --- Farms keep the army fed once the berry bushes run dry.
        let food = g.players[owner as usize].resources[Res::Food.idx()];
        let farms = g.buildings_of(owner, Kind::Farm).len();
        if food < 200 && wood >= 60 && farms < 4 && !g.has_foundation(owner, Kind::Farm) {
            self.build(g, Kind::Farm);
        }

        // --- Military production buildings.
        let wood = g.players[owner as usize].resources[Res::Wood.idx()];
        if g.buildings_of(owner, Kind::Barracks).is_empty()
            && !g.has_foundation(owner, Kind::Barracks)
            && wood >= 175
        {
            self.build(g, Kind::Barracks);
        }
        let wood = g.players[owner as usize].resources[Res::Wood.idx()];
        if wood >= 175
            && villagers.len() >= 6
            && !g.buildings_of(owner, Kind::Barracks).is_empty()
            && g.buildings_of(owner, Kind::ArcheryRange).is_empty()
            && !g.has_foundation(owner, Kind::ArcheryRange)
        {
            self.build(g, Kind::ArcheryRange);
        }
        let wood = g.players[owner as usize].resources[Res::Wood.idx()];
        if wood >= 175
            && villagers.len() >= 6
            && !g.buildings_of(owner, Kind::Barracks).is_empty()
            && g.buildings_of(owner, Kind::Stable).is_empty()
            && !g.has_foundation(owner, Kind::Stable)
        {
            self.build(g, Kind::Stable);
        }
        let wood = g.players[owner as usize].resources[Res::Wood.idx()];
        if wood >= 200
            && villagers.len() >= 8
            && age >= 1
            && !g.buildings_of(owner, Kind::Barracks).is_empty()
            && g.buildings_of(owner, Kind::SiegeWorkshop).is_empty()
            && !g.has_foundation(owner, Kind::SiegeWorkshop)
        {
            self.build(g, Kind::SiegeWorkshop);
        }

        // --- A second barracks once the economy can support a bigger army.
        let wood = g.players[owner as usize].resources[Res::Wood.idx()];
        if g.buildings_of(owner, Kind::Barracks).len() < 2
            && !g.has_foundation(owner, Kind::Barracks)
            && wood >= 175
            && villagers.len() >= 8
        {
            self.build(g, Kind::Barracks);
        }

        // --- A second Town Center once the economy is running.
        let wood = g.players[owner as usize].resources[Res::Wood.idx()];
        if tcs.len() < 2
            && villagers.len() >= 10
            && wood >= 275
            && !g.has_foundation(owner, Kind::TownCenter)
        {
            self.build(g, Kind::TownCenter);
        }

        // --- Defensive towers, using the stone the AI would otherwise hoard.
        let wood = g.players[owner as usize].resources[Res::Wood.idx()];
        let stone = g.players[owner as usize].resources[Res::Stone.idx()];
        if g.buildings_of(owner, Kind::WatchTower).len() < 2
            && wood >= 100
            && stone >= 50
            && !g.has_foundation(owner, Kind::WatchTower)
        {
            self.build(g, Kind::WatchTower);
        }

        // --- A Blacksmith from the Feudal Age, kept busy, and a Wonder at the end.
        let wood = g.players[owner as usize].resources[Res::Wood.idx()];
        let smiths = g.buildings_of(owner, Kind::Blacksmith).len();
        if age >= 1 && smiths == 0 && wood >= 150 && !g.has_foundation(owner, Kind::Blacksmith) {
            self.build(g, Kind::Blacksmith);
        }
        if smiths > 0 && g.players[owner as usize].research.is_none() {
            for tech in [Tech::Weapons, Tech::Arrows, Tech::Armour] {
                let p = &g.players[owner as usize];
                let level = p.level(tech);
                if level < Tech::MAX_LEVEL && age > level as usize && p.can_afford(&tech.cost(level)) {
                    g.research(tech, owner);
                    break;
                }
            }
        }
        if g.build_locked(Kind::Wonder, owner).is_none()
            && g.count_kind(owner, Kind::Wonder) == 0
            && g.players[owner as usize].can_afford(&g.players[owner as usize].cost(Kind::Wonder))
        {
            self.build(g, Kind::Wonder);
        }

        // --- Villagers.
        if villagers.len() < self.villager_cap as usize {
            if let Some(tc) = tcs.first().copied() {
                g.train(tc, Kind::Villager);
            }
        }

        // --- Army. Each production building trains its own branch, with the
        // people's unique unit mixed in from the Castle Age.
        if let Some((unit, hall)) = g.players[owner as usize].civ.map(|c| c.unique()) {
            for b in g.buildings_of(owner, hall) {
                let free = g.entity(b).is_some_and(|e| e.queue.is_empty());
                if age >= 2 && free && self.rng.chance(0.5) {
                    g.train(b, unit);
                }
            }
        }
        for b in g.buildings_of(owner, Kind::Barracks) {
            if g.entity(b).map(|e| e.queue.is_empty()).unwrap_or(false) {
                let kind = if self.rng.chance(0.55) {
                    Kind::Militia
                } else {
                    Kind::Spearman
                };
                g.train(b, kind);
            }
        }
        for b in g.buildings_of(owner, Kind::ArcheryRange) {
            if g.entity(b).map(|e| e.queue.is_empty()).unwrap_or(false) {
                let kind = if age >= 1 && self.rng.chance(0.35) {
                    Kind::HorseArcher
                } else {
                    Kind::Archer
                };
                g.train(b, kind);
            }
        }
        for b in g.buildings_of(owner, Kind::Stable) {
            if g.entity(b).map(|e| e.queue.is_empty()).unwrap_or(false) {
                let kind = if age >= 1 && self.rng.chance(0.35) {
                    Kind::Chariot
                } else {
                    Kind::Knight
                };
                g.train(b, kind);
            }
        }
        for b in g.buildings_of(owner, Kind::SiegeWorkshop) {
            if g.entity(b).map(|e| e.queue.is_empty()).unwrap_or(false) {
                let kind = if age >= 1 && self.rng.chance(0.30) {
                    Kind::Catapult
                } else {
                    Kind::BatteringRam
                };
                g.train(b, kind);
            }
        }

        // --- Ages. Only start an age-up when it is actually affordable, and
        // retry soon instead of wasting a full timer when it is not.
        if self.age_timer <= 0.0 {
            if let Some(tc) = tcs.first().copied() {
                let ready = {
                    let p = &g.players[owner as usize];
                    p.age_target.is_none()
                        && p.next_age().map_or(false, |(cost, _)| p.can_afford(&cost))
                };
                if ready && g.advance_age(tc) {
                    self.age_timer = 40.0;
                } else {
                    self.age_timer = 5.0;
                }
            }
        }

        // --- Attack waves.
        let army: Vec<u32> = g
            .entities
            .iter()
            .filter(|e| {
                !e.dead
                    && e.owner == Some(owner)
                    && e.kind.is_military()
                    && matches!(e.task.kind, TaskKind::Idle | TaskKind::Move)
            })
            .map(|e| e.id)
            .collect();
        let threshold = self.army_threshold + self.wave * 3;
        if army.len() as u32 >= threshold && self.attack_timer <= 0.0 {
            // A rival's Wonder must fall before anything else.
            let wonder = g
                .entities
                .iter()
                .find(|e| e.kind == Kind::Wonder && e.owner.is_some_and(|o| o != owner))
                .map(|e| e.pos);
            if let Some(target) = wonder.or_else(|| g.player_tc_pos()) {
                g.issue_command(&army, Command::AttackMove(target), owner);
                self.wave += 1;
                self.attack_timer = self.attack_interval;
            }
        }
    }

    fn assign_villager(&mut self, g: &mut Game, vid: u32) {
        let pos = match g.entity(vid) {
            Some(e) => e.pos,
            None => return,
        };
        let mut food = 0;
        let mut wood = 0;
        let mut gold = 0;
        for v in g.units_of(self.owner, Kind::Villager) {
            if let Some(tid) = g.entity(v).and_then(|e| e.task.target) {
                if let Some(t) = g.entity(tid) {
                    match t.kind.resource() {
                        Some(Res::Food) => food += 1,
                        Some(Res::Wood) => wood += 1,
                        Some(Res::Gold) => gold += 1,
                        _ => {}
                    }
                }
            }
        }
        let want = if food < 4 {
            Res::Food
        } else if wood < 5 {
            Res::Wood
        } else if gold < 2 {
            Res::Gold
        } else {
            Res::Wood
        };
        let target = nearest_resource(g, pos, Some(want), self.owner)
            .or_else(|| nearest_resource(g, pos, None, self.owner));
        if let Some(tid) = target {
            g.issue_command(&[vid], Command::Gather(tid), self.owner);
        }
    }

    fn build(&mut self, g: &mut Game, kind: Kind) {
        let Some(tc) = g
            .buildings_of(self.owner, Kind::TownCenter)
            .first()
            .copied()
        else {
            return;
        };
        let center = g
            .entity(tc)
            .map(|e| e.pos)
            .unwrap_or(vec2(MAP_W as f32 * 0.5, MAP_H as f32 * 0.5));
        if let Some(tile) = g.find_spot_near(kind, center) {
            if let Some(fid) = g.place_building(kind, self.owner, tile) {
                let builders: Vec<u32> = g
                    .units_of(self.owner, Kind::Villager)
                    .into_iter()
                    .filter(|v| {
                        g.entity(*v)
                            .map(|e| matches!(e.task.kind, TaskKind::Idle | TaskKind::Gather))
                            .unwrap_or(false)
                    })
                    .take(2)
                    .collect();
                g.issue_command(&builders, Command::Build(fid), self.owner);
            }
        }
    }
}

fn nearest_resource(g: &Game, pos: Vec2, want: Option<Res>, owner: u32) -> Option<u32> {
    g.entities
        .iter()
        .filter(|e| {
            !e.dead
                // Villagers net the shoals that come close to the shore; the
                // AI still has no navy, so deep-water fish stay off limits.
                && (!e.kind.is_fish()
                    || (want == Some(Res::Food) && g.fish_near_shore(e.id)))
                && e.amount > 0
                && ((e.kind.is_resource()
                    && want.map_or(true, |r| e.kind.resource() == Some(r)))
                    || (e.kind == Kind::Farm
                        && e.owner == Some(owner)
                        && want.map_or(true, |r| r == Res::Food)))
        })
        .map(|e| (e.id, e.pos.distance_squared(pos)))
        .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
        .map(|(id, _)| id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn difficulty_scales_the_ai() {
        let mut ai = AiState::new(1);
        ai.apply_difficulty(Difficulty::Easy);
        let easy = (ai.villager_cap, ai.army_threshold, ai.attack_interval);
        ai.apply_difficulty(Difficulty::Hard);
        let hard = (ai.villager_cap, ai.army_threshold, ai.attack_interval);
        assert!(hard.0 > easy.0, "hard should support a bigger economy");
        assert!(hard.1 < easy.1, "hard should attack with a smaller army");
        assert!(hard.2 < easy.2, "hard should attack more often");
    }

    #[test]
    fn controllers_command_their_own_player() {
        assert_eq!(AiState::new(7).owner, 1);
        let ai = AiState::for_player(7, 3);
        assert_eq!(ai.owner, 3);
        // Different players get independent random streams.
        assert_ne!(
            AiState::for_player(7, 1).rng.0,
            AiState::for_player(7, 2).rng.0
        );
    }
}
