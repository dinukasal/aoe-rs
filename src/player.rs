//! Player state: resources and age progression.

use serde::{Deserialize, Serialize};

use crate::entity::{Age, Kind, Res, stats};

/// A people with its own bonuses and one unit nobody else can train.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Civ {
    Britons,
    Franks,
    Mongols,
    Vikings,
}

impl Civ {
    pub const ALL: [Civ; 4] = [Civ::Britons, Civ::Franks, Civ::Mongols, Civ::Vikings];

    pub fn name(self) -> &'static str {
        match self {
            Civ::Britons => "Britons",
            Civ::Franks => "Franks",
            Civ::Mongols => "Mongols",
            Civ::Vikings => "Vikings",
        }
    }

    pub fn desc(self) -> &'static str {
        match self {
            Civ::Britons => "Archers hit harder, Town Centers cost half. Unique: Longbowman",
            Civ::Franks => "Tougher cavalry, farms cost half. Unique: Axe Thrower",
            Civ::Mongols => "Faster cavalry, 100 extra food. Unique: Mangudai",
            Civ::Vikings => "Tougher infantry, cheaper ships. Unique: Berserker",
        }
    }

    /// The unique unit and the building that trains it from the Castle Age.
    pub fn unique(self) -> (Kind, Kind) {
        match self {
            Civ::Britons => (Kind::Longbowman, Kind::ArcheryRange),
            Civ::Franks => (Kind::AxeThrower, Kind::Barracks),
            Civ::Mongols => (Kind::Mangudai, Kind::ArcheryRange),
            Civ::Vikings => (Kind::Berserker, Kind::Barracks),
        }
    }
}

/// Improvements researched at the Blacksmith and the Market.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Tech {
    Weapons,
    Arrows,
    Armour,
    Carts,
}

impl Tech {
    pub const MAX_LEVEL: u8 = 3;
    pub const TIME: f32 = 25.0;

    pub fn name(self) -> &'static str {
        match self {
            Tech::Weapons => "Weapons",
            Tech::Arrows => "Arrows",
            Tech::Armour => "Armour",
            Tech::Carts => "Carts",
        }
    }

    pub fn effect(self) -> &'static str {
        match self {
            Tech::Weapons => "+1 melee attack",
            Tech::Arrows => "+1 arrow attack",
            Tech::Armour => "+1 soldier armour",
            Tech::Carts => "villagers carry 4 more",
        }
    }

    pub fn building(self) -> Kind {
        match self {
            Tech::Carts => Kind::Market,
            _ => Kind::Blacksmith,
        }
    }

    /// Cost of going from `level` to the next one.
    pub fn cost(self, level: u8) -> [u32; 4] {
        let k = level as u32 + 1;
        match self {
            Tech::Weapons => [100 * k, 0, 50 * k, 0],
            Tech::Arrows => [0, 80 * k, 60 * k, 0],
            Tech::Armour => [120 * k, 0, 60 * k, 0],
            Tech::Carts => [75 * k, 100 * k, 0, 0],
        }
    }
}

/// Starting Market price: gold for 100 of a resource, before the fee.
const PRICE: u32 = 100;
/// Resources change hands in lots of this size.
pub const TRADE_LOT: u32 = 100;

fn start_prices() -> [u32; 4] {
    [PRICE; 4]
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Player {
    pub id: u32,
    pub resources: [u32; 4],
    pub age: Age,
    pub age_target: Option<Age>,
    pub age_elapsed: f32,
    pub age_total: f32,
    pub is_ai: bool,
    /// None in the campaign (and old saves), where nobody has bonuses.
    #[serde(default)]
    pub civ: Option<Civ>,
    #[serde(default)]
    pub tech: [u8; 4],
    /// Research under way and the seconds left.
    #[serde(default)]
    pub research: Option<(Tech, f32)>,
    #[serde(default = "start_prices")]
    pub prices: [u32; 4],
    /// Seconds this player's Wonder has stood.
    #[serde(default)]
    pub wonder_time: f32,
    /// Seconds this player has held every relic.
    #[serde(default)]
    pub relic_time: f32,
}

impl Player {
    pub fn new(id: u32, is_ai: bool) -> Self {
        Self {
            id,
            resources: [200, 200, 100, 100],
            age: Age::Dark,
            age_target: None,
            age_elapsed: 0.0,
            age_total: 0.0,
            is_ai,
            civ: None,
            tech: [0; 4],
            research: None,
            prices: start_prices(),
            wonder_time: 0.0,
            relic_time: 0.0,
        }
    }

    pub fn level(&self, tech: Tech) -> u8 {
        self.tech[tech as usize]
    }

    /// What this player pays, after their people's discounts.
    pub fn cost(&self, kind: Kind) -> [u32; 4] {
        let percent = match (self.civ, kind) {
            (Some(Civ::Britons), Kind::TownCenter) => 50,
            (Some(Civ::Franks), Kind::Farm) => 50,
            (Some(Civ::Vikings), k) if k.is_naval() => 80,
            _ => 100,
        };
        stats(kind).cost.map(|c| c * percent / 100)
    }

    pub fn hp_bonus(&self, kind: Kind) -> f32 {
        match self.civ {
            Some(Civ::Franks) if kind.is_cavalry() => 1.2,
            Some(Civ::Vikings) if kind.is_infantry() => 1.2,
            _ => 1.0,
        }
    }

    pub fn speed_bonus(&self, kind: Kind) -> f32 {
        match self.civ {
            Some(Civ::Mongols) if kind.is_cavalry() => 1.15,
            _ => 1.0,
        }
    }

    /// Extra attack from the people's bonus and Blacksmith research.
    pub fn attack_bonus(&self, kind: Kind) -> f32 {
        let s = stats(kind);
        if !s.military && !kind.is_building() {
            return 0.0;
        }
        let longbows = matches!(kind, Kind::Archer | Kind::Longbowman);
        let civ = if self.civ == Some(Civ::Britons) && longbows { 2.0 } else { 0.0 };
        civ + self.level(if s.projectile { Tech::Arrows } else { Tech::Weapons }) as f32
    }

    pub fn armour_bonus(&self, kind: Kind) -> f32 {
        if stats(kind).military { self.level(Tech::Armour) as f32 } else { 0.0 }
    }

    /// Gold to buy one lot, and gold earned for selling one.
    pub fn buy_price(&self, res: Res) -> u32 {
        self.prices[res.idx()] * 13 / 10
    }

    pub fn sell_price(&self, res: Res) -> u32 {
        self.prices[res.idx()] * 7 / 10
    }

    /// Swaps one lot of a resource for gold; each trade moves the price.
    pub fn trade(&mut self, res: Res, buy: bool) -> bool {
        let i = res.idx();
        let mut lot = [0; 4];
        if res == Res::Gold {
            return false;
        } else if buy {
            lot[Res::Gold.idx()] = self.buy_price(res);
        } else {
            lot[i] = TRADE_LOT;
        }
        if !self.pay(&lot) {
            return false;
        }
        if buy {
            self.add(res, TRADE_LOT);
            self.prices[i] = (self.prices[i] + 5).min(300);
        } else {
            self.add(Res::Gold, self.sell_price(res));
            self.prices[i] = (self.prices[i] - 5).max(25);
        }
        true
    }

    pub fn amount(&self, res: Res) -> u32 {
        self.resources[res.idx()]
    }

    pub fn can_afford(&self, cost: &[u32; 4]) -> bool {
        (0..4).all(|i| self.resources[i] >= cost[i])
    }

    pub fn pay(&mut self, cost: &[u32; 4]) -> bool {
        if !self.can_afford(cost) {
            return false;
        }
        for i in 0..4 {
            self.resources[i] -= cost[i];
        }
        true
    }

    pub fn add(&mut self, res: Res, n: u32) {
        self.resources[res.idx()] = self.resources[res.idx()].saturating_add(n);
    }

    /// Cost and target of the next age advancement.
    pub fn next_age(&self) -> Option<([u32; 4], Age)> {
        let target = self.age.next()?;
        let cost = match target {
            Age::Feudal => [400, 0, 0, 0],
            Age::Castle => [600, 0, 150, 0],
            Age::Imperial => [900, 0, 500, 0],
            Age::Dark => return None,
        };
        Some((cost, target))
    }
}
