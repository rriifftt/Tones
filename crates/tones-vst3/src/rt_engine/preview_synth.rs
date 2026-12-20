use std::f32::consts::TAU;

pub const MAX_PREVIEW_VOICES: usize = 16;

/// Pluggable zero-allocation preview audio engine trait.
pub trait PreviewSynth: Send {
    fn reset(&mut self, sample_rate: f32);
    fn note_on(&mut self, note: u8, velocity: f32);
    fn note_off(&mut self, note: u8);
    fn all_notes_off(&mut self);
    fn process_audio(&mut self, left: &mut [f32], right: &mut [f32], gain: f32);
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum EnvStage {
    Idle,
    Attack,
    Decay,
    Release,
}

#[derive(Copy, Clone)]
struct EpVoice {
    active: bool,
    note: u8,
    age: u64,
    phase1: f32,
    phase2: f32,
    phase_inc: f32,
    velocity: f32,
    env: f32,
    stage: EnvStage,
}

impl Default for EpVoice {
    fn default() -> Self {
        Self {
            active: false,
            note: 0,
            age: 0,
            phase1: 0.0,
            phase2: 0.0,
            phase_inc: 0.0,
            velocity: 0.0,
            env: 0.0,
            stage: EnvStage::Idle,
        }
    }
}

/// Lightweight 16-voice polyphonic EP-style preview synth (0 heap allocations).
pub struct CleanEpPreviewSynth {
    sample_rate: f32,
    voices: [EpVoice; MAX_PREVIEW_VOICES],
    age_counter: u64,
}

impl Default for CleanEpPreviewSynth {
    fn default() -> Self {
        Self {
            sample_rate: 44_100.0,
            voices: [EpVoice::default(); MAX_PREVIEW_VOICES],
            age_counter: 0,
        }
    }
}

impl CleanEpPreviewSynth {
    #[inline]
    fn midi_to_hz(note: u8) -> f32 {
        440.0 * 2.0f32.powf((note as f32 - 69.0) / 12.0)
    }
}

impl PreviewSynth for CleanEpPreviewSynth {
    fn reset(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate.max(8_000.0);
        self.all_notes_off();
    }

    fn note_on(&mut self, note: u8, velocity: f32) {
        self.age_counter = self.age_counter.wrapping_add(1);
        let freq = Self::midi_to_hz(note);
        let phase_inc = (freq / self.sample_rate) * TAU;

        // Reuse existing voice for same note, or pick an idle slot, or steal oldest voice.
        let mut target_idx = 0usize;
        let mut found = false;
        for (i, v) in self.voices.iter().enumerate() {
            if v.active && v.note == note {
                target_idx = i;
                found = true;
                break;
            }
        }
        if !found {
            for (i, v) in self.voices.iter().enumerate() {
                if !v.active {
                    target_idx = i;
                    found = true;
                    break;
                }
            }
        }
        if !found {
            let mut oldest_age = u64::MAX;
            for (i, v) in self.voices.iter().enumerate() {
                if v.age < oldest_age {
                    oldest_age = v.age;
                    target_idx = i;
                }
            }
        }

        let v = &mut self.voices[target_idx];
        v.active = true;
        v.note = note;
        v.age = self.age_counter;
        v.phase1 = 0.0;
        v.phase2 = 0.0;
        v.phase_inc = phase_inc;
        v.velocity = velocity.clamp(0.05, 1.0);
        v.env = 0.0;
        v.stage = EnvStage::Attack;
    }

    fn note_off(&mut self, note: u8) {
        for v in &mut self.voices {
            if v.active && v.note == note && v.stage != EnvStage::Release {
                v.stage = EnvStage::Release;
            }
        }
    }

    fn all_notes_off(&mut self) {
        for v in &mut self.voices {
            if v.active {
                v.stage = EnvStage::Release;
            }
        }
    }

    fn process_audio(&mut self, left: &mut [f32], right: &mut [f32], gain: f32) {
        let n = left.len().min(right.len());
        let attack_step = 1.0 / (0.008 * self.sample_rate).max(1.0);
        let decay_mul = (-1.0 / (1.8 * self.sample_rate)).exp();
        let release_mul = (-1.0 / (0.14 * self.sample_rate)).exp();
        let norm_scale = 0.16 * gain;

        for i in 0..n {
            let mut sum = 0.0f32;
            for v in &mut self.voices {
                if !v.active {
                    continue;
                }
                match v.stage {
                    EnvStage::Idle => {
                        v.active = false;
                        continue;
                    }
                    EnvStage::Attack => {
                        v.env += attack_step;
                        if v.env >= 1.0 {
                            v.env = 1.0;
                            v.stage = EnvStage::Decay;
                        }
                    }
                    EnvStage::Decay => {
                        v.env = (v.env * decay_mul).max(0.22);
                    }
                    EnvStage::Release => {
                        v.env *= release_mul;
                        if v.env < 0.0005 {
                            v.active = false;
                            v.stage = EnvStage::Idle;
                            continue;
                        }
                    }
                }

                // Warm EP timbre: fundamental + gentle 2nd harmonic that softens as envelope decays
                let s = v.phase1.sin() + (0.22 * v.env) * v.phase2.sin();
                sum += s * v.env * v.velocity;

                v.phase1 += v.phase_inc;
                if v.phase1 >= TAU {
                    v.phase1 -= TAU;
                }
                v.phase2 += v.phase_inc * 2.0;
                if v.phase2 >= TAU {
                    v.phase2 -= TAU;
                }
            }
            let out = (sum * norm_scale).clamp(-0.95, 0.95);
            left[i] += out;
            right[i] += out;
        }
    }
}
