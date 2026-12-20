use std::fs;
use std::path::PathBuf;

use serde::Deserialize;
use tones_core::{ChordPack, ChordQuality, ChordSpec, PitchClass, ProgressionSlot, ScaleSpec, ScaleTypeId};

#[derive(Deserialize)]
struct ChordEntryJson {
    root: PitchClass,
    quality: ChordQuality,
    #[serde(default)]
    bass: Option<PitchClass>,
    #[serde(default = "default_beats")]
    duration_beats: f64,
}

fn default_beats() -> f64 {
    4.0
}

#[derive(Deserialize)]
struct ChordPackJson {
    id: String,
    name: String,
    genre: String,
    mood: String,
    #[serde(default)]
    description: String,
    tonic: PitchClass,
    scale_type: ScaleTypeId,
    chords: Vec<ChordEntryJson>,
}

impl ChordPackJson {
    fn into_pack(self) -> ChordPack {
        let chords = self
            .chords
            .into_iter()
            .map(|c| {
                let mut spec = ChordSpec::new(c.root, c.quality);
                if let Some(b) = c.bass {
                    spec = spec.with_bass(b);
                }
                ProgressionSlot::new(spec, c.duration_beats)
            })
            .collect();
        ChordPack {
            id: self.id,
            name: self.name,
            genre: self.genre,
            mood: self.mood,
            description: self.description,
            scale: ScaleSpec::new(self.tonic, self.scale_type),
            chords,
        }
    }
}

const BUILTIN_PACK_JSONS: &[&str] = &[
    include_str!("../../../assets/chord_packs/neo_soul_velvet.json"),
    include_str!("../../../assets/chord_packs/jazz_autumn.json"),
    include_str!("../../../assets/chord_packs/cinematic_horizon.json"),
    include_str!("../../../assets/chord_packs/deep_house_midnight.json"),
    include_str!("../../../assets/chord_packs/lofi_rainy.json"),
    include_str!("../../../assets/chord_packs/modern_pop_lift.json"),
];

pub fn user_chord_packs_dir() -> PathBuf {
    let base = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Documents").join("Tones").join("ChordPacks")
}

/// Loads all built-in JSON chord packs plus any custom `.json` packs found in `~/Documents/Tones/ChordPacks`.
pub fn load_all_chord_packs() -> Vec<ChordPack> {
    let mut packs = Vec::with_capacity(BUILTIN_PACK_JSONS.len());
    for raw in BUILTIN_PACK_JSONS {
        if let Ok(parsed) = serde_json::from_str::<ChordPackJson>(raw) {
            packs.push(parsed.into_pack());
        }
    }

    let user_dir = user_chord_packs_dir();
    if let Ok(entries) = fs::read_dir(user_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("json") {
                if let Ok(text) = fs::read_to_string(&path) {
                    if let Ok(parsed) = serde_json::from_str::<ChordPackJson>(&text) {
                        packs.push(parsed.into_pack());
                    }
                }
            }
        }
    }

    packs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_builtin_json_chord_packs_parse_cleanly() {
        let packs = load_all_chord_packs();
        assert!(packs.len() >= 6, "expected at least 6 built-in chord packs");
        for p in &packs {
            assert!(!p.name.is_empty());
            assert!(!p.chords.is_empty(), "pack {} has no chords", p.name);
        }
    }
}
