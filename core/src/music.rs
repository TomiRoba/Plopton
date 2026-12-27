//! Two endless tunes, composed and played by a few lines of code.
//!
//! Every note is added to a ring: what still sounds at the end goes on at the
//! beginning, so the loops have no seam.

use crate::sound::{wav, RATE};
use crate::Rng;
use std::f32::consts::TAU;

struct Tune {
    /// Seconds per beat, four beats are a bar.
    beat: f32,
    /// Bass note and chord of every bar, as MIDI notes.
    bars: &'static [(i32, [i32; 4])],
    /// Notes the melody may use.
    scale: &'static [i32],
    seed: u32,
    /// Of ten beats in the melody, how many have a note.
    dense: usize,
    bright: f32,
    echo: f32,
}

/// Light and walking, like a music box in the sun.
const DAY: Tune = Tune {
    beat: 0.76,
    bars: &[
        (41, [53, 57, 60, 64]), (38, [53, 57, 60, 62]), (46, [53, 58, 62, 65]), (36, [52, 55, 60, 62]),
        (41, [53, 57, 60, 64]), (45, [52, 57, 60, 64]), (46, [53, 58, 62, 65]), (36, [52, 55, 58, 64]),
        (43, [53, 58, 62, 65]), (36, [52, 55, 60, 64]), (45, [52, 55, 60, 64]), (38, [53, 57, 60, 65]),
        (46, [53, 57, 58, 62]), (36, [52, 55, 58, 62]), (41, [53, 57, 60, 67]), (41, [53, 57, 60, 65]),
    ],
    scale: &[65, 67, 69, 72, 74, 77, 79, 81],
    seed: 21,
    dense: 6,
    bright: 0.34,
    echo: 0.30,
};

/// Slow and sparse, with long low chords.
const NIGHT: Tune = Tune {
    beat: 1.08,
    bars: &[
        (38, [50, 57, 60, 65]), (34, [50, 53, 57, 62]), (41, [48, 53, 57, 64]), (36, [48, 55, 58, 64]),
        (38, [50, 57, 60, 65]), (43, [50, 55, 58, 65]), (34, [50, 53, 57, 60]), (33, [49, 55, 57, 64]),
        (43, [50, 55, 58, 62]), (36, [48, 55, 58, 64]), (41, [48, 53, 57, 60]), (38, [50, 53, 57, 60]),
    ],
    scale: &[62, 65, 67, 69, 72, 74, 77],
    seed: 5,
    dense: 3,
    bright: 0.16,
    echo: 0.46,
};

/// Names and WAV data of both tunes.
pub fn all() -> [(&'static str, Vec<u8>); 2] {
    [("day", wav(&play(&DAY))), ("night", wav(&play(&NIGHT)))]
}

fn pitch(note: i32) -> f32 {
    440.0 * ((note - 69) as f32 / 12.0).exp2()
}

/// Adds a decaying sine to the ring. Runs as a recurrence, sines are slow on old phones.
fn sine(ring: &mut [f32], at: f32, freq: f32, gain: f32, rise: f32, fall: f32, length: f32) {
    let rate = RATE as f32;
    let start = (at * rate) as usize;
    let w = TAU * freq / rate;
    let (k, mut a, mut b) = (2.0 * w.cos(), 0.0f32, w.sin());
    let (decay, mut level) = ((-1.0 / (fall * rate)).exp(), gain);
    let n = (length * rate) as usize;
    let up = (rise * rate).max(1.0);
    for i in 0..n {
        let env = level * (i as f32 / up).min(1.0) * ((n - i) as f32 / (0.05 * rate)).min(1.0);
        let j = (start + i) % ring.len();
        ring[j] += a * env;
        (a, b) = (b, k * b - a);
        level *= decay;
    }
}

fn bell(ring: &mut [f32], at: f32, note: i32, gain: f32, bright: f32) {
    let f = pitch(note);
    sine(ring, at, f, gain, 0.004, 0.75, 3.0);
    sine(ring, at, f * 2.0, gain * bright, 0.003, 0.4, 1.6);
    sine(ring, at, f * 3.93, gain * bright * 0.4, 0.002, 0.12, 0.5);
}

fn pad(ring: &mut [f32], at: f32, note: i32, gain: f32, length: f32) {
    let f = pitch(note);
    // Two voices slightly out of tune make it breathe.
    for d in [0.9985, 1.0017] {
        sine(ring, at, f * d, gain, length * 0.38, length * 0.8, length * 1.5);
        sine(ring, at, f * d * 2.0, gain * 0.16, length * 0.45, length * 0.6, length * 1.3);
    }
}

fn play(t: &Tune) -> Vec<f32> {
    let bar = t.beat * 4.0;
    let n = (bar * t.bars.len() as f32 * RATE as f32) as usize;
    let mut ring = vec![0.0; n];
    let mut r = Rng(t.seed);
    let mut step = t.scale.len() / 2;
    // Rhythm and steps of two bars, which come back so that it sounds like a song.
    let motif: Vec<Option<i32>> =
        (0..16).map(|i| (i % 8 == 0 || r.below(10) < t.dense).then(|| r.below(5) as i32 - 2)).collect();
    for (b, (bass, chord)) in t.bars.iter().enumerate() {
        let at = b as f32 * bar;
        for &c in chord {
            pad(&mut ring, at, c, 0.035, bar);
        }
        sine(&mut ring, at, pitch(*bass), 0.16, 0.03, 1.4, bar);
        sine(&mut ring, at, pitch(*bass) * 2.0, 0.05, 0.02, 0.8, bar);
        // Broken chord
        if t.dense > 4 {
            for (i, k) in [0, 2, 1, 3, 2, 1].into_iter().enumerate() {
                let late = r.f() * 0.012;
                bell(&mut ring, at + (i as f32 + 1.0) * t.beat * 0.5 + late, chord[k] + 12, 0.035, t.bright * 0.5);
            }
        }
        // Every fourth pair of bars rests.
        if b % 8 >= 6 && t.dense > 4 {
            continue;
        }
        for i in 0..8 {
            let Some(d) = motif[(b % 2) * 8 + i] else { continue };
            step = (step as i32 + d + r.below(2) as i32).clamp(0, t.scale.len() as i32 - 1) as usize;
            if step == t.scale.len() - 1 {
                step -= 2;
            }
            let mut note = t.scale[step];
            if i % 4 == 0 {
                // Strong beats take the closest note of the chord.
                let all = chord.iter().flat_map(|c| [c + 12, c + 24]);
                note = all.min_by_key(|c| (c - note).abs()).unwrap_or(note);
            }
            let gain = if i % 4 == 0 { 0.12 } else { 0.09 } * (0.85 + 0.3 * r.f());
            bell(&mut ring, at + i as f32 * t.beat * 0.5 + r.f() * 0.015, note, gain, t.bright);
        }
    }
    echo(&mut ring, (t.beat * 0.75 * RATE as f32) as usize, t.echo);
    echo(&mut ring, (0.043 * RATE as f32) as usize, 0.25);
    let peak = ring.iter().fold(0.0f32, |a, x| a.max(x.abs()));
    ring.iter_mut().for_each(|x| *x *= 0.6 / peak);
    ring
}

/// Runs around the ring twice, so the first notes hear the echo of the last ones.
fn echo(ring: &mut [f32], delay: usize, k: f32) {
    let dry = ring.to_vec();
    let n = ring.len();
    let mut soft = 0.0;
    for i in 0..2 * n {
        soft += (ring[(i + n - delay) % n] - soft) * 0.45;
        ring[i % n] = dry[i % n] + soft * k;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn tunes_loop_without_a_seam() {
        for (name, w) in super::all() {
            let s: Vec<i32> = w[44..].chunks(2).map(|b| i32::from(i16::from_le_bytes([b[0], b[1]]))).collect();
            let peak = s.iter().map(|x| x.abs()).max().unwrap();
            assert!((15_000..24_000).contains(&peak), "{name}: {peak}");
            // Attacks aside, neighbouring samples are close, also across the end.
            let jump = s.windows(2).map(|p| (p[1] - p[0]).abs()).max().unwrap();
            assert!((s[0] - s[s.len() - 1]).abs() <= jump, "{name}");
            let seconds = s.len() / super::RATE;
            assert!((40..60).contains(&seconds), "{name}: {seconds}");
        }
    }

    /// `cargo test --release -p town-core write_tunes -- --ignored` to listen to them.
    #[test]
    #[ignore = "writes files"]
    fn write_tunes() {
        for (name, w) in super::all() {
            std::fs::write(std::env::temp_dir().join(format!("plopton-{name}.wav")), w).unwrap();
        }
    }
}
