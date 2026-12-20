use nih_plug_egui::egui;
use tones_core::{GuitarTuning, PitchClass, ScaleSpec};

const NUM_FRETS: usize = 15;

/// Renders an interactive-styled 6-string guitar fretboard visualizer (Phase 2)
/// displaying scale tones, active output chord notes, live MIDI input, and hover preview notes.
pub fn draw_guitar_fretboard(
    ui: &mut egui::Ui,
    scale: &ScaleSpec,
    tuning: GuitarTuning,
    output_mask: u128,
    input_mask: u128,
    hover_notes: &[u8],
) {
    let desired_width = ui.available_width().max(520.0);
    let height = 94.0_f32;
    let (rect, _resp) =
        ui.allocate_exact_size(egui::vec2(desired_width, height), egui::Sense::hover());

    let painter = ui.painter_at(rect);

    // Fretboard wood background
    painter.rect_filled(rect, 4.0, egui::Color32::from_rgb(28, 24, 22));

    let left_margin = 28.0_f32;
    let right_margin = 10.0_f32;
    let top_margin = 14.0_f32;
    let bottom_margin = 14.0_f32;
    let board_rect = egui::Rect::from_min_max(
        egui::pos2(rect.left() + left_margin, rect.top() + top_margin),
        egui::pos2(rect.right() - right_margin, rect.bottom() - bottom_margin),
    );

    let fret_w = board_rect.width() / NUM_FRETS as f32;
    let string_gap = board_rect.height() / 5.0;

    // Fret inlay dots (3, 5, 7, 9, 12 double, 15)
    for fret in [3usize, 5, 7, 9, 12, 15] {
        let cx = board_rect.left() + (fret as f32 - 0.5) * fret_w;
        if fret == 12 {
            painter.circle_filled(
                egui::pos2(cx, board_rect.top() + string_gap * 1.5),
                3.0,
                egui::Color32::from_rgb(76, 72, 68),
            );
            painter.circle_filled(
                egui::pos2(cx, board_rect.top() + string_gap * 3.5),
                3.0,
                egui::Color32::from_rgb(76, 72, 68),
            );
        } else {
            painter.circle_filled(
                egui::pos2(cx, board_rect.center().y),
                3.0,
                egui::Color32::from_rgb(76, 72, 68),
            );
        }
        painter.text(
            egui::pos2(cx, rect.bottom() - 6.0),
            egui::Align2::CENTER_CENTER,
            format!("{fret}"),
            egui::FontId::monospace(8.5),
            egui::Color32::from_rgb(130, 138, 152),
        );
    }

    // Nut (fret 0) & fret wires
    painter.line_segment(
        [
            egui::pos2(board_rect.left(), board_rect.top()),
            egui::pos2(board_rect.left(), board_rect.bottom()),
        ],
        egui::Stroke::new(3.0_f32, egui::Color32::from_rgb(210, 205, 195)),
    );
    for f in 1..=NUM_FRETS {
        let x = board_rect.left() + f as f32 * fret_w;
        painter.line_segment(
            [
                egui::pos2(x, board_rect.top()),
                egui::pos2(x, board_rect.bottom()),
            ],
            egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(82, 82, 90)),
        );
    }

    let open = tuning.open_strings();
    let labels = tuning.string_labels();
    let prefer_flats = scale.prefer_flats();

    // Draw strings from high E (top, index 5) down to low E (bottom, index 0)
    for row in 0..6usize {
        let s_idx = 5 - row;
        let y = board_rect.top() + row as f32 * string_gap;
        let thickness = 1.0 + (5 - s_idx) as f32 * 0.25;

        painter.line_segment(
            [
                egui::pos2(board_rect.left(), y),
                egui::pos2(board_rect.right(), y),
            ],
            egui::Stroke::new(thickness, egui::Color32::from_rgb(145, 148, 158)),
        );

        // Open string label
        painter.text(
            egui::pos2(rect.left() + 10.0, y),
            egui::Align2::CENTER_CENTER,
            labels[s_idx],
            egui::FontId::monospace(10.0),
            egui::Color32::from_rgb(185, 192, 205),
        );

        // Draw note markers along frets 0..=NUM_FRETS
        for fret in 0..=NUM_FRETS {
            let midi = open[s_idx] + fret as u8;
            let pc = PitchClass::from_u8(midi);
            let is_out = ((output_mask >> midi) & 1) != 0;
            let is_in = ((input_mask >> midi) & 1) != 0;
            let is_hover = hover_notes.contains(&midi);
            let in_scale = scale.contains_pc(pc);

            if !is_out && !is_in && !is_hover && !in_scale {
                continue;
            }

            let cx = if fret == 0 {
                board_rect.left() - 6.0
            } else {
                board_rect.left() + (fret as f32 - 0.5) * fret_w
            };

            if is_out || is_in || is_hover {
                let (fill, text_col) = if is_out {
                    (egui::Color32::from_rgb(54, 207, 201), egui::Color32::BLACK)
                } else if is_hover {
                    (egui::Color32::from_rgb(186, 110, 255), egui::Color32::WHITE)
                } else {
                    (egui::Color32::from_rgb(255, 166, 62), egui::Color32::BLACK)
                };
                painter.circle_filled(egui::pos2(cx, y), 6.2, fill);
                painter.text(
                    egui::pos2(cx, y),
                    egui::Align2::CENTER_CENTER,
                    pc.name_preferred(prefer_flats),
                    egui::FontId::proportional(8.0),
                    text_col,
                );
            } else if in_scale {
                let dot_col = if pc == scale.tonic {
                    egui::Color32::from_rgb(54, 155, 155)
                } else {
                    egui::Color32::from_rgb(58, 72, 86)
                };
                painter.circle_filled(egui::pos2(cx, y), 3.0, dot_col);
            }
        }
    }
}
