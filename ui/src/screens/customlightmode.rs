//! Custom Lighting Mode screen (reference: docs/ref-screens/06_customlightmode.png).
//! Also hosts [`editor`], the part shared with the Custom Lighting screen (07).
//!
//! Per-key colours: click keys on the render to select them (multi-select; the checkboxes select
//! all / digits / WASD), pick a colour on the wheel or a swatch to paint the selected keys,
//! "Đặt lại" clears, "Ứng dụng" submits through `device_hook_perkey` (screen 06 = `0x23` table,
//! screen 07 = `0x20` table, also submitted live while painting). Profiles are local JSON files.
use super::device_hook_perkey;
use super::profiles;
use crate::gditext;
use super::Shared;
use crate::strings::kb;
use crate::theme;
use crate::widgets::color_panel::{self, ColorPanel};
use crate::widgets::key_colors;
use crate::widgets::skin::{self, Backdrop};
use crate::widgets::keyboard::{self, KeyboardView};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Id, Rect, Sense, Stroke, Ui};
use ek375::keymap::PHYSICAL_KEYS;
use ek375::perkey::{Action, KeyColors, Kind, Request, KEY_COUNT};

#[derive(Clone)]
pub(crate) struct Common {
    pub(crate) rgb: [u8; 3],
    marker: (f32, f32),
    show: bool,
    checks: [bool; 3],
    kind: Kind,
    pub(crate) sel: [bool; KEY_COUNT],
    pub(crate) colors: KeyColors,
    /// Screen 07: the effect frame shown on the render and sent instead of `colors`.
    pub(crate) shown: Option<KeyColors>,
    /// Set when the colour panel painted the selected keys (cleared by screen 07).
    pub(crate) painted: bool,
    /// Set by the Reset button (cleared by screen 07).
    pub(crate) reset: bool,
    /// Set by the Apply button (cleared by screen 07).
    pub(crate) applied: bool,
    profiles: Vec<String>,
    cur: Option<usize>,
    rename: Option<String>,
    loaded: bool,
}

impl Common {
    pub(crate) fn new(kind: Kind) -> Self {
        Self {
            rgb: [255, 0, 0],
            marker: (494.0, 475.0),
            show: false,
            checks: [false; 3],
            kind,
            sel: [false; KEY_COUNT],
            colors: [None; KEY_COUNT],
            shown: None,
            painted: false,
            reset: false,
            applied: false,
            profiles: Vec::new(),
            cur: None,
            rename: None,
            loaded: false,
        }
    }

    fn dir(&self) -> &'static str {
        match self.kind {
            Kind::CustomTable => "customlightmode",
            Kind::PerKey => "customlight",
        }
    }

    /// The request this screen's state turns into (what Apply / live painting submit).
    pub(crate) fn request(&self, action: Action) -> Request {
        Request { kind: self.kind, action, colors: self.shown.unwrap_or(self.colors) }
    }

    fn group(&self, i: usize) -> impl Fn(usize) -> bool {
        move |k: usize| {
            let n = PHYSICAL_KEYS[k].name;
            match i {
                0 => true,
                1 => n.len() == 1 && n.as_bytes()[0].is_ascii_digit(),
                _ => matches!(n, "W" | "A" | "S" | "D"),
            }
        }
    }

    fn sync_checks(&mut self) {
        for i in 0..3 {
            let g = self.group(i);
            self.checks[i] = (0..KEY_COUNT).filter(|&k| g(k)).all(|k| self.sel[k]);
        }
    }

    fn save_current(&self) {
        if let Some(n) = self.cur.and_then(|i| self.profiles.get(i)) {
            profiles::save(self.dir(), n, &self.colors);
        }
    }
}

/// Keyboard render part of both screens: key picking, painted legend colours, selection outline.
pub(crate) fn canvas(ui: &mut Ui, s: &Shared, st: &mut Common, view: &KeyboardView) {
    if view.response.clicked() {
        if let Some(k) = view.response.interact_pointer_pos().and_then(|p| key_colors::hit_key(view.to_image(p))) {
            st.sel[k] = !st.sel[k];
            st.sync_checks();
        }
    }
    let shown = st.shown.unwrap_or(st.colors);
    if shown.iter().any(|c| c.is_some()) {
        let cols: Vec<[u8; 3]> = shown.iter().map(|c| c.unwrap_or([0, 0, 0])).collect();
        key_colors::paint_colors(ui, s, &cols);
    } else {
        key_colors::paint(ui, s, key_colors::Legend::Grey(0));
    }
    // Selected keys (plus the keys under a box being dragged): the original's blue dotted ring.
    let preview = marquee(ui, st, view);
    let p = ui.painter();
    for k in 0..KEY_COUNT {
        let on = match &preview {
            Some((hits, off)) if hits.contains(&k) => !off,
            _ => st.sel[k],
        };
        if on {
            dotted_ring(p, view.rect_to_screen(key_colors::key_rect(k)));
        }
    }
}

/// Selection mark of a key, measured on the original: dots of #007ACB about 2 px wide every 4 px,
/// 1.5 px inside the key's legend rect.
pub(crate) fn dotted_ring(p: &egui::Painter, r: Rect) {
    const BLUE: Color32 = Color32::from_rgb(0x00, 0x7A, 0xCB);
    let r = r.shrink(1.5);
    let dot = |x: f32, y: f32| p.circle_filled(pos2(x, y), 1.1, BLUE);
    let mut x = r.min.x + 0.5;
    while x <= r.max.x {
        dot(x, r.min.y);
        dot(x, r.max.y);
        x += 4.0;
    }
    let mut y = r.min.y + 4.0;
    while y < r.max.y - 1.0 {
        dot(r.min.x, y);
        dot(r.max.x, y);
        y += 4.0;
    }
}

/// 1 px dotted line (every other pixel), the original's drag box style.
fn dotted_rect(p: &egui::Painter, r: Rect, c: Color32) {
    let px = |x: f32, y: f32| p.rect_filled(Rect::from_min_size(pos2(x, y), vec2(1.0, 1.0)), 0.0, c);
    let (x0, y0, x1, y1) = (r.min.x.floor(), r.min.y.floor(), r.max.x.floor(), r.max.y.floor());
    let mut x = x0;
    while x <= x1 {
        px(x, y0);
        px(x, y1);
        x += 2.0;
    }
    let mut y = y0 + 1.0;
    while y <= y1 {
        px(x0, y);
        px(x1, y);
        y += 2.0;
    }
}

/// Where a drag box may start: the whole area around the keyboard (below the title band, right
/// of the left panel, above the colour panel), as in the original.
const MARQUEE_ZONE: Rect = Rect { min: pos2(292.0, 62.0), max: pos2(1190.0, 428.0) };
/// The select-all / digits / WASD row inside that zone stays clickable.
const CHECK_ROW: Rect = Rect { min: pos2(395.0, 90.0), max: pos2(720.0, 120.0) };
/// Pointer travel (px) before a press becomes a drag box (a shorter press is a key click).
const DRAG_START: f32 = 6.0;

/// Drag a box (starting anywhere in [`MARQUEE_ZONE`], on or off the keyboard) to select every key
/// it touches (added to the selection; with Ctrl held the touched keys are deselected instead).
/// While dragging, returns the touched keys and whether they are being deselected, so the caller
/// previews the selection. Driven by raw pointer input so it does not depend on which widget is
/// under the press point.
fn marquee(ui: &mut Ui, st: &mut Common, view: &KeyboardView) -> Option<(Vec<usize>, bool)> {
    let mid = Id::new("kbd_marquee");
    // State: (press point, active = moved past DRAG_START).
    let (pressed, down, pos, origin) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.latest_pos(), i.pointer.press_origin()));
    if pressed {
        if let Some(o) = origin.or(pos).filter(|o| MARQUEE_ZONE.contains(*o) && !CHECK_ROW.contains(*o)) {
            ui.data_mut(|d| d.insert_temp(mid, (o, false)));
        }
    }
    let (a, mut active) = ui.data(|d| d.get_temp::<(egui::Pos2, bool)>(mid))?;
    let b = pos.unwrap_or(a);
    if !active && b.distance(a) >= DRAG_START {
        active = true;
    }
    let area = Rect::from_two_pos(a, b);
    let hits: Vec<usize> = (0..KEY_COUNT).filter(|&k| view.rect_to_screen(key_colors::key_rect(k)).intersects(area)).collect();
    let off = ui.input(|i| i.modifiers.command);
    if !down {
        if active {
            for k in hits {
                st.sel[k] = !off;
            }
            st.sync_checks();
        }
        ui.data_mut(|d| d.remove::<(egui::Pos2, bool)>(mid));
        return None;
    }
    ui.data_mut(|d| d.insert_temp(mid, (a, active)));
    if !active {
        return None;
    }
    // The original's drag box: 1 px dotted #4CFE29, no fill, on top of everything.
    let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, mid));
    dotted_rect(&p, area, Color32::from_rgb(0x4C, 0xFE, 0x29));
    Some((hits, off))
}
fn profile_list(ui: &mut Ui, s: &Shared, id: Id, st: &mut Common) {
    let p = ui.painter().clone();
    let mut pick = None;
    // Nothing selected yet (first visit, or the selected profile was deleted): take the first one,
    // so the list always shows which profile is being edited. Screenshot mode keeps the reference.
    if st.cur.is_none() && !st.profiles.is_empty() && !s.frozen {
        pick = Some(0);
    }
    for (i, name) in st.profiles.iter().enumerate().take(8) {
        let r = Rect::from_min_size(pos2(71.0, 105.0 + 30.0 * i as f32), vec2(219.0, 28.0));
        let resp = ui.interact(r, id.with(("prof", i)), Sense::click());
        // Selected row: the orange bar of the app's other lists; hover: a lighter grey.
        let sel = st.cur == Some(i) || pick == Some(i);
        let fill = if sel { Some(crate::theme::ACCENT) } else if s.hovered(&resp) { Some(Color32::from_gray(0x55)) } else { None };
        let bd = match fill {
            Some(f) => {
                p.rect_filled(r, 0.0, f);
                Backdrop::flat(f)
            }
            None => Backdrop::Bkg,
        };
        let font = if sel { theme::semibold(16.0) } else { theme::regular(16.0) };
        gditext::text_fit(&p, pos2(r.min.x + 8.0, r.center().y), Align2::LEFT_CENTER, name, font, r.width() - 14.0, Color32::WHITE, bd);
        if resp.clicked() {
            pick = Some(i);
        }
    }
    if let Some(i) = pick {
        if let Some(c) = profiles::load(st.dir(), &st.profiles[i]) {
            st.colors = c;
        }
        st.cur = Some(i);
    }
}

fn toolbar_action(st: &mut Common, i: usize) {
    let dir = st.dir();
    match i {
        0 => {
            let name = profiles::fresh_name(dir);
            st.colors = [None; KEY_COUNT];
            profiles::save(dir, &name, &st.colors);
            st.profiles = profiles::list(dir);
            st.cur = st.profiles.iter().position(|n| *n == name);
        }
        1 => {
            if let Some(n) = st.cur.and_then(|i| st.profiles.get(i)).cloned() {
                profiles::delete(dir, &n);
                st.profiles = profiles::list(dir);
                st.cur = None;
            }
        }
        2 => st.rename = st.cur.and_then(|i| st.profiles.get(i)).cloned(),
        3 => {
            let added = profiles::import_all(dir);
            st.profiles = profiles::list(dir);
            if let Some(n) = added.last() {
                st.cur = st.profiles.iter().position(|x| x == n);
                if let Some(c) = profiles::load(dir, n) {
                    st.colors = c;
                }
            }
        }
        _ => {
            if let Some(n) = st.cur.and_then(|i| st.profiles.get(i)) {
                let path = profiles::export(dir, n, &st.colors);
                eprintln!("[profiles] exported to {}", path.display());
            }
        }
    }
}

fn rename_window(ctx: &egui::Context, st: &mut Common) {
    let Some(mut text) = st.rename.take() else { return };
    let (mut ok, mut cancel) = (false, false);
    egui::Window::new("rename_profile").title_bar(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
        let r = ui.text_edit_singleline(&mut text);
        r.request_focus();
        ui.horizontal(|ui| {
            ok = ui.button(crate::strings::kb(524)).clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter));
            cancel = ui.button(crate::strings::kb(625)).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
        });
    });
    if ok {
        if let Some(old) = st.cur.and_then(|i| st.profiles.get(i)).cloned() {
            if let Some(new) = profiles::rename(st.dir(), &old, &text) {
                st.profiles = profiles::list(st.dir());
                st.cur = st.profiles.iter().position(|n| *n == new);
            }
        }
    } else if !cancel {
        st.rename = Some(text);
    }
}

/// Everything the two custom-lighting screens share: restored toolbar background, profile
/// toolbar icons, select-all / number / WASD checkboxes, colour panel, reset / apply buttons.
/// `buttons_y` is the top of the Reset / Apply buttons.
pub(crate) fn editor(ui: &mut Ui, s: &mut Shared, id: Id, st: &mut Common, buttons_y: f32) {
    let p = ui.painter().clone();
    if !st.loaded {
        st.profiles = profiles::list(st.dir());
        st.loaded = true;
    }
    let before = st.colors;
    // The chrome paints its grey panel over y 60..719; the toolbar strip sits on the bare background.
    skin::restore_bkg(&p, &s.assets, Rect::from_min_max(pos2(71.0, 60.0), pos2(290.0, 95.0)));
    if let Some(i) = skin::profile_toolbar(ui, s, pos2(91.0, 65.0), Backdrop::Bkg, [300, 301, 102, 303, 304]) {
        toolbar_action(st, i);
    }
    profile_list(ui, s, id, st);

    // Checkboxes: select all / digits / WASD.
    let labels = [(kb(285), 400.0, 430.0), (kb(286), 530.0, 559.0), ("WASD".to_owned(), 630.0, 659.0)];
    for (i, (label, x, tx)) in labels.iter().enumerate() {
        let tl = pos2(*x, 96.0);
        let resp = ui.interact(Rect::from_min_size(tl, vec2(18.0, 18.0)), id.with(("chk", i)), Sense::click());
        if resp.clicked() {
            let on = !st.checks[i];
            let g = st.group(i);
            for k in (0..KEY_COUNT).filter(|&k| g(k)) {
                st.sel[k] = on;
            }
            st.sync_checks();
        }
        let frame = if st.checks[i] { 7 } else { 3 };
        let tex = skin::sprite(ui.ctx(), &s.assets, "btn_checkbox", skin::skin!("btn_checkbox.png"), 18, frame, (tl.x as i32, tl.y as i32), Backdrop::Bkg);
        skin::paint(&p, &tex, tl);
        gditext::text(&p, pos2(*tx, 104.0), Align2::LEFT_CENTER, label, theme::semibold(16.0), Color32::from_gray(0x80), Backdrop::Bkg);
    }

    // Bottom panel with the colour block.
    s.tint(&p, color_panel::PANEL, 51);
    let (rgb0, marker0) = (st.rgb, st.marker);
    let mut cp = ColorPanel::new(st.rgb, pos2(st.marker.0, st.marker.1), st.show);
    color_panel::show(ui, s, &mut cp, 0.0);
    st.rgb = cp.wheel.rgb;
    st.marker = (cp.wheel.marker.x, cp.wheel.marker.y);
    st.show = cp.show_values;
    if cp.picked || (st.rgb, st.marker) != (rgb0, marker0) {
        for k in (0..KEY_COUNT).filter(|&k| st.sel[k]) {
            st.colors[k] = Some(st.rgb);
        }
        st.painted = true;
    }

    // Reset / Apply.
    for (i, label) in [kb(360), kb(60)].iter().enumerate() {
        let r = Rect::from_min_size(pos2(881.0 + 108.0 * i as f32, buttons_y), vec2(98.0, 28.0));
        let resp = ui.interact(r, id.with(("btn", i)), Sense::click());
        let fill = if s.hovered(&resp) { Color32::from_gray(0xEE) } else { Color32::from_gray(0xDB) };
        p.rect_filled(r, 3.0, Color32::from_gray(0x54));
        p.rect_filled(r.shrink(1.0), 2.0, fill);
        gditext::text(&p, r.center() - vec2(0.0, 1.0), Align2::CENTER_CENTER, label, theme::semibold(16.0), Color32::from_gray(0x80), Backdrop::flat(fill));
        if resp.clicked() {
            if i == 0 {
                st.colors = [None; KEY_COUNT];
                st.sel = [false; KEY_COUNT];
                st.reset = true;
                st.shown = None;
                st.sync_checks();
                st.save_current();
                device_hook_perkey::submit(&st.request(Action::Reset));
            } else {
                st.applied = true;
                st.save_current();
                device_hook_perkey::submit(&st.request(Action::Apply));
            }
        }
    }

    // Painting changed the table: keep the profile file current (screen 07 streams its effect
    // frames itself).
    if st.colors != before {
        st.save_current();
    }
    rename_window(ui.ctx(), st);
}

pub fn show(ui: &mut Ui, s: &mut Shared) {
    let id = Id::new("screen_customlightmode");
    let mut st: Common = ui.ctx().data_mut(|d| d.get_temp::<Common>(id)).unwrap_or_else(|| Common::new(Kind::CustomTable));
    let view = keyboard::show(ui, s);
    canvas(ui, s, &mut st, &view);
    editor(ui, s, id, &mut st, 661.0);
    ui.ctx().data_mut(|d| d.insert_temp(id, st));
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Event, PointerButton, Pos2, RawInput};

    fn frame(ctx: &egui::Context, shared: &mut Shared, events: Vec<Event>) -> egui::FullOutput {
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 720.0))), events, ..Default::default() };
        ctx.run(input, |ctx| {
            egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| show(ui, shared));
        })
    }

    fn button(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() }
    }

    fn state(ctx: &egui::Context) -> Common {
        ctx.data_mut(|d| d.get_temp::<Common>(Id::new("screen_customlightmode"))).unwrap()
    }

    /// Press at , move to  in steps, release.
    fn drag(ctx: &egui::Context, shared: &mut Shared, a: Pos2, b: Pos2) {
        frame(ctx, shared, vec![Event::PointerMoved(a)]);
        frame(ctx, shared, vec![button(a, true)]);
        for i in 1..=6 {
            frame(ctx, shared, vec![Event::PointerMoved(a + (b - a) * (i as f32 / 6.0))]);
        }
        frame(ctx, shared, vec![button(b, false)]);
        frame(ctx, shared, vec![]);
    }

    #[test]
    fn drag_box_can_start_outside_the_keyboard() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let mut shared = Shared::new(&ctx, false);
        frame(&ctx, &mut shared, vec![]);
        // From the empty area left of / above the keyboard render (it starts at 345,120).
        drag(&ctx, &mut shared, pos2(300.0, 70.0), pos2(600.0, 165.0));
        let st = state(&ctx);
        let sel: Vec<usize> = (0..KEY_COUNT).filter(|&k| st.sel[k]).collect();
        assert_eq!(sel, vec![0, 1, 2, 3, 4]);
        // A press on the checkbox row is not a drag start.
        drag(&ctx, &mut shared, pos2(450.0, 100.0), pos2(700.0, 260.0));
        let st = state(&ctx);
        assert_eq!((0..KEY_COUNT).filter(|&k| st.sel[k]).count(), 5);
    }

    #[test]
    fn selected_profile_row_is_highlighted() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let mut shared = Shared::new(&ctx, false);
        frame(&ctx, &mut shared, vec![]);
        let mut st = state(&ctx);
        st.profiles = vec!["A".into(), "B".into(), "C".into()];
        st.cur = Some(1);
        ctx.data_mut(|d| d.insert_temp(Id::new("screen_customlightmode"), st));
        let out = frame(&ctx, &mut shared, vec![]);
        let orange: Vec<Rect> = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Rect(r) if r.fill == crate::theme::ACCENT && r.rect.min.x == 71.0 => Some(r.rect),
                _ => None,
            })
            .collect();
        assert_eq!(orange, vec![Rect::from_min_size(pos2(71.0, 135.0), vec2(219.0, 28.0))], "only row 2 is orange");
    }

    #[test]
    fn drag_box_selects_keys_and_same_colour_swatch_paints_them() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let mut shared = Shared::new(&ctx, false);
        frame(&ctx, &mut shared, vec![]);
        // The first frame selects (and loads) the first saved profile of this machine, if any:
        // start from a blank board whatever is stored.
        let mut st = state(&ctx);
        st.colors = [None; KEY_COUNT];
        ctx.data_mut(|d| d.insert_temp(Id::new("screen_customlightmode"), st));
        // Box over Esc and F1..F4 (image row y 25..55, keyboard at 345,120).
        let (a, b) = (pos2(410.0, 140.0), pos2(600.0, 165.0));
        frame(&ctx, &mut shared, vec![Event::PointerMoved(a)]);
        frame(&ctx, &mut shared, vec![button(a, true)]);
        let mut drawn = false;
        for i in 1..=6 {
            let p = a + (b - a) * (i as f32 / 6.0);
            let out = frame(&ctx, &mut shared, vec![Event::PointerMoved(p)]);
            // The box is drawn on its own foreground layer, starting at the press point.
            if i == 6 {
                // ...and above every image (the keyboard render) of the frame.
                // A 1 px dot of the dotted box sits on each corner (press point and pointer).
                let dot_at = |q: Pos2| out.shapes.iter().rposition(|c| matches!(&c.shape, egui::Shape::Rect(r) if r.rect.min == q && r.rect.width() == 1.0));
                let boxed = dot_at(a).zip(dot_at(b)).map(|(x, y)| x.min(y));
                let last_image = out.shapes.iter().rposition(|c| matches!(&c.shape, egui::Shape::Mesh(_)));
                drawn = matches!((boxed, last_image), (Some(bx), Some(im)) if bx > im);
            }
        }
        assert!(drawn, "selection box from the press point to the pointer is drawn while dragging");
        frame(&ctx, &mut shared, vec![button(b, false)]);
        frame(&ctx, &mut shared, vec![]);
        let st = state(&ctx);
        let sel: Vec<usize> = (0..KEY_COUNT).filter(|&k| st.sel[k]).collect();
        assert_eq!(sel, vec![0, 1, 2, 3, 4], "Esc + F1..F4 selected by the box");
        assert!(st.colors.iter().all(|c| c.is_none()));
        // Red swatch = the current colour (red): it must still paint the selection.
        let red = pos2(595.0, 535.0);
        frame(&ctx, &mut shared, vec![Event::PointerMoved(red)]);
        frame(&ctx, &mut shared, vec![button(red, true)]);
        frame(&ctx, &mut shared, vec![button(red, false)]);
        frame(&ctx, &mut shared, vec![]);
        let st = state(&ctx);
        for k in 0..5 {
            assert_eq!(st.colors[k], Some([255, 0, 0]), "key {k} painted");
        }
        assert!(st.colors[5..].iter().all(|c| c.is_none()));
    }
}
