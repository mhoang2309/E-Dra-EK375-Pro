//! Light Effect screen (reference: docs/ref-screens/04_light.png): effect list on the left,
//! per-key colour preview on the keyboard, colour/brightness/speed/direction panel below.
//!
//! Like the original, every effect owns its own row of settings (`t_light_data`), and the
//! controls the original hides for an effect (`0x42CA40`) are not drawn. Every change builds an
//! `EffectConfig` (command `0x13`, `ek375::lighting`) and hands it to
//! `device_hook_lighting::submit`; the sleep radios submit `Request::Sleep` (`0x17`).
use super::device_hook_lighting::{self, Request};
use super::Shared;
use crate::gditext;
use crate::strings::kb;
use crate::theme::{self, ACCENT};
use crate::widgets::color_panel::{self, ColorPanel};
use crate::widgets::skin::{self, Backdrop};
use crate::widgets::{keyboard, radio_list, slider};
use ek375::lighting::{self, Direction, EffectConfig, SleepTime, EFFECTS};
use eframe::egui::{pos2, vec2, Align2, Color32, Id, Rect, Sense, Ui};

/// One `t_light_data` row as edited on screen.
#[derive(Clone)]
struct Row {
    random: bool,
    color: ColorPanelState,
    brightness: f32,
    speed: f32,
    /// 0 left, 1 up, 2 right, 3 down (screen position, see `Direction::from_ui_index`)
    dir: usize,
}

#[derive(Clone)]
struct State {
    effect: usize,
    rows: Vec<Row>,
    sleep: usize,
    last_sent: Option<EffectConfig>,
    /// Pass number of the last frame this screen was drawn (to detect a fresh tab entry).
    last_pass: u64,
}

#[derive(Clone)]
struct ColorPanelState {
    rgb: [u8; 3],
    marker: (f32, f32),
    show: bool,
}

impl State {
    fn new() -> Self {
        let rows = EFFECTS
            .iter()
            .map(|e| {
                let d = EffectConfig::new(*e);
                Row {
                    random: d.random_color,
                    color: ColorPanelState { rgb: d.rgb, marker: (494.0, 495.0), show: true },
                    brightness: d.brightness as f32,
                    speed: d.speed as f32,
                    dir: d.direction.ui_index(),
                }
            })
            .collect();
        // Initial selection of the reference screenshot: "Rolling", sleep after 1 minute.
        // Sleep time comes from the shared 0x17 record (default 1 = "1 min", also the reference).
        Self { effect: 10, rows, sleep: crate::live::settings().sleep_light as usize, last_sent: None, last_pass: 0 }
    }

    /// The request for the selected effect (what the original packs in `0x42D290`).
    fn lighting_request(&self) -> EffectConfig {
        let row = &self.rows[self.effect];
        EffectConfig {
            effect: EFFECTS[self.effect],
            random_color: row.random,
            rgb: row.color.rgb,
            brightness: (row.brightness.round() as i32).clamp(0, lighting::LEVEL_MAX as i32) as u8,
            speed: (row.speed.round() as i32).clamp(0, lighting::LEVEL_MAX as i32) as u8,
            direction: Direction::from_ui_index(row.dir).unwrap_or(Direction::Right),
        }
    }
}

pub fn show(ui: &mut Ui, s: &mut Shared) {
    let id = Id::new("screen_light");
    let mut st: State = ui.ctx().data_mut(|d| d.get_temp::<State>(id)).unwrap_or_else(State::new);
    // Entering the tab (it was not drawn last frame) re-applies the selected effect: per-key
    // uploads on screens 06/07/08 (0x20 live, 0x23 + custom selector 0x80) leave the keyboard
    // in a custom mode that only a 0x13 effect write leaves.
    let pass = ui.ctx().cumulative_pass_nr();
    if st.last_pass + 1 < pass {
        st.last_sent = None;
    }
    st.last_pass = pass;
    let kbv = keyboard::show(ui, s);
    let _ = &kbv;
    let cfg = st.lighting_request();
    let eff = cfg.effect;
    // Static preview per effect. Only the effects whose picture is known without the firmware
    // are drawn: LED Off (all unlit) and Static with a fixed colour (colour x brightness/5). A
    // live feed (KeyboardWidget::set_key_colors) or any other effect keeps the rolling snapshot
    // of the reference screenshot.
    use crate::widgets::key_colors::{self, KeyboardWidget, Legend};
    if KeyboardWidget::key_colors().is_some() {
        key_colors::paint(ui, s, Legend::Effect);
    } else if eff == lighting::Effect::LedOff {
        key_colors::paint(ui, s, Legend::Grey(0));
    } else if eff == lighting::Effect::Static && !cfg.random_color {
        let k = cfg.brightness as f32 / 5.0;
        let c = cfg.rgb.map(|v| (v as f32 * k).round() as u8);
        key_colors::paint_colors(ui, s, &[c; 81]);
    } else {
        key_colors::paint(ui, s, Legend::Effect);
    }

    // Bottom panel.
    s.tint(ui.painter(), color_panel::PANEL, 51);
    let prev_effect = st.effect;
    let mut sleep_changed = false;
    {
        let row = &mut st.rows[prev_effect];
        if eff.uses_color() {
            let mut cp = ColorPanel::new(
                row.color.rgb,
                pos2(row.color.marker.0, row.color.marker.1),
                row.color.show,
            );
            color_panel::show(ui, s, &mut cp, 20.0);
            row.color = ColorPanelState {
                rgb: cp.wheel.rgb,
                marker: (cp.wheel.marker.x, cp.wheel.marker.y),
                show: cp.show_values,
            };
        }
    }

    // Effect list (ids 200..=219, list order = `ek375::lighting::EFFECTS`).
    let items: Vec<String> = EFFECTS.iter().map(|e| kb(e.string_id() as u32)).collect();
    radio_list::list(ui, s, id.with("list"), pos2(71.0, 60.0), 219.0, &items, &mut st.effect, Color32::from_gray(0x34));

    // The selection may have changed above: draw the panel for the (new) effect's own row.
    let eff = EFFECTS[st.effect];
    let p = ui.painter().clone();
    let bd = Backdrop::Panel(51);
    let row = &mut st.rows[st.effect];

    // Random colour label + switch.
    if eff.uses_color() {
        let lw = gditext::text(&p, pos2(583.0, 474.0), Align2::LEFT_CENTER, kb(260), theme::semibold(16.0), Color32::WHITE, bd).width();
        // The switch follows the label (the original's x = 701 covered the end of it).
        let sw_pos = pos2((583.0 + lw + 8.0).max(701.0).round(), 462.0);
        let r = ui.interact(Rect::from_min_size(sw_pos, vec2(44.0, 26.0)), id.with("random"), Sense::click());
        if r.clicked() {
            row.random = !row.random;
        }
        let (name, bytes): (&str, &[u8]) = if row.random { ("sw_on", skin::skin!("img_switch_on.png")) } else { ("sw_off", skin::skin!("img_switch_off.png")) };
        let tex = skin::sprite(ui.ctx(), &s.assets, name, bytes, 44, 0, (sw_pos.x as i32, sw_pos.y as i32), bd);
        skin::paint(&p, &tex, sw_pos);
    }

    // Brightness / speed (0..=5).
    if eff.uses_brightness() {
        gditext::text_fit(&p, pos2(903.0, 469.0), Align2::LEFT_CENTER, kb(262), theme::semibold(16.0), 280.0, Color32::WHITE, bd);
        slider::show(ui, s, id.with("bright"), 903.0, 489.0, 213.0, 199.0, 0.0, 5.0, &mut row.brightness, bd);
        gditext::text(&p, pos2(1010.0, 509.0), Align2::CENTER_CENTER, format!("{}", row.brightness as i32), theme::semibold(16.0), Color32::WHITE, bd);
    }
    if eff.uses_speed() {
        gditext::text_fit(&p, pos2(903.0, 529.0), Align2::LEFT_CENTER, kb(263), theme::semibold(16.0), 280.0, Color32::WHITE, bd);
        slider::show(ui, s, id.with("speed"), 903.0, 549.0, 213.0, 199.0, 0.0, 5.0, &mut row.speed, bd);
        gditext::text(&p, pos2(1010.0, 569.0), Align2::CENTER_CENTER, format!("{}", row.speed as i32), theme::semibold(16.0), Color32::WHITE, bd);
    }

    // Direction arrows (file names are mirrored in the skin: `right` holds the left arrow). Only
    // the two directions the effect supports are shown (Scrolling: up/down; Rolling, Flowing,
    // Tilt: left/right).
    if eff.uses_direction() {
        gditext::text(&p, pos2(903.0, 589.0), Align2::LEFT_CENTER, kb(284), theme::semibold(16.0), Color32::WHITE, bd);
        let arrows: [(&str, &[u8], (f32, f32)); 4] = [
            ("dir_l", skin::skin!("img_direction_right.png"), (945.0, 635.0)),
            ("dir_u", skin::skin!("img_direction_top.png"), (1010.0, 615.0)),
            ("dir_r", skin::skin!("img_direction_left.png"), (1075.0, 635.0)),
            ("dir_d", skin::skin!("img_direction_bottom.png"), (1010.0, 655.0)),
        ];
        let allowed = eff.directions();
        if !allowed.iter().any(|d| d.ui_index() == row.dir) {
            row.dir = eff.default_direction().ui_index();
        }
        for (i, (name, bytes, c)) in arrows.iter().enumerate() {
            if !allowed.iter().any(|d| d.ui_index() == i) {
                continue;
            }
            let tl = pos2(c.0 - 15.0, c.1 - 15.0);
            let resp = ui.interact(Rect::from_min_size(tl, vec2(30.0, 30.0)), id.with(("dir", i)), Sense::click());
            if resp.clicked() {
                row.dir = i;
            }
            let frame = if row.dir == i { 4 } else if s.hovered(&resp) { 1 } else { 0 };
            let tex = skin::sprite(ui.ctx(), &s.assets, name, bytes, 30, frame, (tl.x as i32, tl.y as i32), bd);
            skin::paint(&p, &tex, tl);
        }
    }

    // Sleep time (a global setting, sent with 0x17).
    gditext::text(&p, pos2(583.0, 652.0), Align2::LEFT_CENTER, kb(269), theme::semibold(16.0), Color32::WHITE, bd);
    let centers = [pos2(590.0, 678.0), pos2(680.0, 678.0), pos2(770.0, 678.0), pos2(860.0, 678.0)];
    let labels: Vec<String> = (270..274).map(kb).collect();
    let sleep_before = st.sleep;
    radio_list::group(ui, s, id.with("sleep"), &centers, &labels, 24.0, &mut st.sleep, bd);
    if st.sleep != sleep_before {
        sleep_changed = true;
    }
    let _ = ACCENT;

    // Every change of the effect settings enqueues a 0x13 write in the original (task 5); a
    // tab entry (see above) counts as a change.
    // The hook coalesces slider drags (at most one command per 150 ms, latest value wins).
    let req = st.lighting_request();
    if st.last_sent != Some(req) {
        st.last_sent = Some(req);
        device_hook_lighting::submit(&Request::Effect(req));
    }
    device_hook_lighting::tick(ui.ctx());
    if sleep_changed {
        if let Some(sleep) = SleepTime::from_index(st.sleep) {
            device_hook_lighting::submit(&Request::Sleep(sleep));
        }
    }

    ui.ctx().data_mut(|d| d.insert_temp(id, st));
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{self, Event, PointerButton, Pos2, RawInput};

    fn frame(ctx: &egui::Context, shared: &mut Shared, events: Vec<Event>) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 720.0))),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| show(ui, shared));
        });
    }

    fn click(ctx: &egui::Context, shared: &mut Shared, at: Pos2) {
        frame(ctx, shared, vec![Event::PointerMoved(at)]);
        frame(ctx, shared, vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers: Default::default() }]);
        frame(ctx, shared, vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: Default::default() }]);
        frame(ctx, shared, vec![]);
    }

    fn state(ctx: &egui::Context) -> State {
        ctx.data_mut(|d| d.get_temp::<State>(Id::new("screen_light"))).unwrap()
    }

    /// Rolling is the initial selection; its arrows must flip record byte 11 (0 right, 1 left).
    #[test]
    fn rolling_arrows_change_direction_byte() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let mut shared = Shared::new(&ctx, false);
        frame(&ctx, &mut shared, vec![]);
        let st = state(&ctx);
        assert_eq!(EFFECTS[st.effect], lighting::Effect::Rolling);
        assert_eq!(st.lighting_request().data().unwrap()[11], 0);
        click(&ctx, &mut shared, pos2(945.0, 635.0)); // left arrow
        let st = state(&ctx);
        assert_eq!(st.last_sent.map(|c| c.data().unwrap()[11]), Some(1), "left arrow -> byte 11 = 1");
        click(&ctx, &mut shared, pos2(1075.0, 635.0)); // right arrow
        let st = state(&ctx);
        assert_eq!(st.last_sent.map(|c| c.data().unwrap()[11]), Some(0), "right arrow -> byte 11 = 0");
    }
}
