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
    /// Set by [`show`] when the user picked a colour this frame (wheel, swatch or a typed value),
    /// even if it equals the current one: a click on the current colour still paints.
    pub picked: bool,
}

impl ColorPanel {
    pub fn new(rgb: [u8; 3], marker: Pos2, show_values: bool) -> Self {
        Self { wheel: WheelState { rgb, marker }, show_values, picked: false }
    }
}

/// `dy` shifts the whole block down (0 on the custom-light screens, 20 on the effect screen).
pub fn show(ui: &mut Ui, s: &Shared, st: &mut ColorPanel, dy: f32) {
    let id = Id::new("color_panel");
    if color_wheel::show(ui, s, id.with("wheel"), pos2(310.0, 440.0 + dy), 51, &mut st.wheel) {
        st.show_values = true;
        st.picked = true;
    }
    // R / G / B fields (click to type 0..255; Enter / Escape / click elsewhere ends editing).
    let edit_id = id.with("edit");
    let mut editing: Option<(usize, String)> = ui.ctx().data(|d| d.get_temp(edit_id));
    let mut clicked_field = false;
    for (i, name) in ["R:", "G:", "B:"].iter().enumerate() {
        let x = 610.0 + 100.0 * i as f32;
        let r = Rect::from_min_size(pos2(x, 475.0 + dy), vec2(60.0, 30.0));
        let resp = ui.interact(r, id.with(("field", i)), eframe::egui::Sense::click());
        if resp.clicked() {
            clicked_field = true;
            if editing.as_ref().map(|e| e.0) != Some(i) {
                editing = Some((i, if st.show_values { st.wheel.rgb[i].to_string() } else { String::new() }));
            }
        }
        skin::boxed(ui.painter(), r, Color32::from_gray(0xEB), Color32::from_gray(0xD2), Color32::from_gray(0xC0));
        gditext::text(ui.painter(), pos2(x - 27.0, r.center().y - 1.0), Align2::LEFT_CENTER, *name, theme::semibold(16.0), Color32::WHITE, Backdrop::Panel(51));
        match editing.as_ref().filter(|e| e.0 == i) {
            Some((_, buf)) => {
                gditext::text(ui.painter(), pos2(x + 6.0, r.center().y + 1.0), Align2::LEFT_CENTER, format!("{buf}|"), theme::semibold(16.0), Color32::from_gray(0x40), Backdrop::flat(Color32::from_gray(0xEB)));
            }
            None if st.show_values => {
                gditext::text(ui.painter(), pos2(x + 6.0, r.center().y + 1.0), Align2::LEFT_CENTER, st.wheel.rgb[i].to_string(), theme::semibold(16.0), Color32::from_gray(0x80), Backdrop::flat(Color32::from_gray(0xEB)));
            }
            None => {}
        }
    }
    if let Some((i, mut buf)) = editing.take() {
        let mut done = false;
        let events = ui.input(|inp| inp.events.clone());
        for e in events {
            match e {
                eframe::egui::Event::Text(t) => buf.extend(t.chars().filter(|c| c.is_ascii_digit())),
                eframe::egui::Event::Key { key: eframe::egui::Key::Backspace, pressed: true, .. } => {
                    buf.pop();
                }
                eframe::egui::Event::Key { key: eframe::egui::Key::Enter | eframe::egui::Key::Escape | eframe::egui::Key::Tab, pressed: true, .. } => done = true,
                _ => {}
            }
        }
        buf.truncate(3);
        if let Ok(v) = buf.parse::<u32>() {
            let v = v.min(255) as u8;
            if st.wheel.rgb[i] != v || !st.show_values {
                st.wheel.rgb[i] = v;
                st.show_values = true;
                st.picked = true;
            }
            buf = v.to_string();
        }
        // A click outside the three fields ends editing.
        if !clicked_field && ui.input(|inp| inp.pointer.any_pressed()) {
            done = true;
        }
        if !done {
            editing = Some((i, buf));
        }
    }
    ui.ctx().data_mut(|d| match editing {
        Some(e) => d.insert_temp(edit_id, e),
        None => d.remove::<(usize, String)>(edit_id),
    });
    if let Some(c) = swatches::show(ui, s, id.with("sw"), pos2(580.0, 520.0 + dy)) {
        st.wheel.rgb = c;
        st.show_values = true;
        st.picked = true;
    }
}


