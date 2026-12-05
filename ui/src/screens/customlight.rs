//! Custom Lighting screen (reference: docs/ref-screens/07_customlight.png): the editor of
//! screen 06 plus a lighting-mode list on the left and a random-colour switch / speed slider.
//!
//! The effects run in software like the original (`ek375::customfx`, mui.dll `CustomLightMode`):
//! a click on the mode list gives the selected keys that mode and the random switch's state,
//! painting gives them the colour and the switch's state, the speed slider sets the update
//! interval, and every frame period the effect advances once and the resulting colours go to
//! the keyboard as a `0x20` per-key frame (the original's idle loop `0x437580`).
//!
//! One difference: in the original a freshly painted key stays dark (mode 0) until a mode is
//! picked; here a painted key that has no mode takes the mode selected in the list.
use super::customlightmode::{self, Common};
use super::{device_hook_perkey, Shared};
use crate::gditext;
use crate::strings::kb;
use crate::theme;
use crate::widgets::skin::{self, Backdrop};
use crate::widgets::{keyboard, radio_list, slider};
use eframe::egui::{pos2, vec2, Align2, Color32, Id, Rect, Sense, Ui};
use ek375::customfx::{Engine, LIST_MODES};
use ek375::perkey::{Action, KeyColors, Kind, KEY_COUNT};
use std::time::{Duration, Instant};

/// One pass of the original's idle loop: `UpdateLightEffect` + one `0x20` frame (~78 ms measured
/// on the hid.dll proxy capture).
pub(crate) const FRAME: Duration = Duration::from_millis(78);

#[derive(Clone)]
struct State {
    common: Common,
    mode: usize,
    random: bool,
    speed: f32,
    fx: Engine,
    /// `common.colors` as last synced into `fx`.
    synced: KeyColors,
    /// Time of the last effect tick.
    last: Option<Instant>,
    /// Last frame queued to the keyboard.
    sent: Option<KeyColors>,
    /// A mode was picked: from then on the switch follows the mode (it shows on entry, as in
    /// the original, until the list notifies a change).
    touched: bool,
}

/// Paint (or clear) one key of the effect state.
fn paint_key(fx: &mut Engine, k: usize, rgb: Option<[u8; 3]>, random: bool, list_mode: u8) {
    let key = &mut fx.keys[k];
    match rgb {
        Some(c) if c != [0, 0, 0] => {
            key.rgb = c;
            key.random = random;
            if key.mode == 0 {
                key.mode = list_mode;
            }
        }
        _ => {
            key.rgb = [0, 0, 0];
            key.mode = 0;
        }
    }
}

pub fn show(ui: &mut Ui, s: &mut Shared) {
    let id = Id::new("screen_customlight");
    let mut st: State = ui.ctx().data_mut(|d| d.get_temp::<State>(id)).unwrap_or_else(|| State {
        common: Common::new(Kind::PerKey),
        mode: 0,
        random: false,
        speed: 15.0,
        fx: Engine::new(),
        synced: [None; KEY_COUNT],
        last: None,
        sent: None,
        touched: false,
    });
    let view = keyboard::show(ui, s);
    customlightmode::canvas(ui, s, &mut st.common, &view);
    customlightmode::editor(ui, s, id, &mut st.common, 671.0);
    let p = ui.painter().clone();
    let bd = Backdrop::Panel(51);

    // Mode list (ids 200, 203..=211) under its header; a 5px strip of bare background above it.
    skin::restore_bkg(&p, &s.assets, Rect::from_min_max(pos2(71.0, 355.0), pos2(290.0, 360.0)));
    gditext::text(&p, pos2(74.0, 374.0), Align2::LEFT_CENTER, &kb(30), theme::regular(16.0), Color32::WHITE, Backdrop::Bkg);
    let items: Vec<String> = [200u32, 203, 204, 205, 206, 207, 208, 209, 210, 211].iter().map(|&i| kb(i)).collect();
    let picked = radio_list::list_click(ui, s, id.with("modes"), pos2(71.0, 390.0), 219.0, &items, &mut st.mode, Color32::from_gray(0x33));

    // Random colour switch: like the original (list notification 0x8E -> 0x428360) it only
    // shows for Breath, and changing the mode turns it on. Its click (control 0x99) applies
    // straight to the selected breath keys here (the original waits for Apply).
    if picked.is_some() {
        st.random = true;
        st.touched = true;
    }
    let mut toggled = false;
    if !st.touched || LIST_MODES[st.mode] == 7 {
        let lw = gditext::text(&p, pos2(583.0, 455.0), Align2::LEFT_CENTER, &kb(260), theme::semibold(15.0), Color32::WHITE, bd).width();
        // The switch follows the label (the original's x = 670 cut "màu ngẫu nhiên" off).
        let sw = pos2((583.0 + lw + 8.0).max(670.0).round(), 440.0);
        #[cfg(test)]
        tests::SWITCH_AT.with(|c| c.set(sw + vec2(22.0, 13.0)));
        let r = ui.interact(Rect::from_min_size(sw, vec2(44.0, 26.0)), id.with("random"), Sense::click());
        if r.clicked() {
            st.random = !st.random;
            toggled = true;
        }
        let (name, bytes): (&str, &[u8]) = if st.random { ("sw_on", skin::skin!("img_switch_on.png")) } else { ("sw_off", skin::skin!("img_switch_off.png")) };
        let tex = skin::sprite(ui.ctx(), &s.assets, name, bytes, 44, 0, (sw.x as i32, sw.y as i32), bd);
        skin::paint(&p, &tex, sw);
    }
    // Speed.
    gditext::text(&p, pos2(583.0, 614.0), Align2::LEFT_CENTER, &kb(263), theme::semibold(16.0), Color32::WHITE, bd);
    slider::show(ui, s, id.with("speed"), 584.0, 634.0, 286.0, 270.0, 0.0, 15.0, &mut st.speed, bd);
    gditext::text(&p, pos2(727.0, 654.0), Align2::CENTER_CENTER, &format!("{}", st.speed as i32), theme::semibold(16.0), Color32::WHITE, bd);

    update_effects(ui, &mut st, picked, toggled);
    ui.ctx().data_mut(|d| d.insert_temp(id, st));
}

/// Feed this frame's edits into the effect state, advance it on the frame clock and queue the
/// resulting `0x20` frame when it changed.
fn update_effects(ui: &Ui, st: &mut State, picked: Option<usize>, toggled: bool) {
    let list_mode = LIST_MODES[st.mode.min(LIST_MODES.len() - 1)];
    let c = &mut st.common;
    let painted = c.painted && !c.reset;
    if c.reset {
        c.reset = false;
        st.fx.reset();
    } else if c.painted {
        c.painted = false;
        for k in (0..KEY_COUNT).filter(|&k| c.sel[k]) {
            paint_key(&mut st.fx, k, c.colors[k], st.random, list_mode);
        }
    }
    // Colours changed some other way (profile picked / created / imported).
    for k in 0..KEY_COUNT {
        if c.colors[k] != st.synced[k] && !(painted && c.sel[k]) {
            let random = st.fx.keys[k].random;
            paint_key(&mut st.fx, k, c.colors[k], random, list_mode);
        }
    }
    st.synced = c.colors;
    // A mode click or Apply (control 0xB8 -> 0x429A40): the list mode and the switch state go to
    // the selected keys.
    if picked.is_some() || c.applied {
        st.fx.set_mode(&c.sel, list_mode, st.random);
    }
    c.applied = false;
    if toggled {
        // The selected breath keys, or every breath key when none of them is selected.
        let mut breath: Vec<usize> = (0..KEY_COUNT).filter(|&k| c.sel[k] && st.fx.keys[k].mode == 7).collect();
        if breath.is_empty() {
            breath = (0..KEY_COUNT).filter(|&k| st.fx.keys[k].mode == 7).collect();
        }
        for k in breath {
            st.fx.keys[k].random = st.random;
            // Random off: back to the painted colour, or the colour panel's colour for a key
            // that was never painted (it would otherwise keep its last column colour).
            if !st.random {
                let rgb = c.colors[k].unwrap_or(c.rgb);
                st.fx.keys[k].rgb = rgb;
                c.colors[k] = Some(rgb);
            }
        }
        st.synced = c.colors;
    }
    st.fx.set_speed(st.speed.round().clamp(0.0, 15.0) as u8);

    let now = Instant::now();
    let last = st.last.get_or_insert(now);
    let mut n = 0;
    while now.duration_since(*last) >= FRAME && n < 4 {
        *last += FRAME;
        st.fx.tick();
        n += 1;
    }
    if now.duration_since(*last) >= FRAME {
        *last = now;
    }
    let frame = st.fx.frame();
    c.shown = Some(frame);
    if st.sent != Some(frame) {
        st.sent = Some(frame);
        device_hook_perkey::submit(&c.request(Action::Live));
    }
    background::publish(&st.fx, st.sent, c.request(Action::Live).kind);
    if st.fx.animated() {
        ui.ctx().request_repaint_after(FRAME.saturating_sub(now.duration_since(*last)));
    }
}

/// Keeps the effect running while the window is hidden in the tray (a hidden window gets no
/// frames): every frame of this screen publishes the effect state, and a worker advances the
/// last published state on the frame clock once the window is hidden with this screen on show.
mod background {
    use super::{device_hook_perkey, FRAME};
    use ek375::customfx::Engine;
    use ek375::perkey::{Action, KeyColors, Kind, Request};
    use std::sync::{Mutex, Once};
    use std::time::{Duration, Instant};

    /// Longer than the slowest frame of the screen (one effect period).
    const STALE: Duration = Duration::from_millis(300);

    struct Snapshot {
        fx: Engine,
        sent: Option<KeyColors>,
        kind: Kind,
        seen: Instant,
    }

    static LAST: Mutex<Option<Snapshot>> = Mutex::new(None);
    static WORKER: Once = Once::new();

    pub(super) fn publish(fx: &Engine, sent: Option<KeyColors>, kind: Kind) {
        *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some(Snapshot { fx: fx.clone(), sent, kind, seen: Instant::now() });
        WORKER.call_once(|| {
            std::thread::Builder::new().name("customlight-bg".into()).spawn(run).ok();
        });
    }

    fn run() {
        loop {
            std::thread::sleep(FRAME);
            let mut g = LAST.lock().unwrap_or_else(|e| e.into_inner());
            let Some(s) = g.as_mut() else { continue };
            if !crate::tray::kept_alive(s.seen, STALE) || !s.fx.animated() {
                continue;
            }
            s.fx.tick();
            let frame = s.fx.frame();
            if s.sent != Some(frame) {
                s.sent = Some(frame);
                device_hook_perkey::submit(&Request { kind: s.kind, action: Action::Live, colors: frame });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{self, Event, PointerButton, Pos2, RawInput};

    thread_local! {
        /// Centre of the random-colour switch as last drawn (it follows its label).
        pub static SWITCH_AT: std::cell::Cell<Pos2> = const { std::cell::Cell::new(Pos2::ZERO) };
    }

    fn frame(ctx: &egui::Context, shared: &mut Shared, events: Vec<Event>) {
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 720.0))), events, ..Default::default() };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| show(ui, shared));
        });
    }

    fn click(ctx: &egui::Context, shared: &mut Shared, p: Pos2) {
        frame(ctx, shared, vec![Event::PointerMoved(p)]);
        frame(ctx, shared, vec![Event::PointerButton { pos: p, button: PointerButton::Primary, pressed: true, modifiers: Default::default() }]);
        frame(ctx, shared, vec![Event::PointerButton { pos: p, button: PointerButton::Primary, pressed: false, modifiers: Default::default() }]);
    }

    fn state(ctx: &egui::Context) -> State {
        ctx.data_mut(|d| d.get_temp::<State>(Id::new("screen_customlight"))).unwrap()
    }

    #[test]
    fn mode_click_applies_the_mode_to_selected_keys_and_the_frame_animates() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let mut shared = Shared::new(&ctx, false);
        frame(&ctx, &mut shared, vec![]);
        // Select all (checkbox), then "Phổ" (spectrum, list row 5).
        click(&ctx, &mut shared, pos2(409.0, 105.0));
        assert!(state(&ctx).common.sel.iter().all(|&s| s));
        click(&ctx, &mut shared, pos2(150.0, 390.0 + 5.0 * 30.0 + 15.0));
        let st = state(&ctx);
        assert_eq!(st.mode, 5);
        assert!(st.fx.keys.iter().all(|k| k.mode == 8));
        let a = st.common.shown.unwrap();
        assert!(a.iter().all(|c| c.is_some()));
        std::thread::sleep(FRAME * 2);
        frame(&ctx, &mut shared, vec![]);
        assert_ne!(state(&ctx).common.shown.unwrap(), a, "spectrum advances on the frame clock");
    }

    #[test]
    fn random_switch_only_shows_for_breath_and_recolours_breath_keys() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let mut shared = Shared::new(&ctx, false);
        frame(&ctx, &mut shared, vec![]);
        click(&ctx, &mut shared, pos2(409.0, 105.0));
        // Spectrum: switch hidden, clicking its spot does nothing.
        click(&ctx, &mut shared, pos2(150.0, 390.0 + 5.0 * 30.0 + 15.0));
        assert!(state(&ctx).random);
        click(&ctx, &mut shared, SWITCH_AT.with(|c| c.get()));
        assert!(state(&ctx).random);
        // Breath (row 4): switch on, keys take the column colours.
        click(&ctx, &mut shared, pos2(150.0, 390.0 + 4.0 * 30.0 + 15.0));
        std::thread::sleep(FRAME * 2);
        frame(&ctx, &mut shared, vec![]);
        let st = state(&ctx);
        assert!(st.fx.keys.iter().all(|k| k.mode == 7 && k.random));
        let esc = st.fx.keys[0].rgb;
        assert_eq!(esc, [0, 190, 94]);
        // Switch off: the flag goes off on the selected breath keys.
        click(&ctx, &mut shared, SWITCH_AT.with(|c| c.get()));
        let st = state(&ctx);
        assert!(!st.random && st.fx.keys.iter().all(|k| !k.random));
        // Never painted: they take the colour panel's colour (red) instead of the column colours.
        assert!(st.fx.keys.iter().all(|k| k.rgb == [255, 0, 0]));
    }
}