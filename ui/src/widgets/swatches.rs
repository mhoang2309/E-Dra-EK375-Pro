//! Preset colour swatches: two rows of 7 (31x31 with a 1px grey frame).
use crate::screens::Shared;
use eframe::egui::{pos2, vec2, Color32, Id, Rect, Sense, Ui};

/// The 14 presets of the original (row 1, row 2).
pub const COLORS: [[u8; 3]; 14] = [
    [0xFF, 0x00, 0x00],
    [0xFF, 0x00, 0xFC],
    [0x7E, 0x00, 0xFF],
    [0x00, 0x00, 0xFF],
    [0x00, 0x89, 0xFD],
    [0x00, 0xFC, 0xFF],
    [0x33, 0x99, 0x33],
    [0x00, 0xFF, 0x00],
    [0xB0, 0xFF, 0x00],
    [0xFF, 0xF4, 0x00],
    [0xFF, 0xA5, 0x00],
    [0xE8, 0x55, 0x10],
    [0xFF, 0xFF, 0xFF],
    [0x00, 0x00, 0x00],
];
const SIZE: f32 = 31.0;
const PITCH_X: f32 = 43.0;
const PITCH_Y: f32 = 40.0;

/// Draw the swatches with the first one's top-left at `origin`; returns the clicked colour.
pub fn show(ui: &mut Ui, s: &Shared, id: Id, origin: eframe::egui::Pos2) -> Option<[u8; 3]> {
    let _ = s;
    let mut picked = None;
    for (i, c) in COLORS.iter().enumerate() {
        let (col, row) = ((i % 7) as f32, (i / 7) as f32);
        let r = Rect::from_min_size(pos2(origin.x + col * PITCH_X, origin.y + row * PITCH_Y), vec2(SIZE, SIZE));
        let resp = ui.interact(r, id.with(i), Sense::click());
        // Frame: 50% grey, opaque.
        ui.painter().rect_filled(r, 0.0, Color32::from_gray(0x7F));
        ui.painter().rect_filled(r.shrink(1.0), 0.0, Color32::from_rgb(c[0], c[1], c[2]));
        if resp.clicked() {
            picked = Some(*c);
        }
    }
    picked
}
