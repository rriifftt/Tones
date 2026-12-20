use nih_plug_egui::egui;
use tones_core::{ChordQuality, ChordSpec, ProgressionSlot};

use crate::editor::export_ui::export_single_chord_file;
use crate::editor::{EditorAppContext, EditorPagePlugin, ACCENT_CYAN, BG_CARD, TEXT_MUTED};

/// Phase 2 Page: Colors & Voicings palette.
/// Lets the user audition all registered voicing plugins (Close, Auto VL, Drop 2/3, Open 1/2, Guitar)
/// and explore harmonic color / extension / slash-bass variations for the selected slot.
pub struct ColorsPage;

impl Default for ColorsPage {
    fn default() -> Self {
        Self
    }
}

impl EditorPagePlugin for ColorsPage {
    fn page_id(&self) -> &'static str {
        "page.colors_voicings"
    }

    fn tab_title(&self) -> &'static str {
        "Colors & Voicings"
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut EditorAppContext<'_>) {
        let sync_enabled = ctx.params.timeline_sync.value();
        let tempo_bpm = ctx.feedback.tempo_bpm();
        let voiced_prog = ctx.params.project.compute_voiced_progression();
        let selected_idx = ctx
            .ui_state
            .selected_slot
            .filter(|&i| i < voiced_prog.len())
            .or_else(|| voiced_prog.len().checked_sub(1));

        let (scale, voicing_params, active_voicing_id, slot_override) =
            ctx.params.project.with_state(|s| {
                let ov = selected_idx
                    .and_then(|i| s.progression.get(i))
                    .and_then(|slot| slot.voicing_override.clone());
                (
                    s.current_scale,
                    s.voicing_params,
                    s.active_voicing_plugin_id.clone(),
                    ov,
                )
            });

        let prefer_flats = scale.prefer_flats();
        let target_chord = selected_idx
            .map(|i| voiced_prog[i].0.spec)
            .unwrap_or_else(|| ChordSpec::new(scale.tonic, ChordQuality::Maj7));
        let prev_voiced = selected_idx
            .and_then(|i| i.checked_sub(1))
            .map(|i| voiced_prog[i].0);

        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new(format!(
                    "Target Chord: {}",
                    target_chord.display_name_with_flats(prefer_flats)
                ))
                .strong()
                .size(15.0)
                .color(egui::Color32::WHITE),
            );
            if let Some(idx) = selected_idx {
                ui.label(
                    egui::RichText::new(format!("(Slot {})", idx + 1))
                        .small()
                        .color(ACCENT_CYAN),
                );
            }
            if slot_override.is_some() {
                if ui.small_button("Clear Slot Override").clicked() {
                    if let Some(idx) = selected_idx {
                        ctx.params.project.mutate_state(sync_enabled, |s| {
                            if let Some(slot) = s.progression.get_mut(idx) {
                                slot.voicing_override = None;
                            }
                        });
                    }
                }
            }
        });

        ui.add_space(6.0);

        egui::ScrollArea::vertical()
            .id_salt("colors_voicings_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // Section 1: Voicing Variations (Drop 2, Drop 3, Open 1/2, Guitar, Close, Auto VL)
                ui.label(
                    egui::RichText::new("VOICING TRANSFORMATIONS (Hold Play to audition, Apply to Slot or Global)")
                        .strong()
                        .small()
                        .color(ACCENT_CYAN),
                );
                ui.add_space(4.0);

                let voicers: Vec<(&'static str, &'static str)> = ctx
                    .params
                    .project
                    .registry()
                    .voicing_plugins()
                    .iter()
                    .map(|v| (v.id(), v.display_name()))
                    .collect();

                ui.horizontal_wrapped(|ui| {
                    for (vid, vname) in &voicers {
                        let voiced = ctx.params.project.registry().voice_chord(
                            &target_chord,
                            prev_voiced.as_ref(),
                            &voicing_params,
                            vid,
                        );
                        let is_active_global = active_voicing_id == *vid;
                        let is_slot_ov = slot_override.as_deref() == Some(*vid);
                        let stroke_color = if is_slot_ov {
                            egui::Color32::from_rgb(255, 202, 58)
                        } else if is_active_global {
                            ACCENT_CYAN
                        } else {
                            egui::Color32::from_rgb(54, 60, 74)
                        };

                        egui::Frame::NONE
                            .fill(BG_CARD)
                            .corner_radius(6.0)
                            .stroke(egui::Stroke::new(1.2_f32, stroke_color))
                            .inner_margin(egui::Margin::same(8))
                            .show(ui, |ui| {
                                ui.set_min_width(168.0);
                                ui.label(
                                    egui::RichText::new(*vname)
                                        .strong()
                                        .color(egui::Color32::WHITE),
                                );
                                let note_names: Vec<String> = voiced
                                    .notes_slice()
                                    .iter()
                                    .map(|&n| {
                                        let pc = tones_core::PitchClass::from_u8(n);
                                        let oct = (n as i32 / 12) - 1;
                                        format!("{}{}", pc.name_preferred(prefer_flats), oct)
                                    })
                                    .collect();
                                ui.label(
                                    egui::RichText::new(note_names.join(" "))
                                        .small()
                                        .color(TEXT_MUTED),
                                );
                                ui.add_space(3.0);
                                ui.horizontal(|ui| {
                                    let play_resp = ui.small_button("Play");
                                    if play_resp.is_pointer_button_down_on() {
                                        if ctx.ui_state.auditioning_chord != Some(voiced) {
                                            ctx.ui_state.auditioning_chord = Some(voiced);
                                            ctx.params
                                                .project
                                                .set_audition(Some(voiced), sync_enabled);
                                        }
                                    } else if play_resp.hovered() {
                                        ctx.ui_state.hover_preview_notes =
                                            voiced.notes_slice().to_vec();
                                    }

                                    if let Some(idx) = selected_idx {
                                        if ui
                                            .small_button("Slot")
                                            .on_hover_text("Apply this voicing to the selected slot only")
                                            .clicked()
                                        {
                                            let id_str = (*vid).to_string();
                                            ctx.params.project.mutate_state(sync_enabled, |s| {
                                                if let Some(slot) = s.progression.get_mut(idx) {
                                                    slot.voicing_override = Some(id_str);
                                                }
                                            });
                                        }
                                    }

                                    if ui
                                        .small_button("Global")
                                        .on_hover_text("Use this voicing for the whole progression")
                                        .clicked()
                                    {
                                        let id_str = (*vid).to_string();
                                        ctx.params.project.mutate_state(sync_enabled, |s| {
                                            s.active_voicing_plugin_id = id_str;
                                        });
                                    }

                                    if ui
                                        .small_button(".mid")
                                        .on_hover_text("Export this voiced chord to .mid")
                                        .clicked()
                                    {
                                        match export_single_chord_file(
                                            &voiced,
                                            4.0,
                                            tempo_bpm,
                                            prefer_flats,
                                        ) {
                                            Ok(p) => {
                                                ctx.ui_state.export_status =
                                                    Some(format!("Exported: {}", p.display()));
                                            }
                                            Err(e) => {
                                                ctx.ui_state.export_status =
                                                    Some(format!("Export failed: {e}"));
                                            }
                                        }
                                    }
                                });
                            });
                    }
                });

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(6.0);

                // Section 2: Harmonic Color Variations (same root, all qualities)
                ui.label(
                    egui::RichText::new(format!(
                        "CHORD COLOR VARIATIONS ON ROOT [{}] (Replace selected slot or append)",
                        target_chord.root.name_preferred(prefer_flats)
                    ))
                    .strong()
                    .small()
                    .color(egui::Color32::from_rgb(255, 146, 76)),
                );
                ui.add_space(4.0);

                let effective_voicer = slot_override.as_deref().unwrap_or(&active_voicing_id);
                ui.horizontal_wrapped(|ui| {
                    for quality in ChordQuality::ALL {
                        let cand = ChordSpec::new(target_chord.root, quality);
                        let voiced = ctx.params.project.registry().voice_chord(
                            &cand,
                            prev_voiced.as_ref(),
                            &voicing_params,
                            effective_voicer,
                        );
                        let is_current = cand.quality == target_chord.quality;
                        let diatonic = scale.is_chord_diatonic(&cand);
                        let border = if is_current {
                            ACCENT_CYAN
                        } else if diatonic {
                            egui::Color32::from_rgb(90, 140, 130)
                        } else {
                            egui::Color32::from_rgb(56, 62, 76)
                        };

                        egui::Frame::NONE
                            .fill(BG_CARD)
                            .corner_radius(5.0)
                            .stroke(egui::Stroke::new(1.0_f32, border))
                            .inner_margin(egui::Margin::same(6))
                            .show(ui, |ui| {
                                ui.set_min_width(118.0);
                                ui.label(
                                    egui::RichText::new(cand.display_name_with_flats(prefer_flats))
                                        .strong()
                                        .color(egui::Color32::WHITE),
                                );
                                ui.horizontal(|ui| {
                                    let play_resp = ui.small_button("Play");
                                    if play_resp.is_pointer_button_down_on() {
                                        if ctx.ui_state.auditioning_chord != Some(voiced) {
                                            ctx.ui_state.auditioning_chord = Some(voiced);
                                            ctx.params
                                                .project
                                                .set_audition(Some(voiced), sync_enabled);
                                        }
                                    } else if play_resp.hovered() {
                                        ctx.ui_state.hover_preview_notes =
                                            voiced.notes_slice().to_vec();
                                    }

                                    if let Some(idx) = selected_idx {
                                        if ui
                                            .small_button("Set")
                                            .on_hover_text("Replace selected slot with this color")
                                            .clicked()
                                        {
                                            ctx.params.project.mutate_state(sync_enabled, |s| {
                                                if let Some(slot) = s.progression.get_mut(idx) {
                                                    slot.chord = cand;
                                                }
                                            });
                                        }
                                    }

                                    if ui
                                        .small_button("+")
                                        .on_hover_text("Append to progression")
                                        .clicked()
                                    {
                                        ctx.params.project.mutate_state(sync_enabled, |s| {
                                            if s.progression.len() < 64 {
                                                s.progression.push(ProgressionSlot::new(cand, 4.0));
                                            }
                                        });
                                    }
                                });
                            });
                    }
                });
            });
    }
}
