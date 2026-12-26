//! Entity kinds, stats and per-entity state.

use macroquad::prelude::*;
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Resources
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
pub enum Res {
    Food,
    Wood,
    Gold,
    Stone,
}

impl Res {
    pub const ALL: [Res; 4] = [Res::Food, Res::Wood, Res::Gold, Res::Stone];

    pub fn idx(self) -> usize {
        self as usize
    }

    pub fn name(self) -> &'static str {
        match self {
            Res::Food => "Food",
            Res::Wood => "Wood",
            Res::Gold => "Gold",
            Res::Stone => "Stone",
        }
    }

    pub fn color(self) -> Color {
        match self {
            Res::Food => Color::new(0.86, 0.36, 0.30, 1.0),
            Res::Wood => Color::new(0.42, 0.68, 0.32, 1.0),
            Res::Gold => Color::new(0.95, 0.79, 0.28, 1.0),
            Res::Stone => Color::new(0.68, 0.68, 0.66, 1.0),
        }
    }
}

// ---------------------------------------------------------------------------
// Ages
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Age {
    Dark,
    Feudal,
    Castle,
    Imperial,
}

impl Age {
    pub fn idx(self) -> usize {
        match self {
            Age::Dark => 0,
            Age::Feudal => 1,
            Age::Castle => 2,
            Age::Imperial => 3,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Age::Dark => "Dark Age",
            Age::Feudal => "Feudal Age",
            Age::Castle => "Castle Age",
            Age::Imperial => "Imperial Age",
        }
    }

    pub fn next(self) -> Option<Age> {
        match self {
            Age::Dark => Some(Age::Feudal),
            Age::Feudal => Some(Age::Castle),
            Age::Castle => Some(Age::Imperial),
            Age::Imperial => None,
        }
    }
}

// ---------------------------------------------------------------------------
// Kinds
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
pub enum Kind {
    Villager,
    Militia,
    Archer,
    Spearman,
    Knight,
    HorseArcher,
    Chariot,
    BatteringRam,
    Catapult,
    Preacher,
    Longbowman,
    AxeThrower,
    Mangudai,
    Berserker,
    TownCenter,
    House,
    Farm,
    Barracks,
    ArcheryRange,
    Stable,
    SiegeWorkshop,
    Temple,
    Blacksmith,
    Market,
    Wonder,
    WatchTower,
    Dock,
    Wall,
    Gate,
    FishingBoat,
    WarShip,
    Galleon,
    TransportShip,
    Tree,
    BerryBush,
    GoldMine,
    StoneMine,
    Fish,
    Tuna,
    /// Holy treasure: carried by a Preacher, kept in a Temple.
    Relic,
}

impl Kind {
    pub fn is_unit(self) -> bool {
        matches!(
            self,
            Kind::Villager
                | Kind::Militia
                | Kind::Archer
                | Kind::Spearman
                | Kind::Knight
                | Kind::HorseArcher
                | Kind::Chariot
                | Kind::BatteringRam
                | Kind::Catapult
                | Kind::Preacher
                | Kind::Longbowman
                | Kind::AxeThrower
                | Kind::Mangudai
                | Kind::Berserker
                | Kind::FishingBoat
                | Kind::WarShip
                | Kind::Galleon
                | Kind::TransportShip
        )
    }

    pub fn is_building(self) -> bool {
        matches!(
            self,
            Kind::TownCenter
                | Kind::House
                | Kind::Farm
                | Kind::Barracks
                | Kind::ArcheryRange
                | Kind::Stable
                | Kind::SiegeWorkshop
                | Kind::Temple
                | Kind::Blacksmith
                | Kind::Market
                | Kind::Wonder
                | Kind::WatchTower
                | Kind::Dock
                | Kind::Wall
                | Kind::Gate
        )
    }

    pub fn is_resource(self) -> bool {
        matches!(
            self,
            Kind::Tree
                | Kind::BerryBush
                | Kind::GoldMine
                | Kind::StoneMine
                | Kind::Fish
                | Kind::Tuna
        )
    }

    pub fn is_military(self) -> bool {
        matches!(
            self,
            Kind::Militia
                | Kind::Archer
                | Kind::Spearman
                | Kind::Knight
                | Kind::HorseArcher
                | Kind::Chariot
                | Kind::BatteringRam
                | Kind::Catapult
                | Kind::Longbowman
                | Kind::AxeThrower
                | Kind::Mangudai
                | Kind::Berserker
                | Kind::WarShip
                | Kind::Galleon
        )
    }

    /// Mounted units, which spearmen counter.
    pub fn is_cavalry(self) -> bool {
        matches!(
            self,
            Kind::Knight | Kind::HorseArcher | Kind::Chariot | Kind::Mangudai
        )
    }

    /// Soldiers who fight hand to hand on foot (or throw axes).
    pub fn is_infantry(self) -> bool {
        matches!(
            self,
            Kind::Militia | Kind::Spearman | Kind::Berserker | Kind::AxeThrower
        )
    }

    /// Crewed military machines (siege engines and war carriages). Unlike
    /// soldiers these are hardware, so villagers can repair them.
    pub fn is_military_vehicle(self) -> bool {
        matches!(self, Kind::Chariot | Kind::BatteringRam | Kind::Catapult)
    }

    /// Units that only travel on water.
    pub fn is_naval(self) -> bool {
        matches!(
            self,
            Kind::FishingBoat | Kind::WarShip | Kind::Galleon | Kind::TransportShip
        )
    }

    /// A ship that ferries soldiers across the water.
    pub fn is_transport(self) -> bool {
        self == Kind::TransportShip
    }

    /// Raw food in a fish shoal, if this is a water resource.
    pub fn is_fish(self) -> bool {
        matches!(self, Kind::Fish | Kind::Tuna)
    }

    /// Blocks the pathfinding grid. Gates are doorways and let everyone through
    /// unless they are locked.
    pub fn blocks(self) -> bool {
        if self == Kind::Gate {
            return false;
        }
        self.is_building() || self.is_resource()
    }

    pub fn resource(self) -> Option<Res> {
        match self {
            Kind::Tree => Some(Res::Wood),
            Kind::BerryBush => Some(Res::Food),
            Kind::GoldMine => Some(Res::Gold),
            Kind::StoneMine => Some(Res::Stone),
            Kind::Fish | Kind::Tuna => Some(Res::Food),
            Kind::Farm => Some(Res::Food),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        stats(self).name
    }
}

// ---------------------------------------------------------------------------
// Stats
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct Stats {
    pub name: &'static str,
    pub hp: f32,
    pub radius: f32,
    pub speed: f32,
    pub attack: f32,
    pub range: f32,
    pub armor: f32,
    pub interval: f32,
    pub pop: u32,
    pub foot: (i32, i32),
    pub cost: [u32; 4],
    pub build_time: f32,
    pub train_time: f32,
    pub gather: bool,
    pub military: bool,
    pub dropoff: bool,
    pub projectile: bool,
    /// Siege engine: deals heavy bonus damage to buildings.
    pub siege: bool,
    /// Soldiers this unit can carry (transport ships).
    pub capacity: u32,
    pub aggro: f32,
}

impl Default for Stats {
    fn default() -> Self {
        Self {
            name: "?",
            hp: 100.0,
            radius: 0.32,
            speed: 3.0,
            attack: 0.0,
            range: 0.5,
            armor: 0.0,
            interval: 1.0,
            pop: 1,
            foot: (1, 1),
            cost: [0; 4],
            build_time: 10.0,
            train_time: 10.0,
            gather: false,
            military: false,
            dropoff: false,
            projectile: false,
            siege: false,
            capacity: 0,
            aggro: 5.0,
        }
    }
}

pub fn stats(kind: Kind) -> Stats {
    match kind {
        Kind::Villager => Stats {
            name: "Villager",
            hp: 25.0,
            speed: 3.0,
            attack: 3.0,
            range: 0.5,
            interval: 1.5,
            cost: [50, 0, 0, 0],
            train_time: 12.0,
            gather: true,
            aggro: 2.5,
            ..Default::default()
        },
        Kind::Militia => Stats {
            name: "Militia",
            hp: 45.0,
            speed: 3.0,
            attack: 8.0,
            range: 0.6,
            armor: 1.0,
            interval: 1.2,
            cost: [60, 0, 20, 0],
            train_time: 14.0,
            military: true,
            aggro: 5.0,
            ..Default::default()
        },
        Kind::Archer => Stats {
            name: "Archer",
            hp: 30.0,
            speed: 2.8,
            attack: 6.0,
            range: 5.5,
            interval: 1.5,
            cost: [0, 30, 40, 0],
            train_time: 16.0,
            military: true,
            projectile: true,
            aggro: 6.0,
            ..Default::default()
        },
        Kind::Spearman => Stats {
            name: "Spearman",
            hp: 50.0,
            speed: 3.0,
            attack: 7.0,
            range: 0.9,
            armor: 0.5,
            interval: 1.3,
            cost: [35, 25, 0, 0],
            train_time: 13.0,
            military: true,
            aggro: 5.0,
            ..Default::default()
        },
        Kind::Knight => Stats {
            name: "Knight",
            hp: 110.0,
            speed: 4.2,
            attack: 12.0,
            range: 0.7,
            armor: 2.0,
            interval: 1.4,
            pop: 2,
            cost: [60, 0, 75, 0],
            train_time: 20.0,
            military: true,
            aggro: 6.0,
            ..Default::default()
        },
        Kind::HorseArcher => Stats {
            name: "Horse Archer",
            hp: 55.0,
            speed: 3.9,
            attack: 5.0,
            range: 5.0,
            interval: 1.7,
            cost: [40, 0, 50, 0],
            train_time: 18.0,
            military: true,
            projectile: true,
            aggro: 6.0,
            ..Default::default()
        },
        Kind::Chariot => Stats {
            name: "Horse Carriage",
            hp: 150.0,
            speed: 4.4,
            attack: 10.0,
            range: 0.75,
            armor: 1.5,
            interval: 1.5,
            pop: 2,
            cost: [50, 0, 60, 0],
            train_time: 18.0,
            military: true,
            aggro: 6.0,
            ..Default::default()
        },
        Kind::BatteringRam => Stats {
            name: "Battering Ram",
            hp: 220.0,
            radius: 0.42,
            speed: 1.6,
            attack: 16.0,
            range: 0.9,
            armor: 3.0,
            interval: 2.4,
            pop: 3,
            cost: [0, 140, 60, 0],
            train_time: 26.0,
            military: true,
            siege: true,
            aggro: 4.0,
            ..Default::default()
        },
        Kind::Catapult => Stats {
            name: "Catapult",
            hp: 90.0,
            radius: 0.40,
            speed: 1.5,
            attack: 22.0,
            range: 6.5,
            interval: 4.0,
            pop: 3,
            cost: [0, 160, 80, 0],
            train_time: 30.0,
            military: true,
            projectile: true,
            siege: true,
            aggro: 6.5,
            ..Default::default()
        },
        Kind::Preacher => Stats {
            name: "Preacher",
            hp: 40.0,
            speed: 3.0,
            // Attack is the amount healed per interval.
            attack: 10.0,
            range: 2.0,
            interval: 1.0,
            cost: [80, 0, 40, 0],
            train_time: 15.0,
            aggro: 0.0,
            ..Default::default()
        },
        Kind::Longbowman => Stats {
            name: "Longbowman",
            hp: 38.0,
            speed: 2.8,
            attack: 7.0,
            range: 8.0,
            interval: 1.5,
            cost: [0, 40, 50, 0],
            train_time: 17.0,
            military: true,
            projectile: true,
            aggro: 8.5,
            ..Default::default()
        },
        Kind::AxeThrower => Stats {
            name: "Axe Thrower",
            hp: 65.0,
            speed: 3.1,
            attack: 10.0,
            range: 3.2,
            armor: 1.0,
            interval: 1.4,
            cost: [60, 0, 35, 0],
            train_time: 16.0,
            military: true,
            projectile: true,
            aggro: 5.5,
            ..Default::default()
        },
        Kind::Mangudai => Stats {
            name: "Mangudai",
            hp: 70.0,
            speed: 4.1,
            attack: 7.0,
            range: 5.0,
            interval: 1.1,
            cost: [50, 0, 65, 0],
            train_time: 19.0,
            military: true,
            projectile: true,
            aggro: 6.0,
            ..Default::default()
        },
        Kind::Berserker => Stats {
            name: "Berserker",
            hp: 70.0,
            speed: 3.4,
            attack: 12.0,
            range: 0.6,
            armor: 1.5,
            interval: 1.1,
            cost: [70, 0, 35, 0],
            train_time: 16.0,
            military: true,
            aggro: 5.5,
            ..Default::default()
        },
        Kind::Blacksmith => Stats {
            name: "Blacksmith",
            hp: 900.0,
            radius: 1.0,
            foot: (2, 2),
            cost: [0, 150, 0, 0],
            build_time: 20.0,
            ..Default::default()
        },
        Kind::Market => Stats {
            name: "Market",
            hp: 1000.0,
            radius: 1.5,
            foot: (3, 3),
            cost: [0, 175, 0, 0],
            build_time: 25.0,
            ..Default::default()
        },
        Kind::Wonder => Stats {
            name: "Wonder",
            hp: 4800.0,
            radius: 2.0,
            foot: (4, 4),
            cost: [0, 1000, 1000, 500],
            build_time: 150.0,
            ..Default::default()
        },
        Kind::Relic => Stats {
            name: "Relic",
            ..Default::default()
        },
        Kind::TownCenter => Stats {
            name: "Town Center",
            hp: 2400.0,
            radius: 1.5,
            attack: 5.0,
            range: 7.0,
            interval: 2.0,
            foot: (3, 3),
            cost: [0, 275, 0, 0],
            build_time: 60.0,
            dropoff: true,
            projectile: true,
            ..Default::default()
        },
        Kind::House => Stats {
            name: "House",
            hp: 550.0,
            radius: 1.0,
            foot: (2, 2),
            cost: [0, 30, 0, 0],
            build_time: 10.0,
            ..Default::default()
        },
        Kind::Farm => Stats {
            name: "Farm",
            hp: 350.0,
            radius: 1.0,
            foot: (2, 2),
            cost: [0, 60, 0, 0],
            build_time: 10.0,
            ..Default::default()
        },
        Kind::Barracks => Stats {
            name: "Barracks",
            hp: 1200.0,
            radius: 1.5,
            foot: (3, 3),
            cost: [0, 175, 0, 0],
            build_time: 25.0,
            ..Default::default()
        },
        Kind::ArcheryRange => Stats {
            name: "Archery Range",
            hp: 1000.0,
            radius: 1.5,
            foot: (3, 3),
            cost: [0, 175, 0, 0],
            build_time: 25.0,
            ..Default::default()
        },
        Kind::Stable => Stats {
            name: "Stable",
            hp: 1100.0,
            radius: 1.5,
            foot: (3, 3),
            cost: [0, 175, 0, 0],
            build_time: 25.0,
            ..Default::default()
        },
        Kind::SiegeWorkshop => Stats {
            name: "Siege Workshop",
            hp: 1300.0,
            radius: 1.5,
            foot: (3, 3),
            cost: [0, 200, 0, 0],
            build_time: 30.0,
            ..Default::default()
        },
        Kind::Temple => Stats {
            name: "Temple",
            hp: 1400.0,
            radius: 1.5,
            foot: (3, 3),
            cost: [0, 175, 0, 0],
            build_time: 25.0,
            ..Default::default()
        },
        Kind::WatchTower => Stats {
            name: "Watch Tower",
            hp: 700.0,
            radius: 1.0,
            attack: 6.0,
            range: 7.0,
            interval: 2.0,
            foot: (2, 2),
            cost: [0, 100, 0, 50],
            build_time: 20.0,
            projectile: true,
            ..Default::default()
        },
        Kind::Dock => Stats {
            name: "Dock",
            hp: 1100.0,
            radius: 1.5,
            foot: (3, 3),
            cost: [0, 150, 0, 0],
            build_time: 25.0,
            dropoff: true,
            ..Default::default()
        },
        Kind::Wall => Stats {
            name: "Wall",
            hp: 350.0,
            radius: 0.55,
            foot: (1, 1),
            cost: [0, 6, 0, 0],
            build_time: 4.0,
            ..Default::default()
        },
        Kind::Gate => Stats {
            name: "Gate",
            hp: 300.0,
            radius: 0.55,
            foot: (1, 1),
            cost: [0, 10, 0, 0],
            build_time: 5.0,
            ..Default::default()
        },
        Kind::FishingBoat => Stats {
            name: "Fishing Boat",
            hp: 90.0,
            radius: 0.42,
            speed: 2.4,
            cost: [0, 75, 0, 0],
            train_time: 12.0,
            gather: true,
            aggro: 1.0,
            ..Default::default()
        },
        Kind::WarShip => Stats {
            name: "War Galley",
            hp: 240.0,
            radius: 0.62,
            speed: 2.6,
            attack: 7.0,
            range: 6.0,
            interval: 1.6,
            cost: [0, 120, 40, 0],
            train_time: 18.0,
            military: true,
            projectile: true,
            aggro: 6.0,
            ..Default::default()
        },
        Kind::Galleon => Stats {
            name: "War Galleon",
            hp: 520.0,
            radius: 1.05,
            speed: 2.2,
            attack: 20.0,
            range: 8.0,
            armor: 2.0,
            interval: 2.0,
            pop: 3,
            cost: [0, 220, 120, 0],
            train_time: 32.0,
            military: true,
            projectile: true,
            aggro: 8.0,
            ..Default::default()
        },
        Kind::TransportShip => Stats {
            name: "Transport Ship",
            hp: 220.0,
            radius: 0.7,
            speed: 2.8,
            armor: 1.0,
            cost: [0, 100, 0, 0],
            train_time: 16.0,
            capacity: 10,
            aggro: 0.0,
            ..Default::default()
        },
        Kind::Tree => Stats {
            name: "Tree",
            hp: 999.0,
            foot: (1, 1),
            ..Default::default()
        },
        Kind::BerryBush => Stats {
            name: "Berry Bush",
            hp: 999.0,
            foot: (1, 1),
            ..Default::default()
        },
        Kind::GoldMine => Stats {
            name: "Gold Mine",
            hp: 999.0,
            foot: (1, 1),
            ..Default::default()
        },
        Kind::StoneMine => Stats {
            name: "Stone Mine",
            hp: 999.0,
            foot: (1, 1),
            ..Default::default()
        },
        Kind::Fish => Stats {
            name: "Fish Shoal",
            hp: 999.0,
            foot: (1, 1),
            ..Default::default()
        },
        Kind::Tuna => Stats {
            name: "Tuna Shoal",
            hp: 999.0,
            foot: (1, 1),
            ..Default::default()
        },
    }
}

pub fn resource_amount(kind: Kind) -> u32 {
    match kind {
        Kind::Tree => 100,
        Kind::BerryBush => 125,
        Kind::GoldMine => 200,
        Kind::StoneMine => 150,
        Kind::Fish => 120,
        Kind::Tuna => 260,
        // Farms are effectively unlimited: one field feeds a villager for a
        // whole match, like reseeding in the classics.
        Kind::Farm => 60_000,
        _ => 0,
    }
}

// ---------------------------------------------------------------------------
// Tasks
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum TaskKind {
    Idle,
    Move,
    Gather,
    Return,
    Build,
    Repair,
    Attack,
    AttackMove,
    Heal,
    /// Channel a Preacher's power to turn an enemy unit to our side.
    Convert,
    /// Preacher: pick up a relic, or bring the carried one to a Temple.
    Relic,
    /// Walk to a friendly transport and go aboard.
    Board,
    /// Sail to a shore and put the passengers on land.
    Unload,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Task {
    pub kind: TaskKind,
    pub target: Option<u32>,
    pub dest: Vec2,
}

impl Task {
    pub fn idle() -> Self {
        Self {
            kind: TaskKind::Idle,
            target: None,
            dest: Vec2::ZERO,
        }
    }

    pub fn moving(dest: Vec2) -> Self {
        Self {
            kind: TaskKind::Move,
            target: None,
            dest,
        }
    }

    pub fn gather(target: u32) -> Self {
        Self {
            kind: TaskKind::Gather,
            target: Some(target),
            dest: Vec2::ZERO,
        }
    }

    /// Drop off the load, remembering the node to go back to.
    pub fn returning(from: Option<u32>) -> Self {
        Self {
            kind: TaskKind::Return,
            target: from,
            dest: Vec2::ZERO,
        }
    }

    pub fn building(target: u32) -> Self {
        Self {
            kind: TaskKind::Build,
            target: Some(target),
            dest: Vec2::ZERO,
        }
    }

    pub fn repairing(target: u32) -> Self {
        Self {
            kind: TaskKind::Repair,
            target: Some(target),
            dest: Vec2::ZERO,
        }
    }

    pub fn attacking(target: u32) -> Self {
        Self {
            kind: TaskKind::Attack,
            target: Some(target),
            dest: Vec2::ZERO,
        }
    }

    pub fn attack_moving(dest: Vec2) -> Self {
        Self {
            kind: TaskKind::AttackMove,
            target: None,
            dest,
        }
    }

    pub fn healing(target: u32) -> Self {
        Self {
            kind: TaskKind::Heal,
            target: Some(target),
            dest: Vec2::ZERO,
        }
    }

    pub fn converting(target: u32) -> Self {
        Self {
            kind: TaskKind::Convert,
            target: Some(target),
            dest: Vec2::ZERO,
        }
    }

    pub fn relic(target: u32) -> Self {
        Self {
            kind: TaskKind::Relic,
            target: Some(target),
            dest: Vec2::ZERO,
        }
    }

    pub fn boarding(target: u32) -> Self {
        Self {
            kind: TaskKind::Board,
            target: Some(target),
            dest: Vec2::ZERO,
        }
    }

    pub fn unloading(dest: Vec2) -> Self {
        Self {
            kind: TaskKind::Unload,
            target: None,
            dest,
        }
    }
}

impl Default for Task {
    fn default() -> Self {
        Self::idle()
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct QueueItem {
    pub kind: Kind,
    pub remaining: f32,
    pub total: f32,
}

// ---------------------------------------------------------------------------
// Entity
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entity {
    pub id: u32,
    pub kind: Kind,
    pub owner: Option<u32>,
    pub pos: Vec2,

    pub hp: f32,
    pub max_hp: f32,
    pub atk: f32,

    pub task: Task,
    pub path: Vec<Vec2>,
    pub path_i: usize,

    pub cooldown: f32,
    pub carry: u32,
    pub carry_res: Option<Res>,
    pub amount: u32,
    /// When set, this unit is aboard that transport ship (or this relic is
    /// held by that Preacher or Temple) and is kept out of the world (no
    /// movement, combat, rendering or selection).
    #[serde(default)]
    pub aboard: Option<u32>,
    /// For a transport: the ids of the units it is carrying.
    #[serde(default)]
    pub passengers: Vec<u32>,
    pub build_progress: f32,
    /// A locked Gate is shut to everyone, its owner included.
    #[serde(default)]
    pub locked: bool,
    /// Conversion channel progress for a Preacher (seconds accumulated).
    #[serde(default)]
    pub convert_progress: f32,
    /// Seconds until this Preacher can convert again.
    #[serde(default)]
    pub convert_cooldown: f32,
    /// Fractional resources owed for repairs done since the last payment,
    /// one accumulator per resource.
    #[serde(default, deserialize_with = "deserialize_repair_debt")]
    pub repair_debt: [f32; 4],
    pub queue: Vec<QueueItem>,
    /// Pending foundations a villager was told to build after its current one.
    #[serde(default)]
    pub build_queue: Vec<u32>,
    pub rally: Vec2,

    pub dead: bool,
    pub gather_timer: f32,
    pub stuck_timer: f32,
    pub last_goal: Vec2,
    pub anim: f32,
    /// Heading as an angle in world space (0 = +x). Only affects drawing.
    #[serde(default)]
    pub facing: f32,
    pub acquire_timer: f32,
    pub attacked_timer: f32,
}

impl Entity {
    pub fn new(id: u32, kind: Kind, owner: Option<u32>, pos: Vec2) -> Self {
        let s = stats(kind);
        let amount = resource_amount(kind);
        Self {
            id,
            kind,
            owner,
            pos,
            hp: s.hp,
            max_hp: s.hp,
            atk: s.attack,
            task: Task::idle(),
            path: Vec::new(),
            path_i: 0,
            cooldown: 0.0,
            carry: 0,
            carry_res: None,
            amount,
            aboard: None,
            passengers: Vec::new(),
            build_progress: 1.0,
            locked: false,
            convert_progress: 0.0,
            convert_cooldown: 0.0,
            repair_debt: [0.0; 4],
            queue: Vec::new(),
            build_queue: Vec::new(),
            rally: pos,
            dead: false,
            gather_timer: 0.0,
            stuck_timer: 0.0,
            last_goal: pos,
            anim: 0.0,
            facing: 0.0,
            acquire_timer: 0.0,
            attacked_timer: 0.0,
        }
    }

    pub fn is_foundation(&self) -> bool {
        self.kind.is_building() && self.build_progress < 1.0
    }

    /// Unit vector toward the next path waypoint, if the entity is walking.
    pub fn path_dir(&self) -> Option<Vec2> {
        let target = *self.path.get(self.path_i)?;
        let d = target - self.pos;
        if d.length_squared() > 0.0001 {
            Some(d.normalize())
        } else {
            None
        }
    }

    pub fn footprint_min(&self) -> Vec2 {
        let (w, h) = stats(self.kind).foot;
        self.pos - vec2(w as f32 / 2.0, h as f32 / 2.0)
    }

    pub fn footprint_max(&self) -> Vec2 {
        let (w, h) = stats(self.kind).foot;
        self.pos + vec2(w as f32 / 2.0, h as f32 / 2.0)
    }

    /// Distance from a point to this entity's footprint rectangle.
    pub fn dist_to(&self, p: Vec2) -> f32 {
        if !self.kind.is_building() && !self.is_foundation() {
            return p.distance(self.pos);
        }
        let min = self.footprint_min();
        let max = self.footprint_max();
        let q = vec2(p.x.clamp(min.x, max.x), p.y.clamp(min.y, max.y));
        p.distance(q)
    }

    pub fn hp_frac(&self) -> f32 {
        if self.max_hp <= 0.0 {
            0.0
        } else {
            (self.hp / self.max_hp).clamp(0.0, 1.0)
        }
    }

    pub fn is_complete_building(&self) -> bool {
        self.kind.is_building() && self.build_progress >= 1.0
    }

    /// Finished buildings and military vehicles can be mended by villagers.
    pub fn is_repairable(&self) -> bool {
        self.is_complete_building() || self.kind.is_military_vehicle()
    }
}

/// Repair debt used to be a single wood accumulator; accept both the old
/// scalar (from existing save games) and the current per-resource array.
fn deserialize_repair_debt<'de, D>(d: D) -> Result<[f32; 4], D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum RepairDebt {
        Legacy(f32),
        Current([f32; 4]),
    }
    Ok(match RepairDebt::deserialize(d)? {
        RepairDebt::Legacy(v) => [v, 0.0, 0.0, 0.0],
        RepairDebt::Current(v) => v,
    })
}
