//! Campaign level definitions and persisted progress.

use serde::{Deserialize, Serialize};

use crate::entity::{Age, Kind, Res};
use crate::game::MapKind;

pub const PROGRESS_FILE: &str = "campaign.json";

/// What the player must do to win a level.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Objective {
    /// Destroy every enemy Town Center.
    Conquest,
    /// Stay alive for this many seconds.
    Survive(f32),
    /// Stockpile this many of a resource.
    Gather(Res, u32),
}

#[derive(Clone, Copy, Debug)]
pub struct Level {
    pub name: &'static str,
    pub desc: &'static str,
    pub seed: u64,
    /// Terrain shape for this level, so missions do not all share one map.
    pub map: MapKind,
    pub player_age: Age,
    pub enemy_age: Age,
    pub player_res: [u32; 4],
    pub enemy_res: [u32; 4],
    pub player_units: &'static [(Kind, u32)],
    pub enemy_units: &'static [(Kind, u32)],
    pub player_buildings: &'static [(Kind, u32)],
    pub enemy_buildings: &'static [(Kind, u32)],
    pub objective: Objective,
    pub ai_villager_cap: u32,
    pub ai_army_threshold: u32,
    pub ai_attack_interval: f32,
}

// Reusable unit/building loadouts (kept as consts so the level table stays
// readable and the slices are 'static).
const NO_UNITS: &[(Kind, u32)] = &[];
const NO_BUILDINGS: &[(Kind, u32)] = &[];

const VILLAGERS_2: &[(Kind, u32)] = &[(Kind::Villager, 2)];
const MILITIA_2: &[(Kind, u32)] = &[(Kind::Militia, 2)];
const ARMY_4_2: &[(Kind, u32)] = &[(Kind::Militia, 4), (Kind::Archer, 2)];
const ARMY_2_1: &[(Kind, u32)] = &[(Kind::Militia, 2), (Kind::Archer, 1)];
const ARMY_6_4: &[(Kind, u32)] = &[(Kind::Militia, 6), (Kind::Archer, 4)];

const HOUSE_1: &[(Kind, u32)] = &[(Kind::House, 1)];
const HOUSE_2: &[(Kind, u32)] = &[(Kind::House, 2)];
const BARRACKS_1_HOUSE_2: &[(Kind, u32)] = &[(Kind::Barracks, 1), (Kind::House, 2)];
const BARRACKS_2_HOUSE_4: &[(Kind, u32)] = &[(Kind::Barracks, 2), (Kind::House, 4)];
const TC_1_HOUSE_3: &[(Kind, u32)] = &[(Kind::TownCenter, 1), (Kind::House, 3)];

pub const LEVELS: [Level; 6] = [
    Level {
        name: "First Steps",
        desc: "A quiet frontier. Gather, build and destroy the red Town Center.",
        seed: 101,
        map: MapKind::Lakes,
        player_age: Age::Dark,
        enemy_age: Age::Dark,
        player_res: [200, 200, 100, 100],
        enemy_res: [200, 200, 100, 100],
        player_units: NO_UNITS,
        enemy_units: NO_UNITS,
        player_buildings: NO_BUILDINGS,
        enemy_buildings: NO_BUILDINGS,
        objective: Objective::Conquest,
        ai_villager_cap: 8,
        ai_army_threshold: 10,
        ai_attack_interval: 55.0,
    },
    Level {
        name: "The Long Winter",
        desc: "Raiders are at the gates. Survive for five minutes.",
        seed: 202,
        map: MapKind::GreatLake,
        player_age: Age::Dark,
        enemy_age: Age::Feudal,
        player_res: [300, 300, 150, 100],
        enemy_res: [300, 300, 150, 100],
        player_units: NO_UNITS,
        enemy_units: MILITIA_2,
        player_buildings: HOUSE_1,
        enemy_buildings: BARRACKS_1_HOUSE_2,
        objective: Objective::Survive(300.0),
        ai_villager_cap: 14,
        ai_army_threshold: 5,
        ai_attack_interval: 25.0,
    },
    Level {
        name: "Gold Rush",
        desc: "The mines are rich. Stockpile 500 gold before the enemy does.",
        seed: 303,
        map: MapKind::Archipelago,
        player_age: Age::Feudal,
        enemy_age: Age::Dark,
        player_res: [200, 200, 100, 100],
        enemy_res: [200, 200, 100, 100],
        player_units: VILLAGERS_2,
        enemy_units: NO_UNITS,
        player_buildings: HOUSE_1,
        enemy_buildings: NO_BUILDINGS,
        objective: Objective::Gather(Res::Gold, 500),
        ai_villager_cap: 12,
        ai_army_threshold: 7,
        ai_attack_interval: 40.0,
    },
    Level {
        name: "River Crossing",
        desc: "A fortified foe holds the far bank. Break their Town Center.",
        seed: 404,
        map: MapKind::River,
        player_age: Age::Feudal,
        enemy_age: Age::Castle,
        player_res: [400, 400, 200, 100],
        enemy_res: [400, 400, 200, 100],
        player_units: ARMY_4_2,
        enemy_units: ARMY_2_1,
        player_buildings: HOUSE_2,
        enemy_buildings: TC_1_HOUSE_3,
        objective: Objective::Conquest,
        ai_villager_cap: 18,
        ai_army_threshold: 4,
        ai_attack_interval: 20.0,
    },
    Level {
        name: "Imperial Ambition",
        desc: "Two empires, one crown. Crush the red capital.",
        seed: 505,
        map: MapKind::GreatLake,
        player_age: Age::Castle,
        enemy_age: Age::Castle,
        player_res: [800, 800, 400, 300],
        enemy_res: [800, 800, 400, 300],
        player_units: &[(Kind::Villager, 4), (Kind::Militia, 4), (Kind::Archer, 2)],
        enemy_units: &[(Kind::Militia, 4), (Kind::Archer, 2)],
        player_buildings: HOUSE_2,
        enemy_buildings: BARRACKS_2_HOUSE_4,
        objective: Objective::Conquest,
        ai_villager_cap: 20,
        ai_army_threshold: 3,
        ai_attack_interval: 18.0,
    },
    Level {
        name: "Last Stand",
        desc: "Surrounded in the Imperial Age. Hold your two Town Centers for seven minutes.",
        seed: 606,
        map: MapKind::Archipelago,
        player_age: Age::Imperial,
        enemy_age: Age::Imperial,
        player_res: [1200, 1200, 800, 500],
        enemy_res: [1200, 1200, 800, 500],
        player_units: &[(Kind::Villager, 6), (Kind::Militia, 4), (Kind::Archer, 2)],
        enemy_units: ARMY_6_4,
        player_buildings: TC_1_HOUSE_3,
        enemy_buildings: BARRACKS_2_HOUSE_4,
        objective: Objective::Survive(420.0),
        ai_villager_cap: 20,
        ai_army_threshold: 2,
        ai_attack_interval: 12.0,
    },
];

// ---------------------------------------------------------------------------
// Campaign progress
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CampaignProgress {
    pub completed: Vec<bool>,
}

impl CampaignProgress {
    pub fn is_completed(&self, level: usize) -> bool {
        self.completed.get(level).copied().unwrap_or(false)
    }

    pub fn is_unlocked(&self, level: usize) -> bool {
        level == 0 || self.is_completed(level - 1)
    }

    pub fn complete(&mut self, level: usize) {
        if self.completed.len() <= level {
            self.completed.resize(level + 1, false);
        }
        self.completed[level] = true;
    }

    pub fn load(path: &str) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &str) -> Result<(), String> {
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, json).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_unlocks_sequentially() {
        let mut p = CampaignProgress::default();
        assert!(p.is_unlocked(0));
        assert!(!p.is_unlocked(1));
        p.complete(0);
        assert!(p.is_unlocked(1));
        assert!(!p.is_unlocked(2));
        p.complete(1);
        assert!(p.is_unlocked(2));
    }

    #[test]
    fn progress_roundtrips_through_json() {
        let mut p = CampaignProgress::default();
        p.complete(0);
        p.complete(2);
        let json = serde_json::to_string(&p).unwrap();
        let q: CampaignProgress = serde_json::from_str(&json).unwrap();
        assert!(q.is_completed(0));
        assert!(!q.is_completed(1));
        assert!(q.is_completed(2));
    }

    #[test]
    fn campaign_levels_cover_every_map_kind() {
        let mut seen: Vec<MapKind> = Vec::new();
        for level in &LEVELS {
            if !seen.contains(&level.map) {
                seen.push(level.map);
            }
        }
        assert_eq!(
            seen.len(),
            MapKind::ALL.len(),
            "campaign should use every map kind, got {seen:?}"
        );
    }
}
