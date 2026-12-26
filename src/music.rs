//! Procedurally synthesised background music. No audio assets are shipped.
//!
//! Two looping tracks are composed at startup: a calm menu theme and a
//! marching battle theme, both in D minor for an ancient/medieval feel.

use macroquad::audio::{PlaySoundParams, Sound, load_sound_from_bytes, play_sound, stop_sound};

use crate::sfx::{brass, room, wav_bytes};

const RATE: u32 = 44_100;
const TAU: f32 = std::f32::consts::TAU;

/// Which looping track is wanted.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Track {
    Menu,
    Battle,
}

pub struct Music {
    menu: Option<Sound>,
    battle: Option<Sound>,
    current: Option<Track>,
    muted: bool,
}

impl Music {
    pub async fn new() -> Self {
        let menu = load_sound_from_bytes(&wav_bytes(&menu_track())).await.ok();
        let battle = load_sound_from_bytes(&wav_bytes(&battle_track()))
            .await
            .ok();
        Self {
            menu,
            battle,
            current: None,
            muted: false,
        }
    }

    /// Switches to `track` (no-op if it is already playing).
    pub fn play(&mut self, track: Track) {
        if self.current == Some(track) {
            return;
        }
        self.stop();
        self.current = Some(track);
        if !self.muted {
            self.start(track);
        }
    }

    pub fn set_muted(&mut self, muted: bool) {
        if muted == self.muted {
            return;
        }
        self.muted = muted;
        if muted {
            self.stop();
        } else if let Some(track) = self.current {
            self.start(track);
        }
    }

    pub fn is_muted(&self) -> bool {
        self.muted
    }

    fn sound(&self, track: Track) -> &Option<Sound> {
        match track {
            Track::Menu => &self.menu,
            Track::Battle => &self.battle,
        }
    }

    fn start(&self, track: Track) {
        if let Some(s) = self.sound(track) {
            play_sound(
                s,
                PlaySoundParams {
                    looped: true,
                    volume: match track {
                        Track::Menu => 0.20,
                        Track::Battle => 0.17,
                    },
                },
            );
        }
    }

    fn stop(&self) {
        if let Some(track) = self.current {
            if let Some(s) = self.sound(track) {
                stop_sound(s);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Synthesis
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum Voice {
    /// Short, bright plucked string (lute-like).
    Pluck,
    /// Soft sustained chord tone.
    Pad,
    /// Low sustained drone.
    Bass,
    /// Frame drum: pitched thump plus noise.
    Drum,
    /// Brass-like war horn.
    Horn,
}

fn midi(note: i32) -> f32 {
    440.0 * 2f32.powf((note as f32 - 69.0) / 12.0)
}

/// Mixes one note into the buffer. `t` runs 0..1 across the note.
fn add_note(buf: &mut [f32], start: f32, dur: f32, freq: f32, amp: f32, voice: Voice) {
    let i0 = (start * RATE as f32) as usize;
    let n = ((dur * RATE as f32) as usize).max(1);
    let mut phase = 0.0f32;
    let mut noise = 0x9E37_79B9u32;
    for k in 0..n {
        let at = i0 + k;
        if at >= buf.len() {
            break;
        }
        let t = k as f32 / n as f32;
        phase = (phase + freq / RATE as f32).fract();
        let sine = (phase * TAU).sin();
        let (wave, env) = match voice {
            Voice::Pluck => {
                // Like a real string, the high partials die first.
                let mut w = 0.0;
                for h in 1..=6 {
                    let h = h as f32;
                    w += (phase * h * TAU).sin() / h * (-(h - 1.0) * 2.5 * t).exp();
                }
                (w * 0.7, (t * 60.0).min(1.0) * (-3.0 * t).exp() * (1.0 - t))
            }
            Voice::Pad => (sine, (t * 8.0).min(1.0) * (1.0 - t).min(1.0).powf(0.6)),
            Voice::Bass => (sine + 0.3 * (phase * 2.0 * TAU).sin(), (t * 40.0).min(1.0) * (-1.4 * t).exp()),
            Voice::Horn => {
                (brass(phase, t), (t * 12.0).min(1.0) * (1.0 - t).min(1.0))
            }
            Voice::Drum => {
                noise ^= noise << 13;
                noise ^= noise >> 17;
                noise ^= noise << 5;
                let nz = (noise as f32 / u32::MAX as f32) * 2.0 - 1.0;
                (sine * 0.75 + nz * 0.35, (-8.0 * t).exp())
            }
        };
        buf[at] += wave * env * amp;
    }
}

/// Normalises the track and applies a very short fade at both ends so the
/// loop seam does not click.
fn finish(mut buf: Vec<f32>) -> Vec<f32> {
    room(&mut buf, 0.45, true);
    let peak = buf.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    if peak > 0.6 {
        let k = 0.6 / peak;
        for s in &mut buf {
            *s *= k;
        }
    }
    let fade = (RATE as f32 * 0.02) as usize;
    let n = buf.len();
    for k in 0..fade.min(n) {
        let f = k as f32 / fade as f32;
        buf[k] *= f;
        buf[n - 1 - k] *= f;
    }
    buf
}

fn track_len(bars: usize, beat: f32) -> Vec<f32> {
    let seconds = bars as f32 * 4.0 * beat;
    vec![0.0; (seconds * RATE as f32) as usize]
}

/// A calm, lute-and-drone campfire theme in D minor.
fn menu_track() -> Vec<f32> {
    const BPM: f32 = 72.0;
    let beat = 60.0 / BPM;
    let bars = 8;
    let mut buf = track_len(bars, beat);

    // Dm - Bb - F - C, repeated.
    let roots = [50, 46, 41, 48];
    let chords: [[i32; 3]; 4] = [[62, 65, 69], [58, 62, 65], [53, 57, 60], [55, 60, 64]];

    for bar in 0..bars {
        let t0 = bar as f32 * 4.0 * beat;
        let root = roots[bar % 4];
        let chord = chords[bar % 4];

        add_note(&mut buf, t0, beat * 1.8, midi(root), 0.16, Voice::Bass);
        add_note(&mut buf, t0 + beat * 2.0, beat * 1.8, midi(root + 7), 0.11, Voice::Bass);

        for (k, note) in chord.iter().enumerate() {
            let amp = 0.045 - k as f32 * 0.006;
            add_note(&mut buf, t0, beat * 3.8, midi(*note), amp, Voice::Pad);
        }

        let arp = [chord[0] + 12, chord[1] + 12, chord[2] + 12, chord[1] + 12];
        for (k, note) in arp.iter().enumerate() {
            add_note(
                &mut buf,
                t0 + (k as f32 + 0.5) * beat,
                beat * 0.9,
                midi(*note),
                0.06,
                Voice::Pluck,
            );
        }
    }

    // Folk melody, one phrase per two bars.
    let melody = [
        (0.0f32, 74, 2.0f32),
        (2.0, 77, 1.0),
        (3.0, 76, 1.0),
        (4.0, 74, 2.0),
        (6.0, 72, 1.5),
        (7.5, 70, 0.5),
        (8.0, 70, 1.5),
        (9.5, 72, 0.5),
        (10.0, 74, 2.0),
        (12.0, 69, 3.5),
        (16.0, 74, 2.0),
        (18.0, 77, 1.0),
        (19.0, 79, 1.0),
        (20.0, 81, 2.0),
        (22.0, 79, 1.0),
        (23.0, 77, 1.0),
        (24.0, 77, 1.5),
        (25.5, 76, 0.5),
        (26.0, 74, 2.0),
        (28.0, 74, 3.5),
    ];
    for (start, note, dur) in melody {
        add_note(&mut buf, start * beat, dur * beat, midi(note), 0.09, Voice::Pluck);
    }

    finish(buf)
}

/// A marching battle theme: drums, driving bass and war horns.
fn battle_track() -> Vec<f32> {
    const BPM: f32 = 104.0;
    let beat = 60.0 / BPM;
    let bars = 8;
    let mut buf = track_len(bars, beat);

    for bar in 0..bars {
        let t0 = bar as f32 * 4.0 * beat;

        // Low drone.
        add_note(&mut buf, t0, 4.0 * beat, midi(38), 0.09, Voice::Bass);

        // Marching drum pattern.
        add_note(&mut buf, t0, 0.25 * beat, 95.0, 0.30, Voice::Drum);
        add_note(&mut buf, t0 + beat, 0.2 * beat, 190.0, 0.14, Voice::Drum);
        add_note(&mut buf, t0 + 2.0 * beat, 0.25 * beat, 95.0, 0.22, Voice::Drum);
        add_note(&mut buf, t0 + 3.0 * beat, 0.2 * beat, 190.0, 0.14, Voice::Drum);

        // Driving bass ostinato.
        let bass = [38, 38, 45, 38, 41, 38, 45, 50];
        for (k, note) in bass.iter().enumerate() {
            add_note(
                &mut buf,
                t0 + k as f32 * 0.5 * beat,
                0.45 * beat,
                midi(*note),
                0.10,
                Voice::Bass,
            );
        }

        // Plucked motif.
        let motif = [62, 65, 69, 65, 62, 65, 72, 69];
        for (k, note) in motif.iter().enumerate() {
            add_note(
                &mut buf,
                t0 + (k as f32 + 0.25) * 0.5 * beat,
                0.4 * beat,
                midi(*note),
                0.05,
                Voice::Pluck,
            );
        }

        // War horn call every four bars.
        if bar % 4 == 0 {
            add_note(&mut buf, t0, 2.0 * beat, midi(57), 0.09, Voice::Horn);
            add_note(&mut buf, t0 + 2.0 * beat, 2.0 * beat, midi(62), 0.09, Voice::Horn);
        }
    }

    finish(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(track: Track) {
        let s = match track {
            Track::Menu => menu_track(),
            Track::Battle => battle_track(),
        };
        assert!(s.len() > RATE as usize * 8, "{track:?} is too short");
        let peak = s.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak > 0.2, "{track:?} is too quiet");
        assert!(peak <= 0.61, "{track:?} clips");
        assert!(s.iter().all(|v| v.is_finite()), "{track:?} has NaN");
        assert!(s[0].abs() < 0.01, "{track:?} starts with a click");
        assert!(
            s[s.len() - 1].abs() < 0.01,
            "{track:?} ends with a click"
        );
    }

    #[test]
    fn both_tracks_are_audible_and_loop_safe() {
        check(Track::Menu);
        check(Track::Battle);
    }

    #[test]
    fn tracks_differ() {
        let menu = menu_track();
        let battle = battle_track();
        assert_ne!(menu.len(), battle.len());
    }
}
