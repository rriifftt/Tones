use std::sync::Arc;

use nih_plug::prelude::*;
use nih_plug_egui::EguiState;

use crate::project_state::SharedProjectBridge;
use crate::sync::LockFreeTripleBuffer;

#[derive(Params)]
pub struct TonesParams {
    #[persist = "editor-state"]
    pub editor_state: Arc<EguiState>,

    #[id = "preview_on"]
    pub preview_enabled: BoolParam,

    #[id = "preview_gain"]
    pub preview_gain: FloatParam,

    #[id = "timeline_sync"]
    pub timeline_sync: BoolParam,

    #[persist = "project_state"]
    pub project: SharedProjectBridge,
}

impl TonesParams {
    pub fn new(triple_buffer: Arc<LockFreeTripleBuffer>) -> Self {
        Self {
            editor_state: EguiState::from_size(960, 640),
            preview_enabled: BoolParam::new("Preview Synth", true),
            preview_gain: FloatParam::new(
                "Preview Gain",
                util::db_to_gain(-12.0),
                FloatRange::Skewed {
                    min: util::db_to_gain(-48.0),
                    max: util::db_to_gain(0.0),
                    factor: FloatRange::gain_skew_factor(-48.0, 0.0),
                },
            )
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_gain_to_db(1))
            .with_string_to_value(formatters::s2v_f32_gain_to_db()),
            timeline_sync: BoolParam::new("DAW Sync Play", true),
            project: SharedProjectBridge::new(triple_buffer),
        }
    }
}
