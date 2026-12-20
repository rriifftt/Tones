# Tones

**Tones** is a modular **chord progression assistant & MIDI generator VST3 plugin** built in Rust with [`nih-plug`](https://github.com/robbert-vdh/nih-plug) and `nih_plug_egui`.

Designed for fast songwriting and arrangement workflows in **Ableton Live** and other VST3 hosts, Tones combines context-aware chord suggestions with automatic smooth voice-leading, one-finger MIDI Bind performance, an optional lightweight preview synth, and Standard MIDI File (`.mid`) export.

---

## Features

### Currently Implemented (Phase 1 MVP)
* **Music Theory Core & Progression Builder (`tones-core`)**:
  * All 12 keys (`C`–`B`) and major/minor/modal scales.
  * Triads, 7ths, extensions (`9`, `11`, `13`), altered chords, and slash chords.
  * Multi-slot progression strip (up to 64 slots) with per-slot duration, click auditioning, reordering, and DAW project state persistence (`serde_json`).
* **Context-Aware Chord Suggestion Engine (`tones-suggest`)**:
  * **Diatonic & Functional Harmony**: Diatonic chords, cadential movement, and substitutions.
  * **Borrowed Chords & Secondary Dominants**: Secondary dominants ($V7/x$), tritone substitutions, and modal interchange.
  * **Automatic Smooth Voice-Leading**: Evaluates common tones and semitone movement cost to suggest smooth inversions.
* **Voicing Engine (`tones-voicing`)**:
  * Root position, inversions, octave shifts, bass separation, and smooth voice-leading transforms.
* **MIDI Export (`tones-midi-export`)**:
  * Standard MIDI File (`.mid`, 480 PPQ, Format 0) export with tempo/time-signature meta events, chord-name markers (`FF 06`), and overlap-safe NoteOff ordering.
  * Export individual suggested chords, selected slots, or the full progression.
* **Real-Time DAW Performance (`tones-vst3`)**:
  * **MIDI Bind**: Trigger progression chords with single keys while passing notes outside the bind range through.
  * **DAW Transport Sync**: Follow host playback and PPQ position with zero hanging notes.
  * **Lightweight Built-In Preview Synth**: Zero-allocation polyphonic preview sound (toggleable ON/OFF with gain control) alongside full VST3 MIDI output.
  * **Real-Time Safe Engine**: Lock-free Triple Buffer synchronization and zero heap allocations in `process()` (`assert_process_allocs` enabled), 0-sample latency.

### Planned Roadmap
* **Phase 2**: Real-time MIDI chord & scale detection (`tones-detect`), extended voicings (`Drop 2`, `Drop 3`, `Open`, `Guitar`), JSON chord packs (`Browse`), and fretboard visualizer.
* **Phase 3**: Motion generators (`Arp`, `Strum`, `Bass Follow`), modulation pathway suggestions, multi-lane `Arrange` view, and SMF Format 1 multi-track export.
* **Phase 4**: Scale-free `Harmonic Universe` exploration, multi-channel `Divisi` voicing, and optional audio chroma chord detection.

---

## Architecture (Cargo Workspace)

```text
Tones/
├── crates/
│   ├── tones-core/          # Pure Rust music theory models & extension traits
│   ├── tones-voicing/       # Pluggable voicing transformation engine
│   ├── tones-suggest/       # Pluggable chord suggestion & voice-leading engine
│   ├── tones-midi-export/   # Standard MIDI File (.mid) encoder & export sinks
│   └── tones-vst3/          # nih-plug VST3 host layer, lock-free RT engine & egui UI
├── xtask/                   # nih_plug_xtask VST3 bundler
└── docs/                    # Specification & detailed architecture documents
```

---

## Building from Source

### Prerequisites
* Rust (stable toolchain via [`rustup`](https://rustup.rs/))
* **Windows**: Microsoft C++ Build Tools (MSVC linker)
* **macOS**: Xcode Command Line Tools (`xcode-select --install`)

### Commands

```bash
# Run all workspace unit tests
cargo test --workspace

# Build the optimized VST3 bundle
cargo xtask bundle tones-vst3 --release
```

The compiled plugin bundle is generated at `target/bundled/Tones.vst3`.

### Installation
* **Windows**: Copy `target/bundled/Tones.vst3` to `C:\Program Files\Common Files\VST3\`.
* **macOS**: Copy `target/bundled/Tones.vst3` to `~/Library/Audio/Plug-Ins/VST3/`.

### Quick Setup in Ableton Live
1. Drop **Tones** onto a MIDI track.
2. On your destination instrument track, set **`MIDI From`** to **Tones** (and select **Tones** in the second dropdown), then set **Monitor** to **`In`**.
3. Optionally mute Tones' internal preview synth when routing to external instruments.

---

## Documentation

* [Specification (Japanese)](docs/Spec.md)
* [Detailed Design (Japanese)](docs/Design.md)

---

## License

Licensed under the [GPL-3.0-or-later](https://www.gnu.org/licenses/gpl-3.0.html) license.
