//! Custom Key screen "Tập tin cấu hình" (reference: docs/ref-screens/02_customkey.png):
//! profile list, layer / mode switches, multimedia function row and the full key picker.
//!
//! Key remapping: click a key of the keyboard render to select it, then click a key of the picker
//! (normal key, `[02, 00, HID, 00]`) or a function icon (consumer usage, `[03, lo, hi, 00]`) to
//! assign it on the layer chosen with the "Lớp trên cùng" / "Lớp Fn" toggle. Apply sends both
//! layer tables (`0x11` + `0x27`, `ek375::keymap_table`) through `device_hook_keymap` (dry-run
//! unless `EK375_DRY_RUN=0`); Reset restores the default table of the layer. The Momentary /
//! Toggle links are stored in the profile but UI-only (their wire encoding is not recovered).
use super::device_hook_keymap as hook;
use super::device_hook_macro as macro_hook;
use super::Shared;
use crate::gditext;
use crate::strings::kb;
use crate::theme::{self, ACCENT};
use crate::widgets::keyboard;
use crate::widgets::radio_list;
use crate::widgets::skin::{self, Backdrop};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Id, Rect, Sense, Stroke, Ui};
use ek375::keymap::{KeyAction, PHYSICAL_KEYS};
use ek375::keymap_table::{self as kt, KeyMap, Profile};
use ek375::macros::Macro;

const DEFAULT_PROFILE: &str = "Kế hoạch cấu hình";

#[derive(Clone)]
struct State {
    profile: usize,
    layer: usize,
    mode: usize,
    base: KeyMap,
    fnl: KeyMap,
    /// Selected key (index into `PHYSICAL_KEYS`).
    sel: Option<usize>,
    dirty: bool,
    names: Vec<String>,
    rename: Option<String>,
    loaded: bool,
    /// Macro assignment row (SPEC 5.15): saved macros, chosen macro, play mode 0..=2, loop count text.
    macros: Vec<Macro>,
    macros_fresh: bool,
    macro_idx: usize,
    macro_mode: u8,
    macro_count: String,
}

impl State {
    fn new() -> Self {
        Self { profile: 0, layer: 0, mode: 0, base: KeyMap::default(), fnl: KeyMap::default(), sel: None, dirty: false, names: Vec::new(), rename: None, loaded: false, macros: Vec::new(), macros_fresh: false, macro_idx: 0, macro_mode: 0, macro_count: String::new() }
    }
    fn name(&self) -> String {
        self.names.get(self.profile).cloned().unwrap_or_else(|| DEFAULT_PROFILE.to_owned())
    }
    fn profile_data(&self) -> Profile {
        Profile { name: self.name(), mode: self.mode as u8, base: self.base.clone(), fn_layer: self.fnl.clone() }
    }
    fn save(&mut self) {
        let p = self.profile_data();
        hook::save(&p);
        if self.names.is_empty() {
            self.names = hook::list();
            self.profile = self.names.iter().position(|n| *n == hook::clean(&p.name)).unwrap_or(0);
        }
    }
    fn map(&mut self) -> &mut KeyMap {
        if self.layer == 0 { &mut self.base } else { &mut self.fnl }
    }
    fn load(&mut self, name: &str) {
        if let Some(p) = hook::load(name) {
            self.base = p.base;
            self.fnl = p.fn_layer;
            self.mode = (p.mode as usize).min(1);
        }
    }
    fn reload_list(&mut self, select: Option<&str>) {
        self.names = hook::list();
        self.profile = select.and_then(|n| self.names.iter().position(|x| x == n)).unwrap_or(0).min(self.names.len().saturating_sub(1));
    }
    /// Assign `action` to the selected key; the Fn key itself can never be remapped.
    fn assign(&mut self, action: KeyAction) {
        let Some(k) = self.sel else { return };
        let idx = PHYSICAL_KEYS[k].index;
        if PHYSICAL_KEYS[k].name == "fn" || !self.map().set_action(idx, action) {
            return;
        }
        self.dirty = true;
        self.save();
    }
    fn request(&self) -> kt::Request {
        kt::Request { base: self.base.clone(), fn_layer: self.fnl.clone() }
    }
}

/// HID usage of every picker key, in the order of [`keys`] (`None` = key without a safe code:
/// the ISO/JIS extras `K14 k42 K45 K56 K150 K151` and Fn).
fn picker_codes() -> Vec<Option<u8>> {
    let s = |v: &[u8]| v.iter().map(|&c| Some(c)).collect::<Vec<_>>();
    let mut v = s(&[0x29, 0x3A, 0x3B, 0x3C, 0x3D, 0x3E, 0x3F, 0x40, 0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48]);
    v.extend(s(&[0x35, 0x1E, 0x1F, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x2D, 0x2E]));
    v.push(None);
    v.extend(s(&[0x2A, 0x49, 0x4A, 0x4B, 0x53, 0x54, 0x55, 0x56]));
    v.extend(s(&[0x2B, 0x14, 0x1A, 0x08, 0x15, 0x17, 0x1C, 0x18, 0x0C, 0x12, 0x13, 0x2F, 0x30, 0x31, 0x4C, 0x4D, 0x4E, 0x5F, 0x60, 0x61]));
    v.extend(s(&[0x39, 0x04, 0x16, 0x07, 0x09, 0x0A, 0x0B, 0x0D, 0x0E, 0x0F, 0x33, 0x34]));
    v.push(None);
    v.extend(s(&[0x28, 0x5C, 0x5D, 0x5E]));
    v.push(Some(0xE1));
    v.push(None);
    v.extend(s(&[0x1D, 0x1B, 0x06, 0x19, 0x05, 0x11, 0x10, 0x36, 0x37, 0x38]));
    v.push(None);
    v.extend(s(&[0xE5, 0x52, 0x59, 0x5A, 0x5B]));
    v.extend(s(&[0xE0, 0xE3, 0xE2]));
    v.push(None);
    v.push(Some(0x2C));
    v.push(None);
    v.extend(s(&[0xE6, 0xE7]));
    v.push(None);
    v.extend(s(&[0x65, 0xE4, 0x50, 0x51, 0x4F, 0x62, 0x63]));
    v.extend(s(&[0x57, 0x58]));
    v
}

fn describe(name: &str, e: [u8; 4]) -> String {
    if e == [0; 4] {
        format!("{name}: default")
    } else {
        format!("{name}: {:02X} {:02X} {:02X} {:02X}", e[0], e[1], e[2], e[3])
    }
}

const ICON_DY: f32 = 5.0;
const KEY_FILL: Color32 = Color32::from_rgb(0x51, 0x51, 0x51);
const KEY_HOVER: Color32 = Color32::from_rgb(0x66, 0x66, 0x66);
const KEY_EDGE: Color32 = Color32::from_rgb(0xB4, 0xB4, 0xB4);
const KEY_CORNER: Color32 = Color32::from_rgb(0x97, 0x97, 0x97);

/// Function icon row: 18 buttons of 38x31 (fill) at x = 349 + 44 i, y = 431.
const ICONS: [(&str, &[u8]); 18] = [
    ("pc", skin::skin!("icon/icon_pc.png")),
    ("cal", skin::skin!("icon/icon_cal.png")),
    ("email", skin::skin!("icon/icon_email.png")),
    ("music", skin::skin!("icon/icon_music.png")),
    ("playpause", skin::skin!("icon/icon_playpause.png")),
    ("stop", skin::skin!("icon/icon_stop.png")),
    ("pre", skin::skin!("icon/icon_pre.png")),
    ("next", skin::skin!("icon/icon_next.png")),
    ("vol_up", skin::skin!("icon/icon_vol_up.png")),
    ("vol_down", skin::skin!("icon/icon_vol_down.png")),
    ("vol_mute", skin::skin!("icon/icon_vol_mute.png")),
    ("home", skin::skin!("icon/icon_home.png")),
    ("refresh", skin::skin!("icon/icon_web_refresh.png")),
    ("stop2", skin::skin!("icon/icon_web_stop.png")),
    ("back", skin::skin!("icon/icon_web_backward.png")),
    ("fwd", skin::skin!("icon/icon_web_foreward.png")),
    ("fav", skin::skin!("icon/icon_favorites.png")),
    ("search", skin::skin!("icon/icon_web_search.png")),
];

/// (label, fill x, fill y, fill w, fill h) of every key of the picker (fill excludes the 1px edge).
type Key = (&'static str, f32, f32, f32, f32);

fn keys() -> Vec<Key> {
    let mut v: Vec<Key> = Vec::new();
    let mut row = |y: f32, h: f32, items: &[(&'static str, f32, f32)]| {
        for &(l, x, w) in items {
            v.push((l, x, y, w, h));
        }
    };
    row(473.0, 31.0, &[("Esc", 349.0, 31.0), ("F1", 419.0, 31.0), ("F2", 454.0, 31.0), ("F3", 489.0, 31.0), ("F4", 524.0, 31.0), ("F5", 579.0, 31.0), ("F6", 614.0, 31.0), ("F7", 649.0, 31.0), ("F8", 684.0, 31.0), ("F9", 739.0, 31.0), ("F10", 774.0, 31.0), ("F11", 809.0, 31.0), ("F12", 844.0, 31.0), ("Print", 889.0, 31.0), ("Scroll", 924.0, 31.0), ("Pause", 959.0, 31.0)]);
    row(515.0, 31.0, &[("~", 349.0, 31.0), ("1", 384.0, 31.0), ("2", 419.0, 31.0), ("3", 454.0, 31.0), ("4", 489.0, 31.0), ("5", 524.0, 31.0), ("6", 559.0, 31.0), ("7", 594.0, 31.0), ("8", 629.0, 31.0), ("9", 664.0, 31.0), ("0", 699.0, 31.0), ("-", 734.0, 31.0), ("=", 769.0, 31.0), ("K14", 804.0, 31.0), ("Back", 839.0, 36.0), ("Ins", 889.0, 31.0), ("Home", 924.0, 31.0), ("PgUp", 959.0, 31.0), ("NumL", 1004.0, 31.0), ("//", 1039.0, 31.0), ("*", 1074.0, 31.0), ("-", 1109.0, 31.0)]);
    row(552.0, 31.0, &[("Tab", 349.0, 51.0), ("Q", 404.0, 31.0), ("W", 439.0, 31.0), ("E", 474.0, 31.0), ("R", 509.0, 31.0), ("T", 544.0, 31.0), ("Y", 579.0, 31.0), ("U", 614.0, 31.0), ("I", 649.0, 31.0), ("O", 684.0, 31.0), ("P", 719.0, 31.0), ("[", 754.0, 30.0), ("]", 789.0, 30.0), ("||", 824.0, 51.0), ("Del", 889.0, 31.0), ("End", 924.0, 31.0), ("Page", 959.0, 31.0), ("7", 1004.0, 31.0), ("8", 1039.0, 31.0), ("9", 1074.0, 31.0)]);
    row(589.0, 31.0, &[("Caps", 349.0, 59.0), ("A", 412.0, 31.0), ("S", 447.0, 31.0), ("D", 482.0, 31.0), ("F", 517.0, 31.0), ("G", 552.0, 31.0), ("H", 587.0, 31.0), ("J", 622.0, 31.0), ("K", 657.0, 31.0), ("L", 692.0, 31.0), (";", 727.0, 31.0), ("'", 762.0, 31.0), ("k42", 797.0, 31.0), ("Enter", 832.0, 43.0), ("4", 1004.0, 31.0), ("5", 1039.0, 31.0), ("6", 1074.0, 31.0)]);
    row(626.0, 31.0, &[("Shift", 349.0, 38.0), ("K45", 391.0, 31.0), ("Z", 426.0, 31.0), ("X", 461.0, 31.0), ("C", 496.0, 31.0), ("V", 531.0, 31.0), ("B", 566.0, 31.0), ("N", 601.0, 31.0), ("M", 636.0, 31.0), (".<", 671.0, 31.0), (".>", 706.0, 31.0), ("/?", 741.0, 31.0), ("K56", 776.0, 31.0), ("Shift", 811.0, 64.0), ("Up", 924.0, 31.0), ("1", 1004.0, 31.0), ("2", 1039.0, 31.0), ("3", 1074.0, 31.0)]);
    row(663.0, 31.0, &[("Ctrl", 349.0, 34.0), ("Win", 387.0, 34.0), ("Alt", 425.0, 34.0), ("K150", 463.0, 34.0), ("Space", 501.0, 146.0), ("K151", 651.0, 34.0), ("Alt", 689.0, 34.0), ("Win", 727.0, 34.0), ("Fn", 765.0, 34.0), ("App", 803.0, 34.0), ("Ctrl", 841.0, 34.0), ("Left", 889.0, 31.0), ("Down", 924.0, 31.0), ("Right", 959.0, 31.0), ("0", 1004.0, 31.0), (".", 1039.0, 66.0)]);
    v.push(("+", 1109.0, 552.0, 31.0, 68.0));
    v.push(("Enter", 1109.0, 626.0, 31.0, 68.0));
    v
}

fn key_box(ui: &mut Ui, s: &Shared, id: Id, fill: Rect, clicked: &mut Option<usize>, i: usize) -> Color32 {
    let outer = fill.expand(1.0);
    let resp = ui.interact(outer, id, Sense::click());
    if resp.clicked() {
        *clicked = Some(i);
    }
    let color = if s.hovered(&resp) { KEY_HOVER } else { KEY_FILL };
    skin::boxed(ui.painter(), outer, color, KEY_EDGE, KEY_CORNER);
    color
}

pub fn show(ui: &mut Ui, s: &mut Shared) {
    let id = Id::new("screen_customkey");
    let mut st: State = ui.ctx().data_mut(|d| d.get_temp::<State>(id)).unwrap_or_else(State::new);
    if !st.loaded {
        st.loaded = true;
        st.reload_list(None);
        if let Some(n) = st.names.first().cloned() {
            st.load(&n);
        }
    }
    let kbv = keyboard::show(ui, s);
    crate::widgets::key_colors::paint(ui, s, crate::widgets::key_colors::Legend::Grey(0x1E));
    let p = ui.painter().clone();
    // Click a key of the render to select it.
    if kbv.response.clicked() {
        if let Some(k) = kbv.response.interact_pointer_pos().and_then(|q| crate::widgets::key_colors::hit_key(kbv.to_image(q))) {
            st.sel = if PHYSICAL_KEYS[k].name == "fn" { None } else { Some(k) };
            st.macros_fresh = false;
        }
    }
    if let Some(k) = st.sel {
        let r = kbv.rect_to_screen(crate::widgets::key_colors::key_rect(k)).expand(1.0);
        p.rect_stroke(r, 3.0, Stroke::new(2.0_f32, Color32::WHITE));
    }

    // Left: toolbar (on the chrome panel) and profile list body.
    let tb = skin::profile_toolbar(ui, s, pos2(101.0, 70.0), Backdrop::Panel(51), [100, 101, 102, 103, 104]);
    s.tint(&p, Rect::from_min_max(pos2(71.0, 100.0), pos2(290.0, 719.0)), 91);
    let items = if st.names.is_empty() { vec![DEFAULT_PROFILE.to_owned()] } else { st.names.clone() };
    if radio_list::list(ui, s, id.with("profiles"), pos2(71.0, 100.0), 219.0, &items, &mut st.profile, Color32::from_gray(0x5C)) {
        let n = st.name();
        st.base = KeyMap::default();
        st.fnl = KeyMap::default();
        st.load(&n);
        st.dirty = false;
    }
    if let Some(i) = tb {
        toolbar_action(&mut st, i);
    }

    // Layer switch.
    for (i, label) in [kb(95), kb(96)].iter().enumerate() {
        let r = Rect::from_min_size(pos2(622.0 + 130.0 * i as f32, 82.0), vec2(96.0, 26.0));
        let resp = ui.interact(r, id.with(("layer", i)), Sense::click());
        if resp.clicked() {
            st.layer = i;
        }
        let fill = if st.layer == i { ACCENT } else if s.hovered(&resp) { Color32::from_rgb(0x5A, 0x58, 0x52) } else { Color32::from_rgb(0x47, 0x45, 0x3F) };
        p.rect_filled(r, 4.0, fill);
        gditext::text(&p, r.center() - vec2(0.0, 1.5), Align2::CENTER_CENTER, label, theme::semibold(16.0), Color32::WHITE, Backdrop::flat(fill));
    }
    // Mode links (the original clips both at x=1134). With the full labels the second link would
    // run off the window, so it sits under the first one instead.
    for (i, (label, x, dy)) in [(kb(98), 967.0, 0.0), (kb(99), 967.0, 22.0)].iter().enumerate() {
        let gw = gditext::measure(&p, label, &theme::extrabold(16.0)).x;
        let r = Rect::from_min_size(pos2(*x, 84.0 + dy), vec2(gw, 22.0));
        let resp = ui.interact(r, id.with(("mode", i)), Sense::click());
        if resp.clicked() {
            st.mode = i;
            if !st.names.is_empty() || st.dirty {
                st.save();
            }
        }
        let col = if st.mode == i { Color32::WHITE } else { ACCENT };
        gditext::text(&p, pos2(*x, 94.0 + dy), Align2::LEFT_CENTER, label, theme::extrabold(16.0), col, Backdrop::Bkg);
        p.rect_filled(Rect::from_min_size(pos2(*x, 101.0 + dy), vec2(gw, 1.0)), 0.0, col);
    }

    // Function icon row.
    for (i, (name, bytes)) in ICONS.iter().enumerate() {
        let fill = Rect::from_min_size(pos2(349.0 + 44.0 * i as f32, 431.0), vec2(38.0, 31.0));
        let outer = fill.expand(1.0);
        let resp = ui.interact(outer, id.with(("fn", i)), Sense::click());
        let hov = s.hovered(&resp);
        skin::boxed(&p, outer, if hov { KEY_HOVER } else { KEY_FILL }, KEY_EDGE, KEY_CORNER);
        let tl = pos2(fill.min.x + 8.0, fill.min.y + ICON_DY);
        let bg = if hov { Backdrop::Flat([0x66; 3]) } else { Backdrop::Flat([0x51; 3]) };
        let tex = if *name == "music" {
            skin::sprite_scaled(ui.ctx(), &s.assets, "fn_music", bytes, 20, (tl.x as i32, tl.y as i32), bg)
        } else {
            skin::sprite(ui.ctx(), &s.assets, &format!("fn_{name}"), bytes, 20, 0, (tl.x as i32, tl.y as i32), bg)
        };
        skin::paint(&p, &tex, tl);
        if resp.clicked() {
            st.assign(KeyAction::consumer_usage(kt::ICON_USAGES[i]));
        }
    }

    // Key picker.
    let codes = picker_codes();
    let mut clicked_key = None;
    for (i, (label, x, y, w, h)) in keys().into_iter().enumerate() {
        let fill = Rect::from_min_size(pos2(x, y), vec2(w, h));
        let c = key_box(ui, s, id.with(("key", i)), fill, &mut clicked_key, i);
        let dx = if matches!(label, "Scroll" | "Back" | "PgUp" | "NumL" | "Page" | "Shift" | "Right") { 1.5 } else { 0.5 };
        gditext::text(&p, fill.center() - vec2(dx, 1.0), Align2::CENTER_CENTER, label, theme::semibold(9.0), Color32::WHITE, Backdrop::flat(c));
    }
    if let Some(i) = clicked_key {
        if let Some(Some(code)) = codes.get(i) {
            st.assign(KeyAction::key(0, *code));
        }
    }

    // Selected key + Apply / Reset (shown once a key is selected or something changed, so the
    // untouched screen stays identical to the reference).
    if let Some(k) = st.sel {
        let e = st.map().get(PHYSICAL_KEYS[k].index);
        gditext::text(&p, pos2(349.0, 108.0), Align2::LEFT_CENTER, &describe(PHYSICAL_KEYS[k].name, e), theme::semibold(14.0), Color32::WHITE, Backdrop::Bkg);
    }
    if st.sel.is_some() {
        macro_row(ui, &mut st);
    }
    if st.sel.is_some() || st.dirty {
        for (i, label) in [kb(360), kb(60)].iter().enumerate() {
            let r = Rect::from_min_size(pos2(349.0 + 108.0 * i as f32, 78.0), vec2(98.0, 26.0));
            let resp = ui.interact(r, id.with(("btn", i)), Sense::click());
            let fill = if s.hovered(&resp) { Color32::from_gray(0xEE) } else { Color32::from_gray(0xDB) };
            p.rect_filled(r, 3.0, Color32::from_gray(0x54));
            p.rect_filled(r.shrink(1.0), 2.0, fill);
            gditext::text(&p, r.center() - vec2(0.0, 1.0), Align2::CENTER_CENTER, label, theme::semibold(16.0), Color32::from_gray(0x80), Backdrop::flat(fill));
            if resp.clicked() {
                if i == 0 {
                    // Restore defaults: the table the original builds for an unconfigured layer.
                    *st.map() = KeyMap::default();
                    st.dirty = true;
                    st.save();
                } else {
                    st.save();
                    // Key entries `06 slot mode count` need the macro table on the keyboard first.
                    if st.base.uses_macros() || st.fnl.uses_macros() {
                        macro_hook::submit(&macro_hook::list());
                    }
                    hook::submit(&st.request());
                    st.dirty = false;
                }
            }
        }
    }
    rename_window(ui.ctx(), &mut st);
    ui.ctx().data_mut(|d| d.insert_temp(id, st));
}

/// Macro assignment of the selected key (shown once a key is selected): pick a saved macro, its
/// play mode (play once / N times / until the key is pressed again) and assign it. The entry is
/// `[06, slot, mode, count]` (SPEC 5.15); Apply uploads the macro table before the key maps.
fn macro_row(ui: &mut Ui, st: &mut State) {
    if !st.macros_fresh {
        st.macros = macro_hook::list();
        st.macros_fresh = true;
        st.macro_idx = st.macro_idx.min(st.macros.len().saturating_sub(1));
        let cur = st.sel.map(|k| st.map().get(PHYSICAL_KEYS[k].index)).and_then(KeyAction::as_macro);
        if let Some((slot, mode, count)) = cur {
            if let Some(i) = st.macros.iter().position(|m| m.slot == slot) {
                st.macro_idx = i;
            }
            st.macro_mode = mode.min(2);
            st.macro_count = if mode == 1 { count.to_string() } else { String::new() };
        }
    }
    let y = 108.0;
    let label = kb(122);
    gditext::text(ui.painter(), pos2(560.0, y + 10.0), Align2::LEFT_CENTER, &label, theme::semibold(14.0), Color32::WHITE, Backdrop::Bkg);
    let name = st.macros.get(st.macro_idx).map_or("-".to_owned(), |m| m.name.clone());
    let n = st.macros.len();
    let btn = |ui: &mut Ui, x: f32, w: f32, t: &str, tag: &str| ui.put(Rect::from_min_size(pos2(x, y), vec2(w, 20.0)), egui::Button::new(egui::RichText::new(t).size(12.0))).on_hover_text(tag).clicked();
    if btn(ui, 700.0, 22.0, "<", "prev") && n > 0 {
        st.macro_idx = (st.macro_idx + n - 1) % n;
    }
    ui.put(Rect::from_min_size(pos2(724.0, y), vec2(130.0, 20.0)), egui::Label::new(egui::RichText::new(name).size(12.0).color(Color32::WHITE)).truncate());
    if btn(ui, 858.0, 22.0, ">", "next") && n > 0 {
        st.macro_idx = (st.macro_idx + 1) % n;
    }
    let modes = [kb(196), kb(197), kb(198)];
    if btn(ui, 886.0, 124.0, &modes[st.macro_mode.min(2) as usize], "play mode") {
        st.macro_mode = (st.macro_mode + 1) % 3;
    }
    if st.macro_mode == 1 {
        ui.put(Rect::from_min_size(pos2(1014.0, y), vec2(40.0, 20.0)), egui::TextEdit::singleline(&mut st.macro_count).hint_text("1-255"));
    }
    if btn(ui, 1060.0, 80.0, &kb(57), "assign macro") && n > 0 {
        let slot = st.macros[st.macro_idx].slot;
        let count = st.macro_count.trim().parse::<u32>().unwrap_or(1).clamp(1, 255) as u8;
        st.macro_count = if st.macro_mode == 1 { count.to_string() } else { String::new() };
        st.assign(KeyAction::macro_play(slot, st.macro_mode, count));
    }
}

fn toolbar_action(st: &mut State, i: usize) {
    match i {
        0 => {
            let name = hook::fresh_name();
            st.base = KeyMap::default();
            st.fnl = KeyMap::default();
            st.names = hook::list();
            st.names.push(name.clone());
            st.profile = st.names.len() - 1;
            st.save();
            st.reload_list(Some(&name));
        }
        1 => {
            if !st.names.is_empty() {
                hook::delete(&st.name());
                st.reload_list(None);
                st.base = KeyMap::default();
                st.fnl = KeyMap::default();
                if let Some(n) = st.names.first().cloned() {
                    st.load(&n);
                }
            }
        }
        2 => {
            if !st.names.is_empty() {
                st.rename = Some(st.name());
            }
        }
        3 => {
            let added = hook::import_all();
            st.reload_list(added.last().map(String::as_str));
            if let Some(n) = added.last() {
                st.load(n);
            }
        }
        _ => {
            let path = hook::export(&st.profile_data());
            eprintln!("[keymap] exported to {}", path.display());
        }
    }
}

fn rename_window(ctx: &egui::Context, st: &mut State) {
    let Some(mut text) = st.rename.take() else { return };
    let (mut ok, mut cancel) = (false, false);
    egui::Window::new("rename_keymap").title_bar(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
        let r = ui.text_edit_singleline(&mut text);
        r.request_focus();
        ui.horizontal(|ui| {
            ok = ui.button("OK").clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter));
            cancel = ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
        });
    });
    if ok {
        let old = st.name();
        if let Some(new) = hook::rename(&old, &text) {
            st.reload_list(Some(&new));
        }
    } else if !cancel {
        st.rename = Some(text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picker_codes_align_with_keys() {
        assert_eq!(picker_codes().len(), keys().len());
        let c = picker_codes();
        let k = keys();
        let at = |l: &str, n: usize| k.iter().enumerate().filter(|(_, x)| x.0 == l).nth(n).map(|(i, _)| c[i]).unwrap();
        assert_eq!(at("Esc", 0), Some(0x29));
        assert_eq!(at("Q", 0), Some(0x14));
        assert_eq!(at("Space", 0), Some(0x2C));
        assert_eq!(at("Fn", 0), None);
        assert_eq!(at("Shift", 1), Some(0xE5));
        assert_eq!(at("Enter", 1), Some(0x58));
        assert_eq!(at("Left", 0), Some(0x50));
    }
}
