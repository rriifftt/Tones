use crate::theory::{
    ChordSpec, ChordSuggestion, DetectionResult, SuggestionContext, VoicedChord, VoicingParams,
};
use crate::traits::{
    BlockChordMotion, DetectorPlugin, MotionPlugin, SuggestionPlugin, VoicingPlugin,
};

/// Central modular plugin registry assembling active plugins for the current phase.
pub struct FeatureRegistry {
    suggestion_plugins: Vec<Box<dyn SuggestionPlugin>>,
    voicing_plugins: Vec<Box<dyn VoicingPlugin>>,
    motion_plugins: Vec<Box<dyn MotionPlugin>>,
    detector_plugins: Vec<Box<dyn DetectorPlugin>>,
}

impl Default for FeatureRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl FeatureRegistry {
    pub fn new() -> Self {
        let mut reg = Self {
            suggestion_plugins: Vec::new(),
            voicing_plugins: Vec::new(),
            motion_plugins: Vec::new(),
            detector_plugins: Vec::new(),
        };
        reg.register_motion(Box::new(BlockChordMotion));
        reg
    }

    pub fn register_suggestion(&mut self, plugin: Box<dyn SuggestionPlugin>) {
        self.suggestion_plugins.push(plugin);
    }

    pub fn register_voicing(&mut self, plugin: Box<dyn VoicingPlugin>) {
        self.voicing_plugins.push(plugin);
    }

    pub fn register_motion(&mut self, plugin: Box<dyn MotionPlugin>) {
        self.motion_plugins.push(plugin);
    }

    pub fn register_detector(&mut self, plugin: Box<dyn DetectorPlugin>) {
        self.detector_plugins.push(plugin);
    }

    pub fn suggestion_plugins(&self) -> &[Box<dyn SuggestionPlugin>] {
        &self.suggestion_plugins
    }

    pub fn voicing_plugins(&self) -> &[Box<dyn VoicingPlugin>] {
        &self.voicing_plugins
    }

    pub fn motion_plugins(&self) -> &[Box<dyn MotionPlugin>] {
        &self.motion_plugins
    }

    pub fn detector_plugins(&self) -> &[Box<dyn DetectorPlugin>] {
        &self.detector_plugins
    }

    pub fn find_voicing(&self, id: &str) -> Option<&dyn VoicingPlugin> {
        self.voicing_plugins
            .iter()
            .find(|p| p.id() == id)
            .map(|p| p.as_ref())
            .or_else(|| self.voicing_plugins.first().map(|p| p.as_ref()))
    }

    pub fn find_motion(&self, id: &str) -> Option<&dyn MotionPlugin> {
        self.motion_plugins
            .iter()
            .find(|p| p.id() == id)
            .map(|p| p.as_ref())
            .or_else(|| self.motion_plugins.first().map(|p| p.as_ref()))
    }

    /// Runs all registered SuggestionPlugins, applies the selected VoicingPlugin,
    /// scores voice-leading smoothness, deduplicates by ChordSpec, and sorts by total_score desc.
    pub fn generate_suggestions(
        &self,
        ctx: &SuggestionContext,
        voicing_plugin_id: &str,
    ) -> Vec<ChordSuggestion> {
        let mut raw = Vec::with_capacity(32);
        for plugin in &self.suggestion_plugins {
            plugin.suggest(ctx, &mut raw);
        }

        let voicer = self.find_voicing(voicing_plugin_id);

        for item in &mut raw {
            if let Some(v) = voicer {
                item.preview_voicing =
                    v.apply_voicing(&item.chord, ctx.prev_chord.as_ref(), &ctx.voicing_params);
            }
            if let Some(prev) = &ctx.prev_chord {
                let vl_cost = item.preview_voicing.voice_leading_cost_from(prev);
                let shared = item.preview_voicing.shared_tone_count(prev);
                item.voice_leading_cost = vl_cost;
                item.shared_tones_count = shared;

                // Voice-leading smoothness score (0..100, lower cost -> higher score)
                let vl_score = (100.0 - (vl_cost as f32 * 5.5)).clamp(10.0, 100.0);
                let shared_bonus = (shared as f32 * 15.0).clamp(0.0, 45.0);
                item.total_score =
                    (0.55 * item.function_score + 0.30 * vl_score + 0.15 * shared_bonus)
                        .clamp(0.0, 100.0);
            } else {
                item.voice_leading_cost = 0;
                item.shared_tones_count = 0;
                item.total_score = item.function_score.clamp(0.0, 100.0);
            }
        }

        // Deduplicate by (root, quality, bass), keeping the highest scoring candidate.
        raw.sort_by(|a, b| {
            b.total_score
                .partial_cmp(&a.total_score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let mut seen: Vec<ChordSpec> = Vec::with_capacity(raw.len());
        raw.retain(|c| {
            if seen.contains(&c.chord) {
                false
            } else {
                seen.push(c.chord);
                true
            }
        });
        raw
    }

    /// Runs the first registered DetectorPlugin on an active MIDI note mask.
    pub fn detect_midi(&self, active_notes_mask: u128, bass_note: Option<u8>) -> DetectionResult {
        if let Some(det) = self.detector_plugins.first() {
            det.analyze_chroma(active_notes_mask, bass_note)
        } else {
            DetectionResult::default()
        }
    }

    /// Helper to voice a single chord using the active voicing plugin.
    pub fn voice_chord(
        &self,
        chord: &ChordSpec,
        prev: Option<&VoicedChord>,
        params: &VoicingParams,
        voicing_plugin_id: &str,
    ) -> VoicedChord {
        if let Some(v) = self.find_voicing(voicing_plugin_id) {
            v.apply_voicing(chord, prev, params)
        } else {
            VoicedChord::default()
        }
    }
}
