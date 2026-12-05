//! Music rhythm screen (reference: docs/ref-screens/08_music.png). Profile toolbar and
//! list on the left, keyboard render, and a bottom panel with the two mode lists, the user
//! colours of the custom modes, and the amplitude / speed / background brightness sliders.
//!
//! Both lists offer every mode of [`ek375::music`]: the original's four entries come first (in
//! the original's order), then its other image modes and the modes added by this rebuild
//! (custom colour / gradient, colour by loudness, peak hold, bass pulse). The choices are kept
//! in `%APPDATA%\ek375\music.json`.
use crate::widgets::skin::Backdrop;
use crate::gditext;
use super::Shared;
use crate::assets::{state, Baked};
use crate::strings::{kb, language, VIETNAMESE};
use crate::theme::{self, ACCENT, PANEL_ALPHA};
use crate::widgets::{color_panel, keyboard};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Id, Rect, Sense, Shape, Stroke, Ui};
use ek375::music::{self as m, ColorSpec, Paint, Rgb, Settings};
use std::cell::RefCell;
use std::path::PathBuf;

const BAR: Color32 = Color32::from_rgb(0x3D, 0x3D, 0x3D);
const TRACK: Color32 = Color32::from_rgb(0x59, 0x59, 0x59);
const FILL: Color32 = Color32::from_rgb(0xE3, 0x5A, 0x00);
const POPUP: Color32 = Color32::from_rgb(0x2B, 0x2B, 0x2B);
const ROW_HOVER: Color32 = Color32::from_rgb(0x55, 0x55, 0x55);

const ADD_PNG: &[u8] = include_bytes!("../../../E-Dra EK375Pro Driver/skins/theme1/imgbtn_add.png");
const DEL_PNG: &[u8] = include_bytes!("../../../E-Dra EK375Pro Driver/skins/theme1/imgbtn_del.png");
const EDIT_PNG: &[u8] = include_bytes!("../../../E-Dra EK375Pro Driver/skins/theme1/imgbtn_edit.png");

/// Visualisation list: the original's four (spectrum cycle, rainbow, rainbow reverse, colour
/// wheel), then the gradients, colour cycles, solid colours and the added modes.
pub const FORE_MODES: [u32; 25] = [18, 15, 16, 17, 13, 14, 9, 10, 11, 12, 19, 20, 1, 2, 3, 4, 5, 6, 7, 8, 22, 21, 23, 24, 25];
/// Background list: the original's four (none, white, red, orange), the other solid colours,
/// gradients, animated modes and the two custom ones.
pub const BACK_MODES: [u32; 23] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22];

/// Default slider positions: amplitude 30 (the original's), speed = the original's fixed speed.
const AMP_DEFAULT: f32 = 0.0206;
const AMP_SCALE: f32 = 1455.0;
const SPEED_MAX: f32 = 1000.0;

/// Name of `mode` in the current language: the original's strings where it has one.
pub fn mode_name(mode: u32) -> String {
    let vi = language() == VIETNAMESE;
    let own = |v: &str, e: &str| if vi { v.to_owned() } else { e.to_owned() };
    match mode {
        0..=8 => kb(670 + mode),
        9 => kb(679),
        10 => own("Xanh lá/Trắng/Đỏ", "Green/White/Red"),
        11 => own("Xanh dương/Lục lam/Trắng", "Blue/Cyan/White"),
        12 => own("Đỏ/Trắng/Xanh dương", "Red/White/Blue"),
        13 => own("Cầu vồng dọc", "Vertical Rainbow"),
        14 => own("Cầu vồng dọc đảo ngược", "Vertical Rainbow Reverse"),
        15..=18 => kb(670 + mode),
        19 => own("Đổi màu liên tục", "Color Cycle"),
        20 => own("Đổi màu dịu", "Soft Color Cycle"),
        m::MODE_CUSTOM_COLOR => own("Màu tùy chọn", "Custom Color"),
        m::MODE_CUSTOM_GRADIENT => own("Dải màu tùy chọn", "Custom Gradient"),
        m::MODE_LOUDNESS => own("Màu theo độ to", "Color by Loudness"),
        m::MODE_PEAK_HOLD => own("Giữ đỉnh sóng", "Peak Hold"),
        m::MODE_BASS_PULSE => own("Nháy theo tiếng bass", "Bass Pulse"),
        _ => String::new(),
    }
}

// ---------------------------------------------------------------------------------------------
// Saved choices
// ---------------------------------------------------------------------------------------------

/// Everything the screen lets the user choose (slider positions as 0..1 fractions).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Choices {
    pub fore: u32,
    pub back: u32,
    pub amplitude: f32,
    pub brightness: f32,
    pub speed: f32,
    pub fore_colors: [ColorSpec; 3],
    pub back_color: ColorSpec,
}

impl Default for Choices {
    fn default() -> Self {
        let d = Settings::default();
        Self {
            fore: d.fore_mode,
            back: d.back_mode,
            amplitude: AMP_DEFAULT,
            brightness: 1.0,
            speed: d.speed / SPEED_MAX,
            fore_colors: d.fore_colors,
            back_color: d.back_color,
        }
    }
}

impl Choices {
    pub fn amplitude_value(&self) -> i32 {
        (self.amplitude * AMP_SCALE).round() as i32
    }

    pub fn settings(&self) -> Settings {
        Settings {
            fore_mode: self.fore,
            back_mode: self.back,
            back_brightness: (self.brightness * 100.0).round() as i32,
            amplitude: self.amplitude_value(),
            speed: self.speed * SPEED_MAX,
            fore_colors: self.fore_colors,
            back_color: self.back_color,
        }
    }

    fn hex(c: Rgb) -> String {
        format!("{:02x}{:02x}{:02x}", c[0], c[1], c[2])
    }

    fn unhex(s: &str) -> Option<Rgb> {
        let v = u32::from_str_radix(s.get(..6)?, 16).ok()?;
        Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
    }

    /// `s` + hex for one colour, `r` random, `w` rainbow (the hex is the kept solid colour).
    fn spec_text(c: ColorSpec) -> String {
        let k = match c.paint {
            Paint::Solid => 's',
            Paint::Random => 'r',
            Paint::Rainbow => 'w',
        };
        format!("{k}{}", Self::hex(c.rgb))
    }

    /// Also reads a bare hex colour (files written before the colour kinds existed).
    fn spec_parse(s: &str) -> Option<ColorSpec> {
        let (paint, hex) = match s.as_bytes().first()? {
            b's' => (Paint::Solid, &s[1..]),
            b'r' => (Paint::Random, &s[1..]),
            b'w' => (Paint::Rainbow, &s[1..]),
            _ => (Paint::Solid, s),
        };
        Some(ColorSpec { paint, rgb: Self::unhex(hex)? })
    }

    pub fn serialize(&self) -> String {
        let f = self.fore_colors.map(Self::spec_text).join(",");
        format!(
            "{{\n  \"fore\": {},\n  \"back\": {},\n  \"amplitude\": {:.4},\n  \"brightness\": {:.4},\n  \"speed\": {:.4},\n  \"fore_colors\": \"{f}\",\n  \"back_color\": \"{}\"\n}}\n",
            self.fore, self.back, self.amplitude, self.brightness, self.speed, Self::spec_text(self.back_color)
        )
    }

    /// Reads what it can; anything missing or out of range keeps its default.
    pub fn parse(text: &str) -> Self {
        let mut c = Self::default();
        let raw = |k: &str| -> Option<String> {
            let rest = text.split(&format!("\"{k}\"")).nth(1)?;
            let v = rest.split_once(':')?.1.trim_start();
            Some(v.trim_start_matches('"').chars().take_while(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | ',')).collect())
        };
        let frac = |k: &str| raw(k).and_then(|v| v.trim_end_matches(',').parse::<f32>().ok()).filter(|v| (0.0..=1.0).contains(v));
        if let Some(v) = raw("fore").and_then(|v| v.trim_end_matches(',').parse().ok()).filter(|v| FORE_MODES.contains(v)) {
            c.fore = v;
        }
        if let Some(v) = raw("back").and_then(|v| v.trim_end_matches(',').parse().ok()).filter(|v| BACK_MODES.contains(v)) {
            c.back = v;
        }
        c.amplitude = frac("amplitude").unwrap_or(c.amplitude);
        c.brightness = frac("brightness").unwrap_or(c.brightness);
        c.speed = frac("speed").unwrap_or(c.speed);
        if let Some(v) = raw("fore_colors") {
            let cols: Vec<ColorSpec> = v.split(',').filter_map(Self::spec_parse).collect();
            if let [a, b, d] = cols[..] {
                c.fore_colors = [a, b, d];
            }
        }
        if let Some(v) = raw("back_color").and_then(|v| Self::spec_parse(&v)) {
            c.back_color = v;
        }
        c
    }
}

fn prefs_path() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("ek375").join("music.json"))
}

fn load() -> Choices {
    prefs_path().and_then(|p| std::fs::read_to_string(p).ok()).map_or_else(Choices::default, |t| Choices::parse(&t))
}

fn save(c: &Choices) {
    let Some(p) = prefs_path() else { return };
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = std::fs::write(&p, c.serialize()) {
        eprintln!("[music] save {}: {e}", p.display());
    }
}

/// Screen state kept between frames.
#[derive(Clone)]
struct State {
    c: Choices,
    /// Choices last written to disk.
    saved: Choices,
    /// Open list (0 visualisation, 1 background) and whether it was opened this frame.
    open: Option<(usize, bool)>,
    /// Colour being edited: 0..=2 visualisation colours, 3 background colour.
    picking: Option<usize>,
    /// Wheel marker of each colour slot (window coordinates); placed on the colour when unset.
    markers: [Option<(f32, f32)>; 4],
}

/// `--screenshot music-colors`: open the colour editor on a demo gradient.
pub static COLOR_DEMO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

thread_local! {
    /// Profile toolbar icons (add, delete, edit), baked once on first use.
    static ICONS: RefCell<Vec<Baked>> = const { RefCell::new(Vec::new()) };
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}

fn c32(c: Rgb) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

// ---------------------------------------------------------------------------------------------
// Widgets
// ---------------------------------------------------------------------------------------------

/// Closed list box showing `modes[*sel]`; a click opens the list above it (it has more entries
/// than fit below). Returns true when the selection changed.
fn dropdown(ui: &mut Ui, s: &Shared, r: Rect, which: usize, st: &mut State, modes: &[u32]) -> bool {
    let id = Id::new("music_list").with(which);
    let resp = ui.interact(r, id, Sense::click());
    if resp.clicked() {
        st.open = if st.open.map(|o| o.0) == Some(which) { None } else { Some((which, true)) };
    }
    let cur = if which == 0 { &mut st.c.fore } else { &mut st.c.back };
    let p = ui.painter().clone();
    p.rect_filled(r, 0.0, BAR);
    p.rect_stroke(r.shrink(0.5), 0.0, Stroke::new(1.0_f32, Color32::from_rgb(0xCC, 0xCC, 0xCC)));
    gditext::text_fit(&p, pos2(r.min.x + 5.0, r.center().y - 1.0), Align2::LEFT_CENTER, mode_name(*cur), theme::regular(15.0), r.width() - 30.0, Color32::WHITE, Backdrop::flat(BAR));
    let c = pos2(r.max.x - 13.0, r.center().y);
    p.add(Shape::convex_polygon(vec![pos2(c.x - 5.0, c.y - 3.0), pos2(c.x + 5.0, c.y - 3.0), pos2(c.x, c.y + 3.0)], Color32::WHITE, Stroke::NONE));

    let Some((open, first)) = st.open.filter(|o| o.0 == which) else { return false };
    let mut picked = None;
    let area = egui::Area::new(id.with("popup"))
        .fixed_pos(r.left_top())
        .pivot(Align2::LEFT_BOTTOM)
        .order(egui::Order::Foreground)
        .show(ui.ctx(), |ui| {
            egui::Frame::none().fill(POPUP).stroke(Stroke::new(1.0_f32, Color32::WHITE)).show(ui, |ui| {
                ui.set_width(r.width());
                egui::ScrollArea::vertical().max_height(400.0).show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    for &mode in modes {
                        let (row, hit) = ui.allocate_exact_size(vec2(r.width() - 2.0, 26.0), Sense::click());
                        let sel = mode == *cur;
                        let fill = if sel { ACCENT } else if s.hovered(&hit) { ROW_HOVER } else { POPUP };
                        ui.painter().rect_filled(row, 0.0, fill);
                        gditext::text_fit(ui.painter(), pos2(row.min.x + 7.0, row.center().y), Align2::LEFT_CENTER, mode_name(mode), theme::regular(15.0), row.width() - 14.0, Color32::WHITE, Backdrop::flat(fill));
                        if sel && first {
                            hit.scroll_to_me(Some(egui::Align::Center));
                        }
                        if hit.clicked() {
                            picked = Some(mode);
                        }
                    }
                });
            });
        });
    st.open = Some((open, false));
    let changed = picked.is_some_and(|v| v != *cur);
    if let Some(v) = picked {
        *cur = v;
        st.open = None;
    } else if !first && ui.input(|i| i.pointer.primary_clicked()) && !area.response.hovered() && !resp.hovered() {
        st.open = None;
    }
    changed
}

/// Horizontal slider with an orange fill up to a white thumb; `f` is 0..1, the thumb travels
/// between 8 px inside each end of `track`.
fn slider(ui: &mut Ui, track: Rect, key: &str, f: &mut f32) {
    let hit = ui.interact(track.expand2(vec2(0.0, 10.0)), Id::new("music_slider").with(key), Sense::click_and_drag());
    if hit.dragged() || hit.clicked() {
        if let Some(pos) = hit.interact_pointer_pos() {
            *f = ((pos.x - track.min.x - 8.0) / (track.width() - 16.0)).clamp(0.0, 1.0);
        }
    }
    let cy = track.center().y;
    let tx = track.min.x + 8.0 + *f * (track.width() - 16.0);
    let p = ui.painter();
    p.rect_filled(Rect::from_min_max(pos2(track.min.x, cy - 4.0), pos2(track.max.x, cy + 4.0)), 0.0, TRACK);
    p.rect_filled(Rect::from_min_max(pos2(track.min.x, cy - 4.0), pos2(tx, cy + 4.0)), 0.0, FILL);
    p.circle_filled(pos2(tx, cy), 7.0, Color32::WHITE);
}

/// Draws how `spec` looks into `r`: its colour, colourful stripes (random) or a rainbow.
fn paint_chip(p: &egui::Painter, r: Rect, spec: &ColorSpec) {
    match spec.paint {
        Paint::Solid => {
            p.rect_filled(r, 0.0, c32(spec.rgb));
        }
        Paint::Random | Paint::Rainbow => {
            // Random: a fixed jumble of vivid hues; rainbow: hues in order.
            const JUMBLE: [i32; 8] = [200, 40, 300, 120, 0, 260, 80, 170];
            let n = if spec.paint == Paint::Random { JUMBLE.len() } else { 12 };
            let w = r.width() / n as f32;
            for i in 0..n {
                let hue = if spec.paint == Paint::Random { JUMBLE[i] } else { i as i32 * 360 / n as i32 };
                let s = Rect::from_min_size(pos2(r.min.x + w * i as f32, r.min.y), vec2(w + 0.5, r.height()));
                p.rect_filled(s, 0.0, c32(m::hsv(hue, 255)));
            }
        }
    }
}

/// Visualisation colours are slots 0..=2 (low, mid, high), the background colour is slot 3.
fn slot_spec(c: &mut Choices, slot: usize) -> &mut ColorSpec {
    if slot == 3 { &mut c.back_color } else { &mut c.fore_colors[slot] }
}

/// Whether colour `slot` is used by the chosen modes (the editor closes otherwise).
fn slot_in_use(c: &Choices, slot: usize) -> bool {
    match slot {
        3 => matches!(c.back, m::MODE_CUSTOM_COLOR | m::MODE_CUSTOM_GRADIENT),
        2 => matches!(c.fore, m::MODE_CUSTOM_COLOR | m::MODE_CUSTOM_GRADIENT),
        _ => c.fore == m::MODE_CUSTOM_GRADIENT,
    }
}

/// The colour slot to edit first when `mode` is picked in list `which` (0 visualisation).
fn first_slot(which: usize, mode: u32) -> Option<usize> {
    match (which, mode) {
        (0, m::MODE_CUSTOM_GRADIENT) => Some(0),
        (0, m::MODE_CUSTOM_COLOR) => Some(2),
        (1, m::MODE_CUSTOM_COLOR | m::MODE_CUSTOM_GRADIENT) => Some(3),
        _ => None,
    }
}

/// Colour boxes of the custom modes, right-aligned to `right` on the label row at `y`; a click
/// opens the colour editor on that colour.
fn swatches(ui: &mut Ui, s: &Shared, st: &mut State, right: f32, y: f32, slots: &[usize]) {
    let vi = language() == VIETNAMESE;
    let tip = if vi { "Bấm để chọn màu" } else { "Click to choose the colour" };
    for (k, &slot) in slots.iter().enumerate() {
        let r = rect(right - 26.0 * (slots.len() - k) as f32, y - 9.0, 22.0, 18.0);
        let resp = ui.interact(r, Id::new("music_swatch").with(slot), Sense::click());
        let spec = *slot_spec(&mut st.c, slot);
        let p = ui.painter();
        paint_chip(p, r, &spec);
        p.rect_stroke(r, 2.0, Stroke::new(1.5_f32, if s.hovered(&resp) { ACCENT } else { Color32::WHITE }));
        crate::widgets::tip::show(ui, s, &resp, tip);
        if resp.clicked() {
            st.picking = Some(slot);
            st.open = None;
        }
    }
}

/// A flat button / option row: orange when `on`, lighter grey on hover. Returns the response.
fn option_row(ui: &mut Ui, s: &Shared, r: Rect, key: (&str, usize), on: bool) -> (egui::Response, Color32) {
    let resp = ui.interact(r, Id::new("music_opt").with(key), Sense::click());
    let fill = if on { ACCENT } else if s.hovered(&resp) { ROW_HOVER } else { BAR };
    ui.painter().rect_filled(r, 3.0, fill);
    (resp, fill)
}

/// Colour editor shown in the bottom panel instead of the lists and sliders: the colour block of
/// the custom lighting screens (wheel, R/G/B, presets) on the left, and on the right the colour
/// being edited, its kind (one colour, random colours, rainbow) and "Done".
fn color_editor(ui: &mut Ui, s: &Shared, st: &mut State) {
    let Some(slot) = st.picking else { return };
    let vi = language() == VIETNAMESE;

    // Wheel / fields / presets: any pick makes it a single colour again.
    let spec = *slot_spec(&mut st.c, slot);
    // The colour block's wheel is at (310, 440) on these screens.
    let (mx, my) = st.markers[slot].unwrap_or_else(|| {
        let p = crate::widgets::color_wheel::marker_for(pos2(310.0, 440.0), spec.rgb);
        (p.x, p.y)
    });
    let mut cp = color_panel::ColorPanel::new(spec.rgb, pos2(mx, my), true);
    color_panel::show(ui, s, &mut cp, 0.0);
    st.markers[slot] = Some((cp.wheel.marker.x, cp.wheel.marker.y));
    if cp.picked || cp.wheel.rgb != spec.rgb {
        *slot_spec(&mut st.c, slot) = ColorSpec::solid(cp.wheel.rgb);
    }

    let p = ui.painter().clone();
    let x = 910.0;
    let title = match (slot, vi) {
        (3, true) => "Màu nền",
        (3, false) => "Background colour",
        (_, true) => "Màu theo nhạc",
        (_, false) => "Visualisation colour",
    };
    gditext::text_fit(&p, pos2(x, 455.0), Align2::LEFT_CENTER, title, theme::semibold(16.0), 260.0, Color32::WHITE, gditext::panel());

    // Gradient: which of the three colours (bottom / middle / top) is being edited.
    if slot < 3 && st.c.fore == m::MODE_CUSTOM_GRADIENT {
        let names = if vi { ["Thấp", "Giữa", "Cao"] } else { ["Low", "Mid", "High"] };
        for (i, name) in names.iter().enumerate() {
            let r = rect(x + 87.0 * i as f32, 472.0, 82.0, 30.0);
            let (resp, fill) = option_row(ui, s, r, ("slot", i), slot == i);
            paint_chip(&p, rect(r.min.x + 6.0, r.max.y - 8.0, r.width() - 12.0, 4.0), &st.c.fore_colors[i]);
            gditext::text_fit(&p, pos2(r.center().x, r.min.y + 11.0), Align2::CENTER_CENTER, *name, theme::semibold(14.0), r.width() - 8.0, Color32::WHITE, Backdrop::flat(fill));
            if resp.clicked() {
                st.picking = Some(i);
            }
        }
    }

    // Kind: one colour (the wheel's), random colours per key column, or a rainbow.
    let kinds = [
        (Paint::Solid, if vi { "Một màu" } else { "Single colour" }),
        (Paint::Random, if vi { "Đa sắc ngẫu nhiên" } else { "Random colours" }),
        (Paint::Rainbow, if vi { "Cầu vồng" } else { "Rainbow" }),
    ];
    let cur = *slot_spec(&mut st.c, st.picking.unwrap_or(slot));
    for (i, (paint, name)) in kinds.iter().enumerate() {
        let r = rect(x, 515.0 + 36.0 * i as f32, 260.0, 30.0);
        let (resp, fill) = option_row(ui, s, r, ("kind", i), cur.paint == *paint);
        let chip = rect(r.min.x + 8.0, r.center().y - 8.0, 34.0, 16.0);
        paint_chip(&p, chip, &ColorSpec { paint: *paint, rgb: cur.rgb });
        p.rect_stroke(chip, 0.0, Stroke::new(1.0_f32, Color32::WHITE));
        gditext::text_fit(&p, pos2(chip.max.x + 10.0, r.center().y - 1.0), Align2::LEFT_CENTER, *name, theme::semibold(15.0), r.max.x - chip.max.x - 16.0, Color32::WHITE, Backdrop::flat(fill));
        if resp.clicked() {
            slot_spec(&mut st.c, st.picking.unwrap_or(slot)).paint = *paint;
        }
    }

    // Done: back to the lists and sliders (the choices are already applied and saved).
    let r = rect(1072.0, 661.0, 98.0, 28.0);
    let resp = ui.interact(r, Id::new("music_done"), Sense::click());
    let fill = if s.hovered(&resp) { Color32::from_gray(0xEE) } else { Color32::from_gray(0xDB) };
    p.rect_filled(r, 3.0, Color32::from_gray(0x54));
    p.rect_filled(r.shrink(1.0), 2.0, fill);
    gditext::text_fit(&p, r.center() - vec2(0.0, 1.0), Align2::CENTER_CENTER, if vi { "Xong" } else { "Done" }, theme::semibold(16.0), r.width() - 8.0, Color32::from_gray(0x30), Backdrop::flat(fill));
    if resp.clicked() {
        st.picking = None;
    }
}

/// The lists and sliders of the bottom panel: visualisation on the left, background on the right.
fn controls(ui: &mut Ui, s: &Shared, st: &mut State) {
    let p = ui.painter().clone();
    let label = |p: &egui::Painter, x: f32, y: f32, t: &str| {
        gditext::text_fit(p, pos2(x, y), Align2::LEFT_CENTER, t, theme::semibold(16.0), 270.0, Color32::WHITE, gditext::panel());
    };
    label(&p, 353.0, 499.0, &kb(661));
    label(&p, 753.0, 499.0, &kb(662));
    // Colour boxes of the custom modes, on the label row at the right end of each list.
    match st.c.fore {
        m::MODE_CUSTOM_GRADIENT => swatches(ui, s, st, 710.0, 499.0, &[0, 1, 2]),
        m::MODE_CUSTOM_COLOR => swatches(ui, s, st, 710.0, 499.0, &[2]),
        _ => {}
    }
    if matches!(st.c.back, m::MODE_CUSTOM_COLOR | m::MODE_CUSTOM_GRADIENT) {
        swatches(ui, s, st, 1110.0, 499.0, &[3]);
    }

    // Picking a custom mode opens its colour editor at once.
    for (which, r, modes) in [(0, rect(350.0, 510.0, 360.0, 30.0), &FORE_MODES[..]), (1, rect(750.0, 510.0, 360.0, 30.0), &BACK_MODES[..])] {
        if dropdown(ui, s, r, which, st, modes) {
            let mode = if which == 0 { st.c.fore } else { st.c.back };
            if let Some(slot) = first_slot(which, mode) {
                st.picking = Some(slot);
            }
        }
    }

    // Amplitude (value 30) and background brightness (100 %) as in the original; speed added
    // under the amplitude (50 % = the original's fixed speed).
    let p = ui.painter().clone();
    label(&p, 353.0, 579.0, &kb(667));
    label(&p, 753.0, 579.0, &kb(663));
    label(&p, 353.0, 650.0, &kb(666));
    slider(ui, rect(352.0, 599.0, 355.0, 8.0), "amplitude", &mut st.c.amplitude);
    slider(ui, rect(752.0, 599.0, 355.0, 8.0), "brightness", &mut st.c.brightness);
    slider(ui, rect(352.0, 670.0, 355.0, 8.0), "speed", &mut st.c.speed);
    let value = |x: f32, y: f32, t: String| gditext::text(&p, pos2(x, y), Align2::CENTER_CENTER, t, theme::semibold(16.0), Color32::WHITE, gditext::panel());
    value(530.0, 618.5, st.c.amplitude_value().to_string());
    value(929.5, 618.5, format!("{}%", (st.c.brightness * 100.0).round() as i32));
    value(530.0, 689.5, format!("{}%", (st.c.speed * 100.0).round() as i32));
}
// ---------------------------------------------------------------------------------------------
// Screen
// ---------------------------------------------------------------------------------------------

pub fn show(ui: &mut Ui, s: &mut Shared) {
    let id = Id::new("screen_music");
    let mut st: State = ui.ctx().data_mut(|d| d.get_temp::<State>(id)).unwrap_or_else(|| {
        // Screenshots always show the original's defaults (or the colour editor demo).
        let c = if s.frozen { Choices::default() } else { load() };
        let mut st = State { c, saved: c, open: None, picking: None, markers: [None; 4] };
        if s.frozen && COLOR_DEMO.load(std::sync::atomic::Ordering::Relaxed) {
            st.c.fore = m::MODE_CUSTOM_GRADIENT;
            st.c.fore_colors = [ColorSpec::solid([0, 0, 255]), ColorSpec { paint: Paint::Random, rgb: [0, 255, 255] }, ColorSpec { paint: Paint::Rainbow, rgb: [255, 255, 255] }];
            st.picking = Some(1);
        }
        st
    });
    let _kb = keyboard::show(ui, s);

    // Profile toolbar: the chrome's grey panel starts at the list, so the strip above it shows
    // the plain background again (a zero-alpha tint is the background), with the icons on top.
    s.tint(&ui.painter().clone(), rect(71.0, 60.0, 219.0, 40.0), 0);
    let spots = [pos2(101.0, 70.0), pos2(151.0, 70.0), pos2(201.0, 70.0)];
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

    let p = ui.painter().clone();
    p.rect_filled(rect(71.0, 100.0, 219.0, 27.0), 0.0, ACCENT);
    p.circle_filled(pos2(95.0, 114.0), 7.0, Color32::WHITE);
    gditext::text(&p, pos2(122.0, 114.0), Align2::LEFT_CENTER, if language() == VIETNAMESE { "Cấu hình mặc định" } else { "Default profile" }, theme::semibold(16.0), Color32::WHITE, Backdrop::flat(ACCENT));

    // Bottom panel: the lists and sliders, or the colour editor of a custom colour.
    s.tint(&p, rect(300.0, 430.0, 890.0, 289.0), PANEL_ALPHA);
    if st.picking.is_some_and(|k| !slot_in_use(&st.c, k)) {
        st.picking = None;
    }
    if st.picking.is_some() {
        color_editor(ui, s, &mut st);
    } else {
        controls(ui, s, &mut st);
    }

    // Keep the choices: written once a change is finished (not on every frame of a drag).
    if !s.frozen && st.c != st.saved && !ui.input(|i| i.pointer.any_down()) {
        save(&st.c);
        st.saved = st.c;
    }

    // Live rhythm lighting: capture + analysis + 0x20 streaming while this screen is visible
    // (never in screenshot mode).
    if !s.frozen {
        if let Some(cols) = super::music_audio::update(ui.ctx(), st.c.settings()) {
            crate::widgets::key_colors::paint_colors(ui, s, &cols);
        }
    }
    ui.ctx().data_mut(|d| d.insert_temp(id, st));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_hold_every_mode_once_with_a_name() {
        for list in [&FORE_MODES[..], &BACK_MODES[..]] {
            let mut seen = std::collections::HashSet::new();
            for &mode in list {
                assert!(mode < m::MODE_COUNT && seen.insert(mode), "mode {mode}");
                assert!(!mode_name(mode).is_empty(), "mode {mode} has no name");
            }
        }
        // Visualisation: every mode except "none"; background: every mode with a fixed image.
        assert_eq!(FORE_MODES.len() as u32, m::MODE_COUNT - 1);
        assert!(!FORE_MODES.contains(&0));
        assert!(BACK_MODES.iter().all(|&b| b <= m::MODE_CUSTOM_GRADIENT));
        // The original's entries first, in its order.
        assert_eq!(FORE_MODES[..4], [18, 15, 16, 17]);
        assert_eq!(BACK_MODES[..4], [0, 1, 2, 3]);
    }

    fn frame(ctx: &egui::Context, s: &mut Shared, events: Vec<egui::Event>) {
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1200.0, 720.0))), events, ..Default::default() };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| show(ui, s));
        });
    }

    fn click(ctx: &egui::Context, s: &mut Shared, at: egui::Pos2) {
        let b = |down| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: down, modifiers: Default::default() };
        frame(ctx, s, vec![egui::Event::PointerMoved(at)]);
        frame(ctx, s, vec![b(true)]);
        frame(ctx, s, vec![b(false)]);
        frame(ctx, s, vec![]);
    }

    fn state(ctx: &egui::Context) -> State {
        ctx.data_mut(|d| d.get_temp::<State>(Id::new("screen_music"))).unwrap()
    }

    #[test]
    fn list_opens_above_the_box_and_picks_a_mode() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        // Frozen: starts from the defaults and never writes the user's music.json.
        let mut s = Shared::new(&ctx, true);
        frame(&ctx, &mut s, vec![]);
        click(&ctx, &mut s, pos2(500.0, 525.0));
        assert_eq!(state(&ctx).open.map(|o| o.0), Some(0), "visualisation list open");
        // 26 px rows in a 400 px list ending at the box top (y 510): row 2 = "Cầu vồng" (15).
        click(&ctx, &mut s, pos2(500.0, 510.0 - 400.0 + 26.0 + 13.0));
        let st = state(&ctx);
        assert_eq!((st.open, st.c.fore), (None, 15));
        // The background list works the same way, independently.
        click(&ctx, &mut s, pos2(900.0, 525.0));
        assert_eq!(state(&ctx).open.map(|o| o.0), Some(1));
        click(&ctx, &mut s, pos2(900.0, 510.0 - 400.0 + 3.0 * 26.0 + 13.0));
        assert_eq!(state(&ctx).c.back, 3, "Cam");
    }

    #[test]
    fn custom_colour_boxes_open_the_picker() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let mut s = Shared::new(&ctx, true);
        frame(&ctx, &mut s, vec![]);
        let mut st = state(&ctx);
        st.c.fore = m::MODE_CUSTOM_GRADIENT;
        ctx.data_mut(|d| d.insert_temp(Id::new("screen_music"), st));
        frame(&ctx, &mut s, vec![]);
        // Three boxes right-aligned to x 710 on the label row: the middle one is colour 1.
        click(&ctx, &mut s, pos2(710.0 - 2.0 * 26.0 + 11.0, 499.0));
        assert_eq!(state(&ctx).picking, Some(1));
        // The editor: "Đa sắc ngẫu nhiên" (second kind row) makes colour 1 random...
        click(&ctx, &mut s, pos2(1000.0, 515.0 + 36.0 + 15.0));
        assert_eq!(state(&ctx).c.fore_colors[1].paint, Paint::Random);
        // ..."Cao" switches to colour 2 and "Cầu vồng" makes it a rainbow...
        click(&ctx, &mut s, pos2(910.0 + 2.0 * 87.0 + 41.0, 487.0));
        assert_eq!(state(&ctx).picking, Some(2));
        click(&ctx, &mut s, pos2(1000.0, 515.0 + 2.0 * 36.0 + 15.0));
        let st = state(&ctx);
        assert_eq!((st.c.fore_colors[1].paint, st.c.fore_colors[2].paint), (Paint::Random, Paint::Rainbow));
        // ...a preset swatch (row 1, first = red) makes it one colour again...
        click(&ctx, &mut s, pos2(595.0, 535.0));
        assert_eq!(state(&ctx).c.fore_colors[2], ColorSpec::solid([0xFF, 0, 0]));
        // ...and "Xong" goes back to the lists.
        click(&ctx, &mut s, pos2(1121.0, 675.0));
        assert_eq!(state(&ctx).picking, None);
    }

    #[test]
    fn picking_a_custom_mode_opens_its_colour_editor() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let mut s = Shared::new(&ctx, true);
        frame(&ctx, &mut s, vec![]);
        // Background list: "Màu tùy chọn" is the second-last entry; scroll the list to its end.
        click(&ctx, &mut s, pos2(900.0, 525.0));
        let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, -2000.0), modifiers: Default::default() };
        frame(&ctx, &mut s, vec![egui::Event::PointerMoved(pos2(900.0, 300.0)), wheel]);
        for _ in 0..10 {
            frame(&ctx, &mut s, vec![]);
        }
        click(&ctx, &mut s, pos2(900.0, 510.0 - 2.0 - 26.0 - 13.0));
        let st = state(&ctx);
        assert_eq!((st.c.back, st.picking), (m::MODE_CUSTOM_COLOR, Some(3)));
    }

    #[test]
    fn defaults_match_the_original_screen() {
        let c = Choices::default();
        assert_eq!((c.fore, c.back, c.amplitude_value(), c.brightness), (18, 0, 30, 1.0));
        let st = c.settings();
        assert_eq!(st.speed, m::DEFAULT_SPEED);
        assert_eq!(st.back_brightness, 100);
    }

    #[test]
    fn choices_round_trip_and_bad_values_fall_back() {
        let c = Choices {
            fore: m::MODE_CUSTOM_GRADIENT,
            back: m::MODE_CUSTOM_COLOR,
            amplitude: 0.25,
            brightness: 0.5,
            speed: 0.75,
            fore_colors: [ColorSpec::solid([1, 2, 3]), ColorSpec { paint: Paint::Random, rgb: [0xAB, 0xCD, 0xEF] }, ColorSpec { paint: Paint::Rainbow, rgb: [255, 0, 16] }],
            back_color: ColorSpec { paint: Paint::Random, rgb: [9, 8, 7] },
        };
        assert_eq!(Choices::parse(&c.serialize()), c);
        let bad = Choices::parse("{\"fore\": 0, \"back\": 99, \"speed\": 7, \"fore_colors\": \"zz\"}");
        assert_eq!(bad, Choices::default());
        // Files written before the colour kinds: bare hex colours are single colours.
        let old = Choices::parse("{\"fore_colors\": \"0000ff,00ff00,ff0000\", \"back_color\": \"102030\"}");
        assert_eq!(old.fore_colors[2], ColorSpec::solid([255, 0, 0]));
        assert_eq!(old.back_color, ColorSpec::solid([0x10, 0x20, 0x30]));
    }
}
