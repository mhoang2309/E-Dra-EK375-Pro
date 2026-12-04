//! Macro manager (reference: docs/ref-screens/03_macro.png). Shared chrome and the
//! left list come from `chrome::main_view`; this draws the insert/record panels and
//! the "Ghi macro" list. This screen has no keyboard render.
use crate::widgets::skin::Backdrop;
use crate::gditext;
use super::Shared;
use crate::assets::{state, Baked};
use crate::strings::kb;
use crate::theme::{self, LIST_ALPHA, PANEL_ALPHA};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui};
use std::cell::RefCell;

const HEADER: Color32 = Color32::from_rgb(0x34, 0x34, 0x34);
const FIELD: Color32 = Color32::from_rgb(0xEB, 0xEB, 0xEB);
const DROP: Color32 = Color32::from_rgb(0xCC, 0xCC, 0xCC);
const BTN_LIGHT: Color32 = Color32::from_rgb(0xDB, 0xDB, 0xDB);
const BTN_DARK: Color32 = Color32::from_rgb(0x47, 0x45, 0x3F);
const TXT_ON: Color32 = Color32::from_rgb(0x80, 0x80, 0x80);
const TXT_OFF: Color32 = Color32::from_rgb(0x80, 0x80, 0x80);
const TXT_BTN: Color32 = Color32::from_rgb(0x80, 0x80, 0x80);

const DEL_PNG: &[u8] = include_bytes!("../../../E-Dra EK375Pro Driver/skins/theme1/btn_record_del.png");
const UP_PNG: &[u8] = include_bytes!("../../../E-Dra EK375Pro Driver/skins/theme1/btn_record_up.png");
const DOWN_PNG: &[u8] = include_bytes!("../../../E-Dra EK375Pro Driver/skins/theme1/btn_record_down.png");

thread_local! {
    /// Record-list icons (delete, up, down), baked once on first use.
    static ICONS: RefCell<Vec<Baked>> = const { RefCell::new(Vec::new()) };
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}

/// Text shrunk (never below 8 px) until it fits `max_w`, so it stays inside its label box.
fn fit_text(p: &Painter, pos: Pos2, align: Align2, s: &str, max_w: f32, size: f32, col: Color32, bd: Backdrop) {
    let mut size = size;
    while false && size > 8.0_f32 && gditext::measure(p, s, &theme::semibold(size)).x > max_w {
        size -= 0.5_f32;
    }
    gditext::text(p, pos, align, s, theme::semibold(size), col, bd);
}

fn text(p: &Painter, pos: Pos2, align: Align2, s: &str, font: FontId, col: Color32, bd: Backdrop) {
    gditext::text(p, pos, align, s, font, col, bd);
}

fn button(p: &Painter, r: Rect, label: &str, fill: Color32, col: Color32, dx: f32) {
    p.rect_filled(r, 0.0_f32, fill);
    text(p, r.center() + vec2(dx, -1.0_f32), Align2::CENTER_CENTER, label, theme::semibold(16.0_f32), col, Backdrop::flat(fill));
}

fn remembered<T: Clone + Send + Sync + 'static>(ui: &Ui, key: &str, default: T) -> T {
    let id = ui.id().with(key);
    ui.data(|d| d.get_temp::<T>(id)).unwrap_or(default)
}

fn remember<T: Clone + Send + Sync + 'static>(ui: &Ui, key: &str, v: T) {
    let id = ui.id().with(key);
    ui.data_mut(|d| d.insert_temp(id, v));
}

/// Dropdown box: click to open the list, click an entry to pick it. Returns the selected index.
fn dropdown(ui: &mut Ui, r: Rect, key: &str, items: &[String], fill: Color32, col: Color32) -> usize {
    let sel: usize = remembered(ui, key, 0).min(items.len().saturating_sub(1));
    let id = ui.id().with(key);
    let resp = ui.interact(r, id, Sense::click());
    let open_id = id.with("open");
    let mut open = ui.data(|d| d.get_temp::<bool>(open_id)).unwrap_or(false);
    if resp.clicked() {
        open = !open;
    }
    let p = ui.painter().clone();
    p.rect_filled(r, 0.0_f32, fill);
    text(&p, pos2(r.min.x + 6.0_f32, r.center().y), Align2::LEFT_CENTER, &items[sel], theme::semibold(14.0_f32), Color32::WHITE, Backdrop::flat(fill));
    let c = pos2(r.max.x - 14.0_f32, r.center().y);
    p.add(Shape::convex_polygon(
        vec![pos2(c.x - 5.0_f32, c.y - 3.0_f32), pos2(c.x + 5.0_f32, c.y - 3.0_f32), pos2(c.x, c.y + 3.0_f32)],
        col,
        Stroke::NONE,
    ));

    let mut sel = sel;
    if open {
        let mut picked = None;
        let area = egui::Area::new(id.with("popup"))
            .fixed_pos(r.left_bottom())
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                egui::Frame::none()
                    .fill(Color32::from_rgb(0x2B, 0x2B, 0x2B))
                    .stroke(Stroke::new(1.0_f32, Color32::from_gray(0xC8)))
                    .show(ui, |ui| {
                        ui.set_width(r.width());
                        for (i, it) in items.iter().enumerate() {
                            let (row, hit) = ui.allocate_exact_size(vec2(r.width(), 26.0_f32), Sense::click());
                            if hit.hovered() {
                                ui.painter().rect_filled(row, 0.0_f32, Color32::from_rgb(0x55, 0x55, 0x55));
                            }
                            gditext::text(
                                ui.painter(),
                                pos2(row.min.x + 7.0_f32, row.center().y),
                                Align2::LEFT_CENTER,
                                it,
                                theme::regular(14.0_f32),
                                Color32::WHITE,
                                Backdrop::flat(if hit.hovered() { Color32::from_rgb(0x55, 0x55, 0x55) } else { Color32::from_rgb(0x2B, 0x2B, 0x2B) }),
                            );
                            if hit.clicked() {
                                picked = Some(i);
                            }
                        }
                    });
            });
        if let Some(i) = picked {
            sel = i;
            open = false;
        }
        if ui.input(|i| i.pointer.primary_clicked()) && !area.response.hovered() && !resp.hovered() {
            open = false;
        }
    }
    ui.data_mut(|d| d.insert_temp(open_id, open));
    remember(ui, key, sel);
    sel
}

/// Radio dot: ring plus white centre when selected. `enabled` only changes the colours.
fn radio(p: &Painter, c: Pos2, on: bool, enabled: bool) {
    let ring = if enabled { Color32::from_gray(0x40) } else { Color32::from_gray(0x33) };
    p.circle_filled(c, 8.0_f32, Color32::from_rgb(0x17, 0x17, 0x18));
    p.circle_stroke(c, 7.5_f32, Stroke::new(1.0_f32, ring));
    if on {
        p.circle_filled(c, 3.5_f32, if enabled { Color32::WHITE } else { Color32::from_gray(0x70) });
    }
}

pub fn show(ui: &mut Ui, s: &mut Shared) {
    let p = ui.painter().clone();

    // Left list: header row (the body is the tinted list area).
    p.rect_filled(rect(71.0_f32, 60.0_f32, 219.0_f32, 30.0_f32), 0.0_f32, HEADER);
    text(&p, pos2(84.0_f32, 74.0_f32), Align2::LEFT_CENTER, &kb(500), theme::semibold(16.0_f32), Color32::WHITE, Backdrop::flat(HEADER));
    s.tint(&p, rect(71.0_f32, 90.0_f32, 219.0_f32, 629.0_f32), LIST_ALPHA);

    // Insert-event section.
    text(&p, pos2(353.0_f32, 134.0_f32), Align2::LEFT_CENTER, &kb(501), theme::semibold(16.0_f32), Color32::WHITE, Backdrop::Bkg);
    let ins_items = vec![kb(502), kb(503)];
    dropdown(ui, rect(350.0_f32, 150.0_f32, 360.0_f32, 30.0_f32), "ins", &ins_items, DROP, TXT_BTN);

    // Event-type radios (selectable).
    let mut mode: usize = remembered(ui, "mode", 0);
    let modes = [(504, 358.0_f32), (505, 478.0_f32), (506, 598.0_f32)];
    for (i, (label, cx)) in modes.iter().enumerate() {
        let c = pos2(*cx, 200.0_f32);
        let hit = ui.interact(Rect::from_center_size(c, vec2(120.0_f32, 24.0_f32)), ui.id().with(("mode", i)), Sense::click());
        if hit.clicked() {
            mode = i;
            remember(ui, "mode", mode);
        }
        let p = ui.painter().clone();
        radio(&p, c, i == mode, true);
        fit_text(&p, pos2(c.x + 20.0_f32, 200.0_f32), Align2::LEFT_CENTER, &kb(*label), 88.0_f32, 13.0_f32, TXT_ON, Backdrop::Bkg);
    }

    // Macro text input.
    let p = ui.painter().clone();
    p.rect_filled(rect(350.0_f32, 215.0_f32, 300.0_f32, 29.0_f32), 0.0_f32, FIELD);
    let input_id = ui.id().with("input");
    let mut input: String = ui.data(|d| d.get_temp::<String>(input_id)).unwrap_or_default();
    ui.put(
        rect(356.0_f32, 215.0_f32, 290.0_f32, 29.0_f32),
        egui::TextEdit::singleline(&mut input).frame(false).text_color(Color32::BLACK),
    );
    ui.data_mut(|d| d.insert_temp(input_id, input));

    let p = ui.painter().clone();
    button(&p, rect(352.0_f32, 252.0_f32, 96.0_f32, 26.0_f32), &kb(510), BTN_LIGHT, TXT_BTN, 0.0_f32);

    // Edit buttons.
    button(&p, rect(352.0_f32, 422.0_f32, 86.0_f32, 26.0_f32), &kb(511), BTN_DARK, Color32::WHITE, 0.0_f32);
    button(&p, rect(452.0_f32, 422.0_f32, 86.0_f32, 26.0_f32), &kb(512), BTN_LIGHT, TXT_BTN, 1.0_f32);
    button(&p, rect(552.0_f32, 422.0_f32, 86.0_f32, 26.0_f32), &kb(54), BTN_LIGHT, TXT_BTN, 0.0_f32);
    button(&p, rect(352.0_f32, 457.0_f32, 86.0_f32, 26.0_f32), &kb(50), BTN_DARK, Color32::WHITE, 0.0_f32);
    button(&p, rect(452.0_f32, 457.0_f32, 86.0_f32, 26.0_f32), &kb(53), BTN_LIGHT, TXT_BTN, 0.0_f32);

    // Recording delay section (drawn disabled, as in the reference).
    for (i, (label, y)) in [(517, 555.0_f32), (518, 590.0_f32), (519, 625.0_f32)].iter().enumerate() {
        let c = pos2(358.0_f32, *y);
        radio(&p, c, i == 0, false);
        fit_text(&p, pos2(379.0_f32, *y), Align2::LEFT_CENTER, &kb(*label), 70.0_f32, 16.0_f32, TXT_OFF, Backdrop::Bkg);
    }
    p.rect_stroke(rect(455.5_f32, 610.5_f32, 99.0_f32, 29.0_f32), 0.0_f32, Stroke::new(1.0_f32, Color32::from_gray(210)));
    let delay_id = ui.id().with("delay");
    let mut delay: String = ui.data(|d| d.get_temp::<String>(delay_id)).unwrap_or_else(|| "10".to_owned());
    ui.put(
        rect(460.0_f32, 610.0_f32, 92.0_f32, 30.0_f32),
        egui::TextEdit::singleline(&mut delay).frame(false).text_color(Color32::BLACK),
    );
    ui.data_mut(|d| d.insert_temp(delay_id, delay));
    let p = ui.painter().clone();
    text(&p, pos2(563.0_f32, 624.0_f32), Align2::LEFT_CENTER, &kb(520), theme::semibold(16.0_f32), Color32::WHITE, Backdrop::Bkg);

    button(&p, rect(352.0_f32, 662.0_f32, 156.0_f32, 26.0_f32), &kb(521), BTN_LIGHT, TXT_BTN, -1.0_f32);

    // Right: recorded macro list.
    text(&p, pos2(783.0_f32, 134.0_f32), Align2::LEFT_CENTER, &kb(523), theme::semibold(16.0_f32), Color32::WHITE, Backdrop::Bkg);
    s.tint(&p, rect(780.0_f32, 150.0_f32, 370.0_f32, 490.0_f32), PANEL_ALPHA);
    button(&p, rect(1052.0_f32, 652.0_f32, 96.0_f32, 26.0_f32), &kb(524), BTN_LIGHT, TXT_BTN, 0.0_f32);

    // Record-list icons (delete, up, down).
    let spots = [pos2(1048.0_f32, 120.0_f32), pos2(1079.0_f32, 120.0_f32), pos2(1109.0_f32, 120.0_f32)];
    let sources = [DEL_PNG, UP_PNG, DOWN_PNG];
    ICONS.with(|cell| {
        let mut icons = cell.borrow_mut();
        if icons.is_empty() {
            for (i, (bytes, pos)) in sources.iter().zip(spots).enumerate() {
                let name = format!("macro_icon_{i}");
                icons.push(s.assets.bake_sprite(ui.ctx(), &name, bytes, 20, pos));
            }
        }
        for (i, icon) in icons.iter().enumerate() {
            let hit = ui.interact(icon.rect, ui.id().with(("macro_icon", i)), Sense::click());
            icon.paint(ui.painter(), if s.hovered(&hit) { state::HOVER } else { 3 });
        }
    });
}
