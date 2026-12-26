//! Irregular but well shaped grid.
//!
//! A hexagon of triangles is randomly paired into quads, everything is
//! subdivided once so that only quads remain, and the result is relaxed until
//! the quads are close to squares. A buildable *cell* is the area around one
//! grid vertex; its outline runs through the centres of the surrounding quads.
//! As every quad has four vertices, exactly four cells meet at every corner.

use crate::Rng;
use glam::{vec2, Vec2};
use std::collections::HashMap;

pub const NONE: u32 = u32::MAX;
/// Changing the seed or radius changes cell numbering and breaks old saves.
const SEED: u32 = 20_261_226;
const RADIUS: i32 = 26;
const SIDE: f32 = 2.15;
const RELAX_STEPS: usize = 60;
const BUCKET: f32 = 2.0;
pub const CHUNK: f32 = 8.0;

pub struct Cell {
    pub center: Vec2,
    /// Corner ids, counter clockwise in the (x, z) plane.
    pub corners: Vec<u32>,
    /// `nbrs[i]` lies across the side `corners[i] .. corners[i + 1]`.
    pub nbrs: Vec<u32>,
    pub chunk: u32,
}

pub struct Corner {
    pub pos: Vec2,
    /// Cells around the corner in order, `NONE` outside of the playable area.
    pub cells: [u32; 4],
    /// Corner on the other end of the side separating `cells[j]` and `cells[j + 1]`.
    pub adj: [u32; 4],
    /// Unit normal of that side, pointing from `cells[j]` to `cells[j + 1]`.
    pub nrm: [Vec2; 4],
}

pub struct Grid {
    pub cells: Vec<Cell>,
    pub corners: Vec<Corner>,
    pub chunk_cells: Vec<Vec<u32>>,
    pub chunk_corners: Vec<Vec<u32>>,
    pub chunk_center: Vec<Vec2>,
    pub radius: f32,
    buckets: HashMap<(i32, i32), Vec<u32>>,
}

impl Default for Grid {
    fn default() -> Self {
        Self::new()
    }
}

impl Grid {
    pub fn new() -> Self {
        let mut rng = Rng(SEED);
        let (mut pts, quads, border) = quads(&mut rng);
        relax(&mut pts, &quads, &border);
        build(pts, quads, border)
    }

    pub fn cell_at(&self, p: Vec2) -> Option<u32> {
        let k = bucket(p);
        let list = self.buckets.get(&k)?;
        list.iter().copied().find(|&c| self.contains(c, p))
    }

    fn contains(&self, c: u32, p: Vec2) -> bool {
        let cs = &self.cells[c as usize].corners;
        (0..cs.len()).all(|i| {
            let a = self.corners[cs[i] as usize].pos;
            let b = self.corners[cs[(i + 1) % cs.len()] as usize].pos;
            (b - a).perp_dot(p - a) >= -1e-5
        })
    }

    /// Cells up to `rings` steps away, the start cell included.
    pub fn around(&self, c: u32, rings: usize) -> Vec<u32> {
        let mut out = vec![c];
        let mut from = 0;
        for _ in 0..rings {
            let to = out.len();
            for i in from..to {
                let cell = &self.cells[out[i] as usize];
                // Go through corners, so that diagonal cells count as neighbours.
                for &k in &cell.corners {
                    for n in self.corners[k as usize].cells {
                        if n != NONE && !out.contains(&n) {
                            out.push(n);
                        }
                    }
                }
            }
            from = to;
        }
        out
    }
}

fn bucket(p: Vec2) -> (i32, i32) {
    ((p.x / BUCKET).floor() as i32, (p.y / BUCKET).floor() as i32)
}

type Quads = Vec<[u32; 4]>;

fn quads(rng: &mut Rng) -> (Vec<Vec2>, Quads, Vec<bool>) {
    let mut pts = Vec::new();
    let mut id = HashMap::new();
    let r = RADIUS;
    for q in -r..=r {
        for s in (-r).max(-q - r)..=r.min(-q + r) {
            id.insert((q, s), pts.len() as u32);
            pts.push(vec2(
                SIDE * (q as f32 + s as f32 * 0.5),
                SIDE * s as f32 * 0.866_025_4,
            ));
        }
    }
    let mut tris: Vec<[u32; 3]> = Vec::new();
    for q in -r..=r {
        for s in -r..=r {
            let get = |a: i32, b: i32| id.get(&(a, b)).copied();
            if let (Some(a), Some(b), Some(c)) = (get(q, s), get(q + 1, s), get(q, s + 1)) {
                tris.push([a, b, c]);
            }
            if let (Some(a), Some(b), Some(c)) = (get(q + 1, s), get(q + 1, s + 1), get(q, s + 1)) {
                tris.push([a, b, c]);
            }
        }
    }
    let key = |a: u32, b: u32| (a.min(b), a.max(b));
    let mut edges: Vec<((u32, u32), usize, usize)> = Vec::new();
    let mut seen: HashMap<(u32, u32), usize> = HashMap::new();
    for (t, v) in tris.iter().enumerate() {
        for i in 0..3 {
            let k = key(v[i], v[(i + 1) % 3]);
            match seen.get(&k) {
                Some(&o) => edges.push((k, o, t)),
                None => {
                    seen.insert(k, t);
                }
            }
        }
    }
    let border_edges: Vec<(u32, u32)> = {
        let inner: std::collections::HashSet<_> = edges.iter().map(|e| e.0).collect();
        let mut v: Vec<_> = seen.keys().copied().filter(|k| !inner.contains(k)).collect();
        v.sort_unstable();
        v
    };
    for i in (1..edges.len()).rev() {
        edges.swap(i, rng.below(i + 1));
    }

    let mut used = vec![false; tris.len()];
    let mut faces: Vec<Vec<u32>> = Vec::new();
    for ((a, b), t0, t1) in edges {
        if used[t0] || used[t1] {
            continue;
        }
        used[t0] = true;
        used[t1] = true;
        // Rotate the first triangle so that the shared edge comes last.
        let v = tris[t0];
        let k = (0..3).find(|&k| v[k] != a && v[k] != b).unwrap();
        let far = *tris[t1].iter().find(|&&x| x != a && x != b).unwrap();
        faces.push(vec![v[k], v[(k + 1) % 3], far, v[(k + 2) % 3]]);
    }
    for (t, v) in tris.iter().enumerate() {
        if !used[t] {
            faces.push(v.to_vec());
        }
    }

    let mut border = vec![false; pts.len()];
    let mut mids: HashMap<(u32, u32), u32> = HashMap::new();
    let mut out = Vec::new();
    for f in &faces {
        let n = f.len();
        let mid = f.iter().fold(Vec2::ZERO, |s, &i| s + pts[i as usize]) / n as f32;
        let center = pts.len() as u32;
        pts.push(mid);
        border.push(false);
        let m: Vec<u32> = (0..n)
            .map(|i| {
                let (a, b) = (f[i], f[(i + 1) % n]);
                *mids.entry(key(a, b)).or_insert_with(|| {
                    pts.push((pts[a as usize] + pts[b as usize]) * 0.5);
                    border.push(false);
                    pts.len() as u32 - 1
                })
            })
            .collect();
        for i in 0..n {
            out.push([f[i], m[i], center, m[(i + n - 1) % n]]);
        }
    }
    for (a, b) in border_edges {
        border[a as usize] = true;
        border[b as usize] = true;
        border[mids[&(a, b)] as usize] = true;
    }
    (pts, out, border)
}

/// Pulls every quad towards the square that fits it best.
fn relax(pts: &mut [Vec2], quads: &Quads, border: &[bool]) {
    let mut sum = vec![Vec2::ZERO; pts.len()];
    let mut count = vec![0f32; pts.len()];
    for q in quads {
        for &v in q {
            count[v as usize] += 1.0;
        }
    }
    let half = SIDE * 0.5 * 0.707;
    for _ in 0..RELAX_STEPS {
        sum.iter_mut().for_each(|s| *s = Vec2::ZERO);
        for q in quads {
            let p = q.map(|i| pts[i as usize]);
            let c = (p[0] + p[1] + p[2] + p[3]) * 0.25;
            // Rotate every corner back by its quarter turns and average.
            let d = p.map(|v| v - c);
            let mut a = d[0] - d[1].perp() - d[2] + d[3].perp();
            a = a.normalize_or(Vec2::X) * (a.length() * 0.25 * 0.6 + half * 0.4 * 0.93);
            let t = [a, a.perp(), -a, -a.perp()];
            for k in 0..4 {
                sum[q[k] as usize] += c + t[k];
            }
        }
        for i in 0..pts.len() {
            if !border[i] {
                pts[i] = pts[i].lerp(sum[i] / count[i], 0.5);
            }
        }
    }
}

fn build(pts: Vec<Vec2>, quads: Quads, border: Vec<bool>) -> Grid {
    let mut ids = vec![NONE; pts.len()];
    let mut n = 0;
    for i in 0..pts.len() {
        if !border[i] {
            ids[i] = n;
            n += 1;
        }
    }
    let mut across: HashMap<(u32, u32), u32> = HashMap::new();
    let mut fan: Vec<Vec<(u32, u32, u32)>> = vec![Vec::new(); pts.len()];
    for (qi, q) in quads.iter().enumerate() {
        for k in 0..4 {
            let (v, next, prev) = (q[k], q[(k + 1) % 4], q[(k + 3) % 4]);
            across.insert((v, next), qi as u32);
            fan[v as usize].push((next, prev, qi as u32));
        }
    }
    let center = |q: &[u32; 4]| q.iter().fold(Vec2::ZERO, |s, &i| s + pts[i as usize]) * 0.25;
    let corners: Vec<Corner> = quads
        .iter()
        .map(|q| {
            let pos = center(q);
            let mut adj = [NONE; 4];
            let mut nrm = [Vec2::ZERO; 4];
            for j in 0..4 {
                let (a, b) = (q[j], q[(j + 1) % 4]);
                let towards = pts[b as usize] - pts[a as usize];
                nrm[j] = towards.normalize_or_zero();
                if let Some(&o) = across.get(&(b, a)) {
                    adj[j] = o;
                    let p = (center(&quads[o as usize]) - pos).perp().normalize_or_zero();
                    nrm[j] = if p.dot(towards) < 0.0 { -p } else { p };
                }
            }
            Corner { pos, cells: q.map(|v| ids[v as usize]), adj, nrm }
        })
        .collect();

    let mut chunk_ids: HashMap<(i32, i32), u32> = HashMap::new();
    let mut grid = Grid {
        cells: Vec::with_capacity(n as usize),
        corners,
        chunk_cells: Vec::new(),
        chunk_corners: Vec::new(),
        chunk_center: Vec::new(),
        radius: RADIUS as f32 * SIDE,
        buckets: HashMap::new(),
    };
    for v in 0..pts.len() {
        if border[v] {
            continue;
        }
        let f = &fan[v];
        let mut cs = Vec::with_capacity(f.len());
        let mut nb = Vec::with_capacity(f.len());
        let mut cur = f[0];
        for _ in 0..f.len() {
            cs.push(cur.2);
            nb.push(ids[cur.1 as usize]);
            cur = *f.iter().find(|x| x.0 == cur.1).unwrap();
        }
        let c = cs.iter().fold(Vec2::ZERO, |s, &i| s + grid.corners[i as usize].pos) / cs.len() as f32;
        let ck = ((c.x / CHUNK).floor() as i32, (c.y / CHUNK).floor() as i32);
        let chunk = *chunk_ids.entry(ck).or_insert_with(|| {
            grid.chunk_cells.push(Vec::new());
            grid.chunk_corners.push(Vec::new());
            grid.chunk_center.push((vec2(ck.0 as f32, ck.1 as f32) + 0.5) * CHUNK);
            grid.chunk_cells.len() as u32 - 1
        });
        let id = grid.cells.len() as u32;
        grid.chunk_cells[chunk as usize].push(id);
        let (mut lo, mut hi) = (Vec2::MAX, Vec2::MIN);
        for &k in &cs {
            lo = lo.min(grid.corners[k as usize].pos);
            hi = hi.max(grid.corners[k as usize].pos);
        }
        let (b0, b1) = (bucket(lo), bucket(hi));
        for x in b0.0..=b1.0 {
            for y in b0.1..=b1.1 {
                grid.buckets.entry((x, y)).or_default().push(id);
            }
        }
        grid.cells.push(Cell { center: c, corners: cs, nbrs: nb, chunk });
    }
    for (i, k) in grid.corners.iter().enumerate() {
        if let Some(&c) = k.cells.iter().find(|&&c| c != NONE) {
            grid.chunk_corners[grid.cells[c as usize].chunk as usize].push(i as u32);
        }
    }
    grid
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn topology_is_consistent() {
        let g = Grid::new();
        assert!(g.cells.len() > 5000, "{}", g.cells.len());
        for (i, c) in g.cells.iter().enumerate() {
            let n = c.corners.len();
            assert!((3..=8).contains(&n));
            assert_eq!(g.cell_at(c.center), Some(i as u32));
            for s in 0..n {
                let o = c.nbrs[s];
                if o != NONE {
                    // The neighbour has the same side, in the opposite direction.
                    let (a, b) = (c.corners[s], c.corners[(s + 1) % n]);
                    let oc = &g.cells[o as usize];
                    let t = oc.nbrs.iter().position(|&x| x == i as u32).unwrap();
                    assert_eq!(oc.corners[t], b);
                    assert_eq!(oc.corners[(t + 1) % oc.corners.len()], a);
                }
            }
        }
    }

    #[test]
    fn cells_have_similar_sizes() {
        let g = Grid::new();
        for c in &g.cells {
            for (i, &k) in c.corners.iter().enumerate() {
                let a = g.corners[k as usize].pos;
                let b = g.corners[c.corners[(i + 1) % c.corners.len()] as usize].pos;
                assert!((0.25..2.5).contains(&a.distance(b)), "{}", a.distance(b));
            }
        }
    }
}
