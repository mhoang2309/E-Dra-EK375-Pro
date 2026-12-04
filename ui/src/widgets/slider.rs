//! Horizontal orange slider with the skin's round thumb (`img_thumb.png`).
use super::skin::{self, Backdrop};
use crate::screens::Shared;
use eframe::egui::{pos2, vec2, Color32, Id, Rect, Sense, Ui};

const TRACK_H: f32 = 8.0;
const FILL: Color32 = Color32::from_rgb(0xE3, 0x5A, 0x00);
const REST: Color32 = Color32::from_rgb(0x58, 0x58, 0x58);

/// Track spans `x..x+width`, `y..y+8`; the 16x27 thumb frame's left edge travels `travel` px
/// from `x` (min) to `x+travel` (max). `bd` is what the thumb's soft edge is composited onto.
/// Returns true when `value` changed.
pub fn show(ui: &mut Ui, s: &Shared, id: Id, x: f32, y: f32, width: f32, travel: f32, min: f32, max: f32, value: &mut f32, bd: Backdrop) -> bool {
    let track = Rect::from_min_size(pos2(x, y), vec2(width, TRACK_H));
    let hit = Rect::from_min_size(pos2(x - 4.0, y - 8.0), vec2(width + 8.0, 24.0));
    let resp = ui.interact(hit, id, Sense::click_and_drag());
    let mut changed = false;
    if resp.clicked() || resp.dragged() {
        if let Some(p) = resp.interact_pointer_pos() {
            let t = ((p.x - (x + 8.0)) / travel).clamp(0.0, 1.0);
            let v = (min + t * (max - min)).round();
            if v != *value {
                *value = v;
                changed = true;
            }
        }
    }
    let t = ((*value - min) / (max - min)).clamp(0.0, 1.0);
    let tl = pos2((x + travel * t + 0.6).floor(), (y + TRACK_H * 0.5 - 13.5).round());
    let p = ui.painter();
    p.rect_filled(track, TRACK_H * 0.5, REST);
    p.rect_filled(Rect::from_min_max(track.min, pos2(tl.x + 8.0, track.max.y)), TRACK_H * 0.5, FILL);
    let tex = skin::sprite(ui.ctx(), &s.assets, "img_thumb", skin::skin!("img_thumb.png"), 16, 0, (tl.x as i32, tl.y as i32), bd);
    skin::paint(ui.painter(), &tex, tl);
    changed
}
