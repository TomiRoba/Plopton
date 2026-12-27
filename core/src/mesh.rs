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

mod landmarks;
pub(crate) use landmarks::Landmark;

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
    // Patterns drawn by the fragment shader, on walls, ground and roofs.
    pub const BRICK: i8 = 6;
    pub const SIDING: i8 = 7;
    pub const PLANKS: i8 = 8;
    pub const STONE: i8 = 9;
    pub const PAVING: i8 = 10;
    pub const SHINGLES: i8 = 11;
    pub const SEAMS: i8 = 12;
    /// Lawns, leaves and crowns change their colour with the seasons.
    pub const GRASS: i8 = 13;
    pub const TREE: i8 = 14;
    /// Lamp in the colour of the vertex.
    pub const BULB: i8 = 15;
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
        if self.parts.last().is_none_or(|p| p.0.len() + n > 65_535) {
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

#[derive(Clone, Copy, PartialEq)]
enum Facade {
    Plaster,
    Brick,
    Siding,
    Planks,
    Stone,
    Timber,
}

/// Everything that makes one house differ from the next. Depends only on the
/// cell and the colour, so all storeys of a house belong together.
struct Look {
    id: u32,
    facade: Facade,
    wall: Rgb,
    tile: Rgb,
    /// Window frames, corner boards and rails.
    trim: Rgb,
    shutter: Rgb,
    door: Rgb,
}

impl Look {
    fn new(c: u32, value: u8) -> Look {
        let id = hash(c, u32::from(value), 31);
        // Independent numbers for every choice.
        let pick = |k: u32, n: u32| hash(id, k, 77) % n;
        let part = |k: u32| pick(k, 1000) as f32 / 999.0;
        let (wall, tile) = PALETTE[value as usize - 1];
        let (wall, tile) = (rgb(wall), rgb(tile));
        let facade = match pick(0, 16) {
            0..=4 => Facade::Plaster,
            5..=7 => Facade::Brick,
            8 | 9 => Facade::Siding,
            10 | 11 => Facade::Planks,
            12 | 13 => Facade::Stone,
            _ => Facade::Timber,
        };
        let tint = |col: Rgb, k: u32, amount: f32| {
            let other = [[1.0, 0.95, 0.84], [0.93, 0.62, 0.42], [0.55, 0.66, 0.80], [0.42, 0.34, 0.36]][pick(k, 4) as usize];
            mul(mix(col, other, part(k + 1) * amount), 0.93 + 0.13 * part(k + 2))
        };
        let wall = tint(wall, 1, 0.17);
        let other = |k: u32| rgb(PALETTE[pick(k, COLORS as u32) as usize].1);
        let tile = tint(tile, 4, 0.13);
        Look {
            id,
            facade,
            wall: if facade == Facade::Timber { mix(wall, FRAME, 0.22) } else { wall },
            tile,
            trim: match pick(8, 8) {
                0 => mul(WOOD, 0.9),
                1 => mix(FRAME, wall, 0.45),
                2 => rgb(0xD9CDB4),
                _ => FRAME,
            },
            shutter: if pick(9, 5) < 2 { other(10) } else { mul(tile, 1.1) },
            door: if pick(11, 2) == 0 { other(12) } else { mul(tile, 0.85) },
        }
    }

    fn pick(&self, k: u32, n: u32) -> u32 {
        hash(self.id, k, 78) % n
    }

    fn material(&self) -> i8 {
        match self.facade {
            Facade::Plaster | Facade::Timber => mat::PLAIN,
            Facade::Brick => mat::BRICK,
            Facade::Siding => mat::SIDING,
            Facade::Planks => mat::PLANKS,
            Facade::Stone => mat::STONE,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Season {
    Spring,
    #[default]
    Summer,
    Autumn,
    Winter,
}

/// What a town is decorated with.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Style {
    pub season: Season,
    pub festive: bool,
}

/// Pane at which somebody may show up, `at` is the middle of its lower edge.
#[derive(Clone, Copy, Debug)]
pub struct Window {
    pub at: Vec3,
    pub n: Vec3,
    pub half: f32,
    pub height: f32,
}

/// Places where something moves or lives.
#[derive(Default)]
pub struct Spots {
    /// Where birds like to sit.
    pub perches: Vec<Vec3>,
    pub chimneys: Vec<Vec3>,
    /// Tops of roofs which are flat enough for a cat.
    pub roofs: Vec<Vec3>,
    /// Shade on terraces.
    pub seats: Vec<Vec3>,
    pub windows: Vec<Window>,
    /// Hub of the sails and the direction in which they look.
    pub mills: Vec<(Vec3, Vec3)>,
    /// Lamps of lighthouses.
    pub beacons: Vec<Vec3>,
}

#[derive(Default)]
pub struct ChunkMesh {
    pub base: Layer,
    pub detail: Layer,
    /// Foam around the shore; the normal's x is the distance to land, 0..127.
    pub foam: Layer,
    pub spots: Spots,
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

    /// Opening with a round top, `v[1]` being the height where the arch begins.
    fn arched(&self, l: &mut Layer, u: [f32; 2], v: [f32; 2], d: f32, c: Rgb, m: i8) {
        let (mid, r) = ((u[0] + u[1]) * 0.5, (u[1] - u[0]) * 0.5);
        let arc = |k: usize| {
            let a = k as f32 * std::f32::consts::PI / 6.0;
            self.at(mid + a.cos() * r, v[1] + a.sin() * r, d)
        };
        let p = [self.at(u[0], v[0], d), self.at(u[1], v[0], d), arc(0), arc(1), arc(2), arc(3), arc(4), arc(5), arc(6)];
        l.poly(p, [c; 9], m);
    }

    /// Flat beam between two points of the wall.
    fn beam(&self, l: &mut Layer, a: Vec2, b: Vec2, w: f32, d: f32, c: Rgb) {
        let s = (b - a).perp().normalize_or_zero() * w * 0.5;
        l.flat([a - s, b - s, b + s, a + s].map(|p| self.at(p.x, p.y, d)), c);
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

pub(crate) struct Builder<'a> {
    g: &'a Grid,
    t: &'a Town,
    style: Style,
    out: ChunkMesh,
}

pub fn build_chunk(g: &Grid, t: &Town, style: Style, chunk: usize) -> ChunkMesh {
    let mut b = Builder { style, ..Builder::new(g, t) };
    for &c in &g.chunk_cells[chunk] {
        b.cell(c);
    }
    for &k in &g.chunk_corners[chunk] {
        b.posts(k);
    }
    b.out
}

impl<'a> Builder<'a> {
    pub(crate) fn new(g: &'a Grid, t: &'a Town) -> Self {
        Builder { g, t, style: Style::default(), out: ChunkMesh::default() }
    }
}

impl Builder<'_> {
    fn pos(&self, corner: u32) -> Vec2 {
        self.g.corners[corner as usize].pos
    }

    pub(crate) fn terrace(&self, c: u32, l: i32) -> bool {
        l >= 1
            && self.t.solid(c, l)
            && !self.t.solid(c, l + 1)
            && hash(c, l as u32, 40) % 4 != 0
            && self.g.cells[c as usize].nbrs.iter().filter(|&&n| self.t.solid(n, l + 1)).count() >= 2
    }

    pub(crate) fn pitched(&self, c: u32, l: i32) -> bool {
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
    fn slab(&mut self, c: u32, y: f32, col: Rgb, up: bool, material: i8) {
        let cell = &self.g.cells[c as usize];
        let n = cell.corners.len();
        for i in 0..n {
            let a = v3(self.g.corners[cell.corners[i] as usize].pos, y);
            let b = v3(self.g.corners[cell.corners[(i + 1) % n] as usize].pos, y);
            let m = v3(cell.center, y);
            self.out.base.poly(if up { [m, b, a] } else { [m, a, b] }, [col; 3], material);
        }
    }

    fn cell(&mut self, c: u32) {
        self.spans(c);
        let top = self.t.top(c);
        if top < 0 {
            return;
        }
        self.out.top = self.out.top.max(ceil(top) + 1.5);
        if self.t.solid(c, 0) {
            self.ground(c);
        }
        if let Some(kind) = self.landmark(c) {
            self.tower(c, kind);
            return;
        }
        for l in 1..=top {
            if self.t.solid(c, l) {
                self.house(c, l);
            }
        }
    }

    // ---- ground ---------------------------------------------------------

    fn ground(&mut self, c: u32) {
        let (g, t) = (self.g, self.t);
        let cell = &g.cells[c as usize];
        if self.pier(c) {
            self.jetty(c);
            return;
        }
        let group = |n: u32| t.solid(n, 0);
        for i in 0..cell.nbrs.len() {
            let pier = cell.nbrs[i] != NONE && self.pier(cell.nbrs[i]);
            if t.solid(cell.nbrs[i], 0) && !pier {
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
            if pier {
                continue;
            }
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
        } else if self.market(c) {
            self.plaza_floor(c);
            self.stalls(c);
        } else {
            self.plaza(c);
        }
        self.out.spots.perches.push(v3(cell.center, GROUND + 0.02));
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

    fn plaza_floor(&mut self, c: u32) {
        let h = hash(c, 7, 7);
        let tone = [COBBLE, COBBLE, mix(COBBLE, STONE, 0.6), mix(COBBLE, rgb(0xD9A77E), 0.35)][(h >> 4 & 3) as usize];
        self.slab(c, GROUND, mul(tone, 0.95 + (h % 8) as f32 * 0.012), true, mat::PAVING);
    }

    fn plaza(&mut self, c: u32) {
        let g = self.g;
        let cell = &g.cells[c as usize];
        let h = hash(c, 7, 7);
        self.plaza_floor(c);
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
            match r % 14 {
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
                6 | 7 => {
                    // Clipped little tree in a pot
                    let b = f.at(m * 0.8, 0.0, -0.13);
                    prism(l, b, 0.06, 0.09, 6, rgb(0xB9623F));
                    prism(l, b, 0.014, 0.24, 4, WOOD);
                    blob(l, b + Vec3::Y * 0.31, 0.115, mix(GRASS, rgb(0x3F8A5C), 0.7));
                }
                _ => {}
            }
        }
        if h % 9 == 0 {
            let b = v3(self.inside(c, h, 0.45), GROUND);
            let l = &mut self.out.detail;
            prism(l, b, 0.018, 0.5, 5, IRON);
            lamp(l, b + Vec3::Y * 0.53, 0.036);
        } else if cell.nbrs.iter().all(|&n| self.landmark_free(n)) && !self.t.solid(c, 2) {
            self.seasonal(c, hash(c, 13, 0));
        }
    }

    /// Mills need room for their sails.
    fn landmark_free(&self, n: u32) -> bool {
        n == NONE || self.landmark(n).is_none()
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
        self.slab(c, GROUND + 0.012, mul(GRASS, 0.95 + (h % 10) as f32 * 0.01), true, mat::GRASS);
        let center = self.g.cells[c as usize].center;
        if h % 5 < 2 {
            let b = v3(center, GROUND);
            let k = 0.85 + (h >> 8 & 15) as f32 * 0.03;
            let leaf = mix(GRASS, rgb(if h % 7 == 0 { 0xE79A4C } else { 0x4C8C4A }), 0.6);
            self.tree(b, k, leaf);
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
            self.slab(c, floor(l), mul(WOOD, 0.95), false, mat::PLAIN);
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
            || l >= 2 && n != NONE && self.bridge(n, l).is_some_and(|k| k % 2 == self.back(n, c) % 2)
    }

    fn wall(&mut self, c: u32, i: usize, l: i32) {
        let (g, t) = (self.g, self.t);
        let value = t.get(c, l);
        let look = Look::new(c, value);
        let col = mul(look.wall, 0.98 + (hash(c, l as u32, 3) % 5) as f32 * 0.01);
        let f = self.frame(c, i, floor(l));
        let low = if t.solid(c, l - 1) && l > 1 { 0.97 } else { 0.84 };
        let high = if t.solid(c, l + 1) { 1.0 } else { 0.92 };
        self.out.base.poly(
            [f.at(0.0, 0.0, 0.0), f.at(f.w, 0.0, 0.0), f.at(f.w, STOREY, 0.0), f.at(0.0, STOREY, 0.0)],
            [mul(col, low), mul(col, low), mul(col, high), mul(col, high)],
            look.material(),
        );
        let y = floor(l);
        if l == 1 && t.solid(c, 0) {
            self.band(c, i, [y, y + 0.07], 0.022, STONE, &|n| t.solid(n, l));
        }
        if t.solid(c, l + 1) && t.get(c, l + 1) != value {
            self.band(c, i, [y + STOREY - 0.03, y + STOREY + 0.025], 0.03, mix(look.trim, look.wall, 0.25), &|n| t.solid(n, l));
        }

        let h = hash(c, i as u32, 30 + l as u32);
        let r = h % 100;
        let door = self.door(c, i, l);
        let mut opening = true;
        if door {
            self.doorway(&f, h, &look);
        } else if self.clock(c, i, l) {
            let d = &mut self.out.detail;
            let m = f.w * 0.5;
            disc(d, &f, m, 0.45, 0.2, 0.014, look.trim, mat::PLAIN);
            disc(d, &f, m, 0.45, 0.165, 0.024, rgb(0xFFF6DC), mat::PLAIN);
            f.beam(d, vec2(m, 0.45), vec2(m, 0.57), 0.02, 0.03, IRON);
            f.beam(d, vec2(m, 0.45), vec2(m + 0.075, 0.41), 0.024, 0.032, IRON);
        } else if f.w > 0.4 && r < 80 {
            let m = f.w * 0.5;
            if f.w > 1.15 {
                self.window(&f, m - 0.27, h, &look);
                self.window(&f, m + 0.27, h, &look);
            } else {
                self.window(&f, m, h, &look);
            }
            let n = g.cells[c as usize].nbrs[i];
            if r < 10 && l >= 2 && f.w > 0.7 && f.w <= 1.15 && !t.solid(n, l - 1) && !t.solid(n, l + 1) {
                self.balcony(&f, m);
            }
        } else {
            opening = false;
        }
        self.facade(&f, h, l, &look, opening);
        self.extras(&f, h, l, &look, opening, door, self.pitched(c, l));
    }

    /// High single towers carry a clock.
    fn clock(&self, c: u32, i: usize, l: i32) -> bool {
        let nbrs = &self.g.cells[c as usize].nbrs;
        l >= 4
            && self.pitched(c, l)
            && self.frame(c, i, 0.0).w > 0.55
            && nbrs.iter().all(|&n| !self.t.solid(n, l))
            && hash(c, l as u32, 33) % 5 < 2
    }

    /// Boards, beams and corner stones, depending on what the wall is made of.
    fn facade(&mut self, f: &Frame, h: u32, l: i32, look: &Look, opening: bool) {
        let d = &mut self.out.detail;
        let (w, col) = (f.w, look.wall);
        match look.facade {
            Facade::Plaster => {
                if l == 1 && look.pick(1, 3) == 0 {
                    f.rect(d, [0.0, w], [0.07, 0.23], 0.007, mul(col, 0.82), mat::PLAIN);
                }
                // Bricks showing through the plaster.
                for s in 0..3 {
                    let q = hash(h, s, 32);
                    let u = (q % 97) as f32 / 97.0 * (w - 0.1).max(0.0);
                    let v = 0.05 + (q >> 8) as f32 % 11.0 * 0.068;
                    if u < w * 0.16 || u > w * 0.84 - 0.1 || w > 1.3 || !opening {
                        let k = 0.88 + (q >> 16 & 15) as f32 * 0.012;
                        f.cube(d, [u, u + 0.1], [v, v + 0.042], [0.0, 0.01], mul(col, k));
                    }
                }
            }
            Facade::Siding | Facade::Planks => {
                for u in [0.0, w - 0.045] {
                    f.rect(d, [u, u + 0.045], [0.0, STOREY], 0.012, look.trim, mat::PLAIN);
                }
            }
            Facade::Brick | Facade::Stone => {
                let stone = if look.pick(2, 2) == 0 { mix(col, STONE_LIGHT, 0.6) } else { mul(col, 0.8) };
                for k in 0..5 {
                    let (v, s) = (0.01 + k as f32 * 0.172, if k % 2 == 0 { 0.11 } else { 0.065 });
                    f.rect(d, [0.0, s], [v, v + 0.155], 0.01, stone, mat::PLAIN);
                    f.rect(d, [w - s, w], [v, v + 0.155], 0.01, stone, mat::PLAIN);
                }
            }
            Facade::Timber => {
                let wood = [mul(WOOD, 0.8), mul(WOOD, 1.1), mix(WOOD, IRON, 0.7)][look.pick(3, 3) as usize];
                let (z, e) = (0.013, w - 0.022);
                f.beam(d, vec2(0.022, 0.0), vec2(0.022, STOREY), 0.044, z, wood);
                f.beam(d, vec2(e, 0.0), vec2(e, STOREY), 0.044, z, wood);
                f.beam(d, vec2(0.0, STOREY - 0.025), vec2(w, STOREY - 0.025), 0.05, z, wood);
                let doorway = opening && l >= 1 && h % 100 >= 80;
                if w > 0.5 && !doorway {
                    f.beam(d, vec2(0.0, 0.22), vec2(w, 0.22), 0.036, z, wood);
                    if look.pick(4, 2) == 0 {
                        f.beam(d, vec2(0.03, 0.03), vec2(w * 0.5, 0.21), 0.034, z - 0.002, wood);
                        f.beam(d, vec2(w - 0.03, 0.03), vec2(w * 0.5, 0.21), 0.034, z - 0.002, wood);
                    } else {
                        for k in 1..4 {
                            let u = w * k as f32 * 0.25;
                            f.beam(d, vec2(u, 0.0), vec2(u, 0.21), 0.03, z - 0.002, wood);
                        }
                    }
                }
                if !opening {
                    f.beam(d, vec2(0.03, 0.24), vec2(e, STOREY - 0.05), 0.036, z - 0.002, wood);
                    f.beam(d, vec2(e, 0.24), vec2(0.03, STOREY - 0.05), 0.036, z - 0.003, wood);
                }
            }
        }
    }

    /// Things people add to their houses.
    #[allow(clippy::too_many_arguments)]
    fn extras(&mut self, f: &Frame, h: u32, l: i32, look: &Look, opening: bool, door: bool, eaves: bool) {
        let d = &mut self.out.detail;
        let w = f.w;
        let q = hash(h, 5, 34);
        if look.pick(5, 6) == 0 && l <= 3 && q % 4 < 3 - l as u32 / 2 {
            // Ivy climbing up along one edge
            let side = if q >> 4 & 1 == 0 { 0.07 } else { w - 0.07 };
            let leaf = mix(GRASS, rgb(0x3C7A48), 0.35 + (q >> 5 & 3) as f32 * 0.15);
            for k in 0..8 {
                let r = hash(q, k, 35);
                let u = side + ((r % 100) as f32 / 100.0 - 0.5) * 0.15;
                let v = k as f32 * 0.108 + (r >> 8 & 7) as f32 * 0.008;
                blob(d, f.at(u, v, 0.0), 0.062 + (r >> 12 & 3) as f32 * 0.012, mul(leaf, 0.9 + (r >> 16 & 7) as f32 * 0.03));
            }
        }
        if look.pick(6, 4) == 0 && w > 0.5 && q >> 8 & 1 == 0 {
            f.cube(d, [w - 0.085, w - 0.06], [0.0, STOREY], [0.01, 0.036], mix(IRON, look.trim, 0.35));
        }
        if look.pick(7, 5) == 0 && eaves && w > 0.4 {
            // Row of little blocks under the roof
            let n = (w / 0.11) as i32;
            for k in 0..n {
                let u = (k as f32 + 0.5) * w / n as f32;
                f.cube(d, [u - 0.022, u + 0.022], [STOREY - 0.1, STOREY - 0.05], [0.0, 0.035], look.trim);
            }
        }
        if door && w > 0.62 && q >> 10 & 3 == 0 {
            // Shop sign
            let u = w * 0.5 - 0.24;
            f.cube(d, [u - 0.008, u + 0.008], [0.6, 0.615], [0.0, 0.2], IRON);
            f.cube(d, [u - 0.012, u + 0.012], [0.45, 0.59], [0.05, 0.19], look.shutter);
            d.flat([f.at(u + 0.012, 0.45, 0.05), f.at(u - 0.012, 0.45, 0.05), f.at(u - 0.012, 0.59, 0.05), f.at(u + 0.012, 0.59, 0.05)], look.shutter);
        }
        if !opening && w > 0.45 {
            match q >> 12 & 3 {
                0 => lamp(d, f.at(w * 0.5, 0.5, 0.05), 0.032),
                1 => {
                    // Blind niche
                    f.arched(d, [w * 0.5 - 0.1, w * 0.5 + 0.1], [0.28, 0.5], 0.012, mul(look.wall, 0.84), mat::PLAIN);
                }
                _ => {}
            }
        }
    }

    fn window(&mut self, f: &Frame, m: f32, h: u32, look: &Look) {
        let trim = look.trim;
        let lit = mul(GLASS, if h >> 9 & 7 < 4 { 1.0 } else { 0.72 });
        let kind = look.pick(10, 8);
        let (mut hw, v0, mut v1) = (if f.w < 0.6 { 0.085 } else { 0.115 }, 0.3, 0.62);
        let mut bars = 1;
        self.out.spots.windows.push(Window { at: f.at(m, v0 + 0.01, 0.032), n: f.n, half: 0.07, height: 0.26 });
        let (b, d) = (&mut self.out.base, &mut self.out.detail);
        match kind {
            0 | 1 => {
                // Round top
                v1 = 0.54;
                hw *= 0.9;
                f.arched(b, [m - hw - 0.03, m + hw + 0.03], [v0 - 0.03, v1], 0.012, trim, mat::PLAIN);
                f.arched(b, [m - hw, m + hw], [v0, v1], 0.022, lit, mat::GLASS);
            }
            2 => {
                // Porthole
                disc(b, f, m, 0.46, 0.15, 0.012, trim, mat::PLAIN);
                disc(b, f, m, 0.46, 0.115, 0.022, lit, mat::GLASS);
                f.rect(d, [m - 0.008, m + 0.008], [0.36, 0.56], 0.03, trim, mat::PLAIN);
                f.rect(d, [m - 0.1, m + 0.1], [0.452, 0.468], 0.03, trim, mat::PLAIN);
                return;
            }
            _ => {
                match kind {
                    3 if f.w > 0.7 && f.w < 1.15 => {
                        hw = 0.18;
                        v1 = 0.57;
                        bars = 2;
                    }
                    4 => (hw, v1) = (hw * 0.78, 0.68),
                    5 => v1 = 0.55,
                    _ => {}
                }
                f.rect(b, [m - hw - 0.03, m + hw + 0.03], [v0 - 0.03, v1 + 0.03], 0.012, trim, mat::PLAIN);
                f.rect(b, [m - hw, m + hw], [v0, v1], 0.022, lit, mat::GLASS);
            }
        }
        for k in 1..=bars {
            let u = m - hw + 2.0 * hw * k as f32 / (bars + 1) as f32;
            f.rect(d, [u - 0.008, u + 0.008], [v0, v1], 0.03, trim, mat::PLAIN);
        }
        if kind != 5 {
            let y = v0 + (v1 - v0) * 0.6;
            f.rect(d, [m - hw, m + hw], [y - 0.008, y + 0.008], 0.03, trim, mat::PLAIN);
        }
        f.cube(d, [m - hw - 0.05, m + hw + 0.05], [v0 - 0.055, v0 - 0.025], [0.0, 0.055], trim);
        if kind == 6 {
            // Little roof over the window
            f.cube(d, [m - hw - 0.05, m + hw + 0.05], [v1 + 0.04, v1 + 0.07], [0.0, 0.07], look.shutter);
        }
        if look.pick(12, 5) < 3 && f.w > 0.55 && 2.0 * hw + 0.3 < f.w {
            for x in [m - hw - 0.115, m + hw + 0.035] {
                f.cube(d, [x, x + 0.08], [v0 - 0.02, v1 + 0.02], [0.0, 0.025], look.shutter);
            }
        }
        if h >> 12 & 7 < 1 + 2 * u32::from(look.pick(13, 4) == 0) {
            f.cube(d, [m - hw, m + hw], [v0 - 0.03, v0 + 0.03], [0.05, 0.12], rgb(0xB9623F));
            for k in 0..3 {
                let bloom = rgb([0xE36F86, 0xF2C14E, 0xF7F3E3, 0x9A7BC0][look.pick(14, 4) as usize]);
                let col = if h >> (15 + k) & 1 == 0 { mul(GRASS, 0.85) } else { bloom };
                blob(d, f.at(m + (k as f32 - 1.0) * hw * 0.7, v0 + 0.05, 0.085), 0.04, col);
            }
        }
    }

    fn doorway(&mut self, f: &Frame, h: u32, look: &Look) {
        let m = f.w * 0.5;
        let double = look.pick(15, 4) == 0 && f.w > 0.75;
        let arched = look.pick(16, 3) == 0;
        let hw = if double { 0.17 } else { 0.115 };
        let top = if arched { 0.36 } else { 0.48 };
        let crown = if arched { top + hw } else { top };
        let b = &mut self.out.base;
        if arched {
            f.arched(b, [m - hw - 0.03, m + hw + 0.03], [0.0, top], 0.026, look.trim, mat::PLAIN);
            f.arched(b, [m - hw, m + hw], [0.03, top], 0.034, look.door, mat::PLANKS);
        } else {
            f.rect(b, [m - hw - 0.03, m + hw + 0.03], [0.0, top + 0.03], 0.026, look.trim, mat::PLAIN);
            f.rect(b, [m - hw, m + hw], [0.03, top], 0.034, look.door, mat::PLAIN);
        }
        let d = &mut self.out.detail;
        f.cube(d, [m - hw - 0.05, m + hw + 0.05], [0.0, 0.035], [0.0, 0.12], STONE_LIGHT);
        if double {
            f.rect(d, [m - 0.006, m + 0.006], [0.03, crown], 0.037, mul(look.door, 0.6), mat::PLAIN);
        }
        if !arched {
            for x in if double { [m - 0.085, m + 0.085] } else { [m, m] } {
                f.rect(d, [x - 0.055, x + 0.055], [0.3, 0.43], 0.04, GLASS, mat::GLASS);
            }
        }
        f.rect(d, [m + hw * 0.6, m + hw * 0.6 + 0.02], [0.2, 0.23], 0.042, rgb(0xE9C46A), mat::PLAIN);
        match h >> 7 & 3 {
            0 | 1 => {
                // Striped awning
                let (y1, y0) = (crown + 0.15, crown + 0.05);
                let w = (hw + 0.085) * 0.4;
                for k in 0..5 {
                    let u0 = m + w * (k as f32 - 2.5);
                    let col = if k % 2 == 0 { FRAME } else { mix(look.shutter, look.wall, 0.3) };
                    let p = [f.at(u0, y0, 0.18), f.at(u0 + w, y0, 0.18), f.at(u0 + w, y1, 0.0), f.at(u0, y1, 0.0)];
                    d.flat(p, col);
                    d.flat([p[3], p[2], p[1], p[0]].map(|q| q - Vec3::Y * 0.004), mul(col, 0.7));
                }
            }
            2 => {
                // Porch roof
                let (e, y0, y1) = (hw + 0.08, crown + 0.05, crown + 0.17);
                let tile = look.tile;
                let (a, z) = ([f.at(m - e, y0, 0.2), f.at(m - e, y0, 0.0)], [f.at(m + e, y0, 0.2), f.at(m + e, y0, 0.0)]);
                let tip = [f.at(m, y1, 0.2), f.at(m, y1, 0.0)];
                d.flat([a[0], tip[0], tip[1], a[1]], tile);
                d.flat([tip[0], z[0], z[1], tip[1]], tile);
                d.flat([a[0], z[0], tip[0]], look.trim);
                d.flat([a[1], z[1], z[0], a[0]], mul(tile, 0.6));
            }
            _ => f.cube(d, [m - hw - 0.06, m + hw + 0.06], [crown + 0.04, crown + 0.075], [0.0, 0.1], look.shutter),
        }
        if f.w > 0.7 {
            let u = m + hw + 0.115;
            f.cube(d, [u - 0.008, u + 0.008], [0.49, 0.505], [0.0, 0.06], IRON);
            lamp(d, f.at(u, 0.45, 0.05), 0.03);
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
        self.slab(c, y, mul(STONE_LIGHT, 0.95), true, mat::PAVING);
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
        match h % 4 {
            0 => {
                self.out.spots.seats.push(p + vec3(0.12, 0.0, 0.08));
                let d = &mut self.out.detail;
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
        let look = Look::new(c, value);
        let (wall, tile) = (mul(look.wall, 0.95), look.tile);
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
            if alone && (l >= 4 || l == 3 && h % 4 != 0) {
                height = ROOF * (2.0 + 0.2 * look.pick(21, 5) as f32);
            } else if n == 4 && h % 4 != 0 {
                let len = |i: usize| self.frame(c, i, 0.0).w;
                let s = usize::from(len(0) + len(2) > len(1) + len(3));
                up[s] = true;
                up[s + 2] = true;
            }
            if height == ROOF {
                height *= 0.82 + 0.11 * look.pick(22, 6) as f32;
            }
        } else if raised == 1 && n == 4 {
            let i = up.iter().position(|&u| u).unwrap();
            up[(i + 2) % 4] = true;
        }
        // Roofs which grow together share a pattern, single ones have their own.
        let kind = if joined.contains(&true) { u32::from(value) * 7 % 10 } else { look.pick(20, 10) };
        let tiles = [mat::ROOF, mat::SHINGLES, mat::SEAMS][[0, 0, 0, 0, 1, 1, 1, 1, 2, 2][kind as usize]];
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
                o.poly([apex, b, a], [tile, shade(ib), shade(ia)], tiles);
            } else {
                let push = if joined[i] { Vec3::ZERO } else { f.n * over };
                let m = (pa + pb) * 0.5 + push + Vec3::Y * height;
                o.poly([apex, m, a], [tile, tile, shade(ia)], tiles);
                o.poly([apex, b, m], [tile, shade(ib), tile], tiles);
                if !joined[i] && !against[i] {
                    let wm = (pa + pb) * 0.5 + Vec3::Y * height;
                    o.poly([pb, pa, wm], [wall; 3], look.material());
                    // Barge boards and the underside of the overhang
                    let t = Vec3::Y * 0.055;
                    let trim = look.trim;
                    o.flat([m - t, a - t, a, m], trim);
                    o.flat([b - t, m - t, m, b], trim);
                    let s = Vec3::Y * 0.02;
                    o.flat([a - t, m - t, wm - s, pa - s], mul(tile, 0.85));
                    o.flat([m - t, b - t, pb - s, wm - s], mul(tile, 0.85));
                    let d = &mut self.out.detail;
                    let (u, v) = (f.w * 0.5, height * 0.36);
                    match look.pick(23, 5) {
                        0 | 1 => {
                            disc(d, &f, u, v, 0.095, 0.012, look.trim, mat::PLAIN);
                            disc(d, &f, u, v, 0.068, 0.022, GLASS, mat::GLASS);
                        }
                        2 => {
                            f.arched(d, [u - 0.075, u + 0.075], [v - 0.12, v + 0.01], 0.012, look.trim, mat::PLAIN);
                            f.arched(d, [u - 0.05, u + 0.05], [v - 0.095, v + 0.01], 0.022, GLASS, mat::GLASS);
                        }
                        3 => {
                            // Loft door with a hoist
                            f.rect(d, [u - 0.09, u + 0.09], [v - 0.16, v + 0.08], 0.012, look.trim, mat::PLAIN);
                            f.rect(d, [u - 0.065, u + 0.065], [v - 0.14, v + 0.055], 0.02, look.door, mat::PLANKS);
                            f.cube(d, [u - 0.012, u + 0.012], [v + 0.11, v + 0.135], [0.0, 0.17], WOOD);
                            f.cube(d, [u - 0.004, u + 0.004], [v - 0.02, v + 0.11], [0.15, 0.158], IRON);
                        }
                        _ => {
                            let k = 0.4 * height;
                            f.beam(d, vec2(u, 0.02), vec2(u, height * 0.86), 0.04, 0.012, look.trim);
                            f.beam(d, vec2(u - f.w * 0.29, k), vec2(u + f.w * 0.29, k), 0.04, 0.014, look.trim);
                        }
                    }
                }
            }
            if !up[i] && !joined[i] {
                let t = Vec3::Y * 0.05;
                let o = &mut self.out.base;
                o.flat([b - t, a - t, a, b], mul(tile, 0.72));
                o.flat([pb - t, pa - t, a - t, b - t], mul(tile, 0.8));
                if self.style.festive && self.style.season == Season::Winter && look.pick(27, 5) < 2 {
                    self.eaves(a, b, look.id);
                }
            }
        }
        self.out.spots.perches.push(apex);
        let spire = height > ROOF * 1.6;
        if !spire {
            self.out.spots.roofs.push(apex);
            // Only slopes with a straight eave have room for windows.
            let slopes: Vec<usize> =
                (0..n).filter(|&i| !up[i] && !rim[i].1 && !rim[(i + 1) % n].1 && self.frame(c, i, y).w > 0.62).collect();
            self.roof_window(c, y, apex.y - y, &slopes, &look);
        }
        if spire {
            let d = &mut self.out.detail;
            prism(d, apex - Vec3::Y * 0.05, 0.012, 0.3, 4, IRON);
            d.flat([apex + vec3(0.0, 0.15, 0.0), apex + vec3(0.17, 0.19, 0.0), apex + vec3(0.0, 0.24, 0.0)], wall);
            d.flat([apex + vec3(0.0, 0.24, 0.0), apex + vec3(0.17, 0.19, 0.0), apex + vec3(0.0, 0.15, 0.0)], wall);
        } else if h >> 8 & 3 == 0 {
            let i = (h >> 12) as usize % n;
            let p = cell.center.lerp(self.pos(cell.corners[i]), 0.42);
            let o = v3(p, y + height * 0.72);
            let b = &mut self.out.base;
            match look.pick(24, 3) {
                0 => {
                    cuboid(b, o, Vec3::X, vec3(0.065, 0.24, 0.065), rgb(0xA9604A));
                    cuboid(b, o + Vec3::Y * 0.25, Vec3::X, vec3(0.082, 0.022, 0.082), STONE_LIGHT);
                }
                1 => {
                    // Wide, with two pots
                    cuboid(b, o - Vec3::Y * 0.04, Vec3::X, vec3(0.11, 0.2, 0.06), mul(look.wall, 0.95));
                    cuboid(b, o + Vec3::Y * 0.17, Vec3::X, vec3(0.125, 0.018, 0.075), STONE);
                    for x in [-0.055, 0.055] {
                        prism(b, o + vec3(x, 0.18, 0.0), 0.032, 0.1, 6, rgb(0xB9623F));
                    }
                }
                _ => {
                    prism(b, o - Vec3::Y * 0.24, 0.06, 0.46, 7, STONE);
                    prism(b, o + Vec3::Y * 0.2, 0.078, 0.035, 7, mul(STONE, 0.75));
                }
            }
            self.out.spots.chimneys.push(o + Vec3::Y * 0.3);
        }
    }

    /// Dormer or skylight on one of the slopes.
    fn roof_window(&mut self, c: u32, y: f32, height: f32, slopes: &[usize], look: &Look) {
        let kind = look.pick(25, 7);
        if kind > 3 || slopes.is_empty() {
            return;
        }
        let i = slopes[look.pick(26, slopes.len() as u32) as usize];
        let f = self.frame(c, i, y);
        let m = f.w * 0.5;
        let depth = -(v3(self.g.cells[c as usize].center, y) - f.at(m, 0.0, 0.0)).dot(f.n);
        // The roof surface as height over depth, from the overhanging eave to the top.
        let slope = (height + 0.075) / (depth + 0.1).max(0.2);
        let surface = |d: f32| (0.1 - d) * slope - 0.075;
        if kind < 2 {
            let (w, d0) = (0.115, -0.2 * depth);
            let v0 = surface(d0) + 0.03;
            let (v1, ridge) = (v0 + 0.18, v0 + 0.3);
            let back = |v: f32| (0.1 - (v + 0.075) / slope).max(-depth * 0.98);
            let b = &mut self.out.base;
            let cheek = mul(look.wall, 0.9);
            f.rect(b, [m - w, m + w], [v0 - 0.06, v1], d0, look.wall, mat::PLAIN);
            b.flat([f.at(m - w, v1, d0), f.at(m + w, v1, d0), f.at(m, ridge, d0)], look.wall);
            b.flat([f.at(m - w, v0 - 0.02, d0), f.at(m - w, v1, d0), f.at(m - w, v1, back(v1))], cheek);
            b.flat([f.at(m + w, v1, d0), f.at(m + w, v0 - 0.02, d0), f.at(m + w, v1, back(v1))], cheek);
            let (e, d1, low) = (w + 0.035, d0 + 0.05, v1 - 0.03);
            let tip = [f.at(m, ridge + 0.015, d1), f.at(m, ridge + 0.015, back(ridge))];
            b.flat([f.at(m - e, low, d1), tip[0], tip[1], f.at(m - e, low, back(low))], mul(look.tile, 0.95));
            b.flat([tip[0], f.at(m + e, low, d1), f.at(m + e, low, back(low)), tip[1]], mul(look.tile, 0.95));
            f.rect(b, [m - 0.07, m + 0.07], [v0 - 0.01, v1 - 0.015], d0 + 0.01, look.trim, mat::PLAIN);
            f.rect(b, [m - 0.05, m + 0.05], [v0 + 0.01, v1 - 0.035], d0 + 0.018, GLASS, mat::GLASS);
        } else {
            let l = &mut self.out.detail;
            for (w, k0, k1, lift, col, material) in
                [(0.1, 0.3, 0.62, 0.02, look.trim, mat::PLAIN), (0.075, 0.34, 0.58, 0.03, GLASS, mat::GLASS)]
            {
                let p = |u: f32, k: f32| f.at(m + u, surface(-k * depth) + lift, lift - k * depth);
                l.poly([p(-w, k0), p(w, k0), p(w, k1), p(-w, k1)], [col; 4], material);
            }
        }
    }

    /// Arches below the outer edge of a block that hangs over an open space.
    fn arches(&mut self, c: u32, l: i32) {
        const SEGMENTS: usize = 8;
        let (g, t) = (self.g, self.t);
        let (nbrs, value) = (&g.cells[c as usize].nbrs, t.get(c, l));
        let col = mul(Look::new(c, value).wall, 0.93);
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
    blob_of(l, m, r, c, mat::LEAF);
}

fn blob_of(l: &mut Layer, m: Vec3, r: f32, c: Rgb, material: i8) {
    const N: usize = 6;
    let (v, idx) = l.room(2 + 2 * N);
    let b = v.len() as u16;
    v.push(vertex(m + Vec3::Y * r, Vec3::Y, mul(c, 1.08), material));
    for (ring, (y, s)) in [(0.45, 0.89), (-0.45, 0.89)].into_iter().enumerate() {
        for i in 0..N {
            let a = (i as f32 + ring as f32 * 0.5) / N as f32 * std::f32::consts::TAU;
            let n = vec3(a.cos() * s, y, a.sin() * s);
            v.push(vertex(m + n * r, n, mul(c, if ring == 0 { 1.0 } else { 0.8 }), material));
        }
    }
    v.push(vertex(m - Vec3::Y * r, -Vec3::Y, mul(c, 0.7), material));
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

    const WINTER: Style = Style { season: Season::Winter, festive: true };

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
            let m = build_chunk(&g, &t, WINTER, k);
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
        let m = build_chunk(&g, &t, Style::default(), g.cells[c as usize].chunk as usize);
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
                    let m = build_chunk(&g, t, WINTER, k);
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
