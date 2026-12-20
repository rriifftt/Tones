use serde::{Deserialize, Serialize};

/// 12-TET pitch class (C = 0 .. B = 11)
#[repr(u8)]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum PitchClass {
    C = 0,
    Cs = 1,
    D = 2,
    Ds = 3,
    E = 4,
    F = 5,
    Fs = 6,
    G = 7,
    Gs = 8,
    A = 9,
    As = 10,
    B = 11,
}

impl PitchClass {
    pub const ALL: [PitchClass; 12] = [
        Self::C,
        Self::Cs,
        Self::D,
        Self::Ds,
        Self::E,
        Self::F,
        Self::Fs,
        Self::G,
        Self::Gs,
        Self::A,
        Self::As,
        Self::B,
    ];

    pub const fn from_u8(val: u8) -> Self {
        match val % 12 {
            0 => Self::C,
            1 => Self::Cs,
            2 => Self::D,
            3 => Self::Ds,
            4 => Self::E,
            5 => Self::F,
            6 => Self::Fs,
            7 => Self::G,
            8 => Self::Gs,
            9 => Self::A,
            10 => Self::As,
            _ => Self::B,
        }
    }

    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    pub const fn transpose(self, semitones: i8) -> Self {
        let v = (self as i16 + semitones as i16).rem_euclid(12) as u8;
        Self::from_u8(v)
    }

    pub const fn interval_to(self, other: Self) -> u8 {
        (other as u8 + 12 - self as u8) % 12
    }

    pub const fn name_sharp(self) -> &'static str {
        match self {
            Self::C => "C",
            Self::Cs => "C#",
            Self::D => "D",
            Self::Ds => "D#",
            Self::E => "E",
            Self::F => "F",
            Self::Fs => "F#",
            Self::G => "G",
            Self::Gs => "G#",
            Self::A => "A",
            Self::As => "A#",
            Self::B => "B",
        }
    }

    pub const fn name_flat(self) -> &'static str {
        match self {
            Self::C => "C",
            Self::Cs => "Db",
            Self::D => "D",
            Self::Ds => "Eb",
            Self::E => "E",
            Self::F => "F",
            Self::Fs => "Gb",
            Self::G => "G",
            Self::Gs => "Ab",
            Self::A => "A",
            Self::As => "Bb",
            Self::B => "B",
        }
    }

    pub const fn name_preferred(self, prefer_flats: bool) -> &'static str {
        if prefer_flats {
            self.name_flat()
        } else {
            self.name_sharp()
        }
    }
}

/// Chord quality defining interval structure from root.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ChordQuality {
    Major,
    Minor,
    Diminished,
    Augmented,
    Sus2,
    Sus4,
    Dom7,
    Maj7,
    Min7,
    HalfDim7,
    Dim7,
    MinMaj7,
    Dom7Sus4,
    Maj9,
    Min9,
    Dom9,
    Add9,
    MinAdd9,
    Min11,
    Dom13,
    Maj13,
    Dom7b9,
    Dom7s9,
    Dom7Alt,
}

impl ChordQuality {
    pub const ALL: [ChordQuality; 24] = [
        Self::Major,
        Self::Minor,
        Self::Diminished,
        Self::Augmented,
        Self::Sus2,
        Self::Sus4,
        Self::Dom7,
        Self::Maj7,
        Self::Min7,
        Self::HalfDim7,
        Self::Dim7,
        Self::MinMaj7,
        Self::Dom7Sus4,
        Self::Maj9,
        Self::Min9,
        Self::Dom9,
        Self::Add9,
        Self::MinAdd9,
        Self::Min11,
        Self::Dom13,
        Self::Maj13,
        Self::Dom7b9,
        Self::Dom7s9,
        Self::Dom7Alt,
    ];

    /// Semitone intervals relative to root (including 0 for root).
    pub const fn intervals(self) -> &'static [u8] {
        match self {
            Self::Major => &[0, 4, 7],
            Self::Minor => &[0, 3, 7],
            Self::Diminished => &[0, 3, 6],
            Self::Augmented => &[0, 4, 8],
            Self::Sus2 => &[0, 2, 7],
            Self::Sus4 => &[0, 5, 7],
            Self::Dom7 => &[0, 4, 7, 10],
            Self::Maj7 => &[0, 4, 7, 11],
            Self::Min7 => &[0, 3, 7, 10],
            Self::HalfDim7 => &[0, 3, 6, 10],
            Self::Dim7 => &[0, 3, 6, 9],
            Self::MinMaj7 => &[0, 3, 7, 11],
            Self::Dom7Sus4 => &[0, 5, 7, 10],
            Self::Maj9 => &[0, 4, 7, 11, 14],
            Self::Min9 => &[0, 3, 7, 10, 14],
            Self::Dom9 => &[0, 4, 7, 10, 14],
            Self::Add9 => &[0, 4, 7, 14],
            Self::MinAdd9 => &[0, 3, 7, 14],
            Self::Min11 => &[0, 3, 7, 10, 14, 17],
            Self::Dom13 => &[0, 4, 7, 10, 14, 21],
            Self::Maj13 => &[0, 4, 7, 11, 14, 21],
            Self::Dom7b9 => &[0, 4, 7, 10, 13],
            Self::Dom7s9 => &[0, 4, 7, 10, 15],
            Self::Dom7Alt => &[0, 4, 8, 10, 13],
        }
    }

    pub const fn symbol(self) -> &'static str {
        match self {
            Self::Major => "",
            Self::Minor => "m",
            Self::Diminished => "dim",
            Self::Augmented => "aug",
            Self::Sus2 => "sus2",
            Self::Sus4 => "sus4",
            Self::Dom7 => "7",
            Self::Maj7 => "maj7",
            Self::Min7 => "m7",
            Self::HalfDim7 => "m7b5",
            Self::Dim7 => "dim7",
            Self::MinMaj7 => "mMaj7",
            Self::Dom7Sus4 => "7sus4",
            Self::Maj9 => "maj9",
            Self::Min9 => "m9",
            Self::Dom9 => "9",
            Self::Add9 => "add9",
            Self::MinAdd9 => "madd9",
            Self::Min11 => "m11",
            Self::Dom13 => "13",
            Self::Maj13 => "maj13",
            Self::Dom7b9 => "7b9",
            Self::Dom7s9 => "7#9",
            Self::Dom7Alt => "7alt",
        }
    }

    pub const fn is_minor_like(self) -> bool {
        matches!(
            self,
            Self::Minor
                | Self::Min7
                | Self::Min9
                | Self::MinAdd9
                | Self::Min11
                | Self::MinMaj7
                | Self::Diminished
                | Self::HalfDim7
                | Self::Dim7
        )
    }
}

/// Abstract chord specification.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ChordSpec {
    pub root: PitchClass,
    pub quality: ChordQuality,
    pub bass: Option<PitchClass>,
    pub extensions_mask: u16,
}

impl ChordSpec {
    pub const fn new(root: PitchClass, quality: ChordQuality) -> Self {
        Self {
            root,
            quality,
            bass: None,
            extensions_mask: 0,
        }
    }

    pub const fn with_bass(mut self, bass: PitchClass) -> Self {
        self.bass = Some(bass);
        self
    }

    /// Returns a 12-bit pitch class mask of all notes in this chord.
    pub fn pitch_class_mask(&self) -> u16 {
        let mut mask = 0u16;
        for &iv in self.quality.intervals() {
            let pc = (self.root.as_u8() + iv) % 12;
            mask |= 1u16 << pc;
        }
        if let Some(bass) = self.bass {
            mask |= 1u16 << bass.as_u8();
        }
        mask
    }

    pub fn display_name(&self) -> String {
        self.display_name_with_flats(false)
    }

    pub fn display_name_with_flats(&self, prefer_flats: bool) -> String {
        let mut s = format!(
            "{}{}",
            self.root.name_preferred(prefer_flats),
            self.quality.symbol()
        );
        if let Some(bass) = self.bass {
            if bass != self.root {
                s.push('/');
                s.push_str(bass.name_preferred(prefer_flats));
            }
        }
        s
    }
}

/// Concrete voiced chord ready for audio-thread playback (stack-only, Copy, zero-alloc).
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoicedChord {
    pub spec: ChordSpec,
    pub notes: [u8; 12],
    pub velocities: [u8; 12],
    pub channels: [u8; 12],
    pub note_count: u8,
}

impl Default for VoicedChord {
    fn default() -> Self {
        Self {
            spec: ChordSpec::new(PitchClass::C, ChordQuality::Major),
            notes: [0; 12],
            velocities: [96; 12],
            channels: [0; 12],
            note_count: 0,
        }
    }
}

impl VoicedChord {
    pub fn from_notes(spec: ChordSpec, raw_notes: &[u8], default_velocity: u8) -> Self {
        let mut notes = [0u8; 12];
        let mut count = 0usize;
        for &n in raw_notes {
            if n <= 127 && count < 12 && !notes[..count].contains(&n) {
                notes[count] = n;
                count += 1;
            }
        }
        notes[..count].sort_unstable();
        Self {
            spec,
            notes,
            velocities: [default_velocity.clamp(1, 127); 12],
            channels: [0; 12],
            note_count: count as u8,
        }
    }

    pub fn notes_slice(&self) -> &[u8] {
        &self.notes[..self.note_count as usize]
    }

    pub fn is_empty(&self) -> bool {
        self.note_count == 0
    }

    pub fn average_pitch(&self) -> f32 {
        let slice = self.notes_slice();
        if slice.is_empty() {
            return 60.0;
        }
        let sum: u32 = slice.iter().map(|&n| n as u32).sum();
        sum as f32 / slice.len() as f32
    }

    pub fn pitch_class_mask(&self) -> u16 {
        let mut mask = 0u16;
        for &n in self.notes_slice() {
            mask |= 1u16 << (n % 12);
        }
        mask
    }

    /// Counts how many pitch classes are shared with another voiced chord.
    pub fn shared_tone_count(&self, other: &VoicedChord) -> u8 {
        (self.pitch_class_mask() & other.pitch_class_mask()).count_ones() as u8
    }

    /// Computes total voice-leading movement cost from `prev` to `self`.
    /// Lower values indicate smoother voice leading.
    pub fn voice_leading_cost_from(&self, prev: &VoicedChord) -> u8 {
        let prev_notes = prev.notes_slice();
        let curr_notes = self.notes_slice();
        if prev_notes.is_empty() || curr_notes.is_empty() {
            return 0;
        }

        // Ignore lowest bass note when computing upper-voice smoothness if both have >= 3 notes.
        let prev_upper = if prev_notes.len() >= 3 {
            &prev_notes[1..]
        } else {
            prev_notes
        };
        let curr_upper = if curr_notes.len() >= 3 {
            &curr_notes[1..]
        } else {
            curr_notes
        };

        let mut total_dist: f32 = 0.0;
        for &cn in curr_upper {
            let min_d = prev_upper
                .iter()
                .map(|&pn| (cn as i16 - pn as i16).unsigned_abs())
                .min()
                .unwrap_or(0);
            total_dist += min_d as f32;
        }

        let prev_avg = prev_upper.iter().map(|&n| n as f32).sum::<f32>() / prev_upper.len() as f32;
        let curr_avg = curr_upper.iter().map(|&n| n as f32).sum::<f32>() / curr_upper.len() as f32;
        total_dist += 0.5 * (curr_avg - prev_avg).abs();

        total_dist.round().clamp(0.0, 255.0) as u8
    }
}

/// Supported musical scale / mode types.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ScaleTypeId {
    Major,
    NaturalMinor,
    HarmonicMinor,
    MelodicMinor,
    Dorian,
    Phrygian,
    Lydian,
    Mixolydian,
    Locrian,
    MajorPentatonic,
    MinorPentatonic,
}

impl ScaleTypeId {
    pub const ALL: [ScaleTypeId; 11] = [
        Self::Major,
        Self::NaturalMinor,
        Self::HarmonicMinor,
        Self::MelodicMinor,
        Self::Dorian,
        Self::Phrygian,
        Self::Lydian,
        Self::Mixolydian,
        Self::Locrian,
        Self::MajorPentatonic,
        Self::MinorPentatonic,
    ];

    pub const fn intervals(self) -> &'static [u8] {
        match self {
            Self::Major => &[0, 2, 4, 5, 7, 9, 11],
            Self::NaturalMinor => &[0, 2, 3, 5, 7, 8, 10],
            Self::HarmonicMinor => &[0, 2, 3, 5, 7, 8, 11],
            Self::MelodicMinor => &[0, 2, 3, 5, 7, 9, 11],
            Self::Dorian => &[0, 2, 3, 5, 7, 9, 10],
            Self::Phrygian => &[0, 1, 3, 5, 7, 8, 10],
            Self::Lydian => &[0, 2, 4, 6, 7, 9, 11],
            Self::Mixolydian => &[0, 2, 4, 5, 7, 9, 10],
            Self::Locrian => &[0, 1, 3, 5, 6, 8, 10],
            Self::MajorPentatonic => &[0, 2, 4, 7, 9],
            Self::MinorPentatonic => &[0, 3, 5, 7, 10],
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Major => "Major (Ionian)",
            Self::NaturalMinor => "Natural Minor (Aeolian)",
            Self::HarmonicMinor => "Harmonic Minor",
            Self::MelodicMinor => "Melodic Minor",
            Self::Dorian => "Dorian",
            Self::Phrygian => "Phrygian",
            Self::Lydian => "Lydian",
            Self::Mixolydian => "Mixolydian",
            Self::Locrian => "Locrian",
            Self::MajorPentatonic => "Major Pentatonic",
            Self::MinorPentatonic => "Minor Pentatonic",
        }
    }

    pub const fn is_minor_family(self) -> bool {
        matches!(
            self,
            Self::NaturalMinor
                | Self::HarmonicMinor
                | Self::MelodicMinor
                | Self::Dorian
                | Self::Phrygian
                | Self::Locrian
                | Self::MinorPentatonic
        )
    }
}

/// Active key and scale specification with precomputed 12-bit pitch class mask.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ScaleSpec {
    pub tonic: PitchClass,
    pub pitch_mask: u16,
    pub scale_type_id: ScaleTypeId,
}

impl ScaleSpec {
    pub fn new(tonic: PitchClass, scale_type_id: ScaleTypeId) -> Self {
        let mut mask = 0u16;
        for &iv in scale_type_id.intervals() {
            let pc = (tonic.as_u8() + iv) % 12;
            mask |= 1u16 << pc;
        }
        Self {
            tonic,
            pitch_mask: mask,
            scale_type_id,
        }
    }

    pub fn prefer_flats(&self) -> bool {
        matches!(
            self.tonic,
            PitchClass::F | PitchClass::As | PitchClass::Ds | PitchClass::Gs | PitchClass::Cs
        ) || (self.scale_type_id.is_minor_family()
            && matches!(self.tonic, PitchClass::C | PitchClass::D | PitchClass::G))
    }

    pub const fn contains_pc(&self, pc: PitchClass) -> bool {
        (self.pitch_mask & (1u16 << pc.as_u8())) != 0
    }

    pub fn is_chord_diatonic(&self, chord: &ChordSpec) -> bool {
        let mask = chord.pitch_class_mask();
        (mask & self.pitch_mask) == mask
    }

    /// Builds diatonic triads or seventh chords on each degree of a 7-note scale.
    /// For pentatonic scales, derives from the parent Major or NaturalMinor scale.
    pub fn diatonic_chords(&self, use_sevenths: bool) -> Vec<(usize, ChordSpec)> {
        let effective_type = match self.scale_type_id {
            ScaleTypeId::MajorPentatonic => ScaleTypeId::Major,
            ScaleTypeId::MinorPentatonic => ScaleTypeId::NaturalMinor,
            other => other,
        };
        let ivs = effective_type.intervals();
        let n = ivs.len();
        let mut result = Vec::with_capacity(n);

        for deg in 0..n {
            let root_iv = ivs[deg];
            let third_iv = (ivs[(deg + 2) % n] + if deg + 2 >= n { 12 } else { 0 }) - root_iv;
            let fifth_iv = (ivs[(deg + 4) % n] + if deg + 4 >= n { 12 } else { 0 }) - root_iv;
            let seventh_iv = (ivs[(deg + 6) % n] + if deg + 6 >= n { 12 } else { 0 }) - root_iv;

            let quality = if use_sevenths {
                match (third_iv, fifth_iv, seventh_iv) {
                    (4, 7, 11) => ChordQuality::Maj7,
                    (4, 7, 10) => ChordQuality::Dom7,
                    (3, 7, 10) => ChordQuality::Min7,
                    (3, 6, 10) => ChordQuality::HalfDim7,
                    (3, 6, 9) => ChordQuality::Dim7,
                    (3, 7, 11) => ChordQuality::MinMaj7,
                    (4, 8, 11) => ChordQuality::Augmented,
                    _ => ChordQuality::Major,
                }
            } else {
                match (third_iv, fifth_iv) {
                    (4, 7) => ChordQuality::Major,
                    (3, 7) => ChordQuality::Minor,
                    (3, 6) => ChordQuality::Diminished,
                    (4, 8) => ChordQuality::Augmented,
                    _ => ChordQuality::Major,
                }
            };

            let root = self.tonic.transpose(root_iv as i8);
            result.push((deg, ChordSpec::new(root, quality)));
        }
        result
    }

    /// Computes Roman numeral analysis string relative to this scale tonic.
    pub fn roman_numeral(&self, chord: &ChordSpec) -> String {
        let iv = self.tonic.interval_to(chord.root);
        let base_upper = match iv {
            0 => "I",
            1 => "bII",
            2 => "II",
            3 => "bIII",
            4 => "III",
            5 => "IV",
            6 => "#IV",
            7 => "V",
            8 => "bVI",
            9 => "VI",
            10 => "bVII",
            _ => "VII",
        };

        let numeral = if chord.quality.is_minor_like() {
            base_upper.to_lowercase()
        } else {
            base_upper.to_string()
        };

        let suffix = match chord.quality {
            ChordQuality::Major | ChordQuality::Minor => "",
            ChordQuality::Diminished => "°",
            ChordQuality::Augmented => "+",
            ChordQuality::Sus2 => "sus2",
            ChordQuality::Sus4 => "sus4",
            ChordQuality::Dom7 => "7",
            ChordQuality::Maj7 => "maj7",
            ChordQuality::Min7 => "7",
            ChordQuality::HalfDim7 => "ø7",
            ChordQuality::Dim7 => "°7",
            ChordQuality::MinMaj7 => "Maj7",
            ChordQuality::Dom7Sus4 => "7sus4",
            ChordQuality::Maj9 => "maj9",
            ChordQuality::Min9 => "9",
            ChordQuality::Dom9 => "9",
            ChordQuality::Add9 | ChordQuality::MinAdd9 => "add9",
            ChordQuality::Min11 => "11",
            ChordQuality::Dom13 => "13",
            ChordQuality::Maj13 => "maj13",
            ChordQuality::Dom7b9 => "7b9",
            ChordQuality::Dom7s9 => "7#9",
            ChordQuality::Dom7Alt => "7alt",
        };

        format!("{numeral}{suffix}")
    }
}

/// A slot inside the main progression builder.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProgressionSlot {
    pub chord: ChordSpec,
    pub duration_beats: f64,
    #[serde(default)]
    pub voicing_override: Option<String>,
}

impl ProgressionSlot {
    pub fn new(chord: ChordSpec, duration_beats: f64) -> Self {
        Self {
            chord,
            duration_beats: duration_beats.clamp(0.25, 32.0),
            voicing_override: None,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct BeatRange {
    pub start_beats: f64,
    pub end_beats: f64,
}

impl BeatRange {
    pub fn duration(&self) -> f64 {
        (self.end_beats - self.start_beats).max(0.0)
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TrackRole {
    Chord,
    Arp,
    Bass,
    Melody,
}

impl TrackRole {
    pub const ALL: [TrackRole; 4] = [Self::Chord, Self::Bass, Self::Arp, Self::Melody];

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Chord => "Chords",
            Self::Arp => "Arp",
            Self::Bass => "Bass",
            Self::Melody => "Melody",
        }
    }
}

/// A scheduled MIDI note event in beat units (used by Motion plugins, unlocked Arrange lanes, and SMF export).
#[derive(Copy, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScheduledMidiNote {
    pub start_beats: f64,
    pub duration_beats: f64,
    pub note: u8,
    pub velocity: u8,
    pub channel: u8,
}

/// A single lane inside the Phase 3 multi-lane Arrange timeline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ArrangeLaneData {
    pub id: String,
    pub name: String,
    pub role: TrackRole,
    pub motion_plugin_id: String,
    pub midi_channel: u8,
    pub octave_offset: i8,
    pub muted: bool,
    pub solo: bool,
    /// When true, notes are automatically generated from the progression via `motion_plugin_id`.
    /// When false, `custom_notes` are played/exported and can be edited manually.
    pub locked: bool,
    #[serde(default)]
    pub custom_notes: Vec<ScheduledMidiNote>,
}

impl ArrangeLaneData {
    pub fn default_lanes() -> Vec<Self> {
        vec![
            Self {
                id: "lane.chords".to_string(),
                name: "Chords".to_string(),
                role: TrackRole::Chord,
                motion_plugin_id: "motion.block_chord".to_string(),
                midi_channel: 0,
                octave_offset: 0,
                muted: false,
                solo: false,
                locked: true,
                custom_notes: Vec::new(),
            },
            Self {
                id: "lane.bass".to_string(),
                name: "Bass".to_string(),
                role: TrackRole::Bass,
                motion_plugin_id: "motion.bass_root_fifth".to_string(),
                midi_channel: 1,
                octave_offset: 0,
                muted: true,
                solo: false,
                locked: true,
                custom_notes: Vec::new(),
            },
            Self {
                id: "lane.arp".to_string(),
                name: "Arp".to_string(),
                role: TrackRole::Arp,
                motion_plugin_id: "motion.arp_up_16th".to_string(),
                midi_channel: 2,
                octave_offset: 0,
                muted: true,
                solo: false,
                locked: true,
                custom_notes: Vec::new(),
            },
            Self {
                id: "lane.melody".to_string(),
                name: "Melody".to_string(),
                role: TrackRole::Melody,
                motion_plugin_id: "motion.melody_top_line".to_string(),
                midi_channel: 3,
                octave_offset: 0,
                muted: true,
                solo: false,
                locked: true,
                custom_notes: Vec::new(),
            },
        ]
    }
}

/// A named sketch progression lane for comparing & swapping alternative chord ideas (Phase 3).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SketchLane {
    pub name: String,
    pub slots: Vec<ProgressionSlot>,
}

/// A multi-chord modulation bridge pathway from the current scale to a destination scale (Phase 3).
#[derive(Clone, Debug, PartialEq)]
pub struct ModulationPathway {
    pub label: String,
    pub description: String,
    pub target_scale: ScaleSpec,
    pub chords: Vec<ChordSpec>,
    pub roman_numerals: Vec<String>,
    pub score: f32,
}

/// Parameters controlling how a VoicingPlugin transforms a ChordSpec into a VoicedChord.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoicingParams {
    /// Target octave for chord center (C3 = 48, C4 = 60). Default 4 (= C4 region).
    pub base_octave: i8,
    /// Explicit inversion (0 = root, 1 = 1st, 2 = 2nd, 3 = 3rd) when not auto voice-leading.
    pub inversion: u8,
    /// Whether to double the bass/root an octave below the upper structure.
    pub add_bass_octave: bool,
    /// Default MIDI note velocity (1..=127).
    pub velocity: u8,
}

impl Default for VoicingParams {
    fn default() -> Self {
        Self {
            base_octave: 4,
            inversion: 0,
            add_bass_octave: true,
            velocity: 96,
        }
    }
}

/// Category assigned to a chord suggestion for UI filtering and grouping.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SuggestionCategory {
    Diatonic,
    Borrowed,
    SecondaryDominant,
    Substitution,
    Adventurous,
    Modulation,
}

impl SuggestionCategory {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Diatonic => "Diatonic",
            Self::Borrowed => "Borrowed / Modal",
            Self::SecondaryDominant => "Secondary Dom",
            Self::Substitution => "Substitution",
            Self::Adventurous => "Adventurous",
            Self::Modulation => "Modulation",
        }
    }
}

/// Context passed into every SuggestionPlugin.
#[derive(Clone, Debug)]
pub struct SuggestionContext {
    pub scale: ScaleSpec,
    pub prev_chord: Option<VoicedChord>,
    pub target_slot_chord: Option<ChordSpec>,
    pub progression_history: Vec<ChordSpec>,
    pub destination_scale: Option<ScaleSpec>,
    pub prefer_sevenths: bool,
    pub voicing_params: VoicingParams,
}

/// A single suggested chord with precomputed voicing, Roman numeral, and scores.
#[derive(Clone, Debug)]
pub struct ChordSuggestion {
    pub chord: ChordSpec,
    pub preview_voicing: VoicedChord,
    pub category: SuggestionCategory,
    pub roman_numeral: String,
    pub reason_tag: String,
    pub function_score: f32,
    pub total_score: f32,
    pub voice_leading_cost: u8,
    pub shared_tones_count: u8,
    pub plugin_id: &'static str,
}

/// Supported 6-string guitar tunings (Phase 2 fretboard & guitar voicing).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GuitarTuning {
    Standard,
    DropD,
    OpenG,
    Dadgad,
}

impl Default for GuitarTuning {
    fn default() -> Self {
        Self::Standard
    }
}

impl GuitarTuning {
    pub const ALL: [GuitarTuning; 4] = [Self::Standard, Self::DropD, Self::OpenG, Self::Dadgad];

    /// Open string MIDI note numbers from low string (6th) to high string (1st).
    pub const fn open_strings(self) -> [u8; 6] {
        match self {
            Self::Standard => [40, 45, 50, 55, 59, 64], // E2 A2 D3 G3 B3 E4
            Self::DropD => [38, 45, 50, 55, 59, 64],    // D2 A2 D3 G3 B3 E4
            Self::OpenG => [38, 43, 50, 55, 59, 62],    // D2 G2 D3 G3 B3 D4
            Self::Dadgad => [38, 45, 50, 55, 57, 62],   // D2 A2 D3 G3 A3 D4
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Standard => "Standard (EADGBE)",
            Self::DropD => "Drop D (DADGBE)",
            Self::OpenG => "Open G (DGDGBD)",
            Self::Dadgad => "DADGAD",
        }
    }

    pub const fn string_labels(self) -> [&'static str; 6] {
        match self {
            Self::Standard => ["E", "A", "D", "G", "B", "e"],
            Self::DropD => ["D", "A", "D", "G", "B", "e"],
            Self::OpenG => ["D", "G", "D", "G", "B", "d"],
            Self::Dadgad => ["D", "A", "D", "G", "A", "d"],
        }
    }
}

/// Serializable JSON chord pack definition (Phase 2 Browse Packs).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChordPack {
    pub id: String,
    pub name: String,
    pub genre: String,
    pub mood: String,
    #[serde(default)]
    pub description: String,
    pub scale: ScaleSpec,
    pub chords: Vec<ProgressionSlot>,
}

/// Result returned by a DetectorPlugin (Phase 2+).
#[derive(Clone, Debug, Default)]
pub struct DetectionResult {
    pub detected_chord: Option<ChordSpec>,
    pub candidate_scales: Vec<(ScaleSpec, f32)>,
}

/// Error type for MIDI export sinks.
#[derive(Clone, Debug)]
pub enum ExportError {
    Io(String),
    EmptyExport,
    UnsupportedPlatform(String),
}

impl std::fmt::Display for ExportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "I/O error: {e}"),
            Self::EmptyExport => write!(f, "No chords or notes to export"),
            Self::UnsupportedPlatform(msg) => write!(f, "Unsupported platform: {msg}"),
        }
    }
}

impl std::error::Error for ExportError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c_major_diatonic_sevenths_are_accurate() {
        let scale = ScaleSpec::new(PitchClass::C, ScaleTypeId::Major);
        let chords = scale.diatonic_chords(true);
        assert_eq!(chords.len(), 7);
        assert_eq!(chords[0].1.display_name(), "Cmaj7");
        assert_eq!(chords[1].1.display_name(), "Dm7");
        assert_eq!(chords[2].1.display_name(), "Em7");
        assert_eq!(chords[3].1.display_name(), "Fmaj7");
        assert_eq!(chords[4].1.display_name(), "G7");
        assert_eq!(chords[5].1.display_name(), "Am7");
        assert_eq!(chords[6].1.display_name(), "Bm7b5");
    }

    #[test]
    fn voice_leading_cost_prefers_shared_tones() {
        let dm7 = VoicedChord::from_notes(
            ChordSpec::new(PitchClass::D, ChordQuality::Min7),
            &[50, 60, 65, 69], // D3, C4, F4, A4
            96,
        );
        let g7_smooth = VoicedChord::from_notes(
            ChordSpec::new(PitchClass::G, ChordQuality::Dom7),
            &[43, 59, 65, 67], // G2, B3, F4, G4 (C->B 1st, F->F 0st, A->G 2st)
            96,
        );
        let g7_far = VoicedChord::from_notes(
            ChordSpec::new(PitchClass::G, ChordQuality::Dom7),
            &[55, 71, 74, 77], // Much higher jump
            96,
        );
        assert!(g7_smooth.voice_leading_cost_from(&dm7) < g7_far.voice_leading_cost_from(&dm7));
    }

    #[test]
    fn roman_numeral_formats_diatonic_and_borrowed() {
        let scale = ScaleSpec::new(PitchClass::C, ScaleTypeId::Major);
        assert_eq!(
            scale.roman_numeral(&ChordSpec::new(PitchClass::D, ChordQuality::Min7)),
            "ii7"
        );
        assert_eq!(
            scale.roman_numeral(&ChordSpec::new(PitchClass::G, ChordQuality::Dom7)),
            "V7"
        );
        assert_eq!(
            scale.roman_numeral(&ChordSpec::new(PitchClass::Gs, ChordQuality::Maj7)),
            "bVImaj7"
        );
    }
}
