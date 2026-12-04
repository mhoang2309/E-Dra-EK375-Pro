//! Keyboard render widget: the 800x300 keyboard image at its exact position in
//! screens 02/04/06/07/08/09 (top-left at (345,120); keycaps span x 404-1086,
//! y 125-413). Screens draw per-key overlays through the returned [`KeyboardView`].
use crate::assets::{paint_tex, KEYBOARD_POS};
use crate::screens::Shared;
use eframe::egui::{vec2, Pos2, Rect, Response, Sense, Ui, Vec2};

/// Top-left of the keyboard image in window coordinates.
pub const ORIGIN: Pos2 = KEYBOARD_POS;
/// Size of the keyboard image (also the coordinate space of `KeyboardLayout.xml`).
pub const SIZE: Vec2 = vec2(800.0, 300.0);

pub struct KeyboardView {
    /// Window-space rect of the whole keyboard image.
    pub rect: Rect,
    /// Click/hover response over the image.
    pub response: Response,
}

impl KeyboardView {
    /// Map a point given in keyboard-image coordinates (0..800, 0..300,
    /// the space used by `KeyboardLayout.xml`) to window coordinates.
    pub fn to_screen(&self, p: Pos2) -> Pos2 {
        self.rect.min + p.to_vec2()
    }

    /// Map a rect in keyboard-image coordinates to window coordinates.
    pub fn rect_to_screen(&self, r: Rect) -> Rect {
        r.translate(self.rect.min.to_vec2())
    }

    /// Inverse of [`to_screen`](Self::to_screen): window point -> image coordinates.
    pub fn to_image(&self, p: Pos2) -> Pos2 {
        (p - self.rect.min).to_pos2()
    }
}

/// Draw the keyboard render; call before painting overlays so they land on top.
pub fn show(ui: &mut Ui, s: &Shared) -> KeyboardView {
    paint_tex(ui.painter(), &s.assets.keyboard, ORIGIN);
    let rect = Rect::from_min_size(ORIGIN, SIZE);
    let response = ui.interact(rect, ui.id().with("keyboard"), Sense::click_and_drag());
    KeyboardView { rect, response }
}
