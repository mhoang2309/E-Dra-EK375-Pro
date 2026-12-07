//! TFT / LCD screen (reference: docs/ref-screens/05_lcd.png).
//! Frame list, GIF canvas, filmstrip, text bar and colour panel. Only "Hiệu chỉnh thời gian"
//! talks to the device (time sync via `live::send`); every other control only changes local state.
use crate::widgets::skin::Backdrop;
use crate::gditext;
use super::Shared;
use std::sync::{Arc, Mutex};
use crate::strings::kb;
use crate::theme::{self, ACCENT, LIST_ALPHA, PANEL_ALPHA};
use crate::widgets::lcd_gif;
use eframe::egui::{
    self, epaint::Vertex, pos2, vec2, Align2, Color32, ColorImage, Mesh, Painter, Rect, Rounding, Sense, Shape, Stroke, TextureHandle,
    TextureOptions, Ui,
};

const FRAME_COUNT: usize = 96;
const STRIP_FRAMES: usize = 3;

macro_rules! skin {
    ($p:literal) => {
        $crate::res::skin($p)
    };
}

// Design-pixel geometry (1200x720 window).
const CENTER: Rect = Rect { min: pos2(298.0, 60.0), max: pos2(928.0, 720.0) };
const CANVAS: Rect = Rect { min: pos2(298.0, 90.0), max: pos2(928.0, 523.0) };
const STRIP: Rect = Rect { min: pos2(298.0, 523.0), max: pos2(928.0, 675.0) };
const RIGHT: Rect = Rect { min: pos2(939.0, 60.0), max: pos2(1194.0, 719.0) };
const SV: Rect = Rect { min: pos2(970.0, 134.0), max: pos2(1165.0, 314.0) };
const HUE: Rect = Rect { min: pos2(960.0, 345.0), max: pos2(1175.0, 365.0) };
/// White overlay alpha of the bottom bars (0x7B).
const BAR_ALPHA: u8 = 123;
/// Where the pure hue sits on the square's ramp, and how dark the right edge gets.
const SV_MID: f32 = 0.636;
const SV_DARK: f32 = 0.38;
const ITEM_X: [f32; 4] = [305.0, 510.0, 715.0, 920.0];
const SWATCHES: [Color32; 6] = [
    Color32::from_rgb(85, 31, 127),
    Color32::from_rgb(251, 201, 62),
    Color32::from_rgb(0, 255, 0),
    Color32::from_rgb(0, 255, 255),
    Color32::from_rgb(255, 0, 0),
    Color32::from_rgb(255, 64, 217),
];

/// Editor view scale: the canvas shows and edits a sharp `HI`x copy of every frame (480 x 288);
/// the keyboard gets the 160 x 96 `rgba` frames.
const HI: usize = 3;
const HW: usize = 160 * HI;
const HH: usize = 96 * HI;

fn black_rgba(w: usize, h: usize) -> Vec<u8> {
    (0..w * h).flat_map(|_| [0, 0, 0, 255]).collect()
}

/// `src` (`sw x sh` RGBA) fitted into the `HW x HH` view exactly where `fit_frame` puts it in
/// 160 x 96 (same rect, times `HI`), resampled from the source itself (Lanczos), alpha over black.
fn fit_hi(src: &[u8], sw: usize, sh: usize) -> Vec<u8> {
    let mut out = black_rgba(HW, HH);
    if sw == 0 || sh == 0 || src.len() < sw * sh * 4 {
        return out;
    }
    let (dx, dy, dw, dh) = ek375::lcd::fit_rect(sw, sh, 160, 96);
    let (dx, dy, dw, dh) = (dx.max(0) as usize * HI, dy.max(0) as usize * HI, dw.max(1) as usize * HI, dh.max(1) as usize * HI);
    let Some(img) = image::RgbaImage::from_raw(sw as u32, sh as u32, src[..sw * sh * 4].to_vec()) else { return out };
    let img = if (sw, sh) == (dw, dh) {
        img
    } else {
        let filter = if dw > sw { image::imageops::FilterType::CatmullRom } else { image::imageops::FilterType::Lanczos3 };
        image::imageops::resize(&img, dw as u32, dh as u32, filter)
    };
    for y in 0..dh.min(HH - dy) {
        for x in 0..dw.min(HW - dx) {
            let p = img.get_pixel(x as u32, y as u32).0;
            let a = p[3] as u32;
            let o = ((dy + y) * HW + dx + x) * 4;
            for c in 0..3 {
                out[o + c] = ((p[c] as u32 * a + 127) / 255) as u8;
            }
        }
    }
    out
}

/// `HI x HI` box average of a view frame: the 160 x 96 frame sent to the keyboard.
fn down_hi(hi: &[u8]) -> Vec<u8> {
    let mut out = black_rgba(160, 96);
    for y in 0..96 {
        for x in 0..160 {
            for c in 0..3 {
                let mut s = 0u32;
                for j in 0..HI {
                    for i in 0..HI {
                        s += hi[((y * HI + j) * HW + x * HI + i) * 4 + c] as u32;
                    }
                }
                out[(y * 160 + x) * 4 + c] = ((s + (HI * HI / 2) as u32) / (HI * HI) as u32) as u8;
            }
        }
    }
    out
}

/// The animation being edited: 160 x 96 RGBA frames (alpha 255, sent to the keyboard), their
/// sharp `HW x HH` view copies and their delays in ms.
struct Doc {
    rgba: Vec<Vec<u8>>,
    /// View copy of each frame; `None` = not made yet (made from `rgba` on first use).
    hi: Vec<Option<Vec<u8>>>,
    delays: Vec<u32>,
    tex: Vec<TextureHandle>,
    /// Canvas textures of the view copies, made when a frame is first shown.
    htex: Vec<Option<TextureHandle>>,
    dirty: bool,
    /// Edit history: (frame index, frame and view pixels before the edit), newest last.
    undo: Vec<(usize, Vec<u8>, Option<Vec<u8>>)>,
}

fn small_tex(ctx: &egui::Context, i: usize, f: &[u8]) -> TextureHandle {
    ctx.load_texture(format!("lcd_frame{i}"), ColorImage::from_rgba_unmultiplied([160, 96], f), TextureOptions::LINEAR)
}

impl Doc {
    fn from_frames(ctx: &egui::Context, rgba: Vec<Vec<u8>>, mut hi: Vec<Option<Vec<u8>>>, delays: Vec<u32>) -> Doc {
        let tex = rgba.iter().enumerate().map(|(i, f)| small_tex(ctx, i, f)).collect();
        hi.resize(rgba.len(), None);
        let htex = vec![None; rgba.len()];
        Doc { rgba, hi, delays, tex, htex, dirty: false, undo: Vec::new() }
    }

    /// Frame `i`'s view pixels, made from the 160 x 96 frame when missing.
    fn hi_px(&mut self, i: usize) -> &mut Vec<u8> {
        if self.hi[i].is_none() {
            self.hi[i] = Some(fit_hi(&self.rgba[i], 160, 96));
        }
        self.hi[i].as_mut().unwrap()
    }

    /// Canvas texture of frame `i` (`HW x HH`, shown 1:1).
    fn hi_tex(&mut self, ctx: &egui::Context, i: usize) -> TextureHandle {
        if let Some(t) = self.htex.get(i).cloned().flatten() {
            return t;
        }
        let img = ColorImage::from_rgba_unmultiplied([HW, HH], self.hi_px(i));
        let t = ctx.load_texture(format!("lcd_hi{i}"), img, TextureOptions::LINEAR);
        self.htex[i] = Some(t.clone());
        t
    }

    /// Re-upload frame `i`'s textures after its pixels changed.
    fn refresh(&mut self, i: usize) {
        if let (Some(t), Some(f)) = (self.tex.get_mut(i), self.rgba.get(i)) {
            t.set(ColorImage::from_rgba_unmultiplied([160, 96], f), TextureOptions::LINEAR);
        }
        if let (Some(Some(t)), Some(Some(f))) = (self.htex.get_mut(i), self.hi.get(i)) {
            t.set(ColorImage::from_rgba_unmultiplied([HW, HH], f), TextureOptions::LINEAR);
        }
        self.dirty = true;
    }

    /// Remember frame `i` before an edit (undo keeps the last 50).
    fn snapshot(&mut self, i: usize) {
        if let Some(f) = self.rgba.get(i) {
            self.undo.push((i, f.clone(), self.hi[i].clone()));
            if self.undo.len() > 50 {
                self.undo.remove(0);
            }
        }
    }

    /// Insert a frame at `at` (the history's frame indices shift, so it is cleared).
    fn insert(&mut self, ctx: &egui::Context, at: usize, rgba: Vec<u8>, hi: Option<Vec<u8>>, delay: u32) {
        let t = small_tex(ctx, at, &rgba);
        self.rgba.insert(at, rgba);
        self.hi.insert(at, hi);
        self.delays.insert(at, delay);
        self.tex.insert(at, t);
        self.htex.insert(at, None);
        self.undo.clear();
        self.dirty = true;
    }

    fn remove(&mut self, at: usize) {
        self.rgba.remove(at);
        self.hi.remove(at);
        self.delays.remove(at);
        let _ = self.tex.remove(at);
        let _ = self.htex.remove(at);
        self.undo.clear();
        self.dirty = true;
    }

    fn black(ctx: &egui::Context) -> Doc {
        Doc::from_frames(ctx, vec![black_rgba(160, 96)], vec![Some(black_rgba(HW, HH))], vec![100])
    }
}

/// Frames read from a file: keyboard frames, view copies, delays.
type Frames = (Vec<Vec<u8>>, Vec<Option<Vec<u8>>>, Vec<u32>);

/// One source picture as (keyboard frame, view copy). A 160 x 96 picture is used as is (its view
/// copy is made later); a larger or smaller one keeps its detail in the view copy, and the
/// keyboard frame is the view copy averaged down.
fn fit_both(src: &[u8], sw: usize, sh: usize) -> (Vec<u8>, Option<Vec<u8>>) {
    if (sw, sh) == (160, 96) {
        (ek375::lcd::fit_frame(src, sw, sh), None)
    } else {
        let hi = fit_hi(src, sw, sh);
        (down_hi(&hi), Some(hi))
    }
}

/// Decode a picture file into fitted frames (like `LoadGIFImageFile`: every frame is
/// scaled/centred into the TFT rect, delays clamped to the editor's 30..=500 ms).
fn import_bytes(bytes: &[u8]) -> Result<Frames, String> {
    use ek375::lcd::{DELAY_MAX_MS, DELAY_MIN_MS, MAX_FRAMES};
    // GIF (animated) by its signature; anything else the image crate can read (PNG, JPEG, BMP,
    // WebP, ICO) becomes one frame.
    if bytes.starts_with(b"GIF8") {
        let g = lcd_gif::decode(bytes, MAX_FRAMES).filter(|g| !g.frames.is_empty()).ok_or("GIF không hợp lệ")?;
        let (rgba, hi) = g.frames.iter().map(|f| fit_both(&f.rgba, g.w, g.h)).unzip();
        let delays = g.frames.iter().map(|f| f.delay_ms.clamp(DELAY_MIN_MS, DELAY_MAX_MS)).collect();
        Ok((rgba, hi, delays))
    } else {
        let img = image::load_from_memory(bytes).map_err(|_| "định dạng ảnh không hỗ trợ".to_string())?.to_rgba8();
        let (f, h) = fit_both(img.as_raw(), img.width() as usize, img.height() as usize);
        Ok((vec![f], vec![h], vec![100]))
    }
}

/// GIF of the animation: the keyboard's 160 x 96 frames, or (`hi`) the sharp view copies, which
/// the animation list keeps so its pictures stay sharp after a restart.
fn encode_gif(doc: &mut Doc, hi: bool) -> Result<Vec<u8>, String> {
    use image::codecs::gif::{GifEncoder, Repeat};
    let mut out = Vec::new();
    {
        let mut enc = GifEncoder::new_with_speed(&mut out, 10);
        enc.set_repeat(Repeat::Infinite).map_err(|e| e.to_string())?;
        for i in 0..doc.rgba.len() {
            let ms = doc.delays[i];
            let img = if hi {
                image::RgbaImage::from_raw(HW as u32, HH as u32, doc.hi_px(i).clone())
            } else {
                image::RgbaImage::from_raw(160, 96, doc.rgba[i].clone())
            }
            .ok_or("frame size")?;
            let delay = image::Delay::from_numer_denom_ms(ms, 1);
            enc.encode_frame(image::Frame::from_parts(img, 0, 0, delay)).map_err(|e| e.to_string())?;
        }
    }
    Ok(out)
}

/// Where "Lưu GIF" keeps the edited animation.
fn saved_path() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("APPDATA").or_else(|| std::env::var_os("HOME"))?;
    Some(std::path::PathBuf::from(base).join("ek375").join("lcd_saved.gif"))
}

/// Folder of the animation list (one `NN.gif` per card, in list order).
fn library_dir() -> Option<std::path::PathBuf> {
    // Tests never touch the user's saved list.
    if cfg!(test) {
        return None;
    }
    saved_path().map(|p| p.with_file_name("lcd"))
}

/// Rewrite the list folder from `docs`.
fn save_library(docs: &[Arc<Mutex<Doc>>]) -> Result<std::path::PathBuf, String> {
    let dir = library_dir().ok_or("no APPDATA")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for e in std::fs::read_dir(&dir).map_err(|e| e.to_string())?.flatten() {
        if e.path().extension().map_or(false, |x| x.eq_ignore_ascii_case("gif")) {
            let _ = std::fs::remove_file(e.path());
        }
    }
    for (i, d) in docs.iter().enumerate() {
        let mut d = d.lock().unwrap();
        let bytes = encode_gif(&mut d, true)?;
        std::fs::write(dir.join(format!("{i:02}.gif")), bytes).map_err(|e| e.to_string())?;
        d.dirty = false;
    }
    Ok(dir)
}

#[derive(Clone, Copy, PartialEq)]
enum Act {
    New,
    Import,
    Save,
    Export,
    Upload,
    DeleteCard,
    /// Edit bar "+": pictures picked from disk become frames after the selected one.
    AddFrames,
}

#[cfg(test)]
thread_local! {
    /// Files the "+" picker returns in tests (no dialog there).
    static PICK_PROBE: std::cell::RefCell<Vec<std::path::PathBuf>> = std::cell::RefCell::new(Vec::new());
}

/// Insert the frames of `paths` (any picture or GIF) after frame `at`; returns the status text
/// and the index of the first inserted frame.
fn insert_pictures(ctx: &egui::Context, d: &mut Doc, at: usize, paths: &[std::path::PathBuf]) -> (String, Option<usize>) {
    let (mut pos, mut added, mut first, mut bad) = (at + 1, 0, None, Vec::new());
    for path in paths {
        match std::fs::read(path).map_err(|e| e.to_string()).and_then(|b| import_bytes(&b)) {
            Ok((rgba, hi, delays)) => {
                for ((f, h), ms) in rgba.into_iter().zip(hi).zip(delays) {
                    if d.rgba.len() >= ek375::lcd::MAX_FRAMES {
                        break;
                    }
                    d.insert(ctx, pos, f, h, ms);
                    first.get_or_insert(pos);
                    pos += 1;
                    added += 1;
                }
            }
            Err(e) => bad.push(format!("{}: {e}", path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned()))),
        }
    }
    let mut m = if added > 0 { format!("Đã thêm {added} khung hình") } else { String::new() };
    if !bad.is_empty() {
        if !m.is_empty() {
            m.push_str("; ");
        }
        m.push_str(&format!("Lỗi nhập {}", bad.join(", ")));
    }
    (m, first)
}

#[derive(Clone)]
struct Tex {
    /// The animation list (left panel); `doc` is the selected one.
    lib: Arc<Mutex<Vec<Arc<Mutex<Doc>>>>>,
    doc: Arc<Mutex<Doc>>,
    frames: Vec<TextureHandle>,
    delays: Vec<u32>,
    card_hover: TextureHandle,
    card_normal: TextureHandle,
    item_normal: TextureHandle,
    item_hover: TextureHandle,
    button: TextureHandle,
    checkbox: TextureHandle,
    help: TextureHandle,
    edit_icons: Vec<TextureHandle>,
    field_dark: TextureHandle,
}

#[derive(Clone)]
struct State {
    grid: bool,
    selected: usize,
    hue: f32,
    /// Position (0..1) on the white -> hue -> dark ramp of the square.
    pos: f32,
    custom: Option<[u8; 3]>,
    touched: bool,
    text: String,
    font_size: u32,
    /// "Xem trước" tab active: the canvas plays the animation instead of showing `selected`.
    preview: bool,
    playing: bool,
    /// First frame shown in the filmstrip (scrolls with the mouse wheel).
    base: usize,
    canvas: Playhead,
    thumb: Playhead,
    /// Filmstrip badge being edited: frame index and the text typed so far.
    edit_delay: Option<(usize, String)>,
    /// Status line (text, time it was set) and the time the upload finished.
    msg: Option<(String, f64)>,
    done_at: f64,
    /// Canvas tool: 0 none, 1 brush, 2 eraser.
    tool: u8,
    /// Last painted point (frame pixels) of the stroke in progress.
    last_pt: Option<egui::Pos2>,
    /// Font size box text.
    font_buf: String,
    /// Selected card of the animation list and the list's scroll offset (px).
    cur: usize,
    list_top: f32,
}

/// Frame edits run after all widgets (like the file actions).
#[derive(Clone, Copy, PartialEq)]
enum Edit {
    Text,
    /// Insert a copy of the selected frame after it.
    CopyPrev,
    Undo,
    Delete,
}

/// Colour picked on the right panel.
fn current_rgb(st: &State) -> [u8; 3] {
    if let Some(c) = st.custom {
        return c;
    }
    let hc = hsv_to_rgb(st.hue, 1.0, 1.0);
    let dark = hc.map(|v| (v as f32 * SV_DARK) as u8);
    let ramp = |a: [u8; 3], b: [u8; 3], t: f32| [0, 1, 2].map(|k| (a[k] as f32 + (b[k] as f32 - a[k] as f32) * t).round() as u8);
    if st.pos <= SV_MID {
        ramp([255; 3], hc, st.pos / SV_MID)
    } else {
        ramp(hc, dark, (st.pos - SV_MID) / (1.0 - SV_MID))
    }
}

/// Round pen of `pen` px from `a` to `b` (pixels) on a `w x h` RGBA frame.
fn paint_line(f: &mut [u8], w: usize, h: usize, a: egui::Pos2, b: egui::Pos2, c: [u8; 3], pen: f32) {
    let steps = (a.distance(b).ceil() as usize).max(1);
    for s in 0..=steps {
        let q = a + (b - a) * (s as f32 / steps as f32);
        let r = pen / 2.0;
        for y in (q.y - r).floor() as i32..=(q.y + r).ceil() as i32 {
            for x in (q.x - r).floor() as i32..=(q.x + r).ceil() as i32 {
                if (0..w as i32).contains(&x) && (0..h as i32).contains(&y) && egui::pos2(x as f32 + 0.5, y as f32 + 0.5).distance(q) <= r.max(0.71) {
                    let i = (y as usize * w + x as usize) * 4;
                    f[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
                }
            }
        }
    }
}

/// Position of a GIF player: current frame and the time (seconds) it is due to advance.
#[derive(Clone, Copy, Default)]
struct Playhead {
    cur: usize,
    next_at: f64,
}

impl Playhead {
    /// Advance to `now`, honouring each frame's own delay; returns seconds until the next change.
    fn step(&mut self, now: f64, delays: &[u32]) -> f64 {
        let n = delays.len().max(1);
        let dur = |i: usize| (delays.get(i).copied().unwrap_or(40).max(20) as f64) / 1000.0;
        if self.next_at == 0.0 || now - self.next_at > 1.0 {
            self.next_at = now + dur(self.cur);
        }
        while now >= self.next_at {
            self.cur = (self.cur + 1) % n;
            self.next_at += dur(self.cur);
        }
        self.next_at - now
    }
}

fn load(ctx: &egui::Context, name: &str, bytes: &[u8]) -> TextureHandle {
    let img = image::load_from_memory(bytes).expect("embedded png").to_rgba8();
    let ci = ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
    ctx.load_texture(name, ci, TextureOptions::LINEAR)
}

fn load_tex(ctx: &egui::Context, frozen: bool) -> Tex {
    // Live mode restores the animation saved with "Lưu GIF"; screenshots always use the bundled one.
    // The list folder first (one card per file), else the older single saved file.
    let mut saved: Vec<Frames> = Vec::new();
    if !frozen {
        if let Some(dir) = library_dir() {
            let mut files: Vec<_> = std::fs::read_dir(dir).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default();
            files.retain(|p: &std::path::PathBuf| p.extension().map_or(false, |x| x.eq_ignore_ascii_case("gif")));
            files.sort();
            saved = files.iter().filter_map(|p| std::fs::read(p).ok()).filter_map(|b| import_bytes(&b).ok()).collect();
        }
        if saved.is_empty() {
            saved.extend(saved_path().and_then(|p| std::fs::read(p).ok()).and_then(|b| import_bytes(&b).ok()));
        }
    }
    let mut rest: Vec<Arc<Mutex<Doc>>> = saved.drain(1.min(saved.len())..).map(|(r, h, d)| Arc::new(Mutex::new(Doc::from_frames(ctx, r, h, d)))).collect();
    let (rgba, hi, delays) = saved.pop().unwrap_or_else(|| {
        let gif = lcd_gif::decode(crate::res::led_gif(), usize::MAX);
        if let Some(g) = gif.filter(|g| !g.frames.is_empty() && g.w == 160 && g.h == 96) {
            (g.frames.iter().map(|f| f.rgba.clone()).collect(), Vec::new(), g.frames.iter().map(|f| f.delay_ms).collect())
        } else {
            // No bundled animation: a built-in one (a rainbow sweep behind the model name).
            const N: usize = 24;
            let f = |i: usize| -> Vec<u8> {
                let mut px: Vec<u8> = (0..160 * 96)
                    .flat_map(|p| {
                        let (x, y) = ((p % 160) as f32, (p / 160) as f32);
                        let [r, g, b] = hsv_to_rgb((x + y * 0.5) / 220.0 + i as f32 / N as f32, 0.85, 0.55);
                        [r, g, b, 255]
                    })
                    .collect();
                crate::res::draw_text_rgba(&mut px, 160, 96, "EK375", crate::res::FONT_EXTRABOLD, 34.0, [255, 255, 255], 30.0, 22.0);
                px
            };
            ((0..N).map(f).collect(), Vec::new(), vec![80; N])
        }
    });
    let doc = Doc::from_frames(ctx, rgba, hi, delays);
    let (frames, delays) = (doc.tex.clone(), doc.delays.clone());
    let doc = Arc::new(Mutex::new(doc));
    rest.insert(0, doc.clone());
    let lib = Arc::new(Mutex::new(rest));
    let icons: [(&str, &[u8]); 6] = [
        ("lcd_add", skin!("imgbtn_lcd_add.png")),
        ("lcd_copy", skin!("imgbtn_lcd_copy.png")),
        ("lcd_edit", skin!("imgbtn_lcd_edit.png")),
        ("lcd_revoke", skin!("imgbtn_lcd_revoke.png")),
        ("lcd_erase", skin!("imgbtn_lcd_erase.png")),
        ("lcd_del", skin!("imgbtn_lcd_del.png")),
    ];
    Tex {
        lib,
        doc,
        frames,
        delays,
        card_hover: load(ctx, "lcdlist_hover", skin!("lcdlist_item_hover.png")),
        card_normal: load(ctx, "lcdlist_normal", skin!("lcdlist_item_normal.png")),
        item_normal: load(ctx, "imageview_normal", skin!("imageview_item_normal.png")),
        item_hover: load(ctx, "imageview_hover", skin!("imageview_item_hover.png")),
        button: load(ctx, "lcdbutton1", skin!("btn_lcdbutton1.png")),
        checkbox: load(ctx, "btn_checkbox", skin!("btn_checkbox.png")),
        help: load(ctx, "btn_help", skin!("btn_help.png")),
        edit_icons: icons.iter().map(|(n, b)| load(ctx, n, b)).collect(),
        field_dark: load(ctx, "img_edit2", skin!("img_edit2.png")),
    }
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [u8; 3] {
    let h6 = (h.rem_euclid(1.0)) * 6.0;
    let (i, f) = (h6.floor() as i32, h6 - h6.floor());
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    let (r, g, b) = match i % 6 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    [(r * 255.0).round() as u8, (g * 255.0).round() as u8, (b * 255.0).round() as u8]
}

/// Draw `tex` (or one `frame_w`-wide cell of a strip) into `rect`.
fn img(p: &Painter, tex: &TextureHandle, rect: Rect, cell: Option<(usize, usize)>, tint: Color32) {
    let uv = match cell {
        Some((i, n)) => Rect::from_min_max(pos2(i as f32 / n as f32, 0.0), pos2((i + 1) as f32 / n as f32, 1.0)),
        None => Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
    };
    p.image(tex.id(), rect, uv, tint);
}

fn gradient_quad(p: &Painter, r: Rect, c: [Color32; 4]) {
    let mut m = Mesh::default();
    for (pos, col, uv) in [
        (r.left_top(), c[0], pos2(0.0, 0.0)),
        (r.right_top(), c[1], pos2(0.0, 0.0)),
        (r.right_bottom(), c[2], pos2(0.0, 0.0)),
        (r.left_bottom(), c[3], pos2(0.0, 0.0)),
    ] {
        m.vertices.push(Vertex { pos, uv, color: col });
    }
    m.indices.extend([0, 1, 2, 0, 2, 3]);
    p.add(Shape::mesh(m));
}

/// "?" button: the original's help lines (850..=852) as a tooltip.
fn help_tip(ui: &Ui, s: &Shared, id: egui::Id, at: egui::Pos2) {
    let r = ui.interact(Rect::from_min_size(at, vec2(21.0, 21.0)), id, Sense::hover());
    let lines: Vec<String> = (850..=852).map(kb).collect();
    crate::widgets::tip::show(ui, s, &r, &lines.join("\n"));
}

fn text(p: &Painter, pos: egui::Pos2, a: Align2, s: &str, font: egui::FontId, c: Color32, bd: Backdrop) {
    gditext::text(p, pos, a, s, font, c, bd);
}

pub fn show(ui: &mut Ui, s: &mut Shared) {
    let ctx = ui.ctx().clone();
    let id = ui.id().with("lcd_state");
    let mut tex: Tex = ctx.data_mut(|d| d.get_temp::<Tex>(id.with("tex"))).unwrap_or_else(|| {
        let t = load_tex(&ctx, s.frozen);
        ctx.data_mut(|d| d.insert_temp(id.with("tex"), t.clone()));
        t
    });
    let mut st: State = ctx.data_mut(|d| d.get_temp::<State>(id)).unwrap_or(State {
        grid: false,
        selected: 0,
        hue: 0.0,
        pos: 0.0,
        custom: None,
        touched: false,
        text: String::new(),
        font_size: 16,
        preview: false,
        playing: true,
        base: 0,
        canvas: Playhead::default(),
        thumb: Playhead::default(),
        edit_delay: None,
        msg: None,
        done_at: 0.0,
        tool: 0,
        last_pt: None,
        font_buf: "16".into(),
        cur: 0,
        list_top: 0.0,
    });
    let mut edit: Option<Edit> = None;
    // The selected card of the list is the document being edited.
    let lib = tex.lib.clone();
    let cards: Vec<Arc<Mutex<Doc>>> = lib.lock().unwrap().clone();
    st.cur = st.cur.min(cards.len() - 1);
    tex.doc = cards[st.cur].clone();
    {
        // The document may have been edited (import / new / delay): use its current frames.
        let d = tex.doc.lock().unwrap();
        tex.frames = d.tex.clone();
        tex.delays = d.delays.clone();
    }
    let doc = tex.doc.clone();
    st.selected = st.selected.min(tex.frames.len() - 1);
    // Files dropped on the window are imported like "Nhập".
    let dropped: Vec<std::path::PathBuf> = if s.frozen { Vec::new() } else { ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect()) };    let p = ui.painter().clone();
    let white = Color32::WHITE;
    let nframes = tex.frames.len();
    // Playback clocks. Screenshot mode stays on the static first frame.
    let now = ctx.input(|i| i.time);
    let mut wake = f64::MAX;
    if !s.frozen {
        wake = wake.min(st.thumb.step(now, &tex.delays));
        if st.preview && st.playing {
            wake = wake.min(st.canvas.step(now, &tex.delays));
        } else {
            st.canvas.next_at = 0.0;
        }
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(wake.clamp(0.005, 1.0)));
    }
    let mut act: Option<Act> = None;
    let frame0 = &tex.frames[if s.frozen { 0 } else { st.thumb.cur.min(nframes - 1) }];
    let frame_total = if s.frozen { FRAME_COUNT } else { nframes };

    // ---- Panels (grey overlays) --------------------------------------------------------
    // The chrome's panel runs to x=290; this screen's panel ends at 288.
    s.tint(&p, Rect::from_min_max(pos2(288.0, 60.0), pos2(290.0, 719.0)), 0);
    s.tint(&p, Rect::from_min_max(pos2(71.0, 90.0), pos2(288.0, 674.0)), LIST_ALPHA);
    s.tint(&p, Rect::from_min_max(pos2(71.0, 674.0), pos2(288.0, 719.0)), BAR_ALPHA);
    s.tint(&p, Rect::from_min_max(CENTER.min, pos2(CENTER.max.x, 90.0)), PANEL_ALPHA);
    s.tint(&p, Rect::from_min_max(pos2(298.0, 523.0), pos2(928.0, 530.0)), PANEL_ALPHA);
    s.tint(&p, Rect::from_min_max(pos2(298.0, 530.0), pos2(928.0, 674.0)), LIST_ALPHA);
    s.tint(&p, Rect::from_min_max(pos2(298.0, 674.0), pos2(928.0, 719.0)), BAR_ALPHA);
    s.tint(&p, Rect::from_min_max(RIGHT.min, pos2(RIGHT.max.x, 90.0)), PANEL_ALPHA);
    s.tint(&p, Rect::from_min_max(pos2(RIGHT.min.x, 90.0), RIGHT.max), LIST_ALPHA);
    p.rect_filled(CANVAS, 0.0, Color32::BLACK);

    // ---- Left: frame list ---------------------------------------------------------------
    let hdr = theme::semibold(16.0);
    text(&p, pos2(73.0, 74.0), Align2::LEFT_CENTER, &kb(801).replace(" LED:", ""), hdr.clone(), white, Backdrop::Panel(PANEL_ALPHA));
    img(&p, &tex.help, Rect::from_min_size(pos2(259.0, 65.0), vec2(21.0, 21.0)), None, white);
    help_tip(ui, s, id.with("help_left"), pos2(259.0, 65.0));

    // Animation list: one card per animation (selected = orange), scrolls with the wheel.
    const LIST: Rect = Rect { min: pos2(71.0, 90.0), max: pos2(288.0, 674.0) };
    const CARD_STEP: f32 = 141.0;
    if !s.frozen && ui.rect_contains_pointer(LIST) {
        let dy = ctx.input(|i| i.raw_scroll_delta.y);
        let max_top = (cards.len() as f32 * CARD_STEP + 21.0 - LIST.height()).max(0.0);
        st.list_top = (st.list_top - dy).clamp(0.0, max_top);
    }
    let lp = p.with_clip_rect(LIST);
    let mut pick_card = None;
    for (k, c) in cards.iter().enumerate() {
        let y = 111.0 + k as f32 * CARD_STEP - st.list_top;
        if y > LIST.max.y || y + 131.0 < LIST.min.y {
            continue;
        }
        let card = Rect::from_min_size(pos2(85.0, y), vec2(175.0, 131.0));
        let sel = k == st.cur;
        let (thumb, count) = if sel {
            (frame0.clone(), frame_total)
        } else {
            let d = c.lock().unwrap();
            (d.tex[0].clone(), d.rgba.len())
        };
        if sel {
            img(&lp, &tex.card_hover, card, None, white);
        } else {
            img(&lp, &tex.card_normal, Rect::from_min_size(pos2(86.0, y + 1.0), vec2(174.0, 129.0)), None, white);
        }
        img(&lp, &thumb, Rect::from_min_size(pos2(92.0, y + 8.0), vec2(160.0, 96.0)), None, white);
        let (fg, band) = if sel { (Color32::BLACK, [244, 98, 0]) } else { (white, [95, 95, 95]) };
        text(&lp, pos2(168.0, y + 119.0), Align2::CENTER_CENTER, &format!("Số khung: {count}"), theme::regular(15.0), fg, Backdrop::Flat(band));
        let r = ui.interact(card.intersect(LIST), id.with(("card", k)), Sense::click());
        if r.clicked() && !s.frozen && !sel {
            pick_card = Some(k);
        }
    }
    if let Some(k) = pick_card {
        st.cur = k;
        st.selected = 0;
        st.base = 0;
        st.canvas = Playhead::default();
        st.thumb = Playhead::default();
        st.edit_delay = None;
        st.last_pt = None;
    }

    for (label, cx, hit) in [(kb(803), 106.0, Rect::from_min_max(pos2(71.0, 675.0), pos2(140.0, 719.0))), (kb(804), 175.0, Rect::from_min_max(pos2(142.0, 675.0), pos2(210.0, 719.0)))] {
        let r = ui.interact(hit, id.with(("lcdleft", cx as i32)), Sense::click());
        if r.clicked() && !s.frozen {
            // 803 "Mới" = new empty animation, 804 "Nhập" = import a GIF/PNG file.
            act = Some(if cx < 140.0 { Act::New } else { Act::Import });
        }
        let hv = s.hovered(&r);
        text(&p, pos2(cx, 700.0), Align2::CENTER_CENTER, &label, theme::semibold(18.0), if hv { ACCENT } else { white }, Backdrop::Panel(BAR_ALPHA));
    }
    for x in [140.5, 210.5] {
        p.line_segment([pos2(x, 690.0), pos2(x, 711.0)], Stroke::new(1.0_f32, Color32::from_gray(0x5A)));
    }
    // "Xóa" deletes the selected animation; greyed while it is the only one (as in the reference).
    let can_del = !s.frozen && cards.len() > 1;
    let dr = ui.interact(Rect::from_min_max(pos2(212.0, 675.0), pos2(288.0, 719.0)), id.with("lcd_del"), Sense::click());
    if dr.clicked() && can_del {
        act = Some(Act::DeleteCard);
    }
    let del_col = if !can_del { Color32::from_gray(0x86) } else if s.hovered(&dr) { ACCENT } else { white };
    text(&p, pos2(246.0, 700.0), Align2::CENTER_CENTER, &kb(805), if can_del { theme::semibold(18.0) } else { theme::regular(18.0) }, del_col, Backdrop::Panel(BAR_ALPHA));

    // ---- Centre toolbar -----------------------------------------------------------------
    let tb = theme::semibold(16.0);
    text(&p, pos2(313.0, 74.0), Align2::LEFT_CENTER, &kb(806).replace(" ảnh:", ""), tb.clone(), white, Backdrop::Panel(PANEL_ALPHA));
    let cb = Rect::from_min_size(pos2(450.0, 66.0), vec2(18.0, 18.0));
    let r = ui.interact(cb.expand(3.0), id.with("grid"), Sense::click());
    if r.clicked() {
        st.grid = !st.grid;
    }
    img(&p, &tex.checkbox, cb, Some((if st.grid { 2 } else if s.hovered(&r) { 1 } else { 0 }, 8)), white);
    text(&p, pos2(479.0, 74.0), Align2::LEFT_CENTER, &kb(862), tb.clone(), white, Backdrop::Panel(PANEL_ALPHA));
    let edit_hit = ui.interact(Rect::from_min_max(pos2(540.0, 62.0), pos2(640.0, 88.0)), id.with("tab_edit"), Sense::click());
    let prev_hit = ui.interact(Rect::from_min_max(pos2(644.0, 62.0), pos2(760.0, 88.0)), id.with("tab_preview"), Sense::click());
    if edit_hit.clicked() {
        st.preview = false;
    }
    if prev_hit.clicked() {
        st.preview = true;
        st.playing = true;
        st.canvas = Playhead { cur: st.selected, next_at: 0.0 };
    }
    text(&p, pos2(589.0, 75.0), Align2::CENTER_CENTER, &kb(808), theme::regular(16.5), if st.preview { white } else { ACCENT }, Backdrop::Panel(PANEL_ALPHA));
    p.line_segment([pos2(640.5, 66.0), pos2(640.5, 85.0)], Stroke::new(1.0_f32, white));
    text(&p, pos2(649.0, 75.0), Align2::LEFT_CENTER, &kb(809), if st.preview { theme::regular(16.5) } else { tb }, if st.preview { ACCENT } else { white }, Backdrop::Panel(PANEL_ALPHA));
    img(&p, &tex.help, Rect::from_min_size(pos2(884.0, 65.0), vec2(21.0, 21.0)), None, white);
    help_tip(ui, s, id.with("help_center"), pos2(884.0, 65.0));

    // ---- Canvas -------------------------------------------------------------------------
    let shown_idx = if st.preview { st.canvas.cur } else { st.selected }.min(nframes - 1);
    // The frame's sharp view copy (480 x 288) drawn 1:1 (the window runs at 1 px per point), so
    // nothing is stretched: no blur and no blocky pixels.
    let k = HI as f32;
    let ir = Rect::from_center_size(CANVAS.center(), vec2(HW as f32, HH as f32));
    let ir = Rect::from_min_size(pos2(ir.min.x.round(), ir.min.y.round()), ir.size());
    let shown = doc.lock().unwrap().hi_tex(&ctx, shown_idx);
    img(&p, &shown, ir, None, white);
    // Brush / eraser strokes on the edited frame ("Sửa đổi" tab).
    if !s.frozen && !st.preview && st.tool != 0 {
        let cr = ui.interact(ir, id.with("canvas_paint"), Sense::click_and_drag());
        if cr.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        let down = cr.is_pointer_button_down_on() || cr.clicked();
        if let Some(pt) = cr.interact_pointer_pos().filter(|_| down) {
            let q = pos2((pt.x - ir.min.x) / k, (pt.y - ir.min.y) / k);
            let c = if st.tool == 2 { [0, 0, 0] } else { current_rgb(&st) };
            let mut d = doc.lock().unwrap();
            if st.last_pt.is_none() {
                d.snapshot(shown_idx);
            }
            let a = st.last_pt.unwrap_or(q);
            let pen = if st.tool == 2 { 6.0 } else { 2.0 };
            if let Some(f) = d.rgba.get_mut(shown_idx) {
                paint_line(f, 160, 96, a, q, c, pen);
            }
            // The same stroke on the view copy, at its scale (smooth edges there).
            let hf = d.hi_px(shown_idx);
            paint_line(hf, HW, HH, pos2(a.x * k, a.y * k), pos2(q.x * k, q.y * k), c, pen * k);
            d.refresh(shown_idx);
            st.last_pt = Some(q);
        } else {
            st.last_pt = None;
        }
    }
    if st.preview {
        // Click the canvas to pause / resume; a play triangle marks the paused state.
        if ui.interact(CANVAS, id.with("canvas_play"), Sense::click()).clicked() {
            st.playing = !st.playing;
            st.canvas.next_at = 0.0;
        }
        if !st.playing {
            let c = ir.center();
            let tri = vec![c + vec2(-9.0, -13.0), c + vec2(-9.0, 13.0), c + vec2(14.0, 0.0)];
            p.add(Shape::convex_polygon(tri, Color32::from_rgba_unmultiplied(255, 255, 255, 200), Stroke::NONE));
        }
    }
    if st.grid {
        let gs = Stroke::new(1.0_f32, Color32::from_white_alpha(40));
        let mut x = ir.min.x;
        while x <= ir.max.x {
            p.line_segment([pos2(x, ir.min.y), pos2(x, ir.max.y)], gs);
            x += 8.0 * k;
        }
        let mut y = ir.min.y;
        while y <= ir.max.y {
            p.line_segment([pos2(ir.min.x, y), pos2(ir.max.x, y)], gs);
            y += 8.0 * k;
        }
    }

    // ---- Filmstrip ----------------------------------------------------------------------
    let strip_clip = Rect::from_min_max(pos2(298.0, 523.0), pos2(928.0, 675.0));
    let sp = p.with_clip_rect(strip_clip);
    if !s.frozen && ui.rect_contains_pointer(strip_clip) {
        let dy = ctx.input(|i| i.raw_scroll_delta.y);
        if dy != 0.0 {
            let maxb = nframes.saturating_sub(ITEM_X.len());
            st.base = if dy < 0.0 { (st.base + 1).min(maxb) } else { st.base.saturating_sub(1) };
        }
    }
    for (i, &x) in ITEM_X.iter().enumerate() {
        // Screenshot mode keeps the reference layout (frames 0,1,2,2); live mode scrolls.
        // Slots past the last frame stay empty (a one-frame image shows one item).
        if !s.frozen && st.base + i >= nframes {
            break;
        }
        let n = if s.frozen { i.min(STRIP_FRAMES - 1) } else { st.base + i };
        let sel = if s.frozen { i == st.selected } else { n == st.selected };
        let rect = if sel { Rect::from_min_size(pos2(x, 540.0), vec2(184.0, 108.0)) } else { Rect::from_min_size(pos2(x, 540.0), vec2(182.0, 106.0)) };
        let r = ui.interact(rect.intersect(strip_clip), id.with(("item", i)), Sense::click());
        if r.clicked() && (!s.frozen || i < STRIP_FRAMES) {
            st.selected = n;
            st.canvas = Playhead { cur: n, next_at: 0.0 };
        }
        img(&sp, if sel { &tex.item_hover } else { &tex.item_normal }, rect, None, white);
        let ir = Rect::from_min_size(pos2(rect.min.x + 11.0, 546.0), vec2(160.0, 96.0));
        img(&sp, &tex.frames[n], ir, None, white);
        let badge = Rect::from_min_max(pos2(rect.max.x - 41.0, 626.0), pos2(rect.max.x, 648.0));
        sp.rect_filled(badge, Rounding { nw: 4.0, ne: 0.0, sw: 0.0, se: 4.0 }, ACCENT);
        let editing = st.edit_delay.as_ref().map_or(false, |(k, _)| *k == n) && !s.frozen;
        if editing {
            // Enter = this frame, Ctrl+Enter = all frames (strings 825/826), Esc = cancel; 30..=500 ms.
            let buf = &mut st.edit_delay.as_mut().unwrap().1;
            let te = ui.put(
                badge.intersect(strip_clip),
                egui::TextEdit::singleline(buf).frame(false).font(theme::semibold(14.0)).text_color(Color32::BLACK).horizontal_align(egui::Align::Center).desired_width(40.0),
            );
            te.request_focus();
            let (enter, esc, ctrl) = ctx.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape), i.modifiers.command));
            if enter || esc || te.lost_focus() {
                if !esc {
                    if let Ok(v) = buf.trim().parse::<u32>() {
                        let v = v.clamp(ek375::lcd::DELAY_MIN_MS, ek375::lcd::DELAY_MAX_MS);
                        let mut d = doc.lock().unwrap();
                        if ctrl {
                            d.delays.iter_mut().for_each(|x| *x = v);
                        } else if let Some(x) = d.delays.get_mut(n) {
                            *x = v;
                        }
                        d.dirty = true;
                    }
                }
                st.edit_delay = None;
            }
        } else {
            text(&sp, badge.center(), Align2::CENTER_CENTER, &tex.delays[n].to_string(), theme::semibold(14.0), Color32::BLACK, Backdrop::flat(ACCENT));
            if !s.frozen && !(s.frozen && i >= STRIP_FRAMES) {
                let br = ui.interact(badge.intersect(strip_clip), id.with(("badge", i)), Sense::click());
                if br.clicked() {
                    st.selected = n;
                    st.edit_delay = Some((n, tex.delays[n].to_string()));
                }
                crate::widgets::tip::show(ui, s, &br, &kb(807));
            }
        }
    }
    #[cfg(test)]
    STRIP_PROBE.with(|c| c.set(if s.frozen { ITEM_X.len() } else { nframes.saturating_sub(st.base).min(ITEM_X.len()) }));
    // Scrollbar: a 100 px thumb on a 305..925 track; drag it or click the track to jump.
    const TRACK_X0: f32 = 305.0;
    const TRACK_X1: f32 = 925.0;
    const THUMB_W: f32 = 100.0;
    let maxb = nframes.saturating_sub(ITEM_X.len());
    let travel = TRACK_X1 - TRACK_X0 - THUMB_W;
    if !s.frozen && maxb > 0 {
        let track = Rect::from_min_max(pos2(TRACK_X0, 652.0), pos2(TRACK_X1, 673.0));
        let r = ui.interact(track, id.with("strip_scroll"), Sense::click_and_drag());
        if let Some(pt) = r.interact_pointer_pos().filter(|_| r.is_pointer_button_down_on() || r.clicked()) {
            // Centre the thumb under the pointer.
            let f = ((pt.x - TRACK_X0 - THUMB_W / 2.0) / travel).clamp(0.0, 1.0);
            st.base = (f * maxb as f32).round() as usize;
        }
    }
    st.base = st.base.min(maxb);
    #[cfg(test)]
    SCROLL_PROBE.with(|p| p.set((st.base, maxb)));
    #[cfg(test)]
    DOC_PROBE.with(|p| *p.borrow_mut() = Some(doc.clone()));
    #[cfg(test)]
    CARDS_PROBE.with(|c| c.set(lib.lock().unwrap().len()));
    let thumb_x = if s.frozen || maxb == 0 { TRACK_X0 } else { TRACK_X0 + travel * st.base as f32 / maxb as f32 };
    p.line_segment([pos2(TRACK_X0, 662.5), pos2(TRACK_X1, 662.5)], Stroke::new(1.0_f32, Color32::from_gray(36)));
    p.rect_filled(Rect::from_min_size(pos2(thumb_x, 660.0), vec2(THUMB_W, 5.0)), 2.5, Color32::from_rgb(221, 198, 19));

    // ---- Text bar -----------------------------------------------------------------------
    text(&p, pos2(313.0, 697.0), Align2::LEFT_CENTER, &kb(810), theme::semibold(16.0), white, Backdrop::Panel(BAR_ALPHA));
    let input = Rect::from_min_max(pos2(390.0, 685.0), pos2(593.0, 710.0));
    p.rect_filled(input, Rounding::same(3.0), Color32::from_gray(48));
    // Hint 811 sized to the box (the original cut it mid-word).
    let (hint_font, hint_cut) = gditext::fit(&p, &kb(811), theme::regular(16.0), input.width() - 38.0);
    let hint = hint_cut.unwrap_or_else(|| kb(811));
    let te = ui.put(
        Rect::from_min_max(input.min + vec2(4.0, 0.0), input.max - vec2(30.0, 0.0)),
        egui::TextEdit::singleline(&mut st.text)
            .hint_text(egui::RichText::new(hint).size(hint_font.size).color(Color32::from_gray(0x80)))
            .frame(false)
            .font(theme::regular(16.0))
            .vertical_align(egui::Align::Center),
    );
    // Enter (or the tick) writes the text onto the edited frame.
    if te.lost_focus() && ctx.input(|i| i.key_pressed(egui::Key::Enter)) && !s.frozen {
        edit = Some(Edit::Text);
    }
    let tick = ui.interact(Rect::from_center_size(pos2(575.5, 697.5), vec2(22.0, 22.0)), id.with("text_ok"), Sense::click());
    if tick.clicked() && !s.frozen {
        edit = Some(Edit::Text);
    }
    // tick icon (grey, thin)
    let c = pos2(575.5, 697.5);
    p.add(Shape::line(vec![c + vec2(-7.0, 0.0), c + vec2(-3.0, 4.0), c + vec2(6.0, -4.0)], Stroke::new(1.5_f32, Color32::from_gray(0x9A))));
    text(&p, pos2(602.0, 697.0), Align2::LEFT_CENTER, kb(860).trim_end_matches(':'), theme::semibold(16.0), white, Backdrop::Panel(BAR_ALPHA));
    let fs = Rect::from_min_max(pos2(661.0, 685.0), pos2(730.0, 710.0));
    p.rect_filled(fs, 0.0, Color32::from_gray(48));
    if s.frozen {
        text(&p, fs.center(), Align2::CENTER_CENTER, &st.font_size.to_string(), theme::semibold(16.0), Color32::from_gray(0x80), Backdrop::Flat([48; 3]));
    } else {
        // Font size of the text tool (8..=72), typed in place.
        let font = theme::semibold(16.0);
        let w = gditext::measure(&p, &st.font_buf, &font).x;
        let r = gditext::edit(ui, fs, &mut st.font_buf, "", font, Color32::from_gray(0xC0), Color32::from_gray(0x80), Backdrop::Flat([48; 3]), vec2((fs.width() - w) / 2.0, -1.0));
        if r.changed() {
            st.font_buf.retain(|c| c.is_ascii_digit());
            st.font_buf.truncate(2);
            if let Ok(v) = st.font_buf.parse::<u32>() {
                st.font_size = v.clamp(8, 72);
            }
        }
        if r.lost_focus() {
            st.font_buf = st.font_size.to_string();
        }
    }
    // Edit tools: enabled on the "Sửa đổi" tab (the reference screenshot shows them greyed).
    let editable = !s.frozen && !st.preview;
    let (can_undo, can_delete) = {
        let d = doc.lock().unwrap();
        (!d.undo.is_empty(), d.rgba.len() > 1)
    };
    for (i, cx) in [747.0, 777.0, 806.0, 836.0, 868.0, 898.0].iter().enumerate() {
        // Tooltips: 814 new frame, 815 copy previous frame, 816 brush, 885 undo, 817 eraser, 818 delete frame.
        let tip_r = Rect::from_center_size(pos2(*cx, 697.5), vec2(26.0, 26.0));
        let tip_resp = ui.interact(tip_r, id.with(("edit_icon", i)), Sense::click());
        crate::widgets::tip::show(ui, s, &tip_resp, &kb([814, 815, 816, 885, 817, 818][i]));
        let enabled = editable && match i { 3 => can_undo, 5 => can_delete, _ => true };
        if enabled && tip_resp.clicked() {
            match i {
                0 => act = Some(Act::AddFrames),
                1 => edit = Some(Edit::CopyPrev),
                2 => st.tool = if st.tool == 1 { 0 } else { 1 },
                3 => edit = Some(Edit::Undo),
                4 => st.tool = if st.tool == 2 { 0 } else { 2 },
                _ => edit = Some(Edit::Delete),
            }
        }
        let active = (i == 2 && st.tool == 1) || (i == 4 && st.tool == 2);
        let frame = if !enabled { 3 } else if active { 2 } else if s.hovered(&tip_resp) { 1 } else { 0 };
        let t = &tex.edit_icons[i];
        let w = t.size()[0] as f32 / 4.0;
        let ir = Rect::from_center_size(pos2(*cx, 697.5), vec2(w, t.size()[1] as f32));
        img(&p, t, ir, Some((frame, 4)), white);
    }

    // ---- Right: colour settings ---------------------------------------------------------
    text(&p, pos2(952.0, 74.0), Align2::LEFT_CENTER, &kb(812), hdr, white, Backdrop::Panel(PANEL_ALPHA));
    // The square is a horizontal ramp: white -> pure hue (at SV_MID) -> darkened hue.
    let hc = hsv_to_rgb(st.hue, 1.0, 1.0);
    let base = Color32::from_rgb(hc[0], hc[1], hc[2]);
    let dark = Color32::from_rgb((hc[0] as f32 * SV_DARK) as u8, (hc[1] as f32 * SV_DARK) as u8, (hc[2] as f32 * SV_DARK) as u8);
    let xm = SV.min.x + SV.width() * SV_MID;
    gradient_quad(&p, Rect::from_min_max(SV.min, pos2(xm, SV.max.y)), [white, base, base, white]);
    gradient_quad(&p, Rect::from_min_max(pos2(xm, SV.min.y), SV.max), [base, dark, dark, base]);
    let sv = ui.interact(SV, id.with("sv"), Sense::click_and_drag());
    if let Some(pt) = sv.interact_pointer_pos().filter(|_| sv.is_pointer_button_down_on()) {
        st.pos = ((pt.x - SV.min.x) / SV.width()).clamp(0.0, 1.0);
        st.custom = None;
        st.touched = true;
    }
    // Hue bar.
    {
        let stops = [Color32::from_rgb(255, 0, 0), Color32::from_rgb(255, 255, 0), Color32::from_rgb(0, 255, 0), Color32::from_rgb(0, 255, 255), Color32::from_rgb(0, 0, 255), Color32::from_rgb(255, 0, 255), Color32::from_rgb(255, 0, 0)];
        let w = HUE.width() / 6.0;
        for k in 0..6 {
            let r = Rect::from_min_size(pos2(HUE.min.x + w * k as f32, HUE.min.y), vec2(w, HUE.height()));
            gradient_quad(&p, r, [stops[k], stops[k + 1], stops[k + 1], stops[k]]);
        }
        let hr = ui.interact(HUE, id.with("hue"), Sense::click_and_drag());
        if let Some(pt) = hr.interact_pointer_pos().filter(|_| hr.is_pointer_button_down_on()) {
            st.hue = ((pt.x - HUE.min.x) / HUE.width()).clamp(0.0, 0.999);
            st.custom = None;
            st.touched = true;
        }
        if st.touched {
            let x = HUE.min.x + st.hue * HUE.width();
            p.rect_stroke(Rect::from_center_size(pos2(x, HUE.center().y), vec2(6.0, HUE.height() + 2.0)), 1.0, Stroke::new(1.5_f32, white));
            let q = pos2(SV.min.x + st.pos * SV.width(), SV.center().y);
            p.circle_stroke(q, 5.0, Stroke::new(1.5_f32, white));
        }
    }
    let ramp = |a: Color32, b: Color32, t: f32| -> [u8; 3] {
        let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
        [m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b())]
    };
    let rgb = st.custom.unwrap_or_else(|| if st.pos <= SV_MID { ramp(white, base, st.pos / SV_MID) } else { ramp(base, dark, (st.pos - SV_MID) / (1.0 - SV_MID)) });
    let lbl = theme::semibold(14.0);
    for (k, (name, lx, fx)) in [("R", 963.0, 976.0), ("G", 1036.0, 1049.0), ("B", 1110.0, 1122.0)].iter().enumerate() {
        text(&p, pos2(*lx, 395.0), Align2::LEFT_CENTER, name, lbl.clone(), white, Backdrop::Panel(LIST_ALPHA));
        let f = Rect::from_min_size(pos2(*fx, 382.0), vec2(52.0, 25.0));
        p.rect_filled(f, Rounding::same(2.0), Color32::from_gray(210));
        p.rect_filled(f.shrink(1.0), Rounding::same(1.0), Color32::from_gray(235));
        text(&p, f.center(), Align2::CENTER_CENTER, &rgb[k].to_string(), theme::regular(16.0), Color32::from_gray(0x76), Backdrop::Flat([235; 3]));
    }
    for (i, c) in SWATCHES.iter().enumerate() {
        let r = Rect::from_min_size(pos2([960.0, 997.0, 1033.0, 1069.0, 1106.0, 1144.0][i], 425.0), vec2(28.0, 28.0));
        p.rect_filled(r, 0.0, Color32::from_gray(127));
        p.rect_filled(r.shrink(1.0), 0.0, *c);
        if ui.interact(r, id.with(("sw", i)), Sense::click()).clicked() {
            st.custom = Some([c.r(), c.g(), c.b()]);
        }
    }
    // Buttons.
    let dirty = doc.lock().unwrap().dirty;
    let upload_progress = crate::screens::device_hook_lcd::progress();
    let btns: [(f32, f32, String, bool, bool); 4] = [
        (580.0, 30.0, kb(827), true, false),
        // "Lưu GIF" is greyed until the animation has been edited (as in the reference).
        (615.0, 30.0, kb(819), dirty, false),
        (650.0, 30.0, kb(820), true, false),
        (686.0, 26.0, kb(821), true, true),
    ];
    for (i, (y, h, label, enabled, solid)) in btns.iter().enumerate() {
        let r = Rect::from_min_size(pos2(if *solid { 961.0 } else { 960.0 }, *y), vec2(if *solid { 213.0 } else { 215.0 }, *h));
        let resp = ui.interact(r, id.with(("btn", i)), Sense::click());
        if i == 3 {
            // 848 "Lưu dữ liệu và tải lên ảnh động khởi động".
            crate::widgets::tip::show(ui, s, &resp, &kb(848));
        }
        // "Hiệu chỉnh thời gian" (kb 827): sync the keyboard clock (0x28) via the device service.
        if i == 0 && resp.clicked() && !s.frozen {
            crate::live::send(crate::live::DeviceCmd::SyncTime(None));
        }
        if resp.clicked() && !s.frozen && *enabled {
            match i {
                1 => act = Some(Act::Save),
                2 => act = Some(Act::Export),
                3 => act = Some(Act::Upload),
                _ => {}
            }
        }
        let hv = *enabled && s.hovered(&resp);
        if *solid {
            p.rect_filled(r, Rounding::same(3.0), Color32::from_rgb(90, 90, 89));
            p.rect_filled(r.shrink(1.0), Rounding::same(2.0), Color32::from_rgb(0x47, 0x45, 0x3F));
        } else {
            let _ = &tex.button;
            let c = if hv { Color32::from_rgb(0xE0, 0x7A, 0x30) } else { Color32::from_rgb(199, 107, 45) };
            // Crisp 1px rounded outline, drawn pixel by pixel.
            let dot = |x: f32, y: f32, w: f32, h: f32| p.rect_filled(Rect::from_min_size(pos2(x, y), vec2(w, h)), 0.0, c);
            let (x0, y0, w_, h_) = (r.min.x, r.min.y, r.width(), r.height());
            dot(x0 + 3.0, y0, w_ - 6.0, 1.0);
            dot(x0 + 3.0, y0 + h_ - 1.0, w_ - 6.0, 1.0);
            dot(x0, y0 + 3.0, 1.0, h_ - 6.0);
            dot(x0 + w_ - 1.0, y0 + 3.0, 1.0, h_ - 6.0);
            for (cx, cy) in [(0.0, 0.0), (w_ - 1.0, 0.0), (0.0, h_ - 1.0), (w_ - 1.0, h_ - 1.0)] {
                let sx = if cx == 0.0 { 1.0 } else { -1.0 };
                let sy = if cy == 0.0 { 1.0 } else { -1.0 };
                dot(x0 + cx + sx, y0 + cy + 2.0 * sy, 1.0, 1.0);
                dot(x0 + cx + 2.0 * sx, y0 + cy + sy, 1.0, 1.0);
            }
        }
        let mut label = label.clone();
        if i == 3 {
            use crate::screens::device_hook_lcd::Progress;
            match upload_progress {
                Progress::Running(done, total) => {
                    // Progress bar over the button; chunks done of total (0x4237A0 SetProgress).
                    let frac = if total == 0 { 0.0 } else { done as f32 / total as f32 };
                    let bar = Rect::from_min_size(r.min + vec2(1.0, 1.0), vec2((r.width() - 2.0) * frac, r.height() - 2.0));
                    p.rect_filled(bar, Rounding::same(2.0), Color32::from_rgb(0x8A, 0x45, 0x10));
                    label = format!("{}%", (frac * 100.0) as u32);
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                }
                Progress::Done(ok) => {
                    label = if ok { "Đã tải lên".to_string() } else { "Lỗi tải lên".to_string() };
                    if st.done_at == 0.0 {
                        st.done_at = now.max(0.001);
                    } else if now - st.done_at > 3.0 {
                        st.done_at = 0.0;
                        crate::screens::device_hook_lcd::clear();
                    }
                    ctx.request_repaint_after(std::time::Duration::from_millis(500));
                }
                Progress::Idle => {}
            }
        }
        let col = if *enabled { Color32::BLACK } else { Color32::from_gray(0x80) };
        let label = &label;
        let nudge = match label.as_str() { "Lưu GIF" => vec2(-1.0, 0.0), "Tải lên bàn phím" => vec2(0.0, 1.0), _ => vec2(0.0, 0.0) };
        text(&p, r.center() - vec2(0.0, 1.0) + nudge, Align2::CENTER_CENTER, label, theme::semibold(16.0), col, if *solid { Backdrop::Flat([0x47, 0x45, 0x3F]) } else { Backdrop::Panel(LIST_ALPHA) });
    }

    // ---- Frame edits ----------------------------------------------------------------------
    if let Some(e) = edit {
        let mut d = doc.lock().unwrap();
        let n = st.selected.min(d.rgba.len().saturating_sub(1));
        match e {
            Edit::Text => {
                let line = st.text.trim().to_owned();
                if !line.is_empty() {
                    // Centred on the frame, in the picked colour and size.
                    let font = theme::regular(st.font_size as f32);
                    let size = gditext::measure(&p, &line, &font);
                    let c = current_rgb(&st);
                    d.snapshot(n);
                    let col = Color32::from_rgb(c[0], c[1], c[2]);
                    let drawn = gditext::draw_into(&mut d.rgba[n], 160, 96, &line, &font, col, ((160.0 - size.x) / 2.0).round(), ((96.0 - size.y) / 2.0).round());
                    if drawn {
                        // The same text on the view copy at its scale, so it is sharp there.
                        let hfont = theme::regular((st.font_size as usize * HI) as f32);
                        let hsize = gditext::measure(&p, &line, &hfont);
                        let hf = d.hi_px(n);
                        gditext::draw_into(hf, HW, HH, &line, &hfont, col, ((HW as f32 - hsize.x) / 2.0).round(), ((HH as f32 - hsize.y) / 2.0).round());
                        d.refresh(n);
                        st.text.clear();
                    } else {
                        d.undo.pop();
                    }
                }
            }
            Edit::CopyPrev => {
                if !d.rgba.is_empty() && d.rgba.len() < ek375::lcd::MAX_FRAMES {
                    let delay = d.delays[n];
                    let (px, hi) = (d.rgba[n].clone(), d.hi[n].clone());
                    d.insert(&ctx, n + 1, px, hi, delay);
                    st.selected = n + 1;
                    st.canvas = Playhead { cur: st.selected, next_at: 0.0 };
                    st.edit_delay = None;
                    // Keep the new frame visible in the filmstrip.
                    if st.selected >= st.base + ITEM_X.len() {
                        st.base = st.selected + 1 - ITEM_X.len();
                    }
                }
            }
            Edit::Undo => {
                if let Some((i, px, hi)) = d.undo.pop() {
                    if i < d.rgba.len() {
                        d.rgba[i] = px;
                        if hi.is_none() {
                            d.htex[i] = None;
                        }
                        d.hi[i] = hi;
                        d.refresh(i);
                    }
                }
            }
            Edit::Delete => {
                if d.rgba.len() > 1 {
                    // Indices shift: the history no longer applies (cleared by `remove`).
                    d.remove(n);
                    st.selected = n.min(d.rgba.len() - 1);
                    st.canvas = Playhead { cur: st.selected, next_at: 0.0 };
                    st.thumb = Playhead::default();
                    st.edit_delay = None;
                }
            }
        }
    }

    // ---- Actions (file dialogs and uploads run here, after all widgets) ------------------------
    let say = |st: &mut State, t: String| st.msg = Some((t, now));
    // A new card at the end of the list, selected.
    let add_doc = |st: &mut State, rgba: Vec<Vec<u8>>, hi: Vec<Option<Vec<u8>>>, delays: Vec<u32>| {
        let mut d = Doc::from_frames(&ctx, rgba, hi, delays);
        d.dirty = true;
        let mut l = lib.lock().unwrap();
        l.push(Arc::new(Mutex::new(d)));
        st.cur = l.len() - 1;
        st.list_top = (l.len() as f32 * CARD_STEP + 21.0 - LIST.height()).max(0.0);
        st.selected = 0;
        st.base = 0;
        st.canvas = Playhead::default();
        st.thumb = Playhead::default();
        st.edit_delay = None;
        st.last_pt = None;
    };
    // Import files (dialog or drag-and-drop): each image / GIF becomes one card.
    let import = |st: &mut State, paths: &[std::path::PathBuf]| -> String {
        let (mut ok, mut frames, mut bad) = (0, 0, Vec::new());
        for path in paths {
            match std::fs::read(path).map_err(|e| e.to_string()).and_then(|b| import_bytes(&b)) {
                Ok((rgba, hi, delays)) => {
                    ok += 1;
                    frames += rgba.len();
                    add_doc(st, rgba, hi, delays);
                }
                Err(e) => bad.push(format!("{}: {e}", path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned()))),
            }
        }
        let mut m = if ok > 0 { format!("Đã nhập {ok} ảnh ({frames} khung)") } else { String::new() };
        if !bad.is_empty() {
            if !m.is_empty() {
                m.push_str("; ");
            }
            m.push_str(&format!("Lỗi nhập {}", bad.join(", ")));
        }
        m
    };
    if !dropped.is_empty() {
        let m = import(&mut st, &dropped);
        say(&mut st, m);
    }
    if let Some(a) = act {
        match a {
            Act::New => {
                let b = Doc::black(&ctx);
                add_doc(&mut st, b.rgba, b.hi, b.delays);
                say(&mut st, "Đã tạo ảnh động mới".into());
            }
            Act::Import => {
                let pick = rfd::FileDialog::new()
                    .add_filter("Ảnh (GIF, PNG, JPG, BMP, WebP)", &["gif", "png", "jpg", "jpeg", "bmp", "webp", "ico"])
                    .add_filter("GIF", &["gif"])
                    .pick_files();
                if let Some(paths) = pick {
                    let m = import(&mut st, &paths);
                    say(&mut st, m);
                }
            }
            Act::AddFrames => {
                #[cfg(test)]
                let pick = Some(PICK_PROBE.with(|p| p.borrow().clone()));
                #[cfg(not(test))]
                let pick = rfd::FileDialog::new()
                    .add_filter("Ảnh (GIF, PNG, JPG, BMP, WebP)", &["gif", "png", "jpg", "jpeg", "bmp", "webp", "ico"])
                    .pick_files();
                if let Some(paths) = pick.filter(|p| !p.is_empty()) {
                    let at = st.selected;
                    let (m, first) = insert_pictures(&ctx, &mut doc.lock().unwrap(), at, &paths);
                    if let Some(f) = first {
                        st.selected = f;
                        st.canvas = Playhead { cur: f, next_at: 0.0 };
                        st.edit_delay = None;
                        st.last_pt = None;
                        if f >= st.base + ITEM_X.len() {
                            st.base = f + 1 - ITEM_X.len();
                        }
                    }
                    say(&mut st, m);
                }
            }
            Act::DeleteCard => {
                let mut l = lib.lock().unwrap();
                if l.len() > 1 {
                    l.remove(st.cur);
                    st.cur = st.cur.min(l.len() - 1);
                    st.selected = 0;
                    st.base = 0;
                    st.canvas = Playhead::default();
                    st.thumb = Playhead::default();
                    st.edit_delay = None;
                    let docs = l.clone();
                    drop(l);
                    // Keep the saved list in step with the panel.
                    if library_dir().map_or(false, |d| d.exists()) {
                        let _ = save_library(&docs);
                    }
                    say(&mut st, "Đã xoá ảnh động".into());
                }
            }            Act::Save | Act::Export => {
                if a == Act::Save {
                    let docs = lib.lock().unwrap().clone();
                    match save_library(&docs) {
                        Ok(dir) => say(&mut st, format!("Đã lưu {} ảnh động vào {}", docs.len(), dir.display())),
                        Err(e) => say(&mut st, format!("Lỗi lưu GIF: {e}")),
                    }
                }
                let target = if a == Act::Save {
                    None
                } else {
                    rfd::FileDialog::new().add_filter("GIF", &["gif"]).set_file_name("animation.gif").save_file()
                };
                if let Some(path) = target {
                    let res = encode_gif(&mut doc.lock().unwrap(), false).and_then(|bytes| {
                        if let Some(dir) = path.parent() {
                            let _ = std::fs::create_dir_all(dir);
                        }
                        std::fs::write(&path, bytes).map_err(|e| e.to_string())
                    });
                    match res {
                        Ok(()) => {
                            if a == Act::Save {
                                doc.lock().unwrap().dirty = false;
                            }
                            say(&mut st, format!("Đã lưu {}", path.display()));
                        }
                        Err(e) => say(&mut st, format!("Lỗi lưu GIF: {e}")),
                    }
                }
            }
            Act::Upload => {
                use crate::screens::device_hook_lcd::{self as hook, Progress};
                if !matches!(hook::progress(), Progress::Running(..)) {
                    let frames: Vec<ek375::lcd::Frame> = {
                        let d = doc.lock().unwrap();
                        d.rgba.iter().zip(&d.delays).take(ek375::lcd::MAX_FRAMES).map(|(f, &ms)| ek375::lcd::Frame { rgb565: ek375::lcd::rgba_to_rgb565(f), delay_ms: ms }).collect()
                    };
                    match hook::submit(ek375::lcd::Upload { view: crate::live::LCD_VIEW_BYTE, frames }) {
                        Ok(()) => say(&mut st, "Đang tải lên bàn phím…".into()),
                        Err(e) => say(&mut st, format!("Không tải lên được: {e}")),
                    }
                }
            }
        }
    }
    if let Some((m, t)) = st.msg.clone() {
        if !s.frozen && now - t < 4.0 {
            gditext::text_fit(&p, CANVAS.min + vec2(10.0, 12.0), Align2::LEFT_TOP, &m, theme::regular(14.0), CANVAS.width() - 20.0, Color32::from_gray(0xD0), Backdrop::Flat([0, 0, 0]));
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        } else {
            st.msg = None;
        }
    }

    ctx.data_mut(|d| d.insert_temp(id, st));
    let _ = (&tex.field_dark, Rect::ZERO);
}



#[cfg(test)]
thread_local! {
    /// (filmstrip base, last possible base) of the latest frame, for the tests.
    static SCROLL_PROBE: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) };
    /// The edited document of the latest frame, for the tests.
    static DOC_PROBE: std::cell::RefCell<Option<Arc<Mutex<Doc>>>> = const { std::cell::RefCell::new(None) };
    /// Number of cards in the animation list of the latest frame, for the tests.
    static CARDS_PROBE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Filmstrip items drawn in the latest frame, for the tests.
    static STRIP_PROBE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Event, PointerButton, Pos2, RawInput};

    fn frame(ctx: &egui::Context, shared: &mut Shared, events: Vec<Event>) {
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 720.0))), events, ..Default::default() };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| show(ui, shared));
        });
    }

    #[test]
    fn scrollbar_drag_moves_the_filmstrip() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let mut shared = Shared::new(&ctx, false);
        frame(&ctx, &mut shared, vec![]);
        let at = pos2(920.0, 662.0);
        let press = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(&ctx, &mut shared, vec![Event::PointerMoved(at)]);
        frame(&ctx, &mut shared, vec![press(true)]);
        frame(&ctx, &mut shared, vec![press(false)]);
        frame(&ctx, &mut shared, vec![]);
        SCROLL_PROBE.with(|p| {
            let (b, maxb) = p.get();
            assert!(maxb > 0, "test GIF has more frames than the strip shows");
            assert_eq!(b, maxb, "dragging to the track end shows the last frames");
        });
    }

    fn click(ctx: &egui::Context, shared: &mut Shared, at: Pos2) {
        let b = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(ctx, shared, vec![Event::PointerMoved(at)]);
        frame(ctx, shared, vec![b(true)]);
        frame(ctx, shared, vec![b(false)]);
    }

    fn doc() -> Arc<Mutex<Doc>> {
        DOC_PROBE.with(|p| p.borrow().clone()).unwrap()
    }

    #[test]
    fn brush_paints_undo_restores_and_delete_removes_a_frame() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let mut shared = Shared::new(&ctx, false);
        frame(&ctx, &mut shared, vec![]);
        let before = doc().lock().unwrap().rgba[0].clone();
        let count = doc().lock().unwrap().rgba.len();
        // Brush on, then a click in the middle of the 160 x 96 frame (the canvas centre, frame scaled to fill it).
        click(&ctx, &mut shared, pos2(806.0, 697.5));
        click(&ctx, &mut shared, pos2(613.0, 306.0));
        let px = |d: &Doc| d.rgba[0][(48 * 160 + 80) * 4..(48 * 160 + 80) * 4 + 3].to_vec();
        assert_eq!(px(&doc().lock().unwrap()), vec![255, 255, 255], "white is the default colour");
        // Undo.
        click(&ctx, &mut shared, pos2(836.0, 697.5));
        assert_eq!(doc().lock().unwrap().rgba[0], before);
        // Delete the selected frame.
        click(&ctx, &mut shared, pos2(898.0, 697.5));
        assert_eq!(doc().lock().unwrap().rgba.len(), count - 1);
    }

    #[test]
    fn a_large_picture_keeps_its_detail_in_the_view_copy() {
        // 480 x 288 with 1 px black / white columns: the view copy is the picture itself (sharp),
        // the keyboard frame is its 3x3 average.
        let img = image::RgbaImage::from_fn(480, 288, |x, _| if x % 2 == 0 { image::Rgba([255, 255, 255, 255]) } else { image::Rgba([0, 0, 0, 255]) });
        let mut png = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let (rgba, hi, _) = import_bytes(&png).unwrap();
        let hi = hi[0].as_ref().expect("view copy kept");
        assert_eq!(hi.as_slice(), img.as_raw().as_slice());
        assert_eq!(rgba[0].len(), 160 * 96 * 4);
        // A 160 x 96 frame stays exactly as it is for the keyboard.
        let small: Vec<u8> = (0..160 * 96).flat_map(|_| [7, 7, 7, 255]).collect();
        assert_eq!(fit_both(&small, 160, 96).0[..3], [7, 7, 7]);
    }

    #[test]
    fn text_is_drawn_into_a_frame() {
        let mut f = vec![0u8; 160 * 96 * 4];
        let ok = crate::gditext::draw_into(&mut f, 160, 96, "EK375", &crate::theme::regular(20.0), Color32::WHITE, 40.0, 30.0);
        assert!(ok);
        assert!(f.chunks(4).any(|p| p[0] > 200));
    }

    #[test]
    fn dropped_jpg_and_png_become_new_cards_and_delete_removes_one() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let mut shared = Shared::new(&ctx, false);
        frame(&ctx, &mut shared, vec![]);
        let dir = std::env::temp_dir().join("ek375_lcd_import_test");
        std::fs::create_dir_all(&dir).unwrap();
        let img = image::RgbImage::from_pixel(320, 240, image::Rgb([200, 30, 30]));
        let jpg = dir.join("a.jpg");
        let png = dir.join("b.png");
        img.save(&jpg).unwrap();
        img.save(&png).unwrap();
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 720.0))),
            dropped_files: vec![
                egui::DroppedFile { path: Some(jpg), ..Default::default() },
                egui::DroppedFile { path: Some(png), ..Default::default() },
            ],
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| show(ui, &mut shared));
        });
        frame(&ctx, &mut shared, vec![]);
        // The last import is selected: one frame, red, fitted 4:3 into 160 x 96 (black bars).
        let d = doc();
        let d = d.lock().unwrap();
        assert_eq!(d.rgba.len(), 1);
        let px = |x: usize, y: usize| d.rgba[0][(y * 160 + x) * 4..(y * 160 + x) * 4 + 3].to_vec();
        assert!(px(80, 48)[0] > 180 && px(80, 48)[1] < 60);
        assert_eq!(px(2, 48), vec![0, 0, 0]);
        drop(d);
        // A one-frame image fills one filmstrip slot, not all four.
        assert_eq!(STRIP_PROBE.with(|c| c.get()), 1);
        // With a single frame: copy duplicates it, "+" adds a black frame, the brush paints the
        // new frame, delete removes it again.
        let red = doc().lock().unwrap().rgba[0].clone();
        click(&ctx, &mut shared, pos2(777.0, 697.5));
        assert_eq!(doc().lock().unwrap().rgba.len(), 2);
        assert_eq!(doc().lock().unwrap().rgba[1], red);
        // "+" adds the picked picture (a black one here) as a frame after the selected one.
        let blk = dir.join("c.png");
        image::RgbImage::new(160, 96).save(&blk).unwrap();
        PICK_PROBE.with(|p| *p.borrow_mut() = vec![blk]);
        click(&ctx, &mut shared, pos2(747.0, 697.5));
        assert_eq!(doc().lock().unwrap().rgba.len(), 3);
        assert_eq!(&doc().lock().unwrap().rgba[2][(48 * 160 + 80) * 4..(48 * 160 + 80) * 4 + 3], &[0, 0, 0]);
        click(&ctx, &mut shared, pos2(806.0, 697.5));
        click(&ctx, &mut shared, pos2(613.0, 306.0));
        assert_eq!(&doc().lock().unwrap().rgba[2][(48 * 160 + 80) * 4..(48 * 160 + 80) * 4 + 3], &[255, 255, 255]);
        click(&ctx, &mut shared, pos2(806.0, 697.5));
        click(&ctx, &mut shared, pos2(898.0, 697.5));
        assert_eq!(doc().lock().unwrap().rgba.len(), 2);
        frame(&ctx, &mut shared, vec![]);
        assert_eq!(STRIP_PROBE.with(|c| c.get()), 2);
        // "Xóa" removes the selected card; the previous card (the JPG) is selected next.
        let probe_cards = || CARDS_PROBE.with(|c| c.get());
        let n = probe_cards();
        click(&ctx, &mut shared, pos2(246.0, 700.0));
        frame(&ctx, &mut shared, vec![]);
        assert_eq!(probe_cards(), n - 1);
    }
}