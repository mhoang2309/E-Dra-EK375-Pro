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

/// Name shown for the profile before any is saved.
fn default_profile() -> String {
    if crate::strings::language() == crate::strings::VIETNAMESE { "Cấu hình mặc định" } else { "Default profile" }.to_owned()
}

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
    /// Saved macros for the right-click menu (re-read when the menu opens) and the loop count
    /// used by "Phát nhiều lần" (SPEC 5.15).
    macros: Vec<Macro>,
    macro_count: u32,
    /// Modifier mask (bit 0 Ctrl, 1 Shift, 2 Alt, 3 Win: HID `E0..E3`) held for "Tổ hợp phím":
    /// while non-zero, a picker key is assigned as that combination.
    mods: u8,
    /// Profile waiting for the delete confirmation.
    confirm_delete: Option<String>,
    /// Status line (text, time it was set).
    msg: Option<(String, f64)>,
}

impl State {
    fn new() -> Self {
        Self { profile: 0, layer: 0, mode: 0, base: KeyMap::default(), fnl: KeyMap::default(), sel: None, dirty: false, names: Vec::new(), rename: None, loaded: false, macros: Vec::new(), macro_count: 2, mods: 0, confirm_delete: None, msg: None }
    }
    fn name(&self) -> String {
        self.names.get(self.profile).cloned().unwrap_or_else(default_profile)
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
    /// Restore the selected key to its default function (all-zero entry = no override).
    fn assign_default(&mut self) {
        self.assign(KeyAction::Raw([0; 4]));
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

/// Readable name of a HID keyboard usage.
fn hid_name(code: u8) -> String {
    match code {
        0x04..=0x1D => ((b'A' + code - 0x04) as char).to_string(),
        0x1E..=0x26 => ((b'1' + code - 0x1E) as char).to_string(),
        0x27 => "0".into(),
        0x3A..=0x45 => format!("F{}", code - 0x39),
        0x59..=0x61 => format!("Num {}", code - 0x58),
        0x62 => "Num 0".into(),
        _ => {
            let n = match code {
                0x28 => "Enter",
                0x29 => "Esc",
                0x2A => "Backspace",
                0x2B => "Tab",
                0x2C => "Space",
                0x2D => "-",
                0x2E => "=",
                0x2F => "[",
                0x30 => "]",
                0x31 => "\\",
                0x33 => ";",
                0x34 => "'",
                0x35 => "`",
                0x36 => ",",
                0x37 => ".",
                0x38 => "/",
                0x39 => "Caps Lock",
                0x46 => "Print Screen",
                0x47 => "Scroll Lock",
                0x48 => "Pause",
                0x49 => "Insert",
                0x4A => "Home",
                0x4B => "Page Up",
                0x4C => "Delete",
                0x4D => "End",
                0x4E => "Page Down",
                0x4F => "→",
                0x50 => "←",
                0x51 => "↓",
                0x52 => "↑",
                0x53 => "Num Lock",
                0x54 => "Num /",
                0x55 => "Num *",
                0x56 => "Num -",
                0x57 => "Num +",
                0x58 => "Num Enter",
                0x63 => "Num .",
                0x65 => "Menu",
                0xE0 => "Ctrl",
                0xE1 => "Shift",
                0xE2 => "Alt",
                0xE3 => "Win",
                0xE4 => "Ctrl phải",
                0xE5 => "Shift phải",
                0xE6 => "Alt phải",
                0xE7 => "Win phải",
                _ => return format!("0x{code:02X}"),
            };
            n.into()
        }
    }
}

/// Modifier names of a `02 mask ..` entry, left modifiers first.
fn mod_names(mask: u8) -> Vec<String> {
    (0..8).filter(|b| mask & (1 << b) != 0).map(|b| hid_name(0xE0 + b)).collect()
}

/// Mouse actions (entry `01 ..`, record type 5) in menu order with their strings 170..178.
const MOUSE: [(u8, u32); 8] = [(1, 170), (2, 172), (3, 173), (4, 174), (5, 175), (6, 176), (7, 177), (8, 178)];
/// Media keys (entry `03 code ..`, record type 6) with strings 179..185.
const MEDIA: [(u8, u32); 7] = [(1, 179), (2, 180), (3, 181), (4, 182), (5, 183), (6, 184), (7, 185)];
/// Windows shortcuts (entry `02 mask key`, record type 7): Win+D, Win+E, Win+L, Ctrl+W, Alt+Tab,
/// Ctrl+C, Ctrl+V, Ctrl+X with strings 186..190, 54, 55, 56.
const SHORTCUTS: [(u8, u32); 8] = [(1, 186), (2, 187), (3, 188), (4, 189), (5, 190), (6, 54), (7, 55), (8, 56)];

/// What a key entry does, in words ("Mặc định", "Ctrl + C", "Tăng âm lượng", "Macro: …").
fn describe_action(e: [u8; 4], macros: &[Macro]) -> String {
    if e == [0; 4] {
        return kb(160);
    }
    if e == [0x02, 0, 0, 0] {
        return kb(161);
    }
    match KeyAction::decode(e) {
        KeyAction::Keyboard { subtype } => MOUSE.iter().find(|m| m.0 == subtype).map_or_else(String::new, |m| kb(m.1)),
        KeyAction::Consumer { subtype } => MEDIA.iter().find(|m| m.0 == subtype).map_or_else(String::new, |m| kb(m.1)),
        KeyAction::Mouse { subtype } if subtype <= 8 => SHORTCUTS.iter().find(|m| m.0 == subtype).map_or_else(String::new, |m| kb(m.1)),
        KeyAction::Macro { slot, b20, b24 } => {
            let name = macros.iter().find(|m| m.slot == slot).map_or_else(|| format!("#{slot}"), |m| m.name.clone());
            let how = match b20 {
                1 => format!("{} ×{b24}", kb(197)),
                2 => kb(198),
                _ => kb(196),
            };
            format!("Macro: {name} ({how})")
        }
        _ if e[0] == 0x02 => {
            let mut parts = mod_names(e[1]);
            if e[2] != 0 {
                parts.push(hid_name(e[2]));
            }
            parts.join(" + ")
        }
        _ if e[0] == 0x03 => {
            let usage = u16::from_le_bytes([e[1], e[2]]);
            kt::ICON_USAGES.iter().position(|&u| u == usage).map_or_else(|| format!("0x{usage:04X}"), |i| kb(570 + i as u32))
        }
        _ => format!("{:02X} {:02X} {:02X} {:02X}", e[0], e[1], e[2], e[3]),
    }
}

/// Readable name of a physical key of the layout file.
fn key_label(k: usize) -> String {
    let n = PHYSICAL_KEYS[k].name;
    let mut c = n.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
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

/// Width of the hint / selected-key lines at x 349: they end before the layer buttons (x 622).
const HINT_W: f32 = 610.0 - 349.0;
const _: () = assert!(349.0 + HINT_W < 622.0);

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
    let now = ui.ctx().input(|i| i.time);
    // Click (or right-click) a key of the render to select it.
    if kbv.response.clicked() || kbv.response.secondary_clicked() {
        if let Some(k) = kbv.response.interact_pointer_pos().and_then(|q| crate::widgets::key_colors::hit_key(kbv.to_image(q))) {
            if PHYSICAL_KEYS[k].name == "fn" {
                st.sel = None;
                st.msg = Some((kb(155), now));
            } else {
                st.sel = Some(k);
            }
            if kbv.response.secondary_clicked() {
                st.macros = macro_hook::list();
            }
        }
    }
    // Right-click menu of the selected key (the original's "Right-click for more functions").
    if st.sel.is_some() && !s.frozen {
        kbv.response.clone().context_menu(|ui| key_menu(ui, &mut st));
    }
    if let Some(k) = st.sel {
        let r = kbv.rect_to_screen(crate::widgets::key_colors::key_rect(k)).expand(1.0);
        p.rect_stroke(r, 3.0, Stroke::new(2.0_f32, Color32::WHITE));
    }

    // Left: toolbar (on the chrome panel) and profile list body.
    let tb = skin::profile_toolbar(ui, s, pos2(101.0, 70.0), Backdrop::Panel(51), [100, 101, 102, 103, 104]);
    s.tint(&p, Rect::from_min_max(pos2(71.0, 100.0), pos2(290.0, 719.0)), 91);
    let items = if st.names.is_empty() { vec![default_profile()] } else { st.names.clone() };
    if radio_list::list(ui, s, id.with("profiles"), pos2(71.0, 100.0), 219.0, &items, &mut st.profile, Color32::from_gray(0x5C)) {
        let n = st.name();
        st.base = KeyMap::default();
        st.fnl = KeyMap::default();
        st.load(&n);
        st.dirty = false;
    }
    if let Some(i) = tb {
        toolbar_action(&mut st, i, now);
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
        gditext::text_fit(&p, r.center() - vec2(0.0, 1.5), Align2::CENTER_CENTER, label, theme::semibold(16.0), r.width() - 8.0, Color32::WHITE, Backdrop::flat(fill));
    }
    // Fn mode links on one line like the original (x = 967 and 1077), the second moved right when
    // the first is longer, and both kept inside the window.
    let w0 = gditext::measure(&p, &kb(98), &theme::extrabold(16.0)).x;
    let x1 = (967.0 + w0 + 16.0).max(1077.0);
    for (i, (label, x, dy)) in [(kb(98), 967.0, 0.0), (kb(99), x1, 0.0)].iter().enumerate() {
        let gw = gditext::measure(&p, label, &theme::extrabold(16.0)).x.min(1192.0 - x);
        let r = Rect::from_min_size(pos2(*x, 84.0 + dy), vec2(gw, 22.0));
        let resp = ui.interact(r, id.with(("mode", i)), Sense::click());
        if resp.clicked() {
            st.mode = i;
            if !st.names.is_empty() || st.dirty {
                st.save();
            }
        }
        let col = if st.mode == i { Color32::WHITE } else { ACCENT };
        let (tr, _) = gditext::text_fit(&p, pos2(*x, 94.0 + dy), Align2::LEFT_CENTER, label, theme::extrabold(16.0), gw, col, Backdrop::Bkg);
        p.rect_filled(Rect::from_min_size(pos2(*x, 101.0 + dy), vec2(tr.width().min(gw), 1.0)), 0.0, col);
        // The Fn mode is kept in the profile; its key-table encoding is not decoded yet.
        crate::widgets::tip::show(ui, s, &resp, "Lưu trong cấu hình; chưa gửi xuống bàn phím (mã lệnh chưa giải mã)");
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
        crate::widgets::tip::show(ui, s, &resp, &kb(570 + i as u32));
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
        match codes.get(i) {
            Some(Some(code)) if st.sel.is_some() => {
                // With "Tổ hợp phím" modifiers held, the picker key becomes that combination.
                let action = if st.mods != 0 && !(0xE0..=0xE7).contains(code) { KeyAction::Raw([0x02, st.mods, *code, 0]) } else { KeyAction::key(0, *code) };
                st.assign(action);
                st.mods = 0;
            }
            Some(Some(_)) => st.msg = Some(("Hãy chọn một phím trên bàn phím trước".into(), now)),
            _ => st.msg = Some((kb(155), now)),
        }
    }

    // Selected key + Apply / Reset (shown once a key is selected or something changed, so the
    // untouched screen stays identical to the reference).
    if let Some(k) = st.sel {
        let e = st.map().get(PHYSICAL_KEYS[k].index);
        let layer = if st.layer == 0 { kb(95) } else { kb(96) };
        let mut line = format!("{} ({layer}): {}", key_label(k), describe_action(e, &st.macros));
        if st.mods != 0 {
            line = format!("{}: {} + … (chọn phím ở bảng dưới)", kb(131), mod_names(st.mods).join(" + "));
        }
        gditext::text_fit(&p, pos2(349.0, 114.0), Align2::LEFT_CENTER, &line, theme::semibold(14.0), HINT_W, Color32::WHITE, Backdrop::Bkg);
    } else if !s.frozen && !st.dirty {
        // Two lines in the free strip left of the layer buttons (x 349..610), never under them.
        let lines = if crate::strings::language() == crate::strings::VIETNAMESE {
            ["Chọn một phím để gán chức năng", "Nhấp chuột phải để có thêm chức năng"]
        } else {
            ["Pick a key to assign a function", "Right-click for more functions"]
        };
        for (i, l) in lines.iter().enumerate() {
            gditext::text_fit(&p, pos2(349.0, 88.0 + 20.0 * i as f32), Align2::LEFT_CENTER, l, theme::semibold(14.0), HINT_W, Color32::from_gray(0xC8), Backdrop::Bkg);
        }
    }
    if st.sel.is_some() || st.dirty {
        for (i, label) in [kb(360), kb(60)].iter().enumerate() {
            let r = Rect::from_min_size(pos2(349.0 + 108.0 * i as f32, 78.0), vec2(98.0, 26.0));
            let resp = ui.interact(r, id.with(("btn", i)), Sense::click());
            let fill = if s.hovered(&resp) { Color32::from_gray(0xEE) } else { Color32::from_gray(0xDB) };
            p.rect_filled(r, 3.0, Color32::from_gray(0x54));
            p.rect_filled(r.shrink(1.0), 2.0, fill);
            gditext::text_fit(&p, r.center() - vec2(0.0, 1.0), Align2::CENTER_CENTER, label, theme::semibold(16.0), r.width() - 8.0, Color32::from_gray(0x30), Backdrop::flat(fill));
            if i == 0 {
                crate::widgets::tip::show(ui, s, &resp, "Đưa mọi phím của lớp này về mặc định");
            }
            if resp.clicked() {
                if i == 0 {
                    // Restore defaults: the table the original builds for an unconfigured layer.
                    *st.map() = KeyMap::default();
                    st.dirty = true;
                    st.save();
                    st.msg = Some(("Đã đặt lại lớp phím về mặc định (nhấn Áp dụng để gửi)".into(), now));
                } else {
                    st.save();
                    // Key entries `06 slot mode count` need the macro table on the keyboard first.
                    if st.base.uses_macros() || st.fnl.uses_macros() {
                        macro_hook::submit(&macro_hook::list());
                    }
                    hook::submit(&st.request());
                    st.dirty = false;
                    let dry = crate::live::status().map_or(true, |x| x.dry_run);
                    let text = if crate::live::status().is_none() {
                        "Đã lưu; không kết nối dịch vụ thiết bị".to_owned()
                    } else if dry {
                        "Chế độ thử: đã lưu nhưng CHƯA gửi xuống bàn phím (bật “Gửi lệnh thật” ở Cài đặt)".to_owned()
                    } else {
                        "Đã gửi sơ đồ phím xuống bàn phím".to_owned()
                    };
                    st.msg = Some((text, now));
                }
            }
        }
    }
    // Status line at the foot of the profile panel (kept 6 s).
    if let Some((m, t)) = st.msg.clone() {
        if now - t < 6.0 && !s.frozen {
            gditext::text_fit(&p, pos2(80.0, 700.0), Align2::LEFT_CENTER, &m, theme::semibold(13.0), 202.0, Color32::WHITE, Backdrop::Panel(91));
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(6.0 - (now - t)));
        } else {
            st.msg = None;
        }
    }
    dialogs(ui.ctx(), &mut st, now);
    ui.ctx().data_mut(|d| d.insert_temp(id, st));
}

/// Right-click menu of the selected key: default / disabled, mouse, media, Windows shortcuts,
/// key combination and macro (the original's menu, strings 120..199). Every entry uses an entry
/// format decoded from the original (SPEC 5.7 entry conversion table).
fn key_menu(ui: &mut Ui, st: &mut State) {
    ui.set_min_width(200.0);
    if ui.button(kb(160)).clicked() {
        st.assign_default();
        ui.close_menu();
    }
    if ui.button(kb(161)).clicked() {
        st.assign(KeyAction::key(0, 0));
        ui.close_menu();
    }
    ui.separator();
    ui.menu_button(kb(124), |ui| {
        for (sub, s) in MOUSE {
            if ui.button(kb(s)).clicked() {
                st.assign(KeyAction::Keyboard { subtype: sub });
                ui.close_menu();
            }
        }
    });
    ui.menu_button(kb(125), |ui| {
        for (sub, s) in MEDIA {
            if ui.button(kb(s)).clicked() {
                st.assign(KeyAction::Consumer { subtype: sub });
                ui.close_menu();
            }
        }
    });
    ui.menu_button(kb(126), |ui| {
        for (sub, s) in SHORTCUTS {
            let combo = match sub {
                1 => "Win + D",
                2 => "Win + E",
                3 => "Win + L",
                4 => "Ctrl + W",
                5 => "Alt + Tab",
                6 => "Ctrl + C",
                7 => "Ctrl + V",
                _ => "Ctrl + X",
            };
            if ui.button(format!("{}  ({combo})", kb(s))).clicked() {
                st.assign(KeyAction::Mouse { subtype: sub });
                ui.close_menu();
            }
        }
    });
    ui.menu_button(kb(131), |ui| {
        ui.label("Chọn phím bổ trợ, rồi chọn phím ở bảng bên dưới:");
        for (bit, name) in [(0u8, "Ctrl"), (1, "Shift"), (2, "Alt"), (3, "Win")] {
            let mut on = st.mods & (1 << bit) != 0;
            if ui.checkbox(&mut on, name).changed() {
                st.mods ^= 1 << bit;
            }
        }
        if ui.button("Xong").clicked() {
            ui.close_menu();
        }
    });
    ui.menu_button(kb(122), |ui| {
        if st.macros.is_empty() {
            ui.label("Chưa có macro nào (tạo ở mục Quản lý macro)");
        }
        let macros = st.macros.clone();
        for m in &macros {
            ui.menu_button(m.name.clone(), |ui| {
                if ui.button(kb(196)).clicked() {
                    st.assign(KeyAction::macro_play(m.slot, 0, 0));
                    ui.close_menu();
                }
                ui.horizontal(|ui| {
                    if ui.button(kb(197)).clicked() {
                        st.assign(KeyAction::macro_play(m.slot, 1, st.macro_count.clamp(1, 255) as u8));
                        ui.close_menu();
                    }
                    ui.add(egui::DragValue::new(&mut st.macro_count).range(1..=255).prefix("×"));
                });
                if ui.button(kb(198)).clicked() {
                    st.assign(KeyAction::macro_play(m.slot, 2, 0));
                    ui.close_menu();
                }
            });
        }
    });
}

fn toolbar_action(st: &mut State, i: usize, now: f64) {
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
            st.msg = Some((format!("Đã thêm cấu hình “{name}”"), now));
        }
        1 => {
            if st.names.is_empty() {
                st.msg = Some((kb(151), now));
            } else {
                st.confirm_delete = Some(st.name());
            }
        }
        2 => {
            if st.names.is_empty() {
                st.msg = Some((kb(151), now));
            } else {
                st.rename = Some(st.name());
            }
        }
        3 => {
            let pick = rfd::FileDialog::new().set_title(kb(103)).add_filter("Cấu hình phím (JSON)", &["json"]).pick_files();
            if let Some(paths) = pick {
                let (added, bad) = hook::import_from(&paths);
                st.reload_list(added.last().map(String::as_str));
                if let Some(n) = added.last() {
                    st.base = KeyMap::default();
                    st.fnl = KeyMap::default();
                    st.load(n);
                }
                let mut m = if added.is_empty() { String::new() } else { format!("Đã nhập {} cấu hình", added.len()) };
                if !bad.is_empty() {
                    if !m.is_empty() {
                        m.push_str("; ");
                    }
                    m.push_str(&format!("lỗi: {}", bad.join(", ")));
                }
                st.msg = Some((m, now));
            }
        }
        _ => {
            let p = st.profile_data();
            let pick = rfd::FileDialog::new().set_title(kb(104)).add_filter("Cấu hình phím (JSON)", &["json"]).set_file_name(format!("{}.json", hook::clean(&p.name))).save_file();
            if let Some(path) = pick {
                st.msg = Some((
                    match hook::export_to(&p, &path) {
                        Ok(()) => format!("Đã xuất cấu hình ra {}", path.display()),
                        Err(e) => format!("Lỗi xuất cấu hình: {e}"),
                    },
                    now,
                ));
            }
        }
    }
}

/// Small centred dialog in the app's style: `body` above, buttons `labels` below; returns the
/// clicked button.
fn dialog(ctx: &egui::Context, id: &str, body: impl FnOnce(&mut Ui), labels: &[String]) -> Option<usize> {
    let mut out = None;
    egui::Window::new(id)
        .title_bar(false)
        .resizable(false)
        .collapsible(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .frame(egui::Frame::window(&ctx.style()).fill(Color32::from_rgb(0x2B, 0x2B, 0x2B)).stroke(Stroke::new(1.0_f32, Color32::from_gray(0x76))).inner_margin(16.0_f32))
        .show(ctx, |ui| {
            ui.set_min_width(300.0);
            body(ui);
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                for (i, l) in labels.iter().enumerate() {
                    if ui.add(egui::Button::new(egui::RichText::new(l).size(15.0)).min_size(vec2(90.0, 28.0))).clicked() {
                        out = Some(i);
                    }
                }
            });
        });
    out
}

fn dialogs(ctx: &egui::Context, st: &mut State, now: f64) {
    if let Some(mut text) = st.rename.take() {
        let enter = ctx.input(|i| i.key_pressed(egui::Key::Enter));
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let pick = dialog(
            ctx,
            "rename_keymap",
            |ui| {
                ui.label(egui::RichText::new(kb(102)).size(16.0).color(Color32::WHITE));
                ui.add_space(6.0);
                let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(280.0).font(egui::FontId::proportional(15.0)));
                r.request_focus();
            },
            &[kb(524), kb(625)],
        );
        match (pick, enter, esc) {
            (Some(0), ..) | (None, true, false) => {
                if text.trim().is_empty() {
                    st.msg = Some((kb(153), now));
                    st.rename = Some(text);
                } else {
                    let old = st.name();
                    match hook::rename(&old, &text) {
                        Some(new) => {
                            st.reload_list(Some(&new));
                            st.msg = Some((format!("Đã đổi tên thành “{new}”"), now));
                        }
                        None => {
                            st.msg = Some(("Tên này đã có, hãy chọn tên khác".into(), now));
                            st.rename = Some(text);
                        }
                    }
                }
            }
            (Some(_), ..) | (None, _, true) => {}
            _ => st.rename = Some(text),
        }
    }
    if let Some(name) = st.confirm_delete.clone() {
        let pick = dialog(
            ctx,
            "delete_keymap",
            |ui| {
                ui.label(egui::RichText::new(format!("Xóa cấu hình “{name}”?")).size(16.0).color(Color32::WHITE));
            },
            &[kb(51), kb(625)],
        );
        if pick.is_some() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            st.confirm_delete = None;
        }
        if pick == Some(0) {
            hook::delete(&name);
            st.reload_list(None);
            st.base = KeyMap::default();
            st.fnl = KeyMap::default();
            if let Some(n) = st.names.first().cloned() {
                st.load(&n);
            }
            st.msg = Some((format!("Đã xóa cấu hình “{name}”"), now));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_actions_are_described_in_words() {
        crate::strings::set_language(crate::strings::VIETNAMESE);
        assert_eq!(describe_action([0; 4], &[]), kb(160));
        assert_eq!(describe_action([0x02, 0, 0, 0], &[]), kb(161));
        // Ctrl + Shift + C (mask 0b11, HID 0x06).
        assert_eq!(describe_action([0x02, 0x03, 0x06, 0], &[]), "Ctrl + Shift + C");
        assert_eq!(describe_action(KeyAction::key(0, 0x29).encode().unwrap(), &[]), "Esc");
        assert_eq!(describe_action(KeyAction::Mouse { subtype: 3 }.encode().unwrap(), &[]), kb(188));
        assert_eq!(describe_action(KeyAction::Consumer { subtype: 5 }.encode().unwrap(), &[]), kb(183));
        assert_eq!(describe_action(KeyAction::Keyboard { subtype: 1 }.encode().unwrap(), &[]), kb(170));
        // 0xE9 (volume up) decodes as the media entry, like the icon of the same usage.
        assert_eq!(describe_action(KeyAction::consumer_usage(kt::ICON_USAGES[8]).encode().unwrap(), &[]), kb(183));
        assert_eq!(describe_action(KeyAction::consumer_usage(kt::ICON_USAGES[0]).encode().unwrap(), &[]), kb(570));
        assert!(describe_action(KeyAction::macro_play(3, 1, 5).encode().unwrap(), &[]).contains("×5"));
    }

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
