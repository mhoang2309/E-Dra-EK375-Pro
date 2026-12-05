//! One module per screen of the original app. Each exposes
//! `pub fn show(ui: &mut Ui, s: &mut Shared)` and paints its content in absolute
//! design pixels (1200x720) on top of the shared chrome (see `chrome.rs`).
//!
//! To build a screen: edit only its own file. Use `chrome::left_panel` /
//! `widgets::keyboard::show` for the common pieces and `Shared::hovered` for
//! hover feedback (it is disabled in screenshot mode).
pub mod customkey;
pub mod customlight;
pub mod customlightmode;
pub mod device_hook_keymap;
pub mod device_hook_lcd;
pub mod device_hook_lighting;
pub mod device_hook_macro;
pub mod device_hook_perkey;
pub mod lcd;
pub mod light;
pub mod macros;
pub mod music;
pub mod music_audio;
pub mod profiles;
pub mod settings;
pub mod splash;

use crate::assets::Assets;
use crate::strings::kb;
use eframe::egui::{self, Painter, Rect, Response, TextureHandle, Ui};
use std::cell::RefCell;
use std::collections::HashMap;

/// State and resources shared by chrome and screens.
pub struct Shared {
    pub assets: Assets,
    /// Screenshot mode: no pointer feedback so renders are deterministic.
    pub frozen: bool,
    ctx: egui::Context,
    overlays: RefCell<HashMap<(i32, i32, i32, i32, u8), TextureHandle>>,
}

impl Shared {
    pub fn new(ctx: &egui::Context, frozen: bool) -> Self {
        Self { assets: Assets::new(ctx), frozen, ctx: ctx.clone(), overlays: RefCell::new(HashMap::new()) }
    }

    /// Translucent white overlay (`alpha` 0..255) over the background in `rect`,
    /// blended like the original app (cached; `rect` must lie inside the window).
    /// Use this instead of `rect_filled(Color32::from_white_alpha(..))`, which the
    /// GL backend would blend too bright.
    pub fn tint(&self, painter: &Painter, rect: Rect, alpha: u8) {
        let key = (rect.min.x as i32, rect.min.y as i32, rect.max.x as i32, rect.max.y as i32, alpha);
        let mut cache = self.overlays.borrow_mut();
        let tex = cache.entry(key).or_insert_with(|| self.assets.bake_overlay(&self.ctx, "overlay", rect, alpha));
        painter.image(tex.id(), rect, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
    }

    pub fn hovered(&self, r: &Response) -> bool {
        !self.frozen && r.hovered()
    }
}

/// The editing screens in rail order (after Home); Settings is the gear at the bottom.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    CustomKey,
    Macro,
    LightEffect,
    Lcd,
    CustomLightingMode,
    CustomLighting,
    Music,
    Settings,
}

impl Screen {
    pub const ALL: [Screen; 8] = [
        Screen::CustomKey,
        Screen::Macro,
        Screen::LightEffect,
        Screen::Lcd,
        Screen::CustomLightingMode,
        Screen::CustomLighting,
        Screen::Music,
        Screen::Settings,
    ];

    /// Screen behind rail slot `i` (0 = Home, which is not a screen).
    pub fn from_rail(i: usize) -> Option<Screen> {
        i.checked_sub(1).and_then(|k| Self::ALL.get(k)).copied()
    }

    /// Title shown next to the logo, or `None` where the original shows none.
    /// (Widths are clipped by the chrome exactly like the original.)
    pub fn title(self) -> Option<String> {
        match self {
            Screen::CustomKey => Some(kb(20)),
            Screen::Macro => Some(kb(21)),
            Screen::LightEffect => Some(kb(22)),
            Screen::Lcd => None,
            Screen::CustomLightingMode => None,
            Screen::CustomLighting => Some(kb(25)),
            Screen::Music => Some(kb(665)),
            Screen::Settings => Some(kb(26)),
        }
    }

    /// Name of the matching reference screenshot in docs/ref-screens.
    pub fn ref_name(self) -> &'static str {
        match self {
            Screen::CustomKey => "02_customkey",
            Screen::Macro => "03_macro",
            Screen::LightEffect => "04_light",
            Screen::Lcd => "05_lcd",
            Screen::CustomLightingMode => "06_customlightmode",
            Screen::CustomLighting => "07_customlight",
            Screen::Music => "08_music",
            Screen::Settings => "09_settings",
        }
    }
}

pub fn show(screen: Screen, ui: &mut Ui, s: &mut Shared) {
    match screen {
        Screen::CustomKey => customkey::show(ui, s),
        Screen::Macro => macros::show(ui, s),
        Screen::LightEffect => light::show(ui, s),
        Screen::Lcd => lcd::show(ui, s),
        Screen::CustomLightingMode => customlightmode::show(ui, s),
        Screen::CustomLighting => customlight::show(ui, s),
        Screen::Music => music::show(ui, s),
        Screen::Settings => settings::show(ui, s),
    }
}
