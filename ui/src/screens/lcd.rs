//! TFT / LCD screen (reference: docs/ref-screens/05_lcd.png).
//! Frame list, GIF canvas, filmstrip, text bar and colour panel. Only "Hiệu chỉnh thời gian"
//! talks to the device (time sync via `live::send`); every other control only changes local state.
use crate::widgets::skin::Backdrop;
use crate::gditext;
use super::Shared;
use crate::strings::kb;
use crate::theme::{self, ACCENT, LIST_ALPHA, PANEL_ALPHA};
use crate::widgets::lcd_gif;
use eframe::egui::{
    self, epaint::Vertex, pos2, vec2, Align2, Color32, ColorImage, Mesh, Painter, Rect, Rounding, Sense, Shape, Stroke, TextureHandle,
    TextureOptions, Ui,
};

static GIF: &[u8] = include_bytes!("../../../E-Dra EK375Pro Driver/led/0.gif");
const FRAME_COUNT: usize = 96;
const STRIP_FRAMES: usize = 3;

macro_rules! skin {
    ($p:literal) => {
        include_bytes!(concat!("../../../E-Dra EK375Pro Driver/skins/theme1/", $p))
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

#[derive(Clone)]
struct Tex {
    frames: Vec<TextureHandle>,
    delays: Vec<u32>,
    card_hover: TextureHandle,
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

fn load_tex(ctx: &egui::Context) -> Tex {
    let gif = lcd_gif::decode(GIF, usize::MAX);
    let (mut frames, mut delays) = (Vec::new(), Vec::new());
    if let Some(g) = gif.filter(|g| !g.frames.is_empty()) {
        for (i, f) in g.frames.iter().enumerate() {
            let ci = ColorImage::from_rgba_unmultiplied([g.w, g.h], &f.rgba);
            frames.push(ctx.load_texture(format!("lcd_frame{i}"), ci, TextureOptions::NEAREST));
            delays.push(f.delay_ms);
        }
    } else {
        // Fallback: generated dark purple frames.
        for i in 0..STRIP_FRAMES {
            let px: Vec<u8> = (0..160 * 96).flat_map(|p| [(0x50 + (p % 160 + i * 13) % 40) as u8, 0x10, 0x40, 255]).collect();
            frames.push(ctx.load_texture(format!("lcd_frame{i}"), ColorImage::from_rgba_unmultiplied([160, 96], &px), TextureOptions::NEAREST));
            delays.push(40);
        }
    }
    let icons: [(&str, &[u8]); 6] = [
        ("lcd_add", skin!("imgbtn_lcd_add.png")),
        ("lcd_copy", skin!("imgbtn_lcd_copy.png")),
        ("lcd_edit", skin!("imgbtn_lcd_edit.png")),
        ("lcd_revoke", skin!("imgbtn_lcd_revoke.png")),
        ("lcd_erase", skin!("imgbtn_lcd_erase.png")),
        ("lcd_del", skin!("imgbtn_lcd_del.png")),
    ];
    Tex {
        frames,
        delays,
        card_hover: load(ctx, "lcdlist_hover", skin!("lcdlist_item_hover.png")),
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

fn text(p: &Painter, pos: egui::Pos2, a: Align2, s: &str, font: egui::FontId, c: Color32, bd: Backdrop) {
    gditext::text(p, pos, a, s, font, c, bd);
}

pub fn show(ui: &mut Ui, s: &mut Shared) {
    let ctx = ui.ctx().clone();
    let id = ui.id().with("lcd_state");
    let tex: Tex = ctx.data_mut(|d| d.get_temp::<Tex>(id.with("tex"))).unwrap_or_else(|| {
        let t = load_tex(&ctx);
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
    });
    let p = ui.painter().clone();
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

    let card = Rect::from_min_size(pos2(85.0, 111.0), vec2(175.0, 131.0));
    img(&p, &tex.card_hover, card, None, white);
    img(&p, frame0, Rect::from_min_size(pos2(92.0, 119.0), vec2(160.0, 96.0)), None, white);
    text(&p, pos2(168.0, 230.0), Align2::CENTER_CENTER, &format!("Số khung: {frame_total}"), theme::regular(15.0), Color32::BLACK, Backdrop::Flat([244, 98, 0]));

    for (label, cx, hit) in [(kb(803), 106.0, Rect::from_min_max(pos2(71.0, 675.0), pos2(140.0, 719.0))), (kb(804), 175.0, Rect::from_min_max(pos2(142.0, 675.0), pos2(210.0, 719.0)))] {
        let r = ui.interact(hit, id.with(("lcdleft", cx as i32)), Sense::click());
        let hv = s.hovered(&r);
        text(&p, pos2(cx, 700.0), Align2::CENTER_CENTER, &label, theme::semibold(18.0), if hv { ACCENT } else { white }, Backdrop::Panel(BAR_ALPHA));
    }
    for x in [140.5, 210.5] {
        p.line_segment([pos2(x, 690.0), pos2(x, 711.0)], Stroke::new(1.0_f32, Color32::from_gray(0x5A)));
    }
    // "Xóa" (delete) is disabled here.
    text(&p, pos2(246.0, 700.0), Align2::CENTER_CENTER, &kb(805), theme::regular(18.0), Color32::from_gray(0x86), Backdrop::Panel(BAR_ALPHA));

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
    p.line_segment([pos2(640.5, 66.0), pos2(640.5, 85.0)], Stroke::new(1.0, white));
    text(&p, pos2(649.0, 75.0), Align2::LEFT_CENTER, &kb(809), if st.preview { theme::regular(16.5) } else { tb }, if st.preview { ACCENT } else { white }, Backdrop::Panel(PANEL_ALPHA));
    img(&p, &tex.help, Rect::from_min_size(pos2(884.0, 65.0), vec2(21.0, 21.0)), None, white);

    // ---- Canvas -------------------------------------------------------------------------
    let shown_idx = if st.preview { st.canvas.cur } else { st.selected }.min(nframes - 1);
    let shown = &tex.frames[shown_idx];
    let ir = Rect::from_center_size(CANVAS.center(), vec2(160.0, 96.0));
    let ir = Rect::from_min_size(pos2(ir.min.x.round(), 258.0), ir.size());
    img(&p, shown, ir, None, white);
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
        let gs = Stroke::new(1.0, Color32::from_white_alpha(40));
        let mut x = ir.min.x;
        while x <= ir.max.x {
            p.line_segment([pos2(x, ir.min.y), pos2(x, ir.max.y)], gs);
            x += 8.0;
        }
        let mut y = ir.min.y;
        while y <= ir.max.y {
            p.line_segment([pos2(ir.min.x, y), pos2(ir.max.x, y)], gs);
            y += 8.0;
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
        let n = if s.frozen { i.min(STRIP_FRAMES - 1) } else { (st.base + i).min(nframes - 1) };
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
        text(&sp, badge.center(), Align2::CENTER_CENTER, &tex.delays[n].to_string(), theme::semibold(14.0), Color32::BLACK, Backdrop::flat(ACCENT));
    }
    p.line_segment([pos2(305.0, 662.5), pos2(925.0, 662.5)], Stroke::new(1.0_f32, Color32::from_gray(36)));
    p.rect_filled(Rect::from_min_size(pos2(305.0, 660.0), vec2(100.0, 5.0)), 2.5, Color32::from_rgb(221, 198, 19));

    // ---- Text bar -----------------------------------------------------------------------
    text(&p, pos2(313.0, 697.0), Align2::LEFT_CENTER, &kb(810), theme::semibold(16.0), white, Backdrop::Panel(BAR_ALPHA));
    let input = Rect::from_min_max(pos2(390.0, 685.0), pos2(593.0, 710.0));
    p.rect_filled(input, Rounding::same(3.0), Color32::from_gray(48));
    let te = ui.put(
        Rect::from_min_max(input.min + vec2(4.0, 0.0), input.max - vec2(30.0, 0.0)),
        egui::TextEdit::singleline(&mut st.text)
            .hint_text(egui::RichText::new("Nhấn Enter để xác …").size(16.0).color(Color32::from_gray(0x80)))
            .frame(false)
            .font(theme::regular(16.0))
            .vertical_align(egui::Align::Center),
    );
    let _ = te;
    // tick icon (grey, thin)
    let c = pos2(575.5, 697.5);
    p.add(Shape::line(vec![c + vec2(-7.0, 0.0), c + vec2(-3.0, 4.0), c + vec2(6.0, -4.0)], Stroke::new(1.5_f32, Color32::from_gray(0x9A))));
    text(&p, pos2(602.0, 697.0), Align2::LEFT_CENTER, kb(860).trim_end_matches(':'), theme::semibold(16.0), white, Backdrop::Panel(BAR_ALPHA));
    let fs = Rect::from_min_max(pos2(661.0, 685.0), pos2(730.0, 710.0));
    p.rect_filled(fs, 0.0, Color32::from_gray(48));
    text(&p, fs.center(), Align2::CENTER_CENTER, &st.font_size.to_string(), theme::semibold(16.0), Color32::from_gray(0x80), Backdrop::Flat([48; 3]));
    for (i, cx) in [747.0, 777.0, 806.0, 836.0, 868.0, 898.0].iter().enumerate() {
        let t = &tex.edit_icons[i];
        let w = t.size()[0] as f32 / 4.0;
        let ir = Rect::from_center_size(pos2(*cx, 697.5), vec2(w, t.size()[1] as f32));
        img(&p, t, ir, Some((3, 4)), white);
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
    let btns: [(f32, f32, String, bool, bool); 4] = [
        (580.0, 30.0, kb(827), true, false),
        (615.0, 30.0, kb(819), false, false),
        (650.0, 30.0, kb(820), true, false),
        (686.0, 26.0, kb(821), true, true),
    ];
    for (i, (y, h, label, enabled, solid)) in btns.iter().enumerate() {
        let r = Rect::from_min_size(pos2(if *solid { 961.0 } else { 960.0 }, *y), vec2(if *solid { 213.0 } else { 215.0 }, *h));
        let resp = ui.interact(r, id.with(("btn", i)), Sense::click());
        // "Hiệu chỉnh thời gian" (kb 827): sync the keyboard clock (0x28) via the device service.
        if i == 0 && resp.clicked() && !s.frozen {
            crate::live::send(crate::live::DeviceCmd::SyncTime(None));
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
        let col = if *enabled { Color32::BLACK } else { Color32::from_gray(0x80) };
        let nudge = match label.as_str() { "Lưu GIF" => vec2(-1.0, 0.0), "Tải lên bàn phím" => vec2(0.0, 1.0), _ => vec2(0.0, 0.0) };
        text(&p, r.center() - vec2(0.0, 1.0) + nudge, Align2::CENTER_CENTER, label, theme::semibold(16.0), col, if *solid { Backdrop::Flat([0x47, 0x45, 0x3F]) } else { Backdrop::Panel(LIST_ALPHA) });
    }

    ctx.data_mut(|d| d.insert_temp(id, st));
    let _ = (&tex.field_dark, Rect::ZERO);
}


