use nih_plug_egui::egui;
use tones_core::{ProgressionSlot, SuggestionCategory, SuggestionContext, VoicedChord};

use crate::editor::export_ui::export_single_chord_file;
use crate::editor::{EditorAppContext, EditorPagePlugin, BG_CARD, TEXT_MUTED};

/// Phase 1 Core Page: Contextual Chord Suggestion Advisor & Voicing Controls.
pub struct CreateSuggestPage {
    filter: Option<SuggestionCategory>,
}

impl Default for CreateSuggestPage {
    fn default() -> Self {
        Self { filter: None }
    }
}

impl EditorPagePlugin for CreateSuggestPage {
    fn page_id(&self) -> &'static str {
        "page.create_suggest"
    }

    fn tab_title(&self) -> &'static str {
        "Create & Suggest"
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut EditorAppContext<'_>) {
        // 1. Suggestion Filter & Voicing Control Bar
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new("Filter:").color(TEXT_MUTED));
            let filters: &[(Option<SuggestionCategory>, &str)] = &[
                (None, "All"),
                (Some(SuggestionCategory::Diatonic), "Diatonic"),
                (Some(SuggestionCategory::Borrowed), "Borrowed / Modal"),
                (Some(SuggestionCategory::SecondaryDominant), "Secondary Dom"),
                (Some(SuggestionCategory::Substitution), "Substitution"),
                (Some(SuggestionCategory::Adventurous), "Adventurous"),
            ];
            for &(cat, label) in filters {
                if ui.selectable_label(self.filter == cat, label).clicked() {
                    self.filter = cat;
                }
            }

            ui.separator();

            // Voicing plugin selector
            let current_voicing_id = ctx
                .params
                .project
                .with_state(|s| s.active_voicing_plugin_id.clone());
            let voicing_list: Vec<(&'static str, &'static str)> = ctx
                .params
                .project
                .registry()
                .voicing_plugins()
                .iter()
                .map(|p| (p.id(), p.display_name()))
                .collect();

            let current_v_name = voicing_list
                .iter()
                .find(|(id, _)| *id == current_voicing_id)
                .map(|(_, n)| *n)
                .unwrap_or("Auto Voice-Lead");

            let sync_enabled = ctx.params.timeline_sync.value();
            egui::ComboBox::from_id_salt("voicing_plugin_combo")
                .selected_text(format!("Voicing: {current_v_name}"))
                .show_ui(ui, |ui| {
                    for (id, name) in &voicing_list {
                        if ui
                            .selectable_label(current_voicing_id == *id, *name)
                            .clicked()
                        {
                            let new_id = (*id).to_string();
                            ctx.params.project.mutate_state(sync_enabled, |s| {
                                s.active_voicing_plugin_id = new_id;
                            });
                        }
                    }
                });

            // Octave & Bass controls
            let (mut oct, mut add_bass) = ctx
                .params
                .project
                .with_state(|s| (s.voicing_params.base_octave, s.voicing_params.add_bass_octave));
            if ui
                .add(egui::DragValue::new(&mut oct).range(2..=6).prefix("Oct:"))
                .changed()
            {
                ctx.params.project.mutate_state(sync_enabled, |s| {
                    s.voicing_params.base_octave = oct;
                });
            }
            if ui.checkbox(&mut add_bass, "Bass Oct").changed() {
                ctx.params.project.mutate_state(sync_enabled, |s| {
                    s.voicing_params.add_bass_octave = add_bass;
                });
            }
        });

        ui.add_space(6.0);

        // 2. Build SuggestionContext from currently selected (or last) progression slot
        let voiced_prog = ctx.params.project.compute_voiced_progression();
        let selected_idx = ctx
            .ui_state
            .selected_slot
            .filter(|&i| i < voiced_prog.len())
            .or_else(|| voiced_prog.len().checked_sub(1));

        let prev_chord: Option<VoicedChord> = selected_idx.map(|i| voiced_prog[i].0);

        let (scale, prefer_sevenths, voicing_params, voicing_id, history) =
            ctx.params.project.with_state(|s| {
                (
                    s.current_scale,
                    s.prefer_sevenths,
                    s.voicing_params,
                    s.active_voicing_plugin_id.clone(),
                    s.progression.iter().map(|p| p.chord).collect::<Vec<_>>(),
                )
            });

        let prefer_flats = scale.prefer_flats();
        let sugg_ctx = SuggestionContext {
            scale,
            prev_chord,
            target_slot_chord: selected_idx.map(|i| voiced_prog[i].0.spec),
            progression_history: history,
            destination_scale: None,
            prefer_sevenths,
            voicing_params,
        };

        let suggestions = ctx
            .params
            .project
            .registry()
            .generate_suggestions(&sugg_ctx, &voicing_id);

        let prev_label = prev_chord
            .map(|c| c.spec.display_name_with_flats(prefer_flats))
            .unwrap_or_else(|| "Start of Progression".to_string());

        ui.label(
            egui::RichText::new(format!(
                "Suggested Next Chords after [{prev_label}] — Click Play to audition, + to append, .mid to export"
            ))
            .small()
            .color(TEXT_MUTED),
        );
        ui.add_space(4.0);

        // 3. Responsive Card Grid
        let tempo_bpm = ctx.feedback.tempo_bpm();
        let sync_enabled = ctx.params.timeline_sync.value();

        egui::ScrollArea::vertical()
            .id_salt("suggest_cards_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let avail_w = (ui.available_width() - 14.0).max(180.0);
                let cols = ((avail_w / 196.0).floor() as usize).max(1);
                let spacing_x = 8.0_f32;
                let card_w =
                    ((avail_w - spacing_x * (cols.saturating_sub(1) as f32)) / cols as f32 - 16.0)
                        .max(145.0);

                let filtered: Vec<_> = suggestions
                    .iter()
                    .filter(|s| self.filter.map_or(true, |cat| s.category == cat))
                    .collect();

                egui::Grid::new("suggestion_cards_grid")
                    .spacing([spacing_x, 8.0])
                    .show(ui, |ui| {
                        for (idx, item) in filtered.iter().enumerate() {
                            let badge_color = match item.category {
                                SuggestionCategory::Diatonic => {
                                    egui::Color32::from_rgb(54, 207, 201)
                                }
                                SuggestionCategory::Borrowed => {
                                    egui::Color32::from_rgb(255, 146, 76)
                                }
                                SuggestionCategory::SecondaryDominant => {
                                    egui::Color32::from_rgb(224, 86, 253)
                                }
                                SuggestionCategory::Substitution => {
                                    egui::Color32::from_rgb(255, 202, 58)
                                }
                                _ => egui::Color32::from_rgb(138, 201, 38),
                            };

                            egui::Frame::NONE
                                .fill(BG_CARD)
                                .corner_radius(6.0)
                                .stroke(egui::Stroke::new(1.0_f32, badge_color.linear_multiply(0.45)))
                                .inner_margin(egui::Margin::same(8))
                                .show(ui, |ui| {
                                    ui.set_min_width(card_w);
                                    ui.set_max_width(card_w);

                                    ui.horizontal(|ui| {
                                        let name = item.chord.display_name_with_flats(prefer_flats);
                                        ui.label(
                                            egui::RichText::new(name)
                                                .strong()
                                                .size(16.0)
                                                .color(egui::Color32::WHITE),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.label(
                                                    egui::RichText::new(&item.roman_numeral)
                                                        .strong()
                                                        .color(badge_color),
                                                );
                                            },
                                        );
                                    });

                                    ui.label(
                                        egui::RichText::new(&item.reason_tag)
                                            .small()
                                            .color(TEXT_MUTED),
                                    );

                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "Score {:.0}% | VL {}st",
                                                item.total_score, item.voice_leading_cost
                                            ))
                                            .small()
                                            .color(egui::Color32::from_rgb(175, 185, 200)),
                                        );
                                    });

                                    ui.add_space(4.0);
                                    ui.horizontal(|ui| {
                                        let play_resp = ui.button("Play");
                                        if play_resp.is_pointer_button_down_on() {
                                            if ctx.ui_state.auditioning_chord
                                                != Some(item.preview_voicing)
                                            {
                                                ctx.ui_state.auditioning_chord =
                                                    Some(item.preview_voicing);
                                                ctx.params.project.set_audition(
                                                    Some(item.preview_voicing),
                                                    sync_enabled,
                                                );
                                            }
                                        } else if play_resp.hovered() {
                                            ctx.ui_state.hover_preview_notes =
                                                item.preview_voicing.notes_slice().to_vec();
                                        }

                                        if ui.button("+ Add").clicked() {
                                            let chord = item.chord;
                                            ctx.params.project.mutate_state(sync_enabled, |s| {
                                                if s.progression.len() < 64 {
                                                    s.progression
                                                        .push(ProgressionSlot::new(chord, 4.0));
                                                }
                                            });
                                            let new_len = ctx
                                                .params
                                                .project
                                                .with_state(|s| s.progression.len());
                                            ctx.ui_state.selected_slot = new_len.checked_sub(1);
                                        }

                                        if ui
                                            .button(".mid")
                                            .on_hover_text("Export this single chord as a .mid file")
                                            .clicked()
                                        {
                                            match export_single_chord_file(
                                                &item.preview_voicing,
                                                4.0,
                                                tempo_bpm,
                                                prefer_flats,
                                            ) {
                                                Ok(path) => {
                                                    ctx.ui_state.export_status = Some(format!(
                                                        "Exported: {}",
                                                        path.display()
                                                    ));
                                                }
                                                Err(e) => {
                                                    ctx.ui_state.export_status =
                                                        Some(format!("Export failed: {e}"));
                                                }
                                            }
                                        }
                                    });
                                });

                            if (idx + 1) % cols == 0 {
                                ui.end_row();
                            }
                        }
                    });
            });
    }
}
