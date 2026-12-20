use std::sync::{Arc, Mutex};

use nih_plug::params::persist::PersistentField;
use serde::{Deserialize, Serialize};
use tones_core::{
    ArrangeLaneData, BeatRange, ChordQuality, ChordSpec, FeatureRegistry, GuitarTuning,
    PitchClass, ProgressionSlot, ScaleSpec, ScaleTypeId, ScheduledMidiNote, SketchLane,
    VoicedChord, VoicingParams,
};
use tones_detect::register_default_detectors;
use tones_midi_export::ExportTrackData;
use tones_motion::register_default_motions;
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
    #[serde(default)]
    pub destination_scale: Option<ScaleSpec>,
    #[serde(default = "ArrangeLaneData::default_lanes")]
    pub arrange_lanes: Vec<ArrangeLaneData>,
    #[serde(default)]
    pub sketch_lanes: Vec<SketchLane>,
    #[serde(default)]
    pub export_rendered_motions: bool,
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
            destination_scale: None,
            arrange_lanes: ArrangeLaneData::default_lanes(),
            sketch_lanes: Vec::new(),
            export_rendered_motions: false,
        }
    }
}

/// Builds a Phase 3 default FeatureRegistry with all built-in plugins registered.
pub fn build_default_registry() -> FeatureRegistry {
    let mut reg = FeatureRegistry::new();
    register_default_voicers(&mut reg);
    register_default_advisors(&mut reg);
    register_default_motions(&mut reg);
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

    /// Renders all scheduled notes for a single Arrange lane (respecting Locked vs Unlocked mode,
    /// octave offset, and MIDI channel assignment).
    pub fn render_lane_notes(
        &self,
        lane: &ArrangeLaneData,
        voiced_prog: &[(VoicedChord, f64)],
        scale: ScaleSpec,
    ) -> Vec<ScheduledMidiNote> {
        if !lane.locked {
            return lane
                .custom_notes
                .iter()
                .map(|n| ScheduledMidiNote {
                    channel: lane.midi_channel & 0x0F,
                    ..*n
                })
                .collect();
        }

        let mut out = Vec::with_capacity(voiced_prog.len() * 8);
        let Some(motion) = self.registry.find_motion(&lane.motion_plugin_id) else {
            return out;
        };

        let mut cursor = 0.0f64;
        let mut slot_buf = Vec::with_capacity(32);
        let oct_shift = (lane.octave_offset as i16) * 12;

        for (voiced, dur) in voiced_prog {
            let len = dur.max(0.25);
            slot_buf.clear();
            motion.render_events(
                voiced,
                BeatRange {
                    start_beats: cursor,
                    end_beats: cursor + len,
                },
                Some(&scale),
                &mut slot_buf,
            );
            for mut n in slot_buf.drain(..) {
                n.note = (n.note as i16 + oct_shift).clamp(0, 127) as u8;
                n.channel = lane.midi_channel & 0x0F;
                out.push(n);
            }
            cursor += len;
        }
        out
    }

    /// Computes active (non-muted / soloed) multi-lane tracks for SMF Format 1 export or UI display.
    pub fn compute_active_arrange_tracks(&self) -> Vec<ExportTrackData> {
        let voiced_prog = self.compute_voiced_progression();
        let (scale, lanes) = self.with_state(|s| (s.current_scale, s.arrange_lanes.clone()));
        let any_solo = lanes.iter().any(|l| l.solo);

        let mut tracks = Vec::with_capacity(lanes.len());
        for lane in &lanes {
            let active = if any_solo { lane.solo } else { !lane.muted };
            if !active {
                continue;
            }
            let notes = self.render_lane_notes(lane, &voiced_prog, scale);
            tracks.push(ExportTrackData {
                name: lane.name.clone(),
                notes,
            });
        }
        tracks
    }

    /// Renders the main progression through the currently selected `active_motion_plugin_id`.
    pub fn compute_active_motion_notes(&self) -> Vec<ScheduledMidiNote> {
        let voiced_prog = self.compute_voiced_progression();
        let (scale, motion_id) =
            self.with_state(|s| (s.current_scale, s.active_motion_plugin_id.clone()));
        let mut out = Vec::new();
        let Some(motion) = self.registry.find_motion(&motion_id) else {
            return out;
        };
        let mut cursor = 0.0f64;
        for (voiced, dur) in &voiced_prog {
            let len = dur.max(0.25);
            motion.render_events(
                voiced,
                BeatRange {
                    start_beats: cursor,
                    end_beats: cursor + len,
                },
                Some(&scale),
                &mut out,
            );
            cursor += len;
        }
        out
    }

    /// Compiles the current progression + MIDI Bind map + Multi-Lane Arrange Motion events into a
    /// fixed POD plan and publishes it wait-free to the audio thread.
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

        let mut prev: Option<VoicedChord> = None;
        let mut cursor_beats = 0.0f64;
        let slot_limit = guard.progression.len().min(MAX_CHORD_SLOTS);
        plan.chord_count = slot_limit as u8;

        let mut voiced_slots: Vec<(VoicedChord, f64, f64)> = Vec::with_capacity(slot_limit);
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
            voiced_slots.push((voiced, cursor_beats, dur));
            cursor_beats += dur;
        }

        // Compile multi-lane Arrange events (honoring Solo / Mute and Locked / Unlocked modes)
        let mut compiled_events: Vec<CompiledBeatEvent> = Vec::with_capacity(256);
        let any_solo = guard.arrange_lanes.iter().any(|l| l.solo);

        let slot_index_for_beat = |beat: f64| -> u8 {
            for (idx, &(_, start, dur)) in voiced_slots.iter().enumerate() {
                if beat >= start && beat < start + dur {
                    return idx as u8;
                }
            }
            voiced_slots.len().saturating_sub(1) as u8
        };

        let mut temp_notes = Vec::with_capacity(64);
        for lane in &guard.arrange_lanes {
            let lane_active = if any_solo { lane.solo } else { !lane.muted };
            if !lane_active {
                continue;
            }

            if !lane.locked {
                for n in &lane.custom_notes {
                    compiled_events.push(CompiledBeatEvent {
                        start_beats: n.start_beats,
                        end_beats: n.start_beats + n.duration_beats,
                        note: n.note,
                        velocity: n.velocity,
                        channel: lane.midi_channel & 0x0F,
                        slot_index: slot_index_for_beat(n.start_beats),
                    });
                }
                continue;
            }

            let Some(motion) = self.registry.find_motion(&lane.motion_plugin_id) else {
                continue;
            };
            let oct_shift = (lane.octave_offset as i16) * 12;

            for (idx, &(voiced, start, dur)) in voiced_slots.iter().enumerate() {
                temp_notes.clear();
                motion.render_events(
                    &voiced,
                    BeatRange {
                        start_beats: start,
                        end_beats: start + dur,
                    },
                    Some(&guard.current_scale),
                    &mut temp_notes,
                );
                for n in &temp_notes {
                    compiled_events.push(CompiledBeatEvent {
                        start_beats: n.start_beats,
                        end_beats: n.start_beats + n.duration_beats,
                        note: (n.note as i16 + oct_shift).clamp(0, 127) as u8,
                        velocity: n.velocity,
                        channel: lane.midi_channel & 0x0F,
                        slot_index: idx as u8,
                    });
                }
            }
        }

        compiled_events.sort_by(|a, b| {
            a.start_beats
                .partial_cmp(&b.start_beats)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        let ev_count = compiled_events.len().min(MAX_COMPILED_EVENTS);
        for (i, ev) in compiled_events.into_iter().take(ev_count).enumerate() {
            plan.timeline_events[i] = ev;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phase1_json_deserializes_cleanly_with_phase3_defaults() {
        let legacy_json = r#"{
            "schema_version": 1,
            "current_scale": { "tonic": "C", "pitch_mask": 2741, "scale_type_id": "Major" },
            "active_voicing_plugin_id": "voicing.auto_voice_lead",
            "active_motion_plugin_id": "motion.block_chord",
            "voicing_params": { "base_octave": 4, "inversion": 0, "add_bass_octave": true, "velocity": 96 },
            "prefer_sevenths": true,
            "bind_start_note": 48,
            "bind_white_keys_only": true,
            "progression": []
        }"#;
        let parsed: ProjectStateV1 =
            serde_json::from_str(legacy_json).expect("legacy project JSON must remain compatible");
        assert_eq!(parsed.arrange_lanes.len(), 4);
        assert!(parsed.sketch_lanes.is_empty());
        assert!(parsed.destination_scale.is_none());
    }

    #[test]
    fn multilane_arrange_compiles_multiple_channels_into_realtime_plan() {
        let tb = Arc::new(LockFreeTripleBuffer::default());
        let bridge = SharedProjectBridge::new(tb.clone());

        // Unmute Bass and Arp lanes in addition to Chords
        bridge.mutate_state(true, |s| {
            for lane in &mut s.arrange_lanes {
                if lane.id == "lane.bass" || lane.id == "lane.arp" {
                    lane.muted = false;
                }
            }
        });

        let plan = tb.read_latest();
        assert!(plan.timeline_event_count > 30);
        let events = &plan.timeline_events[..plan.timeline_event_count as usize];
        // Chords (ch 0), Bass (ch 1), and Arp (ch 2) should all be present
        assert!(events.iter().any(|e| e.channel == 0));
        assert!(events.iter().any(|e| e.channel == 1));
        assert!(events.iter().any(|e| e.channel == 2));
        // Timeline events must be sorted by start_beats
        for w in events.windows(2) {
            assert!(w[0].start_beats <= w[1].start_beats + 1e-9);
        }
    }
}
