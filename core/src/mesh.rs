//! Turns blocks into architecture.
//!
//! Nothing here is a prefabricated model: every wall, roof, arch or garden is
//! derived from the neighbourhood of a block, with [`hash`] picking variations.
//! Geometry goes to one of two layers: `base` is always drawn and casts
//! shadows, `detail` holds small things which are skipped far from the camera.

use crate::grid::{Grid, NONE};
use crate::hash;
use crate::town::{Town, COLORS, LEVELS};
use glam::{vec2, vec3, Vec2, Vec3};

/// Height of the ground above the water.
pub const GROUND: f32 = 0.32;
/// Height of one storey.
pub const STOREY: f32 = 0.86;
const SEABED: f32 = -0.6;
const ROOF: f32 = 0.56;

/// Edits change geometry at most this many rings away.
pub const REACH: usize = 3;

/// Surface kinds, stored in the fourth component of the normal.
pub mod mat {
    pub const PLAIN: i8 = 0;
    pub const ROOF: i8 = 1;
    pub const GLASS: i8 = 2;
    pub const LEAF: i8 = 3;
    pub const LAMP: i8 = 4;
    pub const BOAT: i8 = 5;
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub nrm: [i8; 4],
    pub col: [u8; 4],
}

pub type Rgb = [f32; 3];

/// Wall and roof colour of each palette entry.
pub const PALETTE: [(u32, u32); COLORS] = [
    (0xE4573D, 0x9C4A3C),
    (0xF08A3C, 0xB4553A),
    (0xF6BE4B, 0xC96F3B),
    (0xF3E08A, 0xC4663F),
    (0xB9CF63, 0x7F6A3F),
    (0x74B266, 0x4F6B4A),
    (0x4FA48B, 0x3C5F63),
    (0x6CC3C9, 0x4A7387),
    (0x5C9CD6, 0x4A5F8C),
    (0x5670B8, 0x3F4A73),
    (0x9A7BC0, 0x5D4F7C),
    (0xE58FA8, 0x9A5068),
    (0xF4EFE4, 0xC2583F),
    (0xB9A48C, 0x6F5B4E),
    (0x68666E, 0x43434C),
];

pub fn rgb(v: u32) -> Rgb {
    [16, 8, 0].map(|s| (v >> s & 255) as f32 / 255.0)
}

fn mul(c: Rgb, k: f32) -> Rgb {
    c.map(|x| x * k)
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

const STONE: Rgb = [0.70, 0.67, 0.62];
const STONE_LIGHT: Rgb = [0.83, 0.80, 0.74];
const COBBLE: Rgb = [0.78, 0.73, 0.65];
const WOOD: Rgb = [0.47, 0.34, 0.25];
const FRAME: Rgb = [0.96, 0.94, 0.89];
const GLASS: Rgb = [0.20, 0.27, 0.36];
const GRASS: Rgb = [0.53, 0.71, 0.33];
const IRON: Rgb = [0.24, 0.25, 0.29];

/// Vertices and 16 bit indices, split into parts to stay below 65536 vertices.
#[derive(Default)]
pub struct Layer {
    pub parts: Vec<(Vec<Vertex>, Vec<u16>)>,
}

impl Layer {
    fn room(&mut self, n: usize) -> &mut (Vec<Vertex>, Vec<u16>) {
        if self.parts.last().map_or(true, |p| p.0.len() + n > 65_535) {
            self.parts.push(Default::default());
        }
        self.parts.last_mut().unwrap()
    }

    /// Flat polygon, counter clockwise when seen from the front.
    pub fn poly<const N: usize>(&mut self, p: [Vec3; N], col: [Rgb; N], m: i8) {
        let n = (p[1] - p[0]).cross(p[N - 1] - p[0]).normalize_or(Vec3::Y);
        let (v, idx) = self.room(N);
        let b = v.len() as u16;
        for i in 0..N {
            v.push(vertex(p[i], n, col[i], m));
        }
        for i in 1..N as u16 - 1 {
            idx.extend([b, b + i, b + i + 1]);
        }
    }

    fn flat<const N: usize>(&mut self, p: [Vec3; N], col: Rgb) {
        self.poly(p, [col; N], mat::PLAIN);
    }

    pub fn vertices(&self) -> usize {
        self.parts.iter().map(|p| p.0.len()).sum()
    }
}

pub fn vertex(p: Vec3, n: Vec3, c: Rgb, m: i8) -> Vertex {
    let n = n * 127.0;
    let c = c.map(|x| (x * 255.0).clamp(0.0, 255.0) as u8);
    Vertex { pos: p.to_array(), nrm: [n.x as i8, n.y as i8, n.z as i8, m], col: [c[0], c[1], c[2], 255] }
}

#[derive(Default)]
pub struct ChunkMesh {
    pub base: Layer,
    pub detail: Layer,
    /// Foam around the shore; the normal's x is the distance to land, 0..127.
    pub foam: Layer,
    /// Places where birds like to sit.
    pub perches: Vec<Vec3>,
    pub chimneys: Vec<Vec3>,
    pub top: f32,
}

/// Local frame of a wall: `u` runs right, `v` up and `d` out of the wall.
#[derive(Clone, Copy)]
struct Frame {
    o: Vec3,
    r: Vec3,
    n: Vec3,
    w: f32,
}

impl Frame {
    fn at(&self, u: f32, v: f32, d: f32) -> Vec3 {
        self.o + self.r * u + Vec3::Y * v + self.n * d
    }

    fn rect(&self, l: &mut Layer, u: [f32; 2], v: [f32; 2], d: f32, c: Rgb, m: i8) {
        let p = [self.at(u[0], v[0], d), self.at(u[1], v[0], d), self.at(u[1], v[1], d), self.at(u[0], v[1], d)];
        l.poly(p, [c; 4], m);
    }

    /// Box without its back side.
    fn cube(&self, l: &mut Layer, u: [f32; 2], v: [f32; 2], d: [f32; 2], c: Rgb) {
        let p = |i: usize, j: usize, k: usize| self.at(u[i], v[j], d[k]);
        l.flat([p(0, 0, 1), p(1, 0, 1), p(1, 1, 1), p(0, 1, 1)], c);
        l.flat([p(0, 1, 1), p(1, 1, 1), p(1, 1, 0), p(0, 1, 0)], c);
        l.flat([p(0, 0, 0), p(0, 0, 1), p(0, 1, 1), p(0, 1, 0)], c);
        l.flat([p(1, 0, 1), p(1, 0, 0), p(1, 1, 0), p(1, 1, 1)], c);
        l.flat([p(0, 0, 0), p(1, 0, 0), p(1, 0, 1), p(0, 0, 1)], mul(c, 0.8));
    }
}

/// Bottom of a level.
pub fn floor(l: i32) -> f32 {
    if l <= 0 { SEABED } else { GROUND + (l - 1) as f32 * STOREY }
}

/// Top of a level.
pub fn ceil(l: i32) -> f32 {
    GROUND + l as f32 * STOREY
}

fn v3(p: Vec2, y: f32) -> Vec3 {
    vec3(p.x, y, p.y)
}

struct Builder<'a> {
    g: &'a Grid,
    t: &'a Town,
    out: ChunkMesh,
}

pub fn build_chunk(g: &Grid, t: &Town, chunk: usize) -> ChunkMesh {
    let mut b = Builder { g, t, out: ChunkMesh::default() };
    for &c in &g.chunk_cells[chunk] {
        b.cell(c);
    }
    for &k in &g.chunk_corners[chunk] {
        b.posts(k);
    }
    b.out
}

impl Builder<'_> {
    fn pos(&self, corner: u32) -> Vec2 {
        self.g.corners[corner as usize].pos
    }

    fn terrace(&self, c: u32, l: i32) -> bool {
        l >= 1
            && self.t.solid(c, l)
            && !self.t.solid(c, l + 1)
            && hash(c, l as u32, 40) % 4 != 0
            && self.g.cells[c as usize].nbrs.iter().filter(|&&n| self.t.solid(n, l + 1)).count() >= 2
    }

    fn pitched(&self, c: u32, l: i32) -> bool {
        l >= 1 && self.t.solid(c, l) && !self.t.solid(c, l + 1) && !self.terrace(c, l)
    }

    /// Can someone stand on top of this level?
    fn walkable(&self, c: u32, l: i32) -> bool {
        self.t.solid(c, l) && !self.t.solid(c, l + 1) && (l == 0 || self.terrace(c, l))
    }

    /// Offset that moves the outline of a group of cells outwards by `d`,
    /// mitred so that neighbouring sides stay connected.
    fn offset(&self, corner: u32, c: u32, d: f32, group: &dyn Fn(u32) -> bool) -> Vec2 {
        let k = &self.g.corners[corner as usize];
        let start = k.cells.iter().position(|&x| x == c).unwrap();
        let has = |i: usize| k.cells[i & 3] != NONE && (k.cells[i & 3] == c || group(k.cells[i & 3]));
        let mut up = start;
        while up < start + 3 && has(up + 1) {
            up += 1;
        }
        if up == start + 3 {
            return Vec2::ZERO;
        }
        let mut down = start + 4;
        while has(down - 1) {
            down -= 1;
        }
        let a = k.nrm[up & 3];
        let b = -k.nrm[(down - 1) & 3];
        (a + b) * (d / (1.0 + a.dot(b)).max(0.45))
    }

    fn side(&self, c: u32, i: usize) -> (u32, u32) {
        let cs = &self.g.cells[c as usize].corners;
        (cs[i], cs[(i + 1) % cs.len()])
    }

    fn frame(&self, c: u32, i: usize, y: f32) -> Frame {
        let (a, b) = self.side(c, i);
        let (a, b) = (self.pos(a), self.pos(b));
        let r = a - b;
        let w = r.length().max(1e-4);
        let r = r / w;
        Frame { o: v3(b, y), r: v3(r, 0.0), n: vec3(-r.y, 0.0, r.x), w }
    }

    /// Horizontal strip running along one side, connected around corners.
    fn band(&mut self, c: u32, i: usize, y: [f32; 2], d: f32, col: Rgb, group: &dyn Fn(u32) -> bool) {
        let (a, b) = self.side(c, i);
        let (pa, pb) = (self.pos(a), self.pos(b));
        let (oa, ob) = (pa + self.offset(a, c, d, group), pb + self.offset(b, c, d, group));
        let l = &mut self.out.base;
        l.flat([v3(ob, y[0]), v3(oa, y[0]), v3(oa, y[1]), v3(ob, y[1])], col);
        l.flat([v3(ob, y[1]), v3(oa, y[1]), v3(pa, y[1]), v3(pb, y[1])], col);
        l.flat([v3(pb, y[0]), v3(pa, y[0]), v3(oa, y[0]), v3(ob, y[0])], mul(col, 0.75));
    }

    /// Horizontal polygon covering the cell.
    fn slab(&mut self, c: u32, y: f32, col: Rgb, up: bool) {
        let cell = &self.g.cells[c as usize];
        let n = cell.corners.len();
        for i in 0..n {
            let a = v3(self.g.corners[cell.corners[i] as usize].pos, y);
            let b = v3(self.g.corners[cell.corners[(i + 1) % n] as usize].pos, y);
            let m = v3(cell.center, y);
            self.out.base.flat(if up { [m, b, a] } else { [m, a, b] }, col);
        }
    }

    fn cell(&mut self, c: u32) {
        let top = self.t.top(c);
        if top < 0 {
            return;
        }
        self.out.top = self.out.top.max(ceil(top) + 1.5);
        if self.t.solid(c, 0) {
            self.ground(c);
        }
        for l in 1..=top {
            if self.t.solid(c, l) {
                self.house(c, l);
            } else {
                self.laundry(c, l);
            }
        }
    }

    // ---- ground ---------------------------------------------------------

    fn ground(&mut self, c: u32) {
        let (g, t) = (self.g, self.t);
        let cell = &g.cells[c as usize];
        let group = |n: u32| t.solid(n, 0);
        for i in 0..cell.nbrs.len() {
            if t.solid(cell.nbrs[i], 0) {
                continue;
            }
            let f = self.frame(c, i, 0.0);
            let k = 0.94 + (hash(c, i as u32, 1) % 100) as f32 * 0.0012;
            let (dark, light) = (mul(STONE, 0.55 * k), mul(STONE, k));
            self.out.base.poly(
                [f.at(0.0, SEABED, 0.0), f.at(f.w, SEABED, 0.0), f.at(f.w, GROUND, 0.0), f.at(0.0, GROUND, 0.0)],
                [dark, dark, light, light],
                mat::PLAIN,
            );
            self.band(c, i, [GROUND - 0.09, GROUND + 0.015], 0.045, STONE_LIGHT, &group);
            for s in 0..3 {
                let h = hash(c, i as u32, 100 + s);
                let u = (h % 100) as f32 * 0.01 * (f.w - 0.2).max(0.0);
                let v = 0.02 + (h / 100 % 3) as f32 * 0.07;
                let col = mul(STONE, 0.82 + (h / 1000 % 30) as f32 * 0.01);
                f.cube(&mut self.out.detail, [u, u + 0.17], [v, v + 0.055], [0.0, 0.014], col);
            }
            // Foam
            let (a, b) = self.side(c, i);
            let (pa, pb) = (self.pos(a), self.pos(b));
            let (oa, ob) = (pa + self.offset(a, c, 0.42, &group), pb + self.offset(b, c, 0.42, &group));
            let (near, far) = (Vec3::ZERO, Vec3::X);
            let y = 0.012;
            let (v, idx) = self.out.foam.room(4);
            let s = v.len() as u16;
            for (p, n) in [(ob, far), (oa, far), (pa, near), (pb, near)] {
                v.push(vertex(v3(p, y), n, [1.0; 3], 0));
            }
            idx.extend([s, s + 1, s + 2, s, s + 2, s + 3]);

            let free = cell.nbrs[i] != NONE && t.top(cell.nbrs[i]) < 0;
            let h = hash(c, i as u32, 2) % 100;
            if h < 14 && f.w > 0.6 && !t.solid(c, 1) && free {
                self.quay_steps(&f);
            } else if h > 93 && f.w > 0.7 && free {
                self.boat(&f, h);
            }
        }
        if t.solid(c, 1) {
            return;
        }
        if t.garden[c as usize] {
            self.garden(c);
        } else {
            self.plaza(c);
        }
        self.out.perches.push(v3(cell.center, GROUND + 0.02));
    }

    fn quay_steps(&mut self, f: &Frame) {
        let m = f.w * 0.5;
        for s in 0..3 {
            let y = GROUND - 0.085 * (s + 1) as f32;
            let d = 0.045 + 0.09 * s as f32;
            f.cube(&mut self.out.base, [m - 0.2, m + 0.2], [-0.2, y], [d, d + 0.09], mul(STONE_LIGHT, 0.97 - 0.04 * s as f32));
        }
    }

    fn boat(&mut self, f: &Frame, h: u32) {
        let col = rgb(PALETTE[(h as usize * 7) % COLORS].0);
        let (u, d) = (f.w * 0.5, 0.32);
        let p = |a: f32, b: f32, y: f32| f.at(u + a, y, d + b);
        let (y0, y1) = (-0.02, 0.1);
        let rim = [p(-0.3, 0.0, y1 + 0.03), p(-0.12, 0.12, y1), p(0.24, 0.1, y1), p(0.24, -0.1, y1), p(-0.12, -0.12, y1)];
        let keel = [p(-0.2, 0.0, y0), p(-0.1, 0.07, y0), p(0.2, 0.06, y0), p(0.2, -0.06, y0), p(-0.1, -0.07, y0)];
        let l = &mut self.out.detail;
        for i in 0..5 {
            let j = (i + 1) % 5;
            l.poly([keel[i], keel[j], rim[j], rim[i]], [col; 4], mat::BOAT);
        }
        let inside = rim.map(|q| q - Vec3::Y * 0.035);
        l.poly(inside, [mul(WOOD, 1.25); 5], mat::BOAT);
        l.poly([p(0.02, 0.1, y1), p(0.09, 0.1, y1), p(0.09, -0.1, y1), p(0.02, -0.1, y1)], [mul(WOOD, 1.6); 4], mat::BOAT);
    }

    fn plaza(&mut self, c: u32) {
        let g = self.g;
        let cell = &g.cells[c as usize];
        let h = hash(c, 7, 7);
        self.slab(c, GROUND, mul(COBBLE, 0.96 + (h % 8) as f32 * 0.01), true);
        for s in 0..7 {
            let r = hash(c, 8, s);
            let p = self.inside(c, r, 0.8);
            let a = (r >> 20) as f32;
            let (x, z) = (vec2(a.cos(), a.sin()) * 0.07, vec2(-a.sin(), a.cos()) * 0.05);
            let y = GROUND + 0.006;
            let col = mul(COBBLE, 0.84 + (r >> 8 & 31) as f32 * 0.008);
            self.out.detail.flat([v3(p - x - z, y), v3(p - x + z, y), v3(p + x + z, y), v3(p + x - z, y)], col);
        }
        // Some street furniture next to walls.
        for (i, &n) in cell.nbrs.iter().enumerate() {
            if !self.t.solid(n, 1) || self.door(n, self.back(n, c), 1) {
                continue;
            }
            let f = self.frame(c, i, GROUND);
            // The frame looks out of this cell, so furniture goes to negative depth.
            let r = hash(c, i as u32, 9);
            let m = f.w * 0.5;
            let l = &mut self.out.detail;
            match r % 12 {
                0 | 1 => prism(l, f.at(m * 0.5, 0.0, -0.11), 0.07, 0.17, 7, mul(WOOD, 1.2)),
                2 => {
                    let b = f.at(m, 0.0, -0.13);
                    cuboid(l, b + Vec3::Y * 0.08, f.r, vec3(0.16, 0.015, 0.05), mul(WOOD, 1.4));
                    cuboid(l, b + f.r * 0.11 + Vec3::Y * 0.035, f.r, vec3(0.015, 0.035, 0.045), IRON);
                    cuboid(l, b - f.r * 0.11 + Vec3::Y * 0.035, f.r, vec3(0.015, 0.035, 0.045), IRON);
                }
                3 => cuboid(l, f.at(m * 0.6, 0.06, -0.1), f.r, vec3(0.07, 0.06, 0.06), mul(WOOD, 1.5)),
                4 | 5 => {
                    let b = f.at(m, 0.0, -0.1);
                    prism(l, b, 0.055, 0.08, 6, rgb(0xB9623F));
                    blob(l, b + Vec3::Y * 0.14, 0.08, mul(GRASS, 0.8));
                }
                _ => {}
            }
        }
        if h % 9 == 0 {
            let b = v3(self.inside(c, h, 0.45), GROUND);
            let l = &mut self.out.detail;
            prism(l, b, 0.018, 0.5, 5, IRON);
            lamp(l, b + Vec3::Y * 0.53, 0.036);
        }
    }

    fn back(&self, n: u32, c: u32) -> usize {
        self.g.cells[n as usize].nbrs.iter().position(|&x| x == c).unwrap_or(0)
    }

    /// Pseudo random point in the inner part of a cell.
    fn inside(&self, c: u32, h: u32, reach: f32) -> Vec2 {
        let cell = &self.g.cells[c as usize];
        let i = (h % cell.corners.len() as u32) as usize;
        let (a, b) = self.side(c, i);
        let e = self.pos(a).lerp(self.pos(b), (h >> 4 & 63) as f32 / 63.0);
        cell.center.lerp(e, ((h >> 10 & 63) as f32 / 63.0).sqrt() * reach)
    }

    fn garden(&mut self, c: u32) {
        let h = hash(c, 11, 0);
        self.slab(c, GROUND + 0.012, mul(GRASS, 0.95 + (h % 10) as f32 * 0.01), true);
        let center = self.g.cells[c as usize].center;
        if h % 5 < 2 {
            let b = v3(center, GROUND);
            let k = 0.85 + (h >> 8 & 15) as f32 * 0.03;
            prism(&mut self.out.base, b, 0.045, 0.5 * k, 5, WOOD);
            let leaf = mix(GRASS, rgb(if h % 7 == 0 { 0xE79A4C } else { 0x4C8C4A }), 0.6);
            let l = &mut self.out.base;
            blob(l, b + vec3(0.0, 0.66 * k, 0.0), 0.27 * k, leaf);
            blob(l, b + vec3(0.14, 0.54 * k, 0.06), 0.18 * k, mul(leaf, 0.93));
            blob(l, b + vec3(-0.12, 0.56 * k, -0.08), 0.19 * k, mul(leaf, 1.05));
        }
        for s in 0..9 {
            let r = hash(c, 12, s);
            let p = v3(self.inside(c, r, 0.85), GROUND + 0.02);
            let l = &mut self.out.detail;
            match r >> 16 & 7 {
                0 | 1 => blob(l, p + Vec3::Y * 0.05, 0.1, mix(GRASS, rgb(0x3F7F43), 0.6)),
                2..=4 => {
                    let col = rgb([0xF7F3E3, 0xF2C14E, 0xE36F86, 0x9A7BC0][(r >> 20 & 3) as usize]);
                    prism(l, p, 0.008, 0.07, 3, mul(GRASS, 0.8));
                    blob(l, p + Vec3::Y * 0.085, 0.026, col);
                }
                _ => {
                    let a = (r >> 20) as f32;
                    let d = vec3(a.cos(), 0.0, a.sin()) * 0.03;
                    l.poly([p - d, p + d, p + Vec3::Y * 0.1], [mul(GRASS, 0.85); 3], mat::LEAF);
                    l.poly([p + d, p - d, p + Vec3::Y * 0.1], [mul(GRASS, 0.85); 3], mat::LEAF);
                }
            }
        }
    }

    // ---- houses ---------------------------------------------------------

    fn house(&mut self, c: u32, l: i32) {
        let (g, t) = (self.g, self.t);
        let cell = &g.cells[c as usize];
        for i in 0..cell.nbrs.len() {
            if !t.solid(cell.nbrs[i], l) {
                self.wall(c, i, l);
            }
        }
        if !t.solid(c, l - 1) {
            self.slab(c, floor(l), mul(WOOD, 0.95), false);
            self.arches(c, l);
        }
        if self.terrace(c, l) {
            self.terrace_top(c, l);
        } else if !t.solid(c, l + 1) {
            self.roof(c, l);
        }
    }

    fn door(&self, c: u32, i: usize, l: i32) -> bool {
        let n = self.g.cells[c as usize].nbrs[i];
        n != NONE
            && !self.t.solid(n, l)
            && self.walkable(n, l - 1)
            && self.frame(c, i, 0.0).w > 0.45
            && hash(c, i as u32, 20 + l as u32) % 100 < 42
    }

    fn wall(&mut self, c: u32, i: usize, l: i32) {
        let (g, t) = (self.g, self.t);
        let value = t.get(c, l);
        let (wall, roof) = PALETTE[value as usize - 1];
        let (wall, roof) = (rgb(wall), rgb(roof));
        let col = mul(wall, 0.97 + (hash(c, l as u32, 3) % 7) as f32 * 0.01);
        let f = self.frame(c, i, floor(l));
        let low = if t.solid(c, l - 1) && l > 1 { 0.97 } else { 0.84 };
        let high = if t.solid(c, l + 1) { 1.0 } else { 0.92 };
        self.out.base.poly(
            [f.at(0.0, 0.0, 0.0), f.at(f.w, 0.0, 0.0), f.at(f.w, STOREY, 0.0), f.at(0.0, STOREY, 0.0)],
            [mul(col, low), mul(col, low), mul(col, high), mul(col, high)],
            mat::PLAIN,
        );
        let y = floor(l);
        if l == 1 && t.solid(c, 0) {
            self.band(c, i, [y, y + 0.07], 0.022, STONE, &|n| t.solid(n, l));
        }
        if t.solid(c, l + 1) && t.get(c, l + 1) != value {
            self.band(c, i, [y + STOREY - 0.03, y + STOREY + 0.025], 0.03, mix(FRAME, wall, 0.25), &|n| t.solid(n, l));
        }

        let h = hash(c, i as u32, 30 + l as u32);
        let style = hash(c, u32::from(value), 31);
        let r = h % 100;
        if self.door(c, i, l) {
            self.doorway(&f, h, roof, wall);
        } else if f.w > 0.4 && r < 80 {
            let m = f.w * 0.5;
            if f.w > 1.15 {
                self.window(&f, m - 0.27, h, style, roof);
                self.window(&f, m + 0.27, h, style, roof);
            } else {
                self.window(&f, m, h, style, roof);
            }
            let n = g.cells[c as usize].nbrs[i];
            if r < 10 && l >= 2 && f.w > 0.7 && f.w <= 1.15 && !t.solid(n, l - 1) && !t.solid(n, l + 1) {
                self.balcony(&f, m);
            }
        }
        // Bricks showing through the plaster.
        for s in 0..3 {
            let q = hash(h, s, 32);
            let u = (q % 97) as f32 / 97.0 * (f.w - 0.1).max(0.0);
            let v = 0.05 + (q >> 8) as f32 % 11.0 * 0.068;
            let near_edge = u < f.w * 0.16 || u > f.w * 0.84 - 0.1;
            if near_edge || f.w > 1.3 || r >= 80 {
                let k = 0.88 + (q >> 16 & 15) as f32 * 0.012;
                f.cube(&mut self.out.detail, [u, u + 0.1], [v, v + 0.042], [0.0, 0.01], mul(col, k));
            }
        }
    }

    fn window(&mut self, f: &Frame, m: f32, h: u32, style: u32, accent: Rgb) {
        let hw = if f.w < 0.6 { 0.085 } else { 0.115 };
        let (v0, v1) = (0.3, if style & 8 == 0 { 0.62 } else { 0.58 });
        let b = &mut self.out.base;
        f.rect(b, [m - hw - 0.03, m + hw + 0.03], [v0 - 0.03, v1 + 0.03], 0.012, FRAME, mat::PLAIN);
        let lit = if h >> 9 & 7 < 4 { 1.0 } else { 0.72 };
        f.rect(b, [m - hw, m + hw], [v0, v1], 0.022, mul(GLASS, lit), mat::GLASS);
        let d = &mut self.out.detail;
        f.rect(d, [m - 0.008, m + 0.008], [v0, v1], 0.03, FRAME, mat::PLAIN);
        let y = v0 + (v1 - v0) * 0.6;
        f.rect(d, [m - hw, m + hw], [y - 0.008, y + 0.008], 0.03, FRAME, mat::PLAIN);
        f.cube(d, [m - hw - 0.05, m + hw + 0.05], [v0 - 0.055, v0 - 0.025], [0.0, 0.055], FRAME);
        if style % 3 != 0 && f.w > 0.55 {
            let s = mul(accent, 1.1);
            for x in [m - hw - 0.115, m + hw + 0.035] {
                f.cube(d, [x, x + 0.08], [v0 - 0.02, v1 + 0.02], [0.0, 0.025], s);
            }
        }
        if h >> 12 & 7 == 0 {
            f.cube(d, [m - hw, m + hw], [v0 - 0.03, v0 + 0.03], [0.05, 0.12], rgb(0xB9623F));
            for k in 0..3 {
                let col = if h >> (15 + k) & 1 == 0 { mul(GRASS, 0.85) } else { rgb(0xE36F86) };
                blob(d, f.at(m + (k as f32 - 1.0) * hw * 0.7, v0 + 0.05, 0.085), 0.04, col);
            }
        }
    }

    fn doorway(&mut self, f: &Frame, h: u32, accent: Rgb, wall: Rgb) {
        let m = f.w * 0.5;
        let hw = 0.115;
        let top = 0.48;
        let b = &mut self.out.base;
        f.rect(b, [m - hw - 0.03, m + hw + 0.03], [0.0, top + 0.03], 0.026, FRAME, mat::PLAIN);
        f.rect(b, [m - hw, m + hw], [0.03, top], 0.034, mul(accent, 0.85), mat::PLAIN);
        let d = &mut self.out.detail;
        f.cube(d, [m - hw - 0.05, m + hw + 0.05], [0.0, 0.035], [0.0, 0.12], STONE_LIGHT);
        f.rect(d, [m - 0.06, m + 0.06], [0.32, 0.43], 0.04, GLASS, mat::GLASS);
        f.rect(d, [m + 0.07, m + 0.09], [0.2, 0.23], 0.042, rgb(0xE9C46A), mat::PLAIN);
        if h >> 7 & 1 == 0 {
            // Striped awning
            let (y1, y0) = (top + 0.15, top + 0.05);
            for k in 0..5 {
                let u0 = m - 0.2 + 0.08 * k as f32;
                let col = if k % 2 == 0 { FRAME } else { mix(accent, wall, 0.4) };
                let p = [f.at(u0, y0, 0.18), f.at(u0 + 0.08, y0, 0.18), f.at(u0 + 0.08, y1, 0.0), f.at(u0, y1, 0.0)];
                d.flat(p, col);
                d.flat([p[3], p[2], p[1], p[0]].map(|q| q - Vec3::Y * 0.004), mul(col, 0.7));
            }
        } else {
            f.cube(d, [m - hw - 0.06, m + hw + 0.06], [top + 0.04, top + 0.075], [0.0, 0.1], mul(accent, 1.1));
        }
        if f.w > 0.7 {
            let p = f.at(m + 0.23, 0.45, 0.05);
            f.cube(d, [m + 0.222, m + 0.238], [0.49, 0.505], [0.0, 0.06], IRON);
            lamp(d, p, 0.03);
        }
    }

    fn balcony(&mut self, f: &Frame, m: f32) {
        let (u0, u1, d) = (m - 0.26, m + 0.26, 0.2);
        f.cube(&mut self.out.base, [u0, u1], [0.2, 0.235], [0.0, d], mul(WOOD, 1.3));
        let l = &mut self.out.detail;
        for k in 0..6 {
            let u = u0 + (u1 - u0 - 0.014) * k as f32 / 5.0;
            f.cube(l, [u, u + 0.014], [0.235, 0.39], [d - 0.014, d], IRON);
        }
        f.cube(l, [u0, u1], [0.39, 0.41], [d - 0.02, d], IRON);
        f.cube(l, [u0, u0 + 0.02], [0.39, 0.41], [0.0, d], IRON);
        f.cube(l, [u1 - 0.02, u1], [0.39, 0.41], [0.0, d], IRON);
    }

    /// Rail around the open sides of a terrace.
    fn terrace_top(&mut self, c: u32, l: i32) {
        let (g, t) = (self.g, self.t);
        let y = ceil(l);
        let value = t.get(c, l);
        self.slab(c, y, mul(STONE_LIGHT, 0.95), true);
        let cell = &g.cells[c as usize];
        for (i, &n) in cell.nbrs.iter().enumerate() {
            if t.solid(n, l + 1) || self.terrace(n, l) {
                continue;
            }
            let f = self.frame(c, i, y);
            let trim = mix(FRAME, rgb(PALETTE[value as usize - 1].0), 0.2);
            self.band(c, i, [y - 0.05, y + 0.03], 0.03, trim, &|n| t.solid(n, l));
            let posts = (f.w / 0.13).max(2.0) as i32;
            let d = &mut self.out.detail;
            for k in 0..=posts {
                let u = (f.w - 0.018) * k as f32 / posts as f32;
                f.cube(d, [u, u + 0.018], [0.0, 0.19], [-0.03, -0.012], FRAME);
                d.flat([f.at(u + 0.018, 0.0, -0.03), f.at(u, 0.0, -0.03), f.at(u, 0.19, -0.03), f.at(u + 0.018, 0.19, -0.03)], FRAME);
            }
            f.cube(&mut self.out.base, [0.0, f.w], [0.19, 0.215], [-0.04, 0.0], FRAME);
            self.out.base.flat([f.at(f.w, 0.19, -0.04), f.at(0.0, 0.19, -0.04), f.at(0.0, 0.215, -0.04), f.at(f.w, 0.215, -0.04)], FRAME);
        }
        let h = hash(c, l as u32, 41);
        let p = v3(cell.center, y);
        let d = &mut self.out.detail;
        match h % 4 {
            0 => {
                // Parasol
                prism(d, p, 0.012, 0.42, 4, FRAME);
                let col = rgb(PALETTE[(h >> 8) as usize % COLORS].0);
                for k in 0..8 {
                    let q = |k: i32| {
                        let a = k as f32 * std::f32::consts::FRAC_PI_4;
                        p + vec3(a.cos() * 0.25, 0.36, a.sin() * 0.25)
                    };
                    let col = if k % 2 == 0 { FRAME } else { col };
                    let apex = p + Vec3::Y * 0.47;
                    d.flat([apex, q(k + 1), q(k)], col);
                    d.flat([apex, q(k), q(k + 1)], mul(col, 0.7));
                }
            }
            1 | 2 => {
                for k in 0..3 {
                    let q = v3(self.inside(c, hash(h, k, 42), 0.6), y);
                    let d = &mut self.out.detail;
                    prism(d, q, 0.05, 0.08, 6, rgb(0xB9623F));
                    blob(d, q + Vec3::Y * 0.13, 0.075, mul(GRASS, 0.8));
                }
            }
            _ => {}
        }
    }

    fn roof(&mut self, c: u32, l: i32) {
        let (g, t) = (self.g, self.t);
        let value = t.get(c, l);
        let (wall, tile) = PALETTE[value as usize - 1];
        let wall = mul(rgb(wall), 0.95);
        let tile = mul(rgb(tile), 0.95 + (hash(c, l as u32, 50) % 11) as f32 * 0.01);
        let cell = &g.cells[c as usize];
        let n = cell.corners.len();
        let y = ceil(l);
        let same = |o: u32| o != NONE && t.get(o, l) == value && self.pitched(o, l);
        let joined: Vec<bool> = cell.nbrs.iter().map(|&o| same(o)).collect();
        let against: Vec<bool> = cell.nbrs.iter().map(|&o| t.solid(o, l + 1)).collect();
        let mut up: Vec<bool> = (0..n).map(|i| joined[i] || against[i]).collect();
        let raised = up.iter().filter(|&&u| u).count();
        let h = hash(c, l as u32, 51);
        let mut height = ROOF;
        if raised == 0 {
            let alone = cell.nbrs.iter().all(|&o| !t.solid(o, l));
            if alone && l >= 3 && h % 4 != 0 {
                height = ROOF * 2.4;
            } else if n == 4 && h % 4 != 0 {
                let len = |i: usize| self.frame(c, i, 0.0).w;
                let s = usize::from(len(0) + len(2) > len(1) + len(3));
                up[s] = true;
                up[s + 2] = true;
            }
        } else if raised == 1 && n == 4 {
            let i = up.iter().position(|&u| u).unwrap();
            up[(i + 2) % 4] = true;
        }
        let inner = joined.iter().all(|&j| j);
        let over = 0.1;
        let drop = 0.075;
        let apex = v3(cell.center, y + if inner { height * 1.3 } else { height });
        let corner = |k: u32| -> (Vec3, bool) {
            let all = g.corners[k as usize].cells.iter().all(|&o| o == c || same(o));
            if all {
                (v3(self.pos(k), y + ROOF * 1.3), true)
            } else {
                (v3(self.pos(k) + self.offset(k, c, over, &same), y - drop), false)
            }
        };
        let rim: Vec<(Vec3, bool)> = cell.corners.iter().map(|&k| corner(k)).collect();
        let dark = mul(tile, 0.86);
        for i in 0..n {
            let (ka, kb) = self.side(c, i);
            let ((a, ia), (b, ib)) = (rim[i], rim[(i + 1) % n]);
            let f = self.frame(c, i, y);
            let (pa, pb) = (v3(self.pos(ka), y), v3(self.pos(kb), y));
            let shade = |inside: bool| if inside { tile } else { dark };
            let o = &mut self.out.base;
            if !up[i] {
                o.poly([apex, b, a], [tile, shade(ib), shade(ia)], mat::ROOF);
            } else {
                let push = if joined[i] { Vec3::ZERO } else { f.n * over };
                let m = (pa + pb) * 0.5 + push + Vec3::Y * height;
                o.poly([apex, m, a], [tile, tile, shade(ia)], mat::ROOF);
                o.poly([apex, b, m], [tile, shade(ib), tile], mat::ROOF);
                if !joined[i] && !against[i] {
                    let wm = (pa + pb) * 0.5 + Vec3::Y * height;
                    o.flat([pb, pa, wm], wall);
                    // Barge boards and the underside of the overhang
                    let t = Vec3::Y * 0.055;
                    let trim = mix(FRAME, wall, 0.2);
                    o.flat([m - t, a - t, a, m], trim);
                    o.flat([b - t, m - t, m, b], trim);
                    let s = Vec3::Y * 0.02;
                    o.flat([a - t, m - t, wm - s, pa - s], mul(tile, 0.85));
                    o.flat([m - t, b - t, pb - s, wm - s], mul(tile, 0.85));
                    let d = &mut self.out.detail;
                    disc(d, &f, f.w * 0.5, height * 0.36, 0.095, 0.012, FRAME, mat::PLAIN);
                    disc(d, &f, f.w * 0.5, height * 0.36, 0.068, 0.022, GLASS, mat::GLASS);
                }
            }
            if !up[i] && !joined[i] {
                let t = Vec3::Y * 0.05;
                let o = &mut self.out.base;
                o.flat([b - t, a - t, a, b], mul(tile, 0.72));
                o.flat([pb - t, pa - t, a - t, b - t], mul(tile, 0.8));
            }
        }
        self.out.perches.push(apex);
        if height > ROOF {
            let d = &mut self.out.detail;
            prism(d, apex - Vec3::Y * 0.05, 0.012, 0.3, 4, IRON);
            d.flat([apex + vec3(0.0, 0.15, 0.0), apex + vec3(0.17, 0.19, 0.0), apex + vec3(0.0, 0.24, 0.0)], wall);
            d.flat([apex + vec3(0.0, 0.24, 0.0), apex + vec3(0.17, 0.19, 0.0), apex + vec3(0.0, 0.15, 0.0)], wall);
        } else if h >> 8 & 3 == 0 {
            let i = (h >> 12) as usize % n;
            let p = cell.center.lerp(self.pos(cell.corners[i]), 0.42);
            let o = v3(p, y + height * 0.72);
            let b = &mut self.out.base;
            cuboid(b, o, Vec3::X, vec3(0.065, 0.24, 0.065), rgb(0xA9604A));
            cuboid(b, o + Vec3::Y * 0.25, Vec3::X, vec3(0.082, 0.022, 0.082), STONE_LIGHT);
            self.out.chimneys.push(o + Vec3::Y * 0.3);
        }
    }

    /// Arches below the outer edge of a block that hangs over an open space.
    fn arches(&mut self, c: u32, l: i32) {
        const SEGMENTS: usize = 8;
        let (g, t) = (self.g, self.t);
        let (nbrs, value) = (&g.cells[c as usize].nbrs, t.get(c, l));
        let col = mul(rgb(PALETTE[value as usize - 1].0), 0.93);
        for i in 0..nbrs.len() {
            if t.solid(nbrs[i], l) || t.solid(nbrs[i], l - 1) {
                continue;
            }
            let f = self.frame(c, i, floor(l));
            let depth = if l == 1 { 0.2 } else { 0.42 };
            let y = |u: f32| {
                let k = (2.0 * u - 1.0).abs();
                -0.05 - (depth - 0.05) * (1.0 - (1.0 - k * k).max(0.0).sqrt())
            };
            let b = &mut self.out.base;
            for s in 0..SEGMENTS {
                // Denser samples near the ends, where the curve is steep.
                let at = |s: usize| 0.5 - 0.5 * (s as f32 / SEGMENTS as f32 * std::f32::consts::PI).cos();
                let (u0, u1) = (at(s), at(s + 1));
                let (y0, y1) = (y(u0), y(u1));
                let (u0, u1) = (u0 * f.w, u1 * f.w);
                let d = -0.11;
                b.flat([f.at(u0, y0, 0.0), f.at(u1, y1, 0.0), f.at(u1, 0.0, 0.0), f.at(u0, 0.0, 0.0)], col);
                b.flat([f.at(u1, y1, d), f.at(u0, y0, d), f.at(u0, 0.0, d), f.at(u1, 0.0, d)], mul(col, 0.7));
                b.flat([f.at(u0, y0, d), f.at(u1, y1, d), f.at(u1, y1, 0.0), f.at(u0, y0, 0.0)], mul(col, 0.8));
            }
        }
    }

    /// Stilts under floating blocks, down to the next solid block or the sea.
    fn posts(&mut self, k: u32) {
        let corner = &self.g.corners[k as usize];
        let any = |l: i32| corner.cells.iter().any(|&c| self.t.solid(c, l));
        let Some(top) = (1..LEVELS as i32).rev().find(|&l| any(l)) else { return };
        let p = corner.pos;
        for l in (0..top).rev() {
            if !any(l) {
                let (y0, y1) = (floor(l), if l == 0 { GROUND } else { ceil(l) });
                prism(&mut self.out.base, v3(p, y0), 0.055, y1 - y0, 6, mul(WOOD, 1.15));
            }
        }
    }

    /// Clothes line across a gap between two houses.
    fn laundry(&mut self, c: u32, l: i32) {
        let nbrs = &self.g.cells[c as usize].nbrs;
        let h = hash(c, l as u32, 60);
        if l < 2 || nbrs.len() != 4 || h % 3 != 0 || self.t.solid(c, l + 1) {
            return;
        }
        let s = nbrs.iter().map(|&n| self.t.solid(n, l)).collect::<Vec<_>>();
        let i = match (s[0] && s[2], s[1] && s[3]) {
            (true, false) => 0,
            (false, true) => 1,
            _ => return,
        };
        let (f, g) = (self.frame(c, i, floor(l) + 0.6), self.frame(c, i + 2, floor(l) + 0.6));
        let (a, b) = (f.at(f.w * 0.5, 0.0, 0.0), g.at(g.w * 0.5, 0.0, 0.0));
        let at = |t: f32| a.lerp(b, t) - Vec3::Y * (0.28 * t * (1.0 - t));
        let d = &mut self.out.detail;
        let up = Vec3::Y * 0.008;
        for k in 0..6 {
            let (p, q) = (at(k as f32 / 6.0), at((k + 1) as f32 / 6.0));
            d.flat([p - up, q - up, q + up, p + up], FRAME);
            d.flat([q - up, p - up, p + up, q + up], FRAME);
        }
        for k in 0..4 {
            let r = hash(h, k, 61);
            let t = 0.16 + 0.18 * k as f32;
            let (p, q) = (at(t), at(t + 0.11));
            let drop = Vec3::Y * (0.13 + (r % 4) as f32 * 0.03);
            let col = if r >> 8 & 1 == 0 { FRAME } else { rgb(PALETTE[(r >> 10) as usize % COLORS].0) };
            d.poly([p - drop, q - drop, q, p], [col; 4], mat::LEAF);
            d.poly([q - drop, p - drop, p, q], [col; 4], mat::LEAF);
        }
    }
}

// ---- primitives ---------------------------------------------------------

fn prism(l: &mut Layer, base: Vec3, r: f32, h: f32, n: usize, c: Rgb) {
    let p = |i: usize, y: f32| {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        base + vec3(a.cos() * r, y, a.sin() * r)
    };
    for i in 0..n {
        l.flat([p(i + 1, 0.0), p(i, 0.0), p(i, h), p(i + 1, h)], c);
        l.flat([base + Vec3::Y * h, p(i + 1, h), p(i, h)], c);
    }
}

/// Box around a center, `x` being its horizontal axis.
fn cuboid(l: &mut Layer, m: Vec3, x: Vec3, e: Vec3, c: Rgb) {
    let z = x.cross(Vec3::Y);
    for (r, n, w, d) in [(x, z, e.x, e.z), (-x, -z, e.x, e.z), (z, -x, e.z, e.x), (-z, x, e.z, e.x)] {
        let q = |u: f32, v: f32| m + r * u * w + Vec3::Y * v * e.y + n * d;
        l.flat([q(-1.0, -1.0), q(1.0, -1.0), q(1.0, 1.0), q(-1.0, 1.0)], c);
    }
    let q = |u: f32, v: f32| m + x * u * e.x + z * v * e.z + Vec3::Y * e.y;
    l.flat([q(-1.0, 1.0), q(1.0, 1.0), q(1.0, -1.0), q(-1.0, -1.0)], c);
}

fn lamp(l: &mut Layer, m: Vec3, r: f32) {
    let c = rgb(0xFFE2A0);
    for (r0, n) in [(Vec3::X, Vec3::Z), (-Vec3::X, -Vec3::Z), (Vec3::Z, -Vec3::X), (-Vec3::Z, Vec3::X)] {
        let q = |u: f32, v: f32| m + r0 * u * r + Vec3::Y * v * r * 1.3 + n * r;
        l.poly([q(-1.0, -1.0), q(1.0, -1.0), q(1.0, 1.0), q(-1.0, 1.0)], [c; 4], mat::LAMP);
        l.flat([m + r0 * -1.4 * r + n * 1.4 * r + Vec3::Y * r * 1.3, m + r0 * 1.4 * r + n * 1.4 * r + Vec3::Y * r * 1.3, m + Vec3::Y * r * 2.3], IRON);
    }
}

fn disc(l: &mut Layer, f: &Frame, u: f32, v: f32, r: f32, d: f32, c: Rgb, m: i8) {
    let p = [0, 1, 2, 3, 4, 5, 6, 7].map(|i| {
        let a = (i as f32 + 0.5) * std::f32::consts::FRAC_PI_4;
        f.at(u + a.cos() * r, v + a.sin() * r, d)
    });
    l.poly(p, [c; 8], m);
}

/// Smooth low poly ball for leaves and flowers.
fn blob(l: &mut Layer, m: Vec3, r: f32, c: Rgb) {
    const N: usize = 6;
    let (v, idx) = l.room(2 + 2 * N);
    let b = v.len() as u16;
    v.push(vertex(m + Vec3::Y * r, Vec3::Y, mul(c, 1.08), mat::LEAF));
    for (ring, (y, s)) in [(0.45, 0.89), (-0.45, 0.89)].into_iter().enumerate() {
        for i in 0..N {
            let a = (i as f32 + ring as f32 * 0.5) / N as f32 * std::f32::consts::TAU;
            let n = vec3(a.cos() * s, y, a.sin() * s);
            v.push(vertex(m + n * r, n, mul(c, if ring == 0 { 1.0 } else { 0.8 }), mat::LEAF));
        }
    }
    v.push(vertex(m - Vec3::Y * r, -Vec3::Y, mul(c, 0.7), mat::LEAF));
    let n = N as u16;
    for i in 0..n {
        let j = (i + 1) % n;
        let (u0, u1, d0, d1) = (b + 1 + i, b + 1 + j, b + 1 + n + i, b + 1 + n + j);
        idx.extend([b, u1, u0, u0, u1, d0, u1, d1, d0, d0, d1, b + 1 + 2 * n]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rng;

    #[test]
    fn random_towns_give_valid_geometry() {
        let g = Grid::new();
        let mut t = Town::new(g.cells.len());
        let mut r = Rng(3);
        let mid = g.cell_at(Vec2::ZERO).unwrap();
        let area = g.around(mid, 7);
        for _ in 0..1500 {
            t.set(area[r.below(area.len())], r.below(7) as i32, 1 + r.below(COLORS) as u8);
        }
        // Border cells have missing neighbours.
        for c in 0..g.cells.len() as u32 {
            if g.cells[c as usize].nbrs.contains(&NONE) {
                t.set(c, 0, 1);
                t.set(c, 1 + (c % 3) as i32, 2);
            }
        }
        t.update_gardens(&g);
        for k in 0..g.chunk_cells.len() {
            let m = build_chunk(&g, &t, k);
            for l in [&m.base, &m.detail, &m.foam] {
                for (v, i) in &l.parts {
                    assert!(v.iter().all(|v| v.pos.iter().all(|x| x.is_finite() && x.abs() < 200.0)));
                    assert!(i.len() % 3 == 0 && i.iter().all(|&i| (i as usize) < v.len()));
                }
            }
        }
    }

    #[test]
    fn walls_face_outwards() {
        let g = Grid::new();
        let mut t = Town::new(g.cells.len());
        let c = g.cell_at(Vec2::ZERO).unwrap();
        t.set(c, 0, 1);
        let m = build_chunk(&g, &t, g.cells[c as usize].chunk as usize);
        let (v, _) = &m.base.parts[0];
        let mid = g.cells[c as usize].center;
        let p = vec2(v[0].pos[0], v[0].pos[2]) - mid;
        assert!(p.dot(vec2(v[0].nrm[0] as f32, v[0].nrm[2] as f32)) > 0.0);
        let top = v.iter().filter(|v| v.pos[1] == GROUND && v.nrm[1] == 127).count();
        assert!(top >= 3 * g.cells[c as usize].corners.len());
    }

    /// The incremental update only rebuilds cells within `REACH` rings.
    #[test]
    fn edits_have_bounded_reach() {
        let g = Grid::new();
        let mut t = Town::new(g.cells.len());
        let mut r = Rng(9);
        let mid = g.cell_at(Vec2::ZERO).unwrap();
        for c in g.around(mid, 12) {
            for l in 0..r.below(5) {
                t.set(c, l as i32, 1 + r.below(3) as u8);
            }
        }
        t.update_gardens(&g);
        let sig = |t: &Town| -> Vec<u64> {
            (0..g.chunk_cells.len())
                .map(|k| {
                    let m = build_chunk(&g, t, k);
                    let mut h = 0u64;
                    for l in [&m.base, &m.detail] {
                        for (v, _) in &l.parts {
                            for v in v {
                                for x in v.pos {
                                    h = h.wrapping_mul(1_000_003) ^ u64::from(x.to_bits());
                                }
                            }
                        }
                    }
                    h
                })
                .collect()
        };
        let mut before = sig(&t);
        for _ in 0..12 {
            let area = g.around(mid, 8);
            let c = area[r.below(area.len())];
            let l = r.below(5) as i32;
            t.set(c, l, if t.solid(c, l) { 0 } else { 2 });
            let mut dirty: Vec<u32> = g.around(c, REACH).iter().map(|&c| g.cells[c as usize].chunk).collect();
            for c in t.update_gardens(&g) {
                dirty.push(g.cells[c as usize].chunk);
            }
            let after = sig(&t);
            for k in 0..after.len() {
                assert!(before[k] == after[k] || dirty.contains(&(k as u32)));
            }
            before = after;
        }
    }
}
