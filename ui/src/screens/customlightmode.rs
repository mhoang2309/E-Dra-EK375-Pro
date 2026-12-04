//! Custom Lighting Mode screen (reference: docs/ref-screens/06_customlightmode.png).
//! Also hosts [`editor`], the part shared with the Custom Lighting screen (07).
use crate::gditext;
use super::Shared;
use crate::strings::kb;
use crate::theme;
use crate::widgets::color_panel::{self, ColorPanel};
use crate::widgets::skin::{self, Backdrop};
use crate::widgets::keyboard;
use eframe::egui::{pos2, vec2, Align2, Color32, Id, Rect, Sense, Ui};

#[derive(Clone)]
pub(crate) struct Common {
    rgb: [u8; 3],
    marker: (f32, f32),
    show: bool,
    checks: [bool; 3],
}

impl Common {
    pub(crate) fn new() -> Self {
        Self { rgb: [255, 0, 0], marker: (494.0, 475.0), show: false, checks: [false; 3] }
    }
}

/// Everything the two custom-lighting screens share: restored toolbar background, profile
/// toolbar icons, select-all / number / WASD checkboxes, colour panel, reset / apply buttons.
/// `buttons_y` is the top of the Reset / Apply buttons.
pub(crate) fn editor(ui: &mut Ui, s: &mut Shared, id: Id, st: &mut Common, buttons_y: f32) {
    let p = ui.painter().clone();
    // The chrome paints its grey panel over y 60..719; the toolbar strip sits on the bare background.
    skin::restore_bkg(&p, &s.assets, Rect::from_min_max(pos2(71.0, 60.0), pos2(290.0, 95.0)));
    skin::profile_toolbar(ui, s, pos2(91.0, 65.0), Backdrop::Bkg);

    // Checkboxes (disabled look: no profile selected).
    let labels = [(kb(285), 400.0, 430.0), (kb(286), 530.0, 559.0), ("WASD".to_owned(), 630.0, 659.0)];
    for (i, (label, x, tx)) in labels.iter().enumerate() {
        let tl = pos2(*x, 96.0);
        let resp = ui.interact(Rect::from_min_size(tl, vec2(18.0, 18.0)), id.with(("chk", i)), Sense::click());
        if resp.clicked() {
            st.checks[i] = !st.checks[i];
        }
        let frame = if st.checks[i] { 7 } else { 3 };
        let tex = skin::sprite(ui.ctx(), &s.assets, "btn_checkbox", skin::skin!("btn_checkbox.png"), 18, frame, (tl.x as i32, tl.y as i32), Backdrop::Bkg);
        skin::paint(&p, &tex, tl);
        gditext::text(&p, pos2(*tx, 104.0), Align2::LEFT_CENTER, label, theme::semibold(16.0), Color32::from_gray(0x80), Backdrop::Bkg);
    }

    // Bottom panel with the colour block.
    s.tint(&p, color_panel::PANEL, 51);
    let mut cp = ColorPanel::new(st.rgb, pos2(st.marker.0, st.marker.1), st.show);
    color_panel::show(ui, s, &mut cp, 0.0);
    st.rgb = cp.wheel.rgb;
    st.marker = (cp.wheel.marker.x, cp.wheel.marker.y);
    st.show = cp.show_values;

    // Reset / Apply.
    for (i, label) in [kb(360), kb(60)].iter().enumerate() {
        let r = Rect::from_min_size(pos2(881.0 + 108.0 * i as f32, buttons_y), vec2(98.0, 28.0));
        let resp = ui.interact(r, id.with(("btn", i)), Sense::click());
        let fill = if s.hovered(&resp) { Color32::from_gray(0xEE) } else { Color32::from_gray(0xDB) };
        p.rect_filled(r, 3.0, Color32::from_gray(0x54));
        p.rect_filled(r.shrink(1.0), 2.0, fill);
        gditext::text(&p, r.center() - vec2(0.0, 1.0), Align2::CENTER_CENTER, label, theme::semibold(16.0), Color32::from_gray(0x80), Backdrop::flat(fill));
    }
}

pub fn show(ui: &mut Ui, s: &mut Shared) {
    let id = Id::new("screen_customlightmode");
    let mut st: Common = ui.ctx().data_mut(|d| d.get_temp::<Common>(id)).unwrap_or_else(Common::new);
    let _kbv = keyboard::show(ui, s);
    crate::widgets::key_colors::paint(ui, s, crate::widgets::key_colors::Legend::Grey(0));
    editor(ui, s, id, &mut st, 661.0);
    ui.ctx().data_mut(|d| d.insert_temp(id, st));
}
