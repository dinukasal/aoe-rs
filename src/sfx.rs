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
}

pub const SFX_COUNT: usize = 17;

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
    ];

    pub fn idx(self) -> usize {
        self as usize
    }

    /// Minimum time between two plays of the same effect (seconds).
    pub fn min_gap(self) -> f32 {
        match self {
            SfxEvent::Chop => 0.13,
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
        }
    }
}

// ---------------------------------------------------------------------------
// Playback
// ---------------------------------------------------------------------------

pub struct Sfx {
    sounds: Vec<Option<Sound>>,
    last: [f64; SFX_COUNT],
    pub muted: bool,
}

impl Sfx {
    /// Loads every effect. Synthesised WAV data is decoded by macroquad at
    /// startup, so no files are needed.
    pub async fn new() -> Self {
        let mut sounds = Vec::with_capacity(SFX_COUNT);
        for ev in SfxEvent::ALL {
            let wav = wav_bytes(&samples_for(ev));
            match load_sound_from_bytes(&wav).await {
                Ok(s) => sounds.push(Some(s)),
                Err(_) => sounds.push(None),
            }
        }
        Self {
            sounds,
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
        if let Some(Some(sound)) = self.sounds.get(i) {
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
    Square,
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
            Wave::Square => {
                if phase < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            Wave::Noise => {
                noise ^= noise << 13;
                noise ^= noise >> 17;
                noise ^= noise << 5;
                (noise as f32 / u32::MAX as f32) * 2.0 - 1.0
            }
        };
        let attack = (t / 0.03).min(1.0);
        let env = attack * (-4.5 * t).exp();
        buf[at] += s * amp * env;
    }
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
    match ev {
        SfxEvent::Click => {
            let mut b = empty(0.08);
            tone(&mut b, 0.0, 0.05, 900.0, 700.0, 0.25, Wave::Sine);
            finish(b)
        }
        SfxEvent::Select => {
            let mut b = empty(0.14);
            tone(&mut b, 0.0, 0.05, 620.0, 620.0, 0.25, Wave::Sine);
            tone(&mut b, 0.05, 0.07, 880.0, 880.0, 0.22, Wave::Sine);
            finish(b)
        }
        SfxEvent::Command => {
            let mut b = empty(0.14);
            tone(&mut b, 0.0, 0.09, 420.0, 620.0, 0.28, Wave::Triangle);
            finish(b)
        }
        SfxEvent::Chop => {
            let mut b = empty(0.15);
            tone(&mut b, 0.0, 0.06, 0.0, 0.0, 0.4, Wave::Noise);
            tone(&mut b, 0.0, 0.09, 160.0, 90.0, 0.35, Wave::Sine);
            finish(b)
        }
        SfxEvent::Build => {
            let mut b = empty(0.1);
            tone(&mut b, 0.0, 0.04, 0.0, 0.0, 0.32, Wave::Noise);
            tone(&mut b, 0.0, 0.06, 340.0, 200.0, 0.25, Wave::Square);
            finish(b)
        }
        SfxEvent::Melee => {
            let mut b = empty(0.24);
            // Impact transient.
            tone(&mut b, 0.0, 0.045, 0.0, 0.0, 0.40, Wave::Noise);
            // Metallic ring: inharmonic partials, each a touch later.
            for (k, f) in [2350.0f32, 3170.0, 4420.0].iter().enumerate() {
                let s = k as f32 * 0.004;
                tone(&mut b, s, 0.16 - s, *f, *f * 0.82, 0.075, Wave::Sine);
            }
            // Blade "schwing".
            tone(&mut b, 0.01, 0.12, 1800.0, 900.0, 0.06, Wave::Triangle);
            // Body thud.
            tone(&mut b, 0.0, 0.11, 160.0, 75.0, 0.30, Wave::Sine);
            finish(b)
        }
        SfxEvent::Arrow => {
            let mut b = empty(0.2);
            // Bowstring twang.
            tone(&mut b, 0.0, 0.07, 240.0, 150.0, 0.18, Wave::Triangle);
            // Release whoosh.
            tone(&mut b, 0.0, 0.14, 0.0, 0.0, 0.20, Wave::Noise);
            // Fletching hiss trailing off.
            tone(&mut b, 0.02, 0.16, 1100.0, 260.0, 0.055, Wave::Sine);
            finish(b)
        }
        SfxEvent::Train => {
            let mut b = empty(0.3);
            for (k, f) in [523.25f32, 659.25, 783.99].iter().enumerate() {
                tone(&mut b, k as f32 * 0.06, 0.11, *f, *f, 0.24, Wave::Triangle);
            }
            finish(b)
        }
        SfxEvent::BuildDone => {
            let mut b = empty(0.45);
            for f in [523.25f32, 659.25, 783.99] {
                tone(&mut b, 0.0, 0.4, f, f, 0.18, Wave::Sine);
            }
            tone(&mut b, 0.08, 0.18, 1046.5, 1046.5, 0.16, Wave::Triangle);
            finish(b)
        }
        SfxEvent::AgeUp => {
            let mut b = empty(1.0);
            for (k, f) in [392.0f32, 523.25, 659.25, 783.99].iter().enumerate() {
                tone(&mut b, k as f32 * 0.11, 0.2, *f, *f, 0.24, Wave::Triangle);
            }
            for f in [523.25f32, 659.25, 783.99, 1046.5] {
                tone(&mut b, 0.45, 0.5, f, f, 0.1, Wave::Sine);
            }
            finish(b)
        }
        SfxEvent::Victory => {
            let mut b = empty(1.4);
            for (k, f) in [523.25f32, 659.25, 783.99, 1046.5].iter().enumerate() {
                tone(&mut b, k as f32 * 0.14, 0.2, *f, *f, 0.28, Wave::Triangle);
            }
            for f in [523.25f32, 659.25, 783.99, 1046.5] {
                tone(&mut b, 0.56, 0.8, f, f, 0.11, Wave::Sine);
            }
            finish(b)
        }
        SfxEvent::Defeat => {
            let mut b = empty(1.2);
            for (k, f) in [392.0f32, 349.23, 311.13, 261.63].iter().enumerate() {
                tone(&mut b, k as f32 * 0.18, 0.28, *f, *f, 0.28, Wave::Triangle);
            }
            tone(&mut b, 0.0, 1.1, 130.81, 130.81, 0.14, Wave::Sine);
            finish(b)
        }
        SfxEvent::Error => {
            let mut b = empty(0.22);
            tone(&mut b, 0.0, 0.18, 170.0, 110.0, 0.22, Wave::Square);
            finish(b)
        }
        SfxEvent::Deposit => {
            let mut b = empty(0.18);
            tone(&mut b, 0.0, 0.06, 1046.5, 1046.5, 0.18, Wave::Sine);
            tone(&mut b, 0.06, 0.09, 1318.5, 1318.5, 0.16, Wave::Sine);
            finish(b)
        }
        SfxEvent::Alert => {
            let mut b = empty(0.9);
            // The classic two-note warning horn.
            for (start, f) in [(0.0f32, 311.13f32), (0.32, 233.08)] {
                tone(&mut b, start, 0.30, f * 0.94, f, 0.20, Wave::Square);
                tone(&mut b, start, 0.30, f, f * 0.98, 0.10, Wave::Triangle);
                tone(&mut b, start, 0.30, f * 0.5, f * 0.5, 0.12, Wave::Sine);
            }
            finish(b)
        }
        SfxEvent::Attack => {
            let mut b = empty(0.4);
            // A short, urgent horn stab for "your units are under attack".
            tone(&mut b, 0.0, 0.28, 220.0, 330.0, 0.18, Wave::Square);
            tone(&mut b, 0.0, 0.28, 440.0, 660.0, 0.07, Wave::Triangle);
            tone(&mut b, 0.0, 0.1, 0.0, 0.0, 0.18, Wave::Noise);
            finish(b)
        }
        SfxEvent::Heal => {
            let mut b = empty(0.5);
            // A soft, rising bell chime.
            for (k, f) in [659.25f32, 987.77, 1318.51].iter().enumerate() {
                tone(&mut b, k as f32 * 0.05, 0.4, *f, *f * 1.01, 0.14, Wave::Sine);
            }
            tone(&mut b, 0.0, 0.25, 329.63, 659.25, 0.10, Wave::Sine);
            finish(b)
        }
    }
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
