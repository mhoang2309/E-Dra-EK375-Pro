//! Custom Key screen "Tập tin cấu hình" (reference: docs/ref-screens/02_customkey.png):
//! profile list, layer / mode switches, multimedia function row and the full key picker.
use super::Shared;
use crate::gditext;
use crate::strings::kb;
use crate::theme::{self, ACCENT};
use crate::widgets::keyboard;
use crate::widgets::radio_list;
use crate::widgets::skin::{self, Backdrop};
use eframe::egui::{pos2, vec2, Align2, Color32, Id, Rect, Sense, Ui};

#[derive(Clone)]
struct State {
    profile: usize,
    layer: usize,
    mode: usize,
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

fn key_box(ui: &mut Ui, s: &Shared, id: Id, fill: Rect) -> Color32 {
    let outer = fill.expand(1.0);
    let resp = ui.interact(outer, id, Sense::click());
    let color = if s.hovered(&resp) { KEY_HOVER } else { KEY_FILL };
    skin::boxed(ui.painter(), outer, color, KEY_EDGE, KEY_CORNER);
    color
}

pub fn show(ui: &mut Ui, s: &mut Shared) {
    let id = Id::new("screen_customkey");
    let mut st: State = ui.ctx().data_mut(|d| d.get_temp::<State>(id)).unwrap_or(State { profile: 0, layer: 0, mode: 0 });
    let _kbv = keyboard::show(ui, s);
    crate::widgets::key_colors::paint(ui, s, crate::widgets::key_colors::Legend::Grey(0x1E));
    let p = ui.painter().clone();

    // Left: toolbar (on the chrome panel) and profile list body.
    skin::profile_toolbar(ui, s, pos2(101.0, 70.0), Backdrop::Panel(51));
    s.tint(&p, Rect::from_min_max(pos2(71.0, 100.0), pos2(290.0, 719.0)), 91);
    let items = vec!["Kế hoạch cấu hình".to_owned()];
    radio_list::list(ui, s, id.with("profiles"), pos2(71.0, 100.0), 219.0, &items, &mut st.profile, Color32::from_gray(0x5C));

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
    }

    // Key picker.
    for (i, (label, x, y, w, h)) in keys().into_iter().enumerate() {
        let fill = Rect::from_min_size(pos2(x, y), vec2(w, h));
        let c = key_box(ui, s, id.with(("key", i)), fill);
        let dx = if matches!(label, "Scroll" | "Back" | "PgUp" | "NumL" | "Page" | "Shift" | "Right") { 1.5 } else { 0.5 };
        gditext::text(&p, fill.center() - vec2(dx, 1.0), Align2::CENTER_CENTER, label, theme::semibold(9.0), Color32::WHITE, Backdrop::flat(c));
    }

    ui.ctx().data_mut(|d| d.insert_temp(id, st));
}
