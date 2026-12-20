//! Tile map and A* pathfinding on the isometric grid.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use macroquad::prelude::*;
use serde::{Deserialize, Serialize};

use crate::util::{MAP_H, MAP_W};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Terrain {
    Grass,
    Dirt,
    Water,
}

#[derive(Serialize, Deserialize)]
pub struct GameMap {
    pub w: i32,
    pub h: i32,
    pub terrain: Vec<Terrain>,
}

const NEIGHBORS: [(i32, i32); 8] = [
    (1, 0),
    (-1, 0),
    (0, 1),
    (0, -1),
    (1, 1),
    (1, -1),
    (-1, 1),
    (-1, -1),
];

impl GameMap {
    pub fn new() -> Self {
        Self {
            w: MAP_W,
            h: MAP_H,
            terrain: vec![Terrain::Grass; (MAP_W * MAP_H) as usize],
        }
    }

    pub fn idx(&self, x: i32, y: i32) -> usize {
        (y * self.w + x) as usize
    }

    pub fn in_bounds(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && x < self.w && y < self.h
    }

    pub fn get(&self, x: i32, y: i32) -> Terrain {
        if self.in_bounds(x, y) {
            self.terrain[self.idx(x, y)]
        } else {
            Terrain::Water
        }
    }

    pub fn set(&mut self, x: i32, y: i32, t: Terrain) {
        if self.in_bounds(x, y) {
            let i = self.idx(x, y);
            self.terrain[i] = t;
        }
    }

    /// Water blocks movement regardless of entities.
    pub fn base_blocked(&self) -> Vec<bool> {
        self.terrain.iter().map(|t| *t == Terrain::Water).collect()
    }

    pub fn walkable(&self, blocked: &[bool], x: i32, y: i32) -> bool {
        self.in_bounds(x, y) && !blocked[self.idx(x, y)]
    }

    /// A* with 8-directional movement (no corner cutting).
    /// Returns world-space waypoints (tile centres), excluding the start tile.
    pub fn find_path(
        &self,
        blocked: &[bool],
        start: (i32, i32),
        goal: (i32, i32),
    ) -> Option<Vec<Vec2>> {
        if !self.in_bounds(start.0, start.1) || !self.in_bounds(goal.0, goal.1) {
            return None;
        }
        if self.is_blocked(blocked, goal.0, goal.1) {
            return None;
        }
        if start == goal {
            return Some(Vec::new());
        }
        let n = (self.w * self.h) as usize;
        let start_i = self.idx(start.0, start.1);
        let goal_i = self.idx(goal.0, goal.1);

        let mut g_score = vec![i32::MAX; n];
        let mut came = vec![-1i32; n];
        let mut closed = vec![false; n];
        let mut heap: BinaryHeap<(Reverse<i32>, usize)> = BinaryHeap::new();

        g_score[start_i] = 0;
        heap.push((Reverse(heuristic(start, goal)), start_i));

        while let Some((Reverse(_), cur)) = heap.pop() {
            if cur == goal_i {
                // Reconstruct.
                let mut tiles = Vec::new();
                let mut c = cur as i32;
                while c != -1 {
                    let x = c % self.w;
                    let y = c / self.w;
                    tiles.push((x, y));
                    c = came[c as usize];
                }
                tiles.reverse();
                let smoothed = self.smooth(blocked, &tiles);
                return Some(
                    smoothed
                        .into_iter()
                        .map(|(x, y)| vec2(x as f32 + 0.5, y as f32 + 0.5))
                        .collect(),
                );
            }
            if closed[cur] {
                continue;
            }
            closed[cur] = true;

            let cx = (cur as i32) % self.w;
            let cy = (cur as i32) / self.w;
            for (dx, dy) in NEIGHBORS {
                let nx = cx + dx;
                let ny = cy + dy;
                if !self.walkable(blocked, nx, ny) {
                    continue;
                }
                if dx != 0 && dy != 0 {
                    // Don't squeeze diagonally between two blocked tiles.
                    if !self.walkable(blocked, cx + dx, cy) || !self.walkable(blocked, cx, cy + dy)
                    {
                        continue;
                    }
                }
                let ni = self.idx(nx, ny);
                let step = if dx != 0 && dy != 0 { 14 } else { 10 };
                let tentative = g_score[cur] + step;
                if tentative < g_score[ni] {
                    g_score[ni] = tentative;
                    came[ni] = cur as i32;
                    let f = tentative + heuristic((nx, ny), goal);
                    heap.push((Reverse(f), ni));
                }
            }
        }
        None
    }

    fn is_blocked(&self, blocked: &[bool], x: i32, y: i32) -> bool {
        !self.in_bounds(x, y) || blocked[self.idx(x, y)]
    }

    /// String-pulling: keep only waypoints needed to stay on walkable ground.
    fn smooth(&self, blocked: &[bool], tiles: &[(i32, i32)]) -> Vec<(i32, i32)> {
        if tiles.len() <= 2 {
            return tiles[1..].to_vec();
        }
        let mut out = Vec::new();
        let mut cur = 0usize;
        while cur < tiles.len() - 1 {
            let mut best = cur + 1;
            let mut k = cur + 2;
            while k < tiles.len() {
                if self.line_clear(blocked, tiles[cur], tiles[k]) {
                    best = k;
                    k += 1;
                } else {
                    break;
                }
            }
            out.push(tiles[best]);
            cur = best;
        }
        out
    }

    /// True if a straight line between two tiles only crosses walkable tiles.
    pub fn line_clear(&self, blocked: &[bool], a: (i32, i32), b: (i32, i32)) -> bool {
        let mut x = a.0;
        let mut y = a.1;
        let dx = (b.0 - a.0).abs();
        let dy = (b.1 - a.1).abs();
        let sx = if a.0 < b.0 { 1 } else { -1 };
        let sy = if a.1 < b.1 { 1 } else { -1 };
        let mut err = dx - dy;
        loop {
            if !self.walkable(blocked, x, y) {
                return false;
            }
            if (x, y) == b {
                return true;
            }
            let e2 = 2 * err;
            let mut stepped_x = false;
            let mut stepped_y = false;
            if e2 > -dy {
                err -= dy;
                x += sx;
                stepped_x = true;
            }
            if e2 < dx {
                err += dx;
                y += sy;
                stepped_y = true;
            }
            if stepped_x
                && stepped_y
                && (!self.walkable(blocked, x, y - sy) || !self.walkable(blocked, x - sx, y))
            {
                return false;
            }
        }
    }

    /// Best walkable tile on the ring around a rectangle (inclusive min, exclusive max).
    pub fn nearest_walkable_around(
        &self,
        blocked: &[bool],
        min: (i32, i32),
        max: (i32, i32),
        from: Vec2,
    ) -> Option<(i32, i32)> {
        let mut best: Option<((i32, i32), f32)> = None;
        for y in (min.1 - 1)..=(max.1) {
            for x in (min.0 - 1)..=(max.0) {
                let inside = x >= min.0 && x < max.0 && y >= min.1 && y < max.1;
                if inside || !self.walkable(blocked, x, y) {
                    continue;
                }
                let c = vec2(x as f32 + 0.5, y as f32 + 0.5);
                let d = c.distance_squared(from);
                if best.map_or(true, |(_, bd)| d < bd) {
                    best = Some(((x, y), d));
                }
            }
        }
        best.map(|(t, _)| t)
    }
}

impl Default for GameMap {
    fn default() -> Self {
        Self::new()
    }
}

fn heuristic(a: (i32, i32), b: (i32, i32)) -> i32 {
    let dx = (a.0 - b.0).abs();
    let dy = (a.1 - b.1).abs();
    let min = dx.min(dy);
    let max = dx.max(dy);
    14 * min + 10 * (max - min)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn straight_path_is_found() {
        let m = GameMap::new();
        let blocked = m.base_blocked();
        let p = m.find_path(&blocked, (0, 0), (10, 10)).unwrap();
        assert!(!p.is_empty());
        let last = *p.last().unwrap();
        assert_eq!(last, vec2(10.5, 10.5));
    }

    #[test]
    fn path_goes_around_wall() {
        let m = GameMap::new();
        let mut blocked = m.base_blocked();
        for y in 20..=40 {
            blocked[m.idx(32, y)] = true;
        }
        let p = m.find_path(&blocked, (28, 30), (36, 30)).unwrap();
        // Must end on the right side and never cross the wall.
        let last = *p.last().unwrap();
        assert!(last.x > 32.0);
        for w in &p {
            let (x, y) = (w.x.floor() as i32, w.y.floor() as i32);
            assert!(
                !(x == 32 && (20..=40).contains(&y)),
                "path crossed the wall"
            );
        }
    }

    #[test]
    fn unreachable_goal_returns_none() {
        let m = GameMap::new();
        let mut blocked = m.base_blocked();
        for y in 0..MAP_H {
            blocked[m.idx(32, y)] = true;
        }
        assert!(m.find_path(&blocked, (28, 30), (36, 30)).is_none());
    }

    #[test]
    fn nearest_walkable_around_rect() {
        let m = GameMap::new();
        let mut blocked = m.base_blocked();
        for y in 10..13 {
            for x in 10..13 {
                blocked[m.idx(x, y)] = true;
            }
        }
        let t = m
            .nearest_walkable_around(&blocked, (10, 10), (13, 13), vec2(11.0, 11.0))
            .unwrap();
        assert!(!(t.0 >= 10 && t.0 < 13 && t.1 >= 10 && t.1 < 13));
    }
}
