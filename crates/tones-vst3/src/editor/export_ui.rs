use std::path::PathBuf;

use tones_core::{MidiExportSink, VoicedChord};
use tones_midi_export::{
    build_progression_request, build_single_chord_request, encode_smf, DirectoryExportSink,
};

/// Exports a single voiced chord to `.mid` in the user's Tones Exports directory.
pub fn export_single_chord_file(
    voiced: &VoicedChord,
    duration_beats: f64,
    tempo_bpm: f64,
    prefer_flats: bool,
) -> Result<PathBuf, String> {
    let req = build_single_chord_request(voiced, duration_beats, tempo_bpm, prefer_flats);
    let bytes = encode_smf(&req).map_err(|e| e.to_string())?;
    let name = format!(
        "Tones_{}_{}bpm",
        voiced.spec.display_name_with_flats(prefer_flats),
        tempo_bpm.round() as u32
    );
    let sink = DirectoryExportSink::default_user_export_dir();
    sink.export_smf(&name, &bytes).map_err(|e| e.to_string())
}

/// Exports the full progression to `.mid` in the user's Tones Exports directory.
pub fn export_progression_file(
    chords: &[(VoicedChord, f64)],
    scale_label: &str,
    tempo_bpm: f64,
    prefer_flats: bool,
    embed_markers: bool,
) -> Result<PathBuf, String> {
    let req = build_progression_request(chords, tempo_bpm, prefer_flats, embed_markers);
    let bytes = encode_smf(&req).map_err(|e| e.to_string())?;
    let name = format!(
        "Tones_{}_{}chords_{}bpm",
        scale_label,
        chords.len(),
        tempo_bpm.round() as u32
    );
    let sink = DirectoryExportSink::default_user_export_dir();
    sink.export_smf(&name, &bytes).map_err(|e| e.to_string())
}

/// Opens the export directory in the OS file explorer so `.mid` files can be dragged into any DAW.
pub fn open_export_folder() -> Result<(), String> {
    let dir = DirectoryExportSink::default_user_export_dir().directory;
    let _ = std::fs::create_dir_all(&dir);

    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(&dir)
            .spawn()
            .map_err(|e| e.to_string())?;
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&dir)
            .spawn()
            .map_err(|e| e.to_string())?;
        return Ok(());
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(&dir)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}
