//! Seasons, rain, snow, fog and rainbows.
//!
//! Drops and flakes have no state: their place follows from their number and
//! the time, wrapped into a box around the middle of the view.

use crate::fx::FxMesh;
use crate::mesh::Season;
use crate::render::{Climate, Sky};
use crate::{hash, Rng};
use glam::{vec2, vec3, Vec2, Vec3, Vec4};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Forecast {
    /// Mostly fine, now and then something falls from the sky.
    Changing,
    #[default]
    Clear,
    /// Rain, in winter snow.
    Wet,
    Fog,
}

/// What the camera looks at, for placing things around it.
pub struct Eye {
    pub target: Vec3,
    pub dist: f32,
    /// Horizontal direction from the town to the camera.
    pub back: Vec3,
    pub right: Vec3,
    pub up: Vec3,
}

pub struct Weather {
    pub season: Season,
    pub forecast: Forecast,
    /// What happens at the moment, and for how many seconds.
    now: Forecast,
    left: f32,
    rng: Rng,
    wet: f32,
    fog: f32,
    snow: f32,
    leaves: f32,
    blossom: f32,
    rainbow: f32,
}

impl Default for Weather {
    fn default() -> Self {
        Weather {
            season: Season::Summer,
            forecast: Forecast::Clear,
            now: Forecast::Clear,
            left: 60.0,
            rng: Rng(4711),
            wet: 0.0,
            fog: 0.0,
            snow: 0.0,
            leaves: 0.0,
            blossom: 0.0,
            rainbow: 0.0,
        }
    }
}

fn glide(x: &mut f32, goal: f32, step: f32) {
    *x += (goal - *x).clamp(-step, step);
}

impl Weather {
    pub fn seed(&mut self, seed: u32) {
        self.rng = Rng(seed | 1);
        self.left = self.rng.range(40.0, 110.0);
    }

    pub fn set(&mut self, season: Season, forecast: Forecast) {
        self.season = season;
        if forecast != self.forecast {
            self.forecast = forecast;
            self.left = self.rng.range(25.0, 60.0);
            self.now = if forecast == Forecast::Changing { Forecast::Clear } else { forecast };
        }
    }

    /// How much it rains, without snow.
    pub fn rain(&self) -> f32 {
        if self.season == Season::Winter { 0.0 } else { self.wet }
    }

    /// Jumps to the final state, for pictures.
    pub fn settle(&mut self) {
        let left = std::mem::replace(&mut self.left, f32::MAX);
        self.update(1000.0);
        self.left = left;
        self.rainbow = 0.0;
    }

    pub fn update(&mut self, dt: f32) {
        self.left -= dt;
        if self.forecast == Forecast::Changing && self.left < 0.0 {
            let calm = self.now != Forecast::Clear;
            let fog = [35, 20, 40, 15][self.season as usize];
            self.now = if calm {
                Forecast::Clear
            } else if self.rng.below(100) < fog {
                Forecast::Fog
            } else {
                Forecast::Wet
            };
            self.left = if calm { self.rng.range(80.0, 170.0) } else { self.rng.range(35.0, 70.0) };
        }
        let (wet, was) = (self.now == Forecast::Wet, self.wet);
        glide(&mut self.wet, f32::from(wet), dt * 0.3);
        glide(&mut self.fog, f32::from(self.now == Forecast::Fog), dt * 0.25);
        glide(&mut self.snow, f32::from(self.season == Season::Winter), dt * 0.45);
        glide(&mut self.leaves, f32::from(self.season == Season::Autumn), dt * 0.6);
        glide(&mut self.blossom, f32::from(self.season == Season::Spring), dt * 0.6);
        // It appears when the sun comes back.
        if !wet && was > 0.5 && self.wet <= 0.5 && self.season != Season::Winter {
            self.rainbow = 28.0;
        }
        self.rainbow = if wet { 0.0 } else { (self.rainbow - dt).max(0.0) };
    }

    pub fn climate(&self, dist: f32) -> Climate {
        let f = self.fog.max(self.wet * 0.35);
        let mix = |a: f32, b: f32| a + (b - a) * f;
        Climate {
            snow: self.snow,
            leaf: Vec4::new(1.0, 0.56, 0.20, 0.9 * self.leaves),
            blossom: self.blossom,
            fog: vec2(mix(45.0, dist * 0.35), mix(130.0, dist * 2.1)),
        }
    }

    /// Clouds take the colour out of the sky and most of the sunlight.
    pub fn cover(&self, mut s: Sky) -> Sky {
        let w = self.wet * if self.season == Season::Winter { 0.6 } else { 1.0 };
        let grey = |c: Vec3, k: f32| {
            let l = c.dot(vec3(0.3, 0.55, 0.15));
            c.lerp(vec3(0.93, 0.98, 1.05) * l * 0.9, k)
        };
        let k = (w * 0.75).max(self.fog * 0.6);
        s.zenith = grey(s.zenith, k).lerp(grey(s.horizon, k), self.fog * 0.8);
        s.horizon = grey(s.horizon, k);
        s.water = grey(s.water, k * 0.6);
        s.sun_col *= 1.0 - 0.62 * w.max(self.fog * 0.8);
        s.amb_up = grey(s.amb_up, k * 0.6);
        s.amb_down = grey(s.amb_down, k * 0.6);
        // Snow throws light back from below.
        s.amb_down = s.amb_down.lerp(s.amb_up, self.snow * 0.3);
        s
    }

    /// `amount` is the number of drops, `water` tells where rings can appear.
    pub fn draw(&self, m: &mut FxMesh, eye: &Eye, time: f32, night: f32, amount: usize, water: impl Fn(Vec2) -> bool) {
        let s = eye.dist / 15.0;
        let (wide, high) = (eye.dist * 1.25, eye.dist * 0.75);
        let place = |i: u32, wind: Vec2, fall: f32| {
            let h = hash(i, 17, 5);
            let part = |k: u32| (h >> k & 1023) as f32 / 1023.0;
            let y = (part(20) * high - fall * time).rem_euclid(high);
            let x = (part(0) * wide + wind.x * time - eye.target.x).rem_euclid(wide) - wide * 0.5;
            let z = (part(10) * wide + wind.y * time - eye.target.z).rem_euclid(wide) - wide * 0.5;
            // Nothing pops in or out at the upper end.
            let edge = ((high - y) / high * 6.0).min(1.0);
            (vec3(eye.target.x + x, y, eye.target.z + z), h, edge)
        };
        let winter = self.season == Season::Winter;
        if self.wet > 0.02 && winter {
            for i in 0..(amount as f32 * self.wet) as u32 {
                let (p, h, edge) = place(i, vec2(0.25, 0.12) * s, (0.55 + (h01(i) * 0.4)) * s);
                let sway = (time * 1.3 + (h % 63) as f32 * 0.1).sin() * 0.12 * s;
                let r = (0.018 + (h >> 5 & 7) as f32 * 0.0028) * s;
                diamond(m, p + eye.right * sway, eye.right * r, eye.up * r, Vec3::ONE, 0.92 * edge);
            }
        } else if self.wet > 0.02 {
            let lean = vec3(0.05, -1.0, 0.02) * 0.42 * s;
            for i in 0..(amount as f32 * self.wet) as u32 {
                let (p, _, edge) = place(i, vec2(0.4, 0.15) * s, 8.5 * s);
                let w = eye.right * 0.0055 * s;
                m.quad([p - w, p + w, p + w - lean, p - w - lean], vec3(0.86, 0.92, 0.98), 0.38 * edge);
            }
            // Rings on the water
            for i in 0..(amount as f32 * self.wet * 0.3) as u32 {
                let t = time / 0.9 + h01(i);
                let (k, t) = (t.floor(), t.fract());
                let h = hash(i, k as u32, 6);
                let at = vec2((h & 1023) as f32, (h >> 10 & 1023) as f32) / 1023.0 - 0.5;
                let p = vec2(eye.target.x, eye.target.z) + at * wide;
                if water(p) {
                    ring(m, vec3(p.x, 0.02, p.y), (0.04 + 0.2 * t) * s.max(0.6), 0.016 * s.max(0.6), Vec3::ONE, 0.55 * (1.0 - t));
                }
            }
        }
        let drift = self.leaves.max(self.blossom) * (1.0 - self.wet);
        if drift > 0.02 {
            for i in 0..(amount as f32 * drift * 0.16) as u32 {
                let (p, h, edge) = place(i, vec2(0.5, 0.2) * s, 0.42 * s);
                let col = if self.leaves > self.blossom {
                    [vec3(0.93, 0.55, 0.20), vec3(0.85, 0.33, 0.20), vec3(0.95, 0.75, 0.30)][h as usize % 3]
                } else {
                    [vec3(0.98, 0.76, 0.84), vec3(1.0, 0.90, 0.93)][h as usize % 2]
                };
                let a = time * 2.2 + (h % 100) as f32;
                let r = 0.034 * s;
                let (x, y) = (eye.right * a.cos() + eye.up * a.sin(), eye.up * a.cos() - eye.right * a.sin());
                diamond(m, p + eye.right * (a * 0.7).sin() * 0.2 * s, x * r, y * r * (0.25 + 0.4 * (a * 1.3).sin().abs()), col, edge);
            }
        }
        let glow = (self.rainbow / 6.0).min((28.0 - self.rainbow) / 5.0).min(1.0) * (1.0 - night * 1.4);
        if self.rainbow > 0.0 && glow > 0.01 {
            self.arc(m, eye, glow);
        }
    }

    /// Always stands behind the town, like a real one it cannot be reached.
    fn arc(&self, m: &mut FxMesh, eye: &Eye, glow: f32) {
        const N: usize = 28;
        const COLORS: [Vec3; 6] = [
            Vec3::new(0.95, 0.35, 0.33), Vec3::new(0.98, 0.62, 0.28), Vec3::new(0.98, 0.87, 0.38),
            Vec3::new(0.45, 0.80, 0.45), Vec3::new(0.35, 0.62, 0.92), Vec3::new(0.60, 0.45, 0.82),
        ];
        let mid = vec3(eye.target.x, 0.0, eye.target.z) - eye.back * eye.dist * 0.5;
        let (r, w) = (eye.dist * 0.40, eye.dist * 0.0105);
        for (b, &col) in COLORS.iter().enumerate() {
            let (r0, r1) = (r - w * (b + 1) as f32, r - w * b as f32);
            for i in 0..N {
                let at = |k: usize, r: f32| {
                    let a = k as f32 / N as f32 * PI;
                    mid + eye.right * a.cos() * r + Vec3::Y * a.sin() * r
                };
                // The feet melt into the haze above the water.
                let clear = |k: usize| {
                    let up = ((k as f32 / N as f32 * PI).sin() / 0.62).min(1.0);
                    0.42 * glow * up * up
                };
                let (p, q) = (clear(i), clear(i + 1));
                m.shaded([at(i, r0), at(i, r1), at(i + 1, r1)], col, [p, p, q]);
                m.shaded([at(i, r0), at(i + 1, r1), at(i + 1, r0)], col, [p, q, q]);
            }
        }
    }
}

fn h01(i: u32) -> f32 {
    (hash(i, 3, 8) & 1023) as f32 / 1023.0
}

fn diamond(m: &mut FxMesh, p: Vec3, x: Vec3, y: Vec3, c: Vec3, a: f32) {
    m.quad([p - x, p - y, p + x, p + y], c, a);
}

fn ring(m: &mut FxMesh, p: Vec3, r: f32, w: f32, c: Vec3, a: f32) {
    let at = |i: usize, r: f32| {
        let a = i as f32 / 8.0 * TAU;
        p + vec3(a.cos(), 0.0, a.sin()) * r
    };
    for i in 0..8 {
        m.quad([at(i, r - w), at(i, r), at(i + 1, r), at(i + 1, r - w)], c, a);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weather_changes_and_returns() {
        let mut w = Weather::default();
        w.set(Season::Autumn, Forecast::Changing);
        let (mut wet, mut dry, mut fog, mut bows) = (0, 0, 0, 0);
        for _ in 0..200_000 {
            w.update(0.05);
            wet += u32::from(w.wet > 0.9);
            dry += u32::from(w.wet + w.fog < 0.1);
            fog += u32::from(w.fog > 0.9);
            bows += u32::from(w.rainbow > 0.0);
        }
        assert!(wet > 10_000 && fog > 10_000 && bows > 1_000 && dry > wet + fog, "{wet} {fog} {bows} {dry}");
    }
}
