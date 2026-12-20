use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};

use tones_core::VoicedChord;

pub const MAX_CHORD_SLOTS: usize = 64;
pub const MAX_COMPILED_EVENTS: usize = 2048;
pub const NUM_BIND_KEYS: usize = 128;
pub const MAX_KEYSWITCH_VARIATIONS: usize = 6;

/// Pre-compiled beat-timed note event for lock-free audio thread timeline playback.
#[repr(C)]
#[derive(Copy, Clone, Debug, Default)]
pub struct CompiledBeatEvent {
    pub start_beats: f64,
    pub end_beats: f64,
    pub note: u8,
    pub velocity: u8,
    pub channel: u8,
    pub slot_index: u8,
}

/// Fixed-size, zero-allocation playback snapshot consumed by the real-time audio thread.
#[repr(C)]
#[derive(Copy, Clone)]
pub struct RealtimePlaybackPlan {
    pub plan_generation: u32,
    /// Maps incoming MIDI note (0..127) -> chord_palette index (0xFF = unbound / pass-through).
    pub midi_bind_map: [u8; NUM_BIND_KEYS],
    /// Maps incoming MIDI note (0..127) -> voicing variation index 0..MAX_KEYSWITCH_VARIATIONS (0xFF = not a keyswitch).
    pub keyswitch_map: [u8; NUM_BIND_KEYS],
    pub keyswitch_enabled: bool,
    pub chord_palette: [VoicedChord; MAX_CHORD_SLOTS],
    /// Pre-compiled voicing variations for real-time zero-alloc keyswitch switching.
    pub keyswitch_palettes: [[VoicedChord; MAX_CHORD_SLOTS]; MAX_KEYSWITCH_VARIATIONS],
    pub chord_count: u8,
    /// Audition chord triggered from UI clicks.
    pub audition_chord: VoicedChord,
    pub audition_trigger_seq: u32,
    pub audition_active: bool,
    /// Pre-compiled timeline events sorted by `start_beats`.
    pub timeline_events: [CompiledBeatEvent; MAX_COMPILED_EVENTS],
    pub timeline_event_count: u16,
    pub loop_length_beats: f64,
    pub timeline_sync_enabled: bool,
}

impl Default for RealtimePlaybackPlan {
    fn default() -> Self {
        Self {
            plan_generation: 0,
            midi_bind_map: [0xFF; NUM_BIND_KEYS],
            keyswitch_map: [0xFF; NUM_BIND_KEYS],
            keyswitch_enabled: false,
            chord_palette: [VoicedChord::default(); MAX_CHORD_SLOTS],
            keyswitch_palettes: [[VoicedChord::default(); MAX_CHORD_SLOTS]; MAX_KEYSWITCH_VARIATIONS],
            chord_count: 0,
            audition_chord: VoicedChord::default(),
            audition_trigger_seq: 0,
            audition_active: false,
            timeline_events: [CompiledBeatEvent::default(); MAX_COMPILED_EVENTS],
            timeline_event_count: 0,
            loop_length_beats: 16.0,
            timeline_sync_enabled: true,
        }
    }
}

const NEW_DATA_BIT: u8 = 0x80;
const IDX_MASK: u8 = 0x03;

/// Wait-free single-producer (UI thread) / single-consumer (Audio thread) Triple Buffer.
/// Guarantees zero heap allocation and zero blocking on the audio thread.
pub struct LockFreeTripleBuffer {
    slots: [UnsafeCell<RealtimePlaybackPlan>; 3],
    /// Bits 0..1 = back buffer index (0, 1, or 2), Bit 7 = new data available flag.
    back_state: AtomicU8,
    /// Producer-owned write index (only accessed by UI / state writer).
    write_idx: AtomicU8,
    /// Consumer-owned read index (only accessed by Audio thread).
    read_idx: AtomicU8,
}

// SAFETY: Access to the 3 slots is strictly partitioned at all times:
// - Producer exclusively mutates `slots[write_idx]`
// - Consumer exclusively reads `slots[read_idx]`
// - `back_state` owns the third index and swaps atomically with Acquire/Release ordering.
unsafe impl Send for LockFreeTripleBuffer {}
unsafe impl Sync for LockFreeTripleBuffer {}

impl Default for LockFreeTripleBuffer {
    fn default() -> Self {
        Self::new(RealtimePlaybackPlan::default())
    }
}

impl LockFreeTripleBuffer {
    pub fn new(initial: RealtimePlaybackPlan) -> Self {
        Self {
            slots: [
                UnsafeCell::new(initial),
                UnsafeCell::new(initial),
                UnsafeCell::new(initial),
            ],
            back_state: AtomicU8::new(1), // back = 1, no new data
            write_idx: AtomicU8::new(0),  // writer = 0
            read_idx: AtomicU8::new(2),   // reader = 2
        }
    }

    /// Called by the UI / state thread to publish a new compiled playback plan.
    pub fn publish(&self, plan: RealtimePlaybackPlan) {
        let w = (self.write_idx.load(Ordering::Relaxed) & IDX_MASK) as usize;
        // SAFETY: `w` is exclusively owned by the producer until swapped into `back_state`.
        unsafe {
            *self.slots[w].get() = plan;
        }
        let prev_back = self
            .back_state
            .swap((w as u8) | NEW_DATA_BIT, Ordering::AcqRel);
        let next_w = prev_back & IDX_MASK;
        self.write_idx.store(next_w, Ordering::Relaxed);
    }

    /// Called by the Audio thread at the start of `process()` to obtain the latest snapshot.
    /// Wait-free and zero-copy.
    pub fn read_latest(&self) -> &RealtimePlaybackPlan {
        let state = self.back_state.load(Ordering::Acquire);
        if (state & NEW_DATA_BIT) != 0 {
            let current_r = self.read_idx.load(Ordering::Relaxed) & IDX_MASK;
            let prev_back = self.back_state.swap(current_r, Ordering::AcqRel);
            let new_r = prev_back & IDX_MASK;
            self.read_idx.store(new_r, Ordering::Relaxed);
            // SAFETY: `new_r` was just swapped out of `back_state` and is now exclusively owned by consumer.
            unsafe { &*self.slots[new_r as usize].get() }
        } else {
            let r = (self.read_idx.load(Ordering::Relaxed) & IDX_MASK) as usize;
            // SAFETY: `r` is exclusively owned by consumer.
            unsafe { &*self.slots[r].get() }
        }
    }
}

/// Lock-free Audio -> UI telemetry state polled at 60fps by the GUI.
pub struct AtomicFeedback {
    active_input_lo: AtomicU64,
    active_input_hi: AtomicU64,
    active_output_lo: AtomicU64,
    active_output_hi: AtomicU64,
    pub active_slot_index: AtomicU8,
    pub active_voicing_variation: AtomicU8,
    transport_pos_beats_bits: AtomicU64,
    host_tempo_bpm_bits: AtomicU64,
    pub host_playing: AtomicBool,
}

impl Default for AtomicFeedback {
    fn default() -> Self {
        Self {
            active_input_lo: AtomicU64::new(0),
            active_input_hi: AtomicU64::new(0),
            active_output_lo: AtomicU64::new(0),
            active_output_hi: AtomicU64::new(0),
            active_slot_index: AtomicU8::new(0xFF),
            active_voicing_variation: AtomicU8::new(0),
            transport_pos_beats_bits: AtomicU64::new(0.0f64.to_bits()),
            host_tempo_bpm_bits: AtomicU64::new(120.0f64.to_bits()),
            host_playing: AtomicBool::new(false),
        }
    }
}

impl AtomicFeedback {
    pub fn set_input_mask(&self, mask: u128) {
        self.active_input_lo.store(mask as u64, Ordering::Relaxed);
        self.active_input_hi
            .store((mask >> 64) as u64, Ordering::Relaxed);
    }

    pub fn input_mask(&self) -> u128 {
        let lo = self.active_input_lo.load(Ordering::Relaxed) as u128;
        let hi = self.active_input_hi.load(Ordering::Relaxed) as u128;
        lo | (hi << 64)
    }

    pub fn set_output_mask(&self, mask: u128) {
        self.active_output_lo.store(mask as u64, Ordering::Relaxed);
        self.active_output_hi
            .store((mask >> 64) as u64, Ordering::Relaxed);
    }

    pub fn output_mask(&self) -> u128 {
        let lo = self.active_output_lo.load(Ordering::Relaxed) as u128;
        let hi = self.active_output_hi.load(Ordering::Relaxed) as u128;
        lo | (hi << 64)
    }

    pub fn set_transport_beats(&self, beats: f64) {
        self.transport_pos_beats_bits
            .store(beats.to_bits(), Ordering::Relaxed);
    }

    pub fn transport_beats(&self) -> f64 {
        f64::from_bits(self.transport_pos_beats_bits.load(Ordering::Relaxed))
    }

    pub fn set_tempo_bpm(&self, bpm: f64) {
        self.host_tempo_bpm_bits
            .store(bpm.to_bits(), Ordering::Relaxed);
    }

    pub fn tempo_bpm(&self) -> f64 {
        let v = f64::from_bits(self.host_tempo_bpm_bits.load(Ordering::Relaxed));
        if v.is_finite() && v > 10.0 {
            v
        } else {
            120.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn triple_buffer_publishes_and_reads_latest_without_blocking() {
        let tb = LockFreeTripleBuffer::default();
        assert_eq!(tb.read_latest().plan_generation, 0);

        let mut p1 = RealtimePlaybackPlan::default();
        p1.plan_generation = 42;
        p1.chord_count = 4;
        tb.publish(p1);

        let r1 = tb.read_latest();
        assert_eq!(r1.plan_generation, 42);
        assert_eq!(r1.chord_count, 4);

        // Second read without publish keeps same generation
        assert_eq!(tb.read_latest().plan_generation, 42);
    }
}
