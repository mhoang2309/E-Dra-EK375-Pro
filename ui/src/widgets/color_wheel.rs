//! HSV colour wheel (`img_circlepalette.png`, 240x240) with the current colour in the hole and a
//! small ring marking the picked spot. Picking samples the wheel bitmap itself.
use super::skin::{self, Backdrop};
use crate::screens::Shared;
use eframe::egui::{pos2, vec2, Color32, Id, Pos2, Rect, Sense, Stroke, Ui};
use image::RgbaImage;
use std::sync::Arc;

pub const SIZE: f32 = 240.0;
/// Radius of the colour disc in the hole of the wheel.
const DISC_R: f32 = 30.0;

pub struct WheelState {
    pub rgb: [u8; 3],
    /// Marker centre in window coordinates.
    pub marker: Pos2,
}

fn wheel_img() -> Arc<RgbaImage> {
    use std::sync::OnceLock;
    static IMG: OnceLock<Arc<RgbaImage>> = OnceLock::new();
    IMG.get_or_init(|| Arc::new(skin::decode(skin::skin!("img_circlepalette.png")))).clone()
}

/// Marker position (window coordinates) of the wheel pixel closest to `rgb`, for a wheel drawn
/// at `pos`: lets an editor open with the ring on the colour being edited.
pub fn marker_for(pos: Pos2, rgb: [u8; 3]) -> Pos2 {
    let img = wheel_img();
    let dist = |p: [u8; 4]| (0..3).map(|i| (p[i] as i32 - rgb[i] as i32).pow(2)).sum::<i32>();
    let (mut best, mut at) = (i32::MAX, (SIZE / 2.0, 0.0));
    for (x, y, px) in img.enumerate_pixels() {
        if px.0[3] > 200 {
            let d = dist(px.0);
            if d < best {
                best = d;
                at = (x as f32, y as f32);
            }
        }
    }
    pos2(pos.x + at.0 + 0.5, pos.y + at.1 + 0.5)
}

/// Draw the wheel with its top-left at `pos` on a panel of `panel_alpha`. Returns true when the
/// user picked a new colour (`st` is updated).
pub fn show(ui: &mut Ui, s: &Shared, id: Id, pos: Pos2, panel_alpha: u8, st: &mut WheelState) -> bool {
    let rect = Rect::from_min_size(pos, vec2(SIZE, SIZE));
    let tex = skin::sprite(ui.ctx(), &s.assets, "img_circlepalette", skin::skin!("img_circlepalette.png"), 240, 0, (pos.x as i32, pos.y as i32), Backdrop::Panel(panel_alpha));
    skin::paint(ui.painter(), &tex, pos);
    let c = st.rgb;
    ui.painter().circle_filled(rect.center(), DISC_R, Color32::from_rgb(c[0], c[1], c[2]));
    ui.painter().circle_stroke(st.marker, 4.0, Stroke::new(1.5_f32,Color32::from_gray(0xC0)));

    let resp = ui.interact(rect, id, Sense::click_and_drag());
    let mut changed = false;
    if resp.clicked() || resp.dragged() {
        if let Some(p) = resp.interact_pointer_pos() {
            let img = wheel_img();
            let (x, y) = ((p.x - pos.x).floor() as i32, (p.y - pos.y).floor() as i32);
            if x >= 0 && y >= 0 && (x as u32) < img.width() && (y as u32) < img.height() {
                let px = img.get_pixel(x as u32, y as u32).0;
                if px[3] > 200 {
                    st.rgb = [px[0], px[1], px[2]];
                    st.marker = pos2(p.x.floor() + 0.5, p.y.floor() + 0.5);
                    changed = true;
                } else if p.distance(rect.center()) <= DISC_R {
                    // The centre disc re-applies the current colour.
                    changed = true;
                }
            }
        }
    }
    changed
}
