use tones_core::{
    ChordQuality, ChordSpec, ChordSuggestion, FeatureRegistry, SuggestionCategory,
    SuggestionContext, SuggestionPlugin, VoicedChord,
};

pub const ID_DIATONIC: &str = "builtin.diatonic";
pub const ID_BORROWED_SECONDARY: &str = "builtin.borrowed_secondary";

/// Registers all Phase 1 required suggestion plugins into the registry.
pub fn register_default_advisors(registry: &mut FeatureRegistry) {
    registry.register_suggestion(Box::new(DiatonicAdvisorPlugin));
    registry.register_suggestion(Box::new(BorrowedAndSecondaryPlugin));
}

fn find_scale_degree(ctx: &SuggestionContext, chord: &ChordSpec) -> Option<usize> {
    let diatonic = ctx.scale.diatonic_chords(ctx.prefer_sevenths);
    diatonic
        .iter()
        .find(|(_, c)| c.root == chord.root)
        .map(|(deg, _)| *deg)
}

/// Phase 1 Core Plugin: Diatonic functional harmony & substitution advisor.
pub struct DiatonicAdvisorPlugin;

impl SuggestionPlugin for DiatonicAdvisorPlugin {
    fn id(&self) -> &'static str {
        ID_DIATONIC
    }

    fn category_label(&self) -> &'static str {
        "Diatonic"
    }

    fn suggest(&self, ctx: &SuggestionContext, out: &mut Vec<ChordSuggestion>) {
        let diatonic = ctx.scale.diatonic_chords(ctx.prefer_sevenths);
        let prev_deg = ctx
            .prev_chord
            .as_ref()
            .and_then(|v| find_scale_degree(ctx, &v.spec));

        for (deg, chord) in diatonic {
            // Skip exact repeat of previous root+quality to encourage forward motion.
            if let Some(prev) = &ctx.prev_chord {
                if prev.spec.root == chord.root && prev.spec.quality == chord.quality {
                    continue;
                }
            }

            let (func_score, reason, category) = match (prev_deg, deg) {
                // No previous chord: prioritize Tonic, Subdominant, Relative Minor
                (None, 0) => (96.0, "Tonic Home (I)", SuggestionCategory::Diatonic),
                (None, 5) => (88.0, "Relative Tonic (vi)", SuggestionCategory::Diatonic),
                (None, 3) => (84.0, "Subdominant Start (IV)", SuggestionCategory::Diatonic),
                (None, 1) => (80.0, "Jazz / Pop ii Start", SuggestionCategory::Diatonic),

                // From I (0) -> IV, V, vi, ii
                (Some(0), 3) => (92.0, "Classic Plagal Move (I -> IV)", SuggestionCategory::Diatonic),
                (Some(0), 4) => (90.0, "Authentic Tension (I -> V)", SuggestionCategory::Diatonic),
                (Some(0), 5) => (89.0, "Warm Relative Move (I -> vi)", SuggestionCategory::Diatonic),
                (Some(0), 1) => (84.0, "Pre-Dominant Launch (I -> ii)", SuggestionCategory::Diatonic),

                // From ii (1) -> V, vii, IV
                (Some(1), 4) => (98.0, "ii-V Dominant Drive", SuggestionCategory::Diatonic),
                (Some(1), 6) => (82.0, "Leading-Tone Tension (ii -> vii)", SuggestionCategory::Diatonic),
                (Some(1), 3) => (78.0, "Subdominant Extension", SuggestionCategory::Substitution),

                // From iii (2) -> vi, IV
                (Some(2), 5) => (94.0, "Circle of 5ths (iii -> vi)", SuggestionCategory::Diatonic),
                (Some(2), 3) => (88.0, "Stepwise Lift (iii -> IV)", SuggestionCategory::Diatonic),

                // From IV (3) -> V, I, ii, vi
                (Some(3), 4) => (96.0, "Cadential Drive (IV -> V)", SuggestionCategory::Diatonic),
                (Some(3), 0) => (90.0, "Plagal Resolution (IV -> I)", SuggestionCategory::Diatonic),
                (Some(3), 1) => (86.0, "Subdominant Sub (IV -> ii)", SuggestionCategory::Substitution),

                // From V (4) -> I, vi, IV
                (Some(4), 0) => (99.0, "Strong Resolution (V -> I)", SuggestionCategory::Diatonic),
                (Some(4), 5) => (91.0, "Deceptive Cadence (V -> vi)", SuggestionCategory::Diatonic),
                (Some(4), 3) => (80.0, "Retrogression Lift (V -> IV)", SuggestionCategory::Diatonic),

                // From vi (5) -> ii, IV, V
                (Some(5), 1) => (94.0, "Circle of 5ths (vi -> ii)", SuggestionCategory::Diatonic),
                (Some(5), 3) => (92.0, "Pop Progression (vi -> IV)", SuggestionCategory::Diatonic),
                (Some(5), 4) => (86.0, "Build to Dominant (vi -> V)", SuggestionCategory::Diatonic),

                // From vii (6) -> I, iii
                (Some(6), 0) => (96.0, "Leading-Tone Resolve (vii -> I)", SuggestionCategory::Diatonic),
                (Some(6), 2) => (82.0, "Mediant Pivot (vii -> iii)", SuggestionCategory::Diatonic),

                // Fallback diatonic options
                _ => (72.0, "Diatonic Option", SuggestionCategory::Diatonic),
            };

            out.push(ChordSuggestion {
                chord,
                preview_voicing: VoicedChord::default(),
                category,
                roman_numeral: ctx.scale.roman_numeral(&chord),
                reason_tag: reason.to_string(),
                function_score: func_score,
                total_score: func_score,
                voice_leading_cost: 0,
                shared_tones_count: 0,
                plugin_id: ID_DIATONIC,
            });
        }
    }
}

/// Phase 1 Core Plugin: Borrowed chords (modal interchange), secondary dominants, and tritone substitutions.
pub struct BorrowedAndSecondaryPlugin;

impl SuggestionPlugin for BorrowedAndSecondaryPlugin {
    fn id(&self) -> &'static str {
        ID_BORROWED_SECONDARY
    }

    fn category_label(&self) -> &'static str {
        "Borrowed & Secondary Dominants"
    }

    fn suggest(&self, ctx: &SuggestionContext, out: &mut Vec<ChordSuggestion>) {
        let tonic = ctx.scale.tonic;
        let is_minor = ctx.scale.scale_type_id.is_minor_family();

        // 1. Secondary Dominants (V7/ii, V7/V, V7/vi, V7/IV)
        let sec_doms: &[(i8, &str, &str, f32)] = &[
            (9, "V7/ii", "Secondary Dom -> ii", 85.0),
            (2, "V7/V", "Secondary Dom -> V", 87.0),
            (4, "V7/vi", "Secondary Dom -> vi", 84.0),
            (0, "V7/IV", "Secondary Dom -> IV", 81.0),
        ];
        for &(root_iv, roman, reason, score) in sec_doms {
            let chord = ChordSpec::new(tonic.transpose(root_iv), ChordQuality::Dom7);
            if !ctx.scale.is_chord_diatonic(&chord) {
                out.push(ChordSuggestion {
                    chord,
                    preview_voicing: VoicedChord::default(),
                    category: SuggestionCategory::SecondaryDominant,
                    roman_numeral: roman.to_string(),
                    reason_tag: reason.to_string(),
                    function_score: score,
                    total_score: score,
                    voice_leading_cost: 0,
                    shared_tones_count: 0,
                    plugin_id: ID_BORROWED_SECONDARY,
                });
            }
        }

        // 2. Tritone Substitution (SubV7/I = bII7)
        let sub_v = ChordSpec::new(tonic.transpose(1), ChordQuality::Dom7);
        out.push(ChordSuggestion {
            chord: sub_v,
            preview_voicing: VoicedChord::default(),
            category: SuggestionCategory::Substitution,
            roman_numeral: "SubV7".to_string(),
            reason_tag: "Tritone Sub (Chromatic -> I)".to_string(),
            function_score: 83.0,
            total_score: 83.0,
            voice_leading_cost: 0,
            shared_tones_count: 0,
            plugin_id: ID_BORROWED_SECONDARY,
        });

        // 3. Modal Interchange / Parallel Mode Borrowed Chords
        if !is_minor {
            // Borrowed from Parallel Minor (C Major -> C Minor colors)
            let borrowed = [
                (
                    ChordSpec::new(
                        tonic.transpose(5),
                        if ctx.prefer_sevenths {
                            ChordQuality::Min7
                        } else {
                            ChordQuality::Minor
                        },
                    ),
                    "iv (Parallel Minor)",
                    88.0,
                ),
                (
                    ChordSpec::new(
                        tonic.transpose(8),
                        if ctx.prefer_sevenths {
                            ChordQuality::Maj7
                        } else {
                            ChordQuality::Major
                        },
                    ),
                    "bVI Modal Interchange",
                    86.0,
                ),
                (
                    ChordSpec::new(
                        tonic.transpose(10),
                        if ctx.prefer_sevenths {
                            ChordQuality::Dom7
                        } else {
                            ChordQuality::Major
                        },
                    ),
                    "bVII Backdoor Cadence",
                    85.0,
                ),
                (
                    ChordSpec::new(tonic.transpose(3), ChordQuality::Maj7),
                    "bIII Parallel Minor",
                    79.0,
                ),
            ];
            for (chord, reason, score) in borrowed {
                out.push(ChordSuggestion {
                    chord,
                    preview_voicing: VoicedChord::default(),
                    category: SuggestionCategory::Borrowed,
                    roman_numeral: ctx.scale.roman_numeral(&chord),
                    reason_tag: reason.to_string(),
                    function_score: score,
                    total_score: score,
                    voice_leading_cost: 0,
                    shared_tones_count: 0,
                    plugin_id: ID_BORROWED_SECONDARY,
                });
            }
        } else {
            // Borrowed from Harmonic Minor / Dorian / Parallel Major
            let borrowed = [
                (
                    ChordSpec::new(tonic.transpose(7), ChordQuality::Dom7),
                    "Harmonic Minor V7 Pull",
                    91.0,
                ),
                (
                    ChordSpec::new(tonic.transpose(5), ChordQuality::Dom7),
                    "Dorian IV7 Lift",
                    84.0,
                ),
                (
                    ChordSpec::new(tonic, ChordQuality::Major),
                    "Picardy Third (Parallel Major I)",
                    80.0,
                ),
            ];
            for (chord, reason, score) in borrowed {
                if !ctx.scale.is_chord_diatonic(&chord) {
                    out.push(ChordSuggestion {
                        chord,
                        preview_voicing: VoicedChord::default(),
                        category: SuggestionCategory::Borrowed,
                        roman_numeral: ctx.scale.roman_numeral(&chord),
                        reason_tag: reason.to_string(),
                        function_score: score,
                        total_score: score,
                        voice_leading_cost: 0,
                        shared_tones_count: 0,
                        plugin_id: ID_BORROWED_SECONDARY,
                    });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tones_core::{PitchClass, ScaleSpec, ScaleTypeId, VoicingParams};
    use tones_voicing::{register_default_voicers, ID_AUTO_VOICE_LEAD};

    #[test]
    fn c_major_after_g7_recommends_cmaj7_highest_and_includes_borrowed() {
        let mut registry = FeatureRegistry::new();
        register_default_voicers(&mut registry);
        register_default_advisors(&mut registry);

        let scale = ScaleSpec::new(PitchClass::C, ScaleTypeId::Major);
        let g7 = registry.voice_chord(
            &ChordSpec::new(PitchClass::G, ChordQuality::Dom7),
            None,
            &VoicingParams::default(),
            ID_AUTO_VOICE_LEAD,
        );

        let ctx = SuggestionContext {
            scale,
            prev_chord: Some(g7),
            target_slot_chord: None,
            progression_history: vec![g7.spec],
            destination_scale: None,
            prefer_sevenths: true,
            voicing_params: VoicingParams::default(),
        };

        let suggestions = registry.generate_suggestions(&ctx, ID_AUTO_VOICE_LEAD);
        assert!(!suggestions.is_empty());

        // Cmaj7 should be the top resolution after G7
        assert_eq!(suggestions[0].chord.root, PitchClass::C);
        assert_eq!(suggestions[0].chord.quality, ChordQuality::Maj7);
        assert!(!suggestions[0].preview_voicing.is_empty());

        // Borrowed & secondary dominant options should be present
        assert!(suggestions
            .iter()
            .any(|s| s.chord == ChordSpec::new(PitchClass::F, ChordQuality::Min7)));
        assert!(suggestions
            .iter()
            .any(|s| s.chord == ChordSpec::new(PitchClass::Cs, ChordQuality::Dom7)));
        assert!(suggestions
            .iter()
            .any(|s| s.category == SuggestionCategory::SecondaryDominant));
    }
}
