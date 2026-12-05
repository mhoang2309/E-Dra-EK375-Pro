//! Hover tooltips like the original's (standard Windows tooltip: light box, thin grey border,
//! dark text, shown under the pointer after a short delay). Texts come from the original's
//! language strings (`kb(..)`), e.g. 27 "Quay lại trang chủ", 300 "Thêm sơ đồ chiếu sáng tùy chỉnh".
use crate::gditext;
use crate::screens::Shared;
use crate::theme;
use crate::widgets::skin::Backdrop;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Id, Rect, Response, Ui};

/// Hover time before the tooltip appears (Windows default `TTDT_INITIAL`).
const DELAY: f64 = 0.5;
const FILL: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
const BORDER: Color32 = Color32::from_rgb(0x76, 0x76, 0x76);
const TEXT: Color32 = Color32::from_rgb(0x57, 0x57, 0x57);
/// Window size the tooltip is kept inside.
const SCREEN: Rect = Rect { min: pos2(0.0, 0.0), max: pos2(1200.0, 720.0) };

/// Show `text` (one line per `\n`) while `resp` is hovered. No-op in screenshot mode.
pub fn show(ui: &Ui, s: &Shared, resp: &Response, text: &str) {
    if s.frozen || text.is_empty() {
        return;
    }
    let ctx = ui.ctx();
    let key = resp.id.with("tip_since");
    if !resp.hovered() {
        ctx.data_mut(|d| d.remove::<f64>(key));
        return;
    }
    let now = ctx.input(|i| i.time);
    let since = ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(key, || now));
    if now - since < DELAY {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(DELAY - (now - since) + 0.01));
        return;
    }
    let Some(ptr) = ctx.input(|i| i.pointer.hover_pos()) else { return };
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::new("ek375_tip")));
    let font = theme::regular(13.0);
    let lines: Vec<&str> = text.lines().collect();
    let line_h = 17.0;
    let w = lines.iter().map(|l| gditext::measure(&p, l, &font).x).fold(0.0_f32, f32::max);
    let size = vec2((w + 12.0).ceil(), (lines.len() as f32 * line_h + 6.0).ceil());
    // Below-right of the cursor like Windows, flipped to stay inside the window.
    let mut min = pos2(ptr.x.round(), (ptr.y + 20.0).round());
    if min.x + size.x > SCREEN.max.x - 2.0 {
        min.x = SCREEN.max.x - 2.0 - size.x;
    }
    if min.y + size.y > SCREEN.max.y - 2.0 {
        min.y = ptr.y - 6.0 - size.y;
    }
    let r = Rect::from_min_size(min, size);
    p.rect_filled(r, 0.0, BORDER);
    p.rect_filled(r.shrink(1.0), 0.0, FILL);
    for (i, l) in lines.iter().enumerate() {
        let y = r.min.y + 3.0 + line_h * (i as f32 + 0.5);
        gditext::text(&p, pos2(r.min.x + 6.0, y), Align2::LEFT_CENTER, l, font.clone(), TEXT, Backdrop::flat(FILL));
    }
}

/// First letter upper-case (some original strings start lower-case, e.g. 25 "ánh sáng tùy chỉnh").
pub fn capitalized(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}
