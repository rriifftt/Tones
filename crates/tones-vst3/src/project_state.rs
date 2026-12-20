use std::sync::{Arc, Mutex};

use nih_plug::params::persist::PersistentField;
use serde::{Deserialize, Serialize};
use tones_core::{
    BeatRange, ChordQuality, ChordSpec, FeatureRegistry, GuitarTuning, PitchClass,
    ProgressionSlot, ScaleSpec, ScaleTypeId, VoicedChord, VoicingParams,
};
use tones_detect::register_default_detectors;
use tones_suggest::register_default_advisors;
use tones_voicing::{register_default_voicers, ID_AUTO_VOICE_LEAD, KEYSWITCH_VOICING_IDS};

use crate::sync::{
    CompiledBeatEvent, LockFreeTripleBuffer, RealtimePlaybackPlan, MAX_CHORD_SLOTS,
    MAX_COMPILED_EVENTS, MAX_KEYSWITCH_VARIATIONS, NUM_BIND_KEYS,
};

pub const CURRENT_SCHEMA_VERSION: u32 = 1;

/// Serializable DAW project state with forward-compatible optional fields.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProjectStateV1 {
    pub schema_version: u32,
    pub current_scale: ScaleSpec,
    pub active_voicing_plugin_id: String,
    pub active_motion_plugin_id: String,
    pub voicing_params: VoicingParams,
    pub prefer_sevenths: bool,
    pub bind_start_note: u8,
    pub bind_white_keys_only: bool,
    pub progression: Vec<ProgressionSlot>,
    #[serde(default)]
    pub embed_chord_markers_on_export: bool,
    #[serde(default)]
    pub keyswitches_enabled: bool,
    #[serde(default)]
    pub guitar_tuning: GuitarTuning,
}

impl Default for ProjectStateV1 {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_SCHEMA_VERSION,
            current_scale: ScaleSpec::new(PitchClass::C, ScaleTypeId::Major),
            active_voicing_plugin_id: ID_AUTO_VOICE_LEAD.to_string(),
            active_motion_plugin_id: "motion.block_chord".to_string(),
            voicing_params: VoicingParams::default(),
            prefer_sevenths: true,
            bind_start_note: 48, // C3
            bind_white_keys_only: true,
            progression: vec![
                ProgressionSlot::new(ChordSpec::new(PitchClass::C, ChordQuality::Maj7), 4.0),
                ProgressionSlot::new(ChordSpec::new(PitchClass::A, ChordQuality::Min7), 4.0),
                ProgressionSlot::new(ChordSpec::new(PitchClass::D, ChordQuality::Min7), 4.0),
                ProgressionSlot::new(ChordSpec::new(PitchClass::G, ChordQuality::Dom7), 4.0),
            ],
            embed_chord_markers_on_export: true,
            keyswitches_enabled: false,
            guitar_tuning: GuitarTuning::Standard,
        }
    }
}

/// Builds a Phase 2 default FeatureRegistry with all built-in plugins registered.
pub fn build_default_registry() -> FeatureRegistry {
    let mut reg = FeatureRegistry::new();
    register_default_voicers(&mut reg);
    register_default_advisors(&mut reg);
    register_default_detectors(&mut reg);
    reg
}

/// Shared state bridge owned by UI & DAW Persistence (NEVER locked on the audio thread!).
pub struct SharedProjectBridge {
    state: Mutex<ProjectStateV1>,
    registry: FeatureRegistry,
    triple_buffer: Arc<LockFreeTripleBuffer>,
    plan_generation: Mutex<u32>,
    audition_seq: Mutex<(u32, VoicedChord, bool)>,
}

impl SharedProjectBridge {
    pub fn new(triple_buffer: Arc<LockFreeTripleBuffer>) -> Self {
        let registry = build_default_registry();
        let bridge = Self {
            state: Mutex::new(ProjectStateV1::default()),
            registry,
            triple_buffer,
            plan_generation: Mutex::new(1),
            audition_seq: Mutex::new((0, VoicedChord::default(), false)),
        };
        bridge.publish_plan(true);
        bridge
    }

    pub fn registry(&self) -> &FeatureRegistry {
        &self.registry
    }

    pub fn with_state<R>(&self, f: impl FnOnce(&ProjectStateV1) -> R) -> R {
        let guard = self.state.lock().expect("project state mutex poisoned");
        f(&guard)
    }

    pub fn mutate_state(&self, timeline_sync_enabled: bool, f: impl FnOnce(&mut ProjectStateV1)) {
        {
            let mut guard = self.state.lock().expect("project state mutex poisoned");
            f(&mut guard);
        }
        self.publish_plan(timeline_sync_enabled);
    }

    /// Triggers an immediate audition chord (or stops it if `chord` is None).
    pub fn set_audition(&self, chord: Option<VoicedChord>, timeline_sync_enabled: bool) {
        {
            let mut aud = self.audition_seq.lock().expect("audition mutex poisoned");
            aud.0 = aud.0.wrapping_add(1);
            if let Some(v) = chord {
                aud.1 = v;
                aud.2 = true;
            } else {
                aud.2 = false;
            }
        }
        self.publish_plan(timeline_sync_enabled);
    }

    /// Computes voiced chords for the full progression using the active VoicingPlugin.
    pub fn compute_voiced_progression(&self) -> Vec<(VoicedChord, f64)> {
        let guard = self.state.lock().expect("project state mutex poisoned");
        let mut out = Vec::with_capacity(guard.progression.len());
        let mut prev: Option<VoicedChord> = None;

        for slot in &guard.progression {
            let voicer_id = slot
                .voicing_override
                .as_deref()
                .unwrap_or(&guard.active_voicing_plugin_id);
            let voiced = self.registry.voice_chord(
                &slot.chord,
                prev.as_ref(),
                &guard.voicing_params,
                voicer_id,
            );
            out.push((voiced, slot.duration_beats));
            prev = Some(voiced);
        }
        out
    }

    /// Compiles the current progression + MIDI Bind map + Motion events into a fixed POD plan
    /// and publishes it wait-free to the audio thread.
    pub fn publish_plan(&self, timeline_sync_enabled: bool) {
        let guard = self.state.lock().expect("project state mutex poisoned");
        let mut gen = self
            .plan_generation
            .lock()
            .expect("generation mutex poisoned");
        *gen = gen.wrapping_add(1);

        let mut plan = RealtimePlaybackPlan {
            plan_generation: *gen,
            timeline_sync_enabled,
            ..Default::default()
        };

        let motion = self.registry.find_motion(&guard.active_motion_plugin_id);
        let mut prev: Option<VoicedChord> = None;
        let mut cursor_beats = 0.0f64;
        let mut temp_notes = Vec::with_capacity(64);
        let mut ev_count = 0usize;

        let slot_limit = guard.progression.len().min(MAX_CHORD_SLOTS);
        plan.chord_count = slot_limit as u8;

        for (idx, slot) in guard.progression.iter().take(slot_limit).enumerate() {
            let voicer_id = slot
                .voicing_override
                .as_deref()
                .unwrap_or(&guard.active_voicing_plugin_id);
            let voiced = self.registry.voice_chord(
                &slot.chord,
                prev.as_ref(),
                &guard.voicing_params,
                voicer_id,
            );
            plan.chord_palette[idx] = voiced;
            prev = Some(voiced);

            let dur = slot.duration_beats.max(0.25);
            let range = BeatRange {
                start_beats: cursor_beats,
                end_beats: cursor_beats + dur,
            };

            temp_notes.clear();
            if let Some(m) = motion {
                m.render_events(&voiced, range, Some(&guard.current_scale), &mut temp_notes);
            }
            for n in &temp_notes {
                if ev_count < MAX_COMPILED_EVENTS {
                    plan.timeline_events[ev_count] = CompiledBeatEvent {
                        start_beats: n.start_beats,
                        end_beats: n.start_beats + n.duration_beats,
                        note: n.note,
                        velocity: n.velocity,
                        channel: n.channel,
                        slot_index: idx as u8,
                    };
                    ev_count += 1;
                }
            }

            cursor_beats += dur;
        }

        plan.timeline_event_count = ev_count as u16;
        plan.loop_length_beats = cursor_beats.max(1.0);

        // Build MIDI Bind lookup table
        let mut key = guard.bind_start_note as usize;
        for slot_idx in 0..slot_limit {
            while key < NUM_BIND_KEYS {
                let pc = key % 12;
                let is_white = matches!(pc, 0 | 2 | 4 | 5 | 7 | 9 | 11);
                if !guard.bind_white_keys_only || is_white {
                    plan.midi_bind_map[key] = slot_idx as u8;
                    key += 1;
                    break;
                }
                key += 1;
            }
        }

        // Pre-compile Phase 2 Keyswitch voicing variations (C1..F1 = MIDI 36..41)
        plan.keyswitch_enabled = guard.keyswitches_enabled;
        if guard.keyswitches_enabled {
            const KEYSWITCH_BASE_NOTE: usize = 36; // C1
            for (v_idx, &vid) in KEYSWITCH_VOICING_IDS
                .iter()
                .take(MAX_KEYSWITCH_VARIATIONS)
                .enumerate()
            {
                let ks_note = KEYSWITCH_BASE_NOTE + v_idx;
                if ks_note < NUM_BIND_KEYS && plan.midi_bind_map[ks_note] == 0xFF {
                    plan.keyswitch_map[ks_note] = v_idx as u8;
                }
                let mut prev_v: Option<VoicedChord> = None;
                for (slot_idx, slot) in guard.progression.iter().take(slot_limit).enumerate() {
                    let voiced = self.registry.voice_chord(
                        &slot.chord,
                        prev_v.as_ref(),
                        &guard.voicing_params,
                        vid,
                    );
                    plan.keyswitch_palettes[v_idx][slot_idx] = voiced;
                    prev_v = Some(voiced);
                }
            }
        }

        // Attach current audition state
        let aud = self.audition_seq.lock().expect("audition mutex poisoned");
        plan.audition_trigger_seq = aud.0;
        plan.audition_chord = aud.1;
        plan.audition_active = aud.2;

        self.triple_buffer.publish(plan);
    }
}

impl<'a> PersistentField<'a, String> for SharedProjectBridge {
    fn set(&self, new_value: String) {
        if let Ok(parsed) = serde_json::from_str::<ProjectStateV1>(&new_value) {
            {
                let mut guard = self.state.lock().expect("project state mutex poisoned");
                *guard = parsed;
            }
            self.publish_plan(true);
        }
    }

    fn map<F, R>(&self, f: F) -> R
    where
        F: Fn(&String) -> R,
    {
        let json = {
            let guard = self.state.lock().expect("project state mutex poisoned");
            serde_json::to_string(&*guard).unwrap_or_else(|_| "{}".to_string())
        };
        f(&json)
    }
}
