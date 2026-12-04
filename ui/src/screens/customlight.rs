//! Custom Lighting screen (reference: docs/ref-screens/07_customlight.png): the editor of
//! screen 06 plus a lighting-mode list on the left and a random-colour switch / speed slider.
use super::customlightmode::{self, Common};
use super::Shared;
use crate::gditext;
use crate::strings::kb;
use crate::theme;
use crate::widgets::skin::{self, Backdrop};
use crate::widgets::{keyboard, radio_list, slider};
use eframe::egui::{pos2, vec2, Align2, Color32, Id, Rect, Sense, Ui};

#[derive(Clone)]
struct State {
    common: Common,
    mode: usize,
    random: bool,
    speed: f32,
}

pub fn show(ui: &mut Ui, s: &mut Shared) {
    let id = Id::new("screen_customlight");
    let mut st: State = ui
        .ctx()
        .data_mut(|d| d.get_temp::<State>(id))
        .unwrap_or_else(|| State { common: Common::new(), mode: 0, random: false, speed: 15.0 });
    let _kbv = keyboard::show(ui, s);
    crate::widgets::key_colors::paint(ui, s, crate::widgets::key_colors::Legend::Grey(0));
    customlightmode::editor(ui, s, id, &mut st.common, 671.0);
    let p = ui.painter().clone();
    let bd = Backdrop::Panel(51);

    // Mode list (ids 200, 203..=211) under its header; a 5px strip of bare background above it.
    skin::restore_bkg(&p, &s.assets, Rect::from_min_max(pos2(71.0, 355.0), pos2(290.0, 360.0)));
    gditext::text(&p, pos2(74.0, 374.0), Align2::LEFT_CENTER, &kb(30), theme::regular(16.0), Color32::WHITE, Backdrop::Bkg);
    let items: Vec<String> = [200u32, 203, 204, 205, 206, 207, 208, 209, 210, 211].iter().map(|&i| kb(i)).collect();
    radio_list::list(ui, s, id.with("modes"), pos2(71.0, 390.0), 219.0, &items, &mut st.mode, Color32::from_gray(0x33));

    // Random colour switch (off).
    gditext::text(&p, pos2(583.0, 455.0), Align2::LEFT_CENTER, &kb(260), theme::semibold(15.0), Color32::WHITE, bd);
    let sw = pos2(670.0, 440.0);
    let r = ui.interact(Rect::from_min_size(sw, vec2(44.0, 26.0)), id.with("random"), Sense::click());
    if r.clicked() {
        st.random = !st.random;
    }
    let (name, bytes): (&str, &[u8]) = if st.random { ("sw_on", skin::skin!("img_switch_on.png")) } else { ("sw_off", skin::skin!("img_switch_off.png")) };
    let tex = skin::sprite(ui.ctx(), &s.assets, name, bytes, 44, 0, (sw.x as i32, sw.y as i32), bd);
    skin::paint(&p, &tex, sw);

    // Speed.
    gditext::text(&p, pos2(583.0, 614.0), Align2::LEFT_CENTER, &kb(263), theme::semibold(16.0), Color32::WHITE, bd);
    slider::show(ui, s, id.with("speed"), 584.0, 634.0, 286.0, 270.0, 0.0, 15.0, &mut st.speed, bd);
    gditext::text(&p, pos2(727.0, 654.0), Align2::CENTER_CENTER, &format!("{}", st.speed as i32), theme::semibold(16.0), Color32::WHITE, bd);

    ui.ctx().data_mut(|d| d.insert_temp(id, st));
}


