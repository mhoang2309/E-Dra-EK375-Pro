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

/// Everything per tick: analysis -> frame -> key colours. Returns the frame and key colours.
pub struct Engine {
    pub analyzer: Analyzer,
    pub phase: f32,
}

impl Default for Engine {
    fn default() -> Self {
        Self { analyzer: Analyzer::new(), phase: 0.0 }
    }
}

impl Engine {
    pub fn tick(&mut self, stereo: &[f32], st: &Settings) -> (Image, KeyColors) {
        self.analyzer.tick(stereo, st.amplitude * 10);
        self.phase = advance_phase(self.phase, DEFAULT_SPEED);
        let fore = mode_image(st.fore_mode, 100, self.phase).unwrap_or_else(|| vec![[0; 3]; IMG_W * IMG_H]);
        let back = mode_image(st.back_mode, st.back_brightness, self.phase).unwrap_or_else(|| vec![[0; 3]; IMG_W * IMG_H]);
        let frame = compose(&self.analyzer.spec, &fore, &back);
        let keys = key_colors(&frame);
        (frame, keys)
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
        let st = Settings { fore_mode: 15, back_mode: 3, back_brightness: 100, amplitude: 30 };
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

    #[test]
    fn string_ids_map_to_cases() {
        assert_eq!(mode_for_string(670), 0);
        assert_eq!(mode_for_string(673), 3);
        assert_eq!(mode_for_string(685), 15);
        assert_eq!(mode_for_string(688), 18);
    }
}
