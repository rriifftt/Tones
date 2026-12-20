use tones_core::{
    ChordQuality, ChordSpec, ChordSuggestion, FeatureRegistry, ModulationPathway, ScaleSpec,
    SuggestionCategory, SuggestionContext, SuggestionPlugin, VoicedChord,
};

pub const ID_DIATONIC: &str = "builtin.diatonic";
pub const ID_BORROWED_SECONDARY: &str = "builtin.borrowed_secondary";
pub const ID_ADVENTUROUS_COLOR: &str = "builtin.adventurous_color";
pub const ID_MODULATION_PATHWAY: &str = "builtin.modulation_pathway";

/// Registers all Phase 1–3 suggestion plugins into the registry.
pub fn register_default_advisors(registry: &mut FeatureRegistry) {
    registry.register_suggestion(Box::new(DiatonicAdvisorPlugin));
    registry.register_suggestion(Box::new(BorrowedAndSecondaryPlugin));
    registry.register_suggestion(Box::new(AdventurousColorPlugin));
    registry.register_suggestion(Box::new(ModulationPathwayPlugin));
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

/// Phase 2 Plugin: Adventurous & Color chord suggestions (chromatic mediants, Neo-Soul slash
/// chords, passing diminished chords, and lush extended voicings).
pub struct AdventurousColorPlugin;

impl SuggestionPlugin for AdventurousColorPlugin {
    fn id(&self) -> &'static str {
        ID_ADVENTUROUS_COLOR
    }

    fn category_label(&self) -> &'static str {
        "Adventurous & Color"
    }

    fn suggest(&self, ctx: &SuggestionContext, out: &mut Vec<ChordSuggestion>) {
        let anchor_root = ctx
            .prev_chord
            .as_ref()
            .map(|v| v.spec.root)
            .unwrap_or(ctx.scale.tonic);
        let tonic = ctx.scale.tonic;

        // 1. Chromatic Mediants (major/minor 3rd shifts from anchor chord)
        let mediants = [
            (
                ChordSpec::new(anchor_root.transpose(4), ChordQuality::Maj7),
                "Upper Major Mediant (+M3)",
                82.0,
            ),
            (
                ChordSpec::new(anchor_root.transpose(8), ChordQuality::Maj7),
                "Lower Major Mediant (-M3)",
                83.0,
            ),
            (
                ChordSpec::new(anchor_root.transpose(3), ChordQuality::Maj9),
                "Cinematic Minor Mediant (+m3)",
                81.0,
            ),
            (
                ChordSpec::new(anchor_root.transpose(9), ChordQuality::Maj7),
                "Bright Submediant Shift (-m3)",
                78.0,
            ),
        ];

        for (chord, reason, score) in mediants {
            if !ctx.scale.is_chord_diatonic(&chord) {
                out.push(ChordSuggestion {
                    chord,
                    preview_voicing: VoicedChord::default(),
                    category: SuggestionCategory::Adventurous,
                    roman_numeral: ctx.scale.roman_numeral(&chord),
                    reason_tag: reason.to_string(),
                    function_score: score,
                    total_score: score,
                    voice_leading_cost: 0,
                    shared_tones_count: 0,
                    plugin_id: ID_ADVENTUROUS_COLOR,
                });
            }
        }

        // 2. Neo-Soul & Gospel Slash Chords (IV/V, ii9/V, bVII/I)
        let slash_colors = [
            (
                ChordSpec::new(tonic.transpose(5), ChordQuality::Maj7)
                    .with_bass(tonic.transpose(7)),
                "IV/V",
                "Neo-Soul Dominant Pedal (IVmaj7/V)",
                86.0,
            ),
            (
                ChordSpec::new(tonic.transpose(2), ChordQuality::Min9)
                    .with_bass(tonic.transpose(7)),
                "ii9/V",
                "Gospel 11th Suspension (ii9/V)",
                84.0,
            ),
            (
                ChordSpec::new(tonic.transpose(10), ChordQuality::Major).with_bass(tonic),
                "bVII/I",
                "Mixolydian Pedal Lift (bVII/I)",
                80.0,
            ),
        ];

        for (chord, roman, reason, score) in slash_colors {
            out.push(ChordSuggestion {
                chord,
                preview_voicing: VoicedChord::default(),
                category: SuggestionCategory::Adventurous,
                roman_numeral: roman.to_string(),
                reason_tag: reason.to_string(),
                function_score: score,
                total_score: score,
                voice_leading_cost: 0,
                shared_tones_count: 0,
                plugin_id: ID_ADVENTUROUS_COLOR,
            });
        }

        // 3. Passing Diminished 7th Chords (#i°7 -> ii, #iv°7 -> V)
        let passing_dims = [
            (
                ChordSpec::new(tonic.transpose(1), ChordQuality::Dim7),
                "#idim7",
                "Chromatic Passing Dim (-> ii)",
                79.0,
            ),
            (
                ChordSpec::new(tonic.transpose(6), ChordQuality::Dim7),
                "#ivdim7",
                "Chromatic Passing Dim (-> V)",
                80.0,
            ),
        ];

        for (chord, roman, reason, score) in passing_dims {
            out.push(ChordSuggestion {
                chord,
                preview_voicing: VoicedChord::default(),
                category: SuggestionCategory::Adventurous,
                roman_numeral: roman.to_string(),
                reason_tag: reason.to_string(),
                function_score: score,
                total_score: score,
                voice_leading_cost: 0,
                shared_tones_count: 0,
                plugin_id: ID_ADVENTUROUS_COLOR,
            });
        }
    }
}

/// Computes 2- to 3-chord modulation bridge pathways from `from_scale` to `to_scale`.
/// Combines common-chord pivot modulations, direct ii-V-I bridges, and chromatic tritone-sub bridges.
pub fn compute_modulation_pathways(
    from_scale: ScaleSpec,
    to_scale: ScaleSpec,
    prefer_sevenths: bool,
) -> Vec<ModulationPathway> {
    if from_scale == to_scale {
        return Vec::new();
    }

    let mut pathways = Vec::new();
    let from_diatonic = from_scale.diatonic_chords(prefer_sevenths);
    let to_diatonic = to_scale.diatonic_chords(prefer_sevenths);

    let to_tonic = to_diatonic
        .first()
        .map(|(_, c)| *c)
        .unwrap_or_else(|| ChordSpec::new(to_scale.tonic, ChordQuality::Major));
    let to_dom = ChordSpec::new(to_scale.tonic.transpose(7), ChordQuality::Dom7);
    let to_predom = to_diatonic
        .get(1)
        .map(|(_, c)| *c)
        .unwrap_or_else(|| ChordSpec::new(to_scale.tonic.transpose(2), ChordQuality::Min7));

    // 1. Common-Chord Pivot Modulations (chords diatonic to both scales)
    for (from_deg, from_ch) in &from_diatonic {
        for (to_deg, to_ch) in &to_diatonic {
            if from_ch.root == to_ch.root && from_ch.quality == to_ch.quality {
                // Skip trivial tonic-to-tonic identity
                if *from_deg == 0 && *to_deg == 0 {
                    continue;
                }
                let pivot = *from_ch;
                let pivot_label = format!(
                    "{} (= {} in new key)",
                    from_scale.roman_numeral(&pivot),
                    to_scale.roman_numeral(&pivot)
                );

                // Prefer pre-dominant pivots (ii, IV, vi in destination key)
                let (chords, romans, score) = if *to_deg == 4 {
                    (
                        vec![pivot, to_tonic],
                        vec![
                            pivot_label.clone(),
                            to_scale.roman_numeral(&to_tonic),
                        ],
                        93.0,
                    )
                } else {
                    let bonus = if matches!(*to_deg, 1 | 3 | 5) { 96.0 } else { 88.0 };
                    (
                        vec![pivot, to_dom, to_tonic],
                        vec![
                            pivot_label.clone(),
                            to_scale.roman_numeral(&to_dom),
                            to_scale.roman_numeral(&to_tonic),
                        ],
                        bonus,
                    )
                };

                pathways.push(ModulationPathway {
                    label: format!("Pivot Bridge via {}", pivot.display_name_with_flats(to_scale.prefer_flats())),
                    description: format!("Shared pivot {pivot_label} -> V7 -> I"),
                    target_scale: to_scale,
                    chords,
                    roman_numerals: romans,
                    score,
                });
            }
        }
    }

    // 2. Direct ii - V7 - I Modulation (works reliably for any distant key)
    let ii_v_chords = vec![to_predom, to_dom, to_tonic];
    let ii_v_romans = vec![
        to_scale.roman_numeral(&to_predom),
        to_scale.roman_numeral(&to_dom),
        to_scale.roman_numeral(&to_tonic),
    ];
    pathways.push(ModulationPathway {
        label: "Direct ii-V-I Cadence".to_string(),
        description: "Clean jazz/pop pre-dominant setup into the new key".to_string(),
        target_scale: to_scale,
        chords: ii_v_chords,
        roman_numerals: ii_v_romans,
        score: 86.0,
    });

    // 3. Chromatic Tritone-Sub Modulation (SubV7 -> I)
    let sub_v = ChordSpec::new(to_scale.tonic.transpose(1), ChordQuality::Dom7);
    pathways.push(ModulationPathway {
        label: "Chromatic Tritone-Sub".to_string(),
        description: "Half-step bass resolution (SubV7 -> I) into distant key".to_string(),
        target_scale: to_scale,
        chords: vec![sub_v, to_tonic],
        roman_numerals: vec!["SubV7".to_string(), to_scale.roman_numeral(&to_tonic)],
        score: 84.0,
    });

    pathways.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    pathways.truncate(5);
    pathways
}

/// Phase 3 Plugin: Modulation Pathways advisor proposing pivot chords and dominant setups
/// toward `ctx.destination_scale`.
pub struct ModulationPathwayPlugin;

impl SuggestionPlugin for ModulationPathwayPlugin {
    fn id(&self) -> &'static str {
        ID_MODULATION_PATHWAY
    }

    fn category_label(&self) -> &'static str {
        "Modulation Pathways"
    }

    fn suggest(&self, ctx: &SuggestionContext, out: &mut Vec<ChordSuggestion>) {
        let Some(dest) = ctx.destination_scale else {
            return;
        };
        if dest == ctx.scale {
            return;
        }

        let pathways = compute_modulation_pathways(ctx.scale, dest, ctx.prefer_sevenths);
        let dest_name = format!(
            "{} {}",
            dest.tonic.name_preferred(dest.prefer_flats()),
            dest.scale_type_id.display_name()
        );

        for (idx, path) in pathways.iter().enumerate() {
            if let Some(&first_chord) = path.chords.first() {
                let roman = path
                    .roman_numerals
                    .first()
                    .cloned()
                    .unwrap_or_else(|| dest.roman_numeral(&first_chord));
                let score = (path.score + 4.0 - idx as f32 * 1.5).clamp(70.0, 99.0);
                out.push(ChordSuggestion {
                    chord: first_chord,
                    preview_voicing: VoicedChord::default(),
                    category: SuggestionCategory::Modulation,
                    roman_numeral: roman,
                    reason_tag: format!("Mod -> {dest_name}: {}", path.label),
                    function_score: score,
                    total_score: score,
                    voice_leading_cost: 0,
                    shared_tones_count: 0,
                    plugin_id: ID_MODULATION_PATHWAY,
                });
            }
        }

        // Also offer the destination key's Dominant 7th and Tonic directly for quick modulation
        let dest_dom = ChordSpec::new(dest.tonic.transpose(7), ChordQuality::Dom7);
        out.push(ChordSuggestion {
            chord: dest_dom,
            preview_voicing: VoicedChord::default(),
            category: SuggestionCategory::Modulation,
            roman_numeral: format!("V7 ({dest_name})"),
            reason_tag: format!("Modulation Dominant -> {dest_name}"),
            function_score: 94.0,
            total_score: 94.0,
            voice_leading_cost: 0,
            shared_tones_count: 0,
            plugin_id: ID_MODULATION_PATHWAY,
        });

        let dest_tonic = dest
            .diatonic_chords(ctx.prefer_sevenths)
            .first()
            .map(|(_, c)| *c)
            .unwrap_or_else(|| ChordSpec::new(dest.tonic, ChordQuality::Major));
        out.push(ChordSuggestion {
            chord: dest_tonic,
            preview_voicing: VoicedChord::default(),
            category: SuggestionCategory::Modulation,
            roman_numeral: format!("I ({dest_name})"),
            reason_tag: format!("Target Tonic ({dest_name})"),
            function_score: 92.0,
            total_score: 92.0,
            voice_leading_cost: 0,
            shared_tones_count: 0,
            plugin_id: ID_MODULATION_PATHWAY,
        });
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
        assert!(suggestions
            .iter()
            .any(|s| s.category == SuggestionCategory::Adventurous));
    }

    #[test]
    fn modulation_pathways_finds_pivot_bridges_and_emits_modulation_suggestions() {
        let from = ScaleSpec::new(PitchClass::C, ScaleTypeId::Major);
        let to = ScaleSpec::new(PitchClass::G, ScaleTypeId::Major);

        let pathways = compute_modulation_pathways(from, to, true);
        assert!(!pathways.is_empty());
        // C Major -> G Major shares Am7 (vi7 = ii7) and Em7 (iii7 = vi7) as pivots
        assert!(pathways
            .iter()
            .any(|p| p.chords.len() == 3
                && p.chords[0] == ChordSpec::new(PitchClass::A, ChordQuality::Min7)
                && p.chords[1] == ChordSpec::new(PitchClass::D, ChordQuality::Dom7)
                && p.chords[2] == ChordSpec::new(PitchClass::G, ChordQuality::Maj7)));

        // Distant key (C Major -> Eb Major) still produces direct ii-V-I and tritone sub bridges
        let distant = ScaleSpec::new(PitchClass::Ds, ScaleTypeId::Major);
        let distant_paths = compute_modulation_pathways(from, distant, true);
        assert!(distant_paths.len() >= 2);
        assert!(distant_paths
            .iter()
            .all(|p| p.chords.last().map(|c| c.root) == Some(PitchClass::Ds)));

        // Plugin integration with FeatureRegistry
        let mut registry = FeatureRegistry::new();
        register_default_voicers(&mut registry);
        register_default_advisors(&mut registry);

        let ctx = SuggestionContext {
            scale: from,
            prev_chord: None,
            target_slot_chord: None,
            progression_history: Vec::new(),
            destination_scale: Some(distant),
            prefer_sevenths: true,
            voicing_params: VoicingParams::default(),
        };
        let suggestions = registry.generate_suggestions(&ctx, ID_AUTO_VOICE_LEAD);
        assert!(suggestions
            .iter()
            .any(|s| s.category == SuggestionCategory::Modulation));
    }
}
