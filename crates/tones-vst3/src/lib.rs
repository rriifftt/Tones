pub mod chord_packs;
pub mod editor;
pub mod params;
pub mod project_state;
pub mod rt_engine;
pub mod sync;

use std::num::NonZeroU32;
use std::sync::Arc;

use nih_plug::prelude::*;

use crate::params::TonesParams;
use crate::rt_engine::voice_mgr::FixedMidiOutBuffer;
use crate::rt_engine::{InMidiEvent, RealtimeEngine, RtTransportSnapshot};
use crate::sync::{AtomicFeedback, LockFreeTripleBuffer};

const MAX_INCOMING_MIDI: usize = 256;

pub struct Tones {
    params: Arc<TonesParams>,
    triple_buffer: Arc<LockFreeTripleBuffer>,
    feedback: Arc<AtomicFeedback>,
    engine: RealtimeEngine,
    in_midi_scratch: [InMidiEvent; MAX_INCOMING_MIDI],
    out_midi_scratch: FixedMidiOutBuffer,
    sample_rate: f32,
}

impl Default for Tones {
    fn default() -> Self {
        let triple_buffer = Arc::new(LockFreeTripleBuffer::default());
        let params = Arc::new(TonesParams::new(triple_buffer.clone()));
        Self {
            params,
            triple_buffer,
            feedback: Arc::new(AtomicFeedback::default()),
            engine: RealtimeEngine::default(),
            in_midi_scratch: [InMidiEvent {
                timing: 0,
                is_note_on: false,
                channel: 0,
                note: 0,
                velocity: 0.0,
            }; MAX_INCOMING_MIDI],
            out_midi_scratch: FixedMidiOutBuffer::new(),
            sample_rate: 44_100.0,
        }
    }
}

impl Plugin for Tones {
    const NAME: &'static str = "Tones";
    const VENDOR: &'static str = "Tones Audio";
    const URL: &'static str = "https://github.com/tones-audio/tones";
    const EMAIL: &'static str = "dev@tones.local";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    // 2ch stereo output ensures full VST3 MIDI routing compatibility in Ableton Live & major DAWs,
    // and carries the optional lightweight Preview Synth signal (zero-cleared when preview is OFF).
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: None,
        main_output_channels: NonZeroU32::new(2),
        aux_input_ports: &[],
        aux_output_ports: &[],
        names: PortNames::const_default(),
    }];

    const MIDI_INPUT: MidiConfig = MidiConfig::MidiCCs;
    const MIDI_OUTPUT: MidiConfig = MidiConfig::MidiCCs;
    const SAMPLE_ACCURATE_AUTOMATION: bool = true;

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        editor::create(self.params.clone(), self.feedback.clone())
    }

    fn initialize(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        context: &mut impl InitContext<Self>,
    ) -> bool {
        self.sample_rate = buffer_config.sample_rate;
        self.engine.reset(self.sample_rate);
        context.set_latency_samples(0);
        true
    }

    fn reset(&mut self) {
        self.engine.reset(self.sample_rate);
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let num_samples = buffer.samples();
        let transport_raw = context.transport();
        let transport = RtTransportSnapshot {
            playing: transport_raw.playing,
            tempo_bpm: transport_raw.tempo.unwrap_or(120.0),
            pos_beats: transport_raw.pos_beats().unwrap_or(0.0),
            sample_rate: self.sample_rate,
            num_samples,
        };

        // Drain incoming MIDI events into fixed stack/inline scratch array (zero allocations)
        let mut in_count = 0usize;
        while let Some(ev) = context.next_event() {
            match ev {
                NoteEvent::NoteOn {
                    timing,
                    channel,
                    note,
                    velocity,
                    ..
                } => {
                    if in_count < MAX_INCOMING_MIDI {
                        self.in_midi_scratch[in_count] = InMidiEvent {
                            timing,
                            is_note_on: true,
                            channel,
                            note,
                            velocity,
                        };
                        in_count += 1;
                    }
                }
                NoteEvent::NoteOff {
                    timing,
                    channel,
                    note,
                    velocity,
                    ..
                } => {
                    if in_count < MAX_INCOMING_MIDI {
                        self.in_midi_scratch[in_count] = InMidiEvent {
                            timing,
                            is_note_on: false,
                            channel,
                            note,
                            velocity,
                        };
                        in_count += 1;
                    }
                }
                // Forward MIDI CC and other pass-through events directly
                other => {
                    context.send_event(other);
                }
            }
        }

        let plan = self.triple_buffer.read_latest();
        let preview_enabled = self.params.preview_enabled.value();
        let preview_gain = self.params.preview_gain.value();
        let timeline_sync = self.params.timeline_sync.value();

        let channels = buffer.as_slice();
        if channels.len() >= 2 {
            let (left_slice, rest) = channels.split_at_mut(1);
            let left = &mut left_slice[0][..num_samples];
            let right = &mut rest[0][..num_samples];
            self.engine.process_block(
                plan,
                transport,
                &self.in_midi_scratch[..in_count],
                &mut self.out_midi_scratch,
                left,
                right,
                preview_enabled,
                preview_gain,
                timeline_sync,
                &self.feedback,
            );
        }

        // Emit generated NoteOn / NoteOff events to the DAW
        for out_ev in self.out_midi_scratch.as_slice() {
            if out_ev.is_note_on {
                context.send_event(NoteEvent::NoteOn {
                    timing: out_ev.timing,
                    voice_id: None,
                    channel: out_ev.channel,
                    note: out_ev.note,
                    velocity: out_ev.velocity,
                });
            } else {
                context.send_event(NoteEvent::NoteOff {
                    timing: out_ev.timing,
                    voice_id: None,
                    channel: out_ev.channel,
                    note: out_ev.note,
                    velocity: 0.0,
                });
            }
        }

        ProcessStatus::Normal
    }
}

impl Vst3Plugin for Tones {
    const VST3_CLASS_ID: [u8; 16] = *b"TonesChordVst301";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Instrument, Vst3SubCategory::Tools];
}

// VST3-only export (Standalone mode intentionally omitted per Spec.md / Design.md).
nih_export_vst3!(Tones);
