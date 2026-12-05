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
use super::device_hook_macro::{self as hook, Recorder};
use crate::widgets::radio_list;
use ek375::macros::{DelayMode, Event, Macro};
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

/// Left edge of the fixed-delay value box (the original's 455 left no room for the label).
const FIELD_X: f32 = 480.0_f32;

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}

/// Text kept inside `max_w` (slightly smaller font, then "…"), so it stays inside its label box.
fn fit_text(p: &Painter, pos: Pos2, align: Align2, s: &str, max_w: f32, size: f32, col: Color32, bd: Backdrop) {
    gditext::text_fit(p, pos, align, s, theme::semibold(size), max_w, col, bd);
}

fn text(p: &Painter, pos: Pos2, align: Align2, s: &str, font: FontId, col: Color32, bd: Backdrop) {
    gditext::text(p, pos, align, s, font, col, bd);
}

fn button(p: &Painter, r: Rect, label: &str, fill: Color32, col: Color32, dx: f32) {
    p.rect_filled(r, 0.0_f32, fill);
    gditext::text_fit(p, r.center() + vec2(dx, -1.0_f32), Align2::CENTER_CENTER, label, theme::semibold(16.0_f32), r.width() - 8.0_f32, col, Backdrop::flat(fill));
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

/// Button that reports clicks; `enabled` only dims nothing (the reference look is kept) but
/// suppresses the action.
fn button_hit(ui: &mut Ui, r: Rect, key: &str, label: &str, fill: Color32, col: Color32, dx: f32) -> bool {
    let resp = ui.interact(r, ui.id().with(("btn", key)), Sense::click());
    button(&ui.painter().clone(), r, label, fill, col, dx);
    resp.clicked()
}

const ROW_H: f32 = 26.0;
const EVENT_ROWS: usize = 18;

#[derive(Clone)]
struct State {
    macros: Vec<Macro>,
    loaded: bool,
    sel: Option<usize>,
    ev: Option<usize>,
    /// Delay radios: 0 record, 1 none, 2 fixed.
    delay_mode: usize,
    /// Mouse button radios of the insert panel (0 left, 1 middle, 2 right).
    mbtn: usize,
    rec: Option<Recorder>,
    warned: bool,
    msg: String,
    rename: Option<String>,
    top: usize,
    dirty: bool,
}

impl State {
    fn new() -> Self {
        Self { macros: Vec::new(), loaded: false, sel: None, ev: None, delay_mode: 0, mbtn: 0, rec: None, warned: false, msg: String::new(), rename: None, top: 0, dirty: false }
    }

    fn cur(&mut self) -> Option<&mut Macro> {
        let i = self.sel?;
        self.macros.get_mut(i)
    }

    fn select(&mut self, i: Option<usize>, delay_text: &mut String) {
        self.sel = i.filter(|&i| i < self.macros.len());
        self.ev = None;
        self.top = 0;
        self.rec = None;
        if let Some(m) = self.sel.and_then(|i| self.macros.get(i)) {
            match m.delay {
                DelayMode::Record => self.delay_mode = 0,
                DelayMode::None => self.delay_mode = 1,
                DelayMode::Fixed(ms) => {
                    self.delay_mode = 2;
                    *delay_text = ms.to_string();
                }
            }
        }
    }

    fn reload(&mut self, select_slot: Option<u8>, delay_text: &mut String) {
        self.macros = hook::list();
        let i = select_slot.and_then(|s| self.macros.iter().position(|m| m.slot == s)).or(if self.macros.is_empty() { None } else { Some(0) });
        self.select(i, delay_text);
        self.dirty = false;
    }

    /// Delay mode as chosen by the radios (fixed value clamped to the recorder range).
    fn delay(&self, text: &str) -> DelayMode {
        match self.delay_mode {
            0 => DelayMode::Record,
            1 => DelayMode::None,
            _ => DelayMode::Fixed(text.trim().parse::<u16>().unwrap_or(10).clamp(1, ek375::macros::MAX_RECORDED_DELAY_MS)),
        }
    }

    fn insert_events(&mut self, after: bool, evs: Vec<Event>) {
        let at = self.ev.map(|e| if after { e + 1 } else { e });
        let Some(m) = self.cur() else { return };
        let at = at.unwrap_or(m.events.len()).min(m.events.len());
        for (k, e) in evs.into_iter().enumerate() {
            m.events.insert(at + k, e);
        }
        self.dirty = true;
    }
}

pub fn show(ui: &mut Ui, s: &mut Shared) {
    let sid = ui.id().with("screen_macro_state");
    let mut st: State = ui.ctx().data_mut(|d| d.get_temp::<State>(sid)).unwrap_or_else(State::new);
    let mut delay_text: String = remembered(ui, "delay", "10".to_owned());
    if !st.loaded {
        st.loaded = true;
        st.reload(None, &mut delay_text);
    }
    let p = ui.painter().clone();

    // Recording: poll the real keyboard (only while the window is focused).
    if let Some(mut rec) = st.rec.take() {
        let focused = ui.input(|i| i.focused);
        let dm = st.delay(&delay_text);
        let new = rec.poll(focused, dm);
        let mut keep = true;
        if !new.is_empty() {
            let sel = st.sel;
            let mut trial = st.macros.clone();
            if let Some(m) = sel.and_then(|i| trial.get_mut(i)) {
                m.events.extend(new.iter().copied());
            }
            let used = hook::used_bytes(&trial);
            if used > ek375::macros::MAX_USED {
                st.msg = kb(562);
                keep = false;
            } else {
                if used * 10 > ek375::macros::MAX_USED * 9 && !st.warned {
                    st.warned = true;
                    st.msg = kb(561);
                }
                st.macros = trial;
                st.dirty = true;
                st.ev = None;
                if let Some(m) = st.cur() {
                    st.top = m.events.len().saturating_sub(EVENT_ROWS);
                }
            }
        }
        if keep {
            st.rec = Some(rec);
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(8));
        }
    }
    let have = st.sel.is_some();

    // Left list: header row (the body is the tinted list area).
    p.rect_filled(rect(71.0_f32, 60.0_f32, 219.0_f32, 30.0_f32), 0.0_f32, HEADER);
    text(&p, pos2(84.0_f32, 74.0_f32), Align2::LEFT_CENTER, &kb(500), theme::semibold(16.0_f32), Color32::WHITE, Backdrop::flat(HEADER));
    s.tint(&p, rect(71.0_f32, 90.0_f32, 219.0_f32, 629.0_f32), LIST_ALPHA);
    let names: Vec<String> = st.macros.iter().map(|m| m.name.clone()).collect();
    let mut idx = st.sel.unwrap_or(0);
    if !names.is_empty() {
        let lid = ui.id().with("macro_list");
        if radio_list::list(ui, s, lid, pos2(71.0_f32, 90.0_f32), 219.0_f32, &names, &mut idx, Color32::from_gray(0x5C)) {
            st.select(Some(idx), &mut delay_text);
        }
        // Clicking the selected row again renames it.
        if let Some(i) = st.sel {
            let r = rect(71.0_f32, 90.0_f32 + i as f32 * radio_list::ROW_H, 219.0_f32, radio_list::ROW_H);
            if ui.interact(r, lid.with(("again", i)), Sense::click()).double_clicked() {
                st.rename = Some(names[i].clone());
            }
        }
    }

    // Insert-event section.
    text(&p, pos2(353.0_f32, 134.0_f32), Align2::LEFT_CENTER, &kb(501), theme::semibold(16.0_f32), Color32::WHITE, Backdrop::Bkg);
    let ins_items = vec![kb(502), kb(503)];
    let after = dropdown(ui, rect(350.0_f32, 150.0_f32, 360.0_f32, 30.0_f32), "ins", &ins_items, DROP, TXT_BTN) == 1;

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
        fit_text(&p, pos2(c.x + 20.0_f32, 200.0_f32), Align2::LEFT_CENTER, &kb(*label), 92.0_f32, 13.0_f32, TXT_ON, Backdrop::Bkg);
    }

    // Macro text input: key name (keyboard), nothing (mouse) or milliseconds (delay).
    let p = ui.painter().clone();
    p.rect_filled(rect(350.0_f32, 215.0_f32, 300.0_f32, 29.0_f32), 0.0_f32, FIELD);
    let input_id = ui.id().with("input");
    let mut input: String = ui.data(|d| d.get_temp::<String>(input_id)).unwrap_or_default();
    ui.put(
        rect(356.0_f32, 215.0_f32, 290.0_f32, 29.0_f32),
        egui::TextEdit::singleline(&mut input).frame(false).text_color(Color32::BLACK),
    );
    ui.data_mut(|d| d.insert_temp(input_id, input.clone()));
    if mode == 1 {
        for (i, label) in [507, 508, 509].iter().enumerate() {
            let c = pos2(358.0_f32, 300.0_f32 + 28.0_f32 * i as f32);
            let hit = ui.interact(Rect::from_center_size(c, vec2(150.0_f32, 24.0_f32)), ui.id().with(("mbtn", i)), Sense::click());
            if hit.clicked() {
                st.mbtn = i;
            }
            let p = ui.painter().clone();
            radio(&p, c, st.mbtn == i, true);
            text(&p, pos2(c.x + 20.0_f32, c.y), Align2::LEFT_CENTER, &kb(*label), theme::semibold(14.0_f32), Color32::WHITE, Backdrop::Bkg);
        }
    }

    if button_hit(ui, rect(352.0_f32, 252.0_f32, 96.0_f32, 26.0_f32), "insert", &kb(510), BTN_LIGHT, TXT_BTN, 0.0_f32) && have {
        let evs = match mode {
            0 => ek375::macros::vk_from_name(&input).map(|vk| vec![Event::KeyDown(vk), Event::KeyUp(vk)]),
            1 => {
                let b = st.mbtn as u8 + 1;
                Some(vec![Event::MouseDown(b), Event::MouseUp(b)])
            }
            _ => input.trim().parse::<u16>().ok().filter(|&ms| ms >= 1).map(|ms| vec![Event::Delay(ms.min(ek375::macros::MAX_RECORDED_DELAY_MS))]),
        };
        match evs {
            Some(e) => {
                st.insert_events(after, e);
                st.msg.clear();
            }
            None => st.msg = if mode == 0 { "?".to_owned() } else { kb(525) },
        }
    }

    // Edit buttons: New, Delete, Copy / Import, Export.
    if button_hit(ui, rect(352.0_f32, 422.0_f32, 86.0_f32, 26.0_f32), "new", &kb(511), BTN_DARK, Color32::WHITE, 0.0_f32) {
        if let Some(slot) = hook::free_slot(&st.macros) {
            let m = Macro::new(&hook::fresh_name(&st.macros), slot);
            hook::save(&m);
            st.reload(Some(slot), &mut delay_text);
        }
    }
    if button_hit(ui, rect(452.0_f32, 422.0_f32, 86.0_f32, 26.0_f32), "delete", &kb(512), BTN_LIGHT, TXT_BTN, 1.0_f32) && have {
        if let Some(m) = st.cur().map(|m| m.slot) {
            hook::delete(m);
            st.reload(None, &mut delay_text);
            hook::submit(&st.macros);
        }
    }
    if button_hit(ui, rect(552.0_f32, 422.0_f32, 86.0_f32, 26.0_f32), "copy", &kb(54), BTN_LIGHT, TXT_BTN, 0.0_f32) && have {
        if let (Some(src), Some(slot)) = (st.cur().cloned(), hook::free_slot(&st.macros)) {
            let mut c = src;
            c.slot = slot;
            c.name = format!("{} (bản sao)", c.name);
            hook::save(&c);
            st.reload(Some(slot), &mut delay_text);
        }
    }
    if button_hit(ui, rect(352.0_f32, 457.0_f32, 86.0_f32, 26.0_f32), "import", &kb(50), BTN_DARK, Color32::WHITE, 0.0_f32) {
        let added = hook::import_all();
        let slot = added.last().map(|m| m.slot);
        st.msg = format!("{}: {}", kb(50), added.len());
        st.reload(slot, &mut delay_text);
    }
    if button_hit(ui, rect(452.0_f32, 457.0_f32, 86.0_f32, 26.0_f32), "export", &kb(53), BTN_LIGHT, TXT_BTN, 0.0_f32) && have {
        if let Some(m) = st.cur().cloned() {
            st.msg = hook::export(&m).display().to_string();
        }
    }

    // Recording delay section: drawn disabled (as in the reference) until a macro is selected.
    let p = ui.painter().clone();
    for (i, (label, y)) in [(517, 555.0_f32), (518, 590.0_f32), (519, 625.0_f32)].iter().enumerate() {
        let c = pos2(358.0_f32, *y);
        if have {
            let hit = ui.interact(Rect::from_center_size(c, vec2(90.0_f32, 26.0_f32)), ui.id().with(("delay_mode", i)), Sense::click());
            if hit.clicked() {
                st.delay_mode = i;
                let d = st.delay(&delay_text);
                if let Some(m) = st.cur() {
                    m.delay = d;
                }
                st.dirty = true;
            }
        }
        radio(&p, c, i == st.delay_mode, have);
        // The fixed-delay label stops before its value box; the other two may use the row.
        let max_w = if i == 2 { FIELD_X - 379.0_f32 - 8.0_f32 } else { 300.0_f32 };
        fit_text(&p, pos2(379.0_f32, *y), Align2::LEFT_CENTER, &kb(*label), max_w, 16.0_f32, if have { Color32::WHITE } else { TXT_OFF }, Backdrop::Bkg);
    }
    p.rect_stroke(rect(FIELD_X + 0.5_f32, 610.5_f32, 99.0_f32, 29.0_f32), 0.0_f32, Stroke::new(1.0_f32, Color32::from_gray(210)));
    ui.put(
        rect(FIELD_X + 5.0_f32, 610.0_f32, 92.0_f32, 30.0_f32),
        egui::TextEdit::singleline(&mut delay_text).frame(false).text_color(Color32::BLACK),
    );
    remember(ui, "delay", delay_text.clone());
    let p = ui.painter().clone();
    text(&p, pos2(FIELD_X + 108.0_f32, 624.0_f32), Align2::LEFT_CENTER, &kb(520), theme::semibold(16.0_f32), Color32::WHITE, Backdrop::Bkg);

    // Record / stop recording.
    let recording = st.rec.is_some();
    let (rl, rf, rc) = if recording { (kb(522), BTN_DARK, Color32::WHITE) } else { (kb(521), BTN_LIGHT, TXT_BTN) };
    if button_hit(ui, rect(352.0_f32, 662.0_f32, 156.0_f32, 26.0_f32), "record", &rl, rf, rc, -1.0_f32) && have && !s.frozen {
        if recording {
            st.rec = None;
        } else {
            let d = st.delay(&delay_text);
            if let Some(m) = st.cur() {
                m.delay = d;
            }
            st.rec = Some(Recorder::start());
            st.warned = false;
            st.msg.clear();
        }
    }

    // Right: recorded macro list.
    let p = ui.painter().clone();
    text(&p, pos2(783.0_f32, 134.0_f32), Align2::LEFT_CENTER, &kb(523), theme::semibold(16.0_f32), Color32::WHITE, Backdrop::Bkg);
    s.tint(&p, rect(780.0_f32, 150.0_f32, 370.0_f32, 490.0_f32), PANEL_ALPHA);
    let list_rect = rect(780.0_f32, 150.0_f32, 370.0_f32, 490.0_f32);
    let events: Vec<Event> = st.sel.and_then(|i| st.macros.get(i)).map(|m| m.events.clone()).unwrap_or_default();
    if ui.rect_contains_pointer(list_rect) {
        let dy = ui.input(|i| i.smooth_scroll_delta.y);
        if dy != 0.0 {
            let max = events.len().saturating_sub(EVENT_ROWS);
            st.top = if dy > 0.0 { st.top.saturating_sub(1) } else { (st.top + 1).min(max) };
        }
    }
    st.top = st.top.min(events.len().saturating_sub(EVENT_ROWS));
    for (row, i) in (st.top..events.len()).take(EVENT_ROWS).enumerate() {
        let r = rect(780.0_f32, 150.0_f32 + row as f32 * ROW_H, 370.0_f32, ROW_H);
        let resp = ui.interact(r, ui.id().with(("event", i)), Sense::click());
        if resp.clicked() {
            st.ev = Some(i);
        }
        let sel = st.ev == Some(i);
        if sel {
            p.rect_filled(r, 0.0_f32, theme::ACCENT);
        }
        let bd = if sel { Backdrop::flat(theme::ACCENT) } else { Backdrop::Panel(PANEL_ALPHA) };
        text(&p, pos2(r.min.x + 10.0_f32, r.center().y), Align2::LEFT_CENTER, &format!("{:>3}  {}", i + 1, hook::describe(&events[i])), theme::semibold(14.0_f32), Color32::WHITE, bd);
    }
    if have {
        let used = hook::used_bytes(&st.macros);
        let info = format!("{} / {} B", used, ek375::macros::MAX_USED);
        text(&p, pos2(783.0_f32, 700.0_f32), Align2::LEFT_CENTER, &info, theme::semibold(13.0_f32), Color32::from_gray(0xB4), Backdrop::Bkg);
    }
    if !st.msg.is_empty() {
        text(&p, pos2(352.0_f32, 705.0_f32), Align2::LEFT_CENTER, &st.msg, theme::semibold(13.0_f32), Color32::from_gray(0xB4), Backdrop::Bkg);
    }

    // Save: store the macro and queue the table of all saved macros (the original does both).
    if button_hit(ui, rect(1052.0_f32, 652.0_f32, 96.0_f32, 26.0_f32), "save", &kb(524), BTN_LIGHT, TXT_BTN, 0.0_f32) && have {
        st.rec = None;
        if let Some(m) = st.cur().cloned() {
            hook::save(&m);
        }
        let all = hook::list();
        st.msg = if hook::submit(&all) { String::new() } else { kb(562) };
        st.dirty = false;
    }

    // Record-list icons (delete, up, down).
    let spots = [pos2(1048.0_f32, 120.0_f32), pos2(1079.0_f32, 120.0_f32), pos2(1109.0_f32, 120.0_f32)];
    let sources = [DEL_PNG, UP_PNG, DOWN_PNG];
    let mut icon_click = None;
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
            if hit.clicked() {
                icon_click = Some(i);
            }
            icon.paint(ui.painter(), if s.hovered(&hit) { state::HOVER } else { 3 });
            // 512 "Xóa", 526 "Di chuyển lên", 527 "Di chuyển xuống".
            crate::widgets::tip::show(ui, s, &hit, &crate::strings::kb([512u32, 526, 527][i]));
        }
    });
    if let (Some(i), Some(e)) = (icon_click, st.ev) {
        if let Some(m) = st.cur() {
            if e < m.events.len() {
                match i {
                    0 => {
                        m.events.remove(e);
                        st.ev = if m.events.is_empty() { None } else { Some(e.min(m.events.len() - 1)) };
                    }
                    1 if e > 0 => {
                        m.events.swap(e, e - 1);
                        st.ev = Some(e - 1);
                    }
                    2 if e + 1 < m.events.len() => {
                        m.events.swap(e, e + 1);
                        st.ev = Some(e + 1);
                    }
                    _ => {}
                }
                st.dirty = true;
            }
        }
    }

    rename_window(ui.ctx(), &mut st, &mut delay_text);
    ui.ctx().data_mut(|d| d.insert_temp(sid, st));
}

fn rename_window(ctx: &egui::Context, st: &mut State, delay_text: &mut String) {
    let Some(mut text) = st.rename.take() else { return };
    let (mut ok, mut cancel) = (false, false);
    egui::Window::new("rename_macro").title_bar(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
        let r = ui.text_edit_singleline(&mut text);
        r.request_focus();
        ui.horizontal(|ui| {
            ok = ui.button(kb(524)).clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter));
            cancel = ui.button(kb(625)).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
        });
    });
    if ok {
        let new = hook::clean(&text);
        let taken = st.macros.iter().enumerate().any(|(i, m)| Some(i) != st.sel && m.name == new);
        if text.trim().is_empty() {
            st.msg = kb(530);
        } else if !taken {
            if let Some(m) = st.cur() {
                m.name = new;
                let m = m.clone();
                hook::save(&m);
                let slot = m.slot;
                st.reload(Some(slot), delay_text);
            }
        }
    } else if !cancel {
        st.rename = Some(text);
    }
}
