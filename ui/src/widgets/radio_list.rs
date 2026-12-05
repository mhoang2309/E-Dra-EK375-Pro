//! Vertical radio list of the left panel (30px rows, orange selected row) and the small
//! labelled radio group used for the sleep-time choice.
use super::skin::{self, Backdrop};
use crate::screens::Shared;
use crate::theme::{self, ACCENT};
use eframe::egui::{pos2, vec2, Align2, Color32, Id, Pos2, Rect, Sense, Stroke, Ui};

pub const ROW_H: f32 = 30.0;

fn radio_frame(s: &Shared, ui: &Ui, pos: Pos2, frame: usize, bd: Backdrop) -> eframe::egui::TextureHandle {
    skin::sprite(ui.ctx(), &s.assets, "btn_radiobox", skin::skin!("btn_radiobox.png"), 18, frame, (pos.x as i32, pos.y as i32), bd)
}

/// The list's unselected radio: a 1.3px white ring of radius 8 anti-aliased in gamma space over `body`
/// (20x20 texture centred on the radio centre).
fn ring(ui: &Ui, body: Color32) -> eframe::egui::TextureHandle {
    let key = format!("list_ring_{:02x}{:02x}{:02x}", body.r(), body.g(), body.b());
    skin::cached(ui.ctx(), &key.clone(), || {
        let mut img = eframe::egui::ColorImage::new([20, 20], Color32::TRANSPARENT);
        for j in 0..20 {
            for i in 0..20 {
                let mut cov = 0.0_f32;
                for sy in 0..8 {
                    for sx in 0..8 {
                        let (x, y) = (i as f32 + (sx as f32 + 0.5) / 8.0 - 10.0, j as f32 + (sy as f32 + 0.5) / 8.0 - 10.0);
                        if ((x * x + y * y).sqrt() - 7.98).abs() <= 0.62 {
                            cov += 1.0 / 64.0;
                        }
                    }
                }
                let mix = |b: u8| (b as f32 + (254.0 - b as f32) * cov).round() as u8;
                img.pixels[j * 20 + i] = Color32::from_rgb(mix(body.r()), mix(body.g()), mix(body.b()));
            }
        }
        skin::upload(ui.ctx(), &key, img)
    })
}

/// List of `items` with rows at `origin + i*30`, `width` wide. `body` is the colour behind the
/// unselected rows (for the radio sprite's soft edge). Returns true when the selection changed.
pub fn list(ui: &mut Ui, s: &Shared, id: Id, origin: Pos2, width: f32, items: &[String], selected: &mut usize, body: Color32) -> bool {
    let before = *selected;
    list_click(ui, s, id, origin, width, items, selected, body).map_or(false, |i| i != before)
}

/// [`list`], returning the row clicked this frame (also when it was already selected).
pub fn list_click(ui: &mut Ui, s: &Shared, id: Id, origin: Pos2, width: f32, items: &[String], selected: &mut usize, body: Color32) -> Option<usize> {
    let mut clicked = None;
    for (i, label) in items.iter().enumerate() {
        let r = Rect::from_min_size(pos2(origin.x, origin.y + i as f32 * ROW_H), vec2(width, ROW_H));
        let resp = ui.interact(r, id.with(i), Sense::click());
        let sel = *selected == i;
        let hov = s.hovered(&resp);
        if sel {
            ui.painter().rect_filled(r, 0.0, ACCENT);
        }
        // The list draws its own radio: 18px white disc when selected, 2px grey ring otherwise.
        let c = pos2(r.min.x + 24.0, r.center().y);
        if sel {
            ui.painter().circle_filled(c, 9.0, Color32::from_gray(0xFE));
        } else {
            let tex = ring(ui, body);
            skin::paint(ui.painter(), &tex, pos2(c.x - 10.0, c.y - 10.0));
            let _ = hov;
        }
        let bd = Backdrop::flat(if sel { ACCENT } else { body });
        crate::gditext::text(ui.painter(), pos2(r.min.x + 51.0, r.center().y - 1.0), Align2::LEFT_CENTER, label, theme::semibold(16.0), Color32::WHITE, bd);
        if resp.clicked() {
            *selected = i;
            clicked = Some(i);
        }
    }
    clicked
}

/// Horizontal group: radio circle (18px) centred at `centers[i]`, label centred `label_dy`
/// below. The selected label is orange. Sprites are baked onto `bd`.
pub fn group(ui: &mut Ui, s: &Shared, id: Id, centers: &[Pos2], labels: &[String], label_dy: f32, selected: &mut usize, bd: Backdrop) -> bool {
    let mut changed = false;
    for (i, (c, label)) in centers.iter().zip(labels).enumerate() {
        let hit = Rect::from_center_size(pos2(c.x, c.y + label_dy * 0.5), vec2(86.0, 18.0 + label_dy));
        let resp = ui.interact(hit, id.with(i), Sense::click());
        let sel = *selected == i;
        let rp = pos2(c.x - 9.0, c.y - 9.0);
        let frame = if sel { 4 } else if s.hovered(&resp) { 1 } else { 0 };
        let tex = radio_frame(s, ui, rp, frame, bd);
        skin::paint(ui.painter(), &tex, rp);
        crate::gditext::text(ui.painter(), pos2(c.x - if i == 1 || i == 2 { 0.7 } else { 0.0 }, c.y + label_dy), Align2::CENTER_CENTER, label, theme::semibold(16.0), if sel { ACCENT } else { Color32::WHITE }, bd);
        if resp.clicked() && !sel {
            *selected = i;
            changed = true;
        }
    }
    changed
}

