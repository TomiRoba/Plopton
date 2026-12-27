//! All sounds are synthesised, so the app ships no audio files.

use crate::Rng;
use std::f32::consts::TAU;

pub const RATE: usize = 22_050;

/// Names and WAV data of every sound.
pub fn all() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("place", wav(&place())),
        ("remove", wav(&remove())),
        ("splash", wav(&splash())),
        ("click", wav(&click())),
        ("sea", wav(&sea())),
    ]
}

fn render(seconds: f32, mut f: impl FnMut(f32) -> f32) -> Vec<f32> {
    let n = (seconds * RATE as f32) as usize;
    // Fade the last few milliseconds to avoid clicks.
    (0..n).map(|i| f(i as f32 / RATE as f32) * ((n - i) as f32 / 200.0).min(1.0)).collect()
}

/// Round, wooden plop with a rising pitch, like a drop falling into water.
fn place() -> Vec<f32> {
    let mut phase = 0.0;
    let mut r = Rng(1);
    render(0.32, |t| {
        let pitch = 290.0 + 360.0 * (1.0 - (-t * 26.0).exp());
        phase += TAU * pitch / RATE as f32;
        let body = phase.sin() * (-t * 17.0).exp() * (t * 400.0).min(1.0);
        let over = (phase * 2.01).sin() * (-t * 34.0).exp() * 0.25;
        let knock = (r.f() * 2.0 - 1.0) * (-t * 260.0).exp() * 0.35;
        (body + over + knock) * 0.62
    })
}

fn remove() -> Vec<f32> {
    let mut phase = 0.0;
    let mut r = Rng(2);
    let mut low = 0.0;
    render(0.34, |t| {
        phase += TAU * (430.0 * (-t * 9.0).exp() + 90.0) / RATE as f32;
        low += ((r.f() * 2.0 - 1.0) - low) * 0.22;
        (phase.sin() * (-t * 14.0).exp() * 0.5 + low * (-t * 16.0).exp() * 0.9) * 0.7
    })
}

fn splash() -> Vec<f32> {
    let mut r = Rng(3);
    let (mut a, mut b) = (0.0, 0.0);
    let mut phase = 0.0;
    render(0.75, |t| {
        a += ((r.f() * 2.0 - 1.0) - a) * (0.42 * (-t * 3.5).exp() + 0.05);
        b += (a - b) * 0.04;
        phase += TAU * (170.0 + 420.0 * (1.0 - (-t * 14.0).exp())) / RATE as f32;
        (a - b) * (-t * 6.5).exp() * (t * 90.0).min(1.0) * 0.85 + phase.sin() * (-t * 15.0).exp() * 0.4
    })
}

fn click() -> Vec<f32> {
    render(0.06, |t| (TAU * 1250.0 * t).sin() * (-t * 90.0).exp() * 0.35)
}

/// Eight seconds of calm waves which loop without a seam.
fn sea() -> Vec<f32> {
    let (n, fade) = (8 * RATE, RATE);
    let mut r = Rng(4);
    let (mut a, mut b, mut c) = (0.0f32, 0.0f32, 0.0f32);
    let raw: Vec<f32> = (0..n + fade)
        .map(|i| {
            let t = i as f32 / n as f32 * TAU;
            a += ((r.f() * 2.0 - 1.0) - a) * (0.10 + 0.05 * (t * 2.0).sin());
            b += (a - b) * 0.25;
            c += (b - c) * 0.004;
            (b - c) * (0.55 + 0.25 * (t * 2.0).sin() + 0.16 * (t * 3.0 + 1.0).sin())
        })
        .collect();
    (0..n)
        .map(|i| {
            if i < fade {
                let k = i as f32 / fade as f32 * TAU / 4.0;
                raw[i] * k.sin() + raw[i + n] * k.cos()
            } else {
                raw[i]
            }
        })
        .collect()
}

pub(crate) fn wav(s: &[f32]) -> Vec<u8> {
    let bytes = (s.len() * 2) as u32;
    let mut o = Vec::with_capacity(44 + bytes as usize);
    o.extend(b"RIFF");
    o.extend((36 + bytes).to_le_bytes());
    o.extend(b"WAVEfmt ");
    o.extend(16u32.to_le_bytes());
    o.extend(1u16.to_le_bytes());
    o.extend(1u16.to_le_bytes());
    o.extend((RATE as u32).to_le_bytes());
    o.extend((RATE as u32 * 2).to_le_bytes());
    o.extend(2u16.to_le_bytes());
    o.extend(16u16.to_le_bytes());
    o.extend(b"data");
    o.extend(bytes.to_le_bytes());
    for x in s {
        o.extend(((x.clamp(-1.0, 1.0) * 32_767.0) as i16).to_le_bytes());
    }
    o
}

#[cfg(test)]
mod tests {
    #[test]
    fn sounds_are_audible_and_do_not_clip() {
        for (name, w) in super::all() {
            let peak = w[44..]
                .chunks(2)
                .map(|b| i32::from(i16::from_le_bytes([b[0], b[1]])).abs())
                .max()
                .unwrap();
            assert!((1500..32_700).contains(&peak), "{name}: {peak}");
        }
    }
}
