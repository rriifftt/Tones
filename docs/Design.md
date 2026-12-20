# Tones 詳細設計書（Design Document）

本書は、Scaler 3 の音楽理論支援・コード進行構築ワークフローをリファレンスとし、Rust（`nih-plug` + `nih_plug_egui`）を用いて段階的（フェーズ分割）に実装・拡張可能な **モジュラー／プラグイン式 コード進行支援＆MIDI生成 VST3 プラグイン「Tones」** の詳細設計書である。

---

## 1. 概要と設計スコープ

### 1.1 プロジェクトの目的
音楽理論の専門知識がなくても直感的に洗練されたコード進行・ボイシングを発見でき、作成したフレーズや和音を即座に DAW 上のトラックへ展開できる軽量・高速な VST3 プラグインを Rust で構築する。

### 1.2 スコープ定義（Must-Haves & Non-Goals）

| 区分 | 機能・要件 | 方針・理由 |
| :--- | :--- | :--- |
| **必須（Core / Phase 1〜）** | **VST3 プラグイン動作** | Windows / macOS 主要 DAW（Ableton Live, Cubase, Logic Pro※, Reaper, Studio One, FL Studio 等）の MIDI / Instrument トラック上で動作。（※Logic Pro 向けには必要に応じて同一 `nih-plug` 基盤から CLAP 等も出力可能だが主対象は VST3 とする） |
| **必須（Core / Phase 1〜）** | **コード提案エンジン（Chord Suggestion）** | 現在のキー／スケールおよび直前のコード文脈から、ダイアトニック・借用和音・セカンダリードミナント・スムーズなボイスリーディング候補を提案する機能。アルゴリズムをプラグイン式に増設可能にする。 |
| **必須（Core / Phase 1〜）** | **MIDI 書き出し（MIDI Export & D&D）** | 単一コード（提案候補含む）、コード進行全体、またはアレンジレーンを Standard MIDI File（`.mid` Format 0 / Format 1）としてファイル保存および **DAW タイムラインへ直接ドラッグ＆ドロップ** する機能。 |
| **必須（Architecture）** | **モジュール式・内部プラグイン式設計** | フェーズ1〜4へ分割実装できるよう、音楽理論コア・提案器・ボイシング変換器・Motion生成器・検出器・UIタブを Trait 境界と Cargo Workspace で疎結合化する。 |
| **対象外（Non-Goal）** | **スタンドアロン動作** | **実装しない**。DAW との連携に特化することでオーディオデバイス管理・OS MIDI ドライバ管理の複雑性を排除する（`nih_export_standalone!` は使用せず `nih_export_vst3!` のみ公開）。 |
| **対象外（Non-Goal）** | **外部 VST / AU プラグインホスティング** | **実装しない**。音作りは DAW 側の後続トラック／インストゥルメントに委譲する（ただし、配線なしでも即座に和音を試聴できる最小限のゼロアロケーション内蔵プレビュー音のみトレイト分離で搭載し、ワンクリックで Mute 可能とする）。 |

---

## 2. アーキテクチャ原則とモジュラー／内部プラグイン設計

### 2.1 設計の3大原則

1. **リアルタイム安全性（Real-Time Audio/MIDI Safety）**
   * `Plugin::process()`（オーディオスレッド）内でのヒープアロケーション（`Vec`, `Box`, `String`, `HashMap` 等）、ミューテックスロック（`Mutex`, `RwLock`）、ファイル I/O、および重い音楽理論グラフ探索を**完全禁止**する。
   * コード提案計算・ボイシング展開・SMF バイナリ生成はすべて **UI／ワーカースレッド側**で実行し、オーディオスレッドへはプリコンパイル済みの固定長構造体（`RealtimePlaybackPlan`）を **Lock-Free Triple Buffer** 経由で受け渡す。
2. **DAW 互換 VST3 ルーティング設計**
   * Ableton Live 等の主要 DAW では「オーディオ出力を持たない純粋な MIDI Effect VST3」を MIDI トラックに挿入できない／他トラックの `MIDI From` に指定できない仕様制限がある。
   * これを回避するため、`Vst3SubCategory::Instrument` として宣言し、0入力（Phase 4 のオーディオ検出拡張時はオプション 2ch 入力バス追加）・**2ch ステレオ出力**を持たせる。また、`MIDI_INPUT = MidiConfig::MidiCCs` および `MIDI_OUTPUT = MidiConfig::MidiCCs` を有効化する。
3. **マイクロカーネル＋内部プラグイン（Trait Registry）アーキテクチャ**
   * フェーズが進むたびにコアエンジンや UI 骨格を書き換える手戻りを防ぐため、最初から拡張ポイント（Extension Traits）を定義し、各フェーズは「新しいプラグイン実装構造体を `PluginRegistry` に登録するだけ」で機能追加できる構造とする。

### 2.2 Cargo Workspace（マルチクレート）構成

DAW 非依存のロジックを独立クレートに切り出すことで、高速な単体テストと厳格な依存方向（単方向依存）を強制する。

```text
Tones/
├── .cargo/
│   └── config.toml                 # cargo xtask エイリアス定義
├── Cargo.toml                      # Workspace ルート定義
├── bundler.toml                    # VST3 バンドル定義 (Tones.vst3)
├── docs/
│   └── Design.md                   # 詳細設計書（本書）
├── assets/
│   └── chord_packs/                # データ駆動コードセット定義 (.json)
├── xtask/                          # nih_plug_xtask バンドラ
└── crates/
    ├── tones-core/                 # [Pure Rust] 音楽理論プリミティブ、コード/スケール/ボイシング型、拡張Trait定義
    ├── tones-suggest/              # [Pure Rust] コード提案プラグイン群 & ボイスリーディング評価エンジン (必須)
    ├── tones-voicing/              # [Pure Rust] ボイシング変換プラグイン群 (Inversion, Drop2/3, Open, Guitar, Divisi)
    ├── tones-motion/               # [Pure Rust] 演奏パターン生成プラグイン群 (Block, Arp, Strum, BassFollow)
    ├── tones-detect/               # [Pure Rust] MIDI (および将来 Audio) からのコード・スケール逆引き検出器
    ├── tones-midi-export/          # [Pure Rust] SMF (.mid Format 0/1) エンコーダ & OS D&D 書き出しシンク (必須)
    └── tones-vst3/                 # [VST3 Host Layer] nih-plug 実装、TripleBuffer 同期、リアルタイム再生、egui UI
        └── src/
            ├── lib.rs              # Tones 構造体、Plugin / Vst3Plugin 実装 (Standalone 非対応)
            ├── params.rs           # DAW オートメーション公開パラメータ
            ├── sync.rs             # Lock-Free TripleBuffer & Atomic UI Feedback
            ├── project_state.rs    # PersistentField バージョン付き JSON シリアライズ
            ├── rt_engine/          # オーディオスレッド専用・ゼロアロケーション再生エンジン
            │   ├── mod.rs          # トランスポート同期、MIDI Bind トリガー解決
            │   ├── voice_mgr.rs    # ActiveVoiceTracker (Hanging Note 防止)
            │   └── preview_synth.rs# PreviewSynth トレイト & 軽量内蔵エレピ風シンセ / SilentSynth
            └── editor/             # nih_plug_egui モジュラーUI
                ├── mod.rs          # EditorShell & EditorPagePlugin タブ管理
                ├── drag_drop.rs    # DAW へのネイティブ .mid ファイルドラッグ＆ドロップ機構
                ├── widgets/        # 共通ウィジェット (ChordCard, ProgressionStrip, KeyboardView)
                └── pages/          # フェーズ別追加ページ (CreateSuggestPage, BrowsePage, ColorsPage, ArrangePage)
```

### 2.3 クレート間依存グラフとシステム全体データフロー

```mermaid
flowchart TB
    subgraph PureRust["Pure Rust Domain Crates (No DAW / GUI Dependencies)"]
        Core["tones-core\n(Theory Models & Extension Traits)"]
        Suggest["tones-suggest\n(Suggestion Plugins - MUST)"]
        Voicing["tones-voicing\n(Voicing Transform Plugins)"]
        Motion["tones-motion\n(Arp / Strum / Bass Plugins)"]
        Detect["tones-detect\n(MIDI / Scale Detector Plugins)"]
        MidiExp["tones-midi-export\n(SMF Format 0/1 Encoder - MUST)"]
    end

    subgraph VstLayer["tones-vst3 (VST3 Plugin Crate)"]
        Registry["FeatureRegistry\n(Pluggable Engines & Data Packs)"]
        UI["Modular egui Editor\n(Pages + Progression Strip + D&D)"]
        PlanCompiler["PlaybackPlanCompiler\n(Compiles Chords + Motions -> Fixed POD)"]
        TB["Lock-Free TripleBuffer\n(3x RealtimePlaybackPlan)"]
        AtomicFB["AtomicFeedback\n(Active Notes [AtomicU64; 2] & Playhead)"]
        RTEngine["Real-Time Audio/MIDI Engine\n(Zero-Alloc / Wait-Free)"]
    end

    subgraph Host["DAW Host & OS"]
        DAWMidiIn["VST3 MIDI Input\n(MIDI Bind / Chord Detect)"]
        DAWTransport["DAW Transport\n(BPM / PPQ / Playing)"]
        DAWMidiOut["VST3 MIDI Output\n(To Synth Tracks)"]
        DAWAudioOut["VST3 Stereo Out\n(Optional Preview Synth / Dummy Zero)"]
        DAWTimeline["DAW Track Timeline / OS File\n(.mid Drag & Drop / Save)"]
    end

    Suggest --> Core
    Voicing --> Core
    Motion --> Core
    Detect --> Core
    MidiExp --> Core

    Registry --> Suggest
    Registry --> Voicing
    Registry --> Motion
    Registry --> Detect
    UI --> Registry
    UI --> MidiExp
    UI -->|".mid Export / OS File Drag"| DAWTimeline
    UI --> PlanCompiler
    PlanCompiler -->|"Publish Snapshot"| TB
    TB -->|"Wait-Free Swap"| RTEngine

    DAWMidiIn --> RTEngine
    DAWTransport --> RTEngine
    RTEngine --> DAWMidiOut
    RTEngine --> DAWAudioOut
    RTEngine -->|"Atomic Store"| AtomicFB
    AtomicFB -->|"60fps Poll & MIDI Detect"| UI
```

---

## 3. 内部プラグイン・トレイト設計（Extension Points）

フェーズ分割実装を成立させるため、`tones-core` に以下の **6つの拡張トレイト** を定義する。すべての機能モジュールはこれらのトレイト実装として提供され、起動時に `FeatureRegistry` に登録される。

### 3.1 拡張トレイト一覧

```rust
// crates/tones-core/src/traits.rs

/// 1. コード提案プラグイン（必須：Phase 1 で基本実装、以後プラグイン追加で高度化）
pub trait SuggestionPlugin: Send + Sync {
    /// プラグイン識別子 (例: "builtin.diatonic", "builtin.borrowed", "builtin.modulation")
    fn id(&self) -> &'static str;
    /// UI 表示カテゴリ名
    fn category_label(&self) -> &'static str;
    /// 現在の進行文脈に対する候補コード群を生成して out に追記する
    fn suggest(&self, ctx: &SuggestionContext, out: &mut Vec<ChordSuggestion>);
}

/// 2. ボイシング変換プラグイン（Phase 1: 基本転回/自動ボイスリーディング → Phase 2: Drop2/Open/Guitar等）
pub trait VoicingPlugin: Send + Sync {
    fn id(&self) -> &'static str;
    fn display_name(&self) -> &'static str;
    /// 抽象コードシンボルを具体的な MIDI ノート配列（最大12音）へ変換する
    fn apply_voicing(
        &self,
        chord: &ChordSpec,
        prev_voicing: Option<&VoicedChord>,
        params: &VoicingParams,
    ) -> VoicedChord;
}

/// 3. Motion（演奏表現・フレーズ展開）プラグイン（Phase 1: BlockChord → Phase 3: Arp/Strum/BassFollow等）
pub trait MotionPlugin: Send + Sync {
    fn id(&self) -> &'static str;
    fn display_name(&self) -> &'static str;
    fn target_role(&self) -> TrackRole; // Chord, Arp, Bass, Melody
    /// 1つのコードブロック区間 (start_beats..end_beats) の VoicedChord を相対 MIDI ノート列へ展開する
    fn render_events(
        &self,
        voiced: &VoicedChord,
        block_timing: BeatRange,
        scale: Option<&ScaleSpec>,
        out: &mut Vec<ScheduledMidiNote>,
    );
}

/// 4. コード・スケール検出プラグイン（Phase 2: MIDIノート検出 → Phase 4: オーディオピッチ検出）
pub trait DetectorPlugin: Send + Sync {
    fn id(&self) -> &'static str;
    /// 128bit MIDI ノートマスク（またはクロマベクトル）から一致コードと推定スケール候補を返す
    fn analyze_chroma(&self, active_notes_mask: u128, bass_note: Option<u8>) -> DetectionResult;
}

/// 5. MIDI 書き出し出力先抽象トレイト（必須：Phase 1 で File Save & OS Drag-and-Drop 実装）
pub trait MidiExportSink {
    fn export_smf(&self, filename_stem: &str, smf_bytes: &[u8]) -> Result<PathBuf, ExportError>;
}

/// 6. GUI ページ・タブプラグイン（フェーズごとに画面タブを疎結合に追加）
// crates/tones-vst3/src/editor/mod.rs にて定義
pub trait EditorPagePlugin: Send {
    fn page_id(&self) -> &'static str;
    fn tab_title(&self) -> &'static str;
    fn ui(&mut self, ui: &mut egui::Ui, app_ctx: &mut EditorAppContext);
}
```

### 3.2 `FeatureRegistry` による動的組み立て
`Tones` 初期化時に、現在のフェーズで有効なプラグイン群を `FeatureRegistry` に登録する。また、`assets/chord_packs/*.json`（ジャンル別・アーティスト風コード進行セット）もデータプラグインとして起動時またはユーザーフォルダ走査時にロードする。これにより、既存コードを修正することなく開放閉鎖原則（Open-Closed Principle）に従って機能を拡張できる。

---

## 4. 音楽理論ドメインモデルとロックフリー状態共有

### 4.1 `tones-core` ドメインデータ構造

オーディオスレッドと共有可能な POD（`Copy + Clone`）型と、UI 側の編集用リッチモデルを明確に分離する。

```rust
/// 12平均律ピッチクラス (C = 0 .. B = 11)
#[repr(u8)]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum PitchClass {
    C = 0, Cs = 1, D = 2, Ds = 3, E = 4, F = 5,
    Fs = 6, G = 7, Gs = 8, A = 9, As = 10, B = 11,
}

/// コード品質（トライアド、7th、9th/11th/13th テンション、sus、dim、aug、オルタード）
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum ChordQuality {
    Major, Minor, Diminished, Augmented, Sus2, Sus4,
    Dom7, Maj7, Min7, HalfDim7, Dim7, MinMaj7, Dom7Sus4,
    Maj9, Min9, Dom9, Add9, MinAdd9,
    Min11, Dom13, Maj13,
    Dom7b9, Dom7s9, Dom7Alt,
}

/// 抽象コード仕様（ルート、品質、オンコード／分数ベース、追加・省略テンションビットマスク）
#[derive(Copy, Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ChordSpec {
    pub root: PitchClass,
    pub quality: ChordQuality,
    pub bass: Option<PitchClass>,      // Slash chord (例: C/E, G/A)
    pub extensions_mask: u16,          // 任意の度数の追加・変更フラグ
}

/// 発音用に確定したボイシング済み和音（スタック完結・固定長最大12音）
#[derive(Copy, Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct VoicedChord {
    pub spec: ChordSpec,
    pub notes: [u8; 12],               // MIDI Note Number (0..=127), 昇順ソート済み
    pub velocities: [u8; 12],          // 各構成音のベロシティ (1..=127)
    pub channels: [u8; 12],            // Divisi 用ノート別出力 MIDI Ch (0..=15, デフォルト全0)
    pub note_count: u8,                // 有効ノート数 (0..=12)
}

/// スケール仕様（ルート + 12bit ピッチクラスマスク。2,000種以上のスケール／モードを O(1) 判定可能）
#[derive(Copy, Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ScaleSpec {
    pub tonic: PitchClass,
    pub pitch_mask: u16,               // bit i == 1 なら (tonic + i) % 12 がスケール構成音
    pub scale_type_id: ScaleTypeId,    // Major, NaturalMinor, Dorian, Phrygian, Lydian, Mixolydian, HarmonicMinor 等
}
```
> **設計上の利点**: スケールを `u16` の 12-bit ピッチクラスマスクで表現することで、「あるコードの全構成音がスケール内（ダイアトニック）か」「何音がスケール外（借用音）か」「2つのスケール間の共通音は何個か」をビット演算（`&`, `count_ones()`）1命令で $O(1)$ 判定できる。

### 4.2 UI ⇔ Audio スレッド間 Lock-Free Triple Buffer 設計

コードスロット編集やボイシング変更は複数ノート・複数イベントにまたがるため、単一の `AtomicU64` ではアトミックな一括更新（トランザクション整合性）が難しい。そこで **固定長3スロットの Lock-Free Triple Buffer** を採用する。

```rust
pub const MAX_CHORD_SLOTS: usize = 64;          // 1進行あたり最大64コードパッド
pub const MAX_COMPILED_EVENTS: usize = 2048;    // Motion展開済みタイムライン最大イベント数
pub const NUM_BIND_KEYS: usize = 128;           // MIDI ノート番号 0..127 のバインドテーブル

/// オーディオスレッドが参照する完全固定長・ヒープ非依存の再生プラン
#[repr(C)]
#[derive(Copy, Clone)]
pub struct RealtimePlaybackPlan {
    pub plan_generation: u32,
    /// MIDI Bind 用ルックアップテーブル: 入力ノート番号 -> 発音する VoicedChord インデックス (0xFF = 非バインド/スルー)
    pub midi_bind_map: [u8; NUM_BIND_KEYS],
    /// バインド先コード配列
    pub chord_palette: [VoicedChord; MAX_CHORD_SLOTS],
    pub chord_count: u8,
    /// UI 上の試聴クリック（Audition Pad Trigger）要求スロット（世代カウンタ付き）
    pub audition_chord: VoicedChord,
    pub audition_trigger_seq: u32,
    /// DAW トランスポート同期再生用のプリコンパイル済みイベント列（拍位置昇順）
    pub timeline_events: [CompiledBeatEvent; MAX_COMPILED_EVENTS],
    pub timeline_event_count: u16,
    pub loop_length_beats: f64,
    pub timeline_sync_enabled: bool,
}
```

* **書き込み側（UI スレッド）**: `Write` 用インデックスのバッファに新しい `RealtimePlaybackPlan` を構築し、`AtomicU8` の状態フラグ（`NEW_DATA_BIT | back_buffer_idx`）を `AcqRel` で `swap` して `Back` バッファと入れ替える。一切ブロックしない。
* **読み込み側（オーディオスレッド `process()` 先頭）**: `NEW_DATA_BIT` が立っていれば `AcqRel` で `Read` バッファインデックスと `Back` バッファインデックスを1回 `swap` するだけ（Wait-Free、コピーコストゼロ）。
* **逆方向フィードバック（Audio → UI）**:
  * `active_input_notes: [AtomicU64; 2]`（128鍵の現在押下中ビットマスク。UI側で 60fps ポーリングして鍵盤ハイライトおよび `DetectorPlugin` によるリアルタイムコード検出に使用）
  * `active_slot_index: AtomicU8`（現在 MIDI Bind またはタイムラインで発音中のコードスロット番号）
  * `transport_pos_beats_bits: AtomicU64`（`f64::to_bits` による現在拍位置）

### 4.3 DAW プロジェクト永続化と前方互換スキーマ

`nih_plug::params::persist::PersistentField` を実装した `ProjectState` を JSON シリアライズして DAW プロジェクトファイル内に保存する。

```rust
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct ProjectStateV1 {
    pub schema_version: u32,                     // 初期値: 1
    pub current_scale: ScaleSpec,
    pub active_voicing_plugin_id: String,        // 例: "voicing.auto_voice_lead"
    pub voicing_params: VoicingParams,
    pub progression: Vec<ProgressionSlotData>,   // メインコード進行
    #[serde(default)]
    pub sketch_lanes: Vec<Vec<ProgressionSlotData>>, // Phase 3 で追加しても #[serde(default)] で後方互換維持
    #[serde(default)]
    pub arrange_lanes: Vec<ArrangeLaneData>,     // Phase 3 で追加しても既存プロジェクトを破壊しない
}
```

---

## 5. 【必須機能①】コード提案エンジン詳細設計（`tones-suggest`）

コード提案は本プラグインの中核機能であり、ユーザーが「今のコードの次に何を置けば音楽的に気持ちよく繋がるか」「今のコードをどの代理コードに差し替えられるか」を即座に提示する。

### 5.1 提案コンテキストと出力データ構造

```rust
pub struct SuggestionContext {
    pub scale: ScaleSpec,                        // 現在設定中のキー＆スケール (例: C Major)
    pub prev_chord: Option<VoicedChord>,         // 直前のコード（ボイスリーディング距離計算の基準）
    pub target_slot_chord: Option<ChordSpec>,    // 差し替え対象コード（代理コード提案時）
    pub progression_history: Vec<ChordSpec>,     // これまでの進行履歴（カデンツ文脈解析用）
    pub destination_scale: Option<ScaleSpec>,    // 転調先スケール（Phase 3 Modulation Pathways 用）
}

#[derive(Clone, Debug)]
pub struct ChordSuggestion {
    pub chord: ChordSpec,
    pub preview_voicing: VoicedChord,            // クリック試聴・そのままD&D書き出し可能な自動ボイシング済み和音
    pub category: SuggestionCategory,            // Diatonic / Borrowed / SecondaryDom / Substitution / Adventurous / Modulation
    pub roman_numeral: String,                   // 度数表記 (例: "ii7", "V7/vi", "bVII", "SubV7/V")
    pub reason_tag: String,                      // 提案理由タグ (例: "Smooth Voice Leading", "Modal Interchange (Parallel Minor)")
    pub total_score: f32,                        // 0.0..=100.0 総合推奨スコア
    pub voice_leading_cost: u8,                  // 直前コードからの総半音移動距離（低いほど滑らか）
    pub shared_tones_count: u8,                  // 直前コードとの共通音数
}
```

### 5.2 スコアリング＆ボイスリーディング評価アルゴリズム

すべての `SuggestionPlugin` が生成した候補 `ChordSpec` に対し、共通の **Voice-Leading & Harmonic Evaluator** が以下の手順で最適ボイシングの自動付与とスコア算出を行う。

1. **最小移動ボイシング探索（Auto Voice-Leading）**:
   * 直前の `VoicedChord`（平均ピッチ重心 $\bar{p}_{\text{prev}}$）が存在する場合、候補コードの基本形・第1〜第3転回形・オクターブシフト候補を展開し、ベース音以外の内声・上声間の最小二乗ピッチ移動コスト：
     $$C_{\text{VL}}(V_{\text{prev}}, V_{\text{cand}}) = \sum_{k} \min_{j} |p_{\text{cand}, k} - p_{\text{prev}, j}| + 0.5 \cdot |\bar{p}_{\text{cand}} - \bar{p}_{\text{prev}}|$$
     を最小化するボイシング $V_{\text{cand}}^*$ を自動選択する。
2. **総合スコア算出**:
   $$S_{\text{total}} = w_1 S_{\text{function}} + w_2 S_{\text{voice\_leading}} + w_3 S_{\text{shared\_tones}}$$
   * $S_{\text{function}}$: 各 `SuggestionPlugin` が付与する音楽理論上の遷移自然度（例：$V7 \to I$ や $ii7 \to V7$ は高スコア）。
   * $S_{\text{voice\_leading}}$: 半音移動距離が小さい（半音・全音進行が多い）ほど高スコア。
   * $S_{\text{shared\_tones}}$: 共通音（Common Tones）を保持しつつ他の声が半音動く進行（クリシェや滑らかな転回）にボーナスを付与。

### 5.3 標準搭載する提案プラグイン群（フェーズ別拡張対応）

| プラグイン名 | 導入フェーズ | 提案ロジック概要 |
| :--- | :---: | :--- |
| **`DiatonicAdvisorPlugin`** | **Phase 1 (必須)** | 設定スケールのダイアトニック・トライアド／7th／9th コードを列挙し、機能和声（Tonic / Subdominant / Dominant）のカデンツ遷移行列に基づき次コードおよびダイアトニック代理（例：$I \leftrightarrow vi7, IV \leftrightarrow ii7$）を提案する。 |
| **`BorrowedAndSecondaryPlugin`** | **Phase 1 (必須)** | ① **セカンダリードミナント**（各ダイアトニックコードへ解決する $V7/x$ および関係 $ii\text{m}7(\flat5) - V7/x$）、② **裏コード（Tritone Substitution）**（半音上からの $\text{Sub}V7$）、③ **同主短調／モーダルインターチェンジ借用和音**（$\flat VI\text{maj}7, \flat VII7, iv\text{m}7, \flat II\text{maj}7$ 等）を提案する。 |
| **`AdventurousColorPlugin`** | **Phase 2** | クロマチック・メディアント（長3度／短3度離れた色彩的コード遷移）、Neo-Soul 系分数コード（$IV/V$, $\text{maj}9(\#11)$）、ディミニッシュ・パッシングコード（$\#i^\circ7$）等の創造的ジャンプを提案する。 |
| **`ModulationPathwayPlugin`** | **Phase 3** | 現在のスケール $A$ から目的スケール $B$ へ転調するための「ピボットコード（両スケールに共通するコード）」→「新調のプレドミナント／ドミナント」→「新調トニック」の2〜3コード遷移パスを自動探索して提案する。 |
| **`HarmonicUniversePlugin`** | **Phase 4** | スケール制約を外し、直前コードからのインターバル関係と響きの明暗ベクトル（Dark / Bright / Cinematic / Jazzy）のみで次のコード星座を探索する（Scaler 3 の Explore 相当）。 |

---

## 6. 【必須機能②】MIDI 書き出し＆DAW ドラッグ＆ドロップ詳細設計（`tones-midi-export`）

作成したコード進行や提案されたコードを、ワンアクションで DAW の MIDI トラックへ持ち込めるよう、外部 C ライブラリに依存しない Pure Rust の SMF エンコーダとネイティブ D&D 機構を実装する。

### 6.1 Pure Rust SMF（Standard MIDI File）エンコーダ設計

```rust
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum MidiExportFormat {
    /// Format 0: 単一トラックに全イベントを統合（単一コードやメインコード進行のD&Dに最適）
    Format0SingleTrack,
    /// Format 1: Track 0 (テンポ・拍子・コード名マーカー) + レーン別トラック（マルチレーン一括書き出し用）
    Format1MultiTrack,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum MidiExportContentMode {
    /// ボイシング適用済みの白玉コード（和音そのものをDAW側で自由に打ち込み編集したい場合）
    VoicedBlockChords,
    /// 有効な Motion（アルペジオ、ストラム、ベースライン等）を展開済みの演奏ノート列
    RenderedMotions,
}

pub struct SmfExportRequest {
    pub ppq: u16,                                // 分解能: デフォルト 480 Ticks Per Quarter Note
    pub tempo_bpm: f64,                          // DAW から取得した現在 BPM (フォールバック: 120.0)
    pub time_sig_numerator: u8,                  // 拍子分子 (デフォルト 4)
    pub time_sig_denominator: u8,                // 拍子分母 (デフォルト 4)
    pub format: MidiExportFormat,
    pub content_mode: MidiExportContentMode,
    pub embed_chord_markers: bool,               // 各コード先頭位置に SMF Meta Marker (0xFF 0x06 "Dm9" 等) を埋め込む
    pub tracks: Vec<ExportTrackData>,
}
```

#### エンコーダの技術仕様
1. **バイナリ構造**:
   * `MThd` チャンク（14 bytes: Format `0` or `1`, `ntrks`, `division = 480 PPQ` Big-Endian）。
   * `MTrk` チャンク群：Variable-Length Quantity（VLQ 7bit 継続ビットエンコード）による Delta-Tick 計算。
2. **メタイベント埋め込み**:
   * 先頭（Tick 0）に `Set Tempo`（`FF 51 03 tt tt tt`：$\mu\text{s} / \text{quarter note}$）および `Time Signature`（`FF 58 04 nn dd cc bb`）を出力。
   * **コード名マーカー埋め込み（`embed_chord_markers = true`）**: 各コードの切り替わり Tick に SMF メタテキスト／マーカー（`FF 06 len <ASCII Chord Name>`、例：`Cmaj9`, `G13sus4`, `Am7/G`）を書き込む。対応 DAW でインポートした際、クリップやタイムライン上にコード名がそのまま可視化される。
3. **同一 Tick イベントの順序保証**:
   * コード切り替わり境界（例：Tick 1920）で前のコードの `NoteOff` と次のコードの `NoteOn` が同居する場合、**必ず `NoteOff (0x8n)` を先に出力してから `NoteOn (0x9n)` を出力**する。これにより同一ピッチ（共通音）が後続コードに含まれる場合でも DAW 上でノートが消滅・短絡しない。
   * 全ての `MTrk` 末尾には必ず `End of Track`（`FF 2F 00`）を付与する。

### 6.2 書き出しの4つのエントリーポイントと DAW ドラッグ＆ドロップ

ユーザーは以下のどの粒度からでも MIDI 書き出しを行える。

1. **提案カード単体 D&D（Suggestion Card Drag）**: 提案リストに並んだ候補コードカードをそのまま DAW トラックへドラッグして 1 小節分の和音 `.mid` を配置。
2. **進行スロット単体 D&D（Single Slot Drag）**: 進行ストリップ内の任意の 1 コードをドラッグして配置。
3. **コード進行全体 D&D / Export ボタン（Full Progression Drag & Save）**: `[Drag MIDI to DAW]` ハンドルをドラッグ、または `[Export .mid]` ボタンから任意の保存先へ書き出し。
4. **マルチレーン一括 Export（Phase 3 Arrange Export）**: コード＋ベース＋アルペジオ等の複数レーンを SMF Format 1（マルチトラック `.mid`）として一括書き出し。

#### OS ネイティブ DAW ドラッグ＆ドロップ実装方式（`editor/drag_drop.rs`）
`egui` 内部のドラッグ検知（`Response::drag_started()`）をトリガーとして、以下の手順で DAW への直接ドロップを実現する。
1. OS 一時ディレクトリ（`std::env::temp_dir().join("tones_midi_drop")`）に意味のあるファイル名（例：`Tones_C_Major_Progression_120bpm.mid` または `Tones_Dm9.mid`）で SMF バイト列を即座に書き出す（数 KB のため 1ms 未満で完了）。
2. プラットフォーム別ネイティブ File Drag API を起動する（別クレートまたは薄い OS FFI モジュールとして分離）：
   * **Windows**: COM `DoDragDrop`（`CF_HDROP` 形式の `IDataObject` + `IDropSource`）を呼び出し、マウスボタン離脱時に Ableton Live / Cubase / Studio One / FL Studio / Reaper のタイムラインへファイルをドロップさせる。
   * **macOS**: 親 `NSView` から `beginDraggingSessionWithItems:event:source:`（`NSURL` Pasteboard Item）を発火し、Ableton Live / Logic Pro 等へのネイティブドロップを行う。
3. フォールバック導線として、常に隣に `[Save .mid...]`（`rfd::AsyncFileDialog` による非同期ファイル保存ダイアログ）と `[Open Temp Folder]` を併設し、特定のホスト環境で D&D が制限される場合でも 100% 確実に書き出せる保証を持たせる。

---

## 7. リアルタイム再生エンジンと内蔵プレビュー音設計（`tones-vst3/src/rt_engine`）

### 7.1 2つのリアルタイム演奏モード
1. **MIDI Bind モード（ライブ演奏／打ち込み支援）**:
   * 指定オクターブ（例：`C2`〜`B3` の白鍵またはクロマチック鍵盤）に入力された単音 `NoteOn` をインターセプトし、`RealtimePlaybackPlan::midi_bind_map[note]` に割り当てられた `VoicedChord`（複数ノート、または Motion パターン）へリアルタイム変換して `ProcessContext::send_event()` で MIDI 出力する。
   * バインド範囲外の鍵盤入力はそのままスルー（右手でのメロディ手弾き演奏と左手のワンフィンガーコード演奏の両立）またはスケールロック・クオンタイズを選択可能。
2. **DAW Transport Sync モード（タイムライン同期再生）**:
   * `Transport::playing` が `true` かつプラグイン内の `Sync Play` が有効な場合、DAW の `pos_beats` に同期して `timeline_events` をサンプル精度（`timing: u32` オフセット計算）で発音する。

### 7.2 Hanging Note（音残り）完全防止機構（`ActiveVoiceTracker`）
固定長配列 `active_notes: [ActiveNoteEntry; 64]` で現在出力中の `(channel, pitch, source_trigger)` を追跡する。以下のいずれかの事象が発生したブロックでは、先頭サンプル（`timing = 0`）で全アクティブノートに対する `NoteOff` を確実に送出してから新状態へ遷移する。
* MIDI Bind トリガーキーの `NoteOff`、または別コードキーへのレガート踏み替え
* DAW トランスポート停止（`playing: true -> false`）またはループ折り返しによる PPQ 巻き戻り
* UI からのコードスロット差し替えに伴う `plan_generation` 更新時（発音中ノートの安全なリリース）

### 7.3 軽量プレビュー音源トレイト（`PreviewSynth`）
外部プラグインホスティングを持たない設計において、DAW で後続シンセトラックをルーティングする前でもコード提案を素早く耳で確認できるよう、差し替え可能な `PreviewSynth` トレイトを設ける。

```rust
pub trait PreviewSynth: Send {
    fn reset(&mut self, sample_rate: f32);
    fn note_on(&mut self, note: u8, velocity: f32);
    fn note_off(&mut self, note: u8);
    fn all_notes_off(&mut self);
    /// ゼロアロケーションでステレオバッファに加算レンダリングする
    fn process_audio(&mut self, left: &mut [f32], right: &mut [f32], gain: f32);
}
```
* **標準実装 (`CleanEpPreviewSynth`)**: 16音ポリフォニック・固定配列ボイス管理の軽量エレピ風シンセ（基音＋2倍音＋ソフトベルアタック＋指数減衰 ADSR エンベロープ）。CPU 負荷 0.2% 未満・ヒープ確保ゼロ。
* **無効化時 (`Preview Enabled = Off`)**: 出力ステレオバッファを `0.0` でゼロクリアするのみとし、純粋な MIDI ジェネレータ VST3 として後続インストゥルメントのみを鳴らす。

---

## 8. モジュラー GUI 設計（`nih_plug_egui`）

### 8.1 画面レイアウト構成図

上部（グローバルバー）、中央（`EditorPagePlugin` による切り替えタブ領域）、下部（常時表示のコード進行ビルダー＆MIDIドラッグ書き出しバー＋鍵盤/指板ビジュアライザ）の3層構造とする。これにより、どのタブ（`Suggest` / `Browse` / `Colors` / `Arrange`）を開いていても下部のコード進行構築と DAW への MIDI D&D に即座にアクセスできる。

```text
+------------------------------------------------------------------------------------------------------+
| [TONES]   Key:[ C v ] Scale:[ Major (Ionian) v ]  Detect:[ MIDI: Dm9 ]   Preview:[🔊 ON] [-12dB]     |
| Pages:  [*Create & Suggest*]  [ Browse Packs ]  [ Colors & Voicings ]  [ Arrange ]     Sync:[▶ DAW]  |
+------------------------------------------------------------------------------------------------------+
| SUGGESTION ADVISOR (Active Plugins for Selected Slot [3: G7] -> Next Slot)                           |
| Filter: [All] [Diatonic] [Borrowed / Modal] [Secondary Dom] [Substitutions]   Voice-Lead:[Auto Smooth]|
| +--------------------------------------------------------------------------------------------------+ |
| | [Diatonic - High Match]                                                                          | |
| |  +---------------+  +---------------+  +---------------+  +---------------+  +---------------+   | |
| |  | Cmaj9     (I) |  | Am9      (vi) |  | Em7     (iii) |  | Fmaj7    (IV) |  | Dm9      (ii) |   | |
| |  | VL: 2st ★98%  |  | VL: 3st  91%  |  | VL: 4st  85%  |  | VL: 5st  78%  |  | VL: 4st  76%  |   | |
| |  | [🔊] [+Add][⤓]|  | [🔊] [+Add][⤓]|  | [🔊] [+Add][⤓]|  | [🔊] [+Add][⤓]|  | [🔊] [+Add][⤓]|   | |
| |  +---------------+  +---------------+  +---------------+  +---------------+  +---------------+   | |
| | [Borrowed & Secondary Dominants]                                                                 | |
| |  +---------------+  +---------------+  +---------------+  +---------------+                      | |
| |  | Abmaj7  (bVI) |  | Fm9      (iv) |  | E7alt (V7/vi) |  | Db7#11 (SubV) |   (⤓ = Drag .mid)    | |
| |  | Parallel Min  |  | Modal Interch |  | Deceptive Lead|  | Tritone Sub   |                      | |
| |  | [🔊] [+Add][⤓]|  | [🔊] [+Add][⤓]|  | [🔊] [+Add][⤓]|  | [🔊] [+Add][⤓]|                      | |
| |  +---------------+  +---------------+  +---------------+  +---------------+                      | |
| +--------------------------------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------------------------------+
| PROGRESSION BUILDER   Bind:[ C2..B2 White Keys ]  Voicing:[ Auto Smooth VL v ]  Motion:[ Block v ]   |
| +----------+  +----------+  +----------+  +----------+  +----------+      +------------------------+ |
| | 1: Cmaj9 |  | 2: Am11  |  | >3: Dm9< |  | 4: G13   |  |  + Next  |      | [⤓ DRAG MIDI TO DAW ]  | |
| |   I      |  |   vi     |  |   ii     |  |   V      |  |   Slot   |      | [💾 Save .mid] [Mode v]| |
| | 4 Beats  |  | 4 Beats  |  | 4 Beats  |  | 4 Beats  |  |          |      +------------------------+ |
| +----------+  +----------+  +----------+  +----------+  +----------+                                 |
+------------------------------------------------------------------------------------------------------+
| VISUALIZER: [Piano Keyboard] / [Guitar Fretboard]   Active Notes: D3 - F3 - A3 - C4 - E4 (Dm9)       |
|  | |#| |#| | |#| |#| |#| | |#| |#| | |#| |#| |#| | |#| |#| | |#| |#| |#| |                           |
|  |_|_|_|_|_|_|_|_|_|_|_|_|_|●|_|●|_|_|●|_|_|_|_|_|●|_|_|●|_|_|_|_|_|_|_|_|                           |
+------------------------------------------------------------------------------------------------------+
```

### 8.2 最短作曲 UX フロー
1. **選ぶ・聴く**: `Suggestion Advisor` 上のコードカードをクリック（`[🔊]`）すると、`audition_chord` トリガー経由で即座に和音が鳴り（内蔵プレビュー音＋MIDI Out）、下部鍵盤に構成音と共通音（色分けハイライト）が表示される。
2. **並べる**: `[+Add]` または下部 `Progression Builder` スロットへのドラッグで進行に追加。同時に MIDI キーボード（`C2`〜）へ自動バインドされ、鍵盤1本でコード演奏が可能になる。
3. **DAW へ書き出す**: 右下の **`[⤓ DRAG MIDI TO DAW]`** ボタン（または個々のコードカードの `[⤓]` アイコン）を DAW の MIDI トラックへそのままドラッグ＆ドロップすると、ボイシング適用済みの `.mid` クリップが DAW タイムライン上に即配置される。

---

## 9. フェーズ分割実装ロードマップ（Phased Implementation Plan）

モジュール式・プラグイン式設計を活かし、**Phase 1 の完了時点で「コード提案 → 試聴・演奏 → MIDI 書き出し」の必須コア価値が実用レベルで完結**し、Phase 2 以降は各クレートにプラグイン実装を追加するだけで段階的に Scaler 3 相当の高度な機能へと成長させる。

### フェーズ別モジュール拡張マトリクス

| モジュール / 拡張ポイント | Phase 1 (MVP: 必須コア完結) | Phase 2 (検出・色彩ボイシング・辞書) | Phase 3 (Motion・転調・マルチレーン) | Phase 4 (Explore・Divisi・音声検出) |
| :--- | :--- | :--- | :--- | :--- |
| **`tones-core`** | Pitch/Chord/Scale/VoicedChord + 全拡張 Trait 定義 | ギター指板チューニングモデル追加 | マルチレーン `ArrangeLane` モデル有効化 | クロマベクトル抽象化拡張 |
| **`SuggestionPlugin` (必須)** | `DiatonicAdvisor` + `BorrowedAndSecondary` + 自動ボイスリーディング評価 | `AdventurousColorPlugin` 追加 | `ModulationPathwayPlugin`（転調ブリッジ提案）追加 | `HarmonicUniversePlugin`（スケール非依存 Explore）追加 |
| **`VoicingPlugin`** | `BasicInversionVoicer` + `AutoVoiceLeadVoicer` | `Drop2`, `Drop3`, `Open1/2`, `GuitarPlayableVoicer` 追加 | レーン別オクターブ／音域制限ボイサー | `DivisiVoicer`（構成音のマルチ MIDI Ch 振り分け） |
| **`MotionPlugin`** | `BlockChordMotion`（白玉和音出力） | — | `ArpMotion`, `StrumMotion`, `BassFollowMotion`, JSON パターン再生 & ロック/アンロック簡易ピアノロール | ポリリズム／ヒューマナイズ Motion 追加 |
| **`DetectorPlugin`** | — | `MidiChordAndScaleDetector`（MIDI 入力からのリアルタイムコード名＆候補キー逆引き） | 検出コード列から進行ストリップへの一括キャプチャ | `AudioChromaDetector`（オプション音声入力バスからのコード検出） |
| **`tones-midi-export` (必須)** | **SMF Format 0 エンコーダ + コード名 Marker 埋め込み + ファイル保存 & DAW ネイティブ D&D** | 選択ボイシング変形後の即座 D&D プレビュー | **SMF Format 1（マルチトラック: Chord + Bass + Arp 一括書き出し）** & Motion 展開書き出し | Divisi チャンネル別トラック分割 SMF 書き出し |
| **`EditorPagePlugin` (UI)** | `CreateSuggestPage` + 下部 `ProgressionStrip` + `PianoVisualizer` | `BrowsePage`（JSON コードセット辞書）+ `ColorsPage` + `GuitarFretboardVisualizer` | `ArrangePage`（マルチレーンタイムライン + Sketch Lanes） | `ExplorePage`（Harmonic Universe マップ UI） |

---

### 9.1 Phase 1: MVP（コア音楽理論・コード提案・MIDI Bind・MIDI書き出し完結）
* **目標**: VST3 プラグインとして DAW 上で立ち上がり、キー／スケールを選んでプロ品質のコード提案を受けながら進行を構築し、MIDI キーボードでワンフィンガー演奏および DAW への `.mid` 書き出し（保存＆D&D）ができる状態を完成させる。
* **実装範囲**:
  1. Workspace 骨格（`xtask`, `tones-core`, `tones-suggest`, `tones-voicing`, `tones-midi-export`, `tones-vst3`）。
  2. `DiatonicAdvisorPlugin` および `BorrowedAndSecondaryPlugin` + 自動ボイスリーディング計算器。
  3. Lock-Free Triple Buffer + リアルタイム MIDI Bind エンジン + `ActiveVoiceTracker` + `CleanEpPreviewSynth`（ON/OFF 可能）。
  4. `tones-midi-export`（SMF Format 0 生成、コード名メタマーカー出力、ファイルダイアログ保存、OS ネイティブ DAW ドラッグ＆ドロップ）。
  5. `CreateSuggestPage` + `ProgressionStrip` + ピアノ鍵盤ビジュアライザ + DAW プロジェクト状態保存（`ProjectStateV1`）。
* **完了基準**: Ableton Live 等の MIDI トラックに `Tones.vst3` を挿し、コード提案から 8 小節の進行を作成、MIDI キーボード指1本で後続シンセを鳴らし、ドラッグ＆ドロップで DAW トラックにコード名マーカー付き `.mid` クリップを配置できること。

### 9.2 Phase 2: コード／スケール検出・ボイシング色彩（Colors）・コードセット辞書（Browse）
* **目標**: 手弾き MIDI 入力からのキー／コード特定と、ジャンル別コードパック、Drop 2 / Open / Guitar などの多彩なボイシング表現を追加する。
* **実装範囲**:
  1. `tones-detect`: `[AtomicU64; 2]` の入力ノートマスクからコード名（分数コード・テンション対応）と適合スケールランキングを算出する `MidiChordAndScaleDetector`。
  2. `tones-voicing`: `Drop2Voicer`, `Drop3Voicer`, `OpenVoicer`, `GuitarPlayableVoicer` のプラグイン登録とキースイッチ切替。
  3. `assets/chord_packs/*.json` ローダーと `BrowsePage` UI タブ、`ColorsPage` UI タブ、`AdventurousColorPlugin`、およびギターフレットボード表示の追加。

### 9.3 Phase 3: Motions（アルペジオ／ストラム／ベース追従）・転調提案・マルチレーン Arrange
* **目標**: 静的な和音を動きのある伴奏・ベースラインへ展開し、楽曲全体の構成と転調を組み立ててマルチトラック MIDI として書き出せるようにする。
* **実装範囲**:
  1. `tones-motion`: `ArpMotion`, `StrumMotion`, `BassFollowMotion` のプラグイン追加。
  2. `tones-suggest`: `ModulationPathwayPlugin`（現在キーから目標キーへのピボット転調ルート提案）の追加。
  3. `ArrangePage`（Chord / Bass / Melody / Arp レーン + Sketch Lanes）と、`tones-midi-export` の **SMF Format 1 マルチトラック書き出し＆Motion展開書き出し** 対応。

### 9.4 Phase 4: Harmonic Universe（Explore）・Divisi 出力・オーディオコード検出
* **目標**: スケールの枠を超えた映画音楽／現代的ハーモニー探索と、オーケストレーション向けパート分割出力、オーディオ素材からのコード検出を追加する。
* **実装範囲**:
  1. `HarmonicUniversePlugin` および `ExplorePage` 星座マップ UI。
  2. `DivisiVoicer`（第1バイオリン・第2バイオリン・ビオラ・チェロ等の複数 MIDI チャンネルへ構成音を自動配分）。
  3. オプションのステレオ音声入力サイドチェインバスと環状バッファ経由の `AudioChromaDetector`（FFT クロマ解析自体はワーカースレッドで実行しリアルタイム安全性を維持）。

---

## 10. テスト戦略・ビルド・品質保証計画

### 10.1 自動テスト計画（`cargo test --workspace`）
Pure Rust クレート分離により、DAW を起動せずとも全コア機能の決定論的テストを高速実行できる。

1. **音楽理論＆コード提案テスト（`tones-core`, `tones-suggest`）**:
   * 全 12 キー × 主要スケールにおけるダイアトニックコード生成とローマ数字表記（`ii7`, `V7`, `viio7` 等）の正確性検証。
   * `BorrowedAndSecondaryPlugin` が C Major 文脈において `A7 (V7/ii)`, `E7 (V7/vi)`, `Fm7 (iv)`, `Abmaj7 (bVI)`, `Db7 (SubV7)` を適切に提案すること。
   * 自動ボイスリーディング評価において `Dm7 -> G7 -> Cmaj7` の各遷移が最小半音移動（共通音保持＋半音下降）の転回形を選択すること。
2. **SMF MIDI 書き出しバイナリ検証テスト（`tones-midi-export`）**:
   * 生成されたバイト列が正当な `MThd` / `MTrk` チャンク長、VLQ デルタタイム、テンポメタイベント、コード名マーカー（`FF 06`）、および `End of Track`（`FF 2F 00`）を持つこと。
   * 連続する同一構成音を含むコード遷移（例：`Cmaj7 -> Am7` の `C, E, G` 共通音）において、境界 Tick で必ず `NoteOff` が `NoteOn` より先に記録され、ノート欠落が起きないこと。
   * Format 0（1トラック）および Format 1（テンポトラック＋Nレーントラック）双方のパース往復検証。
3. **リアルタイム安全性・ゼロアロケーション検証（`tones-vst3`）**:
   * `nih_plug` の `assert_process_allocs` フィーチャを有効化し、Triple Buffer スワップ・MIDI Bind 和音トリガー・DAW ループ PPQ ジャンプ・内蔵プレビューシンセ 16 音同時発音の連続ブロック処理中に**ヒープアロケーションが 0 回**であることを検証する。
   * トランスポート急停止およびコードスロット切り替え時の Hanging Note ゼロ保証テスト。

### 10.2 主要依存クレート選定方針

| 用途 | 選定クレート / 方式 | 選定理由 |
| :--- | :--- | :--- |
| **VST3 プラグインフレームワーク** | `nih_plug` (`assert_process_allocs` 有効) | Pure Rust で VST3 対応、リアルタイムアロケーション検査機能内蔵、`xtask` バンドラ標準提供。スタンドアロン出力マクロは不使用。 |
| **GUI フレームワーク** | `nih_plug_egui` | 即時モード UI により `EditorPagePlugin` による動的タブ拡張・カスタム鍵盤／コードカード描画・D&D ハンドリングとの親和性が高い。 |
| **シリアライズ（状態・コード辞書）** | `serde`, `serde_json` | DAW プロジェクト状態保存（`PersistentField`）および `assets/chord_packs/*.json` のデータプラグイン読込に使用。 |
| **ファイル保存ダイアログ** | `rfd` | Windows / macOS ネイティブの非同期 `.mid` ファイル保存ダイアログを提供（UI スレッドから非ブロッキング起動）。 |
| **SMF エンコード** | `tones-midi-export` 自前実装（Pure Rust） | 出力専用 SMF Format 0/1 エンコーダは 300 行程度の Pure Rust で完全制御でき、コード名マーカーや同一 Tick `NoteOff -> NoteOn` 順序保証を厳密に担保できるため。 |

### 10.3 ビルド＆バンドルコマンド

```powershell
# 全ワークスペース単体テスト実行
cargo test --workspace

# VST3 バンドル生成（リリース最適化・スタンドアロン非生成）
cargo xtask bundle tones-vst3 --release

# 生成物パス
# target/bundled/Tones.vst3
```
