//! Player state: resources, age progression and colour.

use macroquad::prelude::*;

use crate::entity::{Age, Res};

#[derive(Clone, Debug)]
pub struct Player {
    pub id: u32,
    pub color: Color,
    pub resources: [u32; 4],
    pub age: Age,
    pub age_target: Option<Age>,
    pub age_elapsed: f32,
    pub age_total: f32,
    pub is_ai: bool,
}

impl Player {
    pub fn new(id: u32, color: Color, is_ai: bool) -> Self {
        Self {
            id,
            color,
            resources: [200, 200, 100, 100],
            age: Age::Dark,
            age_target: None,
            age_elapsed: 0.0,
            age_total: 0.0,
            is_ai,
        }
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
