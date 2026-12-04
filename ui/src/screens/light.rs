//! Light Effect screen (reference: docs/ref-screens/04_light.png): effect list on the left,
//! per-key colour preview on the keyboard, colour/brightness/speed/direction panel below.
use crate::gditext;
use super::Shared;
use crate::strings::kb;
use crate::theme::{self, ACCENT};
use crate::widgets::color_panel::{self, ColorPanel};
use crate::widgets::skin::{self, Backdrop};
use crate::widgets::{keyboard, radio_list, slider};
use eframe::egui::{pos2, vec2, Align2, Color32, Id, Rect, Sense, Ui};

#[derive(Clone)]
struct State {
    effect: usize,
    random: bool,
    color: ColorPanelState,
    brightness: f32,
    speed: f32,
    /// 0 left, 1 up, 2 right, 3 down
    dir: usize,
    sleep: usize,
}

#[derive(Clone)]
struct ColorPanelState {
    rgb: [u8; 3],
    marker: (f32, f32),
    show: bool,
}

impl State {
    fn new() -> Self {
        Self {
            effect: 10,
            random: true,
            color: ColorPanelState { rgb: [255, 0, 0], marker: (494.0, 495.0), show: true },
            brightness: 5.0,
            speed: 3.0,
            dir: 2,
            sleep: 1,
        }
    }
}

pub fn show(ui: &mut Ui, s: &mut Shared) {
    let id = Id::new("screen_light");
    let mut st: State = ui.ctx().data_mut(|d| d.get_temp::<State>(id)).unwrap_or_else(State::new);
    let kbv = keyboard::show(ui, s);
    let _ = &kbv;
    // Static preview per effect. Only the effects whose picture is known without the firmware
    // are drawn: LED Off (219, all unlit) and Static (200) with a fixed colour (colour x
    // brightness/5). A live feed (KeyboardWidget::set_key_colors) or any other effect keeps the
    // rolling snapshot of the reference screenshot.
    use crate::widgets::key_colors::{self, KeyboardWidget, Legend};
    if KeyboardWidget::key_colors().is_some() {
        key_colors::paint(ui, s, Legend::Effect);
    } else if st.effect == 19 {
        key_colors::paint(ui, s, Legend::Grey(0));
    } else if st.effect == 0 && !st.random {
        let k = st.brightness.clamp(0.0, 5.0) / 5.0;
        let c = st.color.rgb.map(|v| (v as f32 * k).round() as u8);
        key_colors::paint_colors(ui, s, &[c; 81]);
    } else {
        key_colors::paint(ui, s, Legend::Effect);
    }

    // Bottom panel.
    s.tint(ui.painter(), color_panel::PANEL, 51);
    let mut cp = ColorPanel::new(st.color.rgb, pos2(st.color.marker.0, st.color.marker.1), st.color.show);
    color_panel::show(ui, s, &mut cp, 20.0);
    st.color = ColorPanelState { rgb: cp.wheel.rgb, marker: (cp.wheel.marker.x, cp.wheel.marker.y), show: cp.show_values };

    // Effect list (ids 200..=219).
    let items: Vec<String> = (200..220).map(kb).collect();
    radio_list::list(ui, s, id.with("list"), pos2(71.0, 60.0), 219.0, &items, &mut st.effect, Color32::from_gray(0x34));

    let p = ui.painter().clone();
    let bd = Backdrop::Panel(51);
    // Random colour label + switch.
    gditext::text(&p, pos2(583.0, 474.0), Align2::LEFT_CENTER, kb(260), theme::semibold(16.0), Color32::WHITE, bd);
    let sw_pos = pos2(701.0, 462.0);
    let r = ui.interact(Rect::from_min_size(sw_pos, vec2(44.0, 26.0)), id.with("random"), Sense::click());
    if r.clicked() {
        st.random = !st.random;
    }
    let (name, bytes): (&str, &[u8]) = if st.random { ("sw_on", skin::skin!("img_switch_on.png")) } else { ("sw_off", skin::skin!("img_switch_off.png")) };
    let tex = skin::sprite(ui.ctx(), &s.assets, name, bytes, 44, 0, (sw_pos.x as i32, sw_pos.y as i32), bd);
    skin::paint(&p, &tex, sw_pos);

    // Brightness / speed.
    gditext::text(&p, pos2(903.0, 469.0), Align2::LEFT_CENTER, kb(262), theme::semibold(16.0), Color32::WHITE, bd);
    slider::show(ui, s, id.with("bright"), 903.0, 489.0, 213.0, 199.0, 0.0, 5.0, &mut st.brightness, bd);
    gditext::text(&p, pos2(1010.0, 509.0), Align2::CENTER_CENTER, format!("{}", st.brightness as i32), theme::semibold(16.0), Color32::WHITE, bd);
    gditext::text(&p, pos2(903.0, 529.0), Align2::LEFT_CENTER, kb(263), theme::semibold(16.0), Color32::WHITE, bd);
    slider::show(ui, s, id.with("speed"), 903.0, 549.0, 213.0, 199.0, 0.0, 5.0, &mut st.speed, bd);
    gditext::text(&p, pos2(1010.0, 569.0), Align2::CENTER_CENTER, format!("{}", st.speed as i32), theme::semibold(16.0), Color32::WHITE, bd);

    // Direction arrows (file names are mirrored in the skin: `right` holds the left arrow).
    gditext::text(&p, pos2(903.0, 589.0), Align2::LEFT_CENTER, kb(284), theme::semibold(16.0), Color32::WHITE, bd);
    let arrows: [(&str, &[u8], (f32, f32)); 4] = [
        ("dir_l", skin::skin!("img_direction_right.png"), (945.0, 635.0)),
        ("dir_u", skin::skin!("img_direction_top.png"), (1010.0, 615.0)),
        ("dir_r", skin::skin!("img_direction_left.png"), (1075.0, 635.0)),
        ("dir_d", skin::skin!("img_direction_bottom.png"), (1010.0, 655.0)),
    ];
    for (i, (name, bytes, c)) in arrows.iter().enumerate() {
        let tl = pos2(c.0 - 15.0, c.1 - 15.0);
        let resp = ui.interact(Rect::from_min_size(tl, vec2(30.0, 30.0)), id.with(("dir", i)), Sense::click());
        if resp.clicked() {
            st.dir = i;
        }
        let frame = if st.dir == i { 4 } else if s.hovered(&resp) { 1 } else { 0 };
        let tex = skin::sprite(ui.ctx(), &s.assets, name, bytes, 30, frame, (tl.x as i32, tl.y as i32), bd);
        skin::paint(&p, &tex, tl);
    }

    // Sleep time.
    gditext::text(&p, pos2(583.0, 652.0), Align2::LEFT_CENTER, kb(269), theme::semibold(16.0), Color32::WHITE, bd);
    let centers = [pos2(590.0, 678.0), pos2(680.0, 678.0), pos2(770.0, 678.0), pos2(860.0, 678.0)];
    let labels: Vec<String> = (270..274).map(kb).collect();
    radio_list::group(ui, s, id.with("sleep"), &centers, &labels, 24.0, &mut st.sleep, bd);
    let _ = ACCENT;

    ui.ctx().data_mut(|d| d.insert_temp(id, st));
}



