//! Procedurally synthesised sound effects. No audio assets are shipped.

use macroquad::audio::{PlaySoundParams, Sound, load_sound_from_bytes, play_sound};
use macroquad::time::get_time;

/// Every sound the game can make.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SfxEvent {
    Click,
    Select,
    Command,
    Chop,
    Build,
    Melee,
    Arrow,
    Train,
    BuildDone,
    AgeUp,
    Victory,
    Defeat,
    Error,
    Deposit,
    Alert,
    Attack,
    Heal,
    /// Pickaxe on gold or stone.
    Mine,
    /// A building comes down.
    Crumble,
}

pub const SFX_COUNT: usize = 19;

impl SfxEvent {
    pub const ALL: [SfxEvent; SFX_COUNT] = [
        SfxEvent::Click,
        SfxEvent::Select,
        SfxEvent::Command,
        SfxEvent::Chop,
        SfxEvent::Build,
        SfxEvent::Melee,
        SfxEvent::Arrow,
        SfxEvent::Train,
        SfxEvent::BuildDone,
        SfxEvent::AgeUp,
        SfxEvent::Victory,
        SfxEvent::Defeat,
        SfxEvent::Error,
        SfxEvent::Deposit,
        SfxEvent::Alert,
        SfxEvent::Attack,
        SfxEvent::Heal,
        SfxEvent::Mine,
        SfxEvent::Crumble,
    ];

    pub fn idx(self) -> usize {
        self as usize
    }

    /// Minimum time between two plays of the same effect (seconds).
    pub fn min_gap(self) -> f32 {
        match self {
            SfxEvent::Chop | SfxEvent::Mine => 0.13,
            SfxEvent::Crumble => 0.25,
            SfxEvent::Build => 0.18,
            SfxEvent::Melee => 0.09,
            SfxEvent::Arrow => 0.09,
            SfxEvent::Click => 0.05,
            SfxEvent::Alert => 1.0,
            SfxEvent::Attack => 2.5,
            _ => 0.02,
        }
    }

    pub fn volume(self) -> f32 {
        match self {
            SfxEvent::Chop => 0.45,
            SfxEvent::Build => 0.4,
            SfxEvent::Melee => 0.55,
            SfxEvent::Arrow => 0.4,
            SfxEvent::Click => 0.5,
            SfxEvent::Select => 0.55,
            SfxEvent::Command => 0.55,
            SfxEvent::Train => 0.5,
            SfxEvent::BuildDone => 0.6,
            SfxEvent::AgeUp => 0.65,
            SfxEvent::Victory => 0.7,
            SfxEvent::Defeat => 0.65,
            SfxEvent::Error => 0.45,
            SfxEvent::Deposit => 0.4,
            SfxEvent::Alert => 0.55,
            SfxEvent::Attack => 0.42,
            SfxEvent::Heal => 0.3,
            SfxEvent::Mine => 0.35,
            SfxEvent::Crumble => 0.6,
        }
    }

    /// Playback pitches to rotate through, so that sounds heard over and over
    /// do not repeat exactly.
    fn pitches(self) -> &'static [f32] {
        match self {
            SfxEvent::Chop | SfxEvent::Mine | SfxEvent::Build | SfxEvent::Melee | SfxEvent::Arrow => {
                &[1.0, 0.91, 1.08, 0.96]
            }
            _ => &[1.0],
        }
    }
}

// ---------------------------------------------------------------------------
// Playback
// ---------------------------------------------------------------------------

pub struct Sfx {
    /// The pitch variants of each effect.
    sounds: Vec<Vec<Sound>>,
    turn: usize,
    last: [f64; SFX_COUNT],
    pub muted: bool,
}

impl Sfx {
    /// Loads every effect. Synthesised WAV data is decoded by macroquad at
    /// startup, so no files are needed.
    pub async fn new() -> Self {
        let mut sounds = Vec::with_capacity(SFX_COUNT);
        for ev in SfxEvent::ALL {
            let samples = samples_for(ev);
            let mut variants = Vec::new();
            for pitch in ev.pitches() {
                if let Ok(s) = load_sound_from_bytes(&wav_bytes(&repitch(&samples, *pitch))).await {
                    variants.push(s);
                }
            }
            sounds.push(variants);
        }
        Self {
            sounds,
            turn: 0,
            last: [f64::NEG_INFINITY; SFX_COUNT],
            muted: false,
        }
    }

    pub fn play(&mut self, ev: SfxEvent) {
        if self.muted {
            return;
        }
        let now = get_time();
        let i = ev.idx();
        if now - self.last[i] < ev.min_gap() as f64 {
            return;
        }
        self.last[i] = now;
        self.turn += 1;
        let variants = &self.sounds[i];
        if let Some(sound) = variants.get(self.turn % variants.len().max(1)) {
            play_sound(
                sound,
                PlaySoundParams {
                    looped: false,
                    volume: ev.volume(),
                },
            );
        }
    }

    pub fn toggle_mute(&mut self) -> bool {
        self.muted = !self.muted;
        self.muted
    }
}

// ---------------------------------------------------------------------------
// Synthesis
// ---------------------------------------------------------------------------

const RATE: u32 = 44_100;
const TAU: f32 = std::f32::consts::TAU;

#[derive(Clone, Copy)]
enum Wave {
    Sine,
    Triangle,
    /// Horn-like: harmonics that fade with height, brightest at the attack.
    Brass,
    /// Noise, low-passed at the note's pitch.
    Noise,
}

fn empty(seconds: f32) -> Vec<f32> {
    vec![0.0; (seconds * RATE as f32) as usize + 1]
}

/// Mixes one note into the buffer. `f0..f1` is a linear pitch sweep.
fn tone(buf: &mut [f32], start: f32, dur: f32, f0: f32, f1: f32, amp: f32, wave: Wave) {
    let i0 = (start * RATE as f32) as usize;
    let n = ((dur * RATE as f32) as usize).max(1);
    let mut phase = 0.0f32;
    let mut noise = 0x1234_5678u32;
    let (mut low1, mut low2) = (0.0f32, 0.0f32);
    for k in 0..n {
        let at = i0 + k;
        if at >= buf.len() {
            break;
        }
        let t = k as f32 / n as f32;
        let freq = f0 + (f1 - f0) * t;
        phase = (phase + freq / RATE as f32).fract();
        let s = match wave {
            Wave::Sine => (phase * TAU).sin(),
            Wave::Triangle => 1.0 - 4.0 * (phase - 0.5).abs(),
            Wave::Brass => brass(phase, t),
            Wave::Noise => {
                noise ^= noise << 13;
                noise ^= noise >> 17;
                noise ^= noise << 5;
                let white = (noise as f32 / u32::MAX as f32) * 2.0 - 1.0;
                let a = 1.0 - (-TAU * freq / RATE as f32).exp();
                low1 += a * (white - low1);
                low2 += a * (low1 - low2);
                // Make up for the loudness the filter takes away.
                low2 / a.sqrt()
            }
        };
        let attack = (t / 0.03).min(1.0);
        let env = attack * (-4.5 * t).exp();
        buf[at] += s * amp * env;
    }
}

/// One cycle of a horn at `phase`; `t` is how far into the note it is.
pub(crate) fn brass(phase: f32, t: f32) -> f32 {
    let bright = 0.75 - 0.3 * t;
    let mut level = 0.5;
    let mut sum = 0.0;
    for h in 1..=8 {
        sum += level * (phase * h as f32 * TAU).sin();
        level *= bright;
    }
    sum
}

/// Struck object: partials (pitch, loudness, ring time) that die away
/// separately, which is what makes wood sound like wood and steel like steel.
fn strike(buf: &mut [f32], start: f32, partials: &[(f32, f32, f32)]) {
    for (f, amp, ring) in partials {
        tone(buf, start, *ring, *f, *f * 0.985, *amp, Wave::Sine);
    }
}

/// Echoes of a room, mixed in at `wet`. With `wrap` the tail runs over into
/// the start, for loops.
pub(crate) fn room(buf: &mut [f32], wet: f32, wrap: bool) {
    let n = buf.len();
    let mut tail = vec![0.0f32; n];
    for (delay, keep) in [(1323usize, 0.62f32), (1621, 0.58), (1949, 0.54), (2287, 0.50)] {
        let mut line = vec![0.0f32; delay];
        let mut soft = 0.0f32;
        // A loop goes round twice so its start already carries the tail.
        for pass in (wrap as usize ^ 1)..2 {
            for k in 0..n {
                let slot = &mut line[(pass * n + k) % delay];
                let out = *slot;
                // Walls swallow the high notes first.
                soft += 0.45 * (out - soft);
                *slot = buf[k] + soft * keep;
                if pass == 1 {
                    tail[k] += out * 0.25;
                }
            }
        }
    }
    for (b, t) in buf.iter_mut().zip(tail) {
        *b += t * wet;
    }
}

/// Plays samples faster (above 1) or slower.
fn repitch(samples: &[f32], pitch: f32) -> Vec<f32> {
    (0..(samples.len() as f32 / pitch) as usize)
        .map(|k| {
            let at = k as f32 * pitch;
            let i = at as usize;
            let a = samples[i.min(samples.len() - 1)];
            let b = samples[(i + 1).min(samples.len() - 1)];
            a + (b - a) * at.fract()
        })
        .collect()
}

fn finish(mut buf: Vec<f32>) -> Vec<f32> {
    let peak = buf.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    if peak > 0.82 {
        let k = 0.82 / peak;
        for s in &mut buf {
            *s *= k;
        }
    }
    // Short fade to avoid clicks at the ends.
    let n = buf.len();
    let fade = (RATE as f32 * 0.01) as usize;
    for k in 0..fade.min(n) {
        let f = k as f32 / fade as f32;
        buf[k] *= f;
        buf[n - 1 - k] *= f;
    }
    buf
}

fn samples_for(ev: SfxEvent) -> Vec<f32> {
    use Wave::*;
    // Seconds of buffer (with space for the echo) and how much echo.
    let (len, wet) = match ev {
        SfxEvent::Click => (0.08, 0.0),
        SfxEvent::Select => (0.2, 0.1),
        SfxEvent::Command => (0.22, 0.15),
        SfxEvent::Error => (0.26, 0.1),
        SfxEvent::Chop | SfxEvent::Build | SfxEvent::Mine => (0.35, 0.3),
        SfxEvent::Arrow | SfxEvent::Deposit => (0.4, 0.2),
        SfxEvent::Melee => (0.55, 0.35),
        SfxEvent::Train | SfxEvent::Attack => (0.8, 0.4),
        SfxEvent::BuildDone | SfxEvent::Heal => (1.0, 0.4),
        SfxEvent::Alert => (1.3, 0.5),
        SfxEvent::Crumble => (1.5, 0.45),
        SfxEvent::AgeUp => (2.0, 0.5),
        SfxEvent::Victory | SfxEvent::Defeat => (2.4, 0.5),
    };
    let mut buf = empty(len);
    let b = &mut buf[..];
    match ev {
        SfxEvent::Click => strike(b, 0.0, &[(1150.0, 0.2, 0.03), (2300.0, 0.08, 0.015)]),
        SfxEvent::Select => {
            // Two taps on a wood block.
            strike(b, 0.0, &[(620.0, 0.25, 0.07), (1690.0, 0.08, 0.03)]);
            strike(b, 0.05, &[(830.0, 0.22, 0.09), (2260.0, 0.07, 0.03)]);
        }
        SfxEvent::Command => {
            // A low drum tap with a wooden edge.
            tone(b, 0.0, 0.12, 260.0, 170.0, 0.35, Sine);
            strike(b, 0.0, &[(740.0, 0.14, 0.05)]);
            tone(b, 0.0, 0.03, 3000.0, 1500.0, 0.08, Noise);
        }
        SfxEvent::Chop => {
            // Axe: the bite, then the hollow knock of the trunk.
            tone(b, 0.0, 0.03, 5000.0, 1800.0, 0.3, Noise);
            strike(b, 0.002, &[(210.0, 0.4, 0.11), (480.0, 0.24, 0.07), (910.0, 0.12, 0.04)]);
            // Chips landing.
            tone(b, 0.07, 0.05, 3500.0, 2500.0, 0.05, Noise);
        }
        SfxEvent::Mine => {
            // Pick on rock: a dull crack with a short steel ping.
            tone(b, 0.0, 0.035, 4500.0, 1200.0, 0.35, Noise);
            strike(b, 0.0, &[(1870.0, 0.13, 0.16), (2930.0, 0.09, 0.11), (4710.0, 0.05, 0.07)]);
            tone(b, 0.0, 0.07, 190.0, 110.0, 0.25, Sine);
            tone(b, 0.06, 0.09, 1800.0, 700.0, 0.07, Noise);
        }
        SfxEvent::Build => {
            // Hammer on a nail in a plank.
            tone(b, 0.0, 0.02, 6000.0, 3000.0, 0.2, Noise);
            strike(b, 0.0, &[(330.0, 0.3, 0.08), (870.0, 0.18, 0.05), (2450.0, 0.08, 0.06)]);
        }
        SfxEvent::Melee => {
            tone(b, 0.0, 0.03, 8000.0, 3000.0, 0.28, Noise);
            // Two blades: close, clashing partials that ring on.
            strike(b, 0.0, &[
                (1130.0, 0.10, 0.18),
                (1187.0, 0.09, 0.16),
                (2310.0, 0.09, 0.28),
                (2394.0, 0.08, 0.25),
                (3870.0, 0.06, 0.20),
                (5420.0, 0.04, 0.12),
            ]);
            tone(b, 0.0, 0.09, 170.0, 80.0, 0.25, Sine);
            // The blades scrape apart.
            tone(b, 0.05, 0.12, 5000.0, 7000.0, 0.05, Noise);
        }
        SfxEvent::Arrow => {
            // String slap, then the shaft hissing away.
            tone(b, 0.0, 0.10, 190.0, 140.0, 0.28, Triangle);
            tone(b, 0.0, 0.05, 385.0, 290.0, 0.12, Triangle);
            tone(b, 0.01, 0.24, 4200.0, 900.0, 0.16, Noise);
        }
        SfxEvent::Train => {
            // A short bugle call.
            for (k, f) in [392.0f32, 523.25, 659.25].iter().enumerate() {
                let dur = if k == 2 { 0.3 } else { 0.12 };
                tone(b, k as f32 * 0.09, dur, *f, *f, 0.24, Brass);
            }
        }
        SfxEvent::BuildDone => {
            // Two last hammer blows and a bell.
            for at in [0.0f32, 0.12] {
                strike(b, at, &[(330.0, 0.25, 0.08), (870.0, 0.14, 0.05)]);
            }
            strike(b, 0.24, &[(523.25, 0.2, 0.6), (1046.5, 0.14, 0.5), (1412.0, 0.07, 0.3), (2093.0, 0.05, 0.2)]);
        }
        SfxEvent::AgeUp => {
            // Fanfare over drums, ending on an open chord.
            for (k, f) in [392.0f32, 523.25, 659.25, 783.99].iter().enumerate() {
                tone(b, k as f32 * 0.13, 0.22, *f, *f, 0.2, Brass);
            }
            for f in [261.63f32, 392.0, 523.25, 659.25, 1046.5] {
                tone(b, 0.54, 1.1, f, f, 0.11, Brass);
            }
            for at in [0.0f32, 0.26, 0.54] {
                tone(b, at, 0.3, 110.0, 55.0, 0.3, Sine);
            }
        }
        SfxEvent::Victory => {
            for (at, f, dur) in [
                (0.0f32, 523.25f32, 0.18f32),
                (0.16, 523.25, 0.14),
                (0.28, 523.25, 0.14),
                (0.42, 659.25, 0.3),
                (0.68, 587.33, 0.2),
                (0.86, 783.99, 1.2),
            ] {
                tone(b, at, dur, f, f, 0.22, Brass);
                tone(b, at, dur, f * 0.5, f * 0.5, 0.12, Brass);
            }
            for f in [523.25f32, 659.25, 1046.5] {
                tone(b, 0.86, 1.2, f, f, 0.1, Brass);
            }
            for at in [0.0f32, 0.42, 0.86] {
                tone(b, at, 0.4, 105.0, 50.0, 0.3, Sine);
            }
        }
        SfxEvent::Defeat => {
            // Low horns stepping down to a slow drum.
            for (k, f) in [196.0f32, 174.61, 155.56, 130.81].iter().enumerate() {
                let at = k as f32 * 0.32;
                let dur = if k == 3 { 1.2 } else { 0.42 };
                tone(b, at, dur, *f, *f * 0.99, 0.24, Brass);
                tone(b, at, dur, *f * 1.189, *f * 1.18, 0.1, Brass);
                tone(b, at, 0.35, 85.0, 45.0, 0.25, Sine);
            }
        }
        SfxEvent::Error => {
            // A dull double knock.
            for at in [0.0f32, 0.08] {
                strike(b, at, &[(155.0, 0.32, 0.09), (233.0, 0.16, 0.06)]);
            }
        }
        SfxEvent::Deposit => {
            // Goods dropped on the pile, with a clink.
            tone(b, 0.0, 0.08, 900.0, 300.0, 0.2, Noise);
            tone(b, 0.0, 0.08, 180.0, 110.0, 0.2, Sine);
            strike(b, 0.05, &[(2090.0, 0.09, 0.14), (3410.0, 0.05, 0.1)]);
            strike(b, 0.1, &[(2480.0, 0.07, 0.14), (3980.0, 0.04, 0.1)]);
        }
        SfxEvent::Alert => {
            // The two-note warning horn.
            for (at, f) in [(0.0f32, 311.13f32), (0.36, 233.08)] {
                tone(b, at, 0.5, f * 0.97, f, 0.28, Brass);
                tone(b, at, 0.5, f * 0.5, f * 0.5, 0.18, Brass);
            }
        }
        SfxEvent::Attack => {
            // An urgent rising horn over a drum hit.
            tone(b, 0.0, 0.14, 293.66, 293.66, 0.22, Brass);
            tone(b, 0.13, 0.32, 415.3, 440.0, 0.24, Brass);
            tone(b, 0.0, 0.2, 120.0, 60.0, 0.3, Sine);
        }
        SfxEvent::Heal => {
            for (k, f) in [659.25f32, 987.77, 1318.51].iter().enumerate() {
                strike(b, k as f32 * 0.08, &[(*f, 0.15, 0.6), (*f * 2.01, 0.05, 0.35), (*f * 3.02, 0.02, 0.2)]);
            }
        }
        SfxEvent::Crumble => {
            // A boom, falling masonry and settling dust.
            tone(b, 0.0, 0.5, 95.0, 35.0, 0.45, Sine);
            tone(b, 0.0, 1.0, 1400.0, 150.0, 0.35, Noise);
            for (at, f) in [(0.06f32, 240.0f32), (0.15, 170.0), (0.23, 310.0), (0.36, 200.0), (0.52, 260.0), (0.7, 180.0)] {
                strike(b, at, &[(f, 0.2 - at * 0.2, 0.1), (f * 2.3, 0.1 - at * 0.1, 0.06)]);
                tone(b, at, 0.06, 2500.0, 800.0, 0.14 - at * 0.14, Noise);
            }
        }
    }
    room(b, wet, false);
    finish(buf)
}

// ---------------------------------------------------------------------------
// WAV encoding
// ---------------------------------------------------------------------------

pub(crate) fn wav_bytes(samples: &[f32]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes()); // byte rate
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        let v = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_effect_produces_audible_audio() {
        for ev in SfxEvent::ALL {
            let s = samples_for(ev);
            assert!(s.len() > 1000, "{ev:?} too short");
            let peak = s.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.05, "{ev:?} is silent");
            assert!(peak <= 0.83, "{ev:?} clips (peak {peak})");
            assert!(s.iter().all(|v| v.is_finite()), "{ev:?} has NaN");
        }
    }

    #[test]
    fn a_looped_room_carries_its_tail_over_the_seam() {
        let mut one_shot = vec![0.0; 8000];
        one_shot[7000] = 1.0;
        let mut looped = one_shot.clone();
        room(&mut one_shot, 1.0, false);
        room(&mut looped, 1.0, true);
        assert!(one_shot[..1000].iter().all(|s| *s == 0.0));
        assert!(looped[..1000].iter().any(|s| s.abs() > 0.1));
    }

    #[test]
    fn wav_header_is_well_formed() {
        let bytes = wav_bytes(&samples_for(SfxEvent::Click));
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        assert_eq!(&bytes[12..16], b"fmt ");
        assert_eq!(&bytes[36..40], b"data");
        let riff_len = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
        assert_eq!(riff_len + 8, bytes.len());
        let data_len = u32::from_le_bytes(bytes[40..44].try_into().unwrap()) as usize;
        assert_eq!(data_len + 44, bytes.len());
    }

    #[test]
    fn event_indices_match_all() {
        for (i, ev) in SfxEvent::ALL.iter().enumerate() {
            assert_eq!(i, ev.idx());
        }
        assert_eq!(SfxEvent::ALL.len(), SFX_COUNT);
    }
}
