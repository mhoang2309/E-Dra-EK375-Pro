//! Music rhythm screen (reference: docs/ref-screens/08_music.png). Profile toolbar and
//! list on the left, keyboard render, and a bottom panel with two dropdowns and two sliders.
use crate::widgets::skin::Backdrop;
use crate::gditext;
use super::Shared;
use crate::assets::{state, Baked};
use crate::strings::kb;
use crate::theme::{self, ACCENT, PANEL_ALPHA};
use crate::widgets::keyboard;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, Sense, Shape, Stroke, Ui};
use std::cell::RefCell;

const BAR: Color32 = Color32::from_rgb(0x3D, 0x3D, 0x3D);
const TRACK: Color32 = Color32::from_rgb(0x59, 0x59, 0x59);
const FILL: Color32 = Color32::from_rgb(0xE3, 0x5A, 0x00);

const ADD_PNG: &[u8] = include_bytes!("../../../E-Dra EK375Pro Driver/skins/theme1/imgbtn_add.png");
const DEL_PNG: &[u8] = include_bytes!("../../../E-Dra EK375Pro Driver/skins/theme1/imgbtn_del.png");
const EDIT_PNG: &[u8] = include_bytes!("../../../E-Dra EK375Pro Driver/skins/theme1/imgbtn_edit.png");

thread_local! {
    /// Profile toolbar icons (add, delete, edit), baked once on first use.
    static ICONS: RefCell<Vec<Baked>> = const { RefCell::new(Vec::new()) };
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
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
    p.rect_filled(r, 0.0_f32, BAR);
    p.rect_stroke(r.shrink(0.5_f32), 0.0_f32, Stroke::new(1.0_f32, Color32::from_rgb(0xCC, 0xCC, 0xCC)));
    gditext::text(&p, pos2(r.min.x + 5.0_f32, r.center().y - 1.0_f32), Align2::LEFT_CENTER, &items[sel], theme::regular(15.0_f32), Color32::WHITE, Backdrop::flat(BAR));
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
                    .stroke(Stroke::new(1.0_f32, Color32::WHITE))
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
                                theme::regular(15.0_f32),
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

/// Horizontal slider with an orange fill up to a white thumb. `frac` is 0..1; the
/// thumb travels between 8 px inside each end of `track`. Returns the new fraction.
fn slider(ui: &mut Ui, track: Rect, key: &str, default: f32) -> f32 {
    let id = ui.id().with(key);
    let hit = ui.interact(track.expand2(vec2(0.0_f32, 10.0_f32)), id, Sense::click_and_drag());
    let mut f: f32 = remembered(ui, key, default);
    if hit.dragged() || hit.clicked() {
        if let Some(pos) = hit.interact_pointer_pos() {
            f = ((pos.x - track.min.x - 8.0_f32) / (track.width() - 16.0_f32)).clamp(0.0_f32, 1.0_f32);
        }
    }
    remember(ui, key, f);
    let cy = track.center().y;
    let tx = track.min.x + 8.0_f32 + f * (track.width() - 16.0_f32);
    let p = ui.painter();
    p.rect_filled(Rect::from_min_max(pos2(track.min.x, cy - 4.0_f32), pos2(track.max.x, cy + 4.0_f32)), 0.0_f32, TRACK);
    p.rect_filled(Rect::from_min_max(pos2(track.min.x, cy - 4.0_f32), pos2(tx, cy + 4.0_f32)), 0.0_f32, FILL);
    p.circle_filled(pos2(tx, cy), 7.0_f32, Color32::WHITE);
    f
}

pub fn show(ui: &mut Ui, s: &mut Shared) {
    let _kb = keyboard::show(ui, s);

    // Profile toolbar icons.
    let spots = [pos2(101.0_f32, 70.0_f32), pos2(151.0_f32, 70.0_f32), pos2(201.0_f32, 70.0_f32)];
    let sources = [ADD_PNG, DEL_PNG, EDIT_PNG];
    ICONS.with(|cell| {
        let mut icons = cell.borrow_mut();
        if icons.is_empty() {
            for (i, (bytes, pos)) in sources.iter().zip(spots).enumerate() {
                let name = format!("music_icon_{i}");
                icons.push(s.assets.bake_sprite(ui.ctx(), &name, bytes, 20, pos));
            }
        }
        for (i, icon) in icons.iter().enumerate() {
            let hit = ui.interact(icon.rect, ui.id().with(("music_icon", i)), Sense::click());
            icon.paint(ui.painter(), if s.hovered(&hit) { state::HOVER } else { state::NORMAL });
            // 100 "Thêm gói cấu hình", 101 "Xóa gói cấu hình", 102 "Đổi tên".
            crate::widgets::tip::show(ui, s, &hit, &kb([100u32, 101, 102][i]));
        }
    });

    // Profile list: the chrome's grey panel starts at the list, so the toolbar strip
    // above it shows the plain background again (a zero-alpha tint is the background).
    let p = ui.painter().clone();
    s.tint(&p, rect(71.0_f32, 60.0_f32, 219.0_f32, 40.0_f32), 0);
    // Profile list: one selected row.
    p.rect_filled(rect(71.0_f32, 100.0_f32, 219.0_f32, 27.0_f32), 0.0_f32, ACCENT);
    p.circle_filled(pos2(95.0_f32, 114.0_f32), 7.0_f32, Color32::WHITE);
    gditext::text(&p, pos2(122.0_f32, 114.0_f32), Align2::LEFT_CENTER, if crate::strings::language() == crate::strings::VIETNAMESE { "Cấu hình mặc định" } else { "Default profile" }, theme::semibold(16.0_f32), Color32::WHITE, Backdrop::flat(ACCENT));

    // Bottom panel.
    s.tint(&p, rect(300.0_f32, 430.0_f32, 890.0_f32, 289.0_f32), PANEL_ALPHA);
    gditext::text(&p, pos2(353.0_f32, 499.0_f32), Align2::LEFT_CENTER, kb(661), theme::semibold(16.0_f32), Color32::WHITE, gditext::panel());
    gditext::text(&p, pos2(753.0_f32, 499.0_f32), Align2::LEFT_CENTER, kb(662), theme::semibold(16.0_f32), Color32::WHITE, gditext::panel());

    let rhythm = vec![kb(688), kb(685), kb(686), kb(687)];
    let fore_sel = dropdown(ui, rect(350.0_f32, 510.0_f32, 360.0_f32, 30.0_f32), "rhythm", &rhythm);
    let background = vec![kb(670), kb(671), kb(672), kb(673)];
    let back_sel = dropdown(ui, rect(750.0_f32, 510.0_f32, 360.0_f32, 30.0_f32), "background", &background);

    // Amplitude (value 30) and backlight brightness (100 %).
    let p = ui.painter().clone();
    gditext::text(&p, pos2(353.0_f32, 579.0_f32), Align2::LEFT_CENTER, kb(667), theme::semibold(16.0_f32), Color32::WHITE, gditext::panel());
    gditext::text(&p, pos2(753.0_f32, 579.0_f32), Align2::LEFT_CENTER, kb(663), theme::semibold(16.0_f32), Color32::WHITE, gditext::panel());

    let amp = slider(ui, rect(352.0_f32, 599.0_f32, 355.0_f32, 8.0_f32), "amplitude", 0.0206_f32);
    let amp_value = (amp * 1455.0_f32).round() as i32;
    let bright = slider(ui, rect(752.0_f32, 599.0_f32, 355.0_f32, 8.0_f32), "brightness", 1.0_f32);
    let p = ui.painter().clone();
    gditext::text(&p, pos2(530.0_f32, 618.5_f32), Align2::CENTER_CENTER, amp_value.to_string(), theme::semibold(16.0_f32), Color32::WHITE, gditext::panel());
    gditext::text(&p, 
        pos2(929.5_f32, 618.5_f32),
        Align2::CENTER_CENTER,
        format!("{}%", (bright * 100.0_f32).round() as i32),
        theme::semibold(16.0_f32),
        Color32::WHITE,
        gditext::panel(),
    );

    // Live rhythm lighting: capture + analysis + 0x20 streaming while this screen is visible
    // (never in screenshot mode). String id -> mode as in `ek375::music::mode_for_string`.
    if !s.frozen {
        let fore_ids = [688u32, 685, 686, 687];
        let settings = ek375::music::Settings {
            fore_mode: ek375::music::mode_for_string(fore_ids[fore_sel.min(3)]),
            back_mode: ek375::music::mode_for_string(670 + back_sel.min(3) as u32),
            back_brightness: (bright * 100.0_f32).round() as i32,
            amplitude: amp_value,
        };
        if let Some(cols) = super::music_audio::update(ui.ctx(), settings) {
            crate::widgets::key_colors::paint_colors(ui, s, &cols);
        }
    }}
