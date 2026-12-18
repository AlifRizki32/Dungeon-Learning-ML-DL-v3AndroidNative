//! Mesin DSP chiptune prosedural 100% Rust murni (`std`-only).
//!
//! Tanpa berkas `.wav`/`.mp3` statis dan tanpa alokasi heap di jalur audio
//! waktu-nyata (`render_stereo_frame` & `poll_commands`).
//!
//! Paritas perilaku dengan v2:
//! - 4 kanal BGM (`instruments.ts` + `musicSequencer.ts`): Lead (ADSR + vibrato),
//!   Harmony, Bass, dan Perkusi (Kick, Snare noise+body, Hi-Hat noise, Tom).
//! - 11 SFX (`useSound.ts`): urutan nada, durasi, jeda, bentuk gelombang,
//!   cutoff low-pass, attack 5 ms bebas klik, dan skala `sfx_volume / 0.75`.
//! - Osilator ramah-pita (PolyBLEP Square 50% / Pulse 25% / Sawtooth, Triangle,
//!   Sine) + generator derau 15-bit LFSR klasik NES + filter low-pass 1-pole.

use std::f32::consts::TAU;
use std::sync::{
    atomic::{AtomicU16, Ordering},
    mpsc::{Receiver, TryRecvError},
    Arc,
};

use super::tracks::{
    count_tied_steps, midi_to_hz, MusicTrack, PercussionHit, TrackData, Waveform,
    BASS_LOWPASS_CUTOFF_HZ, NOTE_REST, NOTE_TIE, TRACK_COUNT, TRACK_STEPS,
};

/// Default sample rate aman jika tidak disetel dari backend audio.
pub const DEFAULT_SAMPLE_RATE: u32 = 44_100;

/// Volume bawaan musik & SFX (cocok `musicManager.ts` & `dungeon-core/state.rs`).
pub const DEFAULT_MUSIC_VOLUME: f32 = 0.35;
pub const DEFAULT_SFX_VOLUME: f32 = 0.75;

/// Jumlah slot suara SFX polifonik serentak (tanpa alokasi heap).
/// 16 slot cukup untuk menampung efek multi-nada yang bertumpuk
/// (mis. `LevelUp` 6 nada + `Victory` 5 nada + `Click` bersamaan).
const SFX_VOICE_SLOTS: usize = 16;

/// Penguatan ringan agar level dengar nyaman di speaker ponsel Android
/// sembari mempertahankan ruang kepala lebar sebelum soft-clipper `tanh`.
const MASTER_MAKEUP_GAIN: f32 = 1.5;

/// Waktu attack SFX v2 (`useSound.ts`: 5 ms bebas klik).
const SFX_ATTACK_SEC: f32 = 0.005;

/// Nilai lantai kurva eksponensial agar decay meluruh halus ke nol.
const EXP_ENV_FLOOR: f32 = 0.0005;

// ============================================================================
// PERINTAH ANTREAN & DAFTAR 11 SFX v2
// ============================================================================

/// 11 efek suara prosedural v2 (port 1:1 `src/hooks/useSound.ts`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SfxKind {
    Click,
    Attack,
    PlayerHit,
    Defeat,
    Victory,
    LevelUp,
    BossAppear,
    Cast,
    SpellCast,
    Fizzle,
    BossSegmentBreak,
}

impl SfxKind {
    /// Seluruh 11 varian SFX untuk iterasi & pengujian otomatis.
    pub const ALL: [SfxKind; 11] = [
        SfxKind::Click,
        SfxKind::Attack,
        SfxKind::PlayerHit,
        SfxKind::Defeat,
        SfxKind::Victory,
        SfxKind::LevelUp,
        SfxKind::BossAppear,
        SfxKind::Cast,
        SfxKind::SpellCast,
        SfxKind::Fizzle,
        SfxKind::BossSegmentBreak,
    ];
}

/// Pesan kontrol bebas-kunci dari utas UI ke utas render audio via `mpsc`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AudioCommand {
    SetMusicEnabled(bool),
    SetMusicVolume(f32),
    SetSfxEnabled(bool),
    SetSfxVolume(f32),
    SetTrack(MusicTrack),
    PlaySfx(SfxKind),
    SetSuspended(bool),
}

/// Definisi statis satu nada pembentuk SFX (cocok argumen `playTone` di `useSound.ts`).
#[derive(Debug, Clone, Copy)]
struct SfxToneSpec {
    freq_hz: f32,
    duration_ms: u16,
    waveform: Waveform,
    delay_ms: u16,
    gain: f32,
    cutoff_hz: f32,
}

impl SfxToneSpec {
    const fn new(
        freq_hz: f32,
        duration_ms: u16,
        waveform: Waveform,
        delay_ms: u16,
        gain: f32,
        cutoff_hz: f32,
    ) -> Self {
        Self {
            freq_hz,
            duration_ms,
            waveform,
            delay_ms,
            gain,
            cutoff_hz,
        }
    }
}

const SFX_CLICK: &[SfxToneSpec] = &[SfxToneSpec::new(
    520.0,
    45,
    Waveform::Square,
    0,
    0.055,
    2400.0,
)];

const SFX_ATTACK: &[SfxToneSpec] = &[
    SfxToneSpec::new(220.0, 60, Waveform::Sawtooth, 0, 0.085, 2200.0),
    SfxToneSpec::new(440.0, 80, Waveform::Square, 50, 0.085, 2600.0),
    SfxToneSpec::new(660.0, 90, Waveform::Square, 110, 0.075, 2800.0),
];

const SFX_PLAYER_HIT: &[SfxToneSpec] = &[
    // Jeda awal 25 ms cocok v2 agar Fizzle + PlayerHit serentak tidak clip di t=0.
    SfxToneSpec::new(155.0, 115, Waveform::Sawtooth, 25, 0.085, 1600.0),
    SfxToneSpec::new(108.0, 165, Waveform::Sawtooth, 120, 0.085, 1400.0),
];

const SFX_DEFEAT: &[SfxToneSpec] = &[
    SfxToneSpec::new(330.0, 80, Waveform::Square, 0, 0.075, 2500.0),
    SfxToneSpec::new(440.0, 80, Waveform::Square, 80, 0.075, 2600.0),
    SfxToneSpec::new(554.0, 90, Waveform::Square, 160, 0.075, 2800.0),
    SfxToneSpec::new(660.0, 180, Waveform::Square, 250, 0.085, 3000.0),
];

const SFX_VICTORY: &[SfxToneSpec] = &[
    SfxToneSpec::new(523.25, 95, Waveform::Square, 0, 0.085, 3200.0),
    SfxToneSpec::new(659.25, 95, Waveform::Square, 85, 0.085, 3200.0),
    SfxToneSpec::new(783.99, 110, Waveform::Square, 170, 0.085, 3200.0),
    SfxToneSpec::new(1046.5, 150, Waveform::Triangle, 275, 0.085, 3200.0),
    SfxToneSpec::new(1318.5, 240, Waveform::Triangle, 395, 0.085, 3200.0),
];

const SFX_LEVEL_UP: &[SfxToneSpec] = &[
    SfxToneSpec::new(262.0, 95, Waveform::Square, 0, 0.085, 2900.0),
    SfxToneSpec::new(330.0, 95, Waveform::Square, 75, 0.085, 2900.0),
    SfxToneSpec::new(392.0, 95, Waveform::Square, 150, 0.085, 2900.0),
    SfxToneSpec::new(523.0, 95, Waveform::Square, 225, 0.085, 2900.0),
    SfxToneSpec::new(659.0, 95, Waveform::Square, 300, 0.085, 2900.0),
    SfxToneSpec::new(784.0, 95, Waveform::Square, 375, 0.085, 2900.0),
];

const SFX_BOSS_APPEAR: &[SfxToneSpec] = &[
    SfxToneSpec::new(130.0, 140, Waveform::Sawtooth, 0, 0.085, 1800.0),
    SfxToneSpec::new(123.0, 140, Waveform::Sawtooth, 140, 0.085, 1700.0),
    SfxToneSpec::new(110.0, 260, Waveform::Sawtooth, 280, 0.095, 1500.0),
];

const SFX_CAST: &[SfxToneSpec] = &[
    SfxToneSpec::new(392.0, 65, Waveform::Triangle, 0, 0.08, 2800.0),
    SfxToneSpec::new(523.0, 75, Waveform::Square, 55, 0.075, 2600.0),
    SfxToneSpec::new(784.0, 115, Waveform::Square, 115, 0.08, 3000.0),
];

const SFX_SPELL_CAST: &[SfxToneSpec] = &[
    SfxToneSpec::new(440.0, 70, Waveform::Triangle, 0, 0.08, 2800.0),
    SfxToneSpec::new(587.33, 80, Waveform::Triangle, 55, 0.08, 3000.0),
    SfxToneSpec::new(880.0, 110, Waveform::Square, 115, 0.075, 3000.0),
    SfxToneSpec::new(1174.66, 160, Waveform::Triangle, 190, 0.08, 3200.0),
];

const SFX_FIZZLE: &[SfxToneSpec] = &[
    SfxToneSpec::new(310.0, 80, Waveform::Sawtooth, 0, 0.08, 1900.0),
    SfxToneSpec::new(233.0, 95, Waveform::Sawtooth, 75, 0.08, 1600.0),
    SfxToneSpec::new(146.0, 150, Waveform::Sawtooth, 160, 0.085, 1300.0),
];

const SFX_BOSS_SEGMENT_BREAK: &[SfxToneSpec] = &[
    SfxToneSpec::new(196.0, 70, Waveform::Sawtooth, 0, 0.09, 2000.0),
    SfxToneSpec::new(440.0, 80, Waveform::Square, 65, 0.085, 2600.0),
    SfxToneSpec::new(587.0, 90, Waveform::Square, 135, 0.085, 2800.0),
    SfxToneSpec::new(880.0, 160, Waveform::Square, 210, 0.09, 3100.0),
];

fn sfx_tones(kind: SfxKind) -> &'static [SfxToneSpec] {
    match kind {
        SfxKind::Click => SFX_CLICK,
        SfxKind::Attack => SFX_ATTACK,
        SfxKind::PlayerHit => SFX_PLAYER_HIT,
        SfxKind::Defeat => SFX_DEFEAT,
        SfxKind::Victory => SFX_VICTORY,
        SfxKind::LevelUp => SFX_LEVEL_UP,
        SfxKind::BossAppear => SFX_BOSS_APPEAR,
        SfxKind::Cast => SFX_CAST,
        SfxKind::SpellCast => SFX_SPELL_CAST,
        SfxKind::Fizzle => SFX_FIZZLE,
        SfxKind::BossSegmentBreak => SFX_BOSS_SEGMENT_BREAK,
    }
}

// ============================================================================
// BLOK DSP DASAR: OSILATOR POLYBLEP, 15-BIT LFSR NOISE, FILTER 1-POLE
// ============================================================================

/// Koreksi PolyBLEP (Polynomial Band-Limited Step) untuk meredam aliasing
/// gelombang kotak & gigi gergaji tanpa tabel lookup atau FFT.
#[inline]
fn poly_blep(t: f32, dt: f32) -> f32 {
    if dt <= 0.0 {
        return 0.0;
    }
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

/// Evaluasi satu sampel osilator chiptune pada fase `phase ∈ [0.0, 1.0)`
/// dan kenaikan fase `dt = freq / sample_rate`.
#[inline]
pub(crate) fn sample_waveform(waveform: Waveform, phase: f32, dt: f32) -> f32 {
    match waveform {
        Waveform::Square => sample_pulse(phase, dt, 0.50),
        Waveform::Pulse25 => sample_pulse(phase, dt, 0.25),
        Waveform::Triangle => 4.0 * (phase - 0.5).abs() - 1.0,
        Waveform::Sawtooth => (2.0 * phase - 1.0) - poly_blep(phase, dt),
        Waveform::Sine => (phase * TAU).sin(),
    }
}

/// Gelombang pulsa band-friendly dengan duty cycle (`0.25` atau `0.50`) bebas DC.
#[inline]
fn sample_pulse(phase: f32, dt: f32, duty: f32) -> f32 {
    let raw = if phase < duty { 1.0 } else { -1.0 };
    let falling_phase = if phase >= duty {
        phase - duty
    } else {
        phase + (1.0 - duty)
    };
    let blep = poly_blep(phase, dt) - poly_blep(falling_phase, dt);
    let dc_offset = 2.0 * duty - 1.0;
    let centered = (raw + blep) - dc_offset;
    // Normalisasi ringan saat duty != 50% agar amplitudo puncak tetap dekat [-1, 1].
    if (duty - 0.5).abs() > 0.01 {
        centered * 0.75
    } else {
        centered
    }
}

/// Generator derau pseudo-acak 15-bit LFSR (polinomial APU NES: bit 0 XOR bit 1).
#[derive(Debug, Clone, Copy)]
struct LfsrNoise {
    state: u16,
    divider_counter: u8,
    last_sample: f32,
}

impl LfsrNoise {
    const fn new() -> Self {
        Self {
            state: 0x7FFF,
            divider_counter: 0,
            last_sample: 1.0,
        }
    }

    /// Maju satu sampel; `step_divider = 1` untuk hi-hat tajam, `2` untuk snare retro.
    #[inline]
    fn next_sample(&mut self, step_divider: u8) -> f32 {
        let div = step_divider.max(1);
        self.divider_counter = self.divider_counter.wrapping_add(1);
        if self.divider_counter >= div {
            self.divider_counter = 0;
            let feedback = (self.state ^ (self.state >> 1)) & 1;
            self.state = (self.state >> 1) | (feedback << 14);
            if self.state == 0 {
                self.state = 0x7FFF;
            }
            self.last_sample = if (self.state & 1) != 0 { 1.0 } else { -1.0 };
        }
        self.last_sample
    }
}

/// Filter low-pass 1-pole stabil tanpa syarat (meniru kehangatan BiquadFilter v2).
#[derive(Debug, Clone, Copy)]
struct OnePoleLowpass {
    z1: f32,
    alpha: f32,
    cutoff_hz: f32,
}

impl OnePoleLowpass {
    fn new(cutoff_hz: f32, sample_rate: u32) -> Self {
        let mut f = Self {
            z1: 0.0,
            alpha: 1.0,
            cutoff_hz,
        };
        f.set_cutoff(cutoff_hz, sample_rate);
        f
    }

    fn set_cutoff(&mut self, cutoff_hz: f32, sample_rate: u32) {
        self.cutoff_hz = cutoff_hz.max(20.0);
        let sr = sample_rate.max(8_000) as f32;
        let clamped_fc = self.cutoff_hz.min(sr * 0.45);
        self.alpha = (1.0 - (-TAU * clamped_fc / sr).exp()).clamp(0.0001, 1.0);
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        self.z1 += self.alpha * (x - self.z1);
        self.z1
    }

    fn reset(&mut self) {
        self.z1 = 0.0;
    }
}

/// Filter high-pass 1-pole (komplemen eksak `x - lowpass(x)`).
#[derive(Debug, Clone, Copy)]
struct OnePoleHighpass {
    lp: OnePoleLowpass,
}

impl OnePoleHighpass {
    fn new(cutoff_hz: f32, sample_rate: u32) -> Self {
        Self {
            lp: OnePoleLowpass::new(cutoff_hz, sample_rate),
        }
    }

    fn set_cutoff(&mut self, cutoff_hz: f32, sample_rate: u32) {
        self.lp.set_cutoff(cutoff_hz, sample_rate);
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        x - self.lp.process(x)
    }

    fn reset(&mut self) {
        self.lp.reset();
    }
}

#[inline]
fn sanitize_volume(v: f32, fallback: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        fallback
    }
}

/// Interpolasi eksponensial dari `start` ke `end` pada progres `t ∈ [0, 1]`.
#[inline]
fn exp_ramp(start: f32, end: f32, t: f32) -> f32 {
    let clamped_t = t.clamp(0.0, 1.0);
    let safe_start = start.max(1e-5);
    let safe_end = end.max(1e-5);
    safe_start * (safe_end / safe_start).powf(clamped_t)
}

// ============================================================================
// SUARA KANAL BGM (LEAD, HARMONY, BASS, PERKUSI)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VoiceProfile {
    Lead,
    Harmony,
    Bass,
}

/// Satu kanal bernada pada sekuenser BGM 4-suara.
#[derive(Debug, Clone, Copy)]
struct MelodyVoice {
    profile: VoiceProfile,
    active: bool,
    waveform: Waveform,
    base_freq: f32,
    phase: f32,
    lfo_phase: f32,
    elapsed_sec: f32,
    duration_sec: f32,
    stop_sec: f32,
    volume: f32,
}

impl MelodyVoice {
    const fn new(profile: VoiceProfile) -> Self {
        Self {
            profile,
            active: false,
            waveform: Waveform::Square,
            base_freq: 0.0,
            phase: 0.0,
            lfo_phase: 0.0,
            elapsed_sec: 0.0,
            duration_sec: 0.0,
            stop_sec: 0.0,
            volume: 0.0,
        }
    }

    fn reset(&mut self) {
        self.active = false;
        self.elapsed_sec = 0.0;
        self.phase = 0.0;
        self.lfo_phase = 0.0;
    }

    fn trigger(&mut self, freq_hz: f32, duration_sec: f32, waveform: Waveform, volume: f32) {
        if freq_hz <= 0.0 || duration_sec <= 0.0 || volume <= 0.0 {
            return;
        }
        self.active = true;
        self.waveform = waveform;
        self.base_freq = freq_hz;
        self.elapsed_sec = 0.0;
        self.duration_sec = duration_sec;
        self.stop_sec = match self.profile {
            VoiceProfile::Lead => duration_sec + 0.010,
            VoiceProfile::Harmony => duration_sec + 0.015,
            VoiceProfile::Bass => duration_sec + 0.010,
        };
        self.volume = volume;
        self.lfo_phase = 0.0;
    }

    #[inline]
    fn envelope(&self) -> f32 {
        let t = self.elapsed_sec;
        let dur = self.duration_sec;
        let vol = self.volume;
        match self.profile {
            VoiceProfile::Lead => {
                // Paritas `playLeadVoice` (`instruments.ts:190-203`).
                let attack = 0.014_f32.min(dur * 0.2).max(1e-4);
                let decay = 0.080_f32.min(dur * 0.35).max(1e-4);
                let sustain = (vol * 0.72).max(0.001);
                let release = 0.050_f32.min(dur * 0.25);
                let release_start = (attack + decay).max(dur - release);
                if t < attack {
                    vol * (t / attack)
                } else if t < attack + decay {
                    let u = (t - attack) / decay;
                    vol + (sustain - vol) * u
                } else if t < release_start {
                    sustain
                } else {
                    let span = (self.stop_sec - release_start).max(1e-4);
                    let u = (t - release_start) / span;
                    exp_ramp(sustain, EXP_ENV_FLOOR, u) - EXP_ENV_FLOOR
                }
            }
            VoiceProfile::Harmony => {
                // Paritas `playHarmonyVoice` (`instruments.ts:287-292`).
                let attack = 0.018_f32.min(dur * 0.25).max(1e-4);
                if t < attack {
                    vol * (t / attack)
                } else {
                    let span = (self.stop_sec - attack).max(1e-4);
                    let u = (t - attack) / span;
                    exp_ramp(vol, EXP_ENV_FLOOR, u) - EXP_ENV_FLOOR
                }
            }
            VoiceProfile::Bass => {
                // Paritas `playBassVoice` (`instruments.ts:355-362`).
                let attack = 0.008_f32.min(dur * 0.3).max(1e-4);
                let decay_end = 0.070_f32.min(dur * 0.5).max(attack + 1e-4);
                let sustain = (vol * 0.68).max(0.001);
                if t < attack {
                    vol * (t / attack)
                } else if t < decay_end {
                    let u = (t - attack) / (decay_end - attack);
                    vol + (sustain - vol) * u
                } else {
                    let span = (self.stop_sec - decay_end).max(1e-4);
                    let u = (t - decay_end) / span;
                    exp_ramp(sustain, EXP_ENV_FLOOR, u) - EXP_ENV_FLOOR
                }
            }
        }
    }

    #[inline]
    fn next_sample(&mut self, inv_sr: f32) -> f32 {
        if !self.active {
            return 0.0;
        }
        if self.elapsed_sec >= self.stop_sec {
            self.active = false;
            return 0.0;
        }

        // Vibrato lembut pada nada Lead panjang >= 0.22 dtk (`instruments.ts:208-221`).
        let mut freq = self.base_freq;
        if self.profile == VoiceProfile::Lead && self.duration_sec >= 0.22 {
            let ramp_dur = 0.15_f32.min(self.duration_sec * 0.5).max(1e-4);
            let depth = 3.2 * (self.elapsed_sec / ramp_dur).min(1.0);
            freq = (self.base_freq + (self.lfo_phase * TAU).sin() * depth).max(20.0);
            self.lfo_phase += 5.5 * inv_sr;
            if self.lfo_phase >= 1.0 {
                self.lfo_phase -= 1.0;
            }
        }

        let dt = (freq * inv_sr).clamp(0.0, 0.48);
        let raw = sample_waveform(self.waveform, self.phase, dt);
        let env = self.envelope().max(0.0);

        self.phase += dt;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        self.elapsed_sec += inv_sr;

        raw * env
    }
}

/// Komponen perkusi tonal (Kick, Tom, dan bodi Snare — segitiga dengan sapuan nada).
#[derive(Debug, Clone, Copy)]
struct TonalPercVoice {
    active: bool,
    phase: f32,
    elapsed_sec: f32,
    pitch_dur_sec: f32,
    stop_sec: f32,
    start_freq: f32,
    end_freq: f32,
    volume: f32,
}

impl TonalPercVoice {
    const fn new() -> Self {
        Self {
            active: false,
            phase: 0.0,
            elapsed_sec: 0.0,
            pitch_dur_sec: 0.1,
            stop_sec: 0.11,
            start_freq: 135.0,
            end_freq: 38.0,
            volume: 0.0,
        }
    }

    fn reset(&mut self) {
        self.active = false;
        self.phase = 0.0;
        self.elapsed_sec = 0.0;
    }

    fn trigger(
        &mut self,
        start_freq: f32,
        end_freq: f32,
        pitch_dur_sec: f32,
        stop_sec: f32,
        volume: f32,
    ) {
        self.active = true;
        self.phase = 0.0;
        self.elapsed_sec = 0.0;
        self.start_freq = start_freq;
        self.end_freq = end_freq;
        self.pitch_dur_sec = pitch_dur_sec.max(0.01);
        self.stop_sec = stop_sec.max(self.pitch_dur_sec);
        self.volume = volume;
    }

    #[inline]
    fn next_sample(&mut self, inv_sr: f32) -> f32 {
        if !self.active {
            return 0.0;
        }
        if self.elapsed_sec >= self.stop_sec {
            self.active = false;
            return 0.0;
        }
        let pitch_t = (self.elapsed_sec / self.pitch_dur_sec).min(1.0);
        let freq = exp_ramp(self.start_freq, self.end_freq, pitch_t);
        let dt = (freq * inv_sr).clamp(0.0, 0.48);
        let raw = sample_waveform(Waveform::Triangle, self.phase, dt);

        let env_t = self.elapsed_sec / self.stop_sec;
        let env = (exp_ramp(self.volume, EXP_ENV_FLOOR, env_t) - EXP_ENV_FLOOR).max(0.0);

        self.phase += dt;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        self.elapsed_sec += inv_sr;
        raw * env
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NoisePercKind {
    Snare,
    Hat,
}

/// Komponen perkusi derau LFSR 15-bit (Snare bandpass ~1650 Hz, Hi-Hat highpass 5800 Hz).
#[derive(Debug, Clone, Copy)]
struct NoisePercVoice {
    active: bool,
    kind: NoisePercKind,
    elapsed_sec: f32,
    dur_sec: f32,
    volume: f32,
    lfsr: LfsrNoise,
    snare_hp: OnePoleHighpass,
    snare_lp: OnePoleLowpass,
    hat_hp: OnePoleHighpass,
}

impl NoisePercVoice {
    fn new(sample_rate: u32) -> Self {
        Self {
            active: false,
            kind: NoisePercKind::Hat,
            elapsed_sec: 0.0,
            dur_sec: 0.045,
            volume: 0.0,
            lfsr: LfsrNoise::new(),
            snare_hp: OnePoleHighpass::new(700.0, sample_rate),
            snare_lp: OnePoleLowpass::new(2800.0, sample_rate),
            hat_hp: OnePoleHighpass::new(5800.0, sample_rate),
        }
    }

    fn set_sample_rate(&mut self, sample_rate: u32) {
        self.snare_hp.set_cutoff(700.0, sample_rate);
        self.snare_lp.set_cutoff(2800.0, sample_rate);
        self.hat_hp.set_cutoff(5800.0, sample_rate);
    }

    fn reset(&mut self) {
        self.active = false;
        self.elapsed_sec = 0.0;
        self.snare_hp.reset();
        self.snare_lp.reset();
        self.hat_hp.reset();
    }

    fn trigger(&mut self, kind: NoisePercKind, dur_sec: f32, volume: f32) {
        self.active = true;
        self.kind = kind;
        self.elapsed_sec = 0.0;
        self.dur_sec = dur_sec.max(0.01);
        self.volume = volume;
    }

    #[inline]
    fn next_sample(&mut self, inv_sr: f32) -> f32 {
        if !self.active {
            return 0.0;
        }
        if self.elapsed_sec >= self.dur_sec {
            self.active = false;
            return 0.0;
        }
        let filtered = match self.kind {
            NoisePercKind::Snare => {
                let raw = self.lfsr.next_sample(2);
                let hp = self.snare_hp.process(raw);
                self.snare_lp.process(hp)
            }
            NoisePercKind::Hat => {
                let raw = self.lfsr.next_sample(1);
                self.hat_hp.process(raw)
            }
        };
        let env_t = self.elapsed_sec / self.dur_sec;
        let env = (exp_ramp(self.volume, EXP_ENV_FLOOR, env_t) - EXP_ENV_FLOOR).max(0.0);
        self.elapsed_sec += inv_sr;
        filtered * env
    }
}

// ============================================================================
// SLOT SUARA SFX POLIFONIK (ZERO HEAP ALLOCATIONS)
// ============================================================================

#[derive(Debug, Clone, Copy)]
struct SfxVoice {
    active: bool,
    delay_remaining_sec: f32,
    elapsed_sec: f32,
    duration_sec: f32,
    freq_hz: f32,
    waveform: Waveform,
    base_gain: f32,
    phase: f32,
    filter: OnePoleLowpass,
    age_order: u64,
}

impl SfxVoice {
    fn inactive(sample_rate: u32) -> Self {
        Self {
            active: false,
            delay_remaining_sec: 0.0,
            elapsed_sec: 0.0,
            duration_sec: 0.0,
            freq_hz: 0.0,
            waveform: Waveform::Square,
            base_gain: 0.0,
            phase: 0.0,
            filter: OnePoleLowpass::new(2600.0, sample_rate),
            age_order: 0,
        }
    }

    fn trigger(&mut self, spec: SfxToneSpec, sample_rate: u32, age_order: u64) {
        self.active = true;
        self.delay_remaining_sec = spec.delay_ms as f32 / 1000.0;
        self.elapsed_sec = 0.0;
        self.duration_sec = (spec.duration_ms as f32 / 1000.0).max(0.02);
        self.freq_hz = spec.freq_hz;
        self.waveform = spec.waveform;
        self.base_gain = spec.gain;
        self.phase = 0.0;
        self.filter.reset();
        self.filter.set_cutoff(spec.cutoff_hz, sample_rate);
        self.age_order = age_order;
    }

    #[inline]
    fn next_sample(&mut self, inv_sr: f32, sfx_volume: f32) -> f32 {
        if !self.active {
            return 0.0;
        }
        if self.delay_remaining_sec > 0.0 {
            self.delay_remaining_sec -= inv_sr;
            return 0.0;
        }
        if self.elapsed_sec >= self.duration_sec {
            self.active = false;
            return 0.0;
        }

        // Skala gain persis seperti `useSound.ts:38`: `gainValue * (sfxVolume / 0.75)`.
        let scaled_gain = (self.base_gain * (sfx_volume / DEFAULT_SFX_VOLUME)).max(0.0);
        if scaled_gain <= 0.0 {
            self.elapsed_sec += inv_sr;
            return 0.0;
        }

        let dt = (self.freq_hz * inv_sr).clamp(0.0, 0.48);
        let osc = sample_waveform(self.waveform, self.phase, dt);
        let filtered = self.filter.process(osc);

        let attack = SFX_ATTACK_SEC.min(self.duration_sec * 0.4).max(1e-4);
        let env = if self.elapsed_sec < attack {
            scaled_gain * (self.elapsed_sec / attack)
        } else {
            let decay_span = (self.duration_sec - attack).max(1e-4);
            let u = (self.elapsed_sec - attack) / decay_span;
            (exp_ramp(scaled_gain, EXP_ENV_FLOOR, u) - EXP_ENV_FLOOR).max(0.0)
        };

        self.phase += dt;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        self.elapsed_sec += inv_sr;

        filtered * env
    }
}

// ============================================================================
// MIXER UTAMA: ChiptuneMixer
// ============================================================================

/// Mixer DSP waktu-nyata chiptune: 4-kanal BGM sekuenser + 16-slot SFX polifonik.
///
/// Seluruh jalur `render_stereo_frame()` dan `poll_commands()` bebas alokasi heap,
/// bebas kunci (lock-free), serta aman dari `NaN`/`Inf` dan klipping keras.
pub struct ChiptuneMixer {
    sample_rate: u32,
    inv_sr: f32,

    // Pengaturan & siklus hidup
    music_enabled: bool,
    music_volume: f32,
    bgm_vol_smoothed: f32,
    bgm_fade_gain: f32,
    sfx_enabled: bool,
    sfx_volume: f32,
    suspended: bool,

    // Status sekuenser 256 langkah
    current_track: MusicTrack,
    current_step: usize,
    saved_steps: [usize; TRACK_COUNT],
    shared_steps: Option<Arc<[AtomicU16; TRACK_COUNT]>>,
    step_sample_pos: f64,
    needs_initial_step: bool,

    // 4 kanal BGM + filter bus per kanal
    lead: MelodyVoice,
    harmony: MelodyVoice,
    bass: MelodyVoice,
    tonal_perc: TonalPercVoice,
    noise_perc: NoisePercVoice,
    lead_filter: OnePoleLowpass,
    harmony_filter: OnePoleLowpass,
    bass_filter: OnePoleLowpass,

    // Pool SFX polifonik statis
    sfx_voices: [SfxVoice; SFX_VOICE_SLOTS],
    sfx_age_counter: u64,

    // Penerima perintah non-blocking dari utas UI (opsional)
    command_rx: Option<Receiver<AudioCommand>>,
    disconnected: bool,
}

impl ChiptuneMixer {
    /// Buat mixer baru dengan `sample_rate` (mendukung 44100 / 48000 Hz, dsb.).
    /// Bawaan mati (default OFF) mengikuti v2 hingga diaktifkan pengguna.
    pub fn new(sample_rate: u32) -> Self {
        Self::build(sample_rate, None, None)
    }

    /// Buat mixer yang terhubung ke antrean perintah `mpsc::Receiver` dan
    /// penyimpan langkah atomik opsional untuk utas audio waktu-nyata.
    pub fn with_commands(
        sample_rate: u32,
        rx: Receiver<AudioCommand>,
        shared_steps: Option<Arc<[AtomicU16; TRACK_COUNT]>>,
    ) -> Self {
        Self::build(sample_rate, Some(rx), shared_steps)
    }

    fn build(
        sample_rate: u32,
        command_rx: Option<Receiver<AudioCommand>>,
        shared_steps: Option<Arc<[AtomicU16; TRACK_COUNT]>>,
    ) -> Self {
        let sr = if (8_000..=192_000).contains(&sample_rate) {
            sample_rate
        } else {
            DEFAULT_SAMPLE_RATE
        };
        let initial_track = MusicTrack::Title;
        let td = initial_track.data();

        let mut saved_steps = [0usize; TRACK_COUNT];
        if let Some(ref shared) = shared_steps {
            for (i, slot) in shared.iter().enumerate() {
                saved_steps[i] = (slot.load(Ordering::Relaxed) as usize) % TRACK_STEPS;
            }
        }
        let start_step = saved_steps[initial_track.index()];

        Self {
            sample_rate: sr,
            inv_sr: 1.0 / sr as f32,
            music_enabled: false,
            music_volume: DEFAULT_MUSIC_VOLUME,
            bgm_vol_smoothed: DEFAULT_MUSIC_VOLUME,
            bgm_fade_gain: 0.0,
            sfx_enabled: false,
            sfx_volume: DEFAULT_SFX_VOLUME,
            suspended: false,
            current_track: initial_track,
            current_step: start_step,
            saved_steps,
            shared_steps,
            step_sample_pos: 0.0,
            needs_initial_step: true,
            lead: MelodyVoice::new(VoiceProfile::Lead),
            harmony: MelodyVoice::new(VoiceProfile::Harmony),
            bass: MelodyVoice::new(VoiceProfile::Bass),
            tonal_perc: TonalPercVoice::new(),
            noise_perc: NoisePercVoice::new(sr),
            lead_filter: OnePoleLowpass::new(td.lead_cutoff_hz, sr),
            harmony_filter: OnePoleLowpass::new(td.harmony_cutoff_hz, sr),
            bass_filter: OnePoleLowpass::new(BASS_LOWPASS_CUTOFF_HZ, sr),
            sfx_voices: [SfxVoice::inactive(sr); SFX_VOICE_SLOTS],
            sfx_age_counter: 0,
            command_rx,
            disconnected: false,
        }
    }

    /// Sample rate aktif saat ini (Hz).
    #[inline]
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Perbarui sample rate secara dinamis bila perangkat audio berpindah
    /// (mis. 44100 Hz <-> 48000 Hz pada headset Bluetooth). No-op bila sama.
    pub fn set_sample_rate(&mut self, sample_rate: u32) {
        if sample_rate == self.sample_rate || !(8_000..=192_000).contains(&sample_rate) {
            return;
        }
        self.sample_rate = sample_rate;
        self.inv_sr = 1.0 / sample_rate as f32;
        let td = self.current_track.data();
        self.lead_filter.set_cutoff(td.lead_cutoff_hz, sample_rate);
        self.harmony_filter
            .set_cutoff(td.harmony_cutoff_hz, sample_rate);
        self.bass_filter
            .set_cutoff(BASS_LOWPASS_CUTOFF_HZ, sample_rate);
        self.noise_perc.set_sample_rate(sample_rate);
        for voice in &mut self.sfx_voices {
            if voice.active {
                let fc = voice.filter.cutoff_hz;
                voice.filter.set_cutoff(fc, sample_rate);
            }
        }
    }

    /// Apakah saluran perintah `Sender` sudah dilepas (tanda stream boleh berhenti).
    #[inline]
    pub fn is_disconnected(&self) -> bool {
        self.disconnected
    }

    /// Tema BGM aktif saat ini.
    #[inline]
    pub fn current_track(&self) -> MusicTrack {
        self.current_track
    }

    /// Posisi langkah sekuenser aktif (`0..256`).
    #[inline]
    pub fn current_step(&self) -> usize {
        self.current_step
    }

    /// Apakah masih ada suara SFX aktif yang sedang berbunyi atau menunggu jeda.
    #[inline]
    pub fn has_active_sfx(&self) -> bool {
        self.sfx_voices.iter().any(|v| v.active)
    }

    /// Kuras seluruh perintah tertunda dari kanal `mpsc` secara non-blocking (`try_recv`).
    pub fn poll_commands(&mut self) {
        // Ambil perintah satu per satu tanpa meminjam `self` secara ganda.
        loop {
            let next = match self.command_rx.as_ref() {
                Some(rx) => rx.try_recv(),
                None => return,
            };
            match next {
                Ok(cmd) => self.apply_command(cmd),
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    self.disconnected = true;
                    return;
                }
            }
        }
    }

    /// Terapkan satu [`AudioCommand`] ke keadaan mixer.
    pub fn apply_command(&mut self, cmd: AudioCommand) {
        match cmd {
            AudioCommand::SetMusicEnabled(enabled) => self.set_music_enabled(enabled),
            AudioCommand::SetMusicVolume(vol) => self.set_music_volume(vol),
            AudioCommand::SetSfxEnabled(enabled) => self.set_sfx_enabled(enabled),
            AudioCommand::SetSfxVolume(vol) => self.set_sfx_volume(vol),
            AudioCommand::SetTrack(track) => self.set_track(track),
            AudioCommand::PlaySfx(kind) => self.play_sfx(kind),
            AudioCommand::SetSuspended(suspended) => self.set_suspended(suspended),
        }
    }

    pub fn set_music_enabled(&mut self, enabled: bool) {
        if self.music_enabled == enabled {
            return;
        }
        self.music_enabled = enabled;
        if enabled {
            self.bgm_fade_gain = 0.0;
            self.bgm_vol_smoothed = self.music_volume;
            self.needs_initial_step = true;
            self.step_sample_pos = 0.0;
        } else {
            self.store_saved_step(self.current_track, self.current_step);
            self.reset_bgm_voices();
            self.bgm_fade_gain = 0.0;
        }
    }

    pub fn set_music_volume(&mut self, volume: f32) {
        self.music_volume = sanitize_volume(volume, DEFAULT_MUSIC_VOLUME);
        if !self.music_enabled || self.suspended {
            self.bgm_vol_smoothed = self.music_volume;
        }
    }

    pub fn set_sfx_enabled(&mut self, enabled: bool) {
        self.sfx_enabled = enabled;
        if !enabled {
            for voice in &mut self.sfx_voices {
                voice.active = false;
            }
        }
    }

    pub fn set_sfx_volume(&mut self, volume: f32) {
        self.sfx_volume = sanitize_volume(volume, DEFAULT_SFX_VOLUME);
    }

    pub fn set_suspended(&mut self, suspended: bool) {
        if self.suspended == suspended {
            return;
        }
        self.suspended = suspended;
        if suspended {
            self.store_saved_step(self.current_track, self.current_step);
        } else {
            // Fade-in lembut saat kembali dari latar belakang agar bebas klik.
            self.bgm_fade_gain = 0.0;
        }
    }

    /// Pindah trek BGM. Menyimpan posisi langkah trek lama; `BossBattle` &
    /// `BossVictory` selalu mulai bersih di langkah 0 (paritas `musicManager.ts`).
    pub fn set_track(&mut self, track: MusicTrack) {
        if track == self.current_track {
            return;
        }
        self.store_saved_step(self.current_track, self.current_step);
        self.current_track = track;
        self.current_step = if track.resets_to_start() {
            0
        } else {
            self.saved_steps[track.index()] % TRACK_STEPS
        };
        self.step_sample_pos = 0.0;
        self.needs_initial_step = true;
        self.bgm_fade_gain = 0.0;

        let td = track.data();
        self.reset_bgm_voices();
        self.lead_filter
            .set_cutoff(td.lead_cutoff_hz, self.sample_rate);
        self.harmony_filter
            .set_cutoff(td.harmony_cutoff_hz, self.sample_rate);
    }

    /// Picu salah satu dari 11 efek suara v2 ke dalam pool polifonik.
    pub fn play_sfx(&mut self, kind: SfxKind) {
        if !self.sfx_enabled || self.suspended || self.sfx_volume <= 0.0 {
            return;
        }
        for &spec in sfx_tones(kind) {
            self.sfx_age_counter = self.sfx_age_counter.wrapping_add(1);
            let slot_idx = self.acquire_sfx_slot();
            self.sfx_voices[slot_idx].trigger(spec, self.sample_rate, self.sfx_age_counter);
        }
    }

    fn acquire_sfx_slot(&self) -> usize {
        // Prioritaskan slot kosong; bila penuh, ambil alih slot paling tua.
        let mut oldest_idx = 0usize;
        let mut oldest_age = u64::MAX;
        for (i, voice) in self.sfx_voices.iter().enumerate() {
            if !voice.active {
                return i;
            }
            if voice.age_order < oldest_age {
                oldest_age = voice.age_order;
                oldest_idx = i;
            }
        }
        oldest_idx
    }

    fn store_saved_step(&mut self, track: MusicTrack, step: usize) {
        let clamped = step % TRACK_STEPS;
        self.saved_steps[track.index()] = clamped;
        if let Some(ref shared) = self.shared_steps {
            shared[track.index()].store(clamped as u16, Ordering::Relaxed);
        }
    }

    fn reset_bgm_voices(&mut self) {
        self.lead.reset();
        self.harmony.reset();
        self.bass.reset();
        self.tonal_perc.reset();
        self.noise_perc.reset();
        self.lead_filter.reset();
        self.harmony_filter.reset();
        self.bass_filter.reset();
    }

    #[inline]
    fn step_duration_sec(td: &TrackData) -> f64 {
        let beats_per_sec = td.bpm as f64 / 60.0;
        1.0 / (beats_per_sec * td.steps_per_beat as f64)
    }

    fn trigger_current_step(&mut self) {
        let td = self.current_track.data();
        let step = self.current_step % TRACK_STEPS;
        let step_dur = Self::step_duration_sec(td) as f32;

        // 1. Lead
        let lead_note = td.lead[step];
        if lead_note != NOTE_REST && lead_note != NOTE_TIE {
            let hz = midi_to_hz(lead_note);
            if hz > 0.0 {
                let tied = count_tied_steps(&td.lead, step) as f32;
                self.lead
                    .trigger(hz, step_dur * tied * 0.94, td.lead_waveform, td.lead_volume);
            }
        }

        // 2. Harmony / Arpeggio
        let harm_note = td.harmony[step];
        if harm_note != NOTE_REST && harm_note != NOTE_TIE {
            let hz = midi_to_hz(harm_note);
            if hz > 0.0 {
                let tied = count_tied_steps(&td.harmony, step) as f32;
                self.harmony.trigger(
                    hz,
                    step_dur * tied * 0.92,
                    td.harmony_waveform,
                    td.harmony_volume,
                );
            }
        }

        // 3. Bass
        let bass_note = td.bass[step];
        if bass_note != NOTE_REST && bass_note != NOTE_TIE {
            let hz = midi_to_hz(bass_note);
            if hz > 0.0 {
                let tied = count_tied_steps(&td.bass, step) as f32;
                self.bass
                    .trigger(hz, step_dur * tied * 0.90, td.bass_waveform, td.bass_volume);
            }
        }

        // 4. Perkusi (paritas `playPercussionVoice` di `instruments.ts:394-511`)
        let pv = td.percussion_volume;
        if pv > 0.0 {
            match td.percussion[step] {
                PercussionHit::None => {}
                PercussionHit::Kick => {
                    self.tonal_perc.trigger(135.0, 38.0, 0.11, 0.12, pv * 1.15);
                }
                PercussionHit::Tom => {
                    self.tonal_perc.trigger(190.0, 72.0, 0.13, 0.14, pv * 1.15);
                }
                PercussionHit::Snare => {
                    self.noise_perc
                        .trigger(NoisePercKind::Snare, 0.11, pv * 0.85);
                    self.tonal_perc.trigger(185.0, 85.0, 0.06, 0.065, pv * 0.55);
                }
                PercussionHit::Hat => {
                    self.noise_perc.trigger(NoisePercKind::Hat, 0.045, pv * 0.45);
                }
            }
        }
    }

    /// Render satu frame stereo `[left, right]` ter-klip lembut dalam `[-1.0, 1.0]`.
    ///
    /// Jalur cepat mengembalikan `[0.0, 0.0]` secara langsung tanpa hitungan DSP
    /// saat dijeda (`suspended`) atau saat BGM & SFX tidak aktif.
    #[inline]
    pub fn render_stereo_frame(&mut self) -> [f32; 2] {
        // Jalur cepat saat dijeda atau seluruh audio mati / hening.
        if self.suspended {
            return [0.0, 0.0];
        }
        let bgm_audible = self.music_enabled && self.music_volume > 0.0;
        let sfx_audible = self.sfx_enabled && self.sfx_volume > 0.0 && self.has_active_sfx();
        if !bgm_audible && !sfx_audible {
            return [0.0, 0.0];
        }

        let inv_sr = self.inv_sr;
        let mut left = 0.0_f32;
        let mut right = 0.0_f32;

        // --- Bus BGM 4-suara ---
        if bgm_audible {
            let td = self.current_track.data();
            let samples_per_step = Self::step_duration_sec(td) * self.sample_rate as f64;

            if self.needs_initial_step {
                self.needs_initial_step = false;
                self.trigger_current_step();
            } else {
                self.step_sample_pos += 1.0;
                if self.step_sample_pos >= samples_per_step {
                    self.step_sample_pos -= samples_per_step;
                    self.current_step = (self.current_step + 1) % TRACK_STEPS;
                    self.store_saved_step(self.current_track, self.current_step);
                    self.trigger_current_step();
                }
            }

            // Fade-in lembut 20 ms & pelacakan volume mulus ~10 ms (bebas klik).
            if self.bgm_fade_gain < 1.0 {
                self.bgm_fade_gain = (self.bgm_fade_gain + inv_sr / 0.020).min(1.0);
            }
            let vol_alpha = (inv_sr / 0.010).min(1.0);
            self.bgm_vol_smoothed += (self.music_volume - self.bgm_vol_smoothed) * vol_alpha;
            let bgm_gain = self.bgm_vol_smoothed * self.bgm_fade_gain;

            let lead_s = self.lead_filter.process(self.lead.next_sample(inv_sr));
            let harm_s = self
                .harmony_filter
                .process(self.harmony.next_sample(inv_sr));
            let bass_s = self.bass_filter.process(self.bass.next_sample(inv_sr));
            let perc_s =
                self.tonal_perc.next_sample(inv_sr) + self.noise_perc.next_sample(inv_sr);

            // Lebar stereo halus: Lead & Bass di tengah, Harmony & Perkusi sedikit melebar.
            left += (lead_s + bass_s + harm_s * 1.12 + perc_s * 0.90) * bgm_gain;
            right += (lead_s + bass_s + harm_s * 0.88 + perc_s * 1.10) * bgm_gain;
        }

        // --- Bus SFX polifonik ---
        if sfx_audible {
            let mut sfx_sum = 0.0_f32;
            let vol = self.sfx_volume;
            for voice in &mut self.sfx_voices {
                if voice.active {
                    sfx_sum += voice.next_sample(inv_sr, vol);
                }
            }
            left += sfx_sum;
            right += sfx_sum;
        }

        // Soft-clipping `tanh` + penjagaan finite agar output selalu aman dalam [-1.0, 1.0].
        [
            soft_clip(left * MASTER_MAKEUP_GAIN),
            soft_clip(right * MASTER_MAKEUP_GAIN),
        ]
    }
}

#[inline]
fn soft_clip(x: f32) -> f32 {
    if !x.is_finite() || x == 0.0 {
        0.0
    } else {
        x.tanh().clamp(-1.0, 1.0)
    }
}

// ============================================================================
// PENGUJIAN UNIT DSP (HOST-SAFE, TANPA ALSA/PERANGKAT KERAS)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn rms_and_peak(frames: &[[f32; 2]]) -> (f32, f32) {
        let mut sum_sq = 0.0_f64;
        let mut peak = 0.0_f32;
        for &[l, r] in frames {
            assert!(l.is_finite(), "left sample must be finite, got {l}");
            assert!(r.is_finite(), "right sample must be finite, got {r}");
            assert!(
                (-1.0..=1.0).contains(&l),
                "left sample out of [-1, 1]: {l}"
            );
            assert!(
                (-1.0..=1.0).contains(&r),
                "right sample out of [-1, 1]: {r}"
            );
            peak = peak.max(l.abs()).max(r.abs());
            sum_sq += (l as f64 * l as f64 + r as f64 * r as f64) * 0.5;
        }
        let rms = (sum_sq / frames.len().max(1) as f64).sqrt() as f32;
        (rms, peak)
    }

    #[test]
    fn all_seven_bgm_tracks_produce_finite_non_silent_stereo_at_44100_and_48000() {
        for sample_rate in [44_100u32, 48_000u32] {
            for track in MusicTrack::ALL {
                let mut mixer = ChiptuneMixer::new(sample_rate);
                mixer.set_track(track);
                mixer.set_music_volume(0.6);
                mixer.set_music_enabled(true);

                // Render 1.5 detik untuk melewati beberapa langkah melodi, bass & perkusi.
                let num_frames = (sample_rate as usize * 3) / 2;
                let mut buf = Vec::with_capacity(num_frames);
                for _ in 0..num_frames {
                    buf.push(mixer.render_stereo_frame());
                }
                let (rms, peak) = rms_and_peak(&buf);
                assert!(
                    rms > 0.005,
                    "Track {:?} @ {sample_rate}Hz terlalu senyap (rms={rms})",
                    track
                );
                assert!(
                    peak > 0.02 && peak <= 1.0,
                    "Track {:?} @ {sample_rate}Hz peak tidak wajar ({peak})",
                    track
                );
            }
        }
    }

    #[test]
    fn all_eleven_sfx_produce_finite_non_silent_audio_and_decay_to_silence() {
        let sr = 44_100u32;
        for kind in SfxKind::ALL {
            let mut mixer = ChiptuneMixer::new(sr);
            mixer.set_sfx_enabled(true);
            mixer.set_sfx_volume(0.75);
            mixer.play_sfx(kind);

            // Render 0.8 detik (semua SFX v2 selesai <= 0.64 detik).
            let active_frames = (sr as usize * 4) / 5;
            let mut buf = Vec::with_capacity(active_frames);
            for _ in 0..active_frames {
                buf.push(mixer.render_stereo_frame());
            }
            let (rms, peak) = rms_and_peak(&buf);
            assert!(
                rms > 0.002 && peak > 0.01,
                "SFX {:?} tidak menghasilkan audio (rms={rms}, peak={peak})",
                kind
            );

            // Setelah seluruh nada selesai, harus meluruh ke diam mutlak [0.0, 0.0].
            assert!(
                !mixer.has_active_sfx(),
                "SFX {:?} seharusnya sudah selesai setelah 0.8 detik",
                kind
            );
            for _ in 0..256 {
                assert_eq!(
                    mixer.render_stereo_frame(),
                    [0.0, 0.0],
                    "SFX {:?} tidak meluruh ke [0.0, 0.0]",
                    kind
                );
            }
        }
    }

    #[test]
    fn muted_and_suspended_modes_output_exact_zeros() {
        let mut mixer = ChiptuneMixer::new(44_100);
        // 1. Default OFF -> exact zeros.
        for _ in 0..512 {
            assert_eq!(mixer.render_stereo_frame(), [0.0, 0.0]);
        }

        // 2. Aktifkan musik + SFX -> non-zero, lalu suspend -> exact zeros.
        mixer.set_music_enabled(true);
        mixer.set_music_volume(0.8);
        mixer.set_sfx_enabled(true);
        mixer.set_sfx_volume(1.0);
        mixer.play_sfx(SfxKind::Victory);

        let mut active_peak = 0.0_f32;
        for _ in 0..4096 {
            let [l, r] = mixer.render_stereo_frame();
            active_peak = active_peak.max(l.abs()).max(r.abs());
        }
        assert!(active_peak > 0.05);

        mixer.set_suspended(true);
        for _ in 0..512 {
            assert_eq!(mixer.render_stereo_frame(), [0.0, 0.0]);
        }

        // 3. Unsuspend -> kembali berbunyi.
        mixer.set_suspended(false);
        let mut resumed_peak = 0.0_f32;
        for _ in 0..4096 {
            let [l, r] = mixer.render_stereo_frame();
            resumed_peak = resumed_peak.max(l.abs()).max(r.abs());
        }
        assert!(resumed_peak > 0.05);

        // 4. Matikan keduanya -> kembali exact zeros.
        mixer.set_music_enabled(false);
        mixer.set_sfx_enabled(false);
        for _ in 0..512 {
            assert_eq!(mixer.render_stereo_frame(), [0.0, 0.0]);
        }

        // 5. Volume 0.0 juga exact zeros.
        mixer.set_music_enabled(true);
        mixer.set_music_volume(0.0);
        for _ in 0..512 {
            assert_eq!(mixer.render_stereo_frame(), [0.0, 0.0]);
        }
    }

    #[test]
    fn volume_scaling_works_for_bgm_and_sfx() {
        // BGM scaling: 0.2 vs 0.8
        let render_bgm_rms = |vol: f32| {
            let mut m = ChiptuneMixer::new(44_100);
            m.set_track(MusicTrack::DungeonExplore);
            m.set_music_volume(vol);
            m.set_music_enabled(true);
            let frames: Vec<[f32; 2]> = (0..22_050).map(|_| m.render_stereo_frame()).collect();
            rms_and_peak(&frames).0
        };
        let low_bgm = render_bgm_rms(0.2);
        let high_bgm = render_bgm_rms(0.8);
        assert!(
            high_bgm > low_bgm * 2.5,
            "BGM volume scaling lemah: low={low_bgm}, high={high_bgm}"
        );

        // SFX scaling: 0.25 vs 1.0
        let render_sfx_rms = |vol: f32| {
            let mut m = ChiptuneMixer::new(44_100);
            m.set_sfx_enabled(true);
            m.set_sfx_volume(vol);
            m.play_sfx(SfxKind::Attack);
            let frames: Vec<[f32; 2]> = (0..12_000).map(|_| m.render_stereo_frame()).collect();
            rms_and_peak(&frames).0
        };
        let low_sfx = render_sfx_rms(0.25);
        let high_sfx = render_sfx_rms(1.0);
        assert!(
            high_sfx > low_sfx * 2.5,
            "SFX volume scaling lemah: low={low_sfx}, high={high_sfx}"
        );
    }

    #[test]
    fn command_queue_processes_all_commands_and_detects_disconnect() {
        let (tx, rx) = mpsc::channel();
        let mut mixer = ChiptuneMixer::with_commands(48_000, rx, None);
        assert!(!mixer.is_disconnected());

        tx.send(AudioCommand::SetTrack(MusicTrack::BossBattle))
            .unwrap();
        tx.send(AudioCommand::SetMusicVolume(0.7)).unwrap();
        tx.send(AudioCommand::SetMusicEnabled(true)).unwrap();
        tx.send(AudioCommand::SetSfxEnabled(true)).unwrap();
        tx.send(AudioCommand::SetSfxVolume(0.9)).unwrap();
        tx.send(AudioCommand::PlaySfx(SfxKind::BossAppear)).unwrap();

        mixer.poll_commands();
        assert_eq!(mixer.current_track(), MusicTrack::BossBattle);
        assert!(mixer.has_active_sfx());

        let frames: Vec<[f32; 2]> = (0..8_000).map(|_| mixer.render_stereo_frame()).collect();
        let (rms, _) = rms_and_peak(&frames);
        assert!(rms > 0.01);

        tx.send(AudioCommand::SetSuspended(true)).unwrap();
        mixer.poll_commands();
        assert_eq!(mixer.render_stereo_frame(), [0.0, 0.0]);

        drop(tx);
        mixer.poll_commands();
        assert!(mixer.is_disconnected());
    }

    #[test]
    fn track_switching_preserves_explore_step_and_resets_boss_tracks() {
        let mut mixer = ChiptuneMixer::new(44_100);
        mixer.set_track(MusicTrack::DungeonExplore);
        mixer.set_music_volume(0.5);
        mixer.set_music_enabled(true);

        // Render 1 detik (~7 langkah di 108 BPM).
        for _ in 0..44_100 {
            let _ = mixer.render_stereo_frame();
        }
        let saved_explore_step = mixer.current_step();
        assert!(saved_explore_step > 0);

        // Pindah ke BossBattle -> harus mulai dari langkah 0.
        mixer.set_track(MusicTrack::BossBattle);
        assert_eq!(mixer.current_step(), 0);
        for _ in 0..22_050 {
            let _ = mixer.render_stereo_frame();
        }
        assert!(mixer.current_step() > 0);

        // Kembali ke DungeonExplore -> lanjut dari langkah tersimpan.
        mixer.set_track(MusicTrack::DungeonExplore);
        assert_eq!(mixer.current_step(), saved_explore_step);

        // Masuk BossBattle lagi -> tetap reset ke 0!
        mixer.set_track(MusicTrack::BossBattle);
        assert_eq!(mixer.current_step(), 0);
    }

    #[test]
    fn oscillators_and_lfsr_noise_stay_bounded_and_non_constant() {
        let dt = 440.0 / 44_100.0;
        for wave in [
            Waveform::Square,
            Waveform::Pulse25,
            Waveform::Triangle,
            Waveform::Sawtooth,
            Waveform::Sine,
        ] {
            let mut min_v = f32::INFINITY;
            let mut max_v = f32::NEG_INFINITY;
            for i in 0..500 {
                let phase = (i as f32 * dt) % 1.0;
                let s = sample_waveform(wave, phase, dt);
                assert!(s.is_finite());
                assert!(s.abs() <= 1.25, "wave {:?} sample {s}", wave);
                min_v = min_v.min(s);
                max_v = max_v.max(s);
            }
            assert!(max_v - min_v > 1.0, "wave {:?} flat", wave);
        }

        let mut noise = LfsrNoise::new();
        let mut pos = 0usize;
        let mut neg = 0usize;
        for _ in 0..1024 {
            let s = noise.next_sample(1);
            if s > 0.0 {
                pos += 1;
            } else {
                neg += 1;
            }
        }
        assert!(pos > 300 && neg > 300, "LFSR imbalance: +{pos} / -{neg}");
    }

    #[test]
    fn concurrent_sfx_burst_stays_clipped_safely() {
        let mut mixer = ChiptuneMixer::new(44_100);
        mixer.set_sfx_enabled(true);
        mixer.set_sfx_volume(1.0);
        mixer.set_music_enabled(true);
        mixer.set_music_volume(1.0);
        mixer.set_track(MusicTrack::BossBattle);

        // Picu beberapa SFX multi-nada sekaligus melebihi kapasitas slot -> slot stealing aman.
        mixer.play_sfx(SfxKind::LevelUp);
        mixer.play_sfx(SfxKind::Victory);
        mixer.play_sfx(SfxKind::BossSegmentBreak);
        mixer.play_sfx(SfxKind::Fizzle);
        mixer.play_sfx(SfxKind::PlayerHit);

        let frames: Vec<[f32; 2]> = (0..22_050).map(|_| mixer.render_stereo_frame()).collect();
        let (rms, peak) = rms_and_peak(&frames);
        assert!(rms > 0.05 && peak <= 1.0);
    }
}
