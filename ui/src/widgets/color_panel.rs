//! Colour picking block shared by the lighting screens: wheel, R/G/B fields, 14 swatches.
use crate::widgets::skin::Backdrop;
use crate::gditext;
use super::color_wheel::{self, WheelState};
use super::skin;
use super::swatches;
use crate::screens::Shared;
use crate::theme;
use eframe::egui::{pos2, vec2, Align2, Color32, Id, Pos2, Rect, Ui};

/// Bottom panel (x 300..1190, y 430..719) shared by the three lighting screens.
pub const PANEL: Rect = Rect { min: pos2(300.0, 430.0), max: pos2(1190.0, 719.0) };

pub struct ColorPanel {
    pub wheel: WheelState,
    /// Whether the R/G/B fields show the colour (blank until the user picks one on some screens).
    pub show_values: bool,
}

impl ColorPanel {
    pub fn new(rgb: [u8; 3], marker: Pos2, show_values: bool) -> Self {
        Self { wheel: WheelState { rgb, marker }, show_values }
    }
}

/// `dy` shifts the whole block down (0 on the custom-light screens, 20 on the effect screen).
pub fn show(ui: &mut Ui, s: &Shared, st: &mut ColorPanel, dy: f32) {
    let id = Id::new("color_panel");
    if color_wheel::show(ui, s, id.with("wheel"), pos2(310.0, 440.0 + dy), 51, &mut st.wheel) {
        st.show_values = true;
    }
    // R / G / B fields.
    for (i, name) in ["R:", "G:", "B:"].iter().enumerate() {
        let x = 610.0 + 100.0 * i as f32;
        let r = Rect::from_min_size(pos2(x, 475.0 + dy), vec2(60.0, 30.0));
        skin::boxed(ui.painter(), r, Color32::from_gray(0xEB), Color32::from_gray(0xD2), Color32::from_gray(0xC0));
        gditext::text(ui.painter(), pos2(x - 27.0, r.center().y - 1.0), Align2::LEFT_CENTER, *name, theme::semibold(16.0), Color32::WHITE, Backdrop::Panel(51));
        if st.show_values {
            gditext::text(ui.painter(), pos2(x + 6.0, r.center().y + 1.0), Align2::LEFT_CENTER, st.wheel.rgb[i].to_string(), theme::semibold(16.0), Color32::from_gray(0x80), Backdrop::flat(Color32::from_gray(0xEB)));
        }
    }
    if let Some(c) = swatches::show(ui, s, id.with("sw"), pos2(580.0, 520.0 + dy)) {
        st.wheel.rgb = c;
        st.show_values = true;
    }
}


