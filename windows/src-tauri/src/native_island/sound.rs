// The approval card's sound without the web island: core/sounds-synth.ts's
// `approval` and `question` recipes (a bell in the look's timbre), rendered
// here and played once through rodio at the island's volume. A file of the
// user's own in the sounds folder (sounds.rs) replaces it, as on the web;
// Sounds off or Do not disturb keep it silent. Nothing stays loaded: the
// output opens for the sound and closes after it. Pure but `play`.

#![cfg_attr(not(windows), allow(dead_code))]

use std::f32::consts::PI;

pub const SAMPLE_RATE: u32 = 48_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Flavor {
    Wood,
    Warm,
    Glass,
}

/// sounds-synth.ts's flavorOf: Night → wood, Ember → warm, Frost → glass.
pub fn flavor_of(look: &str) -> Flavor {
    match look {
        "ember" | "blaze" => Flavor::Warm,
        "frost" | "tide" => Flavor::Glass,
        _ => Flavor::Wood,
    }
}

fn len(sr: f32, dur: f32) -> usize {
    ((sr * dur).round() as usize).max(1)
}

fn env(i: usize, n: usize, sr: f32, attack: f32, release: f32, curve: f32) -> f32 {
    let t = i as f32 / sr;
    let dur = n as f32 / sr;
    let a = (t / attack.max(1e-4)).min(1.0);
    let r = ((dur - t) / release.max(1e-4)).clamp(0.0, 1.0);
    a * r * (-curve * t / dur.max(1e-4)).exp()
}

/// sounds-synth.ts's rng (mulberry32): the same puff every time.
fn rng(seed: u32) -> impl FnMut() -> f32 {
    let mut s = seed;
    move || {
        s = s.wrapping_add(0x6d2b_79f5);
        let mut x = (s ^ (s >> 15)).wrapping_mul(1 | s);
        x = (x.wrapping_add((x ^ (x >> 7)).wrapping_mul(61 | x))) ^ x;
        ((x ^ (x >> 14)) as f64 / 4_294_967_296.0) as f32
    }
}

fn noise(sr: f32, dur: f32, amp: f32, lp: f32, curve: f32) -> Vec<f32> {
    let n = len(sr, dur);
    let mut r = rng(7);
    let (mut acc, mut peak) = (0.0f32, 1e-9f32);
    let mut out = vec![0.0; n];
    for v in out.iter_mut() {
        let g = (-2.0 * (1.0 - r()).ln()).sqrt() * (2.0 * PI * r()).cos();
        acc += lp * (g - acc);
        *v = acc;
        peak = peak.max(acc.abs());
    }
    for (i, v) in out.iter_mut().enumerate() {
        *v = amp * *v / peak * env(i, n, sr, 0.001, 0.02, curve);
    }
    out
}

fn add(into: &mut [f32], part: &[f32], start: f32, sr: f32) {
    let at = (start * sr).round() as usize;
    for (i, p) in part.iter().enumerate() {
        if let Some(v) = into.get_mut(at + i) {
            *v += p;
        }
    }
}

fn bell(sr: f32, flavor: Flavor, freq: f32, dur: f32, amp: f32, bright: f32, curve: f32) -> Vec<f32> {
    let n = len(sr, dur);
    let (ratio, fade, second, extra) = match flavor {
        Flavor::Wood => (3.93, 22.0, 0.08, 0.0),
        Flavor::Warm => (2.76, 10.0, 0.3, 0.0),
        Flavor::Glass => (2.76, 5.0, 0.12, 0.18),
    };
    let w = 2.0 * PI * freq;
    let mut out: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / sr;
            let mut v = (w * t).sin() + bright * (w * ratio * t).sin() * (-fade * t).exp() + second * (2.0 * w * t).sin();
            if extra > 0.0 {
                v += extra * (w * 5.4 * t).sin() * (-9.0 * t).exp();
            }
            amp * v * env(i, n, sr, 0.004, 0.05, if flavor == Flavor::Wood { curve * 1.4 } else { curve })
        })
        .collect();
    if flavor == Flavor::Wood {
        add(&mut out, &noise(sr, 0.006, 0.12 * amp, 0.4, 20.0), 0.0, sr);
    }
    out
}

fn glide(sr: f32, f0: f32, f1: f32, dur: f32, amp: f32, curve: f32) -> Vec<f32> {
    let n = len(sr, dur);
    let mut ph = 0.0f32;
    (0..n)
        .map(|i| {
            let t = i as f32 / sr;
            let f = f0 * (f1 / f0).powf(t / dur);
            ph += 2.0 * PI * f / sr;
            amp * ph.sin() * env(i, n, sr, 0.004, 0.04, curve)
        })
        .collect()
}

/// sounds-synth.ts's tone: a sine or a triangle at `freq`.
fn tone(sr: f32, freq: f32, dur: f32, amp: f32, tri: bool, curve: f32) -> Vec<f32> {
    let n = len(sr, dur);
    let mut ph = 0.0f32;
    (0..n)
        .map(|i| {
            ph += 2.0 * PI * freq / sr;
            let v = if tri { (2.0 / PI) * ph.sin().asin() } else { ph.sin() };
            amp * v * env(i, n, sr, 0.006, 0.05, curve)
        })
        .collect()
}

fn seq(sr: f32, parts: Vec<(f32, Vec<f32>)>) -> Vec<f32> {
    let end = parts.iter().map(|(t, p)| (t * sr).round() as usize + p.len()).max().unwrap_or(0) + (0.02 * sr).round() as usize;
    let mut out = vec![0.0; end];
    for (t, p) in &parts {
        add(&mut out, p, *t, sr);
    }
    out
}

/// sounds-synth.ts's note: "E5" → Hz.
fn note(name: &str) -> f32 {
    let semis = match &name[..1] {
        "C" => -9,
        "D" => -7,
        "E" => -5,
        "F" => -4,
        "G" => -2,
        "A" => 0,
        _ => 2,
    } + i32::from(name.contains('#'));
    let octave: i32 = name[name.len() - 1..].parse().unwrap_or(4);
    440.0 * 2f32.powf((semis + 12 * (octave - 4)) as f32 / 12.0)
}

/// The recipe for `name` ("approval", "question", "peek", "pop", "dizzy", "greet", "slap" or "annoyed"), peak-normalised to 0.8 like renderSound.
pub fn render(name: &str, flavor: Flavor, sr: u32) -> Option<Vec<f32>> {
    let sr = sr as f32;
    let b = |f: &str, dur: f32, amp: f32, bright: f32| bell(sr, flavor, note(f), dur, amp, bright, 4.0);
    let mut out = match name {
        "approval" => seq(sr, vec![(0.0, b("E5", 0.3, 0.5, 0.5)), (0.16, b("B5", 0.3, 0.5, 0.5)), (0.42, b("E5", 0.25, 0.5, 0.35)), (0.56, b("B5", 0.3, 0.5, 0.35))]),
        "question" => seq(sr, vec![(0.0, b("C5", 0.2, 0.5, 0.35)), (0.12, glide(sr, note("C5"), note("F5"), 0.28, 0.45, 3.0))]),
        // « Hey Groovy » heard: he listens (sounds-synth.ts's peek).
        "peek" => glide(sr, 500.0, 1100.0, 0.14, 0.45, 3.0),
        // Groovy on the desktop (stage 6): a poke, his annoyed hum, the pop as he lands, hello.
        "pop" => glide(sr, 900.0, 380.0, 0.09, 0.5, 5.0),
        // Three pokes (sounds-synth.ts's dizzy, without its vibrato).
        "dizzy" => glide(sr, 900.0, 300.0, 0.7, 0.4, 1.5),
        "greet" => seq(sr, vec![(0.0, b("C5", 0.25, 0.5, 0.35)), (0.09, b("E5", 0.25, 0.5, 0.35)), (0.18, b("G5", 0.45, 0.5, 0.35))]),
        "slap" => seq(sr, vec![(0.0, noise(sr, 0.09, 0.8, 0.35, 18.0)), (0.0, tone(sr, 180.0, 0.08, 0.4, false, 10.0))]),
        "annoyed" => seq(sr, vec![(0.0, tone(sr, note("D4"), 0.14, 0.45, true, 3.0)), (0.13, tone(sr, note("C#4"), 0.25, 0.45, true, 3.0))]),
        _ => return None,
    };
    let peak = out.iter().fold(1e-9f32, |m, v| m.max(v.abs()));
    for v in out.iter_mut() {
        *v *= 0.8 / peak;
    }
    Some(out)
}

/// Plays `name` once (the approval card or a question came up), as Sound.play does: not with
/// Sounds off or Do not disturb, the user's own file first, at the island's volume. On its own
/// thread, which ends with the sound (no output kept open).
#[cfg(windows)]
pub fn play(app: &tauri::AppHandle, name: &'static str) {
    use tauri::Manager;
    let (on, volume, look) = {
        let s = app.state::<crate::Shared>().settings.lock().unwrap().clone();
        (s.sound_enabled && !s.do_not_disturb, s.sound_volume as f32, s.groovy_look.clone())
    };
    if !on {
        return;
    }
    let _ = std::thread::Builder::new().name("groovy-native-sound".into()).spawn(move || {
        let Ok(mut out) = rodio::DeviceSinkBuilder::open_default_sink() else { return };
        out.log_on_drop(false);
        let player = rodio::Player::connect_new(out.mixer());
        player.set_volume(volume);
        let own = crate::sounds::custom_bytes(name).and_then(|b| rodio::Decoder::new(std::io::Cursor::new(b)).ok());
        match own {
            Some(d) => player.append(d),
            None => {
                let Some(samples) = render(name, flavor_of(&look), SAMPLE_RATE) else { return };
                player.append(rodio::buffer::SamplesBuffer::new(std::num::NonZero::new(1).unwrap(), std::num::NonZero::new(SAMPLE_RATE).unwrap(), samples));
            }
        }
        player.sleep_until_end();
        crate::log::line(format!("native sheet: played the {name} sound"));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_approval_sounds_are_the_web_recipes() {
        assert!((note("A4") - 440.0).abs() < 0.01);
        assert!((note("E5") - 659.26).abs() < 0.05);
        let a = render("approval", Flavor::Wood, SAMPLE_RATE).unwrap();
        // seq's length: the last bell at 0.56 s, 0.3 s long, and the 20 ms tail.
        assert_eq!(a.len(), (0.56f32 * 48_000.0).round() as usize + 14_400 + 960);
        let peak = a.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!((peak - 0.8).abs() < 1e-3, "normalised as renderSound: {peak}");
        assert!(a.iter().all(|v| v.is_finite()));
        let q = render("question", Flavor::Glass, SAMPLE_RATE).unwrap();
        assert!(q.len() > 18_000 && q.len() < 21_000);
        assert_ne!(render("approval", Flavor::Warm, 48_000), render("approval", Flavor::Glass, 48_000), "the look's timbre");
        assert!(render("nope", Flavor::Wood, 48_000).is_none());
        let p = render("peek", Flavor::Wood, 48_000).unwrap();
        assert!((p.len() as f32 / 48_000.0 - 0.14).abs() < 0.02, "the wake's peek is short");
        assert_eq!(flavor_of("ember"), Flavor::Warm);
    }
}
