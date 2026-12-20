use tones_core::{
    ChordQuality, ChordSpec, DetectionResult, DetectorPlugin, FeatureRegistry, PitchClass,
    ScaleSpec, ScaleTypeId,
};

pub const ID_MIDI_DETECTOR: &str = "detect.midi_chord_scale";

/// Registers Phase 2 built-in detector plugins into the registry.
pub fn register_default_detectors(registry: &mut FeatureRegistry) {
    registry.register_detector(Box::new(MidiChordAndScaleDetector));
}

/// Phase 2 DetectorPlugin: real-time MIDI chord recognition (including slash chords & extensions)
/// and reverse scale / key ranking from active notes or accumulated note history.
pub struct MidiChordAndScaleDetector;

impl DetectorPlugin for MidiChordAndScaleDetector {
    fn id(&self) -> &'static str {
        ID_MIDI_DETECTOR
    }

    fn analyze_chroma(&self, active_notes_mask: u128, bass_note: Option<u8>) -> DetectionResult {
        if active_notes_mask == 0 {
            return DetectionResult::default();
        }

        let pc_mask = note_mask_to_pitch_class_mask(active_notes_mask);
        let lowest_note = bass_note.or_else(|| Some(active_notes_mask.trailing_zeros() as u8));
        let bass_pc = lowest_note.map(PitchClass::from_u8);

        let detected_chord = detect_chord_from_pitch_classes(pc_mask, bass_pc);
        let candidate_scales = rank_scales_for_pitch_mask(pc_mask, bass_pc);

        DetectionResult {
            detected_chord,
            candidate_scales,
        }
    }
}

/// Converts a 128-bit MIDI note bitmask into a 12-bit pitch class bitmask.
pub fn note_mask_to_pitch_class_mask(active_notes_mask: u128) -> u16 {
    let mut pc_mask = 0u16;
    let mut remaining = active_notes_mask;
    while remaining != 0 {
        let note = remaining.trailing_zeros() as u8;
        pc_mask |= 1u16 << (note % 12);
        remaining &= remaining - 1;
    }
    pc_mask
}

/// Detects the best-matching `ChordSpec` (including slash bass) for a 12-bit pitch class mask.
pub fn detect_chord_from_pitch_classes(
    pc_mask: u16,
    bass_pc: Option<PitchClass>,
) -> Option<ChordSpec> {
    let pc_count = pc_mask.count_ones();
    if pc_count < 2 {
        return None;
    }

    let mut best: Option<(f32, ChordSpec)> = None;

    for root in PitchClass::ALL {
        let root_bit = 1u16 << root.as_u8();
        if (pc_mask & root_bit) == 0 {
            continue;
        }

        for quality in ChordQuality::ALL {
            let tmpl_mask = quality_pitch_mask(root, quality);
            let tmpl_count = tmpl_mask.count_ones();

            // Evaluate full-set match (all played notes belong to the chord)
            if let Some(score) = score_chord_match(root, quality, pc_mask, tmpl_mask, bass_pc, false)
            {
                let mut spec = ChordSpec::new(root, quality);
                if let Some(b) = bass_pc {
                    if b != root {
                        spec = spec.with_bass(b);
                    }
                }
                update_best(&mut best, score, spec);
            }

            // Evaluate slash-chord match where bass is non-chord-tone (e.g. G/A, Fmaj7/G)
            if let Some(b) = bass_pc {
                if b != root && (tmpl_mask & (1u16 << b.as_u8())) == 0 {
                    let upper_mask = pc_mask & !(1u16 << b.as_u8());
                    if upper_mask.count_ones() >= 3 && tmpl_count >= 3 {
                        if let Some(score) = score_chord_match(
                            root,
                            quality,
                            upper_mask,
                            tmpl_mask,
                            Some(b),
                            true,
                        ) {
                            let spec = ChordSpec::new(root, quality).with_bass(b);
                            update_best(&mut best, score, spec);
                        }
                    }
                }
            }
        }
    }

    best.and_then(|(score, spec)| (score >= 55.0).then_some(spec))
}

/// Ranks candidate scales (key + mode) that best fit a 12-bit pitch class mask (e.g. played history).
pub fn rank_scales_for_pitch_mask(
    pc_mask: u16,
    preferred_tonic: Option<PitchClass>,
) -> Vec<(ScaleSpec, f32)> {
    let played_count = pc_mask.count_ones();
    if played_count == 0 {
        return Vec::new();
    }

    let mut ranked: Vec<(ScaleSpec, f32)> = Vec::with_capacity(12 * ScaleTypeId::ALL.len());

    for tonic in PitchClass::ALL {
        for scale_type in ScaleTypeId::ALL {
            let scale = ScaleSpec::new(tonic, scale_type);
            let in_scale = (pc_mask & scale.pitch_mask).count_ones();
            let coverage = in_scale as f32 / played_count as f32;
            if coverage < 0.60 {
                continue;
            }

            let mut score = coverage * 80.0;

            // Bonus if tonic and fifth are present in the played notes
            if (pc_mask & (1u16 << tonic.as_u8())) != 0 {
                score += 7.0;
            }
            if (pc_mask & (1u16 << tonic.transpose(7).as_u8())) != 0 {
                score += 4.0;
            }
            if preferred_tonic == Some(tonic) {
                score += 3.0;
            }

            // Slight preference for common 7-note diatonic scales over pentatonic / exotic modes
            score += match scale_type {
                ScaleTypeId::Major => 6.0,
                ScaleTypeId::NaturalMinor => 5.5,
                ScaleTypeId::Dorian | ScaleTypeId::Mixolydian | ScaleTypeId::HarmonicMinor => 3.0,
                ScaleTypeId::Lydian | ScaleTypeId::Phrygian | ScaleTypeId::MelodicMinor => 2.0,
                ScaleTypeId::Locrian => 0.5,
                ScaleTypeId::MajorPentatonic | ScaleTypeId::MinorPentatonic => 1.0,
            };

            ranked.push((scale, score.clamp(0.0, 100.0)));
        }
    }

    ranked.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.tonic.cmp(&b.0.tonic))
    });
    ranked.truncate(6);
    ranked
}

fn quality_pitch_mask(root: PitchClass, quality: ChordQuality) -> u16 {
    let mut mask = 0u16;
    for &iv in quality.intervals() {
        mask |= 1u16 << ((root.as_u8() + iv) % 12);
    }
    mask
}

fn quality_simplicity_bonus(quality: ChordQuality) -> f32 {
    match quality {
        ChordQuality::Major | ChordQuality::Minor => 5.0,
        ChordQuality::Dom7 | ChordQuality::Maj7 | ChordQuality::Min7 => 4.2,
        ChordQuality::Diminished
        | ChordQuality::Augmented
        | ChordQuality::Sus2
        | ChordQuality::Sus4 => 3.5,
        ChordQuality::HalfDim7 | ChordQuality::Dim7 | ChordQuality::Dom7Sus4 => 3.0,
        ChordQuality::MinMaj7 | ChordQuality::Add9 | ChordQuality::MinAdd9 => 2.6,
        ChordQuality::Maj9 | ChordQuality::Min9 | ChordQuality::Dom9 => 2.2,
        ChordQuality::Min11 | ChordQuality::Dom13 | ChordQuality::Maj13 => 1.6,
        ChordQuality::Dom7b9 | ChordQuality::Dom7s9 | ChordQuality::Dom7Alt => 1.2,
    }
}

fn score_chord_match(
    root: PitchClass,
    quality: ChordQuality,
    pc_mask: u16,
    tmpl_mask: u16,
    bass_pc: Option<PitchClass>,
    is_non_chord_slash: bool,
) -> Option<f32> {
    let matched = (pc_mask & tmpl_mask).count_ones();
    let missing_mask = tmpl_mask & !pc_mask;
    let missing = missing_mask.count_ones();
    let extra = (pc_mask & !tmpl_mask).count_ones();

    if matched < 2 || extra > 1 {
        return None;
    }

    // Allow omitted perfect 5th (common in piano/jazz shell voicings for 7th/9th/13th chords)
    let fifth_bit = 1u16 << root.transpose(7).as_u8();
    let only_missing_fifth = missing == 1 && (missing_mask == fifth_bit) && tmpl_mask.count_ones() >= 4;

    if missing > 1 || (missing == 1 && !only_missing_fifth) {
        return None;
    }

    let mut score = 70.0;
    if missing == 0 && extra == 0 {
        score += 22.0; // Exact pitch-class set match
    } else if only_missing_fifth && extra == 0 {
        score += 12.0; // Clean shell voicing (root + 3rd + 7th + extensions, no 5th)
    } else {
        score -= (extra as f32) * 18.0 + (missing as f32) * 16.0;
    }

    if is_non_chord_slash {
        // Non-chord-tone slash chord (e.g. G/A) is slightly penalized vs native chord when both match exactly
        score -= 7.0;
    } else if bass_pc == Some(root) {
        score += 10.0; // Root position match bonus
    } else if let Some(b) = bass_pc {
        if (tmpl_mask & (1u16 << b.as_u8())) != 0 {
            score += 3.0; // Clean chord inversion (e.g. C/E)
        }
    }

    score += quality_simplicity_bonus(quality);
    Some(score)
}

fn update_best(best: &mut Option<(f32, ChordSpec)>, score: f32, spec: ChordSpec) {
    match best {
        None => *best = Some((score, spec)),
        Some((best_score, _)) if score > *best_score => *best = Some((score, spec)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mask_from_notes(notes: &[u8]) -> u128 {
        let mut m = 0u128;
        for &n in notes {
            m |= 1u128 << n;
        }
        m
    }

    #[test]
    fn detects_triads_sevenths_and_extensions() {
        let det = MidiChordAndScaleDetector;

        // C Major: C4, E4, G4
        let res = det.analyze_chroma(mask_from_notes(&[60, 64, 67]), None);
        assert_eq!(
            res.detected_chord,
            Some(ChordSpec::new(PitchClass::C, ChordQuality::Major))
        );

        // Dm9: D3, F3, A3, C4, E4
        let res = det.analyze_chroma(mask_from_notes(&[50, 53, 57, 60, 64]), None);
        assert_eq!(
            res.detected_chord,
            Some(ChordSpec::new(PitchClass::D, ChordQuality::Min9))
        );

        // G7 shell voicing (no 5th): G2, F3, B3
        let res = det.analyze_chroma(mask_from_notes(&[43, 53, 59]), None);
        assert_eq!(
            res.detected_chord,
            Some(ChordSpec::new(PitchClass::G, ChordQuality::Dom7))
        );
    }

    #[test]
    fn detects_slash_chords_and_inversions() {
        let det = MidiChordAndScaleDetector;

        // C/E: E3, G3, C4
        let res = det.analyze_chroma(mask_from_notes(&[52, 55, 60]), None);
        assert_eq!(
            res.detected_chord,
            Some(ChordSpec::new(PitchClass::C, ChordQuality::Major).with_bass(PitchClass::E))
        );

        // F/G (Neo-Soul slash chord): G2, F3, A3, C4
        let res = det.analyze_chroma(mask_from_notes(&[43, 53, 57, 60]), None);
        let chord = res.detected_chord.expect("should detect F/G");
        assert_eq!(chord.bass, Some(PitchClass::G));
    }

    #[test]
    fn ranks_c_major_and_a_minor_highest_for_white_keys() {
        // C, D, E, F, G, A, B
        let mask = mask_from_notes(&[60, 62, 64, 65, 67, 69, 71]);
        let pc_mask = note_mask_to_pitch_class_mask(mask);
        let scales = rank_scales_for_pitch_mask(pc_mask, Some(PitchClass::C));
        assert!(!scales.is_empty());
        assert_eq!(scales[0].0, ScaleSpec::new(PitchClass::C, ScaleTypeId::Major));
    }
}
