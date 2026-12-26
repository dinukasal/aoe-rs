//! Campaign level definitions and persisted progress.

use serde::{Deserialize, Serialize};

use crate::entity::{Age, Kind, Res};
use crate::game::MapKind;
use crate::player::Civ;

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
    /// Briefing shown before the mission starts.
    pub story: &'static str,
    /// Peoples of the player and the enemy, where the story names them.
    pub civs: (Option<Civ>, Option<Civ>),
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

pub const LEVELS: [Level; 14] = [
    Level {
        name: "First Steps",
        desc: "A quiet frontier. Gather, build and destroy the red Town Center.",
        story: "Your people have crossed the hills with a few tools and high hopes. The land is good, but a rival settlement has raised its red banners on the far side. Learn to gather and build, then drive them out before they grow strong.",
        civs: (None, None),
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
        story: "The harvest failed in the north, and hungry raiders are coming south for yours. There is no army to meet them yet. Keep your Town Center standing until the snow closes the passes.",
        civs: (None, None),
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
        story: "A shepherd came home with a yellow stone, and within a week two peoples were digging. Whoever fills their coffers first will rule these islands.",
        civs: (None, None),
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
        story: "The enemy has fortified the far bank and taxes every boat that passes. Your scouts have found a ford. Take your soldiers across and end the toll.",
        civs: (None, None),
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
        story: "Two rulers claim one crown and neither will share it. Both capitals are rich, both armies are ready. Only one city will still stand when this is over.",
        civs: (None, None),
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
        story: "The empire has fallen back to its last two cities. A relief army is seven minutes away. Hold until it comes.",
        civs: (None, None),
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
    Level {
        name: "Hastings, 1066",
        desc: "Land in England and take the crown from the red king.",
        story: "King Edward is dead, and Harold sits on a throne that was promised to William of Normandy. Your ships have landed on the English coast. Harold's tired army has marched the length of the country to meet you. Break it, and take the crown.",
        civs: (Some(Civ::Franks), Some(Civ::Britons)),
        seed: 707,
        map: MapKind::GreatLake,
        player_age: Age::Feudal,
        enemy_age: Age::Feudal,
        player_res: [500, 500, 250, 150],
        enemy_res: [500, 500, 250, 150],
        player_units: &[(Kind::Villager, 2), (Kind::Knight, 3), (Kind::Archer, 4), (Kind::Militia, 3)],
        enemy_units: &[(Kind::Militia, 6), (Kind::Spearman, 3)],
        player_buildings: &[(Kind::Barracks, 1), (Kind::House, 3)],
        enemy_buildings: &[(Kind::Barracks, 1), (Kind::House, 4)],
        objective: Objective::Conquest,
        ai_villager_cap: 18,
        ai_army_threshold: 9,
        ai_attack_interval: 30.0,
    },
    Level {
        name: "Kalka River, 1223",
        desc: "Ride with the Mongol vanguard and shatter the princes' alliance.",
        story: "Subutai and Jebe have ridden around the Caspian Sea with a small Mongol army. Now the princes of the Rus and their Cuman allies march against you with far more men. For days you fell back and let them string out. At the Kalka you turn around.",
        civs: (Some(Civ::Mongols), None),
        seed: 808,
        map: MapKind::River,
        player_age: Age::Castle,
        enemy_age: Age::Castle,
        player_res: [600, 500, 300, 100],
        enemy_res: [900, 900, 400, 300],
        player_units: &[(Kind::Villager, 2), (Kind::HorseArcher, 6), (Kind::Knight, 3)],
        enemy_units: &[(Kind::Militia, 6), (Kind::Spearman, 4), (Kind::Archer, 3)],
        player_buildings: &[(Kind::Stable, 1), (Kind::ArcheryRange, 1), (Kind::House, 4)],
        enemy_buildings: &[(Kind::Barracks, 2), (Kind::House, 5), (Kind::WatchTower, 1)],
        objective: Objective::Conquest,
        ai_villager_cap: 20,
        ai_army_threshold: 14,
        ai_attack_interval: 30.0,
    },
    Level {
        name: "Mansurah, 1250",
        desc: "Defend the Nile city against the crusading knights for eight minutes.",
        story: "King Louis of France has marched up the Nile, and his brother's knights have found a way across the canal. The sultan is dead and Cairo lies open behind you. Baibars means to let the knights into the streets of Mansurah and close the trap. Hold the city.",
        civs: (None, Some(Civ::Franks)),
        seed: 909,
        map: MapKind::River,
        player_age: Age::Castle,
        enemy_age: Age::Castle,
        player_res: [700, 700, 400, 350],
        enemy_res: [900, 900, 500, 300],
        player_units: &[(Kind::Villager, 4), (Kind::Spearman, 6), (Kind::Archer, 4)],
        enemy_units: &[(Kind::Knight, 6), (Kind::Militia, 4)],
        player_buildings: &[(Kind::Barracks, 1), (Kind::WatchTower, 2), (Kind::House, 4)],
        enemy_buildings: &[(Kind::Stable, 1), (Kind::Barracks, 1), (Kind::House, 5)],
        objective: Objective::Survive(480.0),
        ai_villager_cap: 20,
        ai_army_threshold: 8,
        ai_attack_interval: 25.0,
    },
    Level {
        name: "White Stone Moscow, 1367",
        desc: "Stockpile 500 stone for the Kremlin while the horde raids.",
        story: "Moscow's wooden walls have burned once too often. Young Prince Dmitry wants a Kremlin of white stone, strong enough to refuse the Golden Horde its tribute. The horde has heard of the plan and does not like it. Bring in the stone.",
        civs: (None, Some(Civ::Mongols)),
        seed: 1010,
        map: MapKind::Lakes,
        player_age: Age::Feudal,
        enemy_age: Age::Castle,
        player_res: [400, 400, 200, 0],
        enemy_res: [800, 800, 400, 300],
        player_units: &[(Kind::Villager, 4), (Kind::Spearman, 5), (Kind::Archer, 2)],
        enemy_units: &[(Kind::HorseArcher, 3), (Kind::Knight, 1)],
        player_buildings: &[(Kind::Barracks, 1), (Kind::House, 3)],
        enemy_buildings: &[(Kind::Stable, 1), (Kind::ArcheryRange, 1), (Kind::House, 4)],
        objective: Objective::Gather(Res::Stone, 500),
        ai_villager_cap: 18,
        ai_army_threshold: 8,
        ai_attack_interval: 30.0,
    },
    Level {
        name: "Orleans, 1429",
        desc: "Follow Joan of Arc and break the English siege.",
        story: "For half a year the English have ringed Orleans with forts, and France is close to losing the war. Then a girl of seventeen rides in with a banner and says the city will be free. The soldiers believe her. Lead them out and destroy the English camp.",
        civs: (Some(Civ::Franks), Some(Civ::Britons)),
        seed: 1111,
        map: MapKind::River,
        player_age: Age::Castle,
        enemy_age: Age::Castle,
        player_res: [800, 800, 400, 300],
        enemy_res: [1100, 1100, 600, 400],
        player_units: &[(Kind::Villager, 4), (Kind::Knight, 5), (Kind::Militia, 4), (Kind::Preacher, 1)],
        enemy_units: &[(Kind::Longbowman, 6), (Kind::Militia, 5)],
        player_buildings: &[(Kind::Barracks, 1), (Kind::Stable, 1), (Kind::House, 4)],
        enemy_buildings: &[(Kind::Barracks, 1), (Kind::ArcheryRange, 2), (Kind::WatchTower, 2), (Kind::House, 5)],
        objective: Objective::Conquest,
        ai_villager_cap: 20,
        ai_army_threshold: 12,
        ai_attack_interval: 25.0,
    },
    Level {
        name: "The Great Siege, 1565",
        desc: "Hold Malta against the sultan's fleet for ten minutes.",
        story: "The largest fleet of the age lies off Malta. A few hundred knights and the island's own people face an army many times their number. Grand Master La Valette is seventy and has refused every offer of terms. Sicily has promised help. Last until it lands.",
        civs: (None, None),
        seed: 1212,
        map: MapKind::Archipelago,
        player_age: Age::Imperial,
        enemy_age: Age::Imperial,
        player_res: [1200, 1200, 800, 900],
        enemy_res: [1600, 1600, 1000, 600],
        player_units: &[(Kind::Villager, 6), (Kind::Knight, 4), (Kind::Archer, 6), (Kind::Spearman, 8)],
        enemy_units: &[(Kind::Militia, 8), (Kind::Archer, 5), (Kind::Catapult, 2)],
        player_buildings: &[(Kind::Barracks, 1), (Kind::WatchTower, 3), (Kind::House, 5)],
        enemy_buildings: &[(Kind::Barracks, 2), (Kind::SiegeWorkshop, 1), (Kind::House, 6)],
        objective: Objective::Survive(600.0),
        ai_villager_cap: 22,
        ai_army_threshold: 10,
        ai_attack_interval: 20.0,
    },
    Level {
        name: "Sekigahara, 1600",
        desc: "Win the battle that will decide who rules Japan.",
        story: "Fog lies in the valley at Sekigahara. On one side stands Tokugawa Ieyasu, on the other the western lords under Ishida Mitsunari. Some of those lords have sent secret letters and may change sides. By nightfall one man will rule Japan. See that it is Ieyasu.",
        civs: (None, None),
        seed: 1313,
        map: MapKind::Lakes,
        player_age: Age::Imperial,
        enemy_age: Age::Imperial,
        player_res: [1200, 1200, 700, 400],
        enemy_res: [1500, 1500, 900, 500],
        player_units: &[(Kind::Villager, 5), (Kind::Spearman, 6), (Kind::Archer, 6), (Kind::HorseArcher, 4)],
        enemy_units: &[(Kind::Spearman, 8), (Kind::Archer, 6), (Kind::Knight, 4)],
        player_buildings: &[(Kind::Barracks, 1), (Kind::ArcheryRange, 1), (Kind::House, 6)],
        enemy_buildings: &[(Kind::Barracks, 2), (Kind::Stable, 1), (Kind::WatchTower, 2), (Kind::House, 7)],
        objective: Objective::Conquest,
        ai_villager_cap: 22,
        ai_army_threshold: 16,
        ai_attack_interval: 20.0,
    },
    Level {
        name: "Crossing the Delaware, 1776",
        desc: "Cross the icy river by night and win back the revolution.",
        story: "The army has lost New York, and most enlistments end with the year. On Christmas night Washington puts his last soldiers into boats and crosses the ice-choked Delaware. The garrison at Trenton does not expect him. You have few men and little time. Make it count.",
        civs: (None, None),
        seed: 1414,
        map: MapKind::River,
        player_age: Age::Imperial,
        enemy_age: Age::Imperial,
        player_res: [500, 500, 300, 100],
        enemy_res: [1800, 1800, 1000, 700],
        player_units: &[(Kind::Villager, 3), (Kind::Militia, 8), (Kind::Archer, 8), (Kind::Catapult, 2)],
        enemy_units: &[(Kind::Militia, 8), (Kind::Archer, 6), (Kind::Knight, 3)],
        player_buildings: &[(Kind::Barracks, 1), (Kind::House, 5)],
        enemy_buildings: &[(Kind::Barracks, 2), (Kind::ArcheryRange, 1), (Kind::WatchTower, 3), (Kind::House, 7)],
        objective: Objective::Conquest,
        ai_villager_cap: 22,
        ai_army_threshold: 18,
        ai_attack_interval: 20.0,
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
        crate::storage::read_file(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &str) -> Result<(), String> {
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        crate::storage::write_file(path, &json)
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
