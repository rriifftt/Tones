use serde::{Deserialize, Serialize};
use tones_core::{
    BeatRange, FeatureRegistry, MotionPlugin, ScaleSpec, ScheduledMidiNote, TrackRole, VoicedChord,
};

pub const ID_ARP_UP_16TH: &str = "motion.arp_up_16th";
pub const ID_ARP_UP_8TH: &str = "motion.arp_up_8th";
pub const ID_ARP_DOWN_16TH: &str = "motion.arp_down_16th";
pub const ID_ARP_UP_DOWN_8TH: &str = "motion.arp_up_down_8th";
pub const ID_STRUM_DOWN: &str = "motion.strum_down";
pub const ID_STRUM_UP_DOWN: &str = "motion.strum_up_down";
pub const ID_BASS_ROOT_FIFTH: &str = "motion.bass_root_fifth";
pub const ID_BASS_WALKING: &str = "motion.bass_walking";
pub const ID_BASS_OCTAVE_PULSE: &str = "motion.bass_octave_pulse";
pub const ID_MELODY_TOP_LINE: &str = "motion.melody_top_line";
pub const ID_PATTERN_HOUSE_STAB: &str = "motion.pattern_house_stab";
pub const ID_PATTERN_SYNCOPATED_KEYS: &str = "motion.pattern_syncopated_keys";

/// Registers all Phase 3 motion plugins into the registry.
pub fn register_default_motions(registry: &mut FeatureRegistry) {
    registry.register_motion(Box::new(ArpMotion::new(
        ID_ARP_UP_16TH,
        "Arp Up (1/16)",
        ArpDirection::Up,
        0.25,
        0.85,
    )));
    registry.register_motion(Box::new(ArpMotion::new(
        ID_ARP_UP_8TH,
        "Arp Up (1/8)",
        ArpDirection::Up,
        0.5,
        0.9,
    )));
    registry.register_motion(Box::new(ArpMotion::new(
        ID_ARP_DOWN_16TH,
        "Arp Down (1/16)",
        ArpDirection::Down,
        0.25,
        0.85,
    )));
    registry.register_motion(Box::new(ArpMotion::new(
        ID_ARP_UP_DOWN_8TH,
        "Arp Up-Down (1/8)",
        ArpDirection::UpDown,
        0.5,
        0.9,
    )));
    registry.register_motion(Box::new(StrumMotion::new(
        ID_STRUM_DOWN,
        "Strum Down",
        StrumStyle::DownOnly,
    )));
    registry.register_motion(Box::new(StrumMotion::new(
        ID_STRUM_UP_DOWN,
        "Strum Guitar Pattern",
        StrumStyle::GuitarUpDown,
    )));
    registry.register_motion(Box::new(BassFollowMotion::new(
        ID_BASS_ROOT_FIFTH,
        "Bass Root-Fifth",
        BassStyle::RootFifth,
    )));
    registry.register_motion(Box::new(BassFollowMotion::new(
        ID_BASS_WALKING,
        "Bass Walking 1/4",
        BassStyle::Walking,
    )));
    registry.register_motion(Box::new(BassFollowMotion::new(
        ID_BASS_OCTAVE_PULSE,
        "Bass Octave 1/8",
        BassStyle::OctavePulse,
    )));
    registry.register_motion(Box::new(MelodyFollowMotion));

    if let Ok(p) = JsonPatternMotion::from_json(
        ID_PATTERN_HOUSE_STAB,
        "Pattern: House Chords (JSON)",
        BUILTIN_PATTERN_HOUSE_STAB,
    ) {
        registry.register_motion(Box::new(p));
    }
    if let Ok(p) = JsonPatternMotion::from_json(
        ID_PATTERN_SYNCOPATED_KEYS,
        "Pattern: Syncopated Keys (JSON)",
        BUILTIN_PATTERN_SYNCOPATED_KEYS,
    ) {
        registry.register_motion(Box::new(p));
    }
}

/// Helper: places a pitch class into a bass octave range `[36..=47]` (C2..B2).
fn bass_note_for_pc(pc: u8) -> u8 {
    36 + (pc % 12)
}

/// Helper: resolves the chord's bass pitch class (slash bass if present, else chord root).
fn effective_bass_pc(voiced: &VoicedChord) -> u8 {
    voiced
        .spec
        .bass
        .unwrap_or(voiced.spec.root)
        .as_u8()
}

/// Direction for arpeggiator motion plugins.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ArpDirection {
    Up,
    Down,
    UpDown,
}

/// Arpeggiator MotionPlugin generating rhythmic note sequences from voiced chord tones.
pub struct ArpMotion {
    id: &'static str,
    name: &'static str,
    direction: ArpDirection,
    step_beats: f64,
    gate_ratio: f64,
}

impl ArpMotion {
    pub const fn new(
        id: &'static str,
        name: &'static str,
        direction: ArpDirection,
        step_beats: f64,
        gate_ratio: f64,
    ) -> Self {
        Self {
            id,
            name,
            direction,
            step_beats,
            gate_ratio,
        }
    }
}

impl MotionPlugin for ArpMotion {
    fn id(&self) -> &'static str {
        self.id
    }

    fn display_name(&self) -> &'static str {
        self.name
    }

    fn target_role(&self) -> TrackRole {
        TrackRole::Arp
    }

    fn render_events(
        &self,
        voiced: &VoicedChord,
        block_timing: BeatRange,
        _scale: Option<&ScaleSpec>,
        out: &mut Vec<ScheduledMidiNote>,
    ) {
        let dur = block_timing.duration();
        let notes = voiced.notes_slice();
        if dur <= 0.0 || notes.is_empty() {
            return;
        }

        // Build traversal order from sorted chord notes
        let mut seq: Vec<usize> = match self.direction {
            ArpDirection::Up => (0..notes.len()).collect(),
            ArpDirection::Down => (0..notes.len()).rev().collect(),
            ArpDirection::UpDown => {
                let mut v: Vec<usize> = (0..notes.len()).collect();
                if notes.len() > 2 {
                    for i in (1..notes.len() - 1).rev() {
                        v.push(i);
                    }
                }
                v
            }
        };
        if seq.is_empty() {
            seq.push(0);
        }

        let step = self.step_beats.max(0.0625);
        let mut cursor = 0.0f64;
        let mut step_idx = 0usize;

        while cursor + 1e-6 < dur {
            let note_idx = seq[step_idx % seq.len()];
            let remaining = dur - cursor;
            let note_dur = (step * self.gate_ratio).min(remaining).max(0.05);
            // Subtle metric accent on downbeats
            let accent = if step_idx % 4 == 0 { 1.0 } else { 0.86 };
            let vel = ((voiced.velocities[note_idx] as f32) * accent)
                .round()
                .clamp(1.0, 127.0) as u8;

            out.push(ScheduledMidiNote {
                start_beats: block_timing.start_beats + cursor,
                duration_beats: note_dur,
                note: notes[note_idx],
                velocity: vel,
                channel: voiced.channels[note_idx],
            });

            cursor += step;
            step_idx += 1;
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum StrumStyle {
    DownOnly,
    GuitarUpDown,
}

/// Strum MotionPlugin offsetting chord notes sequentially like a guitar or harp strum.
pub struct StrumMotion {
    id: &'static str,
    name: &'static str,
    style: StrumStyle,
}

impl StrumMotion {
    pub const fn new(id: &'static str, name: &'static str, style: StrumStyle) -> Self {
        Self { id, name, style }
    }

    fn emit_single_strum(
        voiced: &VoicedChord,
        strum_start: f64,
        strum_end: f64,
        upstroke: bool,
        vel_scale: f32,
        out: &mut Vec<ScheduledMidiNote>,
    ) {
        let notes = voiced.notes_slice();
        if notes.is_empty() || strum_end <= strum_start {
            return;
        }
        let spread = 0.045_f64.min((strum_end - strum_start) / (notes.len().max(1) as f64 * 2.0));
        let count = notes.len();

        for order in 0..count {
            let idx = if upstroke { count - 1 - order } else { order };
            let start = strum_start + (order as f64 * spread);
            if start >= strum_end - 0.02 {
                continue;
            }
            let dur = (strum_end - start).max(0.05);
            let taper = 1.0 - (order as f32 * 0.03);
            let vel = ((voiced.velocities[idx] as f32) * vel_scale * taper)
                .round()
                .clamp(1.0, 127.0) as u8;

            out.push(ScheduledMidiNote {
                start_beats: start,
                duration_beats: dur,
                note: notes[idx],
                velocity: vel,
                channel: voiced.channels[idx],
            });
        }
    }
}

impl MotionPlugin for StrumMotion {
    fn id(&self) -> &'static str {
        self.id
    }

    fn display_name(&self) -> &'static str {
        self.name
    }

    fn target_role(&self) -> TrackRole {
        TrackRole::Chord
    }

    fn render_events(
        &self,
        voiced: &VoicedChord,
        block_timing: BeatRange,
        _scale: Option<&ScaleSpec>,
        out: &mut Vec<ScheduledMidiNote>,
    ) {
        let dur = block_timing.duration();
        if dur <= 0.0 || voiced.is_empty() {
            return;
        }

        match self.style {
            StrumStyle::DownOnly => {
                Self::emit_single_strum(
                    voiced,
                    block_timing.start_beats,
                    block_timing.end_beats,
                    false,
                    1.0,
                    out,
                );
            }
            StrumStyle::GuitarUpDown => {
                // Classic pop/folk pattern within each 4-beat bar: D (0.0), D (1.5), U (2.5), D (3.0), U (3.5)
                let hits: &[(f64, bool, f32)] = &[
                    (0.0, false, 1.00),
                    (1.5, false, 0.85),
                    (2.5, true, 0.78),
                    (3.0, false, 0.90),
                    (3.5, true, 0.75),
                ];

                let mut bar_offset = 0.0f64;
                while bar_offset + 1e-6 < dur {
                    let bar_end = (bar_offset + 4.0).min(dur);
                    for (i, &(hit_beat, upstroke, vel_scale)) in hits.iter().enumerate() {
                        if hit_beat >= bar_end - bar_offset - 1e-6 {
                            break;
                        }
                        let next_beat = hits
                            .get(i + 1)
                            .map(|h| h.0)
                            .unwrap_or(4.0)
                            .min(bar_end - bar_offset);
                        let abs_start = block_timing.start_beats + bar_offset + hit_beat;
                        let abs_end = block_timing.start_beats + bar_offset + next_beat;
                        Self::emit_single_strum(voiced, abs_start, abs_end, upstroke, vel_scale, out);
                    }
                    bar_offset += 4.0;
                }
            }
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum BassStyle {
    RootFifth,
    Walking,
    OctavePulse,
}

/// Bass Follow MotionPlugin generating chord-tracking basslines in the low register (C2..B3).
pub struct BassFollowMotion {
    id: &'static str,
    name: &'static str,
    style: BassStyle,
}

impl BassFollowMotion {
    pub const fn new(id: &'static str, name: &'static str, style: BassStyle) -> Self {
        Self { id, name, style }
    }
}

impl MotionPlugin for BassFollowMotion {
    fn id(&self) -> &'static str {
        self.id
    }

    fn display_name(&self) -> &'static str {
        self.name
    }

    fn target_role(&self) -> TrackRole {
        TrackRole::Bass
    }

    fn render_events(
        &self,
        voiced: &VoicedChord,
        block_timing: BeatRange,
        scale: Option<&ScaleSpec>,
        out: &mut Vec<ScheduledMidiNote>,
    ) {
        let dur = block_timing.duration();
        if dur <= 0.0 {
            return;
        }

        let bass_pc = effective_bass_pc(voiced);
        let root_note = bass_note_for_pc(bass_pc);
        let intervals = voiced.spec.quality.intervals();
        let third_iv = intervals.get(1).copied().unwrap_or(4);
        let fifth_iv = intervals.get(2).copied().unwrap_or(7);
        let seventh_iv = intervals.get(3).copied().unwrap_or(12);

        let third_note = root_note.saturating_add(third_iv % 12);
        let fifth_note = root_note.saturating_add(fifth_iv % 12);
        let mut approach_note = root_note.saturating_add(seventh_iv % 12);
        if let Some(sc) = scale {
            // Prefer a diatonic passing tone a whole/half step below the octave if available
            let below_oct = root_note + 10;
            if sc.contains_pc(tones_core::PitchClass::from_u8(below_oct % 12)) {
                approach_note = below_oct;
            }
        }

        let base_vel = voiced.velocities.first().copied().unwrap_or(100);
        let ch = voiced.channels.first().copied().unwrap_or(0);

        match self.style {
            BassStyle::RootFifth => {
                // Alternating root & fifth every 2 beats (or 1 beat if block <= 2 beats)
                let step: f64 = if dur <= 2.0 { 1.0 } else { 2.0 };
                let mut cursor = 0.0f64;
                let mut idx = 0usize;
                while cursor + 1e-6 < dur {
                    let note = if idx % 2 == 0 { root_note } else { fifth_note };
                    let note_dur = (step * 0.92).min(dur - cursor).max(0.1);
                    let vel = if idx % 2 == 0 {
                        base_vel
                    } else {
                        ((base_vel as f32) * 0.88).round().clamp(1.0, 127.0) as u8
                    };
                    out.push(ScheduledMidiNote {
                        start_beats: block_timing.start_beats + cursor,
                        duration_beats: note_dur,
                        note,
                        velocity: vel,
                        channel: ch,
                    });
                    cursor += step;
                    idx += 1;
                }
            }
            BassStyle::Walking => {
                // Quarter-note walking bass: Root -> 3rd -> 5th -> 7th/Approach
                let pattern = [root_note, third_note, fifth_note, approach_note];
                let mut cursor = 0.0f64;
                let mut idx = 0usize;
                while cursor + 1e-6 < dur {
                    let note = pattern[idx % pattern.len()];
                    let note_dur = 0.90_f64.min(dur - cursor).max(0.1);
                    let vel = if idx % 4 == 0 {
                        base_vel
                    } else {
                        ((base_vel as f32) * 0.86).round().clamp(1.0, 127.0) as u8
                    };
                    out.push(ScheduledMidiNote {
                        start_beats: block_timing.start_beats + cursor,
                        duration_beats: note_dur,
                        note,
                        velocity: vel,
                        channel: ch,
                    });
                    cursor += 1.0;
                    idx += 1;
                }
            }
            BassStyle::OctavePulse => {
                // Driving 8th-note root / octave bassline
                let mut cursor = 0.0f64;
                let mut idx = 0usize;
                while cursor + 1e-6 < dur {
                    let note = if idx % 2 == 0 {
                        root_note
                    } else {
                        (root_note + 12).min(127)
                    };
                    let note_dur = 0.42_f64.min(dur - cursor).max(0.08);
                    let vel = if idx % 2 == 0 {
                        base_vel
                    } else {
                        ((base_vel as f32) * 0.82).round().clamp(1.0, 127.0) as u8
                    };
                    out.push(ScheduledMidiNote {
                        start_beats: block_timing.start_beats + cursor,
                        duration_beats: note_dur,
                        note,
                        velocity: vel,
                        channel: ch,
                    });
                    cursor += 0.5;
                    idx += 1;
                }
            }
        }
    }
}

/// Melody Follow MotionPlugin generating an upper-register melodic motif derived from chord & scale tones.
pub struct MelodyFollowMotion;

impl MotionPlugin for MelodyFollowMotion {
    fn id(&self) -> &'static str {
        ID_MELODY_TOP_LINE
    }

    fn display_name(&self) -> &'static str {
        "Melody Top-Line"
    }

    fn target_role(&self) -> TrackRole {
        TrackRole::Melody
    }

    fn render_events(
        &self,
        voiced: &VoicedChord,
        block_timing: BeatRange,
        scale: Option<&ScaleSpec>,
        out: &mut Vec<ScheduledMidiNote>,
    ) {
        let dur = block_timing.duration();
        let notes = voiced.notes_slice();
        if dur <= 0.0 || notes.is_empty() {
            return;
        }

        // Lift top chord tones into melody register (C5..C6)
        let mut top = notes[notes.len() - 1];
        while top < 72 {
            top = top.saturating_add(12);
        }
        let mut second = notes[notes.len().saturating_sub(2)];
        while second < 69 {
            second = second.saturating_add(12);
        }

        // Compute an upper neighbor tone in scale if available
        let neighbor = if let Some(sc) = scale {
            let up2 = (top + 2).min(127);
            let up1 = (top + 1).min(127);
            if sc.contains_pc(tones_core::PitchClass::from_u8(up2 % 12)) {
                up2
            } else if sc.contains_pc(tones_core::PitchClass::from_u8(up1 % 12)) {
                up1
            } else {
                top
            }
        } else {
            (top + 2).min(127)
        };

        let motif: &[(f64, f64, u8, f32)] = &[
            (0.0, 1.25, top, 0.95),
            (1.5, 0.5, neighbor, 0.85),
            (2.0, 1.0, top, 0.90),
            (3.0, 0.85, second, 0.82),
        ];

        let base_vel = voiced.velocities.first().copied().unwrap_or(96);
        let ch = voiced.channels.first().copied().unwrap_or(0);

        let mut bar = 0.0f64;
        while bar + 1e-6 < dur {
            for &(offset, len, pitch, vel_scale) in motif {
                let rel_start = bar + offset;
                if rel_start + 1e-6 >= dur {
                    break;
                }
                let clipped_len = len.min(dur - rel_start).max(0.1);
                let vel = ((base_vel as f32) * vel_scale)
                    .round()
                    .clamp(1.0, 127.0) as u8;
                out.push(ScheduledMidiNote {
                    start_beats: block_timing.start_beats + rel_start,
                    duration_beats: clipped_len,
                    note: pitch.min(127),
                    velocity: vel,
                    channel: ch,
                });
            }
            bar += 4.0;
        }
    }
}

/// Serializable JSON pattern step for data-driven Motion playback.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JsonPatternStep {
    /// Start offset in beats within one pattern loop cycle.
    pub beat: f64,
    /// Note duration in beats.
    pub duration: f64,
    /// `None` = play full chord; `Some(i)` = play i-th voiced note (wrapping modulo note count).
    pub tone_index: Option<usize>,
    /// Optional octave shift in semitones (e.g. +12, -12).
    #[serde(default)]
    pub transpose: i8,
    /// Velocity multiplier (e.g. 0.5..=1.2).
    #[serde(default = "default_vel_scale")]
    pub velocity_scale: f32,
}

fn default_vel_scale() -> f32 {
    1.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JsonMotionPatternSpec {
    pub role: TrackRole,
    pub loop_beats: f64,
    pub steps: Vec<JsonPatternStep>,
}

/// Data-driven JSON pattern playback MotionPlugin (Phase 3).
pub struct JsonPatternMotion {
    id: &'static str,
    name: &'static str,
    spec: JsonMotionPatternSpec,
}

impl JsonPatternMotion {
    pub fn from_json(
        id: &'static str,
        name: &'static str,
        json: &str,
    ) -> Result<Self, serde_json::Error> {
        let spec: JsonMotionPatternSpec = serde_json::from_str(json)?;
        Ok(Self { id, name, spec })
    }
}

impl MotionPlugin for JsonPatternMotion {
    fn id(&self) -> &'static str {
        self.id
    }

    fn display_name(&self) -> &'static str {
        self.name
    }

    fn target_role(&self) -> TrackRole {
        self.spec.role
    }

    fn render_events(
        &self,
        voiced: &VoicedChord,
        block_timing: BeatRange,
        _scale: Option<&ScaleSpec>,
        out: &mut Vec<ScheduledMidiNote>,
    ) {
        let dur = block_timing.duration();
        let notes = voiced.notes_slice();
        if dur <= 0.0 || notes.is_empty() {
            return;
        }

        let loop_len = self.spec.loop_beats.max(0.5);
        let mut cycle = 0.0f64;

        while cycle + 1e-6 < dur {
            for step in &self.spec.steps {
                let rel_start = cycle + step.beat.max(0.0);
                if rel_start + 1e-6 >= dur {
                    continue;
                }
                let note_dur = step.duration.max(0.05).min(dur - rel_start);
                match step.tone_index {
                    None => {
                        for (i, &n) in notes.iter().enumerate() {
                            let shifted = (n as i16 + step.transpose as i16).clamp(0, 127) as u8;
                            let vel = ((voiced.velocities[i] as f32) * step.velocity_scale)
                                .round()
                                .clamp(1.0, 127.0) as u8;
                            out.push(ScheduledMidiNote {
                                start_beats: block_timing.start_beats + rel_start,
                                duration_beats: note_dur,
                                note: shifted,
                                velocity: vel,
                                channel: voiced.channels[i],
                            });
                        }
                    }
                    Some(t_idx) => {
                        let i = t_idx % notes.len();
                        let shifted = (notes[i] as i16 + step.transpose as i16).clamp(0, 127) as u8;
                        let vel = ((voiced.velocities[i] as f32) * step.velocity_scale)
                            .round()
                            .clamp(1.0, 127.0) as u8;
                        out.push(ScheduledMidiNote {
                            start_beats: block_timing.start_beats + rel_start,
                            duration_beats: note_dur,
                            note: shifted,
                            velocity: vel,
                            channel: voiced.channels[i],
                        });
                    }
                }
            }
            cycle += loop_len;
        }
    }
}

pub const BUILTIN_PATTERN_HOUSE_STAB: &str = r#"{
  "role": "Chord",
  "loop_beats": 4.0,
  "steps": [
    { "beat": 0.0,  "duration": 0.5,  "tone_index": null, "velocity_scale": 1.0 },
    { "beat": 0.75, "duration": 0.5,  "tone_index": null, "velocity_scale": 0.85 },
    { "beat": 1.5,  "duration": 0.75, "tone_index": null, "velocity_scale": 0.92 },
    { "beat": 2.75, "duration": 0.5,  "tone_index": null, "velocity_scale": 0.82 },
    { "beat": 3.5,  "duration": 0.4,  "tone_index": null, "velocity_scale": 0.88 }
  ]
}"#;

pub const BUILTIN_PATTERN_SYNCOPATED_KEYS: &str = r#"{
  "role": "Chord",
  "loop_beats": 4.0,
  "steps": [
    { "beat": 0.0, "duration": 1.25, "tone_index": null, "velocity_scale": 0.95 },
    { "beat": 1.5, "duration": 0.45, "tone_index": 0,    "velocity_scale": 0.85 },
    { "beat": 2.0, "duration": 0.75, "tone_index": null, "velocity_scale": 0.90 },
    { "beat": 3.0, "duration": 0.45, "tone_index": 2,    "velocity_scale": 0.82 },
    { "beat": 3.5, "duration": 0.45, "tone_index": 3,    "velocity_scale": 0.88 }
  ]
}"#;

#[cfg(test)]
mod tests {
    use super::*;
    use tones_core::{ChordQuality, ChordSpec, PitchClass, ScaleTypeId};

    fn sample_cmaj7() -> VoicedChord {
        VoicedChord::from_notes(
            ChordSpec::new(PitchClass::C, ChordQuality::Maj7),
            &[48, 60, 64, 67, 71],
            96,
        )
    }

    #[test]
    fn arp_up_16th_fills_four_beats_with_sixteen_steps() {
        let arp = ArpMotion::new(ID_ARP_UP_16TH, "Arp Up", ArpDirection::Up, 0.25, 0.85);
        let mut out = Vec::new();
        arp.render_events(
            &sample_cmaj7(),
            BeatRange {
                start_beats: 4.0,
                end_beats: 8.0,
            },
            None,
            &mut out,
        );
        assert_eq!(out.len(), 16);
        assert!((out[0].start_beats - 4.0).abs() < 1e-6);
        assert!(out.iter().all(|n| n.start_beats >= 4.0 && n.start_beats + n.duration_beats <= 8.001));
    }

    #[test]
    fn strum_down_offsets_notes_in_ascending_order() {
        let strum = StrumMotion::new(ID_STRUM_DOWN, "Strum Down", StrumStyle::DownOnly);
        let mut out = Vec::new();
        strum.render_events(
            &sample_cmaj7(),
            BeatRange {
                start_beats: 0.0,
                end_beats: 4.0,
            },
            None,
            &mut out,
        );
        assert_eq!(out.len(), 5);
        for w in out.windows(2) {
            assert!(w[0].start_beats < w[1].start_beats);
            assert!(w[0].note < w[1].note);
        }
    }

    #[test]
    fn bass_walking_tracks_slash_bass_in_low_register() {
        let bass = BassFollowMotion::new(ID_BASS_WALKING, "Walking", BassStyle::Walking);
        let cmaj7_over_e = VoicedChord::from_notes(
            ChordSpec::new(PitchClass::C, ChordQuality::Maj7).with_bass(PitchClass::E),
            &[52, 60, 64, 67, 71],
            100,
        );
        let scale = ScaleSpec::new(PitchClass::C, ScaleTypeId::Major);
        let mut out = Vec::new();
        bass.render_events(
            &cmaj7_over_e,
            BeatRange {
                start_beats: 0.0,
                end_beats: 4.0,
            },
            Some(&scale),
            &mut out,
        );
        assert_eq!(out.len(), 4);
        // First note must be E2 (40)
        assert_eq!(out[0].note, 40);
        assert!(out.iter().all(|n| n.note >= 36 && n.note <= 59));
    }

    #[test]
    fn json_patterns_parse_and_render_events() {
        let mut reg = FeatureRegistry::new();
        register_default_motions(&mut reg);
        assert!(reg.motion_plugins().len() >= 12);

        let pat = reg
            .find_motion(ID_PATTERN_HOUSE_STAB)
            .expect("house pattern should be registered");
        let mut out = Vec::new();
        pat.render_events(
            &sample_cmaj7(),
            BeatRange {
                start_beats: 0.0,
                end_beats: 4.0,
            },
            None,
            &mut out,
        );
        // 5 chord stabs * 5 notes = 25 scheduled notes
        assert_eq!(out.len(), 25);
    }
}
