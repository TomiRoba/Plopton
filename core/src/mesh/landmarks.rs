//! Special places which certain combinations of blocks turn into, and the
//! decorations that come with a season.

use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Landmark {
    /// Five or more storeys of one colour alone on the shore.
    Lighthouse,
    /// Three storeys alone in an open field.
    Windmill,
}

impl Builder<'_> {
    /// Ground without anything on it or above it.
    fn open(&self, c: u32) -> bool {
        self.t.top(c) == 0
    }

    pub(crate) fn landmark(&self, c: u32) -> Option<Landmark> {
        let top = self.t.top(c);
        if top != 3 && top < 5 || !(0..top).all(|l| self.t.solid(c, l)) {
            return None;
        }
        let nbrs = &self.g.cells[c as usize].nbrs;
        if nbrs.iter().any(|&n| self.t.top(n) > 0) {
            return None;
        }
        let water = nbrs.iter().filter(|&&n| self.t.top(n) < 0).count();
        let v = self.t.get(c, top);
        match top {
            3 if water == 0 => Some(Landmark::Windmill),
            5.. if water >= 2 && (1..top).all(|l| self.t.get(c, l) == v) => Some(Landmark::Lighthouse),
            _ => None,
        }
    }

    /// The end of a quay in front of a single house.
    pub(crate) fn pier(&self, c: u32) -> bool {
        if !self.open(c) {
            return false;
        }
        let mut land = self.g.cells[c as usize].nbrs.iter().filter(|&&n| self.t.solid(n, 0));
        matches!((land.next(), land.next()), (Some(&n), None) if self.t.solid(n, 1))
    }

    fn square(&self, c: u32) -> bool {
        let nbrs = &self.g.cells[c as usize].nbrs;
        self.open(c) && nbrs.len() > 3 && nbrs.iter().all(|&n| self.open(n))
    }

    /// The middle of an open square close to a house.
    pub(crate) fn market(&self, c: u32) -> bool {
        self.square(c)
            && !self.t.garden[c as usize]
            && self.g.cells[c as usize].nbrs.iter().all(|&n| !self.square(n) || hash(n, 0, 90) > hash(c, 0, 90))
            && self.g.around(c, 2).into_iter().any(|n| self.t.solid(n, 1))
    }

    /// Side from which something can be hung across a gap between two houses.
    fn span(&self, c: u32, l: i32) -> Option<usize> {
        let nbrs = &self.g.cells[c as usize].nbrs;
        if l < 2 || nbrs.len() != 4 || self.t.solid(c, l) || self.t.solid(c, l + 1) || self.t.solid(c, l - 1) {
            return None;
        }
        let s = |i: usize| self.t.solid(nbrs[i], l);
        let i = match (s(0) && s(2), s(1) && s(3)) {
            (true, false) => 0,
            (false, true) => 1,
            _ => return None,
        };
        [nbrs[i], nbrs[i + 2]].iter().all(|&n| self.landmark(n).is_none()).then_some(i)
    }

    pub(crate) fn bridge(&self, c: u32, l: i32) -> Option<usize> {
        // Every second storey at most, so there is always room to walk below.
        if hash(c, 0, 62) % 2 != l as u32 % 2 || hash(c, l as u32, 63) % 4 == 0 {
            return None;
        }
        self.span(c, l).filter(|&i| self.frame(c, i, 0.0).w > 0.45 && self.frame(c, i + 2, 0.0).w > 0.45)
    }

    /// Bridges, clothes lines and garlands above a cell.
    pub(super) fn spans(&mut self, c: u32) {
        let (g, t) = (self.g, self.t);
        let cell = &g.cells[c as usize];
        if cell.nbrs.len() != 4 {
            return;
        }
        let (a, b) = (t.top(cell.nbrs[0]).min(t.top(cell.nbrs[2])), t.top(cell.nbrs[1]).min(t.top(cell.nbrs[3])));
        for l in (t.top(c) + 1).max(2)..=a.max(b) {
            if let Some(i) = self.bridge(c, l) {
                self.footbridge(c, i, l);
            } else if let Some(i) = self.span(c, l) {
                let (f, g) = (self.frame(c, i, floor(l) + 0.6), self.frame(c, i + 2, floor(l) + 0.6));
                let ends = (f.at(f.w * 0.5, 0.0, 0.0), g.at(g.w * 0.5, 0.0, 0.0));
                match hash(c, l as u32, 60) % 5 {
                    0 | 1 if self.style.festive => self.garland(ends, hash(c, l as u32, 64)),
                    0..=2 => self.laundry(ends, hash(c, l as u32, 60)),
                    _ => {}
                }
            }
        }
    }

    fn footbridge(&mut self, c: u32, i: usize, l: i32) {
        const N: usize = 6;
        let (f, g) = (self.frame(c, i, floor(l)), self.frame(c, i + 2, floor(l)));
        let (a, b) = (f.at(f.w * 0.5, 0.0, 0.0), g.at(g.w * 0.5, 0.0, 0.0));
        let side = (b - a).cross(Vec3::Y).normalize_or(Vec3::X) * 0.14;
        let at = |k: usize| {
            let t = k as f32 / N as f32;
            a.lerp(b, t) + Vec3::Y * (0.02 + 0.32 * t * (1.0 - t))
        };
        let (deck, rail) = (mul(WOOD, 1.45), mul(WOOD, 1.0));
        for k in 0..N {
            let (p, q) = (at(k), at(k + 1));
            beam(&mut self.out.base, p, q, side, 0.05, mul(deck, if k % 2 == 0 { 1.0 } else { 0.92 }));
            let d = &mut self.out.detail;
            for s in [side, -side] {
                let up = Vec3::Y * 0.2;
                beam(d, p + s * 0.93 + up, q + s * 0.93 + up, side * 0.09, 0.024, rail);
                if k > 0 {
                    prism(d, p + s * 0.93, 0.011, 0.2, 4, rail);
                }
            }
        }
    }

    fn rope(&mut self, (a, b): (Vec3, Vec3), c: Rgb) -> impl Fn(f32) -> Vec3 {
        let at = move |t: f32| a.lerp(b, t) - Vec3::Y * (0.28 * t * (1.0 - t));
        let d = &mut self.out.detail;
        let up = Vec3::Y * 0.008;
        for k in 0..6 {
            let (p, q) = (at(k as f32 / 6.0), at((k + 1) as f32 / 6.0));
            d.flat([p - up, q - up, q + up, p + up], c);
            d.flat([q - up, p - up, p + up, q + up], c);
        }
        at
    }

    fn laundry(&mut self, ends: (Vec3, Vec3), h: u32) {
        let at = self.rope(ends, FRAME);
        let d = &mut self.out.detail;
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

    /// Bulbs in winter, paper lanterns in summer, flags in between.
    fn garland(&mut self, ends: (Vec3, Vec3), h: u32) {
        let at = self.rope(ends, IRON);
        let d = &mut self.out.detail;
        for k in 0..7 {
            let t = (k as f32 + 0.5) / 7.0;
            let (p, col) = (at(t), gay(h.wrapping_add(k)));
            match self.style.season {
                Season::Winter => gem(d, p - Vec3::Y * 0.03, 0.026, 0.034, col),
                Season::Summer if k % 2 == 1 => gem(d, p - Vec3::Y * 0.075, 0.06, 0.07, col),
                Season::Summer => {}
                _ => {
                    let (q, tip) = (at(t + 0.1), at(t + 0.05) - Vec3::Y * 0.11);
                    d.poly([p, tip, q], [col; 3], mat::LEAF);
                    d.poly([q, tip, p], [col; 3], mat::LEAF);
                }
            }
        }
    }

    /// Fairy lights below the edge of a roof.
    pub(super) fn eaves(&mut self, a: Vec3, b: Vec3, h: u32) {
        let n = (a.distance(b) / 0.13).max(1.0) as u32;
        for k in 0..n {
            let p = a.lerp(b, (k as f32 + 0.5) / n as f32) - Vec3::Y * 0.075;
            gem(&mut self.out.detail, p, 0.018, 0.024, gay(h.wrapping_add(k)));
        }
    }

    /// Distance from the middle to the closest side.
    fn room(&self, c: u32) -> f32 {
        let m = self.g.cells[c as usize].center;
        let n = self.g.cells[c as usize].nbrs.len();
        (0..n)
            .map(|i| {
                let f = self.frame(c, i, 0.0);
                (v3(m, 0.0) - f.o).dot(f.n).abs()
            })
            .fold(f32::MAX, f32::min)
    }

    pub(super) fn tower(&mut self, c: u32, kind: Landmark) {
        let top = self.t.top(c);
        let look = Look::new(c, self.t.get(c, top));
        let m = self.g.cells[c as usize].center;
        // Mills stand in a field, there is room for a stout one.
        let r = self.room(c) * if kind == Landmark::Windmill { 1.22 } else { 0.96 };
        self.plaza_floor(c);
        // Doors and windows look towards land, or anywhere in a field.
        let way = self.g.cells[c as usize].nbrs.iter().position(|&n| self.t.solid(n, 0)).unwrap_or(hash(c, 3, 91) as usize % 3);
        let n = self.frame(c, way, 0.0).n;
        let (y0, y1) = (GROUND, ceil(top));
        let turn = f32::atan2(n.z, n.x);
        turret(&mut self.out.base, v3(m, y0), [r * 1.06, r * 1.02], 0.09, turn, STONE, mat::PLAIN);
        match kind {
            Landmark::Lighthouse => {
                let slim = |y: f32| r * (1.0 - 0.36 * ((y - y0) / (y1 - y0)).powf(0.8));
                for l in 1..=top {
                    let (a, b) = (floor(l).max(y0), ceil(l));
                    let col = if l % 2 == 1 { FRAME } else { look.wall };
                    turret(&mut self.out.base, v3(m, a), [slim(a), slim(b)], b - a, turn, col, mat::PLAIN);
                }
                self.tower_door(m, y0, n, slim(y0) * 0.952, &look);
                for l in 2..=top {
                    let side = if l % 2 == 0 { n } else { -n };
                    let y = floor(l) + 0.42;
                    self.tower_window(m, y, side, slim(y) * 0.951, &look);
                }
                // Gallery, lamp and dome
                let s = slim(y1);
                let at = v3(m, y1);
                turret(&mut self.out.base, at - Vec3::Y * 0.04, [s * 1.1, s * 1.42], 0.07, turn, look.trim, mat::PLAIN);
                let d = &mut self.out.detail;
                ring(d, at + Vec3::Y * 0.03, s * 1.36, 0.16, turn);
                turret(&mut self.out.base, at + Vec3::Y * 0.03, [s * 0.72, s * 0.72], 0.06, turn, look.wall, mat::PLAIN);
                turret(&mut self.out.base, at + Vec3::Y * 0.09, [s * 0.62, s * 0.62], 0.24, turn, rgb(0xFFE2A0), mat::LAMP);
                for k in 0..SIDES / 2 {
                    let a = turn + (k as f32 * 2.0 + 0.5) * std::f32::consts::TAU / SIDES as f32;
                    prism(d, at + vec3(a.cos() * s * 0.64, 0.09, a.sin() * s * 0.64), 0.011, 0.24, 4, IRON);
                }
                cone(&mut self.out.base, at + Vec3::Y * 0.33, s * 0.95, s * 0.95, look.tile, mat::PLAIN);
                prism(d, at + Vec3::Y * (0.3 + s * 0.95), 0.012, 0.2, 4, IRON);
                let crown = at + Vec3::Y * (0.5 + s * 0.95);
                self.out.spots.perches.push(crown);
                self.out.spots.beacons.push(at + Vec3::Y * 0.21);
                self.out.top = self.out.top.max(crown.y + 0.2);
            }
            Landmark::Windmill => {
                let slim = |y: f32| r * (1.0 - 0.26 * (y - y0) / (y1 - y0));
                let mid = floor(2);
                let body = mix(look.wall, FRAME, 0.45);
                turret(&mut self.out.base, v3(m, y0), [slim(y0), slim(mid)], mid - y0, turn, mix(STONE_LIGHT, look.wall, 0.12), mat::STONE);
                turret(&mut self.out.base, v3(m, mid), [slim(mid) * 1.06, slim(mid) * 1.06], 0.05, turn, look.trim, mat::PLAIN);
                turret(&mut self.out.base, v3(m, mid + 0.05), [slim(mid), slim(y1)], y1 - mid - 0.05, turn, body, mat::PLAIN);
                self.tower_door(m, y0, n, slim(y0) * 0.952, &look);
                self.tower_window(m, floor(2) + 0.36, n, slim(floor(2) + 0.36) * 0.951, &look);
                self.tower_window(m, floor(2) + 0.36, -n, slim(floor(2) + 0.36) * 0.951, &look);
                self.tower_window(m, floor(3) + 0.2, -n, slim(floor(3) + 0.2) * 0.951, &look);
                let s = slim(y1);
                turret(&mut self.out.base, v3(m, y1 - 0.02), [s * 1.2, s * 1.2], 0.04, turn, mul(look.tile, 0.75), mat::PLAIN);
                cone(&mut self.out.base, v3(m, y1 + 0.02), s * 1.2, 0.5, look.tile, mat::SHINGLES);
                let hub = v3(m, y1 - 0.02) + n * (s * 1.2 + 0.09);
                prism_along(&mut self.out.base, hub - n * (s * 1.2), hub, 0.03, mul(WOOD, 0.8));
                self.out.spots.mills.push((hub, n));
                self.out.spots.perches.push(v3(m, y1 + 0.52));
            }
        }
    }

    fn tower_door(&mut self, m: Vec2, y: f32, n: Vec3, d: f32, look: &Look) {
        let f = Frame { o: v3(m, y) + n * d, r: Vec3::Y.cross(n), n, w: 0.0 };
        let b = &mut self.out.base;
        f.arched(b, [-0.13, 0.13], [0.0, 0.34], 0.012, look.trim, mat::PLAIN);
        f.arched(b, [-0.1, 0.1], [0.02, 0.34], 0.022, look.door, mat::PLANKS);
        f.cube(&mut self.out.detail, [-0.15, 0.15], [0.0, 0.04], [0.0, 0.13], STONE_LIGHT);
        lamp(&mut self.out.detail, f.at(0.0, 0.56, 0.05), 0.026);
    }

    fn tower_window(&mut self, m: Vec2, y: f32, n: Vec3, d: f32, look: &Look) {
        let f = Frame { o: v3(m, y) + n * d, r: Vec3::Y.cross(n), n, w: 0.0 };
        let b = &mut self.out.base;
        f.arched(b, [-0.085, 0.085], [-0.03, 0.14], 0.012, look.trim, mat::PLAIN);
        f.arched(b, [-0.058, 0.058], [0.0, 0.14], 0.022, GLASS, mat::GLASS);
        self.out.spots.windows.push(Window { at: f.at(0.0, 0.0, 0.03), n, half: 0.05, height: 0.17 });
    }

    /// Wooden deck on piles with a boat at its side.
    pub(super) fn jetty(&mut self, c: u32) {
        let cell = &self.g.cells[c as usize];
        let n = cell.nbrs.len();
        let wood = mul(WOOD, 1.5);
        let land = cell.nbrs.iter().position(|&n| self.t.solid(n, 0)).unwrap_or(0);
        // Planks lie across the way out to the sea.
        let f = self.frame(c, land, GROUND);
        let to = -f.n;
        let ring: Vec<Vec3> = cell.corners.iter().map(|&k| v3(self.pos(k), GROUND)).collect();
        let along = |p: Vec3| (p - f.o).dot(to);
        let far = ring.iter().map(|&p| along(p)).fold(0.0, f32::max);
        let count = (far / 0.14).ceil().max(1.0);
        for k in 0..count as usize {
            let (a, b) = (k as f32 * far / count, (k + 1) as f32 * far / count - 0.012);
            let part = clip(&clip(&ring, |p| along(p) - a), |p| b - along(p));
            let col = mul(wood, 0.9 + (hash(c, k as u32, 92) % 16) as f32 * 0.012);
            for i in 2..part.len() {
                self.out.base.flat([part[0], part[i], part[i - 1]], col);
                let low = Vec3::Y * 0.05;
                self.out.base.flat([part[0] - low, part[i - 1] - low, part[i] - low], mul(WOOD, 0.8));
            }
        }
        for i in (0..n).filter(|&i| i != land) {
            let f = self.frame(c, i, GROUND);
            f.rect(&mut self.out.base, [0.0, f.w], [-0.06, 0.0], 0.0, mul(WOOD, 1.1), mat::PLAIN);
        }
        let m = v3(cell.center, 0.0);
        for (i, &p) in ring.iter().enumerate() {
            let p = v3(vec2(p.x, p.z), SEABED).lerp(vec3(m.x, SEABED, m.z), 0.06);
            let shore = i == land || i == (land + 1) % n;
            prism(&mut self.out.base, p, 0.045, GROUND - SEABED + if shore { 0.0 } else { 0.16 }, 6, mul(WOOD, 0.95));
        }
        let h = hash(c, 5, 93);
        let sea: Vec<usize> = (0..n).filter(|&i| i != land && self.t.top(cell.nbrs[i]) < 0).collect();
        for (k, &i) in sea.iter().enumerate() {
            let f = self.frame(c, i, 0.0);
            if f.w > 0.55 && (k == 0 || h >> k & 1 == 0) {
                self.boat(&f, h.wrapping_add(k as u32 * 5) % 97);
            }
        }
        let d = &mut self.out.detail;
        let p = |i: usize, k: f32| v3(cell.center, GROUND).lerp(ring[i % n], k);
        let post = p(land + 2, 0.72);
        prism(d, post, 0.016, 0.42, 5, IRON);
        lamp(d, post + Vec3::Y * 0.45, 0.034);
        let q = p(land + 3, 0.6);
        prism(d, q, 0.065, 0.15, 7, mul(WOOD, 1.15));
        prism(d, q + f.r * 0.14, 0.055, 0.12, 7, mul(WOOD, 1.3));
        self.out.spots.perches.push(p(land + 2, 0.94) + Vec3::Y * 0.17);
    }

    /// Stalls around the middle of a square, with a decorated tree in winter.
    pub(super) fn stalls(&mut self, c: u32) {
        let cell = &self.g.cells[c as usize];
        let n = cell.corners.len();
        let m = v3(cell.center, GROUND);
        for i in 0..n {
            let h = hash(c, i as u32, 94);
            let p = m.lerp(v3(self.pos(cell.corners[i]), GROUND), 0.68);
            let z = vec3(p.x - m.x, 0.0, p.z - m.z).normalize_or(Vec3::X);
            let x = Vec3::Y.cross(z);
            let f = Frame { o: p, r: x, n: z, w: 0.0 };
            let (b, d) = (&mut self.out.base, &mut self.out.detail);
            cuboid(b, p + Vec3::Y * 0.085, x, vec3(0.16, 0.085, 0.075), mul(WOOD, 1.35));
            for (u, w) in [(-0.16, -0.09), (0.16, -0.09), (-0.16, 0.1), (0.16, 0.1)] {
                prism(d, f.at(u, 0.0, w), 0.011, if w < 0.0 { 0.42 } else { 0.36 }, 4, mul(WOOD, 0.9));
            }
            let col = gay(h);
            for k in 0..5 {
                let u = 0.078 * (k as f32 - 2.5);
                let q = [f.at(u, 0.35, 0.16), f.at(u + 0.078, 0.35, 0.16), f.at(u + 0.078, 0.43, -0.13), f.at(u, 0.43, -0.13)];
                let col = if k % 2 == 0 { col } else { FRAME };
                b.flat(q, col);
                b.flat([q[3], q[2], q[1], q[0]].map(|v| v - Vec3::Y * 0.006), mul(col, 0.7));
                b.flat([q[0] - Vec3::Y * 0.035, q[1] - Vec3::Y * 0.035, q[1], q[0]], mul(col, 0.94));
            }
            for k in 0..6 {
                let fruit = rgb([0xE4573D, 0xF6BE4B, 0x74B266, 0xF08A3C][((h >> 6) as usize + k / 2) & 3]);
                let q = f.at(-0.115 + 0.046 * k as f32, 0.185, if k % 2 == 0 { 0.02 } else { -0.03 });
                gem_plain(d, q, 0.026, fruit);
            }
        }
        if self.style.season == Season::Winter {
            self.fir(m, 0.95, self.style.festive, hash(c, 1, 95));
        } else {
            // A little well
            let (b, d) = (&mut self.out.base, &mut self.out.detail);
            turret(b, m, [0.12, 0.11], 0.13, 0.0, STONE, mat::PLAIN);
            prism(b, m, 0.085, 0.134, 7, rgb(0x35516B));
            for u in [-0.1, 0.1] {
                prism(d, m + Vec3::X * u, 0.013, 0.34, 4, WOOD);
            }
            cone(b, m + Vec3::Y * 0.32, 0.17, 0.13, rgb(0x9C4A3C), mat::PLAIN);
        }
    }

    fn fir(&mut self, m: Vec3, k: f32, festive: bool, h: u32) {
        let (b, d) = (&mut self.out.base, &mut self.out.detail);
        prism(b, m, 0.035 * k, 0.16 * k, 5, WOOD);
        for (y, r, t) in [(0.12, 0.27, 0.36), (0.3, 0.21, 0.32), (0.47, 0.15, 0.3)] {
            cone(b, m + Vec3::Y * y * k, r * k, t * k, rgb(0x3E7A55), mat::TREE);
        }
        if festive {
            for i in 0..16 {
                let t = i as f32 / 16.0;
                let (a, r) = (t * 15.0, (0.255 - 0.2 * t) * k);
                gem(d, m + vec3(a.cos() * r, (0.15 + 0.52 * t) * k, a.sin() * r), 0.02, 0.024, gay(h.wrapping_add(i)));
            }
            gem(d, m + Vec3::Y * 0.81 * k, 0.045, 0.06, rgb(0xFFD75E));
        }
    }

    /// Snowmen, pumpkins and trees on empty ground.
    pub(super) fn seasonal(&mut self, c: u32, h: u32) {
        let m = self.g.cells[c as usize].center;
        let p = v3(m.lerp(self.inside(c, h >> 3, 0.4), 0.8), GROUND);
        match self.style.season {
            Season::Winter if h % 7 == 1 => {
                let d = &mut self.out.detail;
                let snow = [0.96, 0.97, 1.0];
                blob_of(d, p + Vec3::Y * 0.085, 0.105, snow, mat::PLAIN);
                blob_of(d, p + Vec3::Y * 0.225, 0.078, snow, mat::PLAIN);
                blob_of(d, p + Vec3::Y * 0.335, 0.056, snow, mat::PLAIN);
                let a = (h >> 9) as f32;
                let (z, x) = (vec3(a.cos(), 0.0, a.sin()), vec3(-a.sin(), 0.0, a.cos()));
                let nose = p + Vec3::Y * 0.335 + z * 0.045;
                let r = 0.012;
                let carrot = rgb(0xF08A3C);
                let tip = nose + z * 0.075;
                for q in [[x, Vec3::Y], [Vec3::Y, -x], [-x, -Vec3::Y], [-Vec3::Y, x]] {
                    d.flat([nose + q[0] * r, tip, nose + q[1] * r], carrot);
                    d.flat([nose + q[1] * r, tip, nose + q[0] * r], carrot);
                }
                for s in [-0.022, 0.022] {
                    gem_plain(d, p + Vec3::Y * 0.358 + z * 0.048 + x * s, 0.008, IRON);
                }
                for y in [0.2, 0.25] {
                    gem_plain(d, p + Vec3::Y * y + z * 0.075, 0.009, IRON);
                }
                turret(d, p + Vec3::Y * 0.27, [0.06, 0.056], 0.03, 0.0, gay(h >> 5), mat::PLAIN);
                prism(d, p + Vec3::Y * 0.375, 0.062, 0.012, 7, IRON);
                prism(d, p + Vec3::Y * 0.38, 0.042, 0.07, 7, IRON);
            }
            Season::Autumn if self.style.festive && h % 6 == 1 => {
                for k in 0..3 {
                    let q = p + vec3([0.0, 0.13, -0.05][k], 0.0, [0.0, 0.04, 0.12][k]);
                    let r = [0.075, 0.05, 0.042][k];
                    let d = &mut self.out.detail;
                    blob_of(d, q + Vec3::Y * r * 0.8, r, rgb(0xEE8434), mat::PLAIN);
                    prism(d, q + Vec3::Y * r * 1.6, 0.01, 0.03, 4, mul(GRASS, 0.6));
                }
            }
            _ if h % 9 == 2 => {
                let k = 0.8 + (h >> 8 & 15) as f32 * 0.02;
                turret(&mut self.out.base, p, [0.13, 0.13], 0.03, 0.0, STONE_LIGHT, mat::PLAIN);
                self.tree(p, k, mix(GRASS, rgb(0x4C8C4A), 0.6));
            }
            _ => {}
        }
    }

    pub(super) fn tree(&mut self, b: Vec3, k: f32, leaf: Rgb) {
        let l = &mut self.out.base;
        prism(l, b, 0.045, 0.5 * k, 5, WOOD);
        blob_of(l, b + vec3(0.0, 0.66 * k, 0.0), 0.27 * k, leaf, mat::TREE);
        blob_of(l, b + vec3(0.14, 0.54 * k, 0.06), 0.18 * k, mul(leaf, 0.93), mat::TREE);
        blob_of(l, b + vec3(-0.12, 0.56 * k, -0.08), 0.19 * k, mul(leaf, 1.05), mat::TREE);
    }
}

// ---- primitives ---------------------------------------------------------

const SIDES: usize = 10;

/// Bright colour for decorations.
fn gay(h: u32) -> Rgb {
    rgb([0xE8503A, 0xF6BE4B, 0x5AAE62, 0x4E9BE0, 0xE58FA8][h as usize % 5])
}

/// Slightly conical wall with a flat top. One of its faces points to `turn`.
fn turret(l: &mut Layer, m: Vec3, r: [f32; 2], h: f32, turn: f32, c: Rgb, material: i8) {
    let p = |i: usize, k: usize| {
        let a = turn + (i as f32 - 0.5) / SIDES as f32 * std::f32::consts::TAU;
        m + vec3(a.cos() * r[k], h * k as f32, a.sin() * r[k])
    };
    for i in 0..SIDES {
        l.poly([p(i + 1, 0), p(i, 0), p(i, 1), p(i + 1, 1)], [c; 4], material);
        l.flat([m + Vec3::Y * h, p(i + 1, 1), p(i, 1)], c);
    }
}

fn cone(l: &mut Layer, m: Vec3, r: f32, h: f32, c: Rgb, material: i8) {
    let p = |i: usize| {
        let a = i as f32 / SIDES as f32 * std::f32::consts::TAU;
        m + vec3(a.cos() * r, 0.0, a.sin() * r)
    };
    for i in 0..SIDES {
        l.poly([m + Vec3::Y * h, p(i + 1), p(i)], [c; 3], material);
        l.flat([m, p(i), p(i + 1)], mul(c, 0.6));
    }
}

/// Railing around a gallery.
fn ring(l: &mut Layer, m: Vec3, r: f32, h: f32, turn: f32) {
    let p = |i: usize| {
        let a = turn + (i as f32 - 0.5) / SIDES as f32 * std::f32::consts::TAU;
        m + vec3(a.cos() * r, 0.0, a.sin() * r)
    };
    for i in 0..SIDES {
        prism(l, p(i), 0.009, h, 4, IRON);
        let (a, b) = (p(i) + Vec3::Y * h, p(i + 1) + Vec3::Y * h);
        beam(l, a, b, (a - m - Vec3::Y * h).normalize_or(Vec3::X) * 0.012, 0.02, IRON);
    }
}

/// Bar from `a` to `b`, `s` is half of its width.
fn beam(l: &mut Layer, a: Vec3, b: Vec3, s: Vec3, h: f32, c: Rgb) {
    // Make sure that it is not turned inside out.
    let s = if (b - a).cross(Vec3::Y).dot(s) < 0.0 { -s } else { s };
    let low = Vec3::Y * h;
    l.flat([a - s, a + s, b + s, b - s], c);
    l.flat([a + s - low, b + s - low, b + s, a + s], mul(c, 0.85));
    l.flat([b - s - low, a - s - low, a - s, b - s], mul(c, 0.85));
    l.flat([a + s - low, a - s - low, b - s - low, b + s - low], mul(c, 0.6));
}

fn prism_along(l: &mut Layer, a: Vec3, b: Vec3, r: f32, c: Rgb) {
    let x = (b - a).cross(Vec3::Y).normalize_or(Vec3::X) * r;
    let y = Vec3::Y * r;
    let ring = [x + y, y - x, -x - y, x - y];
    for i in 0..4 {
        let (p, q) = (ring[i], ring[(i + 1) % 4]);
        l.flat([a + p, a + q, b + q, b + p], c);
    }
    l.flat([b + ring[0], b + ring[1], b + ring[2], b + ring[3]], mul(c, 1.2));
}

/// Glowing bulb or lantern.
fn gem(l: &mut Layer, m: Vec3, r: f32, h: f32, c: Rgb) {
    octahedron(l, m, r, h, c, mat::BULB);
}

fn gem_plain(l: &mut Layer, m: Vec3, r: f32, c: Rgb) {
    octahedron(l, m, r, r, c, mat::PLAIN);
}

fn octahedron(l: &mut Layer, m: Vec3, r: f32, h: f32, c: Rgb, material: i8) {
    let p = [Vec3::X, Vec3::Z, -Vec3::X, -Vec3::Z].map(|d| m + d * r);
    let up = Vec3::Y * h;
    for i in 0..4 {
        let (a, b) = (p[i], p[(i + 1) % 4]);
        l.poly([m + up, b, a], [c; 3], material);
        l.poly([m - up, a, b], [mul(c, 0.85); 3], material);
    }
}

/// The part of a polygon where `inside` is positive.
fn clip(p: &[Vec3], inside: impl Fn(Vec3) -> f32) -> Vec<Vec3> {
    let mut out = Vec::new();
    for (i, &a) in p.iter().enumerate() {
        let b = p[(i + 1) % p.len()];
        let (da, db) = (inside(a), inside(b));
        if da >= 0.0 {
            out.push(a);
        }
        if (da >= 0.0) != (db >= 0.0) {
            out.push(a.lerp(b, da / (da - db)));
        }
    }
    out
}
