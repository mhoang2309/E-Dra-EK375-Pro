//! Music rhythm lighting (screen 08), following `docs/SPEC.md`.
//!
//! Original pipeline (all addresses in `docs/SPEC.md` 5.14):
//! * audio object embedded in the dialog at `this+0x91C` (`0x463060` init, `0x463940` starts the
//!   thread `0x464450`); capture = WASAPI loopback of the default render device
//!   ("Default Loopback Device", `0x576E00`; `IAudioCaptureClient::GetBuffer` is vtable `+0xC`).
//! * `0x463320` analysis: spectrum decay, 4-float groups of the capture packet averaged and scaled
//!   by the amplitude gain, 256-float window (`0x462260`), FFT (`0x462320`), per-bin weight
//!   (`0x596D28`), magnitude -> `min(1, log10(1.1 m)*0.5 + 0.9 m)`, 4 columns per bin, smoothing.
//! * `0x4640C0` builds two 256x64 colour images (background and foreground, `0x4000` dwords each,
//!   index `(row << 8) + column`); `0x464450` composes the frame: pixel is foreground when the
//!   column's level exceeds `(64 - row) / 64`, else background; thread period `Sleep(15)`.
//! * `0x435870` picks 6x23 key samples out of the frame (rows `7,17,..57`, columns `0,11,..242`)
//!   and sends them with `0x20` ([`crate::perkey`]).
//!
//! Not recovered bit-exactly: the absolute scale of the FFT (`0x462320`, [`FFT_NORM`] is a
//! calibration) and the packed output order (assumed `re, im` per bin).

use crate::keymap::PHYSICAL_KEYS;
use crate::perkey::{KeyColors, KEY_COUNT};

pub const IMG_W: usize = 256;
pub const IMG_H: usize = 64;
pub type Rgb = [u8; 3];
/// 256x64 colour image, index `row * 256 + column`.
pub type Image = Vec<Rgb>;

/// Number of FFT bins used (`0x46355x`: `edi` 0..0x80 step 2 -> 64 bins, 4 columns each).
pub const BINS: usize = 64;
/// FFT input length (first `0x100` floats of the 512-float ring, windowed by `0x462260`).
pub const FFT_LEN: usize = 256;
/// Calibration of the FFT scale (see module doc).
pub const FFT_NORM: f32 = 1.0 / 256.0;
/// Analysis/animation thread period, `Sleep(0xF)` at `0x464978`.
pub const FRAME_MS: u64 = 15;

/// Default object fields set by `0x463060`.
pub const DEFAULT_GAIN: i32 = 0x10E;
pub const DEFAULT_SPEED: f32 = 500.0;
pub const DECAY: f32 = 0x50 as f32 / 100.0;
pub const SMOOTH_RADIUS: usize = 8;

/// Key grid `0x56BC80` (6 rows x 23 columns of HID usage codes, `0xFF` = no key).
pub const GRID: [[u8; 23]; 6] = [
    [255, 41, 255, 58, 59, 60, 61, 255, 62, 63, 64, 65, 66, 67, 68, 69, 70, 71, 72, 209, 210, 211, 212],
    [255, 53, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 45, 46, 255, 42, 73, 74, 75, 83, 84, 85, 86],
    [255, 43, 20, 26, 8, 21, 23, 28, 24, 12, 18, 19, 47, 48, 255, 40, 76, 77, 78, 95, 96, 97, 87],
    [255, 57, 4, 22, 7, 9, 10, 11, 13, 14, 15, 51, 52, 50, 49, 255, 255, 255, 255, 92, 93, 94, 255],
    [255, 225, 100, 29, 27, 6, 25, 5, 17, 16, 54, 55, 56, 229, 255, 255, 255, 82, 255, 89, 90, 91, 88],
    [255, 224, 227, 226, 255, 255, 44, 255, 255, 255, 255, 230, 175, 101, 255, 228, 80, 81, 79, 98, 255, 99, 255],
];

/// Image row sampled by key row `r` (`0x4357C0`: `int(2 + 10 r + 5.0)`).
pub fn sample_row(r: usize) -> usize {
    2 + 10 * r + 5
}
/// Image column sampled by key column `c` (`0x4357C0`: `c * 11`).
pub fn sample_col(c: usize) -> usize {
    c * 11
}

// ---------------------------------------------------------------------------------------------
// Mode images (0x4640C0 jump table at 0x4643FC, 21 cases)
// ---------------------------------------------------------------------------------------------

/// COLORREF (`0x00BBGGRR`) of the solid modes 0..=8 (`0x464131..0x464209`).
const SOLID: [u32; 9] = [0x0, 0xFFFFFF, 0xFF, 0x40FF, 0xFFFF, 0xFF00, 0xFFFF00, 0xFF0000, 0xFF0040];

/// Palettes of modes 9..=14 (COLORREF), gradient helper `0x463A90`.
fn palette(mode: u32) -> &'static [u32] {
    match mode {
        9 => &[0xFF00, 0xFFFF, 0xFF],
        10 => &[0xFF00, 0xFFFFFF, 0xFF],
        11 => &[0xFF0000, 0xFFFF00, 0xFFFFFF],
        12 => &[0xFF, 0xFFFFFF, 0xFF0000],
        13 => &[0xFF, 0xFFFF, 0xFF00, 0xFFFF00, 0xFF0000, 0xFF00FF],
        _ => &[0xFF00FF, 0xFF0000, 0xFFFF00, 0xFF00, 0xFFFF, 0xFF],
    }
}

fn cref(c: u32) -> Rgb {
    [(c & 0xFF) as u8, ((c >> 8) & 0xFF) as u8, ((c >> 16) & 0xFF) as u8]
}

/// `int(percent * 2.55)` (`[0x576F28]` = 2.55).
pub fn bright(percent: i32) -> i32 {
    (percent as f32 * 2.55) as i32
}

/// `(c * b + ((c*b >> 31) & 0xFF)) >> 8` used on every channel.
fn scale(c: u8, b: i32) -> u8 {
    let v = c as i32 * b;
    ((v + ((v >> 31) & 0xFF)) >> 8) as u8
}

fn scaled(c: Rgb, b: i32) -> Rgb {
    [scale(c[0], b), scale(c[1], b), scale(c[2], b)]
}

/// HSV -> RGB as `0x462880` (saturation 255).
pub fn hsv(hue: i32, v: u8) -> Rgb {
    let h = hue.rem_euclid(360) as f32 / 60.0;
    let v = v as f32;
    let f = h - h.floor();
    let (p, q, t) = (0.0, v * (1.0 - f), v * f);
    let (r, g, b) = match h as i32 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    [r as u8, g as u8, b as u8]
}

/// `0x463CA0` / `0x463FA0` colour: three sines 120 degrees apart (`[0x576F10]` = 2.0933), as `[B, G, R]`
/// in the original order -> returned as RGB.
fn sine_colour(x: f32, phase: f32, b: i32) -> Rgb {
    // idiv keeps the sign of the dividend; % does the same.
    let rem = ((x - phase) as i32) % 360;
    let th = rem as f32 / 360.0 * 2.0 * 3.14;
    let ch = |a: f32| {
        let v = ((a.sin() as f64 as f32) + 1.0) * 127.0;
        scale(v as i32 as u8, b)
    };
    let blue = ch(th + 2.0933);
    let green = ch(th - 2.0933);
    let red = ch(th);
    [red, green, blue]
}

fn gradient(pal: &[u32], b: i32) -> Image {
    let n = pal.len();
    let mut img = vec![[0u8; 3]; IMG_W * IMG_H];
    for col in 0..IMG_W {
        for row in 0..IMG_H {
            let idx = if row == 0 {
                // horizontal branch (row 0 only, mirrored around column 128)
                if col < 128 {
                    let e = (n as f32 - n as f32 * 0.0078125 * col as f32) as i32;
                    if (e as usize) < n { e as usize } else { n - 1 }
                } else {
                    (n as f32 * 0.0078125 * (col - 128) as f32) as usize
                }
            } else {
                ((n as f32 - n as f32 / 63.0 * row as f32) as i32).max(0) as usize
            };
            img[row * IMG_W + col] = scaled(cref(pal[idx.min(n - 1)]), b);
        }
    }
    img
}

// ---------------------------------------------------------------------------------------------
// Modes added by this rebuild (not in the original exe): 21..=25
// ---------------------------------------------------------------------------------------------

/// Number of modes of the original exe (`0..=20`).
pub const ORIGINAL_MODES: u32 = 21;
/// One colour chosen by the user ([`Settings::back_color`] as background, [`Settings::fore_colors`]`[2]`
/// as visualisation).
pub const MODE_CUSTOM_COLOR: u32 = 21;
/// Vertical gradient through the user's three colours, low (bottom) to high (top).
pub const MODE_CUSTOM_GRADIENT: u32 = 22;
/// Visualisation only: a whole bar takes one colour picked by its level (green, yellow, red).
pub const MODE_LOUDNESS: u32 = 23;
/// Visualisation only: spectrum-cycle bars with a white cap on each bar's peak that stays for
/// a moment and then falls.
pub const MODE_PEAK_HOLD: u32 = 24;
/// Visualisation only: the whole keyboard pulses with the bass level in a slowly changing hue.
pub const MODE_BASS_PULSE: u32 = 25;
/// Every mode, original and added.
pub const MODE_COUNT: u32 = 26;

/// Peak caps: frames a peak stays before it falls, and its fall per frame.
pub const PEAK_HOLD_FRAMES: u32 = 30;
pub const PEAK_FALL: f32 = 0.015;
/// Columns averaged for the bass level (the lowest 12 bins, about 0..2.2 kHz).
const BASS_COLUMNS: usize = 48;

fn lerp(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])]
}

/// Colour at height `t` (0 = bottom, 1 = top) of a smooth gradient through `stops`.
fn gradient_at(stops: &[Rgb; 3], t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0) * 2.0;
    if t <= 1.0 { lerp(stops[0], stops[1], t) } else { lerp(stops[1], stops[2], t - 1.0) }
}

/// Green -> yellow -> red: the colour of a bar at `level` in [`MODE_LOUDNESS`].
pub const LOUDNESS_STOPS: [Rgb; 3] = [[0, 255, 0], [255, 255, 0], [255, 0, 0]];

/// How a user colour is painted across the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Paint {
    /// The one colour `rgb`.
    #[default]
    Solid,
    /// Every key column its own random vivid colour, fading to new ones (pace = speed).
    Random,
    /// A rainbow across the columns, scrolling with the animation phase.
    Rainbow,
}

/// One user colour: a fixed colour, random colours or a rainbow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ColorSpec {
    pub paint: Paint,
    /// The colour of [`Paint::Solid`] (kept while another paint is chosen).
    pub rgb: Rgb,
}

impl ColorSpec {
    pub const fn solid(rgb: Rgb) -> Self {
        Self { paint: Paint::Solid, rgb }
    }
}

/// Number of key columns of [`GRID`].
pub const KEY_COLUMNS: usize = 23;
/// Image column -> key column (the key sampled at column `11 c` owns columns `11 c ..`).
fn key_column(col: usize) -> usize {
    (col / 11).min(KEY_COLUMNS - 1)
}

/// The random colours of [`Paint::Random`]: one per key column, fading from the current set to
/// the next one; a new set is drawn when the fade ends. Deterministic (fixed seed).
#[derive(Debug, Clone)]
pub struct RandomColors {
    cur: [Rgb; KEY_COLUMNS],
    next: [Rgb; KEY_COLUMNS],
    /// Fade position 0..1.
    t: f32,
    seed: u32,
}

impl Default for RandomColors {
    fn default() -> Self {
        let mut r = Self { cur: [[0; 3]; KEY_COLUMNS], next: [[0; 3]; KEY_COLUMNS], t: 0.0, seed: 0x2545_F491 };
        r.cur = r.draw();
        r.next = r.draw();
        r
    }
}

impl RandomColors {
    /// Frames of one fade at the default speed (about 1.8 s).
    pub const FADE_FRAMES: f32 = 120.0;

    fn rand(&mut self) -> u32 {
        // xorshift32
        let mut x = self.seed;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.seed = x;
        x
    }

    fn draw(&mut self) -> [Rgb; KEY_COLUMNS] {
        let mut out = [[0; 3]; KEY_COLUMNS];
        for c in out.iter_mut() {
            *c = hsv((self.rand() % 360) as i32, 255);
        }
        out
    }

    /// One frame at animation `speed` (the default speed fades in [`Self::FADE_FRAMES`]).
    pub fn advance(&mut self, speed: f32) {
        self.t += speed / DEFAULT_SPEED / Self::FADE_FRAMES;
        while self.t >= 1.0 {
            self.t -= 1.0;
            self.cur = self.next;
            self.next = self.draw();
        }
    }

    pub fn at(&self, key_col: usize) -> Rgb {
        lerp(self.cur[key_col], self.next[key_col], self.t)
    }
}

/// Colour of `spec` at image column `col`.
pub fn resolve(spec: &ColorSpec, col: usize, phase: f32, rnd: &RandomColors) -> Rgb {
    match spec.paint {
        Paint::Solid => spec.rgb,
        Paint::Random => rnd.at(key_column(col)),
        Paint::Rainbow => hsv((col as f32 * 360.0 / IMG_W as f32 + phase) as i32, 255),
    }
}

/// Image whose column `col` is a vertical gradient through `stops(col)` (bottom to top).
fn gradient_image(b: i32, stops: impl Fn(usize) -> [Rgb; 3]) -> Image {
    let mut img = vec![[0u8; 3]; IMG_W * IMG_H];
    for col in 0..IMG_W {
        let s = stops(col);
        for row in 0..IMG_H {
            img[row * IMG_W + col] = scaled(gradient_at(&s, (IMG_H - 1 - row) as f32 / (IMG_H - 1) as f32), b);
        }
    }
    img
}

/// Image of any mode, original or added. `colors` are the user's colours: `[low, mid, high]`
/// for [`MODE_CUSTOM_GRADIENT`]; [`MODE_CUSTOM_COLOR`] uses `colors[2]`. The level-driven
/// modes (23..=25) have no fixed image and are built by [`Engine::tick`]; here they give the
/// spectrum-cycle image so they still look sensible as a background.
pub fn image(mode: u32, percent: i32, phase: f32, colors: &[ColorSpec; 3], rnd: &RandomColors) -> Option<Image> {
    let b = bright(percent);
    let at = |i: usize, col: usize| resolve(&colors[i], col, phase, rnd);
    match mode {
        0..=20 => mode_image(mode, percent, phase),
        MODE_CUSTOM_COLOR => {
            let mut img = vec![[0u8; 3]; IMG_W * IMG_H];
            for col in 0..IMG_W {
                let c = scaled(at(2, col), b);
                for row in 0..IMG_H {
                    img[row * IMG_W + col] = c;
                }
            }
            Some(img)
        }
        MODE_CUSTOM_GRADIENT => Some(gradient_image(b, |col| [at(0, col), at(1, col), at(2, col)])),
        MODE_LOUDNESS | MODE_PEAK_HOLD | MODE_BASS_PULSE => mode_image(18, percent, phase),
        _ => None,
    }
}

/// Build the 256x64 image of `mode` (0..=20) at `percent` brightness and animation `phase`
/// (degrees). `None` for an unknown mode.
pub fn mode_image(mode: u32, percent: i32, phase: f32) -> Option<Image> {
    let b = bright(percent);
    let mut img = vec![[0u8; 3]; IMG_W * IMG_H];
    match mode {
        0..=8 => img.fill(scaled(cref(SOLID[mode as usize]), b)),
        9..=14 => return Some(gradient(palette(mode), b)),
        15 => {
            // rainbow across the columns, scrolling with the phase (0x463CA0)
            for col in 0..IMG_W {
                let c = sine_colour(col as f32 * 1.4117647, phase, b);
                for row in 0..IMG_H {
                    img[row * IMG_W + col] = c;
                }
            }
        }
        16 => {
            // HSV, columns counted down from 256 (0x463E10)
            for col in 0..IMG_W {
                let c = hsv(((256 - col) as f32 + phase) as i32, b as u8);
                for row in 0..IMG_H {
                    img[row * IMG_W + col] = c;
                }
            }
        }
        17 | 18 => {
            // hue wheel: angle of (y, x) around a centre (0x463EB0, radius argument 0x20 / 0x40)
            let arg = if mode == 17 { 0x20 } else { 0x40 };
            for col in 0..IMG_W {
                let x = col as f64 - 128.0;
                for row in 0..IMG_H {
                    let y = -(arg as f64) + row as f64;
                    let deg = (y.atan2(x) * 57.295827908797776 + 180.0) as i32;
                    let hue = (deg % 360) as f32 + phase;
                    img[row * IMG_W + col] = hsv(hue as i32, b as u8);
                }
            }
        }
        19 => img.fill(hsv(phase as i32, b as u8)),
        20 => img.fill(sine_colour(0.0 * 1.4117647 + 0.0, phase, b)),
        _ => return None,
    }
    Some(img)
}

// ---------------------------------------------------------------------------------------------
// Analysis (0x463320)
// ---------------------------------------------------------------------------------------------

pub struct Analyzer {
    /// 512-float sample ring (each sample stored twice, `0x597278`).
    ring: Vec<f32>,
    window: Vec<f32>,
    weight: Vec<f32>,
    /// Level per column, 0..1 (`obj+4`, 256 floats).
    pub spec: [f32; IMG_W],
}

impl Default for Analyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl Analyzer {
    pub fn new() -> Self {
        let window = (0..FFT_LEN)
            .map(|i| 0.5 * (1.0 - (2.0 * std::f64::consts::PI * i as f64 / FFT_LEN as f64).cos() as f32))
            .collect();
        // 0x4632E0: 0.04 + i/256 * 0.5
        let weight = (0..IMG_W).map(|i| i as f32 * 0.00390625 * 0.5 + 0.04).collect();
        Self { ring: vec![0.0; 512], window, weight, spec: [0.0; IMG_W] }
    }

    /// One animation tick: decay, consume the captured samples (interleaved stereo, `gain` =
    /// amplitude slider * 10), FFT and update `spec`.
    pub fn tick(&mut self, stereo: &[f32], gain: i32) {
        for s in self.spec.iter_mut() {
            *s *= DECAY;
        }
        for g in stereo.chunks_exact(4) {
            let v = (g[0] + g[1] + g[2] + g[3]) * 0.25 * 2.0 * gain as f32;
            self.ring.copy_within(2..512, 0);
            self.ring[510] = v;
            self.ring[511] = v;
        }
        let mut re: Vec<f64> = (0..FFT_LEN).map(|i| (self.ring[i] * self.window[i]) as f64).collect();
        let mut im = vec![0.0f64; FFT_LEN];
        fft(&mut re, &mut im);
        for k in 0..BINS {
            let a = re[k] as f32 * FFT_NORM * self.weight[2 * k];
            let b = im[k] as f32 * FFT_NORM * self.weight[2 * k + 1];
            let m = (a * a + b * b).sqrt();
            let v = ((m * 1.1) as f64).log10() as f32 * 0.5 + m * 0.9;
            let v = v.min(1.0);
            for j in 0..4 {
                let s = &mut self.spec[4 * k + j];
                if v > *s {
                    *s = v;
                }
                if *s < 0.0 {
                    *s = 0.0;
                }
            }
            let top = self.spec[4 * k];
            for j in 1..4 {
                self.spec[4 * k + j] = top;
            }
        }
        self.smooth();
    }

    /// Default smoothing (`[obj+0x408] == 1`, radius `[obj+0x40C]` = 8), in place and in order.
    fn smooth(&mut self) {
        let w = SMOOTH_RADIUS;
        let s = &mut self.spec;
        for i in 0..w {
            let n = w + i + 1;
            let a: f32 = s[..n].iter().sum::<f32>() / n as f32;
            let b: f32 = (0..n).map(|j| s[IMG_W - 1 - j]).sum::<f32>() / n as f32;
            s[i] = a;
            s[IMG_W - 1 - i] = b;
        }
        for i in w..IMG_W - w {
            let mut sum = s[i];
            for k in 1..=w {
                sum += s[i - k] + s[i + k];
            }
            s[i] = sum / (2 * w + 1) as f32;
        }
    }
}

/// Radix-2 complex FFT in place.
fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * std::f64::consts::PI / len as f64;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (wr, wi) = ((ang * k as f64).cos(), (ang * k as f64).sin());
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * wr - im[b] * wi, re[b] * wi + im[b] * wr);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
            }
        }
        len <<= 1;
    }
}

// ---------------------------------------------------------------------------------------------
// Frame composition and key sampling
// ---------------------------------------------------------------------------------------------

/// Settings of the screen (`t_musiclayer_data`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// Visualisation (foreground) mode 0..=20.
    pub fore_mode: u32,
    /// Background mode 0..=20.
    pub back_mode: u32,
    /// Background brightness percent 0..=100.
    pub back_brightness: i32,
    /// Amplitude slider value; gain = value * 10 (`0xD20 = pos * 10`).
    pub amplitude: i32,
    /// Animation speed (phase step = speed / 100 degrees per 15 ms frame); the original is fixed
    /// at [`DEFAULT_SPEED`].
    pub speed: f32,
    /// User colours of the visualisation, `[low, mid, high]` ([`MODE_CUSTOM_GRADIENT`];
    /// [`MODE_CUSTOM_COLOR`] uses the last one).
    pub fore_colors: [ColorSpec; 3],
    /// User colour of the background ([`MODE_CUSTOM_COLOR`]; [`MODE_CUSTOM_GRADIENT`] as background
    /// fades from black to it).
    pub back_color: ColorSpec,
}

impl Default for Settings {
    /// The original screen's defaults: spectrum cycle over no background, amplitude 30, 100 %.
    fn default() -> Self {
        Self {
            fore_mode: 18,
            back_mode: 0,
            back_brightness: 100,
            amplitude: 30,
            speed: DEFAULT_SPEED,
            fore_colors: [ColorSpec::solid([0, 0, 255]), ColorSpec::solid([0, 255, 255]), ColorSpec::solid([255, 255, 255])],
            back_color: ColorSpec::solid([0, 64, 255]),
        }
    }
}

/// String id of the visualisation / background items -> mode (`mode = id - 670`, the colour
/// names 670..=678 are exactly cases 0..=8).
pub fn mode_for_string(id: u32) -> u32 {
    id - 670
}

/// `0x464450`: compose the 256x64 frame; a pixel shows the foreground when the column level
/// exceeds `(64 - row) / 64`, otherwise the background.
pub fn compose(spec: &[f32; IMG_W], fore: &Image, back: &Image) -> Image {
    let mut out = back.clone();
    for row in 0..IMG_H {
        let thr = (IMG_H - row) as f32 * 0.015625;
        for col in 0..IMG_W {
            if spec[col] > thr {
                out[row * IMG_W + col] = fore[row * IMG_W + col];
            }
        }
    }
    out
}

/// `0x435870`: sample the frame for every key of the grid. Keys not in the grid stay `None`;
/// black samples are `None` as well (the `0x20` table writes black for unlit keys).
pub fn key_colors(frame: &Image) -> KeyColors {
    let mut out: KeyColors = [None; KEY_COUNT];
    for (r, row) in GRID.iter().enumerate() {
        for (c, &hid) in row.iter().enumerate() {
            if hid == 0xFF {
                continue;
            }
            let px = frame[sample_row(r) * IMG_W + sample_col(c)];
            for (i, k) in PHYSICAL_KEYS.iter().enumerate() {
                if k.hid_code == hid {
                    out[i] = if px == [0, 0, 0] { None } else { Some(px) };
                }
            }
        }
    }
    out
}

/// Animation phase update of `0x464450` (`+= speed / 100`, wraps at 360).
pub fn advance_phase(phase: f32, speed: f32) -> f32 {
    let p = phase + speed / 100.0;
    if p >= 360.0 { 0.0 } else { p }
}

/// Image rows the keys are sampled from (key rows 0..6).
fn sample_rows() -> impl Iterator<Item = usize> {
    (0..GRID.len()).map(sample_row)
}

/// Height threshold of image `row` in [`compose`].
fn threshold(row: usize) -> f32 {
    (IMG_H - row) as f32 * 0.015625
}

/// Everything per tick: analysis -> frame -> key colours. Returns the frame and key colours.
pub struct Engine {
    pub analyzer: Analyzer,
    pub phase: f32,
    /// [`MODE_PEAK_HOLD`]: peak level per column and frames it has been held.
    peaks: [f32; IMG_W],
    held: [u32; IMG_W],
    /// Colours of the [`Paint::Random`] user colours.
    pub random: RandomColors,
}

impl Default for Engine {
    fn default() -> Self {
        Self { analyzer: Analyzer::new(), phase: 0.0, peaks: [0.0; IMG_W], held: [0; IMG_W], random: RandomColors::default() }
    }
}

impl Engine {
    pub fn tick(&mut self, stereo: &[f32], st: &Settings) -> (Image, KeyColors) {
        self.analyzer.tick(stereo, st.amplitude * 10);
        let frame = self.render(st);
        let keys = key_colors(&frame);
        (frame, keys)
    }

    /// Frame of the current spectrum (no analysis): advances the animation by one step.
    pub fn render(&mut self, st: &Settings) -> Image {
        self.phase = advance_phase(self.phase, st.speed);
        let blank = || vec![[0u8; 3]; IMG_W * IMG_H];
        self.random.advance(st.speed);
        let (phase, rnd) = (self.phase, &self.random);
        let back = if st.back_mode == MODE_CUSTOM_GRADIENT {
            // Background gradient: black at the bottom up to the user colour at the top.
            Some(gradient_image(bright(st.back_brightness), |col| {
                let c = resolve(&st.back_color, col, phase, rnd);
                [[0, 0, 0], lerp([0, 0, 0], c, 0.5), c]
            }))
        } else {
            image(st.back_mode, st.back_brightness, phase, &[st.back_color; 3], rnd)
        }
        .unwrap_or_else(blank);
        let spec = self.analyzer.spec;
        match st.fore_mode {
            MODE_LOUDNESS => {
                let mut fore = blank();
                for col in 0..IMG_W {
                    let c = gradient_at(&LOUDNESS_STOPS, spec[col]);
                    for row in 0..IMG_H {
                        fore[row * IMG_W + col] = c;
                    }
                }
                compose(&spec, &fore, &back)
            }
            MODE_PEAK_HOLD => {
                let fore = mode_image(18, 100, self.phase).unwrap_or_else(blank);
                let mut frame = compose(&spec, &fore, &back);
                for col in 0..IMG_W {
                    if spec[col] >= self.peaks[col] {
                        self.peaks[col] = spec[col];
                        self.held[col] = 0;
                    } else if self.held[col] < PEAK_HOLD_FRAMES {
                        self.held[col] += 1;
                    } else {
                        self.peaks[col] = (self.peaks[col] - PEAK_FALL).max(0.0);
                    }
                    // The cap: the highest key row the peak reaches, as a band around its sample row.
                    if let Some(r) = sample_rows().find(|&r| self.peaks[col] > threshold(r)) {
                        for row in r.saturating_sub(5)..(r + 5).min(IMG_H) {
                            frame[row * IMG_W + col] = [255, 255, 255];
                        }
                    }
                }
                frame
            }
            MODE_BASS_PULSE => {
                let level = (spec[..BASS_COLUMNS].iter().sum::<f32>() / BASS_COLUMNS as f32 * 1.6).min(1.0);
                let c = hsv((self.phase * 0.25) as i32, 255);
                back.iter().map(|&px| lerp(px, c, level)).collect()
            }
            _ => {
                let fore = image(st.fore_mode, 100, self.phase, &st.fore_colors, &self.random).unwrap_or_else(blank);
                compose(&spec, &fore, &back)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f32, secs: f32, amp: f32) -> Vec<f32> {
        let n = (48000.0 * secs) as usize;
        (0..n)
            .flat_map(|i| {
                let v = amp * (2.0 * std::f32::consts::PI * freq * i as f32 / 48000.0).sin();
                [v, v]
            })
            .collect()
    }

    #[test]
    fn solid_modes_scale_like_the_exe() {
        let w = mode_image(1, 100, 0.0).unwrap();
        assert_eq!(w[0], [254, 254, 254]); // 255 * 255 >> 8
        assert_eq!(mode_image(2, 100, 0.0).unwrap()[5000], [254, 0, 0]);
        assert_eq!(mode_image(3, 100, 0.0).unwrap()[5000], [254, 63, 0]); // 0x40FF = BGR orange
        assert_eq!(mode_image(7, 100, 0.0).unwrap()[5000], [0, 0, 254]);
        assert_eq!(mode_image(0, 100, 0.0).unwrap()[1], [0, 0, 0]);
        assert_eq!(mode_image(1, 50, 0.0).unwrap()[1], [126, 126, 126]); // int(127.5)=127: 255*127>>8
    }

    #[test]
    fn rainbow_palette_is_vertical() {
        let img = mode_image(13, 100, 0.0).unwrap();
        assert_eq!(img[63 * IMG_W + 10], [254, 0, 0]); // bottom: first colour (red)
        assert_eq!(img[IMG_W + 10], [254, 0, 254]); // second row: last colour (magenta)
        let rev = mode_image(14, 100, 0.0).unwrap();
        assert_eq!(rev[63 * IMG_W + 10], [254, 0, 254]);
        assert!(mode_image(21, 100, 0.0).is_none());
    }

    #[test]
    fn spectrum_peaks_at_the_tone() {
        let mut a = Analyzer::new();
        let s = sine(1000.0, 0.2, 0.2);
        for chunk in s.chunks(48000 * 2 * 15 / 1000) {
            a.tick(chunk, 300);
        }
        let (imax, vmax) = a.spec.iter().cloned().enumerate().fold((0, 0.0), |m, (i, v)| if v > m.1 { (i, v) } else { m });
        // 48 kHz-equivalent, 256-point FFT: 187.5 Hz per bin, 4 columns per bin -> ~column 21
        assert!((12..32).contains(&imax), "peak column {imax}");
        assert!(vmax > 0.3 && vmax <= 1.0, "level {vmax}");
        assert!(a.spec[200] < 0.05, "far column {}", a.spec[200]);
    }

    #[test]
    fn silence_decays_to_background() {
        let mut e = Engine::default();
        let st = Settings { fore_mode: 15, back_mode: 3, ..Settings::default() };
        let (_, keys) = e.tick(&[], &st);
        // every grid key shows the background (orange, 254/63/0)
        assert!(keys.iter().flatten().all(|c| *c == [254, 63, 0]));
        assert!(keys.iter().flatten().count() > 80);
    }

    #[test]
    fn loud_bar_lights_foreground_rows() {
        let mut spec = [0.0f32; IMG_W];
        spec[0] = 0.5; // rows with threshold < 0.5 -> row > 32 -> key rows 4, 5 (pixel rows 47, 57)
        let fore = vec![[1, 2, 3]; IMG_W * IMG_H];
        let back = vec![[9, 9, 9]; IMG_W * IMG_H];
        let f = compose(&spec, &fore, &back);
        assert_eq!(f[33 * IMG_W], [1, 2, 3]);
        assert_eq!(f[32 * IMG_W], [9, 9, 9]); // 0.5 > 0.5 is false
        assert_eq!(f[IMG_W + 1], [9, 9, 9]);
    }

    #[test]
    fn key_sampling_covers_the_grid() {
        let frame = vec![[5, 6, 7]; IMG_W * IMG_H];
        let keys = key_colors(&frame);
        assert_eq!(keys[0], Some([5, 6, 7])); // esc, HID 0x29
        assert_eq!(sample_row(5), 57);
        assert_eq!(sample_col(22), 242);
        assert!(keys.iter().flatten().count() >= 75);
    }

    #[test]
    fn phase_wraps_like_the_exe() {
        assert_eq!(advance_phase(0.0, 500.0), 5.0);
        assert_eq!(advance_phase(358.0, 500.0), 0.0);
    }

    /// Engine with a fixed spectrum (no audio).
    fn render_with(spec: f32, st: &Settings) -> (Engine, Image) {
        let mut e = Engine::default();
        e.analyzer.spec = [spec; IMG_W];
        let f = e.render(st);
        (e, f)
    }

    #[test]
    fn every_mode_has_an_image() {
        let c = [ColorSpec::solid([1, 2, 3]), ColorSpec::solid([4, 5, 6]), ColorSpec::solid([7, 8, 9])];
        let rnd = RandomColors::default();
        for m in 0..MODE_COUNT {
            assert!(image(m, 100, 0.0, &c, &rnd).is_some(), "mode {m}");
        }
        assert!(image(MODE_COUNT, 100, 0.0, &c, &rnd).is_none());
    }

    #[test]
    fn custom_colour_background_fills_every_key() {
        let st = Settings { back_mode: MODE_CUSTOM_COLOR, back_color: ColorSpec::solid([255, 128, 0]), ..Settings::default() };
        let (_, f) = render_with(0.0, &st);
        assert!(key_colors(&f).iter().flatten().all(|c| *c == [254, 127, 0]));
        // Half brightness halves it.
        let st = Settings { back_brightness: 50, ..st };
        let (_, f) = render_with(0.0, &st);
        assert_eq!(f[0], [126, 63, 0]);
    }

    #[test]
    fn custom_gradient_runs_low_to_high() {
        let st = Settings { fore_mode: MODE_CUSTOM_GRADIENT, fore_colors: [ColorSpec::solid([255, 0, 0]), ColorSpec::solid([0, 255, 0]), ColorSpec::solid([0, 0, 255])], ..Settings::default() };
        let (_, f) = render_with(1.0, &st);
        assert_eq!(f[63 * IMG_W], [254, 0, 0], "bottom = low colour");
        let top = f[IMG_W]; // row 0 never lights (threshold 1.0)
        assert!(top[2] > 230 && top[0] < 20 && top[1] < 20, "top = high colour, got {top:?}");
        let mid = f[32 * IMG_W];
        assert!(mid[1] > 200 && mid[0] < 30 && mid[2] < 30, "middle = mid colour, got {mid:?}");
    }

    #[test]
    fn loudness_colours_whole_bars_by_level() {
        let st = Settings { fore_mode: MODE_LOUDNESS, ..Settings::default() };
        let (_, quiet) = render_with(0.2, &st);
        let (_, loud) = render_with(1.0, &st);
        // A quiet bar is green from bottom to top of what it lights; a full one is red.
        assert_eq!(quiet[63 * IMG_W], [102, 255, 0]);
        assert_eq!(loud[63 * IMG_W], [255, 0, 0]);
        assert_eq!(loud[IMG_W], [255, 0, 0]);
    }

    #[test]
    fn peak_cap_stays_then_falls() {
        let st = Settings { fore_mode: MODE_PEAK_HOLD, ..Settings::default() };
        let (mut e, f) = render_with(0.95, &st);
        assert_eq!(f[sample_row(0) * IMG_W], [255, 255, 255], "cap on the top key row");
        // The music stops: the cap is still on top during the hold time...
        e.analyzer.spec = [0.0; IMG_W];
        let f = e.render(&st);
        assert_eq!(f[sample_row(0) * IMG_W], [255, 255, 255]);
        // ...then falls row by row and is gone after a while.
        for _ in 0..PEAK_HOLD_FRAMES + 20 {
            e.render(&st);
        }
        let f = e.render(&st);
        assert_ne!(f[sample_row(0) * IMG_W], [255, 255, 255]);
        for _ in 0..80 {
            e.render(&st);
        }
        let f = e.render(&st);
        assert!(sample_rows().all(|r| f[r * IMG_W] == [0, 0, 0]), "cap gone");
    }

    #[test]
    fn bass_pulse_lights_the_whole_keyboard_with_the_bass() {
        let st = Settings { fore_mode: MODE_BASS_PULSE, ..Settings::default() };
        let (_, silent) = render_with(0.0, &st);
        assert!(key_colors(&silent).iter().all(|c| c.is_none()));
        let (_, loud) = render_with(1.0, &st);
        let keys = key_colors(&loud);
        assert!(keys.iter().flatten().count() > 80);
        let first = keys.iter().flatten().next().copied().unwrap();
        assert!(keys.iter().flatten().all(|c| *c == first), "one colour everywhere");
    }

    /// Colours of key row 3 (one per key column) of a frame.
    fn row_colors(f: &Image) -> Vec<Rgb> {
        (0..KEY_COLUMNS).map(|c| f[sample_row(3) * IMG_W + sample_col(c)]).collect()
    }

    #[test]
    fn random_colour_gives_columns_their_own_changing_colours() {
        let st = Settings { back_mode: MODE_CUSTOM_COLOR, back_color: ColorSpec { paint: Paint::Random, rgb: [0; 3] }, ..Settings::default() };
        let mut e = Engine::default();
        let a = row_colors(&e.render(&st));
        let distinct: std::collections::HashSet<Rgb> = a.iter().copied().collect();
        assert!(distinct.len() > 10, "many different colours, got {}", distinct.len());
        assert!(a.iter().all(|c| *c != [0, 0, 0]));
        // They fade to new ones over time...
        for _ in 0..60 {
            e.render(&st);
        }
        assert_ne!(row_colors(&e.render(&st)), a);
        // ...and hold still at speed 0.
        let still = Settings { speed: 0.0, ..st };
        let b = row_colors(&e.render(&still));
        assert_eq!(row_colors(&e.render(&still)), b);
    }

    #[test]
    fn rainbow_colour_spans_the_hues_and_scrolls() {
        let st = Settings { back_mode: MODE_CUSTOM_COLOR, back_color: ColorSpec { paint: Paint::Rainbow, rgb: [0; 3] }, ..Settings::default() };
        let mut e = Engine::default();
        let a = row_colors(&e.render(&st));
        // Left end red-ish, about a third across green-ish, two thirds blue-ish.
        let dominant = |c: Rgb| (0..3).max_by_key(|&i| c[i]).unwrap();
        assert_eq!(dominant(a[0]), 0);
        assert_eq!(dominant(a[8]), 1);
        assert_eq!(dominant(a[15]), 2);
        assert_ne!(row_colors(&e.render(&st)), a, "scrolls with the phase");
    }

    #[test]
    fn gradient_stops_can_be_random_or_rainbow() {
        let st = Settings {
            fore_mode: MODE_CUSTOM_GRADIENT,
            fore_colors: [ColorSpec::solid([255, 0, 0]), ColorSpec::solid([255, 0, 0]), ColorSpec { paint: Paint::Rainbow, rgb: [0; 3] }],
            ..Settings::default()
        };
        let (_, f) = render_with(1.0, &st);
        // Bottom row: the solid red stop everywhere; top key row: the rainbow (differs by column).
        assert!(row_colors_at(&f, 5).iter().all(|c| c[0] > 200 && c[2] < 60));
        let top = row_colors_at(&f, 0);
        assert_ne!(top[0], top[15]);
    }

    fn row_colors_at(f: &Image, key_row: usize) -> Vec<Rgb> {
        (0..KEY_COLUMNS).map(|c| f[sample_row(key_row) * IMG_W + sample_col(c)]).collect()
    }

    #[test]
    fn speed_sets_the_phase_step() {
        let mut e = Engine::default();
        e.render(&Settings { speed: 1000.0, ..Settings::default() });
        assert_eq!(e.phase, 10.0);
        e.render(&Settings { speed: 0.0, ..Settings::default() });
        assert_eq!(e.phase, 10.0);
    }

    #[test]
    fn string_ids_map_to_cases() {
        assert_eq!(mode_for_string(670), 0);
        assert_eq!(mode_for_string(673), 3);
        assert_eq!(mode_for_string(685), 15);
        assert_eq!(mode_for_string(688), 18);
    }
}
