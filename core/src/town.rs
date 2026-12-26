//! Town contents: a stack of coloured blocks on every cell.

use crate::grid::{Grid, NONE};

/// Level 0 is the stone ground, everything above are houses.
pub const LEVELS: usize = 40;
pub const COLORS: usize = 15;
const MAGIC: &[u8; 4] = b"TWN1";
const MAX_GARDEN: usize = 24;
const MAX_UNDO: usize = 2000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edit {
    pub cell: u32,
    pub level: u8,
    pub old: u8,
    pub new: u8,
}

pub struct Town {
    /// `0` is empty, otherwise colour + 1.
    blocks: Vec<u8>,
    pub garden: Vec<bool>,
    pub count: usize,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
}

impl Town {
    pub fn new(cells: usize) -> Self {
        Town {
            blocks: vec![0; cells * LEVELS],
            garden: vec![false; cells],
            count: 0,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    /// Same blocks without the undo history.
    pub fn copy(&self) -> Self {
        Town { blocks: self.blocks.clone(), garden: self.garden.clone(), count: self.count, undo: Vec::new(), redo: Vec::new() }
    }

    pub fn get(&self, cell: u32, level: i32) -> u8 {
        if cell == NONE || level < 0 || level >= LEVELS as i32 {
            return 0;
        }
        self.blocks[cell as usize * LEVELS + level as usize]
    }

    pub fn solid(&self, cell: u32, level: i32) -> bool {
        self.get(cell, level) != 0
    }

    fn put(&mut self, e: Edit) {
        let b = &mut self.blocks[e.cell as usize * LEVELS + e.level as usize];
        self.count = self.count + usize::from(e.new != 0) - usize::from(*b != 0);
        *b = e.new;
    }

    /// Changes one block and records it for undo.
    pub fn set(&mut self, cell: u32, level: i32, value: u8) -> Option<Edit> {
        if cell == NONE || !(0..LEVELS as i32).contains(&level) {
            return None;
        }
        let old = self.get(cell, level);
        if old == value {
            return None;
        }
        let e = Edit { cell, level: level as u8, old, new: value };
        self.put(e);
        self.redo.clear();
        if self.undo.len() == MAX_UNDO {
            self.undo.remove(0);
        }
        self.undo.push(e);
        Some(e)
    }

    pub fn undo(&mut self) -> Option<Edit> {
        let e = self.undo.pop()?;
        self.redo.push(e);
        let r = Edit { old: e.new, new: e.old, ..e };
        self.put(r);
        Some(r)
    }

    pub fn redo(&mut self) -> Option<Edit> {
        let e = self.redo.pop()?;
        self.undo.push(e);
        self.put(e);
        Some(e)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Open ground that is fully enclosed by houses turns into a garden.
    /// Returns the cells that changed.
    pub fn update_gardens(&mut self, g: &Grid) -> Vec<u32> {
        let n = g.cells.len();
        let mut next = vec![false; n];
        let mut seen = vec![false; n];
        let mut region = Vec::new();
        for start in 0..n as u32 {
            if seen[start as usize] || !self.solid(start, 0) || self.solid(start, 1) {
                continue;
            }
            region.clear();
            region.push(start);
            seen[start as usize] = true;
            let mut closed = true;
            let mut i = 0;
            while i < region.len() {
                for &o in &g.cells[region[i] as usize].nbrs {
                    if self.solid(o, 1) {
                        continue;
                    }
                    if !self.solid(o, 0) {
                        closed = false;
                    } else if !seen[o as usize] {
                        seen[o as usize] = true;
                        region.push(o);
                    }
                }
                i += 1;
            }
            if closed && region.len() <= MAX_GARDEN {
                region.iter().for_each(|&c| next[c as usize] = true);
            }
        }
        let changed = (0..n as u32)
            .filter(|&c| next[c as usize] != self.garden[c as usize])
            .collect();
        self.garden = next;
        changed
    }

    /// Compact save: for every used cell its index delta and run length coded levels.
    pub fn save(&self) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        let mut last = 0;
        for (c, col) in self.blocks.chunks(LEVELS).enumerate() {
            let Some(top) = col.iter().rposition(|&b| b != 0) else { continue };
            varint(&mut out, (c - last) as u32 + 1);
            last = c;
            let mut i = 0;
            while i <= top {
                let run = col[i..=top].iter().take_while(|&&b| b == col[i]).count().min(15);
                out.push((run as u8) << 4 | col[i]);
                i += run;
            }
            out.push(0);
        }
        varint(&mut out, 0);
        let sum = checksum(&out);
        out.extend_from_slice(&sum.to_le_bytes());
        out
    }

    /// Loads a save into an empty town; `None` if the data is damaged.
    pub fn load(cells: usize, data: &[u8]) -> Option<Town> {
        let (body, sum) = data.split_at_checked(data.len().checked_sub(4)?)?;
        if checksum(body).to_le_bytes() != sum || !body.starts_with(MAGIC) {
            return None;
        }
        let mut t = Town::new(cells);
        let mut it = body[4..].iter().copied();
        let mut c = 0usize;
        loop {
            let d = read_varint(&mut it)? as usize;
            if d == 0 {
                return Some(t);
            }
            c = c.checked_add(d - 1)?;
            if c >= cells {
                return None;
            }
            let mut l = 0;
            loop {
                let b = it.next()?;
                if b == 0 {
                    break;
                }
                for _ in 0..b >> 4 {
                    if l >= LEVELS || (b & 15) as usize > COLORS {
                        return None;
                    }
                    t.blocks[c * LEVELS + l] = b & 15;
                    t.count += usize::from(b & 15 != 0);
                    l += 1;
                }
            }
        }
    }

    pub fn top(&self, cell: u32) -> i32 {
        (0..LEVELS as i32).rev().find(|&l| self.solid(cell, l)).unwrap_or(-1)
    }
}

fn varint(out: &mut Vec<u8>, mut v: u32) {
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn read_varint(it: &mut impl Iterator<Item = u8>) -> Option<u32> {
    let mut v = 0;
    for shift in [0, 7, 14, 21] {
        let b = it.next()?;
        v |= u32::from(b & 0x7f) << shift;
        if b & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

fn checksum(d: &[u8]) -> u32 {
    d.iter().fold(0x811C_9DC5, |h, &b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193))
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Text form of a save, short enough to paste into a chat.
pub fn to_code(data: &[u8]) -> String {
    let mut s = String::with_capacity(data.len() * 4 / 3 + 3);
    for c in data.chunks(3) {
        let v = c.iter().enumerate().fold(0u32, |v, (i, &b)| v | u32::from(b) << (16 - 8 * i));
        for i in 0..=c.len() {
            s.push(B64[(v >> (18 - 6 * i)) as usize & 63] as char);
        }
    }
    s
}

pub fn from_code(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut acc, mut bits) = (0u32, 0);
    for ch in s.bytes().filter(|b| !b.is_ascii_whitespace()) {
        acc = acc << 6 | B64.iter().position(|&b| b == ch)? as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rng;

    fn random(cells: usize) -> Town {
        let mut t = Town::new(cells);
        let mut r = Rng(5);
        for _ in 0..3000 {
            t.set(r.below(cells) as u32, r.below(LEVELS) as i32, r.below(COLORS + 1) as u8);
        }
        t
    }

    #[test]
    fn save_and_code_round_trip() {
        let t = random(9000);
        let data = from_code(&to_code(&t.save())).unwrap();
        let u = Town::load(9000, &data).unwrap();
        assert!(t.blocks == u.blocks);
        assert_eq!(t.count, u.count);
        assert_eq!(t.count, t.blocks.iter().filter(|&&b| b != 0).count());
    }

    #[test]
    fn damaged_saves_are_rejected() {
        let mut d = random(500).save();
        assert!(Town::load(400, &d).is_none());
        d[20] ^= 1;
        assert!(Town::load(500, &d).is_none());
        for n in 0..12 {
            assert!(Town::load(500, &d[..n]).is_none());
        }
    }

    #[test]
    fn undo_restores_everything() {
        let mut t = Town::new(10);
        t.set(1, 0, 3);
        t.set(1, 1, 4);
        t.set(1, 1, 0);
        while t.undo().is_some() {}
        assert_eq!(t.count, 0);
        while t.redo().is_some() {}
        assert_eq!((t.get(1, 0), t.get(1, 1)), (3, 0));
    }

    #[test]
    fn enclosed_ground_becomes_a_garden() {
        let g = Grid::new();
        let mut t = Town::new(g.cells.len());
        let mid = g.cell_at(glam::Vec2::ZERO).unwrap();
        for c in g.around(mid, 1) {
            t.set(c, 0, 1);
            if c != mid {
                t.set(c, 1, 1);
            }
        }
        assert_eq!(t.update_gardens(&g), vec![mid]);
        t.set(g.cells[mid as usize].nbrs[0], 1, 0);
        assert_eq!(t.update_gardens(&g), vec![mid]);
        assert!(!t.garden[mid as usize]);
    }
}
