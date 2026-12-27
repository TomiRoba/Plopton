//! The tutorial: what blocks can turn into, and which block to place next.
//!
//! Lessons are not scripted for a particular town. [`next`] tries small plans
//! around the last edited cell on a copy of the town and suggests the first
//! missing block of the plan which needs the least work.

use crate::grid::{Grid, NONE};
use crate::mesh::{Builder, Landmark};
use crate::town::{Town, LEVELS};
use glam::Vec2;

/// In the order in which they are taught.
pub const ISLAND: u8 = 0;
pub const HOUSE: u8 = 1;
pub const REMOVE: u8 = 2;
pub const LOOK: u8 = 3;
pub const TOWER: u8 = 4;
pub const LONG: u8 = 5;
pub const ROW: u8 = 6;
pub const STILTS: u8 = 7;
pub const BRIDGE: u8 = 8;
pub const TERRACE: u8 = 9;
pub const GARDEN: u8 = 10;
/// The tutorial ends here, the rest is for discovering.
pub const LIGHTHOUSE: u8 = 11;
pub const WINDMILL: u8 = 12;
pub const MARKET: u8 = 13;
pub const PIER: u8 = 14;
pub const FOOTBRIDGE: u8 = 15;
pub const COUNT: u8 = 16;

type Block = (u32, i32);

/// Bit mask of everything the blocks of one cell have become.
fn forms(g: &Grid, t: &Town, c: u32) -> u32 {
    let b = Builder::new(g, t);
    let nbrs = &g.cells[c as usize].nbrs;
    let mut m = 0;
    let mut found = |lesson: u8, yes: bool| m |= u32::from(yes) << lesson;
    found(ISLAND, t.solid(c, 0));
    found(HOUSE, t.solid(c, 1));
    found(GARDEN, t.garden[c as usize]);
    match b.landmark(c) {
        Some(Landmark::Lighthouse) => found(LIGHTHOUSE, true),
        Some(Landmark::Windmill) => found(WINDMILL, true),
        None => {}
    }
    found(MARKET, b.market(c));
    found(PIER, b.pier(c));
    let high = nbrs.iter().map(|&n| t.top(n)).max().unwrap_or(0);
    found(FOOTBRIDGE, (2..=high).any(|l| b.bridge(c, l).is_some()));
    for l in 1..=t.top(c) {
        if !t.solid(c, l) {
            continue;
        }
        let v = t.get(c, l);
        let pitched = b.pitched(c, l);
        found(TOWER, pitched && l >= 4 && nbrs.iter().all(|&n| !t.solid(n, l)));
        found(LONG, pitched && nbrs.iter().any(|&n| t.get(n, l) == v && b.pitched(n, l)));
        found(ROW, nbrs.iter().any(|&n| t.solid(n, l) && t.get(n, l) != v));
        found(TERRACE, b.terrace(c, l));
        if !t.solid(c, l - 1) {
            found(STILTS, true);
            let held = |i: usize| t.solid(nbrs[i], l) && t.solid(nbrs[i], l - 1);
            found(BRIDGE, opposite(nbrs.len()).any(|(i, j)| held(i) && held(j)));
        }
    }
    m
}

/// Pairs of sides which do not touch each other.
fn opposite(n: usize) -> impl Iterator<Item = (usize, usize)> {
    (0..n).flat_map(move |i| (i + 2..n).map(move |j| (i, j))).filter(move |&(i, j)| i + n - j > 1)
}

/// Everything that exists at or next to an edited cell.
pub fn around(g: &Grid, t: &Town, c: u32) -> u32 {
    let mut m = g.around(c, 2).into_iter().map(|c| forms(g, t, c)).fold(0, |a, b| a | b);
    if t.garden.iter().any(|&x| x) {
        m |= 1 << GARDEN;
    }
    m
}

/// Ways to get the result of a lesson at cell `c`, blocks in building order.
fn plans(g: &Grid, t: &Town, lesson: u8, c: u32) -> Vec<Vec<Block>> {
    let nbrs = &g.cells[c as usize].nbrs;
    if nbrs.contains(&NONE) {
        return Vec::new();
    }
    let column = |c: u32, top: i32| (0..=top).map(move |l| (c, l));
    match lesson {
        ISLAND => vec![vec![(c, 0)]],
        HOUSE => vec![column(c, 1).collect()],
        TOWER => vec![column(c, 4).collect()],
        LONG | ROW => nbrs.iter().map(|&n| column(c, 1).chain(column(n, 1)).collect()).collect(),
        STILTS if !t.solid(c, 1) => nbrs.iter().map(|&n| column(n, 2).chain([(c, 2)]).collect()).collect(),
        BRIDGE if !t.solid(c, 1) => opposite(nbrs.len())
            .map(|(i, j)| column(nbrs[i], 2).chain(column(nbrs[j], 2)).chain([(c, 2)]).collect())
            .collect(),
        TERRACE if !t.solid(c, 2) && nbrs.len() > 3 => (0..nbrs.len())
            .map(|i| column(c, 1).chain(column(nbrs[i], 2)).chain(column(nbrs[(i + 1) % nbrs.len()], 2)).collect())
            .collect(),
        // Between only three houses the roofs would hide the garden.
        GARDEN if !t.solid(c, 1) && nbrs.len() > 3 => {
            vec![[(c, 0)].into_iter().chain(nbrs.iter().map(|&n| (n, 0))).chain(nbrs.iter().map(|&n| (n, 1))).collect()]
        }
        LIGHTHOUSE => vec![column(c, 5).collect()],
        WINDMILL => vec![nbrs.iter().map(|&n| (n, 0)).chain(column(c, 3)).collect()],
        MARKET => {
            let far = g.around(c, 2).into_iter().filter(|n| *n != c && !nbrs.contains(n));
            let square = || [(c, 0)].into_iter().chain(nbrs.iter().map(|&n| (n, 0)));
            far.map(|n| square().chain(column(n, 1)).collect()).collect()
        }
        PIER => nbrs.iter().map(|&n| column(n, 1).chain([(c, 0)]).collect()).collect(),
        FOOTBRIDGE if nbrs.len() == 4 => {
            (0..2).map(|i| column(nbrs[i], 3).chain(column(nbrs[i + 2], 3)).collect()).collect()
        }
        _ => Vec::new(),
    }
}

/// The next block to place for a lesson, `side` points towards the camera.
pub fn next(g: &Grid, t: &Town, lesson: u8, focus: u32, color: u8, side: Vec2) -> Option<Block> {
    let mut copy = t.copy();
    let origin = g.cells[focus as usize].center;
    let mut best: (f32, Option<Block>) = (f32::MAX, None);
    for c in g.around(focus, 5) {
        let away = g.cells[c as usize].center - origin;
        for plan in plans(g, t, lesson, c) {
            let missing: Vec<Block> = plan.into_iter().filter(|&(c, l)| !t.solid(c, l)).collect();
            let score = missing.len() as f32 * 3.0 + away.length() - 0.6 * away.dot(side);
            if missing.is_empty() || score >= best.0 {
                continue;
            }
            debug_assert!(missing.iter().all(|b| b.1 < LEVELS as i32));
            for &(c, l) in &missing {
                copy.set(c, l, color);
            }
            if lesson == GARDEN {
                copy.update_gardens(g);
            }
            if forms(g, &copy, c) >> lesson & 1 == 1 {
                best = (score, Some(missing[0]));
            }
            for &(c, l) in &missing {
                copy.set(c, l, 0);
            }
        }
    }
    best.1
}
