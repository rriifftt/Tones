use std::sync::atomic::Ordering;

use nih_plug_egui::egui;
use tones_core::{ArrangeLaneData, ScheduledMidiNote, SketchLane, TrackRole};

use crate::editor::export_ui::export_multilane_file;
use crate::editor::{EditorAppContext, EditorPagePlugin, ACCENT_CYAN, BG_CARD, TEXT_MUTED};

/// Phase 3 Page: Multi-Lane Arrange Timeline (Chords / Bass / Arp / Melody),
/// Motion Generator assignment, Locked/Unlocked note editing, Sketch Lanes,
/// and SMF Format 1 Multi-Track Export.
pub struct ArrangePage {
    expanded_unlock_lane: Option<usize>,
}

impl Default for ArrangePage {
    fn default() -> Self {
        Self {
            expanded_unlock_lane: None,
        }
    }
}

fn role_color(role: TrackRole) -> egui::Color32 {
    match role {
        TrackRole::Chord => egui::Color32::from_rgb(54, 207, 201),
        TrackRole::Bass => egui::Color32::from_rgb(255, 146, 76),
        TrackRole::Arp => egui::Color32::from_rgb(224, 86, 253),
        TrackRole::Melody => egui::Color32::from_rgb(138, 201, 38),
    }
}

impl EditorPagePlugin for ArrangePage {
    fn page_id(&self) -> &'static str {
        "page.arrange"
    }

    fn tab_title(&self) -> &'static str {
        "Arrange"
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut EditorAppContext<'_>) {
        let sync_enabled = ctx.params.timeline_sync.value();
        let tempo_bpm = ctx.feedback.tempo_bpm();
        let host_playing = ctx.feedback.host_playing.load(Ordering::Relaxed);
        let transport_beats = ctx.feedback.transport_beats();

        let voiced_prog = ctx.params.project.compute_voiced_progression();
        let total_beats: f64 = voiced_prog
            .iter()
            .map(|(_, d)| d.max(0.25))
            .sum::<f64>()
            .max(4.0);

        let (scale, mut lanes, sketches, embed_markers) = ctx.params.project.with_state(|s| {
            (
                s.current_scale,
                s.arrange_lanes.clone(),
                s.sketch_lanes.clone(),
                s.embed_chord_markers_on_export,
            )
        });
        let prefer_flats = scale.prefer_flats();

        let motion_list: Vec<(&'static str, &'static str)> = ctx
            .params
            .project
            .registry()
            .motion_plugins()
            .iter()
            .map(|m| (m.id(), m.display_name()))
            .collect();

        // 1. Header Bar
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new("MULTI-LANE ARRANGE")
                    .strong()
                    .color(egui::Color32::WHITE),
            );
            ui.separator();

            if ui
                .small_button("Enable Full Band")
                .on_hover_text("Unmute Chords, Bass, and Arp lanes for multi-track playback & export")
                .clicked()
            {
                ctx.params.project.mutate_state(sync_enabled, |s| {
                    for l in &mut s.arrange_lanes {
                        l.solo = false;
                        l.muted = matches!(l.role, TrackRole::Melody);
                    }
                });
                lanes = ctx.params.project.with_state(|s| s.arrange_lanes.clone());
            }

            if ui
                .small_button("Enable All 4")
                .on_hover_text("Unmute all 4 lanes (Chords, Bass, Arp, Melody)")
                .clicked()
            {
                ctx.params.project.mutate_state(sync_enabled, |s| {
                    for l in &mut s.arrange_lanes {
                        l.solo = false;
                        l.muted = false;
                    }
                });
                lanes = ctx.params.project.with_state(|s| s.arrange_lanes.clone());
            }

            if ui.small_button("Reset Lanes").clicked() {
                ctx.params.project.mutate_state(sync_enabled, |s| {
                    s.arrange_lanes = ArrangeLaneData::default_lanes();
                });
                lanes = ctx.params.project.with_state(|s| s.arrange_lanes.clone());
                self.expanded_unlock_lane = None;
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let btn = ui.add(
                    egui::Button::new(
                        egui::RichText::new("Export Multi-Track .mid (Fmt 1)")
                            .strong()
                            .color(egui::Color32::BLACK),
                    )
                    .fill(ACCENT_CYAN),
                );
                if btn.clicked() {
                    let tracks = ctx.params.project.compute_active_arrange_tracks();
                    let scale_tag =
                        format!("{}_{:?}", scale.tonic.name_sharp(), scale.scale_type_id);
                    match export_multilane_file(
                        &voiced_prog,
                        tracks,
                        &scale_tag,
                        tempo_bpm,
                        prefer_flats,
                        embed_markers,
                    ) {
                        Ok(path) => {
                            ctx.ui_state.export_status =
                                Some(format!("Exported Multi-Track (Fmt 1): {}", path.display()));
                        }
                        Err(e) => {
                            ctx.ui_state.export_status = Some(format!("Export failed: {e}"));
                        }
                    }
                }
            });
        });

        ui.add_space(6.0);

        let mut lanes_dirty = false;
        let any_solo = lanes.iter().any(|l| l.solo);

        egui::ScrollArea::vertical()
            .id_salt("arrange_main_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // 2. Chord Ruler Header aligned with timeline lanes
                ui.horizontal(|ui| {
                    ui.allocate_space(egui::vec2(278.0, 18.0));
                    let ruler_w = ui.available_width().max(180.0);
                    let (ruler_rect, _) = ui.allocate_exact_size(
                        egui::vec2(ruler_w, 18.0),
                        egui::Sense::hover(),
                    );
                    let painter = ui.painter_at(ruler_rect);
                    painter.rect_filled(ruler_rect, 3.0, egui::Color32::from_rgb(20, 23, 30));

                    let mut beat_cursor = 0.0f64;
                    for (voiced, dur) in &voiced_prog {
                        let len = dur.max(0.25);
                        let x0 = ruler_rect.left()
                            + (beat_cursor / total_beats) as f32 * ruler_rect.width();
                        let x1 = ruler_rect.left()
                            + ((beat_cursor + len) / total_beats) as f32 * ruler_rect.width();
                        painter.line_segment(
                            [
                                egui::pos2(x0, ruler_rect.top()),
                                egui::pos2(x0, ruler_rect.bottom()),
                            ],
                            egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(60, 68, 84)),
                        );
                        let label = voiced.spec.display_name_with_flats(prefer_flats);
                        painter.text(
                            egui::pos2(x0 + 4.0, ruler_rect.center().y),
                            egui::Align2::LEFT_CENTER,
                            label,
                            egui::FontId::proportional(11.0),
                            ACCENT_CYAN,
                        );
                        let _ = x1;
                        beat_cursor += len;
                    }
                });

                ui.add_space(4.0);

                // 3. Multi-Lane Rows
                for (lane_idx, lane) in lanes.iter_mut().enumerate() {
                    let lane_color = role_color(lane.role);
                    let is_audible = if any_solo { lane.solo } else { !lane.muted };
                    let rendered_notes =
                        ctx.params
                            .project
                            .render_lane_notes(lane, &voiced_prog, scale);

                    egui::Frame::NONE
                        .fill(BG_CARD)
                        .corner_radius(6.0)
                        .stroke(egui::Stroke::new(
                            1.0_f32,
                            if is_audible {
                                lane_color.linear_multiply(0.55)
                            } else {
                                egui::Color32::from_rgb(48, 52, 64)
                            },
                        ))
                        .inner_margin(egui::Margin::same(6))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                // Left Control Strip (fixed width)
                                ui.vertical(|ui| {
                                    ui.set_min_width(264.0);
                                    ui.set_max_width(264.0);

                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new(&lane.name)
                                                .strong()
                                                .color(if is_audible {
                                                    lane_color
                                                } else {
                                                    TEXT_MUTED
                                                }),
                                        );

                                        // Mute Toggle
                                        let m_btn = egui::Button::new(
                                            egui::RichText::new("M").small().color(if lane.muted {
                                                egui::Color32::WHITE
                                            } else {
                                                TEXT_MUTED
                                            }),
                                        )
                                        .fill(if lane.muted {
                                            egui::Color32::from_rgb(190, 56, 56)
                                        } else {
                                            egui::Color32::from_rgb(44, 48, 60)
                                        });
                                        if ui.add(m_btn).clicked() {
                                            lane.muted = !lane.muted;
                                            lanes_dirty = true;
                                        }

                                        // Solo Toggle
                                        let s_btn = egui::Button::new(
                                            egui::RichText::new("S").small().color(if lane.solo {
                                                egui::Color32::BLACK
                                            } else {
                                                TEXT_MUTED
                                            }),
                                        )
                                        .fill(if lane.solo {
                                            egui::Color32::from_rgb(255, 202, 58)
                                        } else {
                                            egui::Color32::from_rgb(44, 48, 60)
                                        });
                                        if ui.add(s_btn).clicked() {
                                            lane.solo = !lane.solo;
                                            lanes_dirty = true;
                                        }

                                        // Locked (Chord Follow) vs Unlocked (Custom Edit) Toggle
                                        let lock_label = if lane.locked { "Locked" } else { "Edit" };
                                        let lock_btn = egui::Button::new(
                                            egui::RichText::new(lock_label).small().color(
                                                if lane.locked {
                                                    egui::Color32::WHITE
                                                } else {
                                                    egui::Color32::BLACK
                                                },
                                            ),
                                        )
                                        .fill(if lane.locked {
                                            egui::Color32::from_rgb(48, 56, 72)
                                        } else {
                                            ACCENT_CYAN
                                        });
                                        if ui
                                            .add(lock_btn)
                                            .on_hover_text(
                                                "Locked: auto-follows chord progression. Edit (Unlocked): customize individual notes.",
                                            )
                                            .clicked()
                                        {
                                            if lane.locked {
                                                // Snapshot current generated notes into custom_notes
                                                lane.custom_notes = rendered_notes.clone();
                                                lane.locked = false;
                                                self.expanded_unlock_lane = Some(lane_idx);
                                            } else {
                                                lane.locked = true;
                                                if self.expanded_unlock_lane == Some(lane_idx) {
                                                    self.expanded_unlock_lane = None;
                                                }
                                            }
                                            lanes_dirty = true;
                                        }
                                    });

                                    ui.horizontal(|ui| {
                                        // Motion Plugin selector (when locked)
                                        let cur_m_name = motion_list
                                            .iter()
                                            .find(|(id, _)| *id == lane.motion_plugin_id)
                                            .map(|(_, n)| *n)
                                            .unwrap_or("Block Chords");

                                        ui.add_enabled_ui(lane.locked, |ui| {
                                            egui::ComboBox::from_id_salt(format!(
                                                "lane_motion_{lane_idx}"
                                            ))
                                            .width(142.0)
                                            .selected_text(cur_m_name)
                                            .show_ui(ui, |ui| {
                                                for (id, name) in &motion_list {
                                                    if ui
                                                        .selectable_label(
                                                            lane.motion_plugin_id == *id,
                                                            *name,
                                                        )
                                                        .clicked()
                                                    {
                                                        lane.motion_plugin_id = (*id).to_string();
                                                        lanes_dirty = true;
                                                    }
                                                }
                                            });
                                        });

                                        // MIDI Channel (1-16 UI, 0-15 internal)
                                        let mut ch_display = (lane.midi_channel & 0x0F) + 1;
                                        if ui
                                            .add(
                                                egui::DragValue::new(&mut ch_display)
                                                    .range(1..=16)
                                                    .prefix("Ch:"),
                                            )
                                            .changed()
                                        {
                                            lane.midi_channel = ch_display.saturating_sub(1);
                                            lanes_dirty = true;
                                        }

                                        // Octave Offset (-2..+2)
                                        if ui
                                            .add(
                                                egui::DragValue::new(&mut lane.octave_offset)
                                                    .range(-2..=2)
                                                    .prefix("Oct:"),
                                            )
                                            .changed()
                                        {
                                            lanes_dirty = true;
                                        }
                                    });
                                });

                                // Right Mini Piano-Roll Canvas
                                let canvas_w = ui.available_width().max(180.0);
                                let (rect, _) = ui.allocate_exact_size(
                                    egui::vec2(canvas_w, 48.0),
                                    egui::Sense::hover(),
                                );
                                draw_lane_piano_roll(
                                    ui,
                                    rect,
                                    &rendered_notes,
                                    &voiced_prog,
                                    total_beats,
                                    if is_audible {
                                        lane_color
                                    } else {
                                        lane_color.linear_multiply(0.32)
                                    },
                                    host_playing.then_some(transport_beats.rem_euclid(total_beats)),
                                );
                            });

                            // Unlocked Note Editor Drawer
                            if !lane.locked {
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "Unlocked Note Editor ({} notes):",
                                            lane.custom_notes.len()
                                        ))
                                        .small()
                                        .color(ACCENT_CYAN),
                                    );
                                    if ui.small_button("Transpose +1st").clicked() {
                                        for n in &mut lane.custom_notes {
                                            n.note = n.note.saturating_add(1).min(127);
                                        }
                                        lanes_dirty = true;
                                    }
                                    if ui.small_button("Transpose -1st").clicked() {
                                        for n in &mut lane.custom_notes {
                                            n.note = n.note.saturating_sub(1);
                                        }
                                        lanes_dirty = true;
                                    }
                                    if ui.small_button("+ Add Note").clicked() {
                                        let next_beat = lane
                                            .custom_notes
                                            .last()
                                            .map(|n| (n.start_beats + n.duration_beats) % total_beats)
                                            .unwrap_or(0.0);
                                        let pitch = lane
                                            .custom_notes
                                            .last()
                                            .map(|n| n.note)
                                            .unwrap_or(60);
                                        lane.custom_notes.push(ScheduledMidiNote {
                                            start_beats: next_beat,
                                            duration_beats: 1.0,
                                            note: pitch,
                                            velocity: 96,
                                            channel: lane.midi_channel & 0x0F,
                                        });
                                        lanes_dirty = true;
                                    }
                                    if ui.small_button("Re-Sync from Motion").clicked() {
                                        let mut tmp = lane.clone();
                                        tmp.locked = true;
                                        lane.custom_notes = ctx
                                            .params
                                            .project
                                            .render_lane_notes(&tmp, &voiced_prog, scale);
                                        lanes_dirty = true;
                                    }
                                });

                                // Editable compact list of first 12 notes (prevents huge UI bloat)
                                let mut remove_note_idx: Option<usize> = None;
                                ui.horizontal_wrapped(|ui| {
                                    for (ni, note) in lane.custom_notes.iter_mut().take(12).enumerate()
                                    {
                                        egui::Frame::NONE
                                            .fill(egui::Color32::from_rgb(22, 26, 34))
                                            .corner_radius(4.0)
                                            .inner_margin(egui::Margin::symmetric(5, 2))
                                            .show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    if ui
                                                        .add(
                                                            egui::DragValue::new(&mut note.note)
                                                                .range(24..=108)
                                                                .prefix("N:"),
                                                        )
                                                        .changed()
                                                    {
                                                        lanes_dirty = true;
                                                    }
                                                    if ui
                                                        .add(
                                                            egui::DragValue::new(
                                                                &mut note.start_beats,
                                                            )
                                                            .speed(0.25)
                                                            .range(0.0..=total_beats)
                                                            .prefix("@"),
                                                        )
                                                        .changed()
                                                    {
                                                        lanes_dirty = true;
                                                    }
                                                    if ui.small_button("x").clicked() {
                                                        remove_note_idx = Some(ni);
                                                    }
                                                });
                                            });
                                    }
                                    if lane.custom_notes.len() > 12 {
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "+{} more notes",
                                                lane.custom_notes.len() - 12
                                            ))
                                            .small()
                                            .color(TEXT_MUTED),
                                        );
                                    }
                                });
                                if let Some(ri) = remove_note_idx {
                                    lane.custom_notes.remove(ri);
                                    lanes_dirty = true;
                                }
                            }
                        });
                    ui.add_space(4.0);
                }

                if lanes_dirty {
                    let updated_lanes = lanes.clone();
                    ctx.params.project.mutate_state(sync_enabled, |s| {
                        s.arrange_lanes = updated_lanes;
                        if let Some(ch_lane) =
                            s.arrange_lanes.iter().find(|l| l.id == "lane.chords")
                        {
                            s.active_motion_plugin_id = ch_lane.motion_plugin_id.clone();
                        }
                    });
                }

                ui.add_space(6.0);

                // 4. Sketch Lanes Section (Compare & Swap Alternative Progressions)
                egui::Frame::NONE
                    .fill(BG_CARD)
                    .corner_radius(6.0)
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "SKETCH LANES ({})",
                                    sketches.len()
                                ))
                                .strong()
                                .color(egui::Color32::WHITE),
                            );
                            if ui.small_button("+ Save Current as Sketch").clicked() {
                                ctx.params.project.mutate_state(sync_enabled, |s| {
                                    let idx = s.sketch_lanes.len() + 1;
                                    s.sketch_lanes.push(SketchLane {
                                        name: format!("Sketch {idx}"),
                                        slots: s.progression.clone(),
                                    });
                                });
                            }
                        });

                        if sketches.is_empty() {
                            ui.label(
                                egui::RichText::new(
                                    "Save snapshots of your progression here to A/B compare and swap arrangements.",
                                )
                                .small()
                                .color(TEXT_MUTED),
                            );
                        } else {
                            let mut load_idx: Option<usize> = None;
                            let mut swap_idx: Option<usize> = None;
                            let mut del_idx: Option<usize> = None;

                            for (si, sk) in sketches.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(&sk.name)
                                            .strong()
                                            .color(ACCENT_CYAN),
                                    );
                                    let summary: String = sk
                                        .slots
                                        .iter()
                                        .take(8)
                                        .map(|sl| sl.chord.display_name_with_flats(prefer_flats))
                                        .collect::<Vec<_>>()
                                        .join(" -> ");
                                    ui.label(egui::RichText::new(summary).small().color(TEXT_MUTED));

                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.small_button("x").clicked() {
                                                del_idx = Some(si);
                                            }
                                            if ui.small_button("Swap").clicked() {
                                                swap_idx = Some(si);
                                            }
                                            if ui.small_button("Load").clicked() {
                                                load_idx = Some(si);
                                            }
                                        },
                                    );
                                });
                            }

                            if let Some(i) = load_idx {
                                ctx.params.project.mutate_state(sync_enabled, |s| {
                                    if let Some(sk) = s.sketch_lanes.get(i) {
                                        s.progression = sk.slots.clone();
                                    }
                                });
                            } else if let Some(i) = swap_idx {
                                ctx.params.project.mutate_state(sync_enabled, |s| {
                                    if let Some(sk) = s.sketch_lanes.get_mut(i) {
                                        std::mem::swap(&mut s.progression, &mut sk.slots);
                                    }
                                });
                            } else if let Some(i) = del_idx {
                                ctx.params.project.mutate_state(sync_enabled, |s| {
                                    if i < s.sketch_lanes.len() {
                                        s.sketch_lanes.remove(i);
                                    }
                                });
                            }
                        }
                    });
            });
    }
}

fn draw_lane_piano_roll(
    ui: &egui::Ui,
    rect: egui::Rect,
    notes: &[ScheduledMidiNote],
    voiced_prog: &[(tones_core::VoicedChord, f64)],
    total_beats: f64,
    note_color: egui::Color32,
    playhead_beat: Option<f64>,
) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, egui::Color32::from_rgb(18, 20, 26));

    // Chord boundary vertical lines
    let mut beat_cursor = 0.0f64;
    for (_, dur) in voiced_prog {
        let len = dur.max(0.25);
        let x = rect.left() + (beat_cursor / total_beats) as f32 * rect.width();
        painter.line_segment(
            [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
            egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(42, 47, 58)),
        );
        beat_cursor += len;
    }

    if !notes.is_empty() {
        let min_p = notes.iter().map(|n| n.note).min().unwrap_or(48).saturating_sub(2);
        let max_p = notes.iter().map(|n| n.note).max().unwrap_or(72).saturating_add(2);
        let span = (max_p.saturating_sub(min_p)).max(12) as f32;

        for n in notes {
            let x0 = rect.left() + (n.start_beats / total_beats) as f32 * rect.width();
            let x1 = rect.left()
                + ((n.start_beats + n.duration_beats) / total_beats) as f32 * rect.width();
            let norm_y = (n.note.saturating_sub(min_p) as f32) / span;
            let y = rect.bottom() - 4.0 - norm_y * (rect.height() - 8.0);
            let bar = egui::Rect::from_min_max(
                egui::pos2(x0, (y - 2.0).max(rect.top() + 1.0)),
                egui::pos2((x1 - 1.0).max(x0 + 2.0), (y + 2.0).min(rect.bottom() - 1.0)),
            );
            painter.rect_filled(bar, 1.5, note_color);
        }
    }

    // Playhead indicator
    if let Some(ph) = playhead_beat {
        let x = rect.left() + (ph / total_beats) as f32 * rect.width();
        painter.line_segment(
            [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
            egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(255, 202, 58)),
        );
    }
}
