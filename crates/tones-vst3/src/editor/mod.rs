pub mod export_ui;
pub mod keyboard;
pub mod pages;

use std::sync::atomic::Ordering;
use std::sync::Arc;

use nih_plug::prelude::*;
use nih_plug_egui::resizable_window::ResizableWindow;
use nih_plug_egui::{create_egui_editor, egui};
use tones_core::{PitchClass, ScaleSpec, ScaleTypeId, VoicedChord};

use crate::editor::export_ui::{
    export_progression_file, export_single_chord_file, open_export_folder,
};
use crate::editor::keyboard::draw_piano_keyboard;
use crate::editor::pages::create_suggest::CreateSuggestPage;
use crate::params::TonesParams;
use crate::sync::AtomicFeedback;

pub const BG_BASE: egui::Color32 = egui::Color32::from_rgb(16, 18, 22);
pub const BG_PANEL: egui::Color32 = egui::Color32::from_rgb(24, 27, 34);
pub const BG_CARD: egui::Color32 = egui::Color32::from_rgb(32, 36, 46);
pub const TEXT_MUTED: egui::Color32 = egui::Color32::from_rgb(148, 158, 174);
pub const ACCENT_CYAN: egui::Color32 = egui::Color32::from_rgb(54, 207, 201);

/// Pluggable UI Page trait allowing Phases 2–4 to register new tabs cleanly.
pub trait EditorPagePlugin: Send + Sync {
    fn page_id(&self) -> &'static str;
    fn tab_title(&self) -> &'static str;
    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut EditorAppContext<'_>);
}

pub struct UiState {
    pub active_page_idx: usize,
    pub selected_slot: Option<usize>,
    pub auditioning_chord: Option<VoicedChord>,
    pub hover_preview_notes: Vec<u8>,
    pub export_status: Option<String>,
    pub ui_zoom: f32,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            active_page_idx: 0,
            selected_slot: Some(0),
            auditioning_chord: None,
            hover_preview_notes: Vec::new(),
            export_status: None,
            ui_zoom: 1.0,
        }
    }
}

pub struct EditorAppContext<'a> {
    pub params: &'a TonesParams,
    pub feedback: &'a AtomicFeedback,
    pub ui_state: &'a mut UiState,
}

struct EditorShell {
    pages: Vec<Box<dyn EditorPagePlugin>>,
    ui_state: UiState,
}

impl Default for EditorShell {
    fn default() -> Self {
        Self {
            pages: vec![Box::new(CreateSuggestPage::default())],
            ui_state: UiState::default(),
        }
    }
}

pub fn create(params: Arc<TonesParams>, feedback: Arc<AtomicFeedback>) -> Option<Box<dyn Editor>> {
    let egui_state = params.editor_state.clone();
    create_egui_editor(
        egui_state,
        EditorShell::default(),
        |egui_ctx, _shell| {
            let mut visuals = egui::Visuals::dark();
            visuals.window_fill = BG_BASE;
            visuals.panel_fill = BG_BASE;
            egui_ctx.set_visuals(visuals);
        },
        move |egui_ctx, setter, shell| {
            // Release audition chord when pointer button is released anywhere.
            let pointer_down = egui_ctx.input(|i| i.pointer.primary_down());
            if !pointer_down && shell.ui_state.auditioning_chord.is_some() {
                shell.ui_state.auditioning_chord = None;
                params.project.set_audition(None, params.timeline_sync.value());
            }
            shell.ui_state.hover_preview_notes.clear();

            // Repaint continuously while host is playing or notes are active for live visual feedback.
            if feedback.host_playing.load(Ordering::Relaxed)
                || feedback.output_mask() != 0
                || feedback.input_mask() != 0
            {
                egui_ctx.request_repaint();
            }

            egui_ctx.set_zoom_factor(shell.ui_state.ui_zoom);

            // ResizableWindow provides native VST3 corner-drag Width & Height resizing via host API.
            ResizableWindow::new("tones_main_window")
                .min_size(egui::vec2(720.0, 500.0))
                .show(egui_ctx, &params.editor_state, |ui| {
                    // 1. Top Bar (pinned at top, never clipped)
                    egui::TopBottomPanel::top("tones_top_bar")
                        .frame(egui::Frame::NONE.fill(BG_BASE).inner_margin(egui::Margin {
                            left: 4,
                            right: 4,
                            top: 2,
                            bottom: 4,
                        }))
                        .show_inside(ui, |ui| {
                            draw_top_bar(ui, setter, &params, &feedback, shell);
                        });

                    // 2. Bottom Dock: Progression Builder + Piano Keyboard (pinned at bottom, resizable height)
                    egui::TopBottomPanel::bottom("tones_bottom_dock")
                        .resizable(true)
                        .default_height(215.0)
                        .height_range(175.0..=360.0)
                        .frame(egui::Frame::NONE.fill(BG_BASE).inner_margin(egui::Margin {
                            left: 4,
                            right: 4,
                            top: 4,
                            bottom: 10,
                        }))
                        .show_inside(ui, |ui| {
                            draw_progression_and_export_bar(
                                ui,
                                &params,
                                &feedback,
                                &mut shell.ui_state,
                            );
                            ui.add_space(6.0);

                            let scale = params.project.with_state(|s| s.current_scale);
                            let out_mask = feedback.output_mask();
                            let in_mask = feedback.input_mask();
                            draw_piano_keyboard(
                                ui,
                                &scale,
                                out_mask,
                                in_mask,
                                &shell.ui_state.hover_preview_notes,
                            );
                        });

                    // 3. Central Workspace: Pluggable Page (fills remaining height cleanly)
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE.fill(BG_BASE).inner_margin(egui::Margin {
                            left: 4,
                            right: 4,
                            top: 2,
                            bottom: 2,
                        }))
                        .show_inside(ui, |ui| {
                            egui::Frame::NONE
                                .fill(BG_PANEL)
                                .corner_radius(8.0)
                                .inner_margin(10.0)
                                .show(ui, |ui| {
                                    let page_idx = shell
                                        .ui_state
                                        .active_page_idx
                                        .min(shell.pages.len().saturating_sub(1));
                                    let mut app_ctx = EditorAppContext {
                                        params: &params,
                                        feedback: &feedback,
                                        ui_state: &mut shell.ui_state,
                                    };
                                    shell.pages[page_idx].ui(ui, &mut app_ctx);
                                });
                        });
                });
        },
    )
}

fn draw_top_bar(
    ui: &mut egui::Ui,
    setter: &ParamSetter,
    params: &TonesParams,
    feedback: &AtomicFeedback,
    shell: &mut EditorShell,
) {
    let sync_enabled = params.timeline_sync.value();
    egui::Frame::NONE
        .fill(BG_PANEL)
        .corner_radius(8.0)
        .inner_margin(egui::Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new("TONES")
                        .strong()
                        .size(17.0)
                        .color(ACCENT_CYAN),
                );
                ui.separator();

                // Key & Scale Selectors
                let (mut tonic, mut scale_type, mut prefer_7ths) = params.project.with_state(|s| {
                    (
                        s.current_scale.tonic,
                        s.current_scale.scale_type_id,
                        s.prefer_sevenths,
                    )
                });
                let old_tonic = tonic;
                let old_scale = scale_type;

                egui::ComboBox::from_id_salt("key_combo")
                    .width(56.0)
                    .selected_text(format!("Key: {}", tonic.name_sharp()))
                    .show_ui(ui, |ui| {
                        for pc in PitchClass::ALL {
                            ui.selectable_value(&mut tonic, pc, pc.name_sharp());
                        }
                    });

                egui::ComboBox::from_id_salt("scale_combo")
                    .width(155.0)
                    .selected_text(scale_type.display_name())
                    .show_ui(ui, |ui| {
                        for st in ScaleTypeId::ALL {
                            ui.selectable_value(&mut scale_type, st, st.display_name());
                        }
                    });

                if tonic != old_tonic || scale_type != old_scale {
                    params.project.mutate_state(sync_enabled, |s| {
                        s.current_scale = ScaleSpec::new(tonic, scale_type);
                    });
                }

                if ui.checkbox(&mut prefer_7ths, "7th Chords").changed() {
                    params.project.mutate_state(sync_enabled, |s| {
                        s.prefer_sevenths = prefer_7ths;
                    });
                }

                ui.separator();

                // Modular Page Tabs
                for (i, page) in shell.pages.iter().enumerate() {
                    let selected = shell.ui_state.active_page_idx == i;
                    if ui.selectable_label(selected, page.tab_title()).clicked() {
                        shell.ui_state.active_page_idx = i;
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // Live window size display + UI Zoom selector (drag bottom-right corner to resize W x H)
                    let (cur_w, cur_h) = params.editor_state.size();
                    ui.label(
                        egui::RichText::new(format!("{cur_w}x{cur_h}"))
                            .small()
                            .color(TEXT_MUTED),
                    )
                    .on_hover_text("Drag the bottom-right corner grip to resize window Width & Height");

                    egui::ComboBox::from_id_salt("ui_zoom_combo")
                        .width(56.0)
                        .selected_text(format!("{:.0}%", shell.ui_state.ui_zoom * 100.0))
                        .show_ui(ui, |ui| {
                            for z in [0.75_f32, 0.85, 1.0, 1.15, 1.25] {
                                ui.selectable_value(
                                    &mut shell.ui_state.ui_zoom,
                                    z,
                                    format!("{:.0}%", z * 100.0),
                                );
                            }
                        });

                    ui.separator();

                    // Preview Synth Toggle
                    let mut preview_on = params.preview_enabled.value();
                    if ui.checkbox(&mut preview_on, "Preview").changed() {
                        setter.begin_set_parameter(&params.preview_enabled);
                        setter.set_parameter(&params.preview_enabled, preview_on);
                        setter.end_set_parameter(&params.preview_enabled);
                    }

                    // DAW Sync Toggle
                    let mut sync_on = params.timeline_sync.value();
                    if ui.checkbox(&mut sync_on, "DAW Sync").changed() {
                        setter.begin_set_parameter(&params.timeline_sync);
                        setter.set_parameter(&params.timeline_sync, sync_on);
                        setter.end_set_parameter(&params.timeline_sync);
                        params.project.publish_plan(sync_on);
                    }

                    let bpm = feedback.tempo_bpm();
                    ui.label(
                        egui::RichText::new(format!("{bpm:.1} BPM"))
                            .small()
                            .color(TEXT_MUTED),
                    );
                });
            });
        });
}

fn draw_progression_and_export_bar(
    ui: &mut egui::Ui,
    params: &TonesParams,
    feedback: &AtomicFeedback,
    ui_state: &mut UiState,
) {
    let sync_enabled = params.timeline_sync.value();
    let tempo_bpm = feedback.tempo_bpm();
    let playing_slot = feedback.active_slot_index.load(Ordering::Relaxed);
    let voiced_prog = params.project.compute_voiced_progression();
    let (scale, mut bind_white, mut embed_markers) = params.project.with_state(|s| {
        (
            s.current_scale,
            s.bind_white_keys_only,
            s.embed_chord_markers_on_export,
        )
    });
    let prefer_flats = scale.prefer_flats();

    egui::Frame::NONE
        .fill(BG_PANEL)
        .corner_radius(8.0)
        .inner_margin(10.0)
        .show(ui, |ui| {
            // Header row: Progression label, MIDI Bind options, Export Buttons
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "PROGRESSION ({} Chords)",
                        voiced_prog.len()
                    ))
                    .strong()
                    .color(egui::Color32::WHITE),
                );

                if ui.checkbox(&mut bind_white, "Bind White Keys (C3+)").changed() {
                    params.project.mutate_state(sync_enabled, |s| {
                        s.bind_white_keys_only = bind_white;
                    });
                }

                if ui.checkbox(&mut embed_markers, "Chord Markers").changed() {
                    params.project.mutate_state(sync_enabled, |s| {
                        s.embed_chord_markers_on_export = embed_markers;
                    });
                }

                if ui.button("Clear").clicked() {
                    params.project.mutate_state(sync_enabled, |s| {
                        s.progression.clear();
                    });
                    ui_state.selected_slot = None;
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .button("Open Exports")
                        .on_hover_text("Open the Tones Exports folder to drag .mid files into your DAW")
                        .clicked()
                    {
                        if let Err(e) = open_export_folder() {
                            ui_state.export_status = Some(format!("Open folder failed: {e}"));
                        }
                    }

                    let export_btn = ui.add(
                        egui::Button::new(
                            egui::RichText::new("Export Progression .mid")
                                .strong()
                                .color(egui::Color32::BLACK),
                        )
                        .fill(ACCENT_CYAN),
                    );
                    if export_btn.clicked() {
                        let scale_tag = format!(
                            "{}_{:?}",
                            scale.tonic.name_sharp(),
                            scale.scale_type_id
                        );
                        match export_progression_file(
                            &voiced_prog,
                            &scale_tag,
                            tempo_bpm,
                            prefer_flats,
                            embed_markers,
                        ) {
                            Ok(path) => {
                                ui_state.export_status =
                                    Some(format!("Exported: {}", path.display()));
                            }
                            Err(e) => {
                                ui_state.export_status = Some(format!("Export failed: {e}"));
                            }
                        }
                    }
                });
            });

            if let Some(status) = &ui_state.export_status {
                ui.label(
                    egui::RichText::new(status)
                        .small()
                        .color(egui::Color32::from_rgb(138, 201, 38)),
                );
            }

            ui.add_space(6.0);

            // Horizontal Scrollable Progression Strip
            let mut action_remove: Option<usize> = None;
            let mut action_swap: Option<(usize, usize)> = None;
            let mut action_cycle_dur: Option<usize> = None;

            egui::ScrollArea::horizontal()
                .id_salt("progression_strip_scroll")
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if voiced_prog.is_empty() {
                            ui.label(
                                egui::RichText::new(
                                    "Progression is empty — click '+ Add' on any suggested chord above.",
                                )
                                .color(TEXT_MUTED),
                            );
                        }

                        for (idx, (voiced, dur)) in voiced_prog.iter().enumerate() {
                            let is_selected = ui_state.selected_slot == Some(idx);
                            let is_playing = playing_slot as usize == idx;
                            let border = if is_playing {
                                egui::Color32::from_rgb(255, 202, 58)
                            } else if is_selected {
                                ACCENT_CYAN
                            } else {
                                egui::Color32::from_rgb(52, 58, 72)
                            };

                            egui::Frame::NONE
                                .fill(BG_CARD)
                                .corner_radius(6.0)
                                .stroke(egui::Stroke::new(if is_selected || is_playing { 2.0_f32 } else { 1.0_f32 }, border))
                                .inner_margin(egui::Margin::same(7))
                                .show(ui, |ui| {
                                    ui.set_min_width(116.0);
                                    ui.vertical(|ui| {
                                        let title = voiced.spec.display_name_with_flats(prefer_flats);
                                        let roman = scale.roman_numeral(&voiced.spec);

                                        let head_resp = ui.add(
                                            egui::Button::new(
                                                egui::RichText::new(format!("{}: {title}", idx + 1))
                                                    .strong()
                                                    .color(egui::Color32::WHITE),
                                            )
                                            .frame(false),
                                        );
                                        if head_resp.clicked() {
                                            ui_state.selected_slot = Some(idx);
                                        }
                                        if head_resp.is_pointer_button_down_on() {
                                            if ui_state.auditioning_chord != Some(*voiced) {
                                                ui_state.auditioning_chord = Some(*voiced);
                                                params
                                                    .project
                                                    .set_audition(Some(*voiced), sync_enabled);
                                            }
                                        }

                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new(roman)
                                                    .small()
                                                    .color(ACCENT_CYAN),
                                            );
                                            if ui
                                                .small_button(format!("{dur:.0}b"))
                                                .on_hover_text("Cycle chord duration (1 / 2 / 4 / 8 beats)")
                                                .clicked()
                                            {
                                                action_cycle_dur = Some(idx);
                                            }
                                        });

                                        ui.horizontal(|ui| {
                                            if idx > 0 && ui.small_button("<").clicked() {
                                                action_swap = Some((idx - 1, idx));
                                            }
                                            if idx + 1 < voiced_prog.len()
                                                && ui.small_button(">").clicked()
                                            {
                                                action_swap = Some((idx, idx + 1));
                                            }
                                            if ui
                                                .small_button(".mid")
                                                .on_hover_text("Export single slot to .mid")
                                                .clicked()
                                            {
                                                match export_single_chord_file(
                                                    voiced,
                                                    *dur,
                                                    tempo_bpm,
                                                    prefer_flats,
                                                ) {
                                                    Ok(p) => {
                                                        ui_state.export_status = Some(format!(
                                                            "Exported: {}",
                                                            p.display()
                                                        ));
                                                    }
                                                    Err(e) => {
                                                        ui_state.export_status =
                                                            Some(format!("Export failed: {e}"));
                                                    }
                                                }
                                            }
                                            if ui.small_button("x").clicked() {
                                                action_remove = Some(idx);
                                            }
                                        });
                                    });
                                });
                        }
                    });
                });

            // Apply progression slot mutations
            if let Some(i) = action_remove {
                params.project.mutate_state(sync_enabled, |s| {
                    if i < s.progression.len() {
                        s.progression.remove(i);
                    }
                });
                let new_len = params.project.with_state(|s| s.progression.len());
                ui_state.selected_slot = if new_len == 0 {
                    None
                } else {
                    Some(i.min(new_len - 1))
                };
            } else if let Some((a, b)) = action_swap {
                params.project.mutate_state(sync_enabled, |s| {
                    if a < s.progression.len() && b < s.progression.len() {
                        s.progression.swap(a, b);
                    }
                });
                ui_state.selected_slot = Some(b);
            } else if let Some(i) = action_cycle_dur {
                params.project.mutate_state(sync_enabled, |s| {
                    if let Some(slot) = s.progression.get_mut(i) {
                        slot.duration_beats = match slot.duration_beats as u32 {
                            1 => 2.0,
                            2 => 4.0,
                            4 => 8.0,
                            _ => 1.0,
                        };
                    }
                });
            }
        });
}
