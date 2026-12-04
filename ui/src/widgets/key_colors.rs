//! Per-key legend colouring of the keyboard render (lighting screens). The keyboard PNG has dark
//! legends; the original repaints them per key (lit colour, or black / grey when unlit). Key
//! rectangles come from `KeyboardLayout.xml` (keyboard-image coordinates); the colours are the
//! rolling-effect snapshot shown in the reference.
use super::skin::{self, Backdrop};
use crate::assets::KEYBOARD_POS;
use crate::screens::Shared;
use eframe::egui::{Color32, ColorImage, Pos2, TextureHandle, Ui};
use std::sync::Arc;

/// How legends are coloured.
#[derive(Clone, Copy)]
pub enum Legend {
    /// Same grey on every key.
    Grey(u8),
    /// The per-key colours of the effect preview.
    Effect,
}

/// (x, y, w, h, legend colour) of the 81 keys.
pub const KEYS: [(i32, i32, i32, i32, [u8; 3]); 81] = [
    (75,25,28,30,[0x26,0xf3,0x09]),
    (130,25,28,30,[0x7e,0xd1,0x00]),
    (170,25,28,30,[0x76,0x5d,0x0e]),
    (210,25,28,30,[0x72,0x20,0x13]),
    (250,25,28,30,[0x77,0x07,0x09]),
    (305,25,28,30,[0x77,0x09,0x2f]),
    (346,25,28,30,[0x7b,0x05,0x7d]),
    (387,25,28,30,[0x7e,0x00,0xfc]),
    (427,25,28,30,[0x44,0x00,0xfc]),
    (482,25,28,30,[0x16,0x00,0xfc]),
    (522,25,28,30,[0x00,0x00,0xfc]),
    (563,25,28,30,[0x00,0x11,0xfc]),
    (603,25,28,30,[0x00,0x55,0xfc]),
    (75,76,28,30,[0x1f,0xfb,0x01]),
    (115,76,28,30,[0x4f,0xfc,0x00]),
    (155,76,28,30,[0x7d,0xdc,0x03]),
    (195,76,28,30,[0x76,0x66,0x12]),
    (235,76,28,30,[0x76,0x22,0x0f]),
    (275,76,28,30,[0x74,0x0a,0x0e]),
    (316,76,28,30,[0x77,0x06,0x26]),
    (356,76,28,30,[0x7e,0x00,0x73]),
    (396,76,28,30,[0x7e,0x00,0xed]),
    (437,76,28,30,[0x49,0x00,0xfc]),
    (478,76,28,30,[0x1b,0x03,0xf5]),
    (518,76,28,30,[0x08,0x08,0xe8]),
    (558,76,28,30,[0x00,0x0c,0xfc]),
    (75,116,48,30,[0x22,0xea,0x10]),
    (135,116,28,30,[0x49,0xfc,0x00]),
    (175,116,28,30,[0x7e,0xed,0x00]),
    (215,116,28,30,[0x7e,0x73,0x00]),
    (256,116,28,30,[0x76,0x23,0x0a]),
    (296,116,28,30,[0x7e,0x00,0x00]),
    (336,116,28,30,[0x7a,0x03,0x1f]),
    (377,116,28,30,[0x7e,0x00,0x69]),
    (417,116,28,30,[0x7a,0x03,0xd7]),
    (457,116,28,30,[0x4f,0x00,0xfc]),
    (497,116,28,30,[0x1e,0x00,0xfc]),
    (537,116,28,30,[0x06,0x05,0xed]),
    (578,116,28,30,[0x04,0x0d,0xef]),
    (75,156,57,30,[0x22,0xea,0x10]),
    (145,156,28,30,[0x49,0xfc,0x00]),
    (185,156,28,30,[0x7e,0xec,0x01]),
    (225,156,28,30,[0x7e,0x73,0x00]),
    (266,156,28,30,[0x75,0x24,0x0b]),
    (306,156,28,30,[0x72,0x09,0x0d]),
    (346,156,28,30,[0x7e,0x00,0x1b]),
    (386,156,28,30,[0x79,0x04,0x67]),
    (426,156,28,30,[0x7e,0x01,0xdd]),
    (467,156,28,30,[0x4b,0x07,0xe7]),
    (507,156,28,30,[0x1e,0x00,0xfc]),
    (547,156,28,30,[0x05,0x03,0xf2]),
    (618,116,48,30,[0x03,0x44,0xf2]),
    (75,196,79,30,[0x07,0xf1,0x09]),
    (166,196,28,30,[0x48,0xf8,0x02]),
    (206,196,28,30,[0x7e,0xed,0x00]),
    (246,196,28,30,[0x7b,0x71,0x04]),
    (286,196,28,30,[0x73,0x24,0x0d]),
    (327,196,28,30,[0x73,0x08,0x0c]),
    (367,196,28,30,[0x73,0x08,0x23]),
    (407,196,28,30,[0x7e,0x00,0x69]),
    (447,196,28,30,[0x7b,0x02,0xd9]),
    (487,196,28,30,[0x4e,0x02,0xf5]),
    (528,196,28,30,[0x20,0x05,0xf0]),
    (568,196,58,30,[0x0a,0x0a,0xeb]),
    (587,156,79,30,[0x08,0x46,0xeb]),
    (75,236,38,30,[0x09,0xea,0x0e]),
    (126,236,38,30,[0x1d,0xf3,0x08]),
    (177,236,38,30,[0x49,0xf5,0x05]),
    (228,236,238,30,[0x7e,0x00,0x00]),
    (479,236,28,30,[0x7c,0x03,0xdc]),
    (519,236,28,30,[0x53,0x07,0xef]),
    (559,236,28,30,[0x24,0x07,0xf2]),
    (607,246,28,30,[0x04,0x00,0xfc]),
    (647,246,28,30,[0x02,0x08,0xf7]),
    (647,205,28,30,[0x08,0x0e,0xeb]),
    (687,246,28,30,[0x00,0x3c,0xfc]),
    (599,76,67,30,[0x00,0x3c,0xfc]),
    (698,76,28,30,[0x04,0x9a,0xf4]),
    (698,156,28,30,[0x00,0x9e,0xfc]),
    (698,116,28,30,[0x09,0x99,0xef]),
    (698,196,28,30,[0x0b,0x42,0xee]),
];

/// Key under `p` (keyboard-image coordinates, see `KeyboardView::to_image`), as an index into
/// [`KEYS`] / `ek375::keymap::PHYSICAL_KEYS`.
pub fn hit_key(p: Pos2) -> Option<usize> {
    KEYS.iter().position(|&(x, y, w, h, _)| p.x >= x as f32 && p.x < (x + w) as f32 && p.y >= y as f32 && p.y < (y + h) as f32)
}

/// Rect of key `k` in keyboard-image coordinates.
pub fn key_rect(k: usize) -> eframe::egui::Rect {
    let (x, y, w, h, _) = KEYS[k];
    eframe::egui::Rect::from_min_size(Pos2::new(x as f32, y as f32), eframe::egui::vec2(w as f32, h as f32))
}

/// Darkest legend pixel of the plain keyboard render (what `Legend` colours replace).
const DARK: [i32; 3] = [9, 10, 12];

/// Per-key legend coverage computed once from the keyboard render, so recolouring (static
/// legends or live colours) is a cheap pixel blend without decoding the PNG again.
struct Prepared {
    base: ColorImage,
    /// Per key (same order as `KEYS`): (pixel index, legend coverage 0.3..=1).
    keys: Vec<Vec<(usize, f32)>>,
}

fn prepare(s: &Shared) -> Prepared {
    let img = skin::decode(skin::skin!("keyboard/img_keyboard_k870T.png"));
    let out = skin::blend_crop(&s.assets, &img, (0, 0, img.width(), img.height()), (KEYBOARD_POS.x as i32, KEYBOARD_POS.y as i32), Backdrop::Bkg);
    let w = img.width() as i32;
    let mut keys = Vec::with_capacity(KEYS.len());
    for &(kx, ky, kw, kh, _) in KEYS.iter() {
        let mut cover = Vec::new();
        let (y0, y1, x0, x1) = (ky.max(0), (ky + kh).min(img.height() as i32), kx.max(0), (kx + kw).min(w));
        // Cap colour of this key: mean of its clearly blue-ish bright pixels.
        let (mut sum, mut n) = ([0f32; 3], 0f32);
        for y in y0..y1 {
            for x in x0..x1 {
                let q = out.pixels[(y * w + x) as usize];
                if q.b() as i32 - q.r() as i32 >= 44 && q.g() >= 0x55 {
                    sum[0] += q.r() as f32;
                    sum[1] += q.g() as f32;
                    sum[2] += q.b() as f32;
                    n += 1.0;
                }
            }
        }
        if n >= 20.0 {
            let cap = [sum[0] / n, sum[1] / n, sum[2] / n];
            let dir = [cap[0] - DARK[0] as f32, cap[1] - DARK[1] as f32, cap[2] - DARK[2] as f32];
            let norm2 = dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2];
            for y in y0..y1 {
                for x in x0..x1 {
                    let idx = (y * w + x) as usize;
                    let px = out.pixels[idx];
                    let (r, g, b) = (px.r() as f32, px.g() as f32, px.b() as f32);
                    // Least-squares coverage of the dark legend over the cap colour.
                    let a = ((cap[0] - r) * dir[0] + (cap[1] - g) * dir[1] + (cap[2] - b) * dir[2]) / norm2;
                    // Pixels far from the cap<->legend line (bevels, shadows) are left alone.
                    let e = [cap[0] - dir[0] * a - r, cap[1] - dir[1] * a - g, cap[2] - dir[2] * a - b];
                    if (e[0] * e[0] + e[1] * e[1] + e[2] * e[2]).sqrt() > 14.0 {
                        continue;
                    }
                    let alpha = a.clamp(0.0, 1.0);
                    if alpha >= 0.3 {
                        cover.push((idx, alpha));
                    }
                }
            }
        }
        keys.push(cover);
    }
    Prepared { base: out, keys }
}

fn prepared(ui: &Ui, s: &Shared) -> Arc<Prepared> {
    let id = eframe::egui::Id::new("kbd_legend_prepared");
    if let Some(p) = ui.ctx().data(|d| d.get_temp::<Arc<Prepared>>(id)) {
        return p;
    }
    let p = Arc::new(prepare(s));
    ui.ctx().data_mut(|d| d.insert_temp(id, p.clone()));
    p
}

/// Blend `colour(key)` into the legend pixels of every key.
fn compose(p: &Prepared, colour: impl Fn(usize) -> [u8; 3]) -> ColorImage {
    let mut out = p.base.clone();
    for (k, cover) in p.keys.iter().enumerate() {
        let c = colour(k);
        for &(idx, alpha) in cover {
            let px = out.pixels[idx];
            let f = |v: u8, d: i32, t: u8| (v as f32 + alpha * (t as i32 - d) as f32).round().clamp(0.0, 255.0) as u8;
            out.pixels[idx] = Color32::from_rgb(f(px.r(), DARK[0], c[0]), f(px.g(), DARK[1], c[1]), f(px.b(), DARK[2], c[2]));
        }
    }
    out
}

fn build(ui: &Ui, s: &Shared, mode: Legend, name: &str) -> TextureHandle {
    let p = prepared(ui, s);
    let img = compose(&p, |k| match mode {
        Legend::Grey(g) => [g, g, g],
        Legend::Effect => KEYS[k].4,
    });
    skin::upload(ui.ctx(), name, img)
}

/// Repaint the keyboard render (already drawn by `keyboard::show`) with recoloured legends.
/// `Legend::Effect` shows the live colours set through `KeyboardWidget::set_key_colors` when a
/// device feeds them, otherwise the built-in snapshot.
pub fn paint(ui: &mut Ui, s: &Shared, mode: Legend) {
    if let (Legend::Effect, Some(colors)) = (mode, KeyboardWidget::key_colors()) {
        paint_colors(ui, s, &colors);
        return;
    }
    let key = match mode {
        Legend::Grey(g) => format!("kbd_legend_grey{g}"),
        Legend::Effect => "kbd_legend_effect".to_owned(),
    };
    let tex = skin::cached(ui.ctx(), &key.clone(), || build(ui, s, mode, &key));
    skin::paint(ui.painter(), &tex, Pos2::new(KEYBOARD_POS.x, KEYBOARD_POS.y));
}

/// Paint legends with explicit per-key colours (`KEYS` order; missing keys are black). The
/// texture is rebuilt only when the colours change.
pub fn paint_colors(ui: &mut Ui, s: &Shared, colors: &[[u8; 3]]) {
    let id = eframe::egui::Id::new("kbd_legend_live");
    let cached: Option<(Vec<[u8; 3]>, TextureHandle)> = ui.ctx().data(|d| d.get_temp(id));
    let tex = match cached {
        Some((c, t)) if c == colors => t,
        old => {
            let img = compose(&prepared(ui, s), |k| colors.get(k).copied().unwrap_or([0, 0, 0]));
            let t = match old {
                Some((_, mut t)) => {
                    t.set(img, eframe::egui::TextureOptions::NEAREST);
                    t
                }
                None => skin::upload(ui.ctx(), "kbd_legend_live", img),
            };
            ui.ctx().data_mut(|d| d.insert_temp(id, (colors.to_vec(), t.clone())));
            t
        }
    };
    skin::paint(ui.painter(), &tex, Pos2::new(KEYBOARD_POS.x, KEYBOARD_POS.y));
}

/// Entry point for a live colour source (e.g. the future `0xF5` readback worker): the colours
/// are process-global so the I/O thread can push them without access to the egui context.
pub struct KeyboardWidget;

static LIVE: std::sync::Mutex<Option<Vec<[u8; 3]>>> = std::sync::Mutex::new(None);

impl KeyboardWidget {
    /// Show these per-key legend colours on the Light Effect keyboard (order of [`KEYS`]:
    /// row by row as in `KeyboardLayout.xml`; shorter slices leave the rest black). Call
    /// `egui::Context::request_repaint` afterwards if the UI is idle.
    pub fn set_key_colors(colors: &[[u8; 3]]) {
        *LIVE.lock().unwrap_or_else(|e| e.into_inner()) = Some(colors.to_vec());
    }

    /// Return to the built-in preview (no device connected).
    pub fn clear_key_colors() {
        *LIVE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    pub fn key_colors() -> Option<Vec<[u8; 3]>> {
        LIVE.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}
