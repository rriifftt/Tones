use std::fs;
use std::path::PathBuf;

use tones_core::{ExportError, MidiExportSink, ScheduledMidiNote, VoicedChord};

pub const DEFAULT_PPQ: u16 = 480;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum MidiExportFormat {
    Format0SingleTrack,
    Format1MultiTrack,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum MidiExportContentMode {
    VoicedBlockChords,
    RenderedMotions,
}

#[derive(Clone, Debug)]
pub struct ChordMarker {
    pub beat_pos: f64,
    pub label: String,
}

#[derive(Clone, Debug)]
pub struct ExportTrackData {
    pub name: String,
    pub notes: Vec<ScheduledMidiNote>,
}

#[derive(Clone, Debug)]
pub struct SmfExportRequest {
    pub ppq: u16,
    pub tempo_bpm: f64,
    pub time_sig_numerator: u8,
    pub time_sig_denominator: u8,
    pub format: MidiExportFormat,
    pub content_mode: MidiExportContentMode,
    pub embed_chord_markers: bool,
    pub chord_markers: Vec<ChordMarker>,
    pub tracks: Vec<ExportTrackData>,
}

impl Default for SmfExportRequest {
    fn default() -> Self {
        Self {
            ppq: DEFAULT_PPQ,
            tempo_bpm: 120.0,
            time_sig_numerator: 4,
            time_sig_denominator: 4,
            format: MidiExportFormat::Format0SingleTrack,
            content_mode: MidiExportContentMode::VoicedBlockChords,
            embed_chord_markers: true,
            chord_markers: Vec::new(),
            tracks: Vec::new(),
        }
    }
}

/// Helper: builds an SMF export request for a single voiced chord (e.g., dragging a suggestion card).
pub fn build_single_chord_request(
    voiced: &VoicedChord,
    duration_beats: f64,
    tempo_bpm: f64,
    prefer_flats: bool,
) -> SmfExportRequest {
    let dur = duration_beats.max(0.25);
    let mut notes = Vec::with_capacity(voiced.note_count as usize);
    for i in 0..voiced.note_count as usize {
        notes.push(ScheduledMidiNote {
            start_beats: 0.0,
            duration_beats: dur,
            note: voiced.notes[i],
            velocity: voiced.velocities[i],
            channel: voiced.channels[i],
        });
    }
    let label = voiced.spec.display_name_with_flats(prefer_flats);
    SmfExportRequest {
        tempo_bpm: tempo_bpm.clamp(20.0, 300.0),
        chord_markers: vec![ChordMarker {
            beat_pos: 0.0,
            label: label.clone(),
        }],
        tracks: vec![ExportTrackData {
            name: format!("Tones {label}"),
            notes,
        }],
        ..Default::default()
    }
}

/// Helper: builds an SMF export request for a full progression of `(VoicedChord, duration_beats)`.
pub fn build_progression_request(
    chords: &[(VoicedChord, f64)],
    tempo_bpm: f64,
    prefer_flats: bool,
    embed_markers: bool,
) -> SmfExportRequest {
    let mut notes = Vec::new();
    let mut markers = Vec::new();
    let mut cursor = 0.0f64;

    for (voiced, dur) in chords {
        let len = dur.max(0.25);
        if embed_markers {
            markers.push(ChordMarker {
                beat_pos: cursor,
                label: voiced.spec.display_name_with_flats(prefer_flats),
            });
        }
        for i in 0..voiced.note_count as usize {
            notes.push(ScheduledMidiNote {
                start_beats: cursor,
                duration_beats: len,
                note: voiced.notes[i],
                velocity: voiced.velocities[i],
                channel: voiced.channels[i],
            });
        }
        cursor += len;
    }

    SmfExportRequest {
        tempo_bpm: tempo_bpm.clamp(20.0, 300.0),
        embed_chord_markers: embed_markers,
        chord_markers: markers,
        tracks: vec![ExportTrackData {
            name: "Tones Progression".to_string(),
            notes,
        }],
        ..Default::default()
    }
}

fn build_chord_markers(
    chords: &[(VoicedChord, f64)],
    prefer_flats: bool,
    embed_markers: bool,
) -> Vec<ChordMarker> {
    if !embed_markers {
        return Vec::new();
    }
    let mut markers = Vec::with_capacity(chords.len());
    let mut cursor = 0.0f64;
    for (voiced, dur) in chords {
        let len = dur.max(0.25);
        markers.push(ChordMarker {
            beat_pos: cursor,
            label: voiced.spec.display_name_with_flats(prefer_flats),
        });
        cursor += len;
    }
    markers
}

/// Phase 3 Helper: builds a Format 0 SMF export request containing Motion-rendered notes
/// alongside chord-name markers from the progression.
pub fn build_motion_progression_request(
    chords: &[(VoicedChord, f64)],
    rendered_notes: Vec<ScheduledMidiNote>,
    track_name: &str,
    tempo_bpm: f64,
    prefer_flats: bool,
    embed_markers: bool,
) -> SmfExportRequest {
    SmfExportRequest {
        tempo_bpm: tempo_bpm.clamp(20.0, 300.0),
        format: MidiExportFormat::Format0SingleTrack,
        content_mode: MidiExportContentMode::RenderedMotions,
        embed_chord_markers: embed_markers,
        chord_markers: build_chord_markers(chords, prefer_flats, embed_markers),
        tracks: vec![ExportTrackData {
            name: track_name.to_string(),
            notes: rendered_notes,
        }],
        ..Default::default()
    }
}

/// Phase 3 Helper: builds a Format 1 multi-track SMF export request (Track 0 = Tempo + Chord
/// Markers, Track 1..N = individual Arrange lanes such as Chords, Bass, Arp, Melody).
pub fn build_multilane_request(
    chords: &[(VoicedChord, f64)],
    lane_tracks: Vec<ExportTrackData>,
    tempo_bpm: f64,
    prefer_flats: bool,
    embed_markers: bool,
) -> SmfExportRequest {
    let non_empty_tracks: Vec<ExportTrackData> = lane_tracks
        .into_iter()
        .filter(|t| !t.notes.is_empty())
        .collect();

    SmfExportRequest {
        tempo_bpm: tempo_bpm.clamp(20.0, 300.0),
        format: MidiExportFormat::Format1MultiTrack,
        content_mode: MidiExportContentMode::RenderedMotions,
        embed_chord_markers: embed_markers,
        chord_markers: build_chord_markers(chords, prefer_flats, embed_markers),
        tracks: non_empty_tracks,
        ..Default::default()
    }
}

/// Internal raw MIDI event used for deterministic tick sorting.
#[derive(Clone, Debug)]
struct RawTrackEvent {
    tick: u32,
    /// Ordering priority on identical tick:
    /// 0 = Tempo / TimeSig / TrackName meta
    /// 1 = NoteOff (guaranteed BEFORE NoteOn on same tick so shared tones never drop!)
    /// 2 = Chord Marker meta
    /// 3 = NoteOn
    order_priority: u8,
    bytes: Vec<u8>,
}

fn write_vlq(mut value: u32, out: &mut Vec<u8>) {
    let mut buf = [0u8; 5];
    let mut idx = 0usize;
    buf[idx] = (value & 0x7F) as u8;
    value >>= 7;
    while value > 0 {
        idx += 1;
        buf[idx] = ((value & 0x7F) as u8) | 0x80;
        value >>= 7;
    }
    for i in (0..=idx).rev() {
        out.push(buf[i]);
    }
}

fn meta_event(meta_type: u8, payload: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(3 + payload.len());
    bytes.push(0xFF);
    bytes.push(meta_type);
    write_vlq(payload.len() as u32, &mut bytes);
    bytes.extend_from_slice(payload);
    bytes
}

fn build_tempo_and_timesig_events(req: &SmfExportRequest) -> Vec<RawTrackEvent> {
    let mut events = Vec::new();

    // Set Tempo: microseconds per quarter note
    let bpm = req.tempo_bpm.clamp(20.0, 300.0);
    let us_per_quarter = (60_000_000.0 / bpm).round() as u32;
    let tempo_payload = [
        ((us_per_quarter >> 16) & 0xFF) as u8,
        ((us_per_quarter >> 8) & 0xFF) as u8,
        (us_per_quarter & 0xFF) as u8,
    ];
    events.push(RawTrackEvent {
        tick: 0,
        order_priority: 0,
        bytes: meta_event(0x51, &tempo_payload),
    });

    // Time Signature
    let denom_pow = match req.time_sig_denominator {
        1 => 0,
        2 => 1,
        4 => 2,
        8 => 3,
        16 => 4,
        _ => 2,
    };
    let ts_payload = [req.time_sig_numerator.max(1), denom_pow, 24, 8];
    events.push(RawTrackEvent {
        tick: 0,
        order_priority: 0,
        bytes: meta_event(0x58, &ts_payload),
    });

    if req.embed_chord_markers {
        for marker in &req.chord_markers {
            let tick = (marker.beat_pos.max(0.0) * req.ppq as f64).round() as u32;
            events.push(RawTrackEvent {
                tick,
                order_priority: 2,
                bytes: meta_event(0x06, marker.label.as_bytes()),
            });
        }
    }

    events
}

fn encode_track_chunk(mut events: Vec<RawTrackEvent>) -> Vec<u8> {
    events.sort_by(|a, b| {
        a.tick
            .cmp(&b.tick)
            .then_with(|| a.order_priority.cmp(&b.order_priority))
    });

    let mut body = Vec::new();
    let mut prev_tick = 0u32;
    for ev in events {
        let delta = ev.tick.saturating_sub(prev_tick);
        write_vlq(delta, &mut body);
        body.extend_from_slice(&ev.bytes);
        prev_tick = ev.tick;
    }

    // End of Track meta event
    write_vlq(0, &mut body);
    body.extend_from_slice(&[0xFF, 0x2F, 0x00]);

    let mut chunk = Vec::with_capacity(8 + body.len());
    chunk.extend_from_slice(b"MTrk");
    chunk.extend_from_slice(&(body.len() as u32).to_be_bytes());
    chunk.extend_from_slice(&body);
    chunk
}

fn push_note_events(notes: &[ScheduledMidiNote], ppq: u16, out: &mut Vec<RawTrackEvent>) {
    for n in notes {
        let start_tick = (n.start_beats.max(0.0) * ppq as f64).round() as u32;
        let dur_ticks = (n.duration_beats.max(0.05) * ppq as f64).round().max(1.0) as u32;
        let end_tick = start_tick.saturating_add(dur_ticks);
        let ch = n.channel & 0x0F;
        let pitch = n.note & 0x7F;
        let vel = n.velocity.clamp(1, 127);

        out.push(RawTrackEvent {
            tick: start_tick,
            order_priority: 3,
            bytes: vec![0x90 | ch, pitch, vel],
        });
        out.push(RawTrackEvent {
            tick: end_tick,
            order_priority: 1,
            bytes: vec![0x80 | ch, pitch, 0],
        });
    }
}

/// Encodes a `SmfExportRequest` into a valid Standard MIDI File (`.mid`) byte vector.
pub fn encode_smf(req: &SmfExportRequest) -> Result<Vec<u8>, ExportError> {
    let total_notes: usize = req.tracks.iter().map(|t| t.notes.len()).sum();
    if total_notes == 0 {
        return Err(ExportError::EmptyExport);
    }

    let ppq = req.ppq.max(24);
    let mut track_chunks: Vec<Vec<u8>> = Vec::new();

    match req.format {
        MidiExportFormat::Format0SingleTrack => {
            let mut events = build_tempo_and_timesig_events(req);
            if let Some(first) = req.tracks.first() {
                events.push(RawTrackEvent {
                    tick: 0,
                    order_priority: 0,
                    bytes: meta_event(0x03, first.name.as_bytes()),
                });
            }
            for trk in &req.tracks {
                push_note_events(&trk.notes, ppq, &mut events);
            }
            track_chunks.push(encode_track_chunk(events));
        }
        MidiExportFormat::Format1MultiTrack => {
            // Track 0: tempo, time signature, chord markers
            let tempo_events = build_tempo_and_timesig_events(req);
            track_chunks.push(encode_track_chunk(tempo_events));

            for trk in &req.tracks {
                let mut events = vec![RawTrackEvent {
                    tick: 0,
                    order_priority: 0,
                    bytes: meta_event(0x03, trk.name.as_bytes()),
                }];
                push_note_events(&trk.notes, ppq, &mut events);
                track_chunks.push(encode_track_chunk(events));
            }
        }
    }

    let format_word: u16 = match req.format {
        MidiExportFormat::Format0SingleTrack => 0,
        MidiExportFormat::Format1MultiTrack => 1,
    };
    let ntrks: u16 = track_chunks.len() as u16;

    let mut smf = Vec::with_capacity(14 + track_chunks.iter().map(|c| c.len()).sum::<usize>());
    smf.extend_from_slice(b"MThd");
    smf.extend_from_slice(&6u32.to_be_bytes());
    smf.extend_from_slice(&format_word.to_be_bytes());
    smf.extend_from_slice(&ntrks.to_be_bytes());
    smf.extend_from_slice(&ppq.to_be_bytes());
    for chunk in track_chunks {
        smf.extend_from_slice(&chunk);
    }

    Ok(smf)
}

/// Sanitizes a filename stem for safe cross-platform `.mid` saving.
pub fn sanitize_filename_stem(stem: &str) -> String {
    let cleaned: String = stem
        .chars()
        .map(|c| match c {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '_' => c,
            '#' => 's',
            '/' => '_',
            ' ' => '_',
            _ => '_',
        })
        .collect();
    if cleaned.is_empty() {
        "Tones_Export".to_string()
    } else {
        cleaned
    }
}

/// Sink writing `.mid` files into a specified directory (e.g., user export folder or temp folder).
pub struct DirectoryExportSink {
    pub directory: PathBuf,
}

impl DirectoryExportSink {
    pub fn temp_drag_dir() -> Self {
        Self {
            directory: std::env::temp_dir().join("tones_midi_drop"),
        }
    }

    pub fn default_user_export_dir() -> Self {
        let base = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        Self {
            directory: base.join("Documents").join("Tones").join("Exports"),
        }
    }
}

impl MidiExportSink for DirectoryExportSink {
    fn export_smf(&self, filename_stem: &str, smf_bytes: &[u8]) -> Result<PathBuf, ExportError> {
        fs::create_dir_all(&self.directory).map_err(|e| ExportError::Io(e.to_string()))?;
        let file_name = format!("{}.mid", sanitize_filename_stem(filename_stem));
        let path = self.directory.join(file_name);
        fs::write(&path, smf_bytes).map_err(|e| ExportError::Io(e.to_string()))?;
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tones_core::{ChordQuality, ChordSpec, PitchClass};

    #[test]
    fn smf_format0_contains_valid_header_markers_and_eot() {
        let cmaj7 = VoicedChord::from_notes(
            ChordSpec::new(PitchClass::C, ChordQuality::Maj7),
            &[48, 60, 64, 67, 71],
            96,
        );
        let am7 = VoicedChord::from_notes(
            ChordSpec::new(PitchClass::A, ChordQuality::Min7),
            &[45, 60, 64, 67, 69],
            96,
        );

        let req = build_progression_request(&[(cmaj7, 4.0), (am7, 4.0)], 124.0, false, true);
        let bytes = encode_smf(&req).expect("encode_smf should succeed");

        assert_eq!(&bytes[0..4], b"MThd");
        assert_eq!(&bytes[4..8], &6u32.to_be_bytes());
        assert_eq!(&bytes[8..10], &0u16.to_be_bytes()); // Format 0
        assert_eq!(&bytes[10..12], &1u16.to_be_bytes()); // 1 Track
        assert_eq!(&bytes[12..14], &480u16.to_be_bytes()); // 480 PPQ
        assert_eq!(&bytes[14..18], b"MTrk");

        // End of Track marker at end
        assert_eq!(&bytes[bytes.len() - 3..], &[0xFF, 0x2F, 0x00]);

        // Chord name markers should be embedded
        assert!(bytes.windows(5).any(|w| w == b"Cmaj7"));
        assert!(bytes.windows(3).any(|w| w == b"Am7"));
    }

    #[test]
    fn same_tick_boundary_places_note_off_before_note_on() {
        let c1 = VoicedChord::from_notes(
            ChordSpec::new(PitchClass::C, ChordQuality::Major),
            &[60],
            100,
        );
        let c2 = VoicedChord::from_notes(
            ChordSpec::new(PitchClass::A, ChordQuality::Minor),
            &[60], // shared C4 note at tick 1920
            100,
        );
        let req = build_progression_request(&[(c1, 4.0), (c2, 4.0)], 120.0, false, false);
        let bytes = encode_smf(&req).expect("encode_smf should succeed");

        // Find NoteOn C4 at start, then NoteOff C4 MUST precede second NoteOn C4
        let first_on = bytes
            .windows(3)
            .position(|w| w == [0x90, 60, 100])
            .expect("first NoteOn missing");
        let after_first = &bytes[first_on + 3..];
        let first_off = after_first
            .windows(3)
            .position(|w| w == [0x80, 60, 0])
            .expect("NoteOff at boundary missing");
        let second_on = after_first
            .windows(3)
            .position(|w| w == [0x90, 60, 100])
            .expect("second NoteOn missing");

        assert!(
            first_off < second_on,
            "NoteOff must appear before NoteOn on shared-tone boundary tick"
        );
    }

    #[test]
    fn smf_format1_creates_tempo_track_plus_lane_tracks() {
        let req = SmfExportRequest {
            format: MidiExportFormat::Format1MultiTrack,
            tracks: vec![
                ExportTrackData {
                    name: "Chords".to_string(),
                    notes: vec![ScheduledMidiNote {
                        start_beats: 0.0,
                        duration_beats: 4.0,
                        note: 60,
                        velocity: 96,
                        channel: 0,
                    }],
                },
                ExportTrackData {
                    name: "Bass".to_string(),
                    notes: vec![ScheduledMidiNote {
                        start_beats: 0.0,
                        duration_beats: 4.0,
                        note: 36,
                        velocity: 100,
                        channel: 1,
                    }],
                },
            ],
            ..Default::default()
        };
        let bytes = encode_smf(&req).expect("format 1 encode should succeed");
        assert_eq!(&bytes[8..10], &1u16.to_be_bytes()); // Format 1
        assert_eq!(&bytes[10..12], &3u16.to_be_bytes()); // Tempo track + 2 lane tracks
    }

    #[test]
    fn multilane_builder_filters_empty_tracks_and_embeds_markers() {
        let cmaj7 = VoicedChord::from_notes(
            ChordSpec::new(PitchClass::C, ChordQuality::Maj7),
            &[48, 60, 64, 67, 71],
            96,
        );
        let req = build_multilane_request(
            &[(cmaj7, 4.0)],
            vec![
                ExportTrackData {
                    name: "Chords".to_string(),
                    notes: vec![ScheduledMidiNote {
                        start_beats: 0.0,
                        duration_beats: 4.0,
                        note: 60,
                        velocity: 96,
                        channel: 0,
                    }],
                },
                ExportTrackData {
                    name: "EmptyLane".to_string(),
                    notes: Vec::new(),
                },
                ExportTrackData {
                    name: "Bass".to_string(),
                    notes: vec![ScheduledMidiNote {
                        start_beats: 0.0,
                        duration_beats: 2.0,
                        note: 36,
                        velocity: 100,
                        channel: 1,
                    }],
                },
            ],
            128.0,
            false,
            true,
        );
        let bytes = encode_smf(&req).expect("multilane encode should succeed");
        assert_eq!(&bytes[8..10], &1u16.to_be_bytes()); // Format 1
        assert_eq!(&bytes[10..12], &3u16.to_be_bytes()); // Tempo track + Chords + Bass
        assert!(bytes.windows(5).any(|w| w == b"Cmaj7"));
        assert!(bytes.windows(6).any(|w| w == b"Chords"));
        assert!(bytes.windows(4).any(|w| w == b"Bass"));
    }
}
