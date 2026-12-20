pub const MAX_ACTIVE_VOICES: usize = 64;
pub const MAX_BLOCK_OUT_EVENTS: usize = 512;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum VoiceSource {
    None,
    Audition,
    Timeline,
    MidiBind(u8),
    PassThrough(u8),
}

#[derive(Copy, Clone, Debug)]
pub struct OutMidiEvent {
    pub timing: u32,
    pub is_note_on: bool,
    pub channel: u8,
    pub note: u8,
    pub velocity: f32,
}

impl Default for OutMidiEvent {
    fn default() -> Self {
        Self {
            timing: 0,
            is_note_on: false,
            channel: 0,
            note: 0,
            velocity: 0.0,
        }
    }
}

/// Fixed-capacity stack/inline MIDI output buffer (zero heap allocations).
pub struct FixedMidiOutBuffer {
    events: [OutMidiEvent; MAX_BLOCK_OUT_EVENTS],
    len: usize,
}

impl Default for FixedMidiOutBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl FixedMidiOutBuffer {
    pub const fn new() -> Self {
        Self {
            events: [OutMidiEvent {
                timing: 0,
                is_note_on: false,
                channel: 0,
                note: 0,
                velocity: 0.0,
            }; MAX_BLOCK_OUT_EVENTS],
            len: 0,
        }
    }

    pub fn clear(&mut self) {
        self.len = 0;
    }

    pub fn push(&mut self, ev: OutMidiEvent) {
        if self.len < MAX_BLOCK_OUT_EVENTS {
            self.events[self.len] = ev;
            self.len += 1;
        }
    }

    pub fn as_slice(&self) -> &[OutMidiEvent] {
        &self.events[..self.len]
    }
}

#[derive(Copy, Clone)]
struct ActiveEntry {
    active: bool,
    channel: u8,
    note: u8,
    source: VoiceSource,
    /// For Timeline notes, the beat position at which this note must release.
    end_beats: f64,
}

impl Default for ActiveEntry {
    fn default() -> Self {
        Self {
            active: false,
            channel: 0,
            note: 0,
            source: VoiceSource::None,
            end_beats: 0.0,
        }
    }
}

/// Fixed-size active voice tracker preventing hanging notes across all playback sources.
pub struct ActiveVoiceTracker {
    entries: [ActiveEntry; MAX_ACTIVE_VOICES],
}

impl Default for ActiveVoiceTracker {
    fn default() -> Self {
        Self {
            entries: [ActiveEntry::default(); MAX_ACTIVE_VOICES],
        }
    }
}

impl ActiveVoiceTracker {
    pub fn note_on(
        &mut self,
        timing: u32,
        channel: u8,
        note: u8,
        velocity: f32,
        source: VoiceSource,
        end_beats: f64,
        out: &mut FixedMidiOutBuffer,
    ) {
        // If the same (channel, note) is already active, send NoteOff first to avoid overlap hangs.
        for e in &mut self.entries {
            if e.active && e.channel == channel && e.note == note {
                out.push(OutMidiEvent {
                    timing,
                    is_note_on: false,
                    channel,
                    note,
                    velocity: 0.0,
                });
                e.active = false;
            }
        }

        // Insert into first free slot
        for e in &mut self.entries {
            if !e.active {
                *e = ActiveEntry {
                    active: true,
                    channel,
                    note,
                    source,
                    end_beats,
                };
                out.push(OutMidiEvent {
                    timing,
                    is_note_on: true,
                    channel,
                    note,
                    velocity,
                });
                return;
            }
        }
    }

    pub fn release_by_source(
        &mut self,
        timing: u32,
        source: VoiceSource,
        out: &mut FixedMidiOutBuffer,
    ) {
        for e in &mut self.entries {
            if e.active && e.source == source {
                out.push(OutMidiEvent {
                    timing,
                    is_note_on: false,
                    channel: e.channel,
                    note: e.note,
                    velocity: 0.0,
                });
                e.active = false;
            }
        }
    }

    pub fn release_expired_timeline(
        &mut self,
        timing: u32,
        current_loop_beats: f64,
        out: &mut FixedMidiOutBuffer,
    ) {
        for e in &mut self.entries {
            if e.active && e.source == VoiceSource::Timeline && current_loop_beats >= e.end_beats {
                out.push(OutMidiEvent {
                    timing,
                    is_note_on: false,
                    channel: e.channel,
                    note: e.note,
                    velocity: 0.0,
                });
                e.active = false;
            }
        }
    }

    pub fn release_all(&mut self, timing: u32, out: &mut FixedMidiOutBuffer) {
        for e in &mut self.entries {
            if e.active {
                out.push(OutMidiEvent {
                    timing,
                    is_note_on: false,
                    channel: e.channel,
                    note: e.note,
                    velocity: 0.0,
                });
                e.active = false;
            }
        }
    }

    pub fn active_note_mask(&self) -> u128 {
        let mut mask = 0u128;
        for e in &self.entries {
            if e.active && e.note < 128 {
                mask |= 1u128 << e.note;
            }
        }
        mask
    }
}
