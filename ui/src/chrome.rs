//! Shared window chrome: background art, title band, icon rail, left panel.
//! Everything is laid out in absolute design pixels of the 1200x720 window.
use crate::widgets::skin::Backdrop;
use crate::gditext;
use crate::assets::{paint_tex, state, Assets, Baked, LOGO_SMALL_POS, RAIL_ICON_POS};
use crate::screens::{Screen, Shared};
use crate::theme::{self, PANEL_ALPHA};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, Sense, Ui};

pub const WIN_W: f32 = 1200.0;
pub const WIN_H: f32 = 720.0;
/// Height of the title band (logo, title, minimize/close).
pub const TITLE_H: f32 = 60.0;
/// Width of the icon rail.
pub const RAIL_W: f32 = 71.0;
/// Grey left panel (x 71..290, y 60..719).
pub const PANEL: Rect = Rect { min: pos2(71.0, 60.0), max: pos2(290.0, 719.0) };
/// Title text: left edge, vertical centre, widest title and size.
const TITLE_X: f32 = 83.0;
const TITLE_Y: f32 = 28.5;
const TITLE_MAX_W: f32 = 600.0;
const TITLE_SIZE: f32 = 16.0;
/// Hit-box height of a rail entry, centred on its icon.
const RAIL_HIT_H: f32 = 60.0;

pub enum Nav {
    Home,
    Go(Screen),
}

pub fn background(ui: &Ui, a: &Assets) {
    paint_tex(ui.painter(), &a.background, pos2(0.0, 0.0));
}

/// Translucent white panel behind the left column (`alpha` 0..255).
pub fn left_panel(ui: &Ui, s: &Shared, alpha: u8) {
    s.tint(ui.painter(), PANEL, alpha);
}

/// Title band of the editing screens: small logo, page title, minimize and close.
pub fn title_band(ui: &mut Ui, s: &Shared, title: Option<&str>) {
    let ctx = ui.ctx().clone();
    let p = ui.painter().clone();
    paint_tex(&p, &s.assets.logo_small, LOGO_SMALL_POS);
    if let Some(t) = title {
        // The original clips long titles mid-letter; we keep the whole title (cut with "…" only
        // past the drag area).
        gditext::text_fit(&p, pos2(TITLE_X, TITLE_Y), Align2::LEFT_CENTER, t, theme::semibold(TITLE_SIZE), TITLE_MAX_W, Color32::WHITE, Backdrop::Bkg);
    }
    // Drag area first so the buttons on top take precedence.
    let drag = ui.interact(Rect::from_min_max(pos2(290.0, 0.0), pos2(1120.0, TITLE_H)), ui.id().with("drag"), Sense::click_and_drag());
    if drag.drag_started() {
        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    window_buttons(ui, s, &s.assets.min_small, &s.assets.close_small);
}

/// Minimize / close buttons (shared by the start screen and the main view).
pub fn window_buttons(ui: &mut Ui, s: &Shared, min: &Baked, close: &Baked) {
    let ctx = ui.ctx().clone();
    for (id, sprite, is_close) in [("min", min, false), ("close", close, true)] {
        let resp = ui.interact(sprite.rect.expand(4.0), ui.id().with(id), Sense::click());
        sprite.paint(ui.painter(), if s.hovered(&resp) { state::HOVER } else { state::NORMAL });
        // 2 "Đóng cửa sổ", 3 "thu nhỏ cửa sổ".
        crate::widgets::tip::show(ui, s, &resp, &crate::widgets::tip::capitalized(&crate::strings::kb(if is_close { 2 } else { 3 })));
        if resp.clicked() {
            if is_close {
                // Like the original: the app keeps running behind its tray icon.
                crate::tray::hide(&ctx);
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            }
        }
    }
}

/// Tooltip of a rail tab, from the original's strings (home = 27 "Quay lại trang chủ").
fn rail_tip(screen: Option<Screen>) -> String {
    use crate::strings::kb;
    let s = match screen {
        None => kb(27),
        Some(Screen::CustomKey) => kb(28),
        Some(Screen::Macro) => kb(29),
        Some(Screen::LightEffect) => kb(22),
        Some(Screen::Lcd) => kb(801).trim_end_matches(':').to_owned(),
        Some(Screen::CustomLightingMode) => kb(31),
        Some(Screen::CustomLighting) => kb(25),
        Some(Screen::Music) => kb(665),
        Some(Screen::Settings) => kb(26),
    };
    crate::widgets::tip::capitalized(&s)
}

/// Icon-only navigation rail. `current` is the highlighted screen (None on the start screen).
pub fn rail(ui: &mut Ui, s: &Shared, current: Option<Screen>) -> Option<Nav> {
    let mut nav = None;
    for (i, sprite) in s.assets.tabs.iter().enumerate() {
        let hit = Rect::from_center_size(pos2(RAIL_W * 0.5, RAIL_ICON_POS[i].y + sprite.rect.height() * 0.5), vec2(RAIL_W, RAIL_HIT_H));
        let resp = ui.interact(hit, ui.id().with(("rail", i)), Sense::click());
        let screen = Screen::from_rail(i);
        let frame = if screen.is_some() && screen == current {
            state::ACTIVE
        } else if s.hovered(&resp) {
            state::HOVER
        } else {
            state::NORMAL
        };
        sprite.paint(ui.painter(), frame);
        crate::widgets::tip::show(ui, s, &resp, &rail_tip(screen));
        if resp.clicked() {
            nav = Some(screen.map_or(Nav::Home, Nav::Go));
        }
    }
    nav
}

/// Everything the editing screens share: background, panel, rail, title band.
/// Returns navigation requested through the rail.
pub fn main_view(ui: &mut Ui, s: &Shared, screen: Screen) -> Option<Nav> {
    background(ui, &s.assets);
    left_panel(ui, s, PANEL_ALPHA);
    let nav = rail(ui, s, Some(screen));
    title_band(ui, s, screen.title().as_deref());
    nav
}
