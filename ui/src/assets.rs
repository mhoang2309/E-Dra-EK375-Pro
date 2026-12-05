//! Original E-Dra skin assets (embedded from `skins/theme1`) as GPU textures.
//!
//! The GL backend blends in linear colour space whereas the original (GDI+)
//! blends in gamma space, so any semi-transparent pixel drawn by the GPU comes
//! out too bright. To stay pixel-exact, everything that has alpha is *baked*
//! onto the (static) background image on the CPU with gamma-space blending and
//! uploaded as an opaque texture that is drawn at exactly that position:
//! [`Assets::bake`] for images, [`Assets::bake_sprite`] for 4-state strips and
//! [`Assets::bake_overlay`] for translucent white panels.
use eframe::egui::{self, pos2, vec2, Color32, ColorImage, Painter, Pos2, Rect, TextureHandle, TextureOptions};
use image::RgbaImage;

macro_rules! png {
    ($p:literal) => {
        include_bytes!(concat!("../../E-Dra EK375Pro Driver/skins/theme1/", $p))
    };
}

fn decode(bytes: &[u8]) -> RgbaImage {
    image::load_from_memory(bytes).expect("embedded png").to_rgba8()
}

fn upload(ctx: &egui::Context, name: &str, w: usize, h: usize, rgba: &[u8]) -> TextureHandle {
    ctx.load_texture(name, ColorImage::from_rgba_unmultiplied([w, h], rgba), TextureOptions::NEAREST)
}

/// Frame indices of the 4-state sprites.
pub mod state {
    pub const NORMAL: usize = 0;
    pub const HOVER: usize = 1;
    pub const ACTIVE: usize = 2;
}

/// Opaque textures of one sprite strip, baked at a fixed position.
pub struct Baked {
    pub frames: Vec<TextureHandle>,
    pub rect: Rect,
}

impl Baked {
    /// Draw `frame` (clamped) at the position it was baked for.
    pub fn paint(&self, painter: &Painter, frame: usize) {
        let t = &self.frames[frame.min(self.frames.len() - 1)];
        painter.image(t.id(), self.rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    }
}

pub struct Assets {
    /// 1200x720 window background (hexagon art), also the baking backdrop.
    pub bkg: RgbaImage,
    pub background: TextureHandle,
    /// 129x50 start-screen logo at (10,5).
    pub logo_big: TextureHandle,
    /// 67x26 main-view logo at (10,13).
    pub logo_small: TextureHandle,
    /// 1000x400 start-screen keyboard render at (100,190).
    pub device: TextureHandle,
    /// The same render in black and white: start screen while no keyboard is connected.
    pub device_gray: TextureHandle,
    /// 800x300 keyboard render of the editing screens at (345,120).
    pub keyboard: TextureHandle,
    /// Rail icons: Home, Custom Key, Macro, Light, TFT, Custom Light Mode, Custom Light, Music, Settings.
    pub tabs: Vec<Baked>,
    pub min_small: Baked,
    pub close_small: Baked,
    pub min_big: Baked,
    pub close_big: Baked,
}

pub const LOGO_BIG_POS: Pos2 = pos2(10.0, 5.0);
pub const LOGO_SMALL_POS: Pos2 = pos2(10.0, 13.0);
pub const DEVICE_POS: Pos2 = pos2(100.0, 190.0);
pub const KEYBOARD_POS: Pos2 = pos2(345.0, 120.0);
pub const MIN_SMALL_POS: Pos2 = pos2(1125.0, 15.0);
pub const CLOSE_SMALL_POS: Pos2 = pos2(1160.0, 15.0);
pub const MIN_BIG_POS: Pos2 = pos2(1110.0, 15.0);
pub const CLOSE_BIG_POS: Pos2 = pos2(1150.0, 15.0);
/// Top-left corner of each rail icon (the TFT icon is 32x22, centred on the 36px grid).
pub const RAIL_ICON_POS: [Pos2; 9] = [
    pos2(13.0, 62.0),
    pos2(13.0, 122.0),
    pos2(13.0, 183.0),
    pos2(13.0, 244.0),
    pos2(15.0, 312.0),
    pos2(13.0, 366.0),
    pos2(13.0, 427.0),
    pos2(13.0, 488.0),
    pos2(13.0, 642.0),
];

/// Gamma-space "source over" of `src` (unmultiplied RGBA) onto the opaque backdrop at `pos`.
fn blend(bkg: &RgbaImage, src: &RgbaImage, pos: (i32, i32), crop: (u32, u32, u32, u32)) -> Vec<u8> {
    let (cx, cy, cw, ch) = crop;
    let mut out = Vec::with_capacity((cw * ch * 4) as usize);
    for y in 0..ch {
        for x in 0..cw {
            let s = src.get_pixel(cx + x, cy + y).0;
            let (bx, by) = (pos.0 + x as i32, pos.1 + y as i32);
            let d = if bx >= 0 && by >= 0 && (bx as u32) < bkg.width() && (by as u32) < bkg.height() { bkg.get_pixel(bx as u32, by as u32).0 } else { [0, 0, 0, 255] };
            let a = s[3] as u32;
            for c in 0..3 {
                out.push(((s[c] as u32 * a + d[c] as u32 * (255 - a) + 127) / 255) as u8);
            }
            out.push(255);
        }
    }
    out
}

impl Assets {
    pub fn new(ctx: &egui::Context) -> Self {
        let bkg = decode(png!("main_bkg.png"));
        crate::gditext::set_background(bkg.clone());
        let mut a = Self {
            background: upload(ctx, "main_bkg", bkg.width() as usize, bkg.height() as usize, bkg.as_raw()),
            logo_big: placeholder(ctx),
            logo_small: placeholder(ctx),
            device: placeholder(ctx),
            device_gray: placeholder(ctx),
            keyboard: placeholder(ctx),
            tabs: Vec::new(),
            min_small: empty_baked(ctx),
            close_small: empty_baked(ctx),
            min_big: empty_baked(ctx),
            close_big: empty_baked(ctx),
            bkg,
        };
        a.logo_big = a.bake(ctx, "logo", png!("logo/logo.png"), LOGO_BIG_POS);
        a.logo_small = a.bake(ctx, "logo_kb", png!("logo/logo_kb.png"), LOGO_SMALL_POS);
        a.device = a.bake(ctx, "device", png!("device/singledevice_keyboardK870T.png"), DEVICE_POS);
        a.device_gray = {
            let mut img = decode(png!("device/singledevice_keyboardK870T.png"));
            for p in img.pixels_mut() {
                let [r, g, b, _] = p.0;
                let y = ((r as u32 * 299 + g as u32 * 587 + b as u32 * 114) / 1000) as u8;
                p.0[..3].copy_from_slice(&[y, y, y]);
            }
            let px = blend(&a.bkg, &img, (DEVICE_POS.x as i32, DEVICE_POS.y as i32), (0, 0, img.width(), img.height()));
            upload(ctx, "device_gray", img.width() as usize, img.height() as usize, &px)
        };
        a.keyboard = a.bake(ctx, "keyboard", png!("keyboard/img_keyboard_k870T.png"), KEYBOARD_POS);
        let tabs: [(&str, &[u8], u32); 9] = [
            ("tab_home", png!("icon/tab_home.png"), 36),
            ("tab_customkey", png!("icon/tab_customkey.png"), 36),
            ("tab_macro", png!("icon/tab_macro.png"), 36),
            ("tab_light", png!("icon/tab_light.png"), 36),
            ("tab_lcd", png!("icon/tab_lcd.png"), 32),
            ("tab_customlightmode", png!("icon/tab_customlightmode.png"), 36),
            ("tab_customlight", png!("icon/tab_customlight.png"), 36),
            ("tab_music", png!("icon/tab_music.png"), 36),
            ("tab_config", png!("icon/tab_config.png"), 36),
        ];
        a.tabs = tabs.iter().zip(RAIL_ICON_POS).map(|(&(n, b, w), p)| a.bake_sprite(ctx, n, b, w, p)).collect();
        a.min_small = a.bake_sprite(ctx, "sysbtn_min", png!("sysbtn_min.png"), 20, MIN_SMALL_POS);
        a.close_small = a.bake_sprite(ctx, "sysbtn_close", png!("sysbtn_close.png"), 20, CLOSE_SMALL_POS);
        a.min_big = a.bake_sprite(ctx, "main_sysbtn_min", png!("main_sysbtn_min.png"), 30, MIN_BIG_POS);
        a.close_big = a.bake_sprite(ctx, "main_sysbtn_close", png!("main_sysbtn_close.png"), 30, CLOSE_BIG_POS);
        a
    }

    /// Bake a whole PNG (embedded bytes) onto the background at `pos`.
    pub fn bake(&self, ctx: &egui::Context, name: &str, bytes: &[u8], pos: Pos2) -> TextureHandle {
        let img = decode(bytes);
        let px = blend(&self.bkg, &img, (pos.x as i32, pos.y as i32), (0, 0, img.width(), img.height()));
        upload(ctx, name, img.width() as usize, img.height() as usize, &px)
    }

    /// Bake every `frame_w`-wide frame of a strip at `pos`.
    pub fn bake_sprite(&self, ctx: &egui::Context, name: &str, bytes: &[u8], frame_w: u32, pos: Pos2) -> Baked {
        let img = decode(bytes);
        let n = (img.width() / frame_w).max(1);
        let frames = (0..n)
            .map(|i| {
                let px = blend(&self.bkg, &img, (pos.x as i32, pos.y as i32), (i * frame_w, 0, frame_w, img.height()));
                upload(ctx, &format!("{name}#{i}"), frame_w as usize, img.height() as usize, &px)
            })
            .collect();
        Baked { frames, rect: Rect::from_min_size(pos, vec2(frame_w as f32, img.height() as f32)) }
    }

    /// Opaque texture of `rect` with a white overlay of `alpha` (0..255) over the
    /// background, blended like the original. Cache the handle if used every frame.
    pub fn bake_overlay(&self, ctx: &egui::Context, name: &str, rect: Rect, alpha: u8) -> TextureHandle {
        let (w, h) = (rect.width() as u32, rect.height() as u32);
        let white = RgbaImage::from_pixel(w, h, image::Rgba([255, 255, 255, alpha]));
        let px = blend(&self.bkg, &white, (rect.min.x as i32, rect.min.y as i32), (0, 0, w, h));
        upload(ctx, name, w as usize, h as usize, &px)
    }
}

fn placeholder(ctx: &egui::Context) -> TextureHandle {
    upload(ctx, "placeholder", 1, 1, &[0, 0, 0, 255])
}

fn empty_baked(ctx: &egui::Context) -> Baked {
    Baked { frames: vec![placeholder(ctx)], rect: Rect::ZERO }
}

/// Paint an already baked texture at 1:1 with its top-left corner at `pos`.
pub fn paint_tex(painter: &Painter, tex: &TextureHandle, pos: Pos2) {
    let r = Rect::from_min_size(pos, tex.size_vec2());
    painter.image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
}
