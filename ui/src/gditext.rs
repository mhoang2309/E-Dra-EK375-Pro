//! Central text renderer. The original app draws every string with GDI+ (`MUI::MControlFont`,
//! Open Sans from `font/`, ClearType). On Windows we call GDI+ ourselves, rasterize each string
//! onto a patch pre-filled with the *real* backdrop pixels (so ClearType blends exactly like
//! the original) and cache the patch as an opaque egui texture drawn 1:1 on whole pixels.
//! Elsewhere (or if GDI+ fails) egui's own text is used.
use crate::widgets::skin::Backdrop;
#[cfg(windows)]
use eframe::egui::vec2;
use eframe::egui::{pos2, Align2, Color32, FontFamily, FontId, Painter, Pos2, Rect, Vec2};

/// Draw `text` anchored at `pos` (like `Painter::text`) over `bd`; returns the covered rect.
pub fn text(painter: &Painter, pos: Pos2, align: Align2, text: impl AsRef<str>, font: FontId, color: Color32, bd: Backdrop) -> Rect {
    // The original's "white" text is 0xFE.
    let color = if color == Color32::WHITE { Color32::from_gray(0xFE) } else { color };
    // The original only uses whole pixel sizes (GDI+ hinting makes e.g. 16.5 render as 16).
    let mut font = font;
    font.size = (font.size - 0.5).ceil();
    if let Some(d) = std::env::var("GDITEXT_SIZE_ADD").ok().and_then(|v| v.parse::<f32>().ok()) {
        font.size += d;
    }
    imp::text(painter, pos, align, text.as_ref(), font, color, bd)
}

/// [`text`] kept inside `max_w` pixels: the font shrinks by up to 15 % (never below 9 px), and a
/// text still too wide is cut with "…". Returns the covered rect and whether it had to be cut.
#[allow(clippy::too_many_arguments)]
pub fn text_fit(painter: &Painter, pos: Pos2, align: Align2, s: impl AsRef<str>, font: FontId, max_w: f32, color: Color32, bd: Backdrop) -> (Rect, bool) {
    let s = s.as_ref();
    let (f, cut) = fit(painter, s, font, max_w);
    let shown = cut.as_deref().unwrap_or(s);
    (text(painter, pos, align, shown, f, color, bd), cut.is_some())
}

/// Font and (when it must be cut) shortened text that make `s` fit `max_w` (see [`text_fit`]).
pub fn fit(painter: &Painter, s: &str, font: FontId, max_w: f32) -> (FontId, Option<String>) {
    let mut f = font.clone();
    let min = (font.size * 0.85).max(9.0).min(font.size);
    while f.size > min && measure(painter, s, &f).x > max_w {
        f.size -= 0.5;
    }
    if measure(painter, s, &f).x <= max_w {
        return (f, None);
    }
    let chars: Vec<char> = s.chars().collect();
    let mut n = chars.len();
    while n > 0 {
        n -= 1;
        let t: String = chars[..n].iter().collect::<String>().trim_end().to_owned() + "…";
        if measure(painter, &t, &f).x <= max_w {
            return (f, Some(t));
        }
    }
    (f, Some("…".to_owned()))
}

/// Advance width/height of `text` in pixels.
pub fn measure(painter: &Painter, text: &str, font: &FontId) -> Vec2 {
    let mut font = font.clone();
    font.size = (font.size - 0.5).ceil();
    imp::measure(painter, text, &font)
}

/// Single-line text box whose glyphs are drawn through GDI+ (egui still handles input, caret
/// and selection, with its own text made invisible). `hint` shows in `hint_color` when empty.
#[allow(clippy::too_many_arguments)]
pub fn edit(ui: &mut eframe::egui::Ui, rect: Rect, buf: &mut String, hint: &str, font: FontId, color: Color32, hint_color: Color32, bd: Backdrop, off: Vec2) -> eframe::egui::Response {
    let r = ui.put(
        rect,
        eframe::egui::TextEdit::singleline(buf)
            .frame(false)
            .text_color(Color32::TRANSPARENT)
            .font(font.clone())
            .vertical_align(eframe::egui::Align::Center),
    );
    let at = pos2(rect.min.x + off.x, rect.center().y + off.y);
    let p = ui.painter().clone();
    if buf.is_empty() {
        if !hint.is_empty() {
            text(&p, at, Align2::LEFT_CENTER, hint, font, hint_color, bd);
        }
    } else {
        text(&p, at, Align2::LEFT_CENTER, buf.as_str(), font, color, bd);
    }
    r
}
/// Draw `s` into an RGBA image (`w` x `h`, row-major) with its top-left pen origin at (`x`,`y`),
/// anti-aliased (GDI+ on Windows). Returns false when nothing could be drawn.
#[allow(clippy::too_many_arguments)]
pub fn draw_into(rgba: &mut [u8], w: usize, h: usize, s: &str, font: &FontId, color: Color32, x: f32, y: f32) -> bool {
    imp::draw_into(rgba, w, h, s, font, color, x, y)
}

/// Register the window background (the common backdrop of all patches).
pub fn set_background(img: image::RgbaImage) {
    let _ = imp::BKG.set(img);
}

/// Backdrop of the grey left panel / lower panels.
pub fn panel() -> Backdrop {
    Backdrop::Panel(crate::theme::PANEL_ALPHA)
}

fn fallback(painter: &Painter, pos: Pos2, align: Align2, s: &str, font: FontId, color: Color32) -> Rect {
    painter.text(pos, align, s, font, color)
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    pub static BKG: std::sync::OnceLock<image::RgbaImage> = std::sync::OnceLock::new();
    pub fn text(painter: &Painter, pos: Pos2, align: Align2, s: &str, font: FontId, color: Color32, _bd: Backdrop) -> Rect {
        fallback(painter, pos, align, s, font, color)
    }
    pub fn text_h(painter: &Painter, pos: Pos2, align: Align2, s: &str, font: FontId, color: Color32, _bd: Backdrop, _hint: i32) -> Rect {
        fallback(painter, pos, align, s, font, color)
    }
    pub fn measure(painter: &Painter, s: &str, font: &FontId) -> Vec2 {
        painter.layout_no_wrap(s.to_owned(), font.clone(), Color32::WHITE).size()
    }
    #[allow(clippy::too_many_arguments)]
    pub fn draw_into(rgba: &mut [u8], w: usize, h: usize, s: &str, f: &FontId, c: Color32, x: f32, y: f32) -> bool {
        let face = match &f.family {
            FontFamily::Name(n) if n.contains("extra") => crate::res::font("extrabold"),
            FontFamily::Name(n) if n.contains("semi") => crate::res::font("semibold"),
            _ => crate::res::font("regular"),
        };
        crate::res::draw_text_rgba(rgba, w, h, s, face, f.size, [c.r(), c.g(), c.b()], x, y)
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::widgets::skin::backdrop_px_img as backdrop_px;
    use eframe::egui::{ColorImage, TextureHandle, TextureOptions};
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::sync::OnceLock;

    pub static BKG: OnceLock<image::RgbaImage> = OnceLock::new();

    type H = *mut c_void;
    #[repr(C)]
    struct StartupInput {
        version: u32,
        callback: *const c_void,
        no_thread: i32,
        no_codec: i32,
    }
    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct RectF {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    }

    #[link(name = "gdiplus")]
    extern "system" {
        fn GdiplusStartup(token: *mut usize, input: *const StartupInput, output: *mut c_void) -> i32;
        fn GdipNewPrivateFontCollection(c: *mut H) -> i32;
        fn GdipPrivateAddMemoryFont(c: H, mem: *const c_void, len: i32) -> i32;
        fn GdipGetFontCollectionFamilyCount(c: H, n: *mut i32) -> i32;
        fn GdipGetFontCollectionFamilyList(c: H, n: i32, list: *mut H, found: *mut i32) -> i32;
        fn GdipGetFamilyName(f: H, name: *mut u16, lang: u16) -> i32;
        fn GdipCreateFont(f: H, size: f32, style: i32, unit: i32, font: *mut H) -> i32;
        fn GdipDeleteFont(f: H) -> i32;
        fn GdipCreateBitmapFromScan0(w: i32, h: i32, stride: i32, fmt: i32, scan0: *mut u8, bmp: *mut H) -> i32;
        fn GdipGetImageGraphicsContext(img: H, g: *mut H) -> i32;
        fn GdipDisposeImage(img: H) -> i32;
        fn GdipDeleteGraphics(g: H) -> i32;
        fn GdipSetTextRenderingHint(g: H, hint: i32) -> i32;
        fn GdipCreateSolidFill(argb: u32, b: *mut H) -> i32;
        fn GdipDeleteBrush(b: H) -> i32;
        fn GdipStringFormatGetGenericTypographic(f: *mut H) -> i32;
        fn GdipSetStringFormatFlags(f: H, flags: i32) -> i32;
        fn GdipSetStringFormatAlign(f: H, align: i32) -> i32;
        fn GdipCreateStringFormat(flags: i32, lang: u16, f: *mut H) -> i32;
        fn GdipCloneStringFormat(f: H, out: *mut H) -> i32;
        fn GdipDrawString(g: H, s: *const u16, len: i32, font: H, rect: *const RectF, fmt: H, brush: H) -> i32;
        fn GdipMeasureString(g: H, s: *const u16, len: i32, font: H, rect: *const RectF, fmt: H, bound: *mut RectF, cp: *mut i32, lines: *mut i32) -> i32;
    }

    const FMT_ARGB: i32 = 0x0026200A;
    const UNIT_PIXEL: i32 = 2;
    /// TextRenderingHintClearTypeGridFit.
    const HINT: i32 = 5;

    struct Gdi {
        fmt_c: H,
        fmt_cd: H,
        faces: HashMap<&'static str, H>, // "regular" | "semibold" | "extrabold" -> family
        fmt: H,
        scratch_g: H,
        scratch_bmp: H,
        scratch_buf: Box<[u32; 4]>,
    }

    fn gdi() -> Option<&'static Gdi> {
        struct S(Option<Gdi>);
        unsafe impl Sync for S {}
        unsafe impl Send for S {}
        static G: OnceLock<S> = OnceLock::new();
        G.get_or_init(|| S(unsafe { init() })).0.as_ref()
    }

    unsafe fn init() -> Option<Gdi> {
        let input = StartupInput { version: 1, callback: std::ptr::null(), no_thread: 0, no_codec: 0 };
        let mut token = 0usize;
        if GdiplusStartup(&mut token, &input, std::ptr::null_mut()) != 0 {
            return None;
        }
        let mut coll: H = std::ptr::null_mut();
        GdipNewPrivateFontCollection(&mut coll);
        let files: [&'static [u8]; 3] = [
            crate::res::font("regular"),
            crate::res::font("semibold"),
            crate::res::font("extrabold"),
        ];
        for f in files {
            GdipPrivateAddMemoryFont(coll, f.as_ptr() as *const c_void, f.len() as i32);
        }
        let mut n = 0;
        GdipGetFontCollectionFamilyCount(coll, &mut n);
        let mut list: Vec<H> = vec![std::ptr::null_mut(); n.max(1) as usize];
        let mut found = 0;
        GdipGetFontCollectionFamilyList(coll, n, list.as_mut_ptr(), &mut found);
        let mut faces = HashMap::new();
        for &fam in list.iter().take(found as usize) {
            let mut name = [0u16; 32];
            GdipGetFamilyName(fam, name.as_mut_ptr(), 0);
            let len = name.iter().position(|&c| c == 0).unwrap_or(32);
            let nm = String::from_utf16_lossy(&name[..len]).to_ascii_lowercase();
            let key = if nm.contains("extra") {
                "extrabold"
            } else if nm.contains("semi") {
                "semibold"
            } else if nm.contains("light") {
                continue;
            } else {
                "regular"
            };
            faces.insert(key, fam);
        }
        if !faces.contains_key("regular") {
            return None;
        }
        let mut fmt: H = std::ptr::null_mut();
        GdipStringFormatGetGenericTypographic(&mut fmt);
        GdipSetStringFormatFlags(fmt, 0x1000 | 0x4000 | 0x800); // no wrap, no clip, measure trailing spaces
        let mut fmt_c: H = std::ptr::null_mut();
        GdipCloneStringFormat(fmt, &mut fmt_c);
        GdipSetStringFormatAlign(fmt_c, 1);
        let mut fmt_cd: H = std::ptr::null_mut();
        GdipCreateStringFormat(0x1000 | 0x4000, 0, &mut fmt_cd);
        GdipSetStringFormatAlign(fmt_cd, 1);
        let mut buf = Box::new([0xFF000000u32; 4]);
        let mut bmp: H = std::ptr::null_mut();
        GdipCreateBitmapFromScan0(2, 2, 8, FMT_ARGB, buf.as_mut_ptr() as *mut u8, &mut bmp);
        let mut g: H = std::ptr::null_mut();
        GdipGetImageGraphicsContext(bmp, &mut g);
        GdipSetTextRenderingHint(g, HINT);
        Some(Gdi { fmt_c, fmt_cd, faces, fmt, scratch_g: g, scratch_bmp: bmp, scratch_buf: buf })
    }

    fn face_key(f: &FontId) -> &'static str {
        match std::env::var("GDITEXT_FORCE").as_deref() {
            Ok("semibold") => return "semibold",
            Ok("regular") => return "regular",
            Ok("extrabold") => return "extrabold",
            _ => {}
        }
        match &f.family {
            FontFamily::Name(n) if &**n == crate::theme::SEMIBOLD => "semibold",
            FontFamily::Name(n) if &**n == crate::theme::EXTRABOLD => "extrabold",
            _ => "regular",
        }
    }

    unsafe fn make_font(g: &Gdi, f: &FontId) -> Option<H> {
        let fam = *g.faces.get(face_key(f)).or_else(|| g.faces.get("regular"))?;
        let mut font: H = std::ptr::null_mut();
        if GdipCreateFont(fam, f.size, 0, UNIT_PIXEL, &mut font) != 0 {
            return None;
        }
        Some(font)
    }

    /// Fractional width/height. Cached.
    fn measure_raw(s: &str, f: &FontId) -> Option<(f32, f32)> {
        thread_local! { static C: RefCell<HashMap<(String, u32, &'static str), (f32, f32)>> = RefCell::new(HashMap::new()); }
        let key = (s.to_owned(), f.size.to_bits(), face_key(f));
        if let Some(v) = C.with(|c| c.borrow().get(&key).copied()) {
            return Some(v);
        }
        let g = gdi()?;
        let w: Vec<u16> = s.encode_utf16().collect();
        let v = unsafe {
            let font = make_font(g, f)?;
            let layout = RectF { x: 0.0, y: 0.0, w: 4000.0, h: 1000.0 };
            let mut b = RectF::default();
            let (mut cp, mut ln) = (0, 0);
            let r = GdipMeasureString(g.scratch_g, w.as_ptr(), w.len() as i32, font, &layout, g.fmt, &mut b, &mut cp, &mut ln);
            GdipDeleteFont(font);
            if r != 0 {
                return None;
            }
            (b.w, b.h)
        };
        C.with(|c| c.borrow_mut().insert(key, v));
        Some(v)
    }

    pub fn measure(painter: &Painter, s: &str, font: &FontId) -> Vec2 {
        match measure_raw(s, font) {
            Some((w, h)) => vec2(w, h),
            None => painter.layout_no_wrap(s.to_owned(), font.clone(), Color32::WHITE).size(),
        }
    }

    #[derive(PartialEq, Eq, Hash)]
    struct Key {
        text: String,
        size: u32,
        face: &'static str,
        color: [u8; 4],
        bd: String,
        x: i32,
        y: i32,
        cen: Option<u32>,
        hint: i32,
    }

    fn bd_key(bd: Backdrop) -> String {
        match bd {
            Backdrop::Flat(c) => format!("f{:02x}{:02x}{:02x}", c[0], c[1], c[2]),
            Backdrop::Bkg => "b".into(),
            Backdrop::Panel(a) => format!("p{a}"),
        }
    }

    /// Rasterize `s` with its top-left pen origin at window pixel (`x`,`y`); patch is `w`x`h`.
    fn rasterize(s: &str, f: &FontId, color: Color32, bd: Backdrop, x: i32, y: i32, w: i32, h: i32, cen: Option<f32>, hint: i32) -> Option<ColorImage> {
        let g = gdi()?;
        let bkg = BKG.get()?;
        let layered = hint == 100;
        let hint = if layered { HINT } else { hint };
        let mut buf = vec![0u32; (w * h) as usize];
        for yy in 0..h {
            if layered {
                break;
            }
            for xx in 0..w {
                let p = backdrop_px(bkg, bd, x + xx, y + yy);
                buf[(yy * w + xx) as usize] = 0xFF000000 | (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32;
            }
        }
        let wide: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let font = make_font(g, f)?;
            let mut bmp: H = std::ptr::null_mut();
            if GdipCreateBitmapFromScan0(w, h, w * 4, FMT_ARGB, buf.as_mut_ptr() as *mut u8, &mut bmp) != 0 {
                GdipDeleteFont(font);
                return None;
            }
            let mut gr: H = std::ptr::null_mut();
            GdipGetImageGraphicsContext(bmp, &mut gr);
            GdipSetTextRenderingHint(gr, hint);
            let mut brush: H = std::ptr::null_mut();
            GdipCreateSolidFill(0xFF000000 | (color.r() as u32) << 16 | (color.g() as u32) << 8 | color.b() as u32, &mut brush);
            if let Some(c) = cen {
                let half = w as f32;
                let layout = RectF { x: c - half, y: PAD as f32, w: 2.0 * half, h: 1000.0 };
                let fm = if std::env::var("GDITEXT_FMT").as_deref() == Ok("default") { g.fmt_cd } else { g.fmt_c };
                GdipDrawString(gr, wide.as_ptr(), wide.len() as i32, font, &layout, fm, brush);
            } else {
                let layout = RectF { x: PAD as f32, y: PAD as f32, w: 4000.0, h: 1000.0 };
                GdipDrawString(gr, wide.as_ptr(), wide.len() as i32, font, &layout, g.fmt, brush);
            }
            GdipDeleteBrush(brush);
            GdipDeleteGraphics(gr);
            GdipDisposeImage(bmp);
            GdipDeleteFont(font);
        }
        // Only pixels GDI+ changed are kept (opaque); the rest stays transparent so the patch
        // never hides neighbouring artwork.
        let pixels = (0..(w * h) as usize)
            .map(|i| {
                let p = buf[i];
                let (xx, yy) = (i as i32 % w, i as i32 / w);
                let b = backdrop_px(bkg, bd, x + xx, y + yy);
                let c = if layered {
                    // Grayscale coverage in the alpha channel; blend like the original (gamma space).
                    let a = (p >> 24) as u32;
                    let fg = [color.r() as u32, color.g() as u32, color.b() as u32];
                    [0, 1, 2].map(|k| ((fg[k] * a + b[k] as u32 * (255 - a) + 127) / 255) as u8)
                } else {
                    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
                };
                if c == b {
                    Color32::TRANSPARENT
                } else {
                    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], 255)
                }
            })
            .collect();
        Some(ColorImage { size: [w as usize, h as usize], pixels })
    }

    const PAD: i32 = 3;

    /// GDI+ `TextRenderingHintAntiAlias` (grey anti-aliasing: right for pixels of an image).
    const HINT_ANTIALIAS: i32 = 4;

    #[allow(clippy::too_many_arguments)]
    pub fn draw_into(rgba: &mut [u8], w: usize, h: usize, s: &str, f: &FontId, color: Color32, x: f32, y: f32) -> bool {
        let Some(g) = gdi() else { return false };
        if rgba.len() < w * h * 4 {
            return false;
        }
        let mut buf: Vec<u32> = rgba.chunks_exact(4).take(w * h).map(|p| 0xFF000000 | (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32).collect();
        let wide: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let Some(font) = make_font(g, f) else { return false };
            let mut bmp: H = std::ptr::null_mut();
            if GdipCreateBitmapFromScan0(w as i32, h as i32, w as i32 * 4, FMT_ARGB, buf.as_mut_ptr() as *mut u8, &mut bmp) != 0 {
                GdipDeleteFont(font);
                return false;
            }
            let mut gr: H = std::ptr::null_mut();
            GdipGetImageGraphicsContext(bmp, &mut gr);
            GdipSetTextRenderingHint(gr, HINT_ANTIALIAS);
            let mut brush: H = std::ptr::null_mut();
            GdipCreateSolidFill(0xFF000000 | (color.r() as u32) << 16 | (color.g() as u32) << 8 | color.b() as u32, &mut brush);
            let layout = RectF { x, y, w: 4000.0, h: 1000.0 };
            GdipDrawString(gr, wide.as_ptr(), wide.len() as i32, font, &layout, g.fmt, brush);
            GdipDeleteBrush(brush);
            GdipDeleteGraphics(gr);
            GdipDisposeImage(bmp);
            GdipDeleteFont(font);
        }
        for (p, v) in rgba.chunks_exact_mut(4).zip(&buf) {
            p[0] = (v >> 16) as u8;
            p[1] = (v >> 8) as u8;
            p[2] = *v as u8;
            p[3] = 255;
        }
        true
    }
    thread_local! { static CACHE: RefCell<HashMap<Key, TextureHandle>> = RefCell::new(HashMap::new()); }

    pub fn text(painter: &Painter, pos: Pos2, align: Align2, s: &str, font: FontId, color: Color32, bd: Backdrop) -> Rect {
        text_h(painter, pos, align, s, font, color, bd, HINT)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn text_h(painter: &Painter, pos: Pos2, align: Align2, s: &str, font: FontId, color: Color32, bd: Backdrop, hint: i32) -> Rect {
        if s.is_empty() {
            return Rect::from_min_size(pos, Vec2::ZERO);
        }
        let Some((w, h)) = measure_raw(s, &font) else { return fallback(painter, pos, align, s, font, color) };
        let size = vec2(w, h);
        let rect = align.anchor_size(pos, size);
        let ox = if align.x() == eframe::egui::Align::Center { (rect.min.x - 0.19).ceil() as i32 } else { rect.min.x.round() as i32 };
        let oy = rect.min.y.round() as i32;
        let (pw, ph) = (w.ceil() as i32 + 2 * PAD + 2, h.ceil() as i32 + 2 * PAD);
        let (px, py) = (ox - PAD, oy - PAD);
        let cen = if align.x() == eframe::egui::Align::Center { Some(pos.x - px as f32) } else { None };
        if let Ok(path) = std::env::var("GDITEXT_LOG") {
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                let _ = writeln!(f, "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:.3}\t{:.3}", ox, oy, w.ceil() as i32, h.ceil() as i32, font.size, face_key(&font), s, rect.min.x, w);
            }
        }
        let key = Key { text: s.to_owned(), size: font.size.to_bits(), face: face_key(&font), color: color.to_array(), bd: bd_key(bd), x: px, y: py, cen: cen.map(|c| c.to_bits()), hint };
        let tex = CACHE.with(|c| {
            let mut c = c.borrow_mut();
            if let Some(t) = c.get(&key) {
                return Some(t.clone());
            }
            let img = rasterize(s, &font, color, bd, px, py, pw, ph, cen, hint)?;
            let t = painter.ctx().load_texture("gditext", img, TextureOptions::NEAREST);
            c.insert(key, t.clone());
            Some(t)
        });
        match tex {
            Some(t) => {
                let r = Rect::from_min_size(pos2(px as f32, py as f32), vec2(pw as f32, ph as f32));
                painter.image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                Rect::from_min_size(pos2(ox as f32, oy as f32), size)
            }
            None => fallback(painter, pos, align, s, font, color),
        }
    }
}
