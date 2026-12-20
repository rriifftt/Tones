use tones_core::{
    ChordSpec, FeatureRegistry, GuitarTuning, VoicedChord, VoicingParams, VoicingPlugin,
};

pub const ID_AUTO_VOICE_LEAD: &str = "voicing.auto_voice_lead";
pub const ID_BASIC_INVERSION: &str = "voicing.basic_inversion";
pub const ID_DROP2: &str = "voicing.drop2";
pub const ID_DROP3: &str = "voicing.drop3";
pub const ID_OPEN1: &str = "voicing.open1";
pub const ID_OPEN2: &str = "voicing.open2";
pub const ID_GUITAR: &str = "voicing.guitar";

/// Ordered voicing IDs mapped to Phase 2 keyswitches (e.g. C1..F1).
pub const KEYSWITCH_VOICING_IDS: [&str; 6] = [
    ID_AUTO_VOICE_LEAD,
    ID_DROP2,
    ID_DROP3,
    ID_OPEN1,
    ID_OPEN2,
    ID_GUITAR,
];

/// Registers all Phase 1 & Phase 2 built-in voicing plugins into the registry.
pub fn register_default_voicers(registry: &mut FeatureRegistry) {
    registry.register_voicing(Box::new(AutoVoiceLeadVoicer));
    registry.register_voicing(Box::new(BasicInversionVoicer));
    registry.register_voicing(Box::new(Drop2Voicer));
    registry.register_voicing(Box::new(Drop3Voicer));
    registry.register_voicing(Box::new(Open1Voicer));
    registry.register_voicing(Box::new(Open2Voicer));
    registry.register_voicing(Box::new(GuitarPlayableVoicer));
}

/// Builds a close-position upper structure with optional bass note for a given inversion and octave.
fn build_candidate_voicing(
    chord: &ChordSpec,
    base_octave: i8,
    inversion: u8,
    add_bass_octave: bool,
    velocity: u8,
) -> VoicedChord {
    let intervals = chord.quality.intervals();
    let root_midi = ((base_octave.clamp(1, 7) as i16 + 1) * 12) + chord.root.as_u8() as i16;

    let mut upper: Vec<i16> = intervals
        .iter()
        .map(|&iv| root_midi + iv as i16)
        .collect();

    // Apply inversion by lifting the lowest note up an octave `inversion` times.
    let inv_steps = if upper.is_empty() {
        0
    } else {
        (inversion as usize) % upper.len()
    };
    for _ in 0..inv_steps {
        if let Some(low) = upper.first().copied() {
            upper.remove(0);
            upper.push(low + 12);
        }
    }
    upper.sort_unstable();

    let mut final_notes: Vec<u8> = Vec::with_capacity(upper.len() + 1);

    // Determine bass note (explicit slash bass or chord root) placed cleanly below upper structure.
    let bass_pc = chord.bass.unwrap_or(chord.root);
    if add_bass_octave || chord.bass.is_some() {
        let lowest_upper = upper.first().copied().unwrap_or(root_midi);
        let mut bass_midi = ((base_octave.clamp(1, 7) as i16) * 12) + bass_pc.as_u8() as i16;
        while bass_midi >= lowest_upper - 2 && bass_midi >= 24 {
            bass_midi -= 12;
        }
        while bass_midi < 33 {
            bass_midi += 12;
        }
        if (0..=127).contains(&bass_midi) {
            final_notes.push(bass_midi as u8);
        }
    }

    for n in upper {
        let clamped = n.clamp(24, 108) as u8;
        final_notes.push(clamped);
    }

    VoicedChord::from_notes(*chord, &final_notes, velocity)
}

/// Basic close-position & explicit inversion voicing plugin.
pub struct BasicInversionVoicer;

impl VoicingPlugin for BasicInversionVoicer {
    fn id(&self) -> &'static str {
        ID_BASIC_INVERSION
    }

    fn display_name(&self) -> &'static str {
        "Close / Manual Inversion"
    }

    fn apply_voicing(
        &self,
        chord: &ChordSpec,
        _prev_voicing: Option<&VoicedChord>,
        params: &VoicingParams,
    ) -> VoicedChord {
        build_candidate_voicing(
            chord,
            params.base_octave,
            params.inversion,
            params.add_bass_octave,
            params.velocity,
        )
    }
}

/// Automatic smooth voice-leading plugin: minimizes pitch movement from previous chord.
pub struct AutoVoiceLeadVoicer;

impl VoicingPlugin for AutoVoiceLeadVoicer {
    fn id(&self) -> &'static str {
        ID_AUTO_VOICE_LEAD
    }

    fn display_name(&self) -> &'static str {
        "Auto Smooth Voice-Leading"
    }

    fn apply_voicing(
        &self,
        chord: &ChordSpec,
        prev_voicing: Option<&VoicedChord>,
        params: &VoicingParams,
    ) -> VoicedChord {
        let Some(prev) = prev_voicing else {
            return build_candidate_voicing(
                chord,
                params.base_octave,
                params.inversion,
                params.add_bass_octave,
                params.velocity,
            );
        };

        let num_inversions = chord.quality.intervals().len().min(4) as u8;
        let mut best: Option<(u8, VoicedChord)> = None;

        for oct_delta in [-1i8, 0, 1] {
            let oct = (params.base_octave + oct_delta).clamp(2, 6);
            for inv in 0..num_inversions.max(1) {
                let cand = build_candidate_voicing(
                    chord,
                    oct,
                    inv,
                    params.add_bass_octave,
                    params.velocity,
                );
                let cost = cand.voice_leading_cost_from(prev);
                match &best {
                    None => best = Some((cost, cand)),
                    Some((best_cost, _)) if cost < *best_cost => best = Some((cost, cand)),
                    _ => {}
                }
            }
        }

        best.map(|(_, v)| v).unwrap_or_else(|| {
            build_candidate_voicing(
                chord,
                params.base_octave,
                0,
                params.add_bass_octave,
                params.velocity,
            )
        })
    }
}

/// Helper: builds an ascending close-position pitch list (without bass doubling).
fn build_upper_structure(chord: &ChordSpec, base_octave: i8, inversion: u8) -> Vec<i16> {
    let intervals = chord.quality.intervals();
    let root_midi = ((base_octave.clamp(1, 7) as i16 + 1) * 12) + chord.root.as_u8() as i16;

    let mut upper: Vec<i16> = intervals.iter().map(|&iv| root_midi + iv as i16).collect();
    let inv_steps = if upper.is_empty() {
        0
    } else {
        (inversion as usize) % upper.len()
    };
    for _ in 0..inv_steps {
        if let Some(low) = upper.first().copied() {
            upper.remove(0);
            upper.push(low + 12);
        }
    }
    upper.sort_unstable();
    upper
}

fn finalize_with_optional_bass(
    chord: &ChordSpec,
    mut upper: Vec<i16>,
    base_octave: i8,
    add_bass_octave: bool,
    velocity: u8,
) -> VoicedChord {
    upper.sort_unstable();
    let mut final_notes: Vec<u8> = Vec::with_capacity(upper.len() + 1);
    let bass_pc = chord.bass.unwrap_or(chord.root);
    if add_bass_octave || chord.bass.is_some() {
        let lowest_upper = upper.first().copied().unwrap_or(48);
        let mut bass_midi = ((base_octave.clamp(1, 7) as i16) * 12) + bass_pc.as_u8() as i16;
        while bass_midi >= lowest_upper - 2 && bass_midi >= 24 {
            bass_midi -= 12;
        }
        while bass_midi < 33 {
            bass_midi += 12;
        }
        if (0..=127).contains(&bass_midi) {
            final_notes.push(bass_midi as u8);
        }
    }
    for n in upper {
        final_notes.push(n.clamp(24, 108) as u8);
    }
    VoicedChord::from_notes(*chord, &final_notes, velocity)
}

/// Phase 2 Voicing: Drop 2 (drops the 2nd highest voice down an octave for lush jazz/neo-soul spread).
pub struct Drop2Voicer;

impl VoicingPlugin for Drop2Voicer {
    fn id(&self) -> &'static str {
        ID_DROP2
    }

    fn display_name(&self) -> &'static str {
        "Drop 2"
    }

    fn apply_voicing(
        &self,
        chord: &ChordSpec,
        prev_voicing: Option<&VoicedChord>,
        params: &VoicingParams,
    ) -> VoicedChord {
        let build = |oct: i8, inv: u8| {
            let mut upper = build_upper_structure(chord, oct, inv);
            if upper.len() >= 3 {
                let idx = upper.len() - 2;
                upper[idx] -= 12;
            }
            finalize_with_optional_bass(chord, upper, oct, params.add_bass_octave, params.velocity)
        };
        pick_smoothest(chord, prev_voicing, params, build)
    }
}

/// Phase 2 Voicing: Drop 3 (drops the 3rd highest voice down an octave for wide cinema/piano spread).
pub struct Drop3Voicer;

impl VoicingPlugin for Drop3Voicer {
    fn id(&self) -> &'static str {
        ID_DROP3
    }

    fn display_name(&self) -> &'static str {
        "Drop 3"
    }

    fn apply_voicing(
        &self,
        chord: &ChordSpec,
        prev_voicing: Option<&VoicedChord>,
        params: &VoicingParams,
    ) -> VoicedChord {
        let build = |oct: i8, inv: u8| {
            let mut upper = build_upper_structure(chord, oct, inv);
            if upper.len() >= 4 {
                let idx = upper.len() - 3;
                upper[idx] -= 12;
            } else if upper.len() >= 3 {
                upper[0] -= 12;
            }
            finalize_with_optional_bass(chord, upper, oct, params.add_bass_octave, params.velocity)
        };
        pick_smoothest(chord, prev_voicing, params, build)
    }
}

/// Phase 2 Voicing: Open 1 (raises the 2nd voice up an octave for open triad / 10th-interval warmth).
pub struct Open1Voicer;

impl VoicingPlugin for Open1Voicer {
    fn id(&self) -> &'static str {
        ID_OPEN1
    }

    fn display_name(&self) -> &'static str {
        "Open 1 (Spread)"
    }

    fn apply_voicing(
        &self,
        chord: &ChordSpec,
        prev_voicing: Option<&VoicedChord>,
        params: &VoicingParams,
    ) -> VoicedChord {
        let build = |oct: i8, inv: u8| {
            let mut upper = build_upper_structure(chord, oct, inv);
            if upper.len() >= 3 {
                upper[1] += 12;
            }
            finalize_with_optional_bass(chord, upper, oct, params.add_bass_octave, params.velocity)
        };
        pick_smoothest(chord, prev_voicing, params, build)
    }
}

/// Phase 2 Voicing: Open 2 (wide cinematic spread lifting alternating inner voices).
pub struct Open2Voicer;

impl VoicingPlugin for Open2Voicer {
    fn id(&self) -> &'static str {
        ID_OPEN2
    }

    fn display_name(&self) -> &'static str {
        "Open 2 (Wide)"
    }

    fn apply_voicing(
        &self,
        chord: &ChordSpec,
        prev_voicing: Option<&VoicedChord>,
        params: &VoicingParams,
    ) -> VoicedChord {
        let build = |oct: i8, inv: u8| {
            let mut upper = build_upper_structure(chord, oct, inv);
            if upper.len() >= 4 {
                upper[1] += 12;
                upper[3] += 12;
            } else if upper.len() == 3 {
                upper[1] += 12;
                upper[2] += 12;
            }
            finalize_with_optional_bass(chord, upper, oct, params.add_bass_octave, params.velocity)
        };
        pick_smoothest(chord, prev_voicing, params, build)
    }
}

/// Phase 2 Voicing: Physically playable 6-string guitar voicing (1 note per string, <= 4-fret span).
pub struct GuitarPlayableVoicer;

impl VoicingPlugin for GuitarPlayableVoicer {
    fn id(&self) -> &'static str {
        ID_GUITAR
    }

    fn display_name(&self) -> &'static str {
        "Guitar Playable"
    }

    fn apply_voicing(
        &self,
        chord: &ChordSpec,
        _prev_voicing: Option<&VoicedChord>,
        params: &VoicingParams,
    ) -> VoicedChord {
        let frets = compute_guitar_voicing(chord, GuitarTuning::Standard);
        let open = GuitarTuning::Standard.open_strings();
        let mut notes = Vec::with_capacity(6);
        for (s_idx, fret_opt) in frets.iter().enumerate() {
            if let Some(fret) = fret_opt {
                let midi = open[s_idx].saturating_add(*fret).min(127);
                notes.push(midi);
            }
        }
        if notes.is_empty() {
            // Safe fallback if a very unusual chord didn't fit
            return build_candidate_voicing(chord, 3, 0, false, params.velocity);
        }
        VoicedChord::from_notes(*chord, &notes, params.velocity)
    }
}

/// Computes a playable 6-string fret assignment (low string index 0 .. high string index 5)
/// honoring a 4-fret hand span and placing the bass/root on the lowest sounded string.
pub fn compute_guitar_voicing(chord: &ChordSpec, tuning: GuitarTuning) -> [Option<u8>; 6] {
    let open = tuning.open_strings();
    let chord_pc_mask = chord.pitch_class_mask();
    let bass_pc = chord.bass.unwrap_or(chord.root).as_u8();

    let mut best_score = i32::MIN;
    let mut best_frets = [None; 6];

    // Search hand positions across fret windows [base_fret ..= base_fret + 3] plus open strings (fret 0)
    for base_fret in 1u8..=10 {
        let max_fret = base_fret + 3;
        let mut candidate = [None; 6];
        let mut covered_pcs = 0u16;
        let mut sounded = 0usize;
        let mut lowest_pc: Option<u8> = None;

        for s in 0..6 {
            let mut chosen: Option<u8> = None;
            let open_pc = open[s] % 12;

            // Check open string if it fits the chord and is reasonable for low hand positions
            if base_fret <= 3 && (chord_pc_mask & (1u16 << open_pc)) != 0 {
                // On strings 0..=1, prefer bass_pc as the lowest note
                if lowest_pc.is_none() {
                    if open_pc == bass_pc {
                        chosen = Some(0);
                    }
                } else {
                    chosen = Some(0);
                }
            }

            if chosen.is_none() {
                for f in base_fret..=max_fret {
                    let pc = (open[s] + f) % 12;
                    if (chord_pc_mask & (1u16 << pc)) != 0 {
                        if lowest_pc.is_none() {
                            if pc == bass_pc {
                                chosen = Some(f);
                                break;
                            }
                        } else {
                            // Prefer pitch classes not yet covered to maximize harmonic completeness
                            if (covered_pcs & (1u16 << pc)) == 0 {
                                chosen = Some(f);
                                break;
                            } else if chosen.is_none() {
                                chosen = Some(f);
                            }
                        }
                    }
                }
            }

            if let Some(f) = chosen {
                let pc = (open[s] + f) % 12;
                candidate[s] = Some(f);
                covered_pcs |= 1u16 << pc;
                sounded += 1;
                if lowest_pc.is_none() {
                    lowest_pc = Some(pc);
                }
            }
        }

        if sounded < 3 || lowest_pc != Some(bass_pc) {
            continue;
        }

        let unique_tones = covered_pcs.count_ones() as i32;
        let total_tones = chord_pc_mask.count_ones() as i32;
        let missing = (chord_pc_mask & !covered_pcs).count_ones() as i32;

        // Favor complete chord tones, 4-6 strings sounded, lower-mid neck positions (frets 1..7)
        let mut score = unique_tones * 30 - missing * 25 + (sounded as i32) * 8;
        if unique_tones == total_tones {
            score += 25;
        }
        if base_fret <= 5 {
            score += 10;
        } else {
            score -= (base_fret as i32 - 5) * 3;
        }

        if score > best_score {
            best_score = score;
            best_frets = candidate;
        }
    }

    best_frets
}

fn pick_smoothest(
    chord: &ChordSpec,
    prev_voicing: Option<&VoicedChord>,
    params: &VoicingParams,
    build: impl Fn(i8, u8) -> VoicedChord,
) -> VoicedChord {
    let Some(prev) = prev_voicing else {
        return build(params.base_octave, params.inversion);
    };
    let num_inv = chord.quality.intervals().len().min(4).max(1) as u8;
    let mut best: Option<(u8, VoicedChord)> = None;
    for oct_delta in [-1i8, 0, 1] {
        let oct = (params.base_octave + oct_delta).clamp(2, 6);
        for inv in 0..num_inv {
            let cand = build(oct, inv);
            let cost = cand.voice_leading_cost_from(prev);
            match &best {
                None => best = Some((cost, cand)),
                Some((bc, _)) if cost < *bc => best = Some((cost, cand)),
                _ => {}
            }
        }
    }
    best.map(|(_, v)| v)
        .unwrap_or_else(|| build(params.base_octave, params.inversion))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tones_core::{ChordQuality, PitchClass};

    #[test]
    fn auto_voice_leading_keeps_ii_v_i_compact() {
        let voicer = AutoVoiceLeadVoicer;
        let params = VoicingParams::default();

        let dm7 = voicer.apply_voicing(&ChordSpec::new(PitchClass::D, ChordQuality::Min7), None, &params);
        let g7 = voicer.apply_voicing(
            &ChordSpec::new(PitchClass::G, ChordQuality::Dom7),
            Some(&dm7),
            &params,
        );
        let cmaj7 = voicer.apply_voicing(
            &ChordSpec::new(PitchClass::C, ChordQuality::Maj7),
            Some(&g7),
            &params,
        );

        assert!(g7.voice_leading_cost_from(&dm7) <= 6);
        assert!(cmaj7.voice_leading_cost_from(&g7) <= 6);
        assert!(g7.shared_tone_count(&dm7) >= 1);
    }

    #[test]
    fn slash_chord_places_bass_lowest() {
        let voicer = BasicInversionVoicer;
        let params = VoicingParams::default();
        let c_over_e = ChordSpec::new(PitchClass::C, ChordQuality::Major).with_bass(PitchClass::E);
        let voiced = voicer.apply_voicing(&c_over_e, None, &params);
        assert!(!voiced.is_empty());
        assert_eq!(voiced.notes_slice()[0] % 12, PitchClass::E.as_u8());
    }

    #[test]
    fn drop2_and_open_voicings_span_wider_than_close_position() {
        let params = VoicingParams {
            add_bass_octave: false,
            ..Default::default()
        };
        let cmaj7 = ChordSpec::new(PitchClass::C, ChordQuality::Maj7);
        let close = BasicInversionVoicer.apply_voicing(&cmaj7, None, &params);
        let drop2 = Drop2Voicer.apply_voicing(&cmaj7, None, &params);
        let open1 = Open1Voicer.apply_voicing(&cmaj7, None, &params);

        let span = |v: &VoicedChord| -> u8 {
            let s = v.notes_slice();
            s.last().copied().unwrap_or(0) - s.first().copied().unwrap_or(0)
        };
        assert!(span(&drop2) > span(&close));
        assert!(span(&open1) > span(&close));
    }

    #[test]
    fn guitar_voicer_produces_playable_four_fret_span() {
        let chord = ChordSpec::new(PitchClass::G, ChordQuality::Major);
        let frets = compute_guitar_voicing(&chord, GuitarTuning::Standard);
        let non_zero: Vec<u8> = frets.iter().filter_map(|&f| f).filter(|&f| f > 0).collect();
        if let (Some(&lo), Some(&hi)) = (non_zero.iter().min(), non_zero.iter().max()) {
            assert!(hi - lo <= 4, "guitar fret span {lo}..={hi} exceeds 4 frets");
        }
        let voiced = GuitarPlayableVoicer.apply_voicing(&chord, None, &VoicingParams::default());
        assert!(voiced.note_count >= 3 && voiced.note_count <= 6);
        assert_eq!(voiced.notes_slice()[0] % 12, PitchClass::G.as_u8());
    }
}
