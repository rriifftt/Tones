pub mod preview_synth;
pub mod voice_mgr;

use std::sync::atomic::Ordering;

use crate::rt_engine::preview_synth::{CleanEpPreviewSynth, PreviewSynth};
use crate::rt_engine::voice_mgr::{ActiveVoiceTracker, FixedMidiOutBuffer, VoiceSource};
use crate::sync::{AtomicFeedback, RealtimePlaybackPlan, MAX_KEYSWITCH_VARIATIONS};

/// Minimal value-type transport snapshot decoupled from `nih_plug::ProcessContext` for unit testing.
#[derive(Copy, Clone, Debug)]
pub struct RtTransportSnapshot {
    pub playing: bool,
    pub tempo_bpm: f64,
    pub pos_beats: f64,
    pub sample_rate: f32,
    pub num_samples: usize,
}

#[derive(Copy, Clone, Debug)]
pub struct InMidiEvent {
    pub timing: u32,
    pub is_note_on: bool,
    pub channel: u8,
    pub note: u8,
    pub velocity: f32,
}

/// Zero-allocation, wait-free real-time MIDI & preview audio engine.
pub struct RealtimeEngine {
    voices: ActiveVoiceTracker,
    synth: CleanEpPreviewSynth,
    last_audition_seq: u32,
    last_playing: bool,
    last_loop_beats: f64,
    input_note_mask: u128,
    active_slot_index: u8,
    active_voicing_variation: u8,
}

impl Default for RealtimeEngine {
    fn default() -> Self {
        Self {
            voices: ActiveVoiceTracker::default(),
            synth: CleanEpPreviewSynth::default(),
            last_audition_seq: 0,
            last_playing: false,
            last_loop_beats: -1.0,
            input_note_mask: 0,
            active_slot_index: 0xFF,
            active_voicing_variation: 0,
        }
    }
}

impl RealtimeEngine {
    pub fn reset(&mut self, sample_rate: f32) {
        self.synth.reset(sample_rate);
        self.last_playing = false;
        self.last_loop_beats = -1.0;
        self.input_note_mask = 0;
        self.active_slot_index = 0xFF;
        self.active_voicing_variation = 0;
    }

    pub fn process_block(
        &mut self,
        plan: &RealtimePlaybackPlan,
        transport: RtTransportSnapshot,
        incoming_midi: &[InMidiEvent],
        out_midi: &mut FixedMidiOutBuffer,
        left_out: &mut [f32],
        right_out: &mut [f32],
        preview_enabled: bool,
        preview_gain: f32,
        timeline_sync_param: bool,
        feedback: &AtomicFeedback,
    ) {
        out_midi.clear();

        // 1. Handle UI Audition trigger changes
        if plan.audition_trigger_seq != self.last_audition_seq {
            self.last_audition_seq = plan.audition_trigger_seq;
            self.voices
                .release_by_source(0, VoiceSource::Audition, out_midi);
            if plan.audition_active && !plan.audition_chord.is_empty() {
                for i in 0..plan.audition_chord.note_count as usize {
                    let n = plan.audition_chord.notes[i];
                    let vel = plan.audition_chord.velocities[i] as f32 / 127.0;
                    let ch = plan.audition_chord.channels[i];
                    self.voices.note_on(
                        0,
                        ch,
                        n,
                        vel,
                        VoiceSource::Audition,
                        0.0,
                        out_midi,
                    );
                }
            }
        }

        // 2. Process incoming MIDI (Keyswitch, MIDI Bind, or Pass-Through)
        for ev in incoming_midi {
            let note = ev.note & 0x7F;
            if ev.is_note_on && ev.velocity > 0.0 {
                // Check Phase 2 Voicing Keyswitches first (consumed, not passed through)
                if plan.keyswitch_enabled {
                    let ks_var = plan.keyswitch_map[note as usize];
                    if ks_var != 0xFF && (ks_var as usize) < MAX_KEYSWITCH_VARIATIONS {
                        self.active_voicing_variation = ks_var;
                        continue;
                    }
                }

                self.input_note_mask |= 1u128 << note;
                let bound_slot = plan.midi_bind_map[note as usize];
                if bound_slot != 0xFF && bound_slot < plan.chord_count {
                    self.active_slot_index = bound_slot;
                    let chord = if plan.keyswitch_enabled
                        && (self.active_voicing_variation as usize) < MAX_KEYSWITCH_VARIATIONS
                    {
                        &plan.keyswitch_palettes[self.active_voicing_variation as usize]
                            [bound_slot as usize]
                    } else {
                        &plan.chord_palette[bound_slot as usize]
                    };
                    for i in 0..chord.note_count as usize {
                        let cn = chord.notes[i];
                        let vel = ((chord.velocities[i] as f32 / 127.0) * ev.velocity)
                            .clamp(0.05, 1.0);
                        let ch = chord.channels[i];
                        self.voices.note_on(
                            ev.timing,
                            ch,
                            cn,
                            vel,
                            VoiceSource::MidiBind(note),
                            0.0,
                            out_midi,
                        );
                    }
                } else {
                    self.voices.note_on(
                        ev.timing,
                        ev.channel,
                        note,
                        ev.velocity,
                        VoiceSource::PassThrough(note),
                        0.0,
                        out_midi,
                    );
                }
            } else {
                if plan.keyswitch_enabled && plan.keyswitch_map[note as usize] != 0xFF {
                    continue;
                }
                self.input_note_mask &= !(1u128 << note);
                self.voices
                    .release_by_source(ev.timing, VoiceSource::MidiBind(note), out_midi);
                self.voices
                    .release_by_source(ev.timing, VoiceSource::PassThrough(note), out_midi);
            }
        }

        // 3. Process DAW Transport Sync Timeline
        let sync_active =
            timeline_sync_param && plan.timeline_sync_enabled && plan.timeline_event_count > 0;
        if transport.playing && sync_active {
            let loop_len = plan.loop_length_beats.max(1.0);
            let beats_per_sample = (transport.tempo_bpm.max(20.0) / 60.0)
                / (transport.sample_rate.max(8_000.0) as f64);
            let block_beats = beats_per_sample * transport.num_samples as f64;
            let start_loop = transport.pos_beats.rem_euclid(loop_len);
            let end_loop = start_loop + block_beats;

            // Detect transport start or backward loop jump -> release stale timeline notes
            if !self.last_playing || start_loop + 0.001 < self.last_loop_beats {
                self.voices
                    .release_by_source(0, VoiceSource::Timeline, out_midi);
            }

            // Release notes ending within this block
            self.voices
                .release_expired_timeline(0, end_loop.min(loop_len), out_midi);

            // Trigger timeline events falling inside [start_loop, end_loop)
            let count = plan.timeline_event_count as usize;
            for i in 0..count {
                let ev = &plan.timeline_events[i];
                // Handle normal range and wrap-around at loop_len
                let mut trigger_offset_beats: Option<f64> = None;
                if ev.start_beats >= start_loop && ev.start_beats < end_loop {
                    trigger_offset_beats = Some(ev.start_beats - start_loop);
                } else if end_loop > loop_len {
                    let wrapped_end = end_loop - loop_len;
                    if ev.start_beats < wrapped_end {
                        trigger_offset_beats = Some((loop_len - start_loop) + ev.start_beats);
                    }
                }

                if let Some(offset_b) = trigger_offset_beats {
                    let timing = ((offset_b / beats_per_sample).round() as usize)
                        .min(transport.num_samples.saturating_sub(1))
                        as u32;
                    self.active_slot_index = ev.slot_index;
                    self.voices.note_on(
                        timing,
                        ev.channel,
                        ev.note,
                        ev.velocity as f32 / 127.0,
                        VoiceSource::Timeline,
                        ev.end_beats,
                        out_midi,
                    );
                }
            }

            self.last_loop_beats = end_loop.rem_euclid(loop_len);
            self.last_playing = true;
        } else if self.last_playing {
            self.voices
                .release_by_source(0, VoiceSource::Timeline, out_midi);
            self.last_playing = false;
            self.last_loop_beats = -1.0;
            self.active_slot_index = 0xFF;
        }

        // 4. Feed generated MIDI events into optional PreviewSynth and render stereo audio
        for s in left_out.iter_mut() {
            *s = 0.0;
        }
        for s in right_out.iter_mut() {
            *s = 0.0;
        }

        if preview_enabled {
            for ev in out_midi.as_slice() {
                if ev.is_note_on {
                    self.synth.note_on(ev.note, ev.velocity);
                } else {
                    self.synth.note_off(ev.note);
                }
            }
            self.synth.process_audio(left_out, right_out, preview_gain);
        } else {
            self.synth.all_notes_off();
        }

        // 5. Publish lock-free feedback for UI
        feedback.set_input_mask(self.input_note_mask);
        feedback.set_output_mask(self.voices.active_note_mask());
        feedback
            .active_slot_index
            .store(self.active_slot_index, Ordering::Relaxed);
        feedback
            .active_voicing_variation
            .store(self.active_voicing_variation, Ordering::Relaxed);
        feedback.set_transport_beats(transport.pos_beats);
        feedback.set_tempo_bpm(transport.tempo_bpm);
        feedback
            .host_playing
            .store(transport.playing, Ordering::Relaxed);
    }

    pub fn release_all_voices(&mut self, out_midi: &mut FixedMidiOutBuffer) {
        self.voices.release_all(0, out_midi);
        self.synth.all_notes_off();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tones_core::{ChordQuality, ChordSpec, PitchClass, VoicedChord};

    #[test]
    fn midi_bind_triggers_full_chord_and_releases_without_hanging_notes() {
        let mut engine = RealtimeEngine::default();
        engine.reset(48_000.0);

        let mut plan = RealtimePlaybackPlan::default();
        plan.chord_palette[0] = VoicedChord::from_notes(
            ChordSpec::new(PitchClass::C, ChordQuality::Maj7),
            &[48, 60, 64, 67, 71],
            96,
        );
        plan.chord_count = 1;
        plan.midi_bind_map[48] = 0; // Bind C3 to slot 0

        let feedback = AtomicFeedback::default();
        let mut out_midi = FixedMidiOutBuffer::new();
        let mut left = [0.0f32; 64];
        let mut right = [0.0f32; 64];

        let transport = RtTransportSnapshot {
            playing: false,
            tempo_bpm: 120.0,
            pos_beats: 0.0,
            sample_rate: 48_000.0,
            num_samples: 64,
        };

        // Press C3 -> should emit 5 NoteOns
        let note_on = [InMidiEvent {
            timing: 0,
            is_note_on: true,
            channel: 0,
            note: 48,
            velocity: 0.8,
        }];
        engine.process_block(
            &plan,
            transport,
            &note_on,
            &mut out_midi,
            &mut left,
            &mut right,
            true,
            0.5,
            false,
            &feedback,
        );
        assert_eq!(out_midi.as_slice().len(), 5);
        assert!(out_midi.as_slice().iter().all(|e| e.is_note_on));
        assert_ne!(feedback.output_mask(), 0);

        // Release C3 -> should emit 5 NoteOffs and zero active mask
        let note_off = [InMidiEvent {
            timing: 0,
            is_note_on: false,
            channel: 0,
            note: 48,
            velocity: 0.0,
        }];
        engine.process_block(
            &plan,
            transport,
            &note_off,
            &mut out_midi,
            &mut left,
            &mut right,
            true,
            0.5,
            false,
            &feedback,
        );
        assert_eq!(out_midi.as_slice().len(), 5);
        assert!(out_midi.as_slice().iter().all(|e| !e.is_note_on));
        assert_eq!(feedback.output_mask(), 0);
    }

    #[test]
    fn keyswitch_switches_midi_bind_voicing_variation_without_allocs() {
        let mut engine = RealtimeEngine::default();
        engine.reset(48_000.0);

        let mut plan = RealtimePlaybackPlan::default();
        plan.chord_count = 1;
        plan.midi_bind_map[48] = 0; // C3 -> slot 0
        plan.keyswitch_enabled = true;
        plan.keyswitch_map[36] = 0; // C1 -> variation 0
        plan.keyswitch_map[37] = 1; // C#1 -> variation 1 (Drop 2)

        plan.keyswitch_palettes[0][0] = VoicedChord::from_notes(
            ChordSpec::new(PitchClass::C, ChordQuality::Maj7),
            &[60, 64, 67, 71],
            96,
        );
        plan.keyswitch_palettes[1][0] = VoicedChord::from_notes(
            ChordSpec::new(PitchClass::C, ChordQuality::Maj7),
            &[55, 60, 64, 71], // Drop 2
            96,
        );

        let feedback = AtomicFeedback::default();
        let mut out_midi = FixedMidiOutBuffer::new();
        let mut left = [0.0f32; 64];
        let mut right = [0.0f32; 64];
        let transport = RtTransportSnapshot {
            playing: false,
            tempo_bpm: 120.0,
            pos_beats: 0.0,
            sample_rate: 48_000.0,
            num_samples: 64,
        };

        // Press keyswitch C#1 (37) -> consumed, switches to variation 1
        let ks_ev = [InMidiEvent {
            timing: 0,
            is_note_on: true,
            channel: 0,
            note: 37,
            velocity: 0.9,
        }];
        engine.process_block(
            &plan,
            transport,
            &ks_ev,
            &mut out_midi,
            &mut left,
            &mut right,
            false,
            0.5,
            false,
            &feedback,
        );
        assert!(out_midi.as_slice().is_empty(), "keyswitch should not pass through");
        assert_eq!(feedback.active_voicing_variation.load(Ordering::Relaxed), 1);

        // Now press C3 (48) -> should output Drop 2 voicing (lowest note 55 = G3)
        let bind_ev = [InMidiEvent {
            timing: 0,
            is_note_on: true,
            channel: 0,
            note: 48,
            velocity: 0.8,
        }];
        engine.process_block(
            &plan,
            transport,
            &bind_ev,
            &mut out_midi,
            &mut left,
            &mut right,
            false,
            0.5,
            false,
            &feedback,
        );
        let notes: Vec<u8> = out_midi.as_slice().iter().map(|e| e.note).collect();
        assert_eq!(notes, vec![55, 60, 64, 71]);
    }
}
