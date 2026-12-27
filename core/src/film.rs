//! A short film of the town growing out of the sea, ten seconds long.
//!
//! The real town is put aside while a copy is built block by block. Frames are
//! drawn into a texture at a fixed rate, no matter how long that takes, and
//! come out as I420 pictures for a video encoder.

use crate::game::Game;
use crate::mesh::REACH;
use crate::town::Town;
use crate::{hash, lessons};
use glam::Vec2;
use std::time::Duration;

pub const FPS: u32 = 30;
pub const FRAMES: u32 = 10 * FPS;
/// The rest of the time belongs to the finished town.
const GROWING: u32 = FRAMES * 4 / 5;

pub struct Film {
    pub(crate) town: Town,
    /// Blocks in the order in which they appear.
    blocks: Vec<(u32, i32, u8)>,
    done: usize,
    frame: u32,
    size: (i32, i32),
    before: crate::game::Camera,
    end: crate::game::Camera,
    lesson: Option<u8>,
}

impl Game {
    /// `w` and `h` have to be even.
    pub fn film_start(&mut self, w: i32, h: i32) -> Result<(), String> {
        if self.film.is_some() || self.town.count == 0 {
            return Err("nothing to film".into());
        }
        if let Some(r) = &mut self.renderer {
            r.film_target(w, h)?;
        }
        let mut blocks = Vec::new();
        let (mut mid, mut n) = (Vec2::ZERO, 0.0);
        for c in 0..self.grid.cells.len() as u32 {
            for l in 0..=self.town.top(c) {
                if self.town.solid(c, l) {
                    blocks.push((c, l, self.town.get(c, l)));
                    mid += self.grid.cells[c as usize].center;
                    n += 1.0;
                }
            }
        }
        mid /= n;
        let order = |&(c, l, _): &(u32, i32, u8)| {
            let away = self.grid.cells[c as usize].center.distance(mid);
            // The same luck for a whole house, so that it never begins with the roof.
            let luck = (hash(c, 1, 70) % 100) as f32 * 0.018;
            ((away * 0.6 + l as f32 * 0.9 + luck) * 1000.0) as i32
        };
        blocks.sort_by_key(order);
        let before = self.goal;
        let size = std::mem::replace(&mut self.size, (w, h));
        self.frame_town();
        self.size = size;
        let end = crate::game::Camera { pitch: 0.58, ..self.goal };
        let lesson = self.lesson.take().filter(|&l| l < lessons::COUNT);
        let empty = Town::new(self.grid.cells.len());
        let town = std::mem::replace(&mut self.town, empty);
        self.film = Some(Film { town, blocks, done: 0, frame: 0, size: (w, h), before, end, lesson });
        self.new_scene();
        self.rebuild(Duration::from_secs(60));
        Ok(())
    }

    /// Next frame, `None` at the end. Also shows it on the screen.
    pub fn film_frame(&mut self) -> Option<Vec<u8>> {
        if !self.film_step() {
            return None;
        }
        let size = self.film.as_ref()?.size;
        let r = self.renderer.as_mut()?;
        let big = r.film_begin()?;
        let screen = std::mem::replace(&mut self.size, big);
        self.frame(1.0 / FPS as f32);
        self.size = screen;
        let px = self.renderer.as_mut()?.film_finish(screen);
        Some(i420(&px, size.0 as usize, size.1 as usize))
    }

    /// Builds what belongs to the next frame and moves the camera.
    pub(crate) fn film_step(&mut self) -> bool {
        let Some(f) = &mut self.film else { return false };
        if f.frame == FRAMES {
            return false;
        }
        f.frame += 1;
        let t = (f.frame as f32 / GROWING as f32).min(1.0);
        let until = (f.blocks.len() as f32 * t.powf(1.5)).ceil() as usize;
        let new: Vec<_> = f.blocks[f.done..until.min(f.blocks.len())].to_vec();
        f.done += new.len();
        // Moves back and around, slower and slower.
        let k = f.frame as f32 / FRAMES as f32;
        let e = 1.0 - (1.0 - k).powi(2);
        self.goal = f.end;
        self.goal.yaw += 1.5 * (e - 1.0);
        self.goal.dist *= 0.5 + 0.32 * e;
        self.cam = self.goal;
        let show = new.len().div_ceil(crate::render::POPS);
        for (i, &(c, l, v)) in new.iter().enumerate() {
            self.town.set(c, l, v);
            if i % show.max(1) == 0 {
                self.pop(c, l, true);
                if l == 0 {
                    self.fx.splash(glam::vec3(self.grid.cells[c as usize].center.x, 0.0, self.grid.cells[c as usize].center.y));
                }
            }
            for n in self.grid.around(c, REACH) {
                self.queue_chunk(n);
            }
        }
        if !new.is_empty() {
            for c in self.town.update_gardens(&self.grid) {
                self.queue_chunk(c);
            }
            self.life.town_changed(&self.grid, &self.town);
        }
        self.rebuild(Duration::from_secs(60));
        true
    }

    /// Brings the real town back, also in the middle of the film.
    pub fn film_end(&mut self) {
        let Some(f) = self.film.take() else { return };
        self.town = f.town;
        self.goal = f.before;
        self.cam = f.before;
        self.lesson = f.lesson;
        if let Some(r) = &mut self.renderer {
            r.film_drop();
        }
        self.new_scene();
        self.suggest();
    }

    pub fn is_filming(&self) -> bool {
        self.film.is_some()
    }
}

/// RGBA with the bottom row first to planes of Y, U and V with the top row first.
fn i420(px: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 3 / 2];
    let (luma, chroma) = out.split_at_mut(w * h);
    let (us, vs) = chroma.split_at_mut(w * h / 4);
    for (y, line) in luma.chunks_mut(w).enumerate() {
        let row = &px[(h - 1 - y) * w * 4..][..w * 4];
        for (o, p) in line.iter_mut().zip(row.as_chunks::<4>().0) {
            let (r, g, b) = (i32::from(p[0]), i32::from(p[1]), i32::from(p[2]));
            *o = ((66 * r + 129 * g + 25 * b + 4224) >> 8) as u8;
        }
        if y % 2 == 0 {
            let below = &px[(h - 2 - y) * w * 4..][..w * 4];
            let (u, v) = (&mut us[y / 2 * w / 2..][..w / 2], &mut vs[y / 2 * w / 2..][..w / 2]);
            for (x, (a, c)) in row.as_chunks::<8>().0.iter().zip(below.as_chunks::<8>().0).enumerate() {
                let sum = |k: usize| i32::from(a[k]) + i32::from(a[k + 4]) + i32::from(c[k]) + i32::from(c[k + 4]);
                let (r, g, b) = (sum(0), sum(1), sum(2));
                u[x] = ((-38 * r - 74 * g + 112 * b + 131_584) >> 10) as u8;
                v[x] = ((112 * r - 94 * g - 18 * b + 131_584) >> 10) as u8;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_film_leaves_the_town_as_it_was() {
        let mut g = Game::new();
        g.surprise(4);
        g.take_unsaved();
        let (save, blocks) = (g.save(), g.blocks());
        g.film_start(720, 1280).unwrap();
        for _ in 0..100 {
            assert!(g.film_step());
            g.frame(0.033);
        }
        // Autosave in the middle writes the real town.
        assert_eq!((g.save(), g.blocks(), g.take_unsaved()), (save.clone(), blocks, false));
        let mut n = 100;
        while g.film_step() {
            n += 1;
        }
        assert_eq!((n, g.town.count), (FRAMES, blocks));
        g.film_end();
        assert_eq!((g.save(), g.is_filming()), (save, false));
        g.film_start(720, 1280).unwrap();
        g.film_step();
        g.film_end();
        assert_eq!(g.blocks(), blocks);
    }

    #[test]
    fn colours_survive_the_conversion() {
        let px: Vec<u8> = [[255, 255, 255, 255], [0, 0, 0, 255]].iter().flat_map(|c| c.repeat(8)).collect();
        // White at the bottom, black at the top.
        let o = i420(&px, 4, 4);
        assert_eq!((o[0], o[15], o[16], o[23]), (16, 235, 128, 128));
        let red = i420(&[255, 0, 0, 255].repeat(4), 2, 2);
        assert_eq!(red, [82, 82, 82, 82, 90, 240]);
    }
}
