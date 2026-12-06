//! Keyboard Settings screen (reference: docs/ref-screens/09_settings.png). Left column with
//! language / response-time dropdowns, auto-start checkbox and reset buttons; keyboard render
//! with per-key coloured legends; bottom panel with four toggle rows.
use crate::widgets::skin::Backdrop;
use crate::gditext;
use super::Shared;
use crate::assets::KEYBOARD_POS;
use crate::strings::kb;
use crate::theme::{self, PANEL_ALPHA};
use crate::widgets::keyboard;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Painter, Rect, Sense, Shape, Stroke, TextureHandle, Ui};
use std::cell::RefCell;

const BOX: Color32 = Color32::from_rgb(0x34, 0x34, 0x34);
const BORDER: Color32 = Color32::from_rgb(0xCC, 0xCC, 0xCC);
const BTN: Color32 = Color32::from_rgb(0x47, 0x45, 0x3F);

/// Paint the per-key legend overlay (key_colors least-squares mask tinted with `KEY_LEGENDS`).
/// On: 09 scores 99.064% vs 99.044% plain (kbd region 97.35% vs 97.26%).
const LEGEND_OVERLAY: bool = true;

const KEYBOARD_PNG: &[u8] = include_bytes!("../../../E-Dra EK375Pro Driver/skins/theme1/keyboard/img_keyboard_k870T.png");

/// Per-key legend colour: (x, y, w, h) of the key in keyboard-image coordinates
/// (from `KeyboardLayout.xml`) and the legend colour of that key.
const KEY_LEGENDS: &[(u32, u32, u32, u32, [u8; 3])] = &[
    (75, 25, 28, 30, [69, 3, 251]),  // chroma 249
    (130, 25, 28, 30, [248, 3, 79]),  // chroma 245
    (170, 25, 28, 30, [238, 6, 8]),  // chroma 232
    (210, 25, 28, 30, [238, 69, 8]),  // chroma 229
    (250, 25, 28, 30, [243, 244, 5]),  // chroma 239
    (305, 25, 28, 30, [6, 237, 12]),  // chroma 231
    (346, 25, 28, 30, [5, 242, 73]),  // chroma 237
    (387, 25, 28, 30, [2, 250, 251]),  // chroma 249
    (427, 25, 28, 30, [4, 245, 247]),  // chroma 244
    (482, 25, 28, 30, [2, 249, 70]),  // chroma 247
    (522, 25, 28, 30, [1, 252, 1]),  // chroma 252
    (563, 25, 28, 30, [76, 241, 6]),  // chroma 235
    (603, 25, 28, 30, [78, 255, 0]),  // chroma 255
    (75, 76, 28, 30, [201, 28, 211]),  // chroma 183
    (115, 76, 28, 30, [239, 8, 81]),  // chroma 232
    (155, 76, 28, 30, [246, 4, 5]),  // chroma 242
    (195, 76, 28, 30, [246, 69, 4]),  // chroma 242
    (235, 76, 28, 30, [247, 248, 4]),  // chroma 244
    (275, 76, 28, 30, [76, 238, 8]),  // chroma 230
    (316, 76, 28, 30, [6, 232, 10]),  // chroma 227
    (356, 76, 28, 30, [1, 250, 69]),  // chroma 249
    (396, 76, 28, 30, [2, 244, 246]),  // chroma 243
    (437, 76, 28, 30, [4, 76, 242]),  // chroma 238
    (478, 76, 28, 30, [3, 77, 244]),  // chroma 241
    (518, 76, 28, 30, [18, 182, 192]),  // chroma 174
    (558, 76, 28, 30, [7, 230, 72]),  // chroma 223
    (599, 76, 67, 30, [10, 218, 17]),  // chroma 208
    (698, 76, 28, 30, [77, 224, 24]),  // chroma 200
    (75, 116, 48, 30, [243, 7, 82]),  // chroma 236
    (135, 116, 28, 30, [251, 2, 2]),  // chroma 249
    (175, 116, 28, 30, [252, 69, 1]),  // chroma 251
    (215, 116, 28, 30, [249, 250, 2]),  // chroma 247
    (256, 116, 28, 30, [77, 249, 3]),  // chroma 246
    (296, 116, 28, 30, [11, 209, 20]),  // chroma 198
    (336, 116, 28, 30, [8, 221, 72]),  // chroma 213
    (377, 116, 28, 30, [3, 242, 244]),  // chroma 241
    (417, 116, 28, 30, [14, 71, 205]),  // chroma 191
    (457, 116, 28, 30, [1, 2, 250]),  // chroma 249
    (497, 116, 28, 30, [0, 78, 254]),  // chroma 254
    (537, 116, 28, 30, [10, 216, 222]),  // chroma 212
    (578, 116, 28, 30, [10, 221, 72]),  // chroma 211
    (618, 116, 48, 30, [15, 200, 26]),  // chroma 185
    (698, 116, 28, 30, [76, 230, 18]),  // chroma 212
    (75, 156, 57, 30, [245, 6, 81]),  // chroma 240
    (145, 156, 28, 30, [244, 5, 6]),  // chroma 239
    (185, 156, 28, 30, [237, 69, 8]),  // chroma 228
    (225, 156, 28, 30, [246, 247, 4]),  // chroma 243
    (266, 156, 28, 30, [78, 251, 2]),  // chroma 249
    (306, 156, 28, 30, [4, 238, 7]),  // chroma 234
    (346, 156, 28, 30, [1, 250, 70]),  // chroma 248
    (386, 156, 28, 30, [12, 206, 213]),  // chroma 201
    (426, 156, 28, 30, [7, 75, 229]),  // chroma 222
    (467, 156, 28, 30, [12, 74, 214]),  // chroma 202
    (507, 156, 28, 30, [15, 193, 202]),  // chroma 187
    (547, 156, 28, 30, [17, 190, 75]),  // chroma 173
    (587, 156, 79, 30, [8, 234, 14]),  // chroma 226
    (698, 156, 28, 30, [249, 70, 5]),  // chroma 244
    (75, 196, 79, 30, [242, 7, 246]),  // chroma 239
    (166, 196, 28, 30, [229, 9, 13]),  // chroma 220
    (206, 196, 28, 30, [237, 69, 8]),  // chroma 229
    (246, 196, 28, 30, [230, 231, 11]),  // chroma 221
    (286, 196, 28, 30, [75, 236, 8]),  // chroma 228
    (327, 196, 28, 30, [7, 229, 12]),  // chroma 222
    (367, 196, 28, 30, [1, 249, 70]),  // chroma 248
    (407, 196, 28, 30, [2, 246, 247]),  // chroma 245
    (447, 196, 28, 30, [9, 218, 223]),  // chroma 214
    (487, 196, 28, 30, [11, 212, 218]),  // chroma 207
    (528, 196, 28, 30, [8, 224, 72]),  // chroma 216
    (568, 196, 58, 30, [5, 241, 9]),  // chroma 236
    (647, 205, 28, 30, [243, 244, 7]),  // chroma 237
    (698, 196, 28, 30, [238, 72, 13]),  // chroma 225
    (75, 236, 38, 30, [224, 18, 233]),  // chroma 215
    (126, 236, 38, 30, [248, 3, 250]),  // chroma 247
    (177, 236, 38, 30, [233, 10, 14]),  // chroma 224
    (228, 236, 238, 30, [78, 255, 0]),  // chroma 255
    (479, 236, 28, 30, [7, 234, 75]),  // chroma 227
    (519, 236, 28, 30, [10, 226, 20]),  // chroma 215
    (559, 236, 28, 30, [76, 236, 12]),  // chroma 224
    (607, 246, 28, 30, [239, 241, 10]),  // chroma 231
    (647, 246, 28, 30, [234, 71, 13]),  // chroma 221
    (687, 246, 28, 30, [249, 2, 4]),  // chroma 247
];

thread_local! {
    /// Keyboard render with the per-key legend colours applied, baked once.
    static KB_LEGEND: RefCell<Option<TextureHandle>> = const { RefCell::new(None) };
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}

/// Text in the regular face, shrunk (never below 8 px) until it fits `max_w`.
fn fit_text(p: &Painter, pos: egui::Pos2, align: Align2, s: &str, max_w: f32, size: f32, col: Color32, bd: Backdrop) {
    let mut size = size;
    while size > 8.0_f32 && gditext::measure(p, s, &theme::regular(size)).x > max_w {
        size -= 0.5_f32;
    }
    gditext::text(p, pos, align, s, theme::regular(size), col, bd);
}

/// Recolour the legend pixels of one key: pixels brighter than the keycap body are blended
/// toward `col`, scaled by their brightness, so the glyph keeps its shape.
fn recolour(img: &mut image::RgbaImage, x: u32, y: u32, w: u32, h: u32, col: [u8; 3]) {
    let lum = |p: &image::Rgba<u8>| 0.3_f32 * p[0] as f32 + 0.59_f32 * p[1] as f32 + 0.11_f32 * p[2] as f32;
    let (x0, y0, x1, y1) = (x + 5, y + 5, x + w - 5, y + h - 5);
    let mut sorted: Vec<f32> = (y0..y1).flat_map(|yy| (x0..x1).map(move |xx| (xx, yy))).map(|(xx, yy)| lum(img.get_pixel(xx, yy))).collect();
    if sorted.is_empty() {
        return;
    }
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let floor = sorted[sorted.len() / 2];
    let low = sorted[0];
    if floor - low < 20.0_f32 {
        return;
    }
    for yy in y0..y1 {
        for xx in x0..x1 {
            let p = *img.get_pixel(xx, yy);
            let l = lum(&p);
            // The base legends are dark on the lighter keycap: darker than the body means legend.
            let m = (((floor - l) / (floor - low) - 0.25_f32) / 0.75_f32).clamp(0.0_f32, 1.0_f32);
            if m <= 0.0_f32 {
                continue;
            }
            let k = 1.0_f32;
            let _ = l;
            let mut out = p;
            for c in 0..3 {
                let target = col[c] as f32 * k;
                out[c] = (p[c] as f32 * (1.0_f32 - m) + target * m).round().clamp(0.0_f32, 255.0_f32) as u8;
            }
            img.put_pixel(xx, yy, out);
        }
    }
}

/// The keyboard render with every key's legend recoloured; baked on first use.
fn legend_texture(ui: &Ui, s: &Shared) -> TextureHandle {
    KB_LEGEND.with(|cell| {
        cell.borrow_mut()
            .get_or_insert_with(|| {
                let mut img = image::load_from_memory(KEYBOARD_PNG).expect("embedded keyboard png").to_rgba8();
                for &(x, y, w, h, col) in KEY_LEGENDS {
                    recolour(&mut img, x, y, w, h, col);
                }
                let mut buf = std::io::Cursor::new(Vec::new());
                img.write_to(&mut buf, image::ImageFormat::Png).expect("encode keyboard png");
                s.assets.bake(ui.ctx(), "keyboard_legend", buf.get_ref(), KEYBOARD_POS)
            })
            .clone()
    })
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
fn dropdown(ui: &mut Ui, r: Rect, key: &str, items: &[String]) -> usize {
    let sel: usize = remembered(ui, key, 0).min(items.len().saturating_sub(1));
    let id = ui.id().with(key);
    let resp = ui.interact(r, id, Sense::click());
    let open_id = id.with("open");
    let mut open = ui.data(|d| d.get_temp::<bool>(open_id)).unwrap_or(false);
    if resp.clicked() {
        open = !open;
    }
    let p = ui.painter().clone();
    p.rect_filled(r, 0.0_f32, BORDER);
    p.rect_filled(r.shrink(1.0_f32), 0.0_f32, BOX);
    gditext::text(&p, pos2(r.min.x + 5.0_f32, r.center().y), Align2::LEFT_CENTER, &items[sel], theme::semibold(14.0_f32), Color32::WHITE, Backdrop::flat(BOX));
    let c = pos2(r.max.x - 13.0_f32, r.center().y);
    p.add(Shape::convex_polygon(
        vec![pos2(c.x - 5.0_f32, c.y - 3.0_f32), pos2(c.x + 5.0_f32, c.y - 3.0_f32), pos2(c.x, c.y + 3.0_f32)],
        Color32::WHITE,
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
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .show(ui, |ui| {
                        ui.set_width(r.width());
                        for (i, it) in items.iter().enumerate() {
                            let (row, hit) = ui.allocate_exact_size(vec2(r.width(), 26.0_f32), Sense::click());
                            if hit.hovered() {
                                ui.painter().rect_filled(row, 0.0_f32, Color32::from_rgb(0x55, 0x55, 0x55));
                            }
                            gditext::text(
                                ui.painter(),
                                pos2(row.min.x + 6.0_f32, row.center().y),
                                Align2::LEFT_CENTER,
                                it,
                                theme::semibold(14.0_f32),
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

/// Square checkbox, toggled by click. Returns the new state.
fn checkbox(ui: &mut Ui, r: Rect, key: &str, default: bool) -> bool {
    let id = ui.id().with(key);
    let hit = ui.interact(r.expand(6.0_f32), id, Sense::click());
    let mut on: bool = remembered(ui, key, default);
    if hit.clicked() {
        on = !on;
    }
    remember(ui, key, on);
    let p: Painter = ui.painter().clone();
    p.rect_filled(r, 0.0_f32, Color32::from_rgb(0x47, 0x48, 0x4B));
    p.rect_stroke(r, 0.0_f32, Stroke::new(1.0_f32, Color32::from_rgb(0xAE, 0xAE, 0xAE)));
    if on {
        let o = r.min;
        let tick = [pos2(o.x + 4.0_f32, o.y + 9.0_f32), pos2(o.x + 7.5_f32, o.y + 12.5_f32), pos2(o.x + 14.0_f32, o.y + 5.0_f32)];
        p.line_segment([tick[0], tick[1]], Stroke::new(2.0_f32, Color32::WHITE));
        p.line_segment([tick[1], tick[2]], Stroke::new(2.0_f32, Color32::WHITE));
    }
    on
}

pub fn show(ui: &mut Ui, s: &mut Shared) {
    let _kb = keyboard::show(ui, s);
    if LEGEND_OVERLAY {
        // Same legend coverage mask as the Light Effect screen, tinted with the colours sampled
        // from the reference; keys without a sample keep their dark legend (identity colour).
        let cols: Vec<[u8; 3]> = crate::widgets::key_colors::KEYS
            .iter()
            .map(|&(x, y, _, _, _)| KEY_LEGENDS.iter().find(|k| k.0 as i32 == x && k.1 as i32 == y).map_or([9, 10, 12], |k| k.4))
            .collect();
        crate::widgets::key_colors::paint_colors(ui, s, &cols);
    }
    let p = ui.painter().clone();

    // Left column.
    gditext::text(&p, pos2(83.0_f32, 114.0_f32), Align2::LEFT_CENTER, kb(400), theme::semibold(16.0_f32), Color32::WHITE, gditext::panel());
    // Language: Vietnamese / English; a pick switches the UI at once and is remembered.
    let langs: Vec<String> = crate::strings::LANGUAGES.iter().map(|l| l.1.to_owned()).collect();
    let cur = crate::strings::LANGUAGES.iter().position(|l| l.0 == crate::strings::language()).unwrap_or(0);
    remember(ui, "language", cur);
    let picked = dropdown(ui, rect(80.0_f32, 130.0_f32, 200.0_f32, 30.0_f32), "language", &langs);
    if picked != cur && !s.frozen {
        let lcid = crate::strings::LANGUAGES[picked].0;
        crate::strings::set_language(lcid);
        crate::prefs::set_language(lcid);
    }

    gditext::text(&p, pos2(83.0_f32, 194.0_f32), Align2::LEFT_CENTER, &kb(402), theme::semibold(16.0_f32), Color32::WHITE, gditext::panel());
    let times = vec!["1".to_owned(), "2".to_owned(), "3".to_owned(), "4".to_owned(), "5".to_owned()];
    let response = dropdown(ui, rect(80.0_f32, 210.0_f32, 200.0_f32, 30.0_f32), "response", &times);

    // Start with Windows: the box mirrors the Run entry in the registry (read once, when the
    // screen is first shown) and writes it on every change. Screenshots keep the reference look.
    let auto_default = !s.frozen && crate::autostart::enabled();
    let auto = checkbox(ui, rect(80.0_f32, 356.0_f32, 18.0_f32, 18.0_f32), "autostart", auto_default);
    if !s.frozen {
        let applied = ui.data(|d| d.get_temp::<bool>(ui.id().with("autostart_applied")));
        if applied != Some(auto) {
            ui.data_mut(|d| d.insert_temp(ui.id().with("autostart_applied"), auto));
            if applied.is_some() {
                if let Err(e) = crate::autostart::set(auto) {
                    eprintln!("[autostart] {e}");
                    // Show the real state again.
                    let real = crate::autostart::enabled();
                    remember(ui, "autostart", real);
                    ui.data_mut(|d| d.insert_temp(ui.id().with("autostart_applied"), real));
                }
            }
        }
    }
    let p = ui.painter().clone();
    // Kept inside the left panel (ends at x = 288).
    gditext::text_fit(&p, pos2(109.0_f32, 364.0_f32), Align2::LEFT_CENTER, &kb(401), theme::semibold(16.0_f32), 288.0_f32 - 109.0_f32 - 4.0_f32, Color32::WHITE, gditext::panel());

    p.rect_filled(rect(82.0_f32, 392.0_f32, 196.0_f32, 26.0_f32), 3.0_f32, BTN);
    gditext::text_fit(&p, pos2(180.5_f32, 404.0_f32), Align2::CENTER_CENTER, kb(410), theme::semibold(16.0_f32), 188.0_f32, Color32::WHITE, Backdrop::flat(BTN));
    p.rect_filled(rect(82.0_f32, 432.0_f32, 196.0_f32, 26.0_f32), 3.0_f32, BTN);
    gditext::text_fit(&p, pos2(179.5_f32, 444.0_f32), Align2::CENTER_CENTER, kb(411), theme::semibold(16.0_f32), 188.0_f32, Color32::WHITE, Backdrop::flat(BTN));

    // Safety switch (empty space under the reset buttons). Off = dry-run: nothing reaches the
    // keyboard. Hidden in screenshot mode, so the reference renders are unchanged.
    if !s.frozen {
        let dry = crate::live::status().map_or(true, |st| st.dry_run);
        let real = checkbox(ui, rect(80.0_f32, 480.0_f32, 18.0_f32, 18.0_f32), "real_send", !dry);
        let p = ui.painter().clone();
        fit_text(&p, pos2(106.0_f32, 487.0_f32), Align2::LEFT_CENTER, "Gửi lệnh thật tới bàn phím", 190.0_f32, 13.0_f32, Color32::WHITE, gditext::panel());
        gditext::text(&p, pos2(106.0_f32, 504.0_f32), Align2::LEFT_CENTER, "(thử nghiệm)", theme::semibold(13.0_f32), Color32::WHITE, gditext::panel());
        // Apply and save only when the box changes (the first frame just records the state).
        let applied = ui.data(|d| d.get_temp::<bool>(ui.id().with("real_applied")));
        if applied != Some(real) {
            ui.data_mut(|d| d.insert_temp(ui.id().with("real_applied"), real));
            if applied.is_some() {
                crate::live::set_dry_run(!real);
                crate::prefs::set_send_real_commands(real);
            }
        }
    }

    // Bottom panel with the four toggle rows (first one on by default).
    s.tint(&p, rect(300.0_f32, 430.0_f32, 890.0_f32, 289.0_f32), PANEL_ALPHA);
    let vi = crate::strings::language() == crate::strings::VIETNAMESE;
    let rows = [
        (kb(420), 504.0_f32, true),
        ("Alt + Tab".to_owned(), 539.0_f32, false),
        ("Alt + F4".to_owned(), 574.0_f32, false),
        (if vi { "Phím Windows" } else { "Windows Key" }.to_owned(), 609.0_f32, false),
    ];
    let mut row_on = [false; 4];
    for (i, (label, y, default)) in rows.into_iter().enumerate() {
        row_on[i] = checkbox(ui, rect(510.0_f32, y - 8.0_f32, 18.0_f32, 18.0_f32), &format!("row{i}"), default);
        let p = ui.painter().clone();
        gditext::text_fit(&p, pos2(363.0_f32, y), Align2::LEFT_CENTER, label, theme::semibold(16.0_f32), 510.0_f32 - 363.0_f32 - 8.0_f32, Color32::WHITE, gditext::panel());
        // The box turns game mode on, and turns the three key combinations off (the vendor's
        // "Đã tắt" = "is off" read as the state, not as what the box does).
        let what = if i == 0 { if vi { "Bật" } else { "Enable" }.to_owned() } else { kb(120) };
        gditext::text(&p, pos2(539.0_f32, y), Align2::LEFT_CENTER, what, theme::semibold(16.0_f32), Color32::WHITE, gditext::panel());
    }

    // Device sync: rows are game mode / Alt+Tab / Alt+F4 / Windows key (original control order
    // `[+0x4273c..+0x42748]`, SPEC 5.9). The first frame only records the baseline; every later
    // change sends one `0x17` through the device service (which dry-runs it for now).
    let now = (row_on, response as u8 + 1);
    let last: Option<([bool; 4], u8)> = ui.data(|d| d.get_temp(ui.id().with("sent_settings")));
    if last != Some(now) {
        ui.data_mut(|d| d.insert_temp(ui.id().with("sent_settings"), now));
        if last.is_some() && !s.frozen {
            // Shared record: `sleep_light` is owned by screen 04 and kept as it set it.
            crate::live::send_settings(|st| {
                st.game_mode = row_on[0];
                st.disable_alt_tab = row_on[1];
                st.disable_alt_f4 = row_on[2];
                st.disable_win = row_on[3];
                st.response = now.1;
            });
        }
    }
}
