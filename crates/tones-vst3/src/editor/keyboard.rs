use nih_plug_egui::egui;
use tones_core::{PitchClass, ScaleSpec};

/// Draws a 4-octave interactive visual piano keyboard (C2=36 .. B5=83).
pub fn draw_piano_keyboard(
    ui: &mut egui::Ui,
    scale: &ScaleSpec,
    output_mask: u128,
    input_mask: u128,
    preview_notes: &[u8],
) {
    let start_note: u8 = 36; // C2
    let end_note: u8 = 84; // C6 exclusive -> 48 semitones = 28 white keys
    let white_count = 28usize;

    let desired_size = egui::vec2(ui.available_width().max(200.0), 66.0);
    let (rect, _resp) = ui.allocate_exact_size(desired_size, egui::Sense::hover());
    let painter = ui.painter_at(rect);

    let white_w = rect.width() / white_count as f32;
    let white_h = rect.height();
    let black_w = white_w * 0.62;
    let black_h = white_h * 0.58;

    let is_white = |n: u8| matches!(n % 12, 0 | 2 | 4 | 5 | 7 | 9 | 11);

    // 1. Draw white keys
    let mut w_idx = 0usize;
    for note in start_note..end_note {
        if !is_white(note) {
            continue;
        }
        let x0 = rect.left() + w_idx as f32 * white_w;
        let key_rect = egui::Rect::from_min_size(
            egui::pos2(x0, rect.top()),
            egui::vec2(white_w - 1.0, white_h),
        );

        let is_out = (output_mask & (1u128 << note)) != 0 || preview_notes.contains(&note);
        let is_in = (input_mask & (1u128 << note)) != 0;
        let pc = PitchClass::from_u8(note);

        let fill = if is_out {
            egui::Color32::from_rgb(54, 207, 201) // Mint Cyan active chord note
        } else if is_in {
            egui::Color32::from_rgb(255, 146, 76) // Amber input key
        } else {
            egui::Color32::from_rgb(228, 232, 238)
        };

        painter.rect_filled(key_rect, 2.0, fill);
        painter.rect_stroke(
            key_rect,
            2.0,
            egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(35, 39, 48)),
            egui::StrokeKind::Inside,
        );

        // Scale degree indicator dot
        if scale.contains_pc(pc) {
            let dot_color = if pc == scale.tonic {
                egui::Color32::from_rgb(235, 155, 25)
            } else {
                egui::Color32::from_rgb(65, 115, 175)
            };
            painter.circle_filled(
                egui::pos2(key_rect.center().x, key_rect.bottom() - 8.0),
                3.0,
                dot_color,
            );
        }

        // Label C notes
        if note % 12 == 0 {
            let oct = (note as i32 / 12) - 1;
            painter.text(
                egui::pos2(key_rect.center().x, key_rect.bottom() - 18.0),
                egui::Align2::CENTER_CENTER,
                format!("C{oct}"),
                egui::FontId::proportional(9.5),
                egui::Color32::from_rgb(55, 62, 74),
            );
        }

        w_idx += 1;
    }

    // 2. Draw black keys on top
    w_idx = 0;
    for note in start_note..end_note {
        if is_white(note) {
            w_idx += 1;
            continue;
        }
        let x_center = rect.left() + w_idx as f32 * white_w;
        let key_rect = egui::Rect::from_min_size(
            egui::pos2(x_center - black_w * 0.5, rect.top()),
            egui::vec2(black_w, black_h),
        );

        let is_out = (output_mask & (1u128 << note)) != 0 || preview_notes.contains(&note);
        let is_in = (input_mask & (1u128 << note)) != 0;
        let pc = PitchClass::from_u8(note);

        let fill = if is_out {
            egui::Color32::from_rgb(25, 155, 185)
        } else if is_in {
            egui::Color32::from_rgb(225, 110, 50)
        } else {
            egui::Color32::from_rgb(28, 31, 38)
        };

        painter.rect_filled(key_rect, 2.0, fill);
        painter.rect_stroke(
            key_rect,
            2.0,
            egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(12, 14, 18)),
            egui::StrokeKind::Inside,
        );

        if scale.contains_pc(pc) {
            let dot_color = if pc == scale.tonic {
                egui::Color32::from_rgb(255, 195, 65)
            } else {
                egui::Color32::from_rgb(100, 165, 235)
            };
            painter.circle_filled(
                egui::pos2(key_rect.center().x, key_rect.bottom() - 6.0),
                2.5,
                dot_color,
            );
        }
    }
}
