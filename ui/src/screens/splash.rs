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
/// Like the original, the keyboard can only be entered while it is `connected`: otherwise its
/// render is black and white and does not react.
pub fn show(ui: &mut Ui, s: &mut Shared, connected: bool) -> bool {
    let p = ui.painter().clone();
    chrome::background(ui, &s.assets);
    paint_tex(&p, &s.assets.logo_big, LOGO_BIG_POS);
    gditext::text(&p, pos2(WIN_W / 2.0, 29.0), Align2::CENTER_CENTER, strings::app_title(), theme::semibold(TITLE_SIZE), Color32::from_gray(0xE6), Backdrop::Bkg);
    chrome::window_buttons(ui, s, &s.assets.min_big, &s.assets.close_big);

    paint_tex(&p, if connected { &s.assets.device } else { &s.assets.device_gray }, DEVICE_POS);
    let rect = Rect::from_min_size(DEVICE_POS, s.assets.device.size_vec2());
    let sense = if connected { Sense::click() } else { Sense::hover() };
    let resp = ui.interact(rect, ui.id().with("device"), sense);
    if connected && s.hovered(&resp) {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if !connected {
        let hint = if strings::language() == strings::VIETNAMESE {
            "Chưa kết nối bàn phím: hãy cắm bàn phím bằng cáp USB"
        } else {
            "No keyboard connected: plug the keyboard in with the USB cable"
        };
        gditext::text(&p, pos2(WIN_W / 2.0, 615.0), Align2::CENTER_CENTER, hint, theme::semibold(FOOTER_SIZE), TEXT_FOOTER, Backdrop::Bkg);
    }

    gditext::text(&p, pos2(13.0, 699.0), Align2::LEFT_CENTER, strings::VERSION, theme::semibold(FOOTER_SIZE), TEXT_FOOTER, Backdrop::Bkg);
    gditext::text(&p, pos2(WIN_W / 2.0, 699.0), Align2::CENTER_CENTER, strings::COPYRIGHT, theme::semibold(FOOTER_SIZE), TEXT_FOOTER, Backdrop::Bkg);
    resp.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{self, Event, PointerButton, Pos2, RawInput};

    /// Clicks the middle of the keyboard render; returns whether the main view was entered.
    fn click_keyboard(connected: bool) -> bool {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let mut s = Shared::new(&ctx, false);
        let at = pos2(600.0, 390.0);
        let mut entered = false;
        let press = |down| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: down, modifiers: Default::default() };
        for ev in [vec![], vec![Event::PointerMoved(at)], vec![press(true)], vec![press(false)], vec![]] {
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1200.0, 720.0))), events: ev, ..Default::default() };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| entered |= show(ui, &mut s, connected));
            });
        }
        entered
    }

    #[test]
    fn keyboard_is_entered_only_when_connected() {
        assert!(click_keyboard(true));
        assert!(!click_keyboard(false));
    }
}