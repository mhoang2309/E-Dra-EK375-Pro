//! Start screen (reference: docs/ref-screens/00_splash.png): big logo, centred
//! title, window buttons, centred keyboard render, version and copyright.
//! Clicking the keyboard enters the main view.
use crate::widgets::skin::Backdrop;
use crate::gditext;
use super::Shared;
use crate::assets::{paint_tex, DEVICE_POS, LOGO_BIG_POS};
use crate::chrome::{self, WIN_W};
use crate::strings;
use crate::theme::{self, TEXT_FOOTER};
use eframe::egui::{pos2, Align2, Color32, CursorIcon, Rect, Sense, Ui};


/// Drawn text sizes (tuned against the reference).
const TITLE_SIZE: f32 = 20.0;
const FOOTER_SIZE: f32 = 16.0;

/// Draws the start screen; returns true when the user entered the main view.
pub fn show(ui: &mut Ui, s: &mut Shared) -> bool {
    let p = ui.painter().clone();
    chrome::background(ui, &s.assets);
    paint_tex(&p, &s.assets.logo_big, LOGO_BIG_POS);
    gditext::text(&p, pos2(WIN_W / 2.0, 29.0), Align2::CENTER_CENTER, strings::app_title(), theme::semibold(TITLE_SIZE), Color32::from_gray(0xE6), Backdrop::Bkg);
    chrome::window_buttons(ui, s, &s.assets.min_big, &s.assets.close_big);

    paint_tex(&p, &s.assets.device, DEVICE_POS);
    let rect = Rect::from_min_size(DEVICE_POS, s.assets.device.size_vec2());
    let resp = ui.interact(rect, ui.id().with("device"), Sense::click());
    if s.hovered(&resp) {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    gditext::text(&p, pos2(13.0, 699.0), Align2::LEFT_CENTER, strings::VERSION, theme::semibold(FOOTER_SIZE), TEXT_FOOTER, Backdrop::Bkg);
    gditext::text(&p, pos2(WIN_W / 2.0, 699.0), Align2::CENTER_CENTER, strings::COPYRIGHT, theme::semibold(FOOTER_SIZE), TEXT_FOOTER, Backdrop::Bkg);
    resp.clicked()
}
