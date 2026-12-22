//! Finds ways around things on a level floor.

use std::{
    cmp::Reverse,
    collections::{BinaryHeap, VecDeque},
};

use glam::{IVec2, Vec2, Vec3};

use crate::plugins::{Solids, Walker};

/// Costs of a straight and a diagonal step. Whole numbers close to 1 : √2.
const STRAIGHT: u32 = 10;
const DIAGONAL: u32 = 14;

const NEIGHBOURS: [IVec2; 8] = [
    IVec2::new(1, 0),
    IVec2::new(-1, 0),
    IVec2::new(0, 1),
    IVec2::new(0, -1),
    IVec2::new(1, 1),
    IVec2::new(1, -1),
    IVec2::new(-1, 1),
    IVec2::new(-1, -1),
];

/// A floor divided into squares, and which of them someone can walk to.
pub struct Paths {
    /// Middle of the first square.
    corner: Vec3,
    cell: f32,
    size: IVec2,
    free: Vec<bool>,
}

impl Paths {
    /// Tries out where `walker` fits between two corners of the floor. Squares with sides of `cell`
    /// that can't be reached from `inside` don't count. Things that appear later are not seen.
    pub fn new(
        solids: &Solids,
        walker: &Walker,
        corners: (Vec3, Vec3),
        cell: f32,
        inside: Vec3,
    ) -> Self {
        let min = corners.0.min(corners.1).with_y(inside.y);
        let steps = ((corners.0 - corners.1).abs() / cell).ceil();
        let size = IVec2::new(steps.x as i32 + 1, steps.z as i32 + 1);
        let mut paths = Self {
            corner: min,
            cell,
            size,
            free: Vec::new(),
        };
        paths.free = (0..size.x * size.y)
            .map(|index| {
                let place = paths.middle(IVec2::new(index % size.x, index / size.x));
                solids.is_free(walker, place)
            })
            .collect();
        paths.keep_reachable(inside);
        paths
    }

    fn keep_reachable(&mut self, inside: Vec3) {
        let mut reached = vec![false; self.free.len()];
        let mut waiting: VecDeque<_> = self.nearest_free(inside).into_iter().collect();
        while let Some(cell) = waiting.pop_front() {
            if !std::mem::replace(&mut reached[self.index(cell)], true) {
                waiting.extend(self.steps(cell).map(|(next, _)| next));
            }
        }
        self.free = reached;
    }

    /// The way from one place to another, without the start. If there is something at the goal, it
    /// ends as close to it as possible. Empty if there is nowhere to go.
    pub fn find(&self, from: Vec3, to: Vec3) -> Vec<Vec3> {
        let (Some(start), Some(goal)) = (self.nearest_free(from), self.nearest_free(to)) else {
            return Vec::new();
        };
        let cells = self.search(start, goal);
        let mut points: Vec<_> = cells.into_iter().map(|cell| self.middle(cell)).collect();
        // Ends exactly where it was asked to, not in the middle of a square.
        if self.is_free(to) {
            points.push(to.with_y(self.corner.y));
        }
        self.straighten(from.with_y(self.corner.y), &points)
    }

    /// The free place nearest to this one.
    pub fn nearest(&self, place: Vec3) -> Option<Vec3> {
        match self.is_free(place) {
            true => Some(place.with_y(self.corner.y)),
            false => self.nearest_free(place).map(|cell| self.middle(cell)),
        }
    }

    pub fn is_free(&self, place: Vec3) -> bool {
        self.contains(self.cell_at(place))
    }

    /// A*: always goes on from the square with the lowest sum of the way so far and the shortest
    /// way that could still be left. So it heads for the goal, and only spreads out where something
    /// is in the way. The first way found is the shortest, because the guess is never too high.
    fn search(&self, start: IVec2, goal: IVec2) -> Vec<IVec2> {
        let left = |cell: IVec2| {
            let apart = (goal - cell).abs();
            let diagonal = apart.min_element() as u32;
            diagonal * DIAGONAL + (apart.max_element() as u32 - diagonal) * STRAIGHT
        };
        let mut costs = vec![u32::MAX; self.free.len()];
        let mut came_from = vec![start; self.free.len()];
        let mut open = BinaryHeap::from([Reverse((left(start), self.index(start)))]);
        costs[self.index(start)] = 0;
        while let Some(Reverse((guess, index))) = open.pop() {
            let cell = IVec2::new(index as i32 % self.size.x, index as i32 / self.size.x);
            if cell == goal {
                break;
            }
            if guess > costs[index] + left(cell) {
                // A shorter way here has been found since.
                continue;
            }
            for (next, step) in self.steps(cell) {
                let (cost, next_index) = (costs[index] + step, self.index(next));
                if cost < costs[next_index] {
                    costs[next_index] = cost;
                    came_from[next_index] = cell;
                    open.push(Reverse((cost + left(next), next_index)));
                }
            }
        }
        let mut way = vec![goal];
        while way[way.len() - 1] != start {
            way.push(came_from[self.index(way[way.len() - 1])]);
        }
        way.reverse();
        way
    }

    /// Leaves out every point that can be skipped by walking straight ahead, like pulling a string
    /// tight. Squares alone would only allow eight directions.
    fn straighten(&self, from: Vec3, points: &[Vec3]) -> Vec<Vec3> {
        let mut way = Vec::new();
        let (mut now, mut next) = (from, 0);
        while next < points.len() {
            let ahead = (next + 1..points.len()).rev();
            let furthest = ahead.clone().find(|&i| self.is_clear(now, points[i]));
            next = furthest.unwrap_or(next);
            now = points[next];
            way.push(now);
            next += 1;
        }
        way
    }

    fn is_clear(&self, from: Vec3, to: Vec3) -> bool {
        let steps = (from.distance(to) / self.cell * 4.0).ceil().max(1.0) as u32;
        (0..=steps).all(|step| self.is_free(from.lerp(to, step as f32 / steps as f32)))
    }

    /// Free neighbours and what it costs to go there. A diagonal step needs both corners free.
    fn steps(&self, cell: IVec2) -> impl Iterator<Item = (IVec2, u32)> {
        NEIGHBOURS.into_iter().filter_map(move |step| {
            let sides = [IVec2::new(step.x, 0), IVec2::new(0, step.y), step];
            let free = sides.iter().all(|side| self.contains_or_same(cell, *side));
            let cost = if step.x != 0 && step.y != 0 {
                DIAGONAL
            } else {
                STRAIGHT
            };
            free.then_some((cell + step, cost))
        })
    }

    fn contains_or_same(&self, cell: IVec2, side: IVec2) -> bool {
        side == IVec2::ZERO || self.contains(cell + side)
    }

    fn contains(&self, cell: IVec2) -> bool {
        let inside = cell.cmpge(IVec2::ZERO).all() && cell.cmplt(self.size).all();
        inside && self.free[self.index(cell)]
    }

    fn nearest_free(&self, place: Vec3) -> Option<IVec2> {
        let here = self.cell_at(place);
        if self.contains(here) {
            return Some(here);
        }
        let target = Vec2::new(place.x, place.z);
        let cells = (0..self.free.len()).filter(|&index| self.free[index]);
        let cells = cells.map(|i| IVec2::new(i as i32 % self.size.x, i as i32 / self.size.x));
        let distance = |cell: &IVec2| {
            let middle = self.middle(*cell);
            Vec2::new(middle.x, middle.z).distance_squared(target)
        };
        cells.min_by(|a, b| distance(a).total_cmp(&distance(b)))
    }

    fn index(&self, cell: IVec2) -> usize {
        (cell.y * self.size.x + cell.x) as usize
    }

    fn cell_at(&self, place: Vec3) -> IVec2 {
        let cell = ((place - self.corner) / self.cell).round();
        IVec2::new(cell.x as i32, cell.z as i32)
    }

    fn middle(&self, cell: IVec2) -> Vec3 {
        self.corner + Vec3::new(cell.x as f32, 0.0, cell.y as f32) * self.cell
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Squares of one unit. `#` is something in the way.
    fn floor(rows: [&str; 5]) -> Paths {
        let mut paths = Paths {
            corner: Vec3::ZERO,
            cell: 1.0,
            size: IVec2::new(rows[0].len() as i32, 5),
            free: rows.concat().chars().map(|c| c != '#').collect(),
        };
        paths.keep_reachable(Vec3::ZERO);
        paths
    }

    fn at(x: f32, z: f32) -> Vec3 {
        Vec3::new(x, 0.0, z)
    }

    const ROOM: [&str; 5] = [
        "......#.", //
        "..##..#.", "...#..#.", "...#..#.", "...#....",
    ];

    #[test]
    fn paths_lead_around_things_by_the_shortest_way() {
        let paths = floor(ROOM);
        let way = paths.find(at(2.0, 3.0), at(4.2, 3.0));
        let mut before = at(2.0, 3.0);
        for point in &way {
            assert!(paths.is_clear(before, *point), "{before} to {point}");
            before = *point;
        }
        assert_eq!(before, at(4.2, 3.0));
        let length = std::iter::once(&at(2.0, 3.0))
            .chain(&way)
            .zip(&way)
            .map(|(a, b)| a.distance(*b))
            .sum::<f32>();
        assert!((7.0..9.5).contains(&length), "{length} {way:?}");
        // Nothing in between: one straight line, in any direction.
        assert_eq!(paths.find(at(0.0, 0.0), at(1.0, 4.0)), [at(1.0, 4.0)]);
    }

    #[test]
    fn a_goal_that_is_taken_or_cut_off_is_approached() {
        let paths = floor(ROOM);
        assert_eq!(paths.find(at(0.0, 2.0), at(3.0, 2.2)), [at(2.0, 2.0)]);
        let shut = floor(["...#....", "...#....", "...#....", "...#....", "...#...."]);
        assert_eq!(shut.find(at(0.0, 2.0), at(6.0, 2.0)), [at(2.0, 2.0)]);
        assert_eq!(shut.nearest(at(5.0, 1.0)), Some(at(2.0, 1.0)));
        let full = floor(["###"; 5]);
        assert!(full.find(at(0.0, 0.0), at(1.0, 1.0)).is_empty());
    }
}
