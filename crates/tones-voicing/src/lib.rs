use tones_core::{ChordSpec, FeatureRegistry, VoicedChord, VoicingParams, VoicingPlugin};

pub const ID_AUTO_VOICE_LEAD: &str = "voicing.auto_voice_lead";
pub const ID_BASIC_INVERSION: &str = "voicing.basic_inversion";

/// Registers all Phase 1 built-in voicing plugins into the registry.
pub fn register_default_voicers(registry: &mut FeatureRegistry) {
    registry.register_voicing(Box::new(AutoVoiceLeadVoicer));
    registry.register_voicing(Box::new(BasicInversionVoicer));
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
}
