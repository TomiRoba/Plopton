//! People, cats, sails and lamps: everything that lives in the town.
//!
//! All of it is small flat shapes turned towards the camera, rebuilt every
//! frame into the same buffer as the birds.

use crate::fx::FxMesh;
use crate::grid::Grid;
use crate::mesh::{rgb, Spots, Window, GROUND};
use crate::town::Town;
use crate::weather::Eye;
use crate::Rng;
use glam::{vec3, Vec2, Vec3};
use std::f32::consts::TAU;

/// Light and weather as far as people care.
#[derive(Clone, Copy)]
pub struct Mood {
    pub rain: f32,
    pub winter: bool,
    pub night: f32,
}

#[derive(Clone, Copy)]
struct Clothes {
    coat: Vec3,
    legs: Vec3,
    skin: Vec3,
    hair: Vec3,
    hat: Vec3,
    tall: f32,
}

struct Person {
    cell: u32,
    next: u32,
    /// Way from cell to cell over the middle of the side between them.
    path: [Vec2; 3],
    t: f32,
    speed: f32,
    wait: f32,
    /// Seconds left of a jump for joy.
    hop: f32,
    age: f32,
    aside: Vec2,
    wear: Clothes,
}

enum Nap {
    /// Asleep or stretching.
    Rest,
    Run { from: Vec3, t: f32 },
}

struct Cat {
    at: Vec3,
    home: Vec3,
    nap: Nap,
    side: f32,
    phase: f32,
    awake: f32,
    col: Vec3,
}

struct Glow {
    window: Window,
    age: f32,
    guest: Option<Clothes>,
}

pub struct Life {
    walks: Vec<u32>,
    people: Vec<Person>,
    cats: Vec<Cat>,
    glows: Vec<Glow>,
    rng: Rng,
    peek: f32,
}

impl Default for Life {
    fn default() -> Self {
        Life { walks: Vec::new(), people: Vec::new(), cats: Vec::new(), glows: Vec::new(), rng: Rng(2024), peek: 6.0 }
    }
}

const GLOW: f32 = 4.5;

fn free(t: &Town, c: u32) -> bool {
    t.solid(c, 0) && !t.solid(c, 1)
}

fn color(v: u32) -> Vec3 {
    Vec3::from(rgb(v))
}

fn clothes(r: &mut Rng) -> Clothes {
    Clothes {
        coat: color([0xD9573F, 0x3E7CB1, 0xF0B840, 0x5B9A6B, 0x8A62A8, 0xE8E2D4, 0xD97A9A, 0x3F5B73][r.below(8)]),
        legs: color([0x3B4657, 0x5A4636, 0x6B6E78, 0x2F3B3A][r.below(4)]),
        skin: color([0xF3CDAA, 0xE0AC82, 0xB57F56, 0x7E5438][r.below(4)]),
        hair: color([0x3A2A22, 0x6B4428, 0xC98F45, 0x1F1D22, 0xB9B4AE, 0xA8482A][r.below(6)]),
        hat: color([0xD9573F, 0x3E7CB1, 0xF0B840, 0x5B9A6B, 0xF4EFE4][r.below(5)]),
        tall: r.range(0.82, 1.08),
    }
}

impl Life {
    pub fn clear(&mut self) {
        self.people.clear();
        self.cats.clear();
        self.glows.clear();
    }

    /// Has to be called whenever blocks changed.
    pub fn town_changed(&mut self, g: &Grid, t: &Town) {
        self.walks.clear();
        self.walks.extend((0..g.cells.len() as u32).filter(|&c| free(t, c)));
        self.people.retain_mut(|p| {
            if !free(t, p.cell) {
                return false;
            }
            if !free(t, p.next) {
                if p.t > 0.5 {
                    // The new house is theirs.
                    return false;
                }
                // Turn around in front of the new wall.
                p.next = p.cell;
                let here = p.place() - p.aside;
                p.path = [here, here.lerp(g.cells[p.cell as usize].center, 0.5), g.cells[p.cell as usize].center];
                p.t = 0.0;
            }
            true
        });
    }

    /// New walls may have replaced the window behind somebody.
    pub fn walls_changed(&mut self, spots: &[Spots]) {
        self.glows.retain(|g| spots.iter().flat_map(|s| &s.windows).any(|w| w.at.distance_squared(g.window.at) < 1e-6));
    }

    /// Something was built or removed at `at`: people cheer, cats run.
    pub fn react(&mut self, at: Vec3, spots: &[Spots]) {
        for p in &mut self.people {
            let q = p.place();
            if vec3(q.x, at.y.min(GROUND), q.y).distance(vec3(at.x, at.y.min(GROUND), at.z)) < 2.8 {
                p.hop = 0.9;
                p.wait = p.wait.max(1.3);
            }
        }
        let near: Vec<Window> = spots
            .iter()
            .flat_map(|s| &s.windows)
            .filter(|w| w.at.distance(at) < 2.6 && self.glows.iter().all(|g| g.window.at != w.at))
            .copied()
            .collect();
        for k in 0..near.len().min(3) {
            let window = near[self.rng.below(near.len())];
            if self.glows.iter().any(|g| g.window.at == window.at) {
                continue;
            }
            let guest = (k == 0).then(|| clothes(&mut self.rng));
            self.glows.push(Glow { window, age: k as f32 * -0.15, guest });
        }
        for c in &mut self.cats {
            let d = c.at.distance(at);
            if d < 5.0 {
                c.awake = 4.0;
            }
            if d < 2.0 && matches!(c.nap, Nap::Rest) {
                c.awake = 9.0;
                Self::flee(&mut self.rng, c, spots);
            }
        }
    }

    fn flee(rng: &mut Rng, c: &mut Cat, spots: &[Spots]) {
        let near: Vec<Vec3> = spots
            .iter()
            .flat_map(|s| &s.roofs)
            .filter(|r| (0.4..5.0).contains(&r.distance(c.at)))
            .copied()
            .collect();
        if !near.is_empty() {
            c.home = near[rng.below(near.len())];
            c.nap = Nap::Run { from: c.at, t: 0.0 };
        }
    }

    /// `tier` limits how many live here, `far` hides them when they would be dots.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self, m: &mut FxMesh, dt: f32, time: f32, g: &Grid, t: &Town, spots: &[Spots], eye: &Eye, mood: Mood, tier: usize,
    ) {
        for (hub, n) in spots.iter().flat_map(|s| &s.mills) {
            sails(m, *hub, *n, time);
        }
        if mood.night > 0.25 {
            for &b in spots.iter().flat_map(|s| &s.beacons) {
                beam(m, b, time * 0.7, eye, (mood.night - 0.25) / 0.75);
            }
        }
        let far = eye.dist > 46.0;
        self.move_people(dt, g, t, mood, [6, 14, 24, 36][tier]);
        self.move_cats(dt, time, spots, [2, 3, 5, 7][tier]);
        self.look_out(dt, spots);
        if far {
            return;
        }
        // Close to straight down people would be lines, so they lean back a bit.
        let up = Vec3::Y.lerp(eye.up, 0.35).normalize_or(Vec3::Y);
        let r = eye.right;
        for p in &self.people {
            let q = p.place();
            let hop = if p.hop > 0.0 { ((0.9 - p.hop) * TAU / 0.45 * 0.5).sin().abs() * 0.11 } else { 0.0 };
            let at = vec3(q.x, GROUND + 0.012, q.y);
            shadow(m, at, 0.075, 0.2);
            let walk = if p.wait > 0.0 || p.hop > 0.0 { 0.0 } else { (time * 9.0 * p.wear.tall + p.aside.x * 40.0).sin() };
            let size = (p.age * 3.0).min(1.0) * p.wear.tall;
            person(m, at + up * hop, r, up, size, &p.wear, walk, p.hop > 0.0, mood);
        }
        for s in spots.iter().flat_map(|s| &s.seats) {
            // The same guest comes back every day, unless it is cold or wet.
            if mood.winter || mood.rain > 0.3 || mood.night > 0.8 {
                continue;
            }
            let mut rng = Rng((s.x * 977.0 + s.z * 311.0) as i32 as u32);
            shadow(m, *s + Vec3::Y * 0.01, 0.075, 0.2);
            person(m, *s + Vec3::Y * 0.01, r, up, rng.range(0.85, 1.0), &clothes(&mut rng), 0.0, false, mood);
        }
        for c in &self.cats {
            cat(m, c, r, up, time);
        }
        for w in &self.glows {
            waver(m, w, time, mood);
        }
    }

    fn move_people(&mut self, dt: f32, g: &Grid, t: &Town, mood: Mood, most: usize) {
        // Most of them sleep at night.
        let most = if mood.night > 0.7 { most / 3 } else if mood.rain > 0.5 { most * 2 / 3 } else { most };
        let want = most.min(self.walks.len() / 3);
        while self.people.len() < want {
            let c = self.walks[self.rng.below(self.walks.len())];
            let a = Vec2::from_angle(self.rng.f() * TAU) * self.rng.range(0.06, 0.17);
            let m = g.cells[c as usize].center;
            self.people.push(Person {
                cell: c,
                next: c,
                path: [m; 3],
                t: 1.0,
                speed: self.rng.range(0.3, 0.46),
                wait: 0.0,
                hop: 0.0,
                age: 0.0,
                aside: a,
                wear: clothes(&mut self.rng),
            });
        }
        self.people.truncate(want.max(self.people.len().saturating_sub(1)));
        for p in &mut self.people {
            p.age += dt;
            if p.hop > 0.0 {
                p.hop -= dt;
                continue;
            }
            if p.wait > 0.0 {
                p.wait -= dt;
                continue;
            }
            let length = p.path[0].distance(p.path[1]) + p.path[1].distance(p.path[2]);
            p.t += dt * p.speed * (1.0 + mood.rain * 0.7) / length.max(0.15);
            if p.t < 1.0 {
                continue;
            }
            let cell = &g.cells[p.next as usize];
            let ways: Vec<usize> = (0..cell.nbrs.len()).filter(|&i| free(t, cell.nbrs[i])).collect();
            // Going back is only an option at a dead end.
            let on: Vec<usize> = ways.iter().copied().filter(|&i| cell.nbrs[i] != p.cell).collect();
            let from = p.path[2];
            p.cell = p.next;
            p.t = 0.0;
            let pick = if on.is_empty() { &ways } else { &on };
            if pick.is_empty() || self.rng.below(5) == 0 {
                p.wait = self.rng.range(1.0, 4.0);
            }
            if pick.is_empty() {
                p.path = [from, cell.center, cell.center];
                continue;
            }
            let i = pick[self.rng.below(pick.len())];
            p.next = cell.nbrs[i];
            let side = |k: usize| g.corners[cell.corners[k % cell.corners.len()] as usize].pos;
            p.path = [from, (side(i) + side(i + 1)) * 0.5, g.cells[p.next as usize].center];
        }
    }

    fn move_cats(&mut self, dt: f32, time: f32, spots: &[Spots], most: usize) {
        let roofs: usize = spots.iter().map(|s| s.roofs.len()).sum();
        let want = most.min(roofs.div_ceil(9));
        let roof = |k: usize| spots.iter().flat_map(|s| &s.roofs).nth(k).copied();
        while self.cats.len() < want {
            let Some(at) = roof(self.rng.below(roofs)) else { break };
            self.cats.push(Cat {
                at,
                home: at,
                nap: Nap::Rest,
                side: if self.rng.below(2) == 0 { 1.0 } else { -1.0 },
                phase: self.rng.f() * 20.0,
                awake: 0.0,
                col: color([0xE39A4B, 0x3C3A40, 0xF1ECE2, 0x8C8A90, 0xC9A27A][self.rng.below(5)]),
            });
        }
        self.cats.truncate(want);
        for i in 0..self.cats.len() {
            let c = &mut self.cats[i];
            c.awake -= dt;
            let home = spots.iter().flat_map(|s| &s.roofs).any(|r| r.distance_squared(c.home) < 1e-4);
            match &mut c.nap {
                Nap::Rest => {
                    // Now and then a cat looks for a better place.
                    let bored = (time + c.phase * 7.0) % 97.0 < dt;
                    if !home || bored {
                        Self::flee(&mut self.rng, c, spots);
                        if !home && matches!(c.nap, Nap::Rest) {
                            let Some(at) = roof(self.rng.below(roofs)) else { continue };
                            (c.at, c.home) = (at, at);
                        }
                    }
                }
                Nap::Run { from, t } => {
                    let length = from.distance(c.home);
                    *t += dt / (0.16 * length + 0.25);
                    let k = t.min(1.0);
                    let p = from.lerp(c.home, k);
                    // A row of little jumps
                    let jumps = (length / 1.1).ceil();
                    c.at = p + Vec3::Y * ((k * jumps).fract() * std::f32::consts::PI).sin() * 0.26;
                    if *t >= 1.0 {
                        c.at = c.home;
                        c.nap = Nap::Rest;
                    }
                }
            }
        }
    }

    /// Lights that went on because of an edit, and people who just look out.
    fn look_out(&mut self, dt: f32, spots: &[Spots]) {
        self.glows.iter_mut().for_each(|g| g.age += dt);
        self.glows.retain(|g| g.age < GLOW);
        self.peek -= dt;
        if self.peek < 0.0 {
            self.peek = self.rng.range(3.0, 8.0);
            let n: usize = spots.iter().map(|s| s.windows.len()).sum();
            if n > 0 {
                let k = self.rng.below(n);
                if let Some(&window) = spots.iter().flat_map(|s| &s.windows).nth(k) {
                    let guest = Some(clothes(&mut self.rng));
                    self.glows.push(Glow { window, age: 0.0, guest });
                }
            }
        }
    }

    #[cfg(test)]
    pub fn count(&self) -> (usize, usize, usize) {
        (self.people.len(), self.cats.len(), self.glows.len())
    }

    #[cfg(test)]
    pub fn on_ground(&self, g: &Grid, t: &Town) -> bool {
        self.people.iter().all(|p| g.cell_at(p.place()).is_none_or(|c| free(t, c) || c == p.cell || c == p.next))
    }
}

impl Person {
    fn place(&self) -> Vec2 {
        let (a, m, b) = (self.path[0] + self.aside, self.path[1] + self.aside * 0.3, self.path[2] + self.aside);
        let t = self.t.clamp(0.0, 1.0);
        if t < 0.5 { a.lerp(m, t * 2.0) } else { m.lerp(b, t * 2.0 - 1.0) }
    }
}

// ---- drawing ------------------------------------------------------------

/// Filled circle facing the axes `x` and `y`.
fn disc(m: &mut FxMesh, p: Vec3, x: Vec3, y: Vec3, c: Vec3, a: f32) {
    let q = |i: usize| {
        let a = i as f32 * TAU / 7.0;
        p + x * a.cos() + y * a.sin()
    };
    for i in 1..6 {
        m.tri([q(0), q(i), q(i + 1)], c, a);
    }
}

fn shadow(m: &mut FxMesh, p: Vec3, r: f32, a: f32) {
    disc(m, p, Vec3::X * r, Vec3::Z * r, Vec3::ZERO, a);
}

/// Line of constant width that faces the camera.
fn limb(m: &mut FxMesh, a: Vec3, b: Vec3, x: Vec3, y: Vec3, w: f32, c: Vec3) {
    let d = b - a;
    let s = (x * d.dot(y) - y * d.dot(x)).normalize_or(x) * w * 0.5;
    m.quad([a - s, a + s, b + s, b - s], c, 1.0);
}

#[allow(clippy::too_many_arguments)]
fn person(m: &mut FxMesh, at: Vec3, x: Vec3, y: Vec3, k: f32, w: &Clothes, walk: f32, cheer: bool, mood: Mood) {
    let p = |u: f32, v: f32| at + (x * u + y * v) * k;
    for s in [-1.0, 1.0] {
        limb(m, p(s * 0.018, 0.11), p(s * 0.02 + walk * s * 0.03, 0.0), x, y, 0.028 * k, w.legs);
        let hand = if cheer { p(s * 0.085, 0.32) } else { p(s * (0.062 - walk * 0.012), 0.125) };
        limb(m, p(s * 0.034, 0.215), hand, x, y, 0.022 * k, w.coat * 0.86);
    }
    m.quad([p(-0.053, 0.085), p(0.0, 0.08), p(0.0, 0.235), p(-0.032, 0.232)], w.coat, 1.0);
    m.quad([p(0.0, 0.08), p(0.053, 0.085), p(0.032, 0.232), p(0.0, 0.235)], w.coat * 0.9, 1.0);
    if mood.winter {
        m.quad([p(-0.036, 0.215), p(0.036, 0.215), p(0.034, 0.24), p(-0.034, 0.24)], w.hat, 1.0);
    }
    head(m, p(0.0, 0.277), x * k, y * k, w, mood);
    if mood.rain > 0.35 {
        limb(m, p(0.05, 0.16), p(0.05, 0.40), x, y, 0.01 * k, color(0x3B3B44));
        let r = 0.13 * k * ((mood.rain - 0.35) * 3.0).min(1.0);
        let (top, low) = (at + x * 0.03 * k + Vec3::Y * 0.44 * k, at + x * 0.03 * k + Vec3::Y * 0.375 * k);
        for i in 0..6 {
            let q = |i: usize| {
                let a = i as f32 * TAU / 6.0;
                low + vec3(a.cos(), 0.0, a.sin()) * r
            };
            m.tri([top, q(i), q(i + 1)], w.hat * if i % 2 == 0 { 1.0 } else { 0.86 }, 1.0);
        }
    }
}

fn head(m: &mut FxMesh, p: Vec3, x: Vec3, y: Vec3, w: &Clothes, mood: Mood) {
    let r = 0.044;
    disc(m, p, x * r, y * r, w.skin, 1.0);
    let top = if mood.winter { w.hat } else { w.hair };
    let q = |i: usize| {
        let a = i as f32 * std::f32::consts::PI / 5.0;
        p + (x * a.cos() * 1.08 + y * (a.sin() * 1.1 + 0.12)) * r
    };
    for i in 1..5 {
        m.tri([q(0), q(i), q(i + 1)], top, 1.0);
    }
    if mood.winter {
        disc(m, p + y * r * 1.35, x * 0.015, y * 0.015, Vec3::splat(0.97), 1.0);
    }
}

fn cat(m: &mut FxMesh, c: &Cat, x: Vec3, y: Vec3, time: f32) {
    let x = x * c.side;
    let p = |u: f32, v: f32| c.at + x * u + y * (v + 0.045);
    let dark = c.col * 0.82;
    let clock = (time + c.phase) % 21.0;
    let (stretch, body, high) = match c.nap {
        Nap::Run { .. } => (0.0, 0.115, 0.048),
        Nap::Rest if clock < 1.8 && c.awake < 0.0 => ((clock / 1.8 * std::f32::consts::PI).sin(), 0.10, 0.05),
        Nap::Rest => (0.0, 0.092, 0.052 + 0.003 * (time * 1.8 + c.phase).sin()),
    };
    let body = body * (1.0 + 0.4 * stretch);
    let run = matches!(c.nap, Nap::Run { .. });
    let wave = (time * if run { 14.0 } else { 1.4 } + c.phase).sin();
    // The tail lies around a sleeping cat and stands up otherwise.
    if run || c.awake > 0.0 || stretch > 0.0 {
        limb(m, p(-body * 0.8, 0.01), p(-body * 1.25, 0.07), x, y, 0.022, dark);
        limb(m, p(-body * 1.25, 0.07), p(-body * 1.2 + wave * 0.02, 0.13), x, y, 0.018, dark);
    } else {
        limb(m, p(-body * 0.9, -0.02), p(body * 0.2, -0.045), x, y, 0.024, dark);
    }
    if run {
        for u in [-0.07, 0.07] {
            limb(m, p(u, -0.01), p(u + wave * 0.045, -0.06), x, y, 0.018, dark);
        }
    }
    disc(m, p(0.0, 0.0), x * body, y * high, c.col, 1.0);
    let up = if c.awake > 0.0 || run { 0.055 } else { 0.012 - 0.03 * stretch };
    let h = p(body * 0.88, up);
    for s in [-0.022, 0.022] {
        m.tri([h + x * (s - 0.014) + y * 0.022, h + x * (s + 0.014) + y * 0.022, h + x * s * 1.25 + y * 0.062], dark, 1.0);
    }
    disc(m, h, x * 0.042, y * 0.036, c.col, 1.0);
    if c.awake > 0.0 {
        for s in [-0.014, 0.016] {
            disc(m, h + x * s + y * 0.006, x * 0.006, y * 0.008, color(0x2A2A30), 1.0);
        }
    }
}

fn waver(m: &mut FxMesh, g: &Glow, time: f32, mood: Mood) {
    if g.age < 0.0 {
        return;
    }
    let a = (g.age * 5.0).min(1.0) * ((GLOW - g.age) * 2.0).min(1.0);
    let w = &g.window;
    let x = Vec3::Y.cross(w.n);
    let p = |u: f32, v: f32| w.at + x * u + Vec3::Y * v;
    m.quad([p(-w.half, 0.0), p(w.half, 0.0), p(w.half, w.height * 0.82), p(-w.half, w.height * 0.82)], vec3(1.0, 0.86, 0.52), 0.85 * a);
    let Some(who) = &g.guest else { return };
    let rise = -0.10 * (1.0 - a);
    let y = Vec3::Y;
    let q = |u: f32, v: f32| w.at + w.n * 0.015 + x * u + y * (v + rise).max(0.0);
    m.quad([q(-0.05, 0.0), q(0.05, 0.0), q(0.03, 0.075), q(-0.03, 0.075)], who.coat, 1.0);
    head(m, q(0.0, 0.115), x, y, who, mood);
    let swing = (time * 12.0).sin() * 0.022;
    limb(m, q(0.035, 0.055), q(0.066 + swing, 0.145), x, y, 0.018, who.coat * 0.9);
    disc(m, q(0.066 + swing, 0.15), x * 0.013, y * 0.013, who.skin, 1.0);
}

fn sails(m: &mut FxMesh, hub: Vec3, n: Vec3, time: f32) {
    let x = Vec3::Y.cross(n);
    let (wood, cloth) = (color(0x6E4E38), color(0xF6EFDF));
    for k in 0..4 {
        let a = -time * 0.55 + k as f32 * TAU / 4.0 + hub.x;
        let (d, s) = (x * a.cos() + Vec3::Y * a.sin(), Vec3::Y * a.cos() - x * a.sin());
        let p = |u: f32, v: f32, z: f32| hub + d * u + s * v + n * z;
        m.quad([p(0.16, 0.0, 0.0), p(0.92, 0.0, 0.0), p(0.92, 0.19, 0.0), p(0.16, 0.15, 0.0)], cloth, 1.0);
        for i in 0..5 {
            let u = 0.16 + 0.185 * i as f32;
            m.quad([p(u, 0.0, 0.004), p(u + 0.02, 0.0, 0.004), p(u + 0.02, 0.18, 0.004), p(u, 0.18, 0.004)], wood, 1.0);
        }
        m.quad([p(0.0, -0.018, 0.006), p(0.95, -0.012, 0.006), p(0.95, 0.012, 0.006), p(0.0, 0.018, 0.006)], wood, 1.0);
    }
    disc(m, hub + n * 0.012, x * 0.05, Vec3::Y * 0.05, wood * 0.8, 1.0);
}

/// Two beams going around a lighthouse, fading out over the sea.
fn beam(m: &mut FxMesh, at: Vec3, a: f32, eye: &Eye, light: f32) {
    let view = eye.right.cross(eye.up);
    let col = vec3(1.0, 0.93, 0.68) * 1.4;
    for a in [a, a + TAU * 0.5] {
        let d = vec3(a.cos(), -0.06, a.sin());
        let s = d.cross(view).normalize_or(Vec3::Y);
        let mut last = (at - s * 0.04, at + s * 0.04, 0.8 * light);
        for k in 1..=5 {
            let u = k as f32 / 5.0;
            let (p, w, alpha) = (at + d * 8.5 * u, 0.04 + 0.85 * u, 0.8 * light * (1.0 - u).powf(1.3));
            let now = (p - s * w, p + s * w, alpha);
            m.shaded([last.0, last.1, now.1], col, [last.2, last.2, now.2]);
            m.shaded([last.0, now.1, now.0], col, [last.2, now.2, now.2]);
            last = now;
        }
    }
    disc(m, at, eye.right * 0.3, eye.up * 0.3, col, 0.18 * light);
    disc(m, at, eye.right * 0.16, eye.up * 0.16, col, 0.4 * light);
}
