//! Birds, splashes, smoke and the build cursor. Rebuilt on the CPU every frame.

use crate::mesh::{rgb, vertex, Vertex};
use crate::Rng;
use glam::{vec3, Vec3};

const MAX_PARTICLES: usize = 160;

#[derive(Default)]
pub struct FxMesh {
    pub verts: Vec<Vertex>,
}

impl FxMesh {
    pub fn tri(&mut self, p: [Vec3; 3], c: Vec3, a: f32) {
        self.shaded(p, c, [a; 3]);
    }

    /// Triangle with an own opacity for every corner.
    pub fn shaded(&mut self, p: [Vec3; 3], c: Vec3, a: [f32; 3]) {
        for (q, a) in p.into_iter().zip(a) {
            let mut v = vertex(q, Vec3::Y, c.to_array(), 0);
            v.col[3] = (a * 255.0).clamp(0.0, 255.0) as u8;
            self.verts.push(v);
        }
    }

    pub fn quad(&mut self, p: [Vec3; 4], c: Vec3, a: f32) {
        self.tri([p[0], p[1], p[2]], c, a);
        self.tri([p[0], p[2], p[3]], c, a);
    }

    /// Flat line lying on a horizontal plane.
    pub fn line(&mut self, a: Vec3, b: Vec3, width: f32, c: Vec3, alpha: f32) {
        let s = (b - a).cross(Vec3::Y).normalize_or_zero() * width * 0.5;
        self.quad([a - s, b - s, b + s, a + s], c, alpha);
    }
}

struct Particle {
    pos: Vec3,
    vel: Vec3,
    age: f32,
    life: f32,
    size: f32,
    col: Vec3,
    smoke: bool,
}

enum Mood {
    Sit { until: f32 },
    Fly { from: Vec3, side: Vec3, t: f32, time: f32 },
}

struct Bird {
    pos: Vec3,
    dir: Vec3,
    goal: Vec3,
    mood: Mood,
    phase: f32,
}

pub struct Fx {
    particles: Vec<Particle>,
    birds: Vec<Bird>,
    rng: Rng,
    smoke_in: f32,
    pub mesh: FxMesh,
}

impl Default for Fx {
    fn default() -> Self {
        Fx { particles: Vec::new(), birds: Vec::new(), rng: Rng(77), smoke_in: 0.0, mesh: FxMesh::default() }
    }
}

impl Fx {
    pub fn clear(&mut self) {
        self.particles.clear();
        self.birds.clear();
    }

    fn add(&mut self, p: Particle) {
        if self.particles.len() < MAX_PARTICLES {
            self.particles.push(p);
        }
    }

    pub fn splash(&mut self, at: Vec3) {
        for i in 0..16 {
            let a = i as f32 / 16.0 * std::f32::consts::TAU + self.rng.f();
            let (out, up) = (self.rng.range(0.6, 1.4), self.rng.range(1.2, 2.6));
            let p = Particle {
                pos: at + vec3(a.cos(), 0.0, a.sin()) * 0.45,
                vel: vec3(a.cos() * out, up, a.sin() * out),
                age: 0.0,
                life: 0.6,
                size: self.rng.range(0.025, 0.055),
                col: vec3(0.93, 0.98, 1.0),
                smoke: false,
            };
            self.add(p);
        }
    }

    pub fn crumble(&mut self, at: Vec3, color: u32) {
        let col = Vec3::from(rgb(color));
        for i in 0..18 {
            let a = self.rng.f() * std::f32::consts::TAU;
            let r = self.rng.range(0.1, 0.5);
            let d = vec3(a.cos(), 0.0, a.sin());
            let p = Particle {
                pos: at + d * r + Vec3::Y * self.rng.range(-0.3, 0.3),
                vel: d * self.rng.range(0.3, 1.5) + Vec3::Y * self.rng.range(0.5, 2.0),
                age: 0.0,
                life: self.rng.range(0.4, 0.75),
                size: self.rng.range(0.03, 0.07),
                col: if i % 3 == 0 { vec3(0.95, 0.93, 0.88) } else { col },
                smoke: false,
            };
            self.add(p);
        }
    }

    /// Birds close to an edit take off.
    pub fn startle(&mut self, at: Vec3, perches: &[Vec3], time: f32) {
        for i in 0..self.birds.len() {
            let sits = matches!(self.birds[i].mood, Mood::Sit { .. });
            if sits && self.birds[i].pos.distance(at) < 2.6 {
                self.take_off(i, perches, time);
            }
        }
    }

    fn take_off(&mut self, i: usize, perches: &[Vec3], _time: f32) {
        let from = self.birds[i].pos;
        let mut goal = perches[self.rng.below(perches.len())];
        for _ in 0..4 {
            let p = perches[self.rng.below(perches.len())];
            if goal.distance(from) < 3.0 || (p.distance(from) > 3.0 && p.distance(from) < 14.0) {
                goal = p;
            }
        }
        let a = self.rng.f() * std::f32::consts::TAU;
        let side = vec3(a.cos(), 0.0, a.sin()) * self.rng.range(1.5, 4.0);
        let time = (goal.distance(from) * 0.42 + side.length() * 0.6 + 1.2).min(14.0);
        self.birds[i].goal = goal;
        self.birds[i].mood = Mood::Fly { from, side, t: 0.0, time };
    }

    /// `right` and `up` are the axes of the view, so that particles face the camera.
    pub fn update(&mut self, dt: f32, time: f32, perches: &[Vec3], chimneys: &[Vec3], birds: usize, right: Vec3, up: Vec3) {
        // Particles
        for p in &mut self.particles {
            p.age += dt;
            if p.smoke {
                p.vel.x += dt * 0.05;
            } else {
                p.vel.y -= 7.0 * dt;
            }
            p.pos += p.vel * dt;
        }
        self.particles.retain(|p| p.age < p.life && p.pos.y > -0.05);
        self.smoke_in -= dt;
        if self.smoke_in < 0.0 && !chimneys.is_empty() {
            self.smoke_in = (1.6 / chimneys.len() as f32).clamp(0.09, 0.8);
            let c = chimneys[self.rng.below(chimneys.len())];
            let v = vec3(self.rng.range(0.02, 0.09), self.rng.range(0.2, 0.32), self.rng.range(-0.03, 0.03));
            self.add(Particle { pos: c, vel: v, age: 0.0, life: 2.6, size: 0.05, col: Vec3::splat(0.96), smoke: true });
        }
        for p in &self.particles {
            let k = p.age / p.life;
            let (s, a) = if p.smoke {
                (p.size * (1.0 + 2.2 * k), 0.3 * (1.0 - k) * (k * 8.0).min(1.0))
            } else {
                (p.size * (1.0 - k * k), 1.0)
            };
            let q = |i: usize| {
                let a = i as f32 * std::f32::consts::FRAC_PI_3;
                p.pos + (right * a.cos() + up * a.sin()) * s
            };
            for i in 1..5 {
                self.mesh.tri([q(0), q(i), q(i + 1)], p.col, a);
            }
        }

        // Birds
        let want = birds.min(perches.len() / 5);
        while self.birds.len() < want {
            let a = self.rng.f() * std::f32::consts::TAU;
            let goal = perches[self.rng.below(perches.len())];
            let pos = goal + vec3(a.cos() * 24.0, 9.0, a.sin() * 24.0);
            let side = vec3(-a.sin(), 0.0, a.cos()) * 6.0;
            let phase = self.rng.f() * 6.0;
            let mood = Mood::Fly { from: pos, side, t: 0.0, time: 9.0 + phase };
            self.birds.push(Bird { pos, dir: Vec3::X, goal, mood, phase });
        }
        self.birds.truncate(want);
        for i in 0..self.birds.len() {
            let b = &mut self.birds[i];
            let mut leave = false;
            match &mut b.mood {
                Mood::Sit { until } => {
                    leave = time > *until || !perches.iter().any(|p| p.distance_squared(b.goal) < 1e-4);
                }
                Mood::Fly { from, side, t, time: total } => {
                    *t += dt / *total;
                    let k = t.min(1.0);
                    let e = k * k * (3.0 - 2.0 * k);
                    let arc = (k * std::f32::consts::PI).sin();
                    let p = from.lerp(b.goal, e) + *side * arc + Vec3::Y * (arc * (1.2 + side.length() * 0.35));
                    let d = p - b.pos;
                    if d.length_squared() > 1e-8 {
                        b.dir = b.dir.lerp(vec3(d.x, d.y * 0.6, d.z).normalize_or(b.dir), (dt * 9.0).min(1.0)).normalize_or(Vec3::X);
                    }
                    b.pos = p;
                    if *t >= 1.0 {
                        b.pos = b.goal;
                        b.dir = vec3(b.dir.x, 0.0, b.dir.z).normalize_or(Vec3::X);
                        b.mood = Mood::Sit { until: time + 6.0 + b.phase * 5.0 };
                    }
                }
            }
            draw_bird(&mut self.mesh, b, time);
            if leave {
                self.take_off(i, perches, time);
            }
        }
    }
}

fn draw_bird(m: &mut FxMesh, b: &Bird, time: f32) {
    let f = b.dir * 0.1;
    let s = f.cross(Vec3::Y).normalize_or(Vec3::X) * 0.1;
    let white = Vec3::splat(0.98);
    let grey = vec3(0.72, 0.75, 0.80);
    match b.mood {
        Mood::Sit { .. } => {
            let p = b.pos + Vec3::Y * 0.06;
            let (t, w) = (Vec3::Y * 0.04, s * 0.4);
            m.quad([p - f - w * 0.3, p - t, p + f * 0.6, p + t - f * 0.2], white * 0.93, 1.0);
            m.tri([p - f * 1.2, p + w + t * 0.4, p + f * 0.4], grey, 1.0);
            m.tri([p - f * 1.2, p - w + t * 0.4, p + f * 0.4], grey, 1.0);
            let h = p + f * 0.55 + t * 1.3;
            m.quad([h - f * 0.25, h - t * 0.5, h + f * 0.25, h + t * 0.5], white, 1.0);
            m.quad([h - w * 0.5, h - t * 0.5, h + w * 0.5, h + t * 0.5], white, 1.0);
            m.tri([h + f * 0.2 + t * 0.2, h + f * 0.55, h + f * 0.2 - t * 0.2], vec3(0.95, 0.62, 0.2), 1.0);
        }
        Mood::Fly { .. } => {
            let flap = (time * 11.0 + b.phase * 7.0).sin();
            let glide = ((time * 0.6 + b.phase).sin() * 2.0).clamp(0.0, 1.0);
            let y = Vec3::Y * (0.075 * (flap * (1.0 - glide) + 0.35 * glide));
            let p = b.pos + Vec3::Y * 0.06;
            m.quad([p - f * 1.2, p + s * 0.22, p + f, p - s * 0.22], white, 1.0);
            for d in [1.0, -1.0] {
                let (e, t) = (p + s * d + y, p + s * 2.1 * d + y * 0.7 - f * 0.45);
                m.quad([p + f * 0.45, e + f * 0.35, e - f * 0.25, p - f * 0.4], white * 0.97, 1.0);
                m.tri([e + f * 0.35, t, e - f * 0.25], grey, 1.0);
            }
        }
    }
}
