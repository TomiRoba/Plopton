//! Platform independent core of the town builder.
//!
//! * [`grid`]   irregular grid the town is built on
//! * [`town`]   which blocks exist, undo history, save format
//! * [`lessons`] tutorial, finds the next block to place
//! * [`mesh`]   turns blocks into houses, roofs, arches, gardens
//! * [`render`] OpenGL ES 2.0 renderer
//! * [`fx`]     birds, particles
//! * [`film`]   a video of the town growing
//! * [`life`]   people, cats, sails and lamps
//! * [`weather`] seasons, rain, snow, fog
//! * [`game`]   input, camera, animation; the API used by the platform shells
//! * [`music`]  two calm tunes, for the day and for the night
//! * [`sound`]  synthesised sound effects

pub mod film;
pub mod fx;
pub mod game;
pub mod grid;
pub mod lessons;
pub mod life;
pub mod mesh;
pub mod music;
pub mod render;
pub mod sound;
pub mod town;
pub mod weather;

pub use game::{Event, Game};
pub use glow;

/// Deterministic integer hash. All procedural choices go through this, so a
/// town looks identical on every device.
pub fn hash(a: u32, b: u32, c: u32) -> u32 {
    let mut h = a
        .wrapping_mul(0x9E37_79B1)
        ^ b.wrapping_mul(0x85EB_CA77).rotate_left(13)
        ^ c.wrapping_mul(0xC2B2_AE3D).rotate_left(21);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^ (h >> 15)
}

/// Small sequential generator used for effects and grid shuffling.
pub struct Rng(pub u32);

impl Rng {
    pub fn bits(&mut self) -> u32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9);
        hash(self.0, 17, 91)
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.bits() as usize) % n.max(1)
    }
    /// Uniform in `0.0..1.0`.
    pub fn f(&mut self) -> f32 {
        (self.bits() >> 8) as f32 / (1u32 << 24) as f32
    }
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
}
