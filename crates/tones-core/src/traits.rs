use std::path::PathBuf;

use crate::theory::{
    BeatRange, ChordSpec, ChordSuggestion, DetectionResult, ExportError, ScaleSpec,
    ScheduledMidiNote, SuggestionContext, TrackRole, VoicedChord, VoicingParams,
};

/// 1. Chord suggestion plugin trait (Core / Must-have).
pub trait SuggestionPlugin: Send + Sync {
    fn id(&self) -> &'static str;
    fn category_label(&self) -> &'static str;
    fn suggest(&self, ctx: &SuggestionContext, out: &mut Vec<ChordSuggestion>);
}

/// 2. Voicing transformation plugin trait.
pub trait VoicingPlugin: Send + Sync {
    fn id(&self) -> &'static str;
    fn display_name(&self) -> &'static str;
    fn apply_voicing(
        &self,
        chord: &ChordSpec,
        prev_voicing: Option<&VoicedChord>,
        params: &VoicingParams,
    ) -> VoicedChord;
}

/// 3. Motion / performance generator plugin trait.
pub trait MotionPlugin: Send + Sync {
    fn id(&self) -> &'static str;
    fn display_name(&self) -> &'static str;
    fn target_role(&self) -> TrackRole;
    fn render_events(
        &self,
        voiced: &VoicedChord,
        block_timing: BeatRange,
        scale: Option<&ScaleSpec>,
        out: &mut Vec<ScheduledMidiNote>,
    );
}

/// 4. Input chord / scale detection plugin trait (Phase 2+ MIDI / Phase 4 Audio).
pub trait DetectorPlugin: Send + Sync {
    fn id(&self) -> &'static str;
    fn analyze_chroma(&self, active_notes_mask: u128, bass_note: Option<u8>) -> DetectionResult;
}

/// 5. MIDI export destination sink trait (Core / Must-have).
pub trait MidiExportSink {
    fn export_smf(&self, filename_stem: &str, smf_bytes: &[u8]) -> Result<PathBuf, ExportError>;
}

/// Default Phase 1 MotionPlugin: outputs sustained block chords across the full beat range.
pub struct BlockChordMotion;

impl MotionPlugin for BlockChordMotion {
    fn id(&self) -> &'static str {
        "motion.block_chord"
    }

    fn display_name(&self) -> &'static str {
        "Block Chords"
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
        for i in 0..voiced.note_count as usize {
            out.push(ScheduledMidiNote {
                start_beats: block_timing.start_beats,
                duration_beats: dur,
                note: voiced.notes[i],
                velocity: voiced.velocities[i],
                channel: voiced.channels[i],
            });
        }
    }
}
