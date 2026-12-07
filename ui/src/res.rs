//! Built-in resources: the app no longer embeds anything from the vendor installer
//! (`E-Dra EK375Pro Driver/`). Fonts are Open Sans (SIL OFL, `assets/fonts/`); every skin
//! image (window background, keyboard renders, icons, sprites) is drawn here in code, at the
//! size and with the frame layout the screens expect, and handed out as PNG bytes so the
//! existing decode/bake paths stay unchanged.
//!
//! If the vendor folder is present at build time (see `build.rs`), its files are embedded and
//! take precedence: the UI then looks exactly like the original app.
use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use image::{Rgba, RgbaImage};
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::sync::{Mutex, OnceLock};

mod vendor {
    include!(concat!(env!("OUT_DIR"), "/vendor.rs"));
}

pub static FONT_REGULAR: &[u8] = include_bytes!("../assets/fonts/OpenSans-Regular.ttf");
pub static FONT_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/OpenSans-Semibold.ttf");
pub static FONT_EXTRABOLD: &[u8] = include_bytes!("../assets/fonts/OpenSans-ExtraBold.ttf");

/// Font face (`"regular"`, `"semibold"`, `"extrabold"`): the vendor copy if embedded, else ours.
pub fn font(face: &str) -> &'static [u8] {
    match face {
        "semibold" => vendor::vendor("font/OpenSans-Semibold.ttf").unwrap_or(FONT_SEMIBOLD),
        "extrabold" => vendor::vendor("font/OpenSans-ExtraBold.ttf").unwrap_or(FONT_EXTRABOLD),
        _ => vendor::vendor("font/OpenSans-Regular.ttf").unwrap_or(FONT_REGULAR),
    }
}

/// True when the build embeds the vendor skin.
#[allow(dead_code)]
pub fn has_vendor_skin() -> bool {
    vendor::vendor("main_bkg.png").is_some()
}

/// Boot animation of the TFT screen: the vendor GIF if embedded, else empty (the LCD screen
/// then generates its own).
pub fn led_gif() -> &'static [u8] {
    vendor::vendor("led/0.gif").unwrap_or(&[])
}

/// PNG bytes of the skin image `path` (path relative to the old `skins/theme1/`).
pub fn skin(path: &'static str) -> &'static [u8] {
    if let Some(b) = vendor::vendor(path) {
        return b;
    }
    static CACHE: OnceLock<Mutex<HashMap<&'static str, &'static [u8]>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(b) = cache.lock().unwrap().get(path) {
        return b;
    }
    let img = draw(path);
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).expect("encode skin png");
    let bytes: &'static [u8] = Box::leak(out.into_inner().into_boxed_slice());
    cache.lock().unwrap().insert(path, bytes);
    bytes
}

/// Draw `s` with its top-left at (x, y) into an opaque `w` x `h` RGBA buffer (the TFT text
/// tool on platforms without GDI+). Returns false when the buffer is too small.
#[allow(clippy::too_many_arguments, dead_code)]
pub fn draw_text_rgba(rgba: &mut [u8], w: usize, h: usize, s: &str, font: &[u8], size: f32, c: [u8; 3], x: f32, y: f32) -> bool {
    if rgba.len() < w * h * 4 {
        return false;
    }
    let mut mask = Cv::new(w as u32, h as u32);
    mask.text(font, size, x, y, s, [255, 255, 255, 255]);
    for (i, m) in mask.img.pixels().enumerate() {
        let a = m.0[3] as u32;
        if a > 0 {
            for k in 0..3 {
                let d = rgba[i * 4 + k] as u32;
                rgba[i * 4 + k] = ((c[k] as u32 * a + d * (255 - a) + 127) / 255) as u8;
            }
        }
    }
    true
}

// ---------------------------------------------------------------------------------------
// Colours

type C = [u8; 4];
const ACCENT: C = [0xCA, 0x51, 0x00, 255];
const ORANGE: C = [0xF0, 0x7A, 0x1A, 255];
const YELLOW: C = [0xFF, 0xD7, 0x1E, 255];
const WHITE: C = [0xFE, 0xFE, 0xFE, 255];
const LIGHT: C = [0xD8, 0xD8, 0xD8, 255];
const GREY: C = [0x80, 0x80, 0x80, 255];
const DIM: C = [0x55, 0x55, 0x55, 255];

fn rgb(r: u8, g: u8, b: u8) -> C {
    [r, g, b, 255]
}

// ---------------------------------------------------------------------------------------
// A tiny anti-aliased rasteriser (4x4 supersampling, straight alpha "over").

struct Cv {
    img: RgbaImage,
    /// Offset and scale applied to icon coordinates (icons are designed in a 20x20 box).
    ox: f32,
    oy: f32,
    s: f32,
}

impl Cv {
    fn new(w: u32, h: u32) -> Self {
        Cv { img: RgbaImage::new(w, h), ox: 0.0, oy: 0.0, s: 1.0 }
    }

    fn put(&mut self, x: i32, y: i32, c: C, cov: f32) {
        if cov <= 0.0 || x < 0 || y < 0 || x >= self.img.width() as i32 || y >= self.img.height() as i32 {
            return;
        }
        let d = self.img.get_pixel(x as u32, y as u32).0;
        let sa = c[3] as f32 / 255.0 * cov.min(1.0);
        let da = d[3] as f32 / 255.0;
        let oa = sa + da * (1.0 - sa);
        if oa <= 0.0 {
            return;
        }
        let mut o = [0u8; 4];
        for i in 0..3 {
            o[i] = ((c[i] as f32 * sa + d[i] as f32 * da * (1.0 - sa)) / oa).round() as u8;
        }
        o[3] = (oa * 255.0).round() as u8;
        self.img.put_pixel(x as u32, y as u32, Rgba(o));
    }

    /// Fill every pixel of the box `(x0, y0, x1, y1)` (device pixels) by the coverage of `inside`.
    fn shape(&mut self, b: (f32, f32, f32, f32), c: C, inside: impl Fn(f32, f32) -> bool) {
        let (x0, y0) = (b.0.floor().max(0.0) as i32, b.1.floor().max(0.0) as i32);
        let (x1, y1) = (b.2.ceil().min(self.img.width() as f32) as i32, b.3.ceil().min(self.img.height() as f32) as i32);
        for y in y0..y1 {
            for x in x0..x1 {
                let mut n = 0;
                for sy in 0..4 {
                    for sx in 0..4 {
                        if inside(x as f32 + (sx as f32 + 0.5) / 4.0, y as f32 + (sy as f32 + 0.5) / 4.0) {
                            n += 1;
                        }
                    }
                }
                self.put(x, y, c, n as f32 / 16.0);
            }
        }
    }

    // Icon-space helpers (coordinates go through ox/oy/s).
    fn t(&self, x: f32, y: f32) -> (f32, f32) {
        (self.ox + x * self.s, self.oy + y * self.s)
    }

    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: C) {
        self.rrect(x, y, w, h, 0.0, c);
    }

    fn rrect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: C) {
        let (ax, ay) = self.t(x, y);
        let (bx, by) = self.t(x + w, y + h);
        let r = r * self.s;
        self.shape((ax, ay, bx, by), c, |px, py| {
            let qx = (px - (ax + bx) / 2.0).abs() - ((bx - ax) / 2.0 - r);
            let qy = (py - (ay + by) / 2.0).abs() - ((by - ay) / 2.0 - r);
            let out = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
            out + qx.max(qy).min(0.0) - r <= 0.0
        });
    }

    /// Outline of a rounded rect, `t` thick.
    fn rframe(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, t: f32, c: C) {
        let (ax, ay) = self.t(x, y);
        let (bx, by) = self.t(x + w, y + h);
        let (r, t) = (r * self.s, t * self.s);
        let sd = move |px: f32, py: f32, inset: f32| {
            let rr = (r - inset).max(0.0);
            let qx = (px - (ax + bx) / 2.0).abs() - ((bx - ax) / 2.0 - inset - rr);
            let qy = (py - (ay + by) / 2.0).abs() - ((by - ay) / 2.0 - inset - rr);
            (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - rr
        };
        self.shape((ax, ay, bx, by), c, |px, py| sd(px, py, 0.0) <= 0.0 && sd(px, py, t) > 0.0);
    }

    fn circle(&mut self, cx: f32, cy: f32, r: f32, c: C) {
        let (cx, cy) = self.t(cx, cy);
        let r = r * self.s;
        self.shape((cx - r, cy - r, cx + r, cy + r), c, |x, y| (x - cx).powi(2) + (y - cy).powi(2) <= r * r);
    }

    fn ring(&mut self, cx: f32, cy: f32, r: f32, t: f32, c: C) {
        self.arc(cx, cy, r, t, 0.0, TAU, c);
    }

    /// Arc of radius `r` (centre line), `t` thick, from angle `a0` to `a1` (radians, y down).
    #[allow(clippy::too_many_arguments)]
    fn arc(&mut self, cx: f32, cy: f32, r: f32, t: f32, a0: f32, a1: f32, c: C) {
        let (cx, cy) = self.t(cx, cy);
        let (r, t) = (r * self.s, t * self.s);
        let o = r + t;
        self.shape((cx - o, cy - o, cx + o, cy + o), c, |x, y| {
            let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
            if (d - r).abs() > t / 2.0 {
                return false;
            }
            let a = (y - cy).atan2(x - cx).rem_euclid(TAU);
            let (s, e) = (a0.rem_euclid(TAU), a1 - a0);
            e >= TAU || (a - s).rem_euclid(TAU) <= e
        });
    }

    /// Line segment with round caps.
    fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, t: f32, c: C) {
        let (ax, ay) = self.t(x0, y0);
        let (bx, by) = self.t(x1, y1);
        let h = t * self.s / 2.0;
        let b = (ax.min(bx) - h, ay.min(by) - h, ax.max(bx) + h, ay.max(by) + h);
        self.shape(b, c, |x, y| seg_dist(x, y, ax, ay, bx, by) <= h);
    }

    fn poly(&mut self, pts: &[(f32, f32)], c: C) {
        let p: Vec<(f32, f32)> = pts.iter().map(|&(x, y)| self.t(x, y)).collect();
        let b = p.iter().fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |b, &(x, y)| (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y)));
        self.shape(b, c, |x, y| in_poly(&p, x, y));
    }

    fn polyline(&mut self, pts: &[(f32, f32)], t: f32, c: C) {
        for w in pts.windows(2) {
            self.line(w[0].0, w[0].1, w[1].0, w[1].1, t, c);
        }
    }

    /// Text with its top-left at (x, y) (device pixels). Returns the advance width.
    fn text(&mut self, font: &[u8], size: f32, x: f32, y: f32, s: &str, c: C) -> f32 {
        let f = FontRef::try_from_slice(font).expect("bundled font");
        let sf = f.as_scaled(PxScale::from(size));
        let mut pen = x;
        let base = y + sf.ascent();
        let mut prev = None;
        for ch in s.chars() {
            let id = f.glyph_id(ch);
            if let Some(p) = prev {
                pen += sf.kern(p, id);
            }
            let g = id.with_scale_and_position(size, ab_glyph::point(pen, base));
            if let Some(o) = f.outline_glyph(g) {
                let bb = o.px_bounds();
                o.draw(|gx, gy, cov| self.put(bb.min.x as i32 + gx as i32, bb.min.y as i32 + gy as i32, c, cov));
            }
            pen += sf.h_advance(id);
            prev = Some(id);
        }
        pen - x
    }

    fn text_width(font: &[u8], size: f32, s: &str) -> f32 {
        let f = FontRef::try_from_slice(font).expect("bundled font");
        let sf = f.as_scaled(PxScale::from(size));
        s.chars().map(|ch| sf.h_advance(f.glyph_id(ch))).sum()
    }

    /// Cut `s` out of the alpha channel (legends seen through the keycaps).
    fn cut_text(&mut self, font: &[u8], size: f32, x: f32, y: f32, s: &str, depth: f32) {
        let mut mask = Cv::new(self.img.width(), self.img.height());
        mask.text(font, size, x, y, s, [255, 255, 255, 255]);
        self.cut_mask(&mask, depth);
    }

    fn cut_mask(&mut self, mask: &Cv, depth: f32) {
        for (x, y, m) in mask.img.enumerate_pixels() {
            let cov = m.0[3] as f32 / 255.0;
            if cov > 0.0 {
                let p = self.img.get_pixel_mut(x, y);
                p.0[3] = (p.0[3] as f32 * (1.0 - cov * depth)).round() as u8;
            }
        }
    }
}

fn seg_dist(x: f32, y: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let (dx, dy) = (bx - ax, by - ay);
    let l = dx * dx + dy * dy;
    let t = if l == 0.0 { 0.0 } else { (((x - ax) * dx + (y - ay) * dy) / l).clamp(0.0, 1.0) };
    ((x - ax - t * dx).powi(2) + (y - ay - t * dy).powi(2)).sqrt()
}

fn in_poly(p: &[(f32, f32)], x: f32, y: f32) -> bool {
    let mut inside = false;
    let mut j = p.len() - 1;
    for i in 0..p.len() {
        let (xi, yi) = p[i];
        let (xj, yj) = p[j];
        if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn hsv(h: f32, s: f32, v: f32) -> C {
    let h6 = h.rem_euclid(1.0) * 6.0;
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
    rgb((r * 255.0).round() as u8, (g * 255.0).round() as u8, (b * 255.0).round() as u8)
}

// ---------------------------------------------------------------------------------------
// Vector icons, designed in a 20x20 box.

fn icon(cv: &mut Cv, name: &str, c: C) {
    let t = 1.6;
    match name {
        "home" => {
            cv.polyline(&[(2.5, 9.5), (10.0, 3.0), (17.5, 9.5)], t, c);
            cv.polyline(&[(4.5, 8.5), (4.5, 17.0), (15.5, 17.0), (15.5, 8.5)], t, c);
            cv.polyline(&[(8.3, 17.0), (8.3, 12.0), (11.7, 12.0), (11.7, 17.0)], t, c);
        }
        "keyboard" => {
            cv.rframe(1.0, 4.5, 18.0, 11.0, 1.5, 1.4, c);
            for (i, y) in [7.5f32, 10.0].iter().enumerate() {
                for k in 0..(6 - i) {
                    cv.rect(3.6 + k as f32 * 2.5 + i as f32 * 1.2, *y - 0.6, 1.3, 1.2, c);
                }
            }
            cv.rect(6.0, 12.2, 8.0, 1.3, c);
        }
        "macro" => {
            cv.rframe(1.5, 3.5, 17.0, 13.0, 1.5, 1.4, c);
            cv.polyline(&[(5.0, 7.5), (8.0, 10.0), (5.0, 12.5)], t, c);
            cv.line(9.5, 12.8, 14.5, 12.8, t, c);
        }
        "bulb" => {
            cv.arc(10.0, 8.0, 5.2, t, PI * 0.78, PI * 2.22, c);
            cv.polyline(&[(6.3, 11.7), (7.6, 14.2), (12.4, 14.2), (13.7, 11.7)], t, c);
            cv.line(7.8, 16.6, 12.2, 16.6, t, c);
            for a in [-0.9f32, -0.45, 0.0, 0.45, 0.9] {
                let a = a - PI / 2.0;
                cv.line(10.0 + a.cos() * 7.4, 8.0 + a.sin() * 7.4, 10.0 + a.cos() * 8.8, 8.0 + a.sin() * 8.8, 1.1, c);
            }
        }
        "star" => {
            cv.ring(10.0, 10.0, 8.3, 1.4, c);
            let pts: Vec<(f32, f32)> = (0..10)
                .map(|i| {
                    let a = -PI / 2.0 + i as f32 * PI / 5.0;
                    let r = if i % 2 == 0 { 5.2 } else { 2.3 };
                    (10.0 + a.cos() * r, 10.4 + a.sin() * r)
                })
                .collect();
            let mut closed = pts.clone();
            closed.push(pts[0]);
            cv.polyline(&closed, 1.2, c);
        }
        "globe" => {
            cv.ring(10.0, 10.0, 6.0, 1.3, c);
            cv.line(10.0, 4.0, 10.0, 16.0, 1.2, c);
            cv.line(4.0, 10.0, 16.0, 10.0, 1.2, c);
            for a in 0..8 {
                let a = a as f32 * PI / 4.0;
                cv.line(10.0 + a.cos() * 7.6, 10.0 + a.sin() * 7.6, 10.0 + a.cos() * 9.4, 10.0 + a.sin() * 9.4, 1.2, c);
            }
        }
        "note" => {
            cv.rframe(1.5, 1.5, 17.0, 17.0, 3.5, 1.4, c);
            cv.circle(8.0, 13.5, 2.0, c);
            cv.line(9.6, 13.4, 9.6, 5.5, 1.3, c);
            cv.poly(&[(9.0, 5.0), (13.5, 6.3), (13.5, 8.6), (9.0, 7.3)], c);
        }
        "music" => {
            cv.circle(6.5, 14.5, 2.4, c);
            cv.circle(14.5, 12.5, 2.4, c);
            cv.line(8.5, 14.5, 8.5, 4.5, 1.4, c);
            cv.line(16.5, 12.5, 16.5, 2.5, 1.4, c);
            cv.poly(&[(7.8, 3.8), (17.2, 1.8), (17.2, 4.6), (7.8, 6.6)], c);
        }
        "gear" => {
            let teeth: Vec<(f32, f32)> = (0..32)
                .map(|i| {
                    let a = i as f32 * TAU / 32.0;
                    let r = if (i / 2) % 2 == 0 { 9.0 } else { 7.0 };
                    (10.0 + a.cos() * r, 10.0 + a.sin() * r)
                })
                .collect();
            let mut closed = teeth.clone();
            closed.push(teeth[0]);
            cv.polyline(&closed, 1.3, c);
            cv.ring(10.0, 10.0, 3.0, 1.4, c);
        }
        "pc" => {
            cv.rframe(2.0, 3.0, 16.0, 10.5, 1.0, 1.4, c);
            cv.line(10.0, 13.5, 10.0, 16.0, 1.4, c);
            cv.line(6.0, 16.5, 14.0, 16.5, 1.4, c);
        }
        "cal" => {
            cv.rframe(2.5, 4.0, 15.0, 13.5, 1.0, 1.4, c);
            cv.rect(2.5, 4.0, 15.0, 3.5, c);
            cv.line(6.5, 2.5, 6.5, 5.0, 1.4, c);
            cv.line(13.5, 2.5, 13.5, 5.0, 1.4, c);
            for k in 0..6 {
                cv.rect(5.0 + (k % 3) as f32 * 3.8, 9.5 + (k / 3) as f32 * 3.6, 2.0, 2.0, c);
            }
        }
        "email" => {
            cv.rframe(2.0, 4.5, 16.0, 11.0, 1.0, 1.4, c);
            cv.polyline(&[(2.8, 5.5), (10.0, 11.0), (17.2, 5.5)], 1.4, c);
        }
        "playpause" => {
            cv.poly(&[(3.0, 5.0), (10.0, 10.0), (3.0, 15.0)], c);
            cv.rect(12.0, 5.0, 2.2, 10.0, c);
            cv.rect(15.6, 5.0, 2.2, 10.0, c);
        }
        "stop" => cv.rect(5.0, 5.0, 10.0, 10.0, c),
        "pre" => {
            cv.rect(3.5, 5.0, 2.0, 10.0, c);
            cv.poly(&[(11.0, 5.0), (5.5, 10.0), (11.0, 15.0)], c);
            cv.poly(&[(16.5, 5.0), (11.0, 10.0), (16.5, 15.0)], c);
        }
        "next" => {
            cv.poly(&[(3.5, 5.0), (9.0, 10.0), (3.5, 15.0)], c);
            cv.poly(&[(9.0, 5.0), (14.5, 10.0), (9.0, 15.0)], c);
            cv.rect(14.5, 5.0, 2.0, 10.0, c);
        }
        "vol_up" | "vol_down" | "vol_mute" => {
            cv.poly(&[(2.5, 7.5), (5.5, 7.5), (9.5, 4.0), (9.5, 16.0), (5.5, 12.5), (2.5, 12.5)], c);
            match name {
                "vol_up" => {
                    cv.line(12.0, 10.0, 17.5, 10.0, 1.5, c);
                    cv.line(14.75, 7.25, 14.75, 12.75, 1.5, c);
                }
                "vol_down" => cv.line(12.0, 10.0, 17.5, 10.0, 1.5, c),
                _ => {
                    cv.line(12.0, 7.5, 17.0, 12.5, 1.5, c);
                    cv.line(17.0, 7.5, 12.0, 12.5, 1.5, c);
                }
            }
        }
        "refresh" => {
            cv.arc(10.0, 10.0, 6.0, 1.5, PI * 0.1, PI * 1.75, c);
            cv.poly(&[(16.8, 2.8), (17.2, 8.6), (11.8, 6.4)], c);
        }
        "close" => {
            cv.line(4.5, 4.5, 15.5, 15.5, 1.6, c);
            cv.line(15.5, 4.5, 4.5, 15.5, 1.6, c);
        }
        "back" | "fwd" => {
            let (a, b) = if name == "back" { (16.0, 4.0) } else { (4.0, 16.0) };
            cv.line(a, 10.0, b, 10.0, 1.6, c);
            let d = if name == "back" { 5.0 } else { -5.0 };
            cv.polyline(&[(b + d, 5.0), (b, 10.0), (b + d, 15.0)], 1.6, c);
        }
        "fav" => {
            let pts: Vec<(f32, f32)> = (0..10)
                .map(|i| {
                    let a = -PI / 2.0 + i as f32 * PI / 5.0;
                    let r = if i % 2 == 0 { 8.5 } else { 3.6 };
                    (10.0 + a.cos() * r, 10.8 + a.sin() * r)
                })
                .collect();
            cv.poly(&pts, c);
        }
        "search" => {
            cv.ring(8.5, 8.5, 5.0, 1.6, c);
            cv.line(12.2, 12.2, 17.0, 17.0, 2.0, c);
        }
        "add" => {
            cv.line(10.0, 3.0, 10.0, 17.0, 1.8, c);
            cv.line(3.0, 10.0, 17.0, 10.0, 1.8, c);
        }
        "minus" => cv.line(3.0, 10.0, 17.0, 10.0, 1.8, c),
        "trash" => {
            cv.line(3.5, 5.0, 16.5, 5.0, 1.5, c);
            cv.polyline(&[(7.5, 5.0), (7.5, 2.8), (12.5, 2.8), (12.5, 5.0)], 1.3, c);
            cv.polyline(&[(5.0, 5.5), (6.0, 17.0), (14.0, 17.0), (15.0, 5.5)], 1.4, c);
            cv.line(8.5, 8.0, 8.5, 14.5, 1.2, c);
            cv.line(11.5, 8.0, 11.5, 14.5, 1.2, c);
        }
        "edit" => {
            cv.poly(&[(13.5, 2.5), (17.5, 6.5), (7.5, 16.5), (3.5, 12.5)], c);
            cv.poly(&[(3.0, 13.5), (6.5, 17.0), (2.2, 17.8)], c);
        }
        "import" | "export" => {
            cv.polyline(&[(3.0, 12.0), (3.0, 17.0), (17.0, 17.0), (17.0, 12.0)], 1.5, c);
            cv.line(10.0, 2.5, 10.0, 12.5, 1.6, c);
            if name == "import" {
                cv.polyline(&[(6.0, 8.5), (10.0, 12.5), (14.0, 8.5)], 1.6, c);
            } else {
                cv.polyline(&[(6.0, 6.5), (10.0, 2.5), (14.0, 6.5)], 1.6, c);
            }
        }
        "copy" => {
            cv.rframe(2.5, 2.5, 10.5, 11.5, 1.0, 1.4, c);
            cv.rframe(7.0, 6.5, 10.5, 11.5, 1.0, 1.4, c);
        }
        "undo" => {
            cv.arc(11.0, 11.0, 5.5, 1.6, -PI * 0.5, PI * 0.5, c);
            cv.line(5.0, 5.5, 11.0, 5.5, 1.6, c);
            cv.line(11.0, 16.5, 7.0, 16.5, 1.6, c);
            cv.poly(&[(2.5, 5.5), (6.5, 2.0), (6.5, 9.0)], c);
        }
        "erase" => {
            cv.poly(&[(11.5, 2.5), (18.0, 9.0), (10.5, 16.5), (4.0, 10.0)], c);
            cv.line(4.0, 17.2, 16.5, 17.2, 1.4, c);
        }
        "up" | "down" | "left" | "right" => {
            let pts = match name {
                "up" => [(10.0, 4.0), (16.0, 11.0), (4.0, 11.0)],
                "down" => [(10.0, 16.0), (16.0, 9.0), (4.0, 9.0)],
                "left" => [(4.0, 10.0), (11.0, 4.0), (11.0, 16.0)],
                _ => [(16.0, 10.0), (9.0, 4.0), (9.0, 16.0)],
            };
            cv.poly(&pts, c);
        }
        _ => cv.rframe(3.0, 3.0, 14.0, 14.0, 2.0, 1.4, c),
    }
}

/// `frames` icon frames of `fw` x `h` side by side, `name` drawn centred in `box_px` pixels.
fn icon_strip(name: &str, fw: u32, h: u32, box_px: f32, colors: &[C]) -> RgbaImage {
    let mut cv = Cv::new(fw * colors.len() as u32, h);
    for (i, &c) in colors.iter().enumerate() {
        cv.s = box_px / 20.0;
        cv.ox = i as f32 * fw as f32 + (fw as f32 - box_px) / 2.0;
        cv.oy = (h as f32 - box_px) / 2.0;
        icon(&mut cv, name, c);
    }
    cv.img
}

// ---------------------------------------------------------------------------------------
// Large art

fn background() -> RgbaImage {
    let (w, h) = (1200u32, 720u32);
    let mut cv = Cv::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let dx = (x as f32 - 820.0) / 900.0;
            let dy = (y as f32 - 300.0) / 700.0;
            let v = (0.16 - (dx * dx + dy * dy).sqrt() * 0.12).max(0.02);
            let g = (v * 255.0) as u8;
            cv.img.put_pixel(x, y, Rgba([g, g, g.saturating_add(1), 255]));
        }
    }
    // Hexagon network: orange in the middle, fading grey towards the right, gone on the left.
    let r = 52.0f32;
    let (hx, hy) = (r * 3.0f32.sqrt(), r * 1.5);
    for row in -1..((h as f32 / hy) as i32 + 2) {
        for col in -1..((w as f32 / hx) as i32 + 2) {
            let cx = col as f32 * hx + if row % 2 != 0 { hx / 2.0 } else { 0.0 } + 18.0;
            let cy = row as f32 * hy - 10.0;
            let wave = ((cy / 140.0).sin() * 60.0) + 640.0;
            let d = cx - wave;
            if d < -20.0 {
                continue;
            }
            let (col_c, a) = if d < 260.0 {
                let k = 1.0 - (d / 260.0).clamp(0.0, 1.0);
                ([0xD0, 0x5A, 0x10], (0.25 + 0.55 * k) * (1.0 - (cy - 360.0).abs() / 700.0))
            } else {
                ([0x70, 0x70, 0x70], 0.35)
            };
            let a = (a.clamp(0.0, 1.0) * 255.0) as u8;
            let c = [col_c[0], col_c[1], col_c[2], a];
            let pts: Vec<(f32, f32)> = (0..7).map(|i| {
                let ang = PI / 6.0 + i as f32 * PI / 3.0;
                (cx + ang.cos() * r * 0.92, cy + ang.sin() * r * 0.92)
            }).collect();
            cv.polyline(&pts, 2.2, c);
            for p in &pts[..6] {
                cv.circle(p.0, p.1, 2.6, c);
            }
        }
    }
    // Dark vignette on the left so the rail and panels stay readable.
    for y in 0..h {
        for x in 0..w.min(700) {
            let k = (1.0 - x as f32 / 700.0).powf(1.5) * 0.8;
            let p = cv.img.get_pixel_mut(x, y);
            for c in 0..3 {
                p.0[c] = (p.0[c] as f32 * (1.0 - k)) as u8;
            }
        }
    }
    cv.img
}

fn logo(w: u32, h: u32, size: f32) -> RgbaImage {
    let mut cv = Cv::new(w, h);
    let tw = Cv::text_width(FONT_EXTRABOLD, size, "EK375");
    let y = (h as f32 - size * 1.36) / 2.0;
    cv.text(FONT_EXTRABOLD, size, (w as f32 - tw) / 2.0, y, "EK375", rgb(0xC8, 0xC8, 0xC8));
    cv.img
}

/// Legend text of physical key `name`.
fn legend(name: &str) -> &str {
    match name {
        "esc" => "Esc",
        "tab" => "Tab",
        "shift" => "Shift",
        "enter" => "Enter",
        "control" => "Ctrl",
        "win" => "Win",
        "alt" => "Alt",
        "space" => "",
        "fn" => "Fn",
        "backspace" => "Back",
        "insert" => "Ins",
        "page up" => "PgUp",
        "page down" => "PgDn",
        "del" => "Del",
        "~" => "` ~",
        ";:" => "; :",
        "'\"" => "' \"",
        "\\|" => "\\ |",
        "<" => ", <",
        ">" => ". >",
        "?" => "/ ?",
        n => n,
    }
}

/// 800x300 keyboard map. With `cut`, legends are see-through (alpha < 255) so the screens can
/// light them with the key colours; otherwise they are painted in the keyboard's cyan.
fn keyboard(cut: bool) -> RgbaImage {
    let mut cv = Cv::new(800, 300);
    cv.rrect(46.0, 6.0, 706.0, 286.0, 10.0, rgb(0x34, 0x37, 0x3B));
    cv.rrect(50.0, 10.0, 698.0, 278.0, 8.0, rgb(0x1F, 0x22, 0x26));
    cv.rframe(46.0, 6.0, 706.0, 286.0, 10.0, 1.5, rgb(0x55, 0x59, 0x5E));
    // TFT screen at the top right.
    cv.rrect(655.0, 17.0, 80.0, 44.0, 3.0, rgb(0x0A, 0x0A, 0x0C));
    cv.rrect(660.0, 22.0, 70.0, 34.0, 2.0, rgb(0x05, 0x10, 0x1A));
    let tw = Cv::text_width(FONT_SEMIBOLD, 11.0, "11:20:35");
    cv.text(FONT_SEMIBOLD, 11.0, 695.0 - tw / 2.0, 30.0, "11:20:35", WHITE);
    let names = ek375::keymap::PHYSICAL_KEYS;
    for (i, &(x, y, w, h, _)) in crate::widgets::key_colors::KEYS.iter().enumerate() {
        let (x, y, w, h) = (x as f32 - 4.0, y as f32 - 4.0, w as f32 + 8.0, h as f32 + 8.0);
        cv.rrect(x, y, w, h, 3.0, rgb(0x17, 0x1F, 0x33));
        cv.rrect(x + 2.0, y + 1.5, w - 4.0, h - 6.0, 3.0, rgb(0x2A, 0x38, 0x58));
        cv.rframe(x + 2.0, y + 1.5, w - 4.0, h - 6.0, 3.0, 1.0, rgb(0x3A, 0x4B, 0x72));
        let name = names.get(i).map(|k| k.name).unwrap_or("");
        let mut mask = Cv::new(800, 300);
        match name {
            "left" | "right" | "up" | "down" => {
                mask.s = 0.6;
                mask.ox = x + w / 2.0 - 6.0;
                mask.oy = y + h / 2.0 - 8.0;
                icon(&mut mask, name, WHITE);
            }
            "space" => mask.rect(x + w / 2.0 - 14.0, y + h / 2.0 - 3.0, 28.0, 2.0, WHITE),
            _ => {
                let s = legend(name);
                let size = if s.chars().count() > 3 { 10.0 } else { 12.5 };
                mask.text(FONT_SEMIBOLD, size, x + 6.0, y + 3.0, s, WHITE);
            }
        }
        // Painted in cyan; with `cut` also partly see-through, so a key colour shows through.
        let tint = rgb(0x5C, 0xD6, 0xE6);
        for (px, py, m) in mask.img.enumerate_pixels() {
            cv.put(px as i32, py as i32, tint, m.0[3] as f32 / 255.0);
        }
        if cut {
            cv.cut_mask(&mask, 0.65);
        }
    }
    cv.img
}

/// 1000x400 start-screen render: the keyboard map scaled up a little.
fn device() -> RgbaImage {
    let kb = keyboard(false);
    let big = image::imageops::resize(&kb, 1000, 375, image::imageops::FilterType::CatmullRom);
    let mut img = RgbaImage::new(1000, 400);
    image::imageops::overlay(&mut img, &big, 0, 12);
    img
}

fn color_wheel() -> RgbaImage {
    let mut cv = Cv::new(240, 240);
    let (cx, cy, ro, ri) = (120.0f32, 120.0f32, 119.0f32, 63.0f32);
    for y in 0..240 {
        for x in 0..240 {
            let mut n = 0;
            let mut col = [0f32; 3];
            for sy in 0..4 {
                for sx in 0..4 {
                    let (px, py) = (x as f32 + (sx as f32 + 0.5) / 4.0, y as f32 + (sy as f32 + 0.5) / 4.0);
                    let d = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
                    if d <= ro && d >= ri {
                        n += 1;
                        // Red at the right, going counter-clockwise like the original.
                        let h = (-(py - cy).atan2(px - cx) / TAU).rem_euclid(1.0);
                        let c = hsv(h, 1.0, 1.0);
                        for i in 0..3 {
                            col[i] += c[i] as f32;
                        }
                    }
                }
            }
            if n > 0 {
                let c = [(col[0] / n as f32) as u8, (col[1] / n as f32) as u8, (col[2] / n as f32) as u8, 255];
                cv.put(x, y, c, n as f32 / 16.0);
            }
        }
    }
    cv.img
}

fn checkbox() -> RgbaImage {
    // Frames 0..3 unchecked (normal, hover, pressed, idle), 4..7 checked.
    let mut cv = Cv::new(18 * 8, 18);
    for f in 0..8 {
        cv.ox = f as f32 * 18.0;
        let edge = if f % 4 == 1 { WHITE } else { LIGHT };
        if f >= 4 {
            cv.rrect(1.0, 1.0, 16.0, 16.0, 3.0, ACCENT);
            cv.polyline(&[(4.5, 9.0), (7.8, 12.3), (13.5, 5.8)], 2.0, WHITE);
        } else {
            cv.rframe(1.0, 1.0, 16.0, 16.0, 3.0, 1.4, edge);
        }
    }
    cv.img
}

fn radio() -> RgbaImage {
    // Frames 0..3 off (normal, hover, pressed, idle), 4..7 on.
    let mut cv = Cv::new(18 * 8, 18);
    for f in 0..8 {
        cv.ox = f as f32 * 18.0;
        let c = if f % 4 == 1 { WHITE } else { LIGHT };
        cv.ring(9.0, 9.0, 7.3, 1.4, c);
        if f >= 4 {
            cv.circle(9.0, 9.0, 4.0, c);
        }
    }
    cv.img
}

fn switch(on: bool) -> RgbaImage {
    let mut cv = Cv::new(44, 26);
    cv.rrect(1.0, 3.0, 42.0, 20.0, 10.0, if on { YELLOW } else { DIM });
    if on {
        cv.text(FONT_EXTRABOLD, 10.0, 6.0, 5.5, "ON", rgb(0x20, 0x20, 0x20));
        cv.circle(32.0, 13.0, 8.0, rgb(0x60, 0x60, 0x60));
    } else {
        cv.circle(12.0, 13.0, 8.0, LIGHT);
        cv.text(FONT_EXTRABOLD, 10.0, 22.0, 5.5, "OFF", LIGHT);
    }
    cv.img
}

fn card(w: u32, h: u32, hover: bool) -> RgbaImage {
    let mut cv = Cv::new(w, h);
    cv.rrect(0.0, 0.0, w as f32, h as f32, 4.0, rgb(0x2B, 0x2B, 0x2B));
    cv.rframe(0.0, 0.0, w as f32, h as f32, 4.0, 2.0, if hover { ORANGE } else { rgb(0x4A, 0x4A, 0x4A) });
    cv.img
}

fn draw(path: &str) -> RgbaImage {
    let file = path.rsplit('/').next().unwrap_or(path).trim_end_matches(".png");
    // Rail tabs: normal, hover, selected.
    let tab = [rgb(0xC8, 0xC8, 0xC8), WHITE, ORANGE];
    let sys = [LIGHT, WHITE, ORANGE];
    let small4 = [LIGHT, WHITE, ORANGE, GREY];
    match file {
        "main_bkg" => background(),
        "logo" => logo(129, 50, 30.0),
        "logo_kb" => logo(67, 26, 16.0),
        "singledevice_keyboardK870T" => device(),
        "img_keyboard_k870T" => keyboard(true),
        "tab_home" => icon_strip("home", 36, 36, 32.0, &tab),
        "tab_customkey" => icon_strip("keyboard", 36, 36, 34.0, &tab),
        "tab_macro" => icon_strip("macro", 36, 36, 32.0, &tab),
        "tab_light" => icon_strip("bulb", 36, 36, 34.0, &tab),
        "tab_lcd" => {
            let mut cv = Cv::new(32 * 3, 22);
            for (i, c) in tab.iter().enumerate() {
                let x = i as f32 * 32.0;
                cv.rframe(x + 1.0, 1.0, 30.0, 20.0, 2.0, 2.0, *c);
                let tw = Cv::text_width(FONT_EXTRABOLD, 11.0, "TFT");
                cv.text(FONT_EXTRABOLD, 11.0, x + 16.0 - tw / 2.0, 3.0, "TFT", *c);
            }
            cv.img
        }
        "tab_customlightmode" => icon_strip("star", 36, 36, 34.0, &tab),
        "tab_customlight" => icon_strip("globe", 36, 36, 34.0, &tab),
        "tab_music" => icon_strip("note", 36, 36, 34.0, &tab),
        "tab_config" => icon_strip("gear", 36, 36, 34.0, &tab),
        "sysbtn_min" | "main_sysbtn_min" | "sysbtn_close" | "main_sysbtn_close" => {
            let s = if file.starts_with("main") { 30 } else { 20 };
            let mut cv = Cv::new(s * 3, s);
            for (i, c) in sys.iter().enumerate() {
                cv.s = s as f32 / 20.0;
                cv.ox = (i as u32 * s) as f32;
                if file.ends_with("min") {
                    cv.line(3.0, 10.0, 17.0, 10.0, 1.3, *c);
                } else {
                    cv.line(3.5, 3.5, 16.5, 16.5, 1.3, *c);
                    cv.line(16.5, 3.5, 3.5, 16.5, 1.3, *c);
                }
            }
            cv.img
        }
        "icon_pc" | "icon_cal" | "icon_email" | "icon_music" | "icon_playpause" | "icon_stop" | "icon_pre" | "icon_next" | "icon_vol_up" | "icon_vol_down" | "icon_vol_mute" | "icon_home" => {
            icon_strip(&file[5..], 20, 20, 18.0, &[LIGHT])
        }
        "icon_web_refresh" => icon_strip("refresh", 20, 20, 18.0, &[LIGHT]),
        "icon_web_stop" => icon_strip("close", 20, 20, 18.0, &[LIGHT]),
        "icon_web_backward" => icon_strip("back", 20, 20, 18.0, &[LIGHT]),
        "icon_web_foreward" => icon_strip("fwd", 20, 20, 18.0, &[LIGHT]),
        "icon_favorites" => icon_strip("fav", 20, 20, 18.0, &[LIGHT]),
        "icon_web_search" => icon_strip("search", 20, 20, 18.0, &[LIGHT]),
        // Toolbars: normal, hover, pressed, idle.
        "imgbtn_add" => icon_strip("add", 20, 20, 18.0, &small4),
        "imgbtn_del" => icon_strip("trash", 20, 20, 18.0, &small4),
        "imgbtn_edit" => icon_strip("edit", 20, 20, 18.0, &small4),
        "imgbtn_import" => icon_strip("import", 20, 20, 18.0, &small4),
        "imgbtn_export" => icon_strip("export", 20, 20, 18.0, &small4),
        "btn_record_del" => icon_strip("trash", 20, 20, 18.0, &small4),
        "btn_record_up" => icon_strip("up", 20, 20, 18.0, &small4),
        "btn_record_down" => icon_strip("down", 20, 20, 18.0, &small4),
        // LCD editor tools: normal, hover, active, disabled.
        "imgbtn_lcd_add" => icon_strip("add", 30, 30, 22.0, &[LIGHT, WHITE, ORANGE, DIM]),
        "imgbtn_lcd_copy" => icon_strip("copy", 30, 30, 22.0, &[LIGHT, WHITE, ORANGE, DIM]),
        "imgbtn_lcd_edit" => icon_strip("edit", 30, 30, 22.0, &[LIGHT, WHITE, ORANGE, DIM]),
        "imgbtn_lcd_revoke" => icon_strip("undo", 30, 30, 22.0, &[LIGHT, WHITE, ORANGE, DIM]),
        "imgbtn_lcd_erase" => icon_strip("erase", 30, 30, 22.0, &[LIGHT, WHITE, ORANGE, DIM]),
        "imgbtn_lcd_del" => icon_strip("trash", 30, 30, 22.0, &[LIGHT, WHITE, ORANGE, DIM]),
        "lcdlist_item_normal" => card(174, 129, false),
        "lcdlist_item_hover" => card(174, 129, true),
        "imageview_item_normal" => card(182, 106, false),
        "imageview_item_hover" => card(182, 106, true),
        "btn_lcdbutton1" => {
            let mut cv = Cv::new(880, 27);
            for i in 0..4 {
                cv.rrect(i as f32 * 220.0, 0.0, 220.0, 27.0, 4.0, [ACCENT, ORANGE, ACCENT, DIM][i]);
            }
            cv.img
        }
        "img_edit2" => card(100, 30, false),
        "btn_help" => {
            let mut cv = Cv::new(21, 21);
            cv.ring(10.5, 10.5, 9.0, 1.4, LIGHT);
            let tw = Cv::text_width(FONT_EXTRABOLD, 13.0, "?");
            cv.text(FONT_EXTRABOLD, 13.0, 10.5 - tw / 2.0, 1.5, "?", LIGHT);
            cv.img
        }
        "btn_checkbox" => checkbox(),
        "btn_radiobox" => radio(),
        "img_switch_on" => switch(true),
        "img_switch_off" => switch(false),
        "img_thumb" => {
            let mut cv = Cv::new(16, 27);
            cv.circle(8.0, 13.5, 7.0, WHITE);
            cv.ring(8.0, 13.5, 6.5, 1.0, LIGHT);
            cv.img
        }
        "img_circlepalette" => color_wheel(),
        // Direction arrows (names mirrored as in the original skin): idle, hover, ..., selected.
        "img_direction_right" | "img_direction_left" | "img_direction_top" | "img_direction_bottom" => {
            let shape = match file {
                "img_direction_right" => "back",
                "img_direction_left" => "fwd",
                "img_direction_top" => "up_arrow",
                _ => "down_arrow",
            };
            let colors = [GREY, WHITE, WHITE, WHITE, YELLOW, YELLOW];
            let mut cv = Cv::new(30 * colors.len() as u32, 30);
            for (i, c) in colors.iter().enumerate() {
                cv.s = 1.3;
                cv.ox = i as f32 * 30.0 + 2.0;
                cv.oy = 2.0;
                match shape {
                    "up_arrow" => {
                        cv.line(10.0, 4.0, 10.0, 16.0, 2.2, *c);
                        cv.polyline(&[(5.0, 9.0), (10.0, 4.0), (15.0, 9.0)], 2.2, *c);
                    }
                    "down_arrow" => {
                        cv.line(10.0, 4.0, 10.0, 16.0, 2.2, *c);
                        cv.polyline(&[(5.0, 11.0), (10.0, 16.0), (15.0, 11.0)], 2.2, *c);
                    }
                    s => icon(&mut cv, s, *c),
                }
            }
            cv.img
        }
        _ => {
            // Unknown name: a small neutral square so nothing breaks.
            let mut cv = Cv::new(20, 20);
            icon(&mut cv, "", GREY);
            cv.img
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_skin_decodes_at_the_expected_size() {
        if has_vendor_skin() {
            return;
        }
        let sizes: [(&str, u32, u32); 8] = [
            ("main_bkg.png", 1200, 720),
            ("logo/logo.png", 129, 50),
            ("logo/logo_kb.png", 67, 26),
            ("device/singledevice_keyboardK870T.png", 1000, 400),
            ("keyboard/img_keyboard_k870T.png", 800, 300),
            ("img_circlepalette.png", 240, 240),
            ("icon/tab_home.png", 108, 36),
            ("btn_checkbox.png", 144, 18),
        ];
        for (p, w, h) in sizes {
            let img = image::load_from_memory(skin(p)).unwrap();
            assert_eq!((img.width(), img.height()), (w, h), "{p}");
        }
    }

    #[test]
    fn keyboard_legends_are_see_through() {
        if has_vendor_skin() {
            return;
        }
        let img = image::load_from_memory(skin("keyboard/img_keyboard_k870T.png")).unwrap().to_rgba8();
        for &(x, y, w, h, _) in crate::widgets::key_colors::KEYS.iter().take(13) {
            let cut = (x..x + w).flat_map(|px| (y..y + h).map(move |py| (px, py))).any(|(px, py)| img.get_pixel(px as u32, py as u32).0[3] < 250);
            assert!(cut, "key at {x},{y} has no legend");
        }
    }
}
