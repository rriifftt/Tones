use nih_plug_egui::egui;
use tones_core::{ChordPack, VoicedChord};

use crate::chord_packs::load_all_chord_packs;
use crate::editor::export_ui::export_progression_file;
use crate::editor::{EditorAppContext, EditorPagePlugin, ACCENT_CYAN, BG_CARD, TEXT_MUTED};

/// Phase 2 Page: Browse & audition JSON Chord Packs by genre / mood, load into progression, or export directly.
pub struct BrowsePage {
    packs: Vec<ChordPack>,
    search_query: String,
    selected_genre: Option<String>,
}

impl Default for BrowsePage {
    fn default() -> Self {
        Self {
            packs: load_all_chord_packs(),
            search_query: String::new(),
            selected_genre: None,
        }
    }
}

impl EditorPagePlugin for BrowsePage {
    fn page_id(&self) -> &'static str {
        "page.browse_packs"
    }

    fn tab_title(&self) -> &'static str {
        "Browse Packs"
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut EditorAppContext<'_>) {
        // Filter / Search Bar
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new("Search:").color(TEXT_MUTED));
            ui.add(
                egui::TextEdit::singleline(&mut self.search_query)
                    .desired_width(160.0)
                    .hint_text("Neo-Soul, Jazz, Warm..."),
            );

            ui.separator();
            ui.label(egui::RichText::new("Genre:").color(TEXT_MUTED));
            if ui
                .selectable_label(self.selected_genre.is_none(), "All")
                .clicked()
            {
                self.selected_genre = None;
            }

            let mut genres: Vec<String> = self.packs.iter().map(|p| p.genre.clone()).collect();
            genres.sort();
            genres.dedup();
            for g in &genres {
                let selected = self.selected_genre.as_deref() == Some(g.as_str());
                if ui.selectable_label(selected, g).clicked() {
                    self.selected_genre = Some(g.clone());
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .button("Reload Packs")
                    .on_hover_text("Reload built-in and ~/Documents/Tones/ChordPacks/*.json")
                    .clicked()
                {
                    self.packs = load_all_chord_packs();
                }
            });
        });

        ui.add_space(6.0);

        let sync_enabled = ctx.params.timeline_sync.value();
        let tempo_bpm = ctx.feedback.tempo_bpm();
        let (voicing_params, voicing_id, embed_markers) = ctx.params.project.with_state(|s| {
            (
                s.voicing_params,
                s.active_voicing_plugin_id.clone(),
                s.embed_chord_markers_on_export,
            )
        });
        let q = self.search_query.to_lowercase();

        egui::ScrollArea::vertical()
            .id_salt("browse_packs_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for pack in &self.packs {
                    if let Some(ref g) = self.selected_genre {
                        if &pack.genre != g {
                            continue;
                        }
                    }
                    if !q.is_empty() {
                        let hay = format!(
                            "{} {} {} {}",
                            pack.name, pack.genre, pack.mood, pack.description
                        )
                        .to_lowercase();
                        if !hay.contains(&q) {
                            continue;
                        }
                    }

                    let prefer_flats = pack.scale.prefer_flats();

                    egui::Frame::NONE
                        .fill(BG_CARD)
                        .corner_radius(6.0)
                        .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(54, 60, 74)))
                        .inner_margin(egui::Margin::same(9))
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    egui::RichText::new(&pack.name)
                                        .strong()
                                        .size(15.0)
                                        .color(egui::Color32::WHITE),
                                );
                                ui.label(
                                    egui::RichText::new(format!("[{}]", pack.genre))
                                        .small()
                                        .color(ACCENT_CYAN),
                                );
                                ui.label(
                                    egui::RichText::new(format!("• {}", pack.mood))
                                        .small()
                                        .color(egui::Color32::from_rgb(255, 202, 58)),
                                );
                                ui.label(
                                    egui::RichText::new(format!(
                                        "Key: {} {}",
                                        pack.scale.tonic.name_preferred(prefer_flats),
                                        pack.scale.scale_type_id.display_name()
                                    ))
                                    .small()
                                    .color(TEXT_MUTED),
                                );

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .button("Export .mid")
                                            .on_hover_text("Export this chord pack directly to .mid")
                                            .clicked()
                                        {
                                            let mut voiced_list =
                                                Vec::with_capacity(pack.chords.len());
                                            let mut prev: Option<VoicedChord> = None;
                                            for slot in &pack.chords {
                                                let v = ctx.params.project.registry().voice_chord(
                                                    &slot.chord,
                                                    prev.as_ref(),
                                                    &voicing_params,
                                                    &voicing_id,
                                                );
                                                voiced_list.push((v, slot.duration_beats));
                                                prev = Some(v);
                                            }
                                            let tag = pack.name.replace(' ', "_");
                                            match export_progression_file(
                                                &voiced_list,
                                                &tag,
                                                tempo_bpm,
                                                prefer_flats,
                                                embed_markers,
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

                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    egui::RichText::new("Load Pack")
                                                        .strong()
                                                        .color(egui::Color32::BLACK),
                                                )
                                                .fill(ACCENT_CYAN),
                                            )
                                            .clicked()
                                        {
                                            let scale = pack.scale;
                                            let chords = pack.chords.clone();
                                            ctx.params.project.mutate_state(sync_enabled, |s| {
                                                s.current_scale = scale;
                                                s.progression = chords;
                                            });
                                            ctx.ui_state.selected_slot = Some(0);
                                        }
                                    },
                                );
                            });

                            if !pack.description.is_empty() {
                                ui.label(
                                    egui::RichText::new(&pack.description)
                                        .small()
                                        .color(TEXT_MUTED),
                                );
                            }

                            ui.add_space(4.0);

                            // Interactive audition chips for each chord in the pack
                            ui.horizontal_wrapped(|ui| {
                                let mut prev: Option<VoicedChord> = None;
                                for slot in &pack.chords {
                                    let voiced = ctx.params.project.registry().voice_chord(
                                        &slot.chord,
                                        prev.as_ref(),
                                        &voicing_params,
                                        &voicing_id,
                                    );
                                    prev = Some(voiced);

                                    let label = format!(
                                        "{} ({})",
                                        slot.chord.display_name_with_flats(prefer_flats),
                                        pack.scale.roman_numeral(&slot.chord)
                                    );
                                    let resp = ui
                                        .button(label)
                                        .on_hover_text("Hold to audition chord");
                                    if resp.is_pointer_button_down_on() {
                                        if ctx.ui_state.auditioning_chord != Some(voiced) {
                                            ctx.ui_state.auditioning_chord = Some(voiced);
                                            ctx.params
                                                .project
                                                .set_audition(Some(voiced), sync_enabled);
                                        }
                                    } else if resp.hovered() {
                                        ctx.ui_state.hover_preview_notes =
                                            voiced.notes_slice().to_vec();
                                    }
                                }
                            });
                        });
                    ui.add_space(6.0);
                }
            });
    }
}
