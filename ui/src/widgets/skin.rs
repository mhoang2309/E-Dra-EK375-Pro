//! Small helpers shared by the p2 widgets/screens: gamma-space baking of skin PNGs onto the
//! right backdrop (flat colour, window background, or background + white panel overlay) and a
//! texture cache living in egui's temp memory.
use crate::assets::Assets;
use eframe::egui::{self, pos2, Color32, ColorImage, Context, Painter, Pos2, Rect, TextureHandle, TextureOptions};
use image::RgbaImage;

/// `include_bytes!` of a theme1 skin file (path relative to this directory's depth).
macro_rules! skin {
    ($p:literal) => {
        include_bytes!(concat!("../../../E-Dra EK375Pro Driver/skins/theme1/", $p))
    };
}
pub(crate) use skin;

/// What the translucent pixels of a sprite are composited onto.
#[derive(Clone, Copy)]
pub enum Backdrop {
    /// Plain colour.
    Flat([u8; 3]),
    /// The 1200x720 window background.
    Bkg,
    /// The window background with a white overlay of the given alpha (grey panels).
    Panel(u8),
}

impl Backdrop {
    pub fn flat(c: Color32) -> Self {
        Backdrop::Flat([c.r(), c.g(), c.b()])
    }
}

fn white_over(d: [u8; 3], a: u8) -> [u8; 3] {
    let a = a as u32;
    [0, 1, 2].map(|i| ((255 * a + d[i] as u32 * (255 - a) + 127) / 255) as u8)
}

pub(crate) fn backdrop_px(assets: &Assets, bd: Backdrop, x: i32, y: i32) -> [u8; 3] {
    backdrop_px_img(&assets.bkg, bd, x, y)
}

pub(crate) fn backdrop_px_img(b: &RgbaImage, bd: Backdrop, x: i32, y: i32) -> [u8; 3] {
    match bd {
        Backdrop::Flat(c) => c,
        Backdrop::Bkg | Backdrop::Panel(_) => {
            let d = if x >= 0 && y >= 0 && (x as u32) < b.width() && (y as u32) < b.height() {
                let p = b.get_pixel(x as u32, y as u32).0;
                [p[0], p[1], p[2]]
            } else {
                [0, 0, 0]
            };
            if let Backdrop::Panel(a) = bd {
                white_over(d, a)
            } else {
                d
            }
        }
    }
}

pub fn decode(bytes: &[u8]) -> RgbaImage {
    image::load_from_memory(bytes).expect("embedded png").to_rgba8()
}

/// Gamma-space source-over of the `crop` (x, y, w, h) of `img` at window position `pos`.
pub fn blend_crop(assets: &Assets, img: &RgbaImage, crop: (u32, u32, u32, u32), pos: (i32, i32), bd: Backdrop) -> ColorImage {
    let (cx, cy, cw, ch) = crop;
    let mut px = Vec::with_capacity((cw * ch) as usize);
    for y in 0..ch {
        for x in 0..cw {
            let s = img.get_pixel(cx + x, cy + y).0;
            let d = backdrop_px(assets, bd, pos.0 + x as i32, pos.1 + y as i32);
            let a = s[3] as u32;
            let m = |i: usize| ((s[i] as u32 * a + d[i] as u32 * (255 - a) + 127) / 255) as u8;
            px.push(Color32::from_rgb(m(0), m(1), m(2)));
        }
    }
    ColorImage { size: [cw as usize, ch as usize], pixels: px }
}

pub fn upload(ctx: &Context, name: &str, img: ColorImage) -> TextureHandle {
    ctx.load_texture(name, img, TextureOptions::NEAREST)
}

/// Texture cache in egui temp memory.
pub fn cached(ctx: &Context, key: &str, make: impl FnOnce() -> TextureHandle) -> TextureHandle {
    let id = egui::Id::new(("p2skin", key));
    if let Some(t) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return t;
    }
    let t = make();
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}

/// Baked sprite frame (`frame_w` wide frames of a horizontal strip) with its top-left at `pos`.
pub fn sprite(ctx: &Context, assets: &Assets, name: &str, bytes: &[u8], frame_w: u32, frame: usize, pos: (i32, i32), bd: Backdrop) -> TextureHandle {
    let bdk = match bd {
        Backdrop::Flat(c) => format!("f{:02x}{:02x}{:02x}", c[0], c[1], c[2]),
        Backdrop::Bkg => "b".to_owned(),
        Backdrop::Panel(a) => format!("p{a}"),
    };
    let key = format!("{name}#{frame}@{},{}:{bdk}", pos.0, pos.1);
    cached(ctx, &key.clone(), || {
        let img = decode(bytes);
        let fw = frame_w.min(img.width());
        let f = (frame as u32).min((img.width() / fw).saturating_sub(1));
        upload(ctx, &key, blend_crop(assets, &img, (f * fw, 0, fw, img.height()), pos, bd))
    })
}

/// Like [`sprite`] for a single-frame image that the original draws scaled to `size` x `size`.
pub fn sprite_scaled(ctx: &Context, assets: &Assets, name: &str, bytes: &[u8], size: u32, pos: (i32, i32), bd: Backdrop) -> TextureHandle {
    let bdk = match bd {
        Backdrop::Flat(c) => format!("f{:02x}{:02x}{:02x}", c[0], c[1], c[2]),
        Backdrop::Bkg => "b".to_owned(),
        Backdrop::Panel(a) => format!("p{a}"),
    };
    let key = format!("{name}~{size}@{},{}:{bdk}", pos.0, pos.1);
    cached(ctx, &key.clone(), || {
        let img = decode(bytes);
        let img = image::imageops::resize(&img, size, size, image::imageops::FilterType::Triangle);
        upload(ctx, &key, blend_crop(assets, &img, (0, 0, size, size), pos, bd))
    })
}

/// Paint an opaque baked texture 1:1 at `pos`.
pub fn paint(painter: &Painter, tex: &TextureHandle, pos: Pos2) {
    let r = Rect::from_min_size(pos, tex.size_vec2());
    painter.image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
}

/// Restore the plain window background in `rect` (undo the chrome's left-panel overlay).
pub fn restore_bkg(painter: &Painter, assets: &Assets, rect: Rect) {
    let (w, h) = (assets.bkg.width() as f32, assets.bkg.height() as f32);
    let uv = Rect::from_min_max(pos2(rect.min.x / w, rect.min.y / h), pos2(rect.max.x / w, rect.max.y / h));
    painter.image(assets.background.id(), rect, uv, Color32::WHITE);
}

/// Profile toolbar (add / delete / rename / import / export, 20x20 icons, 35px pitch) whose first
/// icon has its top-left at `origin`. Returns the index of the clicked icon.
/// `tips`: string ids of the five tooltips (add, delete, rename, import, export).
pub fn profile_toolbar(ui: &mut egui::Ui, s: &crate::screens::Shared, origin: Pos2, bd: Backdrop, tips: [u32; 5]) -> Option<usize> {
    let icons: [&[u8]; 5] = [skin!("imgbtn_add.png"), skin!("imgbtn_del.png"), skin!("imgbtn_edit.png"), skin!("imgbtn_import.png"), skin!("imgbtn_export.png")];
    let names = ["imgbtn_add", "imgbtn_del", "imgbtn_edit", "imgbtn_import", "imgbtn_export"];
    let mut clicked = None;
    for i in 0..5 {
        let pos = pos2(origin.x + 35.0 * i as f32, origin.y);
        let resp = ui.interact(Rect::from_min_size(pos, egui::vec2(20.0, 20.0)).expand(5.0), ui.id().with(("toolbar", i)), egui::Sense::click());
        let frame = if s.hovered(&resp) { 1 } else { 0 };
        let tex = sprite(ui.ctx(), &s.assets, names[i], icons[i], 20, frame, (pos.x as i32, pos.y as i32), bd);
        paint(ui.painter(), &tex, pos);
        crate::widgets::tip::show(ui, s, &resp, &crate::strings::kb(tips[i]));
        if resp.clicked() {
            clicked = Some(i);
        }
    }
    clicked
}

/// Filled rect with a 1px border whose four corner pixels are `corner` (like the original's
/// slightly rounded boxes). All colours opaque.
pub fn boxed(painter: &Painter, rect: Rect, fill: Color32, border: Color32, corner: Color32) {
    painter.rect_filled(rect, 0.0, border);
    painter.rect_filled(rect.shrink(1.0), 0.0, fill);
    for p in [rect.left_top(), rect.right_top() - egui::vec2(1.0, 0.0), rect.left_bottom() - egui::vec2(0.0, 1.0), rect.right_bottom() - egui::vec2(1.0, 1.0)] {
        painter.rect_filled(Rect::from_min_size(p, egui::vec2(1.0, 1.0)), 0.0, corner);
    }
}
