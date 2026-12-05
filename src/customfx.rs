//! Software light effects of the Custom Lighting screen (07), rebuilt from mui.dll
//! `CustomLightMode` (`Update*Effect`, `0x1002A860..0x1002B8E2`).
//!
//! The original does not ask the keyboard to run these effects: every key item carries a mode
//! (`KEYITEM+0x34`), a colour (`+0x24`), a level (`+0x3C`) and a random-colour flag (`+0x40`),
//! `UpdateLightEffect` advances the animation, and DeviceDriver's idle loop (`0x437580`) sends the
//! resulting colours as a `0x20` per-key frame (`0x427C40`) after every update call.
//!
//! * Mode list (DeviceDriver list `+0x424A4`, item data = mode, strings 200 and 203..=211):
//!   1 static, 4 star, 5 rain, 6 colourful, 7 breath, 8 spectrum, 9 spring, 10 vertical,
//!   11 roll, 12 rotate ([`LIST_MODES`]). `SetKeyLightMode(mode)` sets it on the selected keys,
//!   followed by `SetCheckColorType(random switch)`.
//! * Colour pick: `SetCheckKeyColor(rgb, random switch)` on the selected keys (black also
//!   resets the mode to 0).
//! * Speed `v` (0..=15): `SetSpeed` maps it to `+0x1C4 = 15 - v` ticks between updates.
//! * Frame (`0x427C40`): mode 0 -> black; mode 7 -> `rgb * level >> 8`; else the colour.
//! * Effects that go through `SetKeyRGBValue` (rain, breath colours, spring, vertical, roll,
//!   rotate) only recolour keys whose random flag is set; without it those keys keep their own
//!   colour (breath still pulses). Star, colourful and spectrum always set the colour.
//! * "Random" colours: `srand(0xE8); rand()` before every pick, i.e. the constant 796, plus a
//!   counter (`+0xE28`) stepping 1 (5 for star) and wrapping above 100; index
//!   `(796 + counter) & 0x7F`, minus 0x6A when above 0x6A, into a 107-colour table.
use crate::keymap::PHYSICAL_KEYS;
use crate::perkey::{KeyColors, KEY_COUNT};

/// Mode of each entry of the screen's mode list, in list order.
pub const LIST_MODES: [u8; 10] = [1, 4, 5, 6, 7, 8, 9, 10, 11, 12];

/// One key item (the fields of `KEYITEM_INFO` the effects use).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyFx {
    /// `+0x34`: 0 = off (black in the frame), else a [`LIST_MODES`] value.
    pub mode: u8,
    /// `+0x24`.
    pub rgb: [u8; 3],
    /// `+0x3C`, used by mode 7.
    pub level: u8,
    /// `+0x40`.
    pub random: bool,
}

/// Wave phases of one group: the R, G and B counters (each 0..192).
type Phase = [u32; 3];

/// The effect state of one `CustomLightMode` control.
#[derive(Debug, Clone)]
pub struct Engine {
    pub keys: [KeyFx; KEY_COUNT],
    speed: u8,
    period: u32,
    tick: u32,
    counter: u32,
    spectrum: Phase,
    rain: [u32; 23],
    flower: [u32; KEY_COUNT],
    breath: usize,
    spring: [Phase; 12],
    vertical: [Phase; 6],
    roll: [Phase; 23],
    rotate: [Phase; 45],
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

/// `p` as (R, G, B) counters: the Init* functions store `p + 0x40`, `p + 0x80`, `p` (mod 0xC0).
fn phase(p: u8) -> Phase {
    let p = p as u32;
    [(p + 0x40) % 0xC0, (p + 0x80) % 0xC0, p % 0xC0]
}

/// Each counter `+= 6`, back to 0 once it reaches 0xC0.
fn step(ph: &mut Phase) {
    for c in ph.iter_mut() {
        *c += 6;
        if *c >= 0xC0 {
            *c = 0;
        }
    }
}

fn wave(ph: &Phase) -> [u8; 3] {
    [WAVE[ph[0] as usize], WAVE[ph[1] as usize], WAVE[ph[2] as usize]]
}

impl Engine {
    /// The constructor plus the Init* functions (`InitLightRain`, `InitFlowerEffect`,
    /// `InitBreathEffect`, `InitSpringEffect`, `InitVerticalEffect`, `InitRollEffect`,
    /// `InitLightRotate`). Keys start off (`AddKeyItem`: mode 0, random flag 1).
    pub fn new() -> Self {
        let mut flower = [0; KEY_COUNT];
        for (i, f) in flower.iter_mut().enumerate() {
            *f = FLOWER_START[i % 6] as u32;
        }
        Self {
            keys: [KeyFx { mode: 0, rgb: [0; 3], level: 0xFF, random: true }; KEY_COUNT],
            speed: 15,
            period: 0,
            tick: 0,
            counter: 0,
            spectrum: [0, 0x40, 0x80],
            rain: RAIN_MASK.map(|m| m as u32),
            flower,
            breath: 0,
            spring: std::array::from_fn(|r| phase(SPRING_PHASE[r])),
            vertical: std::array::from_fn(|r| phase(0x20 * r as u8)),
            roll: std::array::from_fn(|c| phase(ROLL_PHASE[c])),
            rotate: std::array::from_fn(|i| phase(ROTATE_PHASE[i])),
        }
    }

    pub fn speed(&self) -> u8 {
        self.speed
    }

    /// `SetSpeed(v)`: `v` 0..=15 waits `15 - v` ticks between updates (other values: every tick).
    pub fn set_speed(&mut self, v: u8) {
        self.speed = v;
        self.period = if v <= 15 { 15 - v as u32 } else { 0 };
    }

    /// `SetKeyLightMode(mode)` + `SetCheckColorType(random)` on the keys in `sel`.
    pub fn set_mode(&mut self, sel: &[bool], mode: u8, random: bool) {
        for (k, on) in self.keys.iter_mut().zip(sel) {
            if *on {
                k.mode = mode;
                k.random = random;
            }
        }
    }

    /// `SetCheckKeyColor(rgb, random)` on the keys in `sel`; black also turns the key off.
    pub fn set_color(&mut self, sel: &[bool], rgb: [u8; 3], random: bool) {
        for (k, on) in self.keys.iter_mut().zip(sel) {
            if *on {
                k.rgb = rgb;
                k.random = random;
                if rgb == [0, 0, 0] {
                    k.mode = 0;
                }
            }
        }
    }

    /// `ResetAllKeyInfo`: every key off.
    pub fn reset(&mut self) {
        for k in self.keys.iter_mut() {
            k.mode = 0;
            k.rgb = [0; 3];
        }
    }

    /// Whether any key runs an effect that changes over time.
    pub fn animated(&self) -> bool {
        self.keys.iter().any(|k| k.mode >= 4)
    }

    /// `UpdateLightEffect`: one call per frame sent; the effects advance every `period` calls.
    /// Returns whether they advanced.
    pub fn tick(&mut self) -> bool {
        self.tick += 1;
        if self.tick < self.period {
            return false;
        }
        self.update_star();
        self.update_rain();
        self.update_flower();
        self.update_breath();
        self.update_spectrum();
        for r in 0..12 {
            step(&mut self.spring[r]);
            let c = wave(&self.spring[r]);
            for &key in &SPRING_GRID[r] {
                self.set_rgb_value(key, c, 9);
            }
        }
        for r in 0..6 {
            step(&mut self.vertical[r]);
            let c = wave(&self.vertical[r]);
            for col in 0..23 {
                self.set_rgb_value(KEY_GRID[col][r], c, 10);
            }
        }
        for col in 0..23 {
            step(&mut self.roll[col]);
            let c = wave(&self.roll[col]);
            for r in 0..6 {
                self.set_rgb_value(KEY_GRID[col][r], c, 11);
            }
        }
        for i in 0..45 {
            step(&mut self.rotate[i]);
            let c = wave(&self.rotate[i]);
            for &key in &ROTATE_GRID[i] {
                self.set_rgb_value(key, c, 12);
            }
        }
        self.tick = 0;
        true
    }

    /// The `0x20` frame of the current state (`0x427C40`), in `PHYSICAL_KEYS` order.
    pub fn frame(&self) -> KeyColors {
        self.keys.map(|k| match k.mode {
            0 => None,
            7 => Some(k.rgb.map(|c| ((c as u32 * k.level as u32) >> 8) as u8)),
            _ => Some(k.rgb),
        })
    }

    /// `SetKeyRGBValue(hid, rgb, mode)`: the first key with that HID code, mode and the random
    /// flag set takes the colour.
    fn set_rgb_value(&mut self, hid: u8, rgb: [u8; 3], mode: u8) {
        if hid == 0 {
            return;
        }
        if let Some(i) = (0..KEY_COUNT).find(|&i| {
            let k = &self.keys[i];
            k.mode == mode && k.random && PHYSICAL_KEYS[i].hid_code == hid
        }) {
            self.keys[i].rgb = rgb;
        }
    }

    /// `get_random_colour` index: `srand(0xE8); rand()` = 796, plus the counter.
    fn random_index(&mut self, step: u32) -> usize {
        self.counter += step;
        if self.counter > 100 {
            self.counter -= 100;
        }
        let i = (796 + self.counter) & 0x7F;
        (if i > 0x6A { i - 0x6A } else { i }) as usize
    }

    fn random_color(&mut self, step: u32) -> [u8; 3] {
        RANDOM_COLORS[self.random_index(step)]
    }

    /// Mode 4: every star key takes a new colour (the table at `0x100C1900`, counter step 5).
    fn update_star(&mut self) {
        for i in 0..KEY_COUNT {
            if self.keys[i].mode == 4 {
                // Entry 0x6A of this table is followed by other data: (0, 0, 0xD0).
                let n = self.random_index(5);
                self.keys[i].rgb = if n == 0x6A { [0, 0, 0xD0] } else { RANDOM_COLORS[n] };
            }
        }
    }

    /// Mode 5: each column's bit moves down a row per update; lit cells take a random colour.
    fn update_rain(&mut self) {
        for col in 0..23 {
            let m = &mut self.rain[col];
            *m <<= 1;
            if *m & 0x80 != 0 {
                *m = 1;
            }
            let m = *m;
            for r in 0..6 {
                let key = KEY_GRID[col][r];
                if m >> r & 1 != 0 && key != 0 {
                    let c = self.random_color(1);
                    self.set_rgb_value(key, c, 5);
                }
            }
        }
    }

    /// Mode 6: every key cycles the colour wheel from its own start (item index mod 6).
    fn update_flower(&mut self) {
        for i in 0..KEY_COUNT {
            let f = &mut self.flower[i];
            *f += 5;
            if *f >= 0xC0 {
                *f -= 0xC0;
            }
            let c = *f;
            if self.keys[i].mode == 6 {
                self.keys[i].rgb = [WAVE[c as usize], WAVE[((c + 0x40) % 0xC0) as usize], WAVE[((c + 0x80) % 0xC0) as usize]];
            }
        }
    }

    /// Mode 7: random keys take their column colour; all breath keys pulse.
    fn update_breath(&mut self) {
        for col in 0..23 {
            // The table bytes go out as G, R, B (`(b2 << 8 | b0) << 8 | b1`).
            let [b0, b1, b2] = BREATH_COLORS[col];
            for r in 0..6 {
                self.set_rgb_value(KEY_GRID[col][r], [b1, b0, b2], 7);
            }
        }
        let level = BREATH[self.breath];
        self.breath += 8;
        if self.breath >= 0x80 {
            self.breath = 0;
        }
        for k in self.keys.iter_mut().filter(|k| k.mode == 7) {
            k.level = level;
        }
    }

    /// Mode 8: one colour for every spectrum key, from a 0..63 table.
    fn update_spectrum(&mut self) {
        step(&mut self.spectrum);
        let c = self.spectrum.map(|p| SPECTRUM[p as usize]);
        for k in self.keys.iter_mut().filter(|k| k.mode == 8) {
            k.rgb = c;
        }
    }
}

/// `0x100C1830`: 23 columns of 6 rows (HID codes, 0 = none), left to right.
const KEY_GRID: [[u8; 6]; 23] = [
    [0, 0, 0, 0, 225, 224],
    [41, 53, 43, 57, 100, 227],
    [0, 30, 20, 4, 29, 226],
    [58, 31, 26, 22, 27, 0],
    [59, 32, 8, 7, 6, 0],
    [60, 33, 21, 9, 25, 0],
    [61, 34, 23, 10, 5, 44],
    [0, 35, 28, 11, 17, 0],
    [62, 36, 24, 13, 16, 0],
    [63, 37, 12, 14, 54, 0],
    [64, 38, 18, 15, 55, 230],
    [65, 39, 19, 51, 56, 175],
    [66, 45, 47, 52, 135, 101],
    [67, 46, 48, 50, 229, 228],
    [68, 42, 40, 49, 0, 0],
    [69, 0, 0, 0, 0, 0],
    [70, 73, 76, 0, 0, 80],
    [71, 74, 77, 0, 82, 81],
    [72, 75, 78, 0, 0, 79],
    [209, 83, 95, 92, 89, 0],
    [210, 84, 96, 93, 90, 98],
    [211, 85, 97, 94, 91, 99],
    [212, 86, 87, 0, 88, 0],
];

/// `0x100C18E8`: start bit of each rain column.
const RAIN_MASK: [u8; 23] = [1, 4, 16, 2, 64, 8, 32, 2, 8, 64, 16, 1, 4, 64, 2, 8, 1, 4, 16, 32, 64, 2, 1];

/// `0x100C1768`: colour wheel channel curve (192 steps).
const WAVE: [u8; 192] = [
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 240, 226, 212, 199, 186, 173, 161, 149, 138, 126, 116, 106, 96, 86, 78, 69, 61, 53, 46, 39, 33, 28, 22, 18, 13, 10, 6, 4, 2, 1, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 1, 2, 4, 6, 10, 13, 18, 22, 28, 33, 39, 46, 53, 61, 69, 78, 86, 96, 106, 116, 126, 138, 149, 161, 173, 186, 199, 212, 226, 240, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
];

/// `0x100C15E0`: spectrum channel curve (0..63).
const SPECTRUM: [u8; 192] = [
    63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63,
    63, 60, 56, 53, 50, 46, 43, 40, 38, 36, 34, 32, 30, 28, 26, 24, 22, 20, 18, 16, 14, 12, 10, 8, 7, 6, 5, 4, 3, 2, 1, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 12, 14, 16, 18, 20, 22, 24, 26, 28, 30, 32, 34, 36, 38, 40, 43, 46, 50, 53, 56, 60, 63,
    63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63,
];

/// `0x100C16A0`: breath level curve (128 steps, the effect advances 8 per update).
const BREATH: [u8; 128] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 12, 14, 16, 18, 20, 22, 24, 26, 29, 32, 35, 38, 41, 44, 47, 50, 53, 57, 61, 65, 69, 73,
    77, 81, 85, 89, 94, 99, 104, 109, 114, 119, 124, 129, 134, 140, 146, 152, 158, 164, 170, 176, 182, 188, 195, 202, 209, 216, 223, 230, 237, 244, 251, 255,
    255, 251, 244, 237, 230, 223, 216, 209, 202, 195, 188, 182, 176, 170, 164, 158, 152, 146, 140, 134, 129, 124, 119, 114, 109, 104, 99, 94, 89, 85, 81, 77,
    73, 69, 65, 61, 57, 53, 50, 47, 44, 41, 38, 35, 32, 29, 26, 24, 22, 20, 18, 16, 14, 12, 10, 8, 7, 6, 5, 4, 3, 2, 1, 0,
];

/// `0x100C1720`: breath colour of each column (raw table bytes).
const BREATH_COLORS: [[u8; 3]; 23] = [
    [158, 0, 126], [190, 0, 94], [222, 0, 45], [255, 0, 0], [222, 30, 0], [190, 62, 0], [158, 94, 0], [126, 126, 0],
    [94, 158, 0], [62, 190, 0], [30, 222, 0], [0, 255, 0], [0, 222, 30], [0, 190, 62], [0, 158, 94], [0, 126, 126],
    [0, 94, 158], [0, 62, 190], [0, 30, 222], [0, 0, 255], [45, 0, 222], [94, 0, 190], [126, 0, 158],
];

/// `0x100C1828`: colourful-effect start of item `i` is `FLOWER_START[i % 6]`.
const FLOWER_START: [u8; 6] = [0, 32, 64, 96, 128, 160];

/// `0x100C1528`: 12 spring rings of up to 12 keys (HID codes).
const SPRING_GRID: [[u8; 12]; 12] = [
    [18, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [39, 38, 12, 14, 15, 19, 0, 0, 0, 0, 0, 0],
    [64, 65, 37, 24, 13, 16, 54, 55, 51, 47, 45, 0],
    [63, 36, 28, 11, 17, 230, 56, 52, 48, 46, 66, 135],
    [62, 35, 23, 10, 5, 175, 229, 40, 49, 42, 67, 50],
    [34, 21, 9, 25, 44, 68, 69, 73, 76, 101, 228, 0],
    [61, 33, 8, 7, 6, 70, 74, 77, 82, 80, 0, 0],
    [60, 32, 26, 22, 27, 71, 75, 78, 81, 0, 0, 0],
    [59, 31, 20, 4, 29, 226, 72, 83, 95, 92, 89, 79],
    [58, 30, 43, 57, 100, 227, 84, 96, 93, 90, 98, 209],
    [53, 224, 85, 97, 94, 91, 99, 225, 227, 0, 0, 210],
    [41, 86, 87, 88, 211, 212, 0, 0, 0, 0, 0, 0],
];

/// `0x100C15B8`.
const SPRING_PHASE: [u8; 12] = [0, 16, 32, 48, 64, 80, 96, 112, 128, 144, 160, 176];

/// `0x100C1508`.
const ROLL_PHASE: [u8; 23] = [0, 9, 18, 27, 36, 45, 55, 64, 73, 82, 91, 100, 108, 116, 124, 132, 140, 148, 156, 164, 172, 180, 187];

/// `0x100C1438`: 45 rotate spokes of up to 3 keys (HID codes).
const ROTATE_GRID: [[u8; 3]; 45] = [
    [0, 41, 58], [53, 30, 31], [43, 20, 26], [57, 4, 0], [225, 100, 29], [224, 226, 0], [22, 27, 227], [7, 6, 0],
    [9, 25, 0], [10, 5, 44], [11, 17, 0], [13, 16, 0], [14, 54, 230], [15, 55, 175], [51, 56, 101], [52, 135, 231],
    [50, 229, 228], [40, 0, 0], [0, 0, 0], [0, 0, 80], [0, 82, 81], [0, 0, 79], [92, 89, 98], [93, 94, 0],
    [90, 91, 88], [0, 99, 0], [96, 97, 87], [84, 85, 86], [210, 211, 212], [209, 83, 95], [72, 75, 78], [71, 74, 77],
    [70, 73, 76], [69, 0, 0], [68, 42, 49], [67, 46, 48], [66, 45, 47], [65, 39, 19], [64, 38, 18], [63, 37, 12],
    [62, 36, 24], [0, 35, 28], [61, 34, 23], [60, 33, 21], [59, 32, 8],
];

/// `0x100C14C0`.
const ROTATE_PHASE: [u8; 45] = [
    0, 4, 9, 13, 18, 22, 27, 31, 36, 40, 45, 49, 54, 58, 63, 67, 72, 76, 81, 85, 90, 94, 99, 103, 108, 112, 117, 121, 126, 130,
    135, 139, 143, 147, 151, 155, 159, 163, 167, 171, 175, 178, 181, 184, 188,
];

/// `0x100C12F8` (`0x100C1900` holds the same 106 colours): `[R, G, B]`; entry 0x6A is the byte
/// after the table.
const RANDOM_COLORS: [[u8; 3]; 107] = [
    [255, 0, 0], [0, 0, 255], [0, 255, 0], [255, 255, 255], [0, 255, 255], [255, 128, 0], [255, 255, 0], [255, 0, 128],
    [41, 36, 33], [192, 192, 192], [112, 138, 135], [112, 128, 105], [128, 128, 105], [255, 255, 255], [250, 235, 215], [240, 255, 255],
    [245, 245, 245], [255, 235, 205], [255, 248, 220], [252, 230, 201], [255, 250, 240], [220, 220, 220], [248, 248, 255], [240, 255, 240],
    [250, 255, 240], [250, 240, 230], [255, 222, 173], [253, 245, 230], [255, 245, 238], [255, 250, 250], [255, 0, 0], [156, 102, 31],
    [227, 23, 13], [255, 127, 80], [178, 34, 34], [176, 23, 31], [176, 48, 96], [255, 192, 203], [135, 38, 87], [250, 128, 114],
    [255, 99, 71], [255, 69, 0], [255, 0, 255], [255, 255, 0], [227, 207, 87], [255, 153, 18], [235, 142, 85], [255, 227, 132],
    [255, 215, 0], [218, 165, 105], [227, 168, 105], [255, 97, 0], [255, 97, 3], [237, 145, 33], [255, 128, 0], [245, 222, 179],
    [128, 42, 42], [163, 148, 128], [138, 54, 15], [135, 51, 36], [210, 105, 30], [255, 125, 64], [240, 230, 140], [188, 143, 143],
    [199, 97, 20], [115, 74, 18], [94, 38, 18], [160, 82, 45], [139, 69, 19], [244, 164, 96], [210, 180, 140], [0, 0, 255],
    [61, 89, 171], [30, 144, 255], [11, 23, 70], [3, 168, 158], [25, 25, 112], [51, 161, 201], [0, 199, 140], [176, 224, 230],
    [65, 105, 225], [106, 90, 205], [135, 206, 235], [0, 255, 255], [56, 94, 15], [8, 46, 84], [127, 255, 212], [64, 224, 208],
    [0, 255, 0], [127, 255, 0], [61, 145, 64], [0, 201, 87], [34, 139, 34], [124, 252, 0], [50, 205, 50], [189, 252, 201],
    [107, 142, 35], [48, 128, 20], [46, 139, 87], [0, 255, 127], [160, 32, 240], [138, 43, 226], [160, 102, 211], [153, 51, 250],
    [218, 112, 214], [221, 160, 221], [0, 0, 0],
];

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> [bool; KEY_COUNT] {
        [true; KEY_COUNT]
    }

    fn idx(hid: u8) -> usize {
        PHYSICAL_KEYS.iter().position(|k| k.hid_code == hid).unwrap()
    }

    #[test]
    fn speed_sets_ticks_between_updates() {
        let mut e = Engine::new();
        e.set_mode(&all(), 8, false);
        e.set_speed(15);
        assert!(e.tick() && e.tick());
        e.set_speed(12);
        let advanced: Vec<bool> = (0..6).map(|_| e.tick()).collect();
        assert_eq!(advanced, [false, false, true, false, false, true]);
        e.set_speed(0);
        assert_eq!((0..15).filter(|_| e.tick()).count(), 1);
    }

    #[test]
    fn static_keys_keep_their_colour_and_off_keys_are_black() {
        let mut e = Engine::new();
        let mut sel = [false; KEY_COUNT];
        sel[0] = true;
        e.set_color(&sel, [1, 2, 3], false);
        e.set_mode(&sel, 1, false);
        for _ in 0..10 {
            e.tick();
        }
        let f = e.frame();
        assert_eq!(f[0], Some([1, 2, 3]));
        assert!(f[1..].iter().all(|c| c.is_none()));
        // Black turns the key off.
        e.set_color(&sel, [0, 0, 0], false);
        assert_eq!(e.frame()[0], None);
    }

    #[test]
    fn spectrum_cycles_from_the_constructor_phases() {
        let mut e = Engine::new();
        e.set_mode(&all(), 8, false);
        e.tick();
        // Counters 6, 0x46, 0x86.
        assert_eq!(e.frame()[0], Some([SPECTRUM[6], SPECTRUM[0x46], SPECTRUM[0x86]]));
        assert_eq!(e.frame()[0], Some([63, 0, 6]));
    }

    #[test]
    fn breath_scales_the_colour_and_recolours_only_random_keys() {
        let mut e = Engine::new();
        let mut a = [false; KEY_COUNT];
        a[idx(0x29)] = true; // esc, column 1
        e.set_color(&a, [200, 100, 50], false);
        e.set_mode(&a, 7, false);
        e.tick();
        // First level BREATH[0] = 0, then BREATH[8] = 8.
        assert_eq!(e.frame()[idx(0x29)], Some([0, 0, 0]));
        e.tick();
        assert_eq!(e.frame()[idx(0x29)], Some([6, 3, 1]));
        // With the random flag the key takes its column colour (bytes 190,0,94 -> G,R,B).
        e.set_mode(&a, 7, true);
        e.tick();
        assert_eq!(e.keys[idx(0x29)].rgb, [0, 190, 94]);
    }

    #[test]
    fn rain_moves_down_a_column() {
        let mut e = Engine::new();
        e.set_color(&all(), [9, 9, 9], true);
        e.set_mode(&all(), 5, true);
        // Column 1 starts at bit 2 (0b100); the first update moves it to row 3 (caps lock).
        e.tick();
        assert_ne!(e.keys[idx(0x39)].rgb, [9, 9, 9]);
        assert_eq!(e.keys[idx(0x2b)].rgb, [9, 9, 9]);
        // Without the random flag rain keys keep their colour.
        let mut e = Engine::new();
        e.set_color(&all(), [9, 9, 9], false);
        e.set_mode(&all(), 5, false);
        for _ in 0..8 {
            e.tick();
        }
        assert!(e.frame().iter().all(|c| *c == Some([9, 9, 9])));
    }

    #[test]
    fn random_index_follows_srand_232() {
        let mut e = Engine::new();
        // Counter 1: (796 + 1) & 0x7F = 29.
        assert_eq!(e.random_color(1), RANDOM_COLORS[29]);
        // Counter 6: 34.
        assert_eq!(e.random_color(5), RANDOM_COLORS[34]);
    }

    #[test]
    fn wave_effects_cover_every_physical_key_hid() {
        // Every key of the table appears in the key grid (used by rain/vertical/roll/breath).
        for k in PHYSICAL_KEYS.iter() {
            assert!(KEY_GRID.iter().flatten().any(|&h| h == k.hid_code), "{} not in grid", k.name);
        }
    }

    #[test]
    fn colourful_and_star_change_colours_without_the_random_flag() {
        let mut e = Engine::new();
        e.set_mode(&all(), 6, false);
        e.tick();
        let a = e.frame();
        e.tick();
        assert_ne!(a, e.frame());
        let mut e = Engine::new();
        e.set_mode(&all(), 4, false);
        e.tick();
        assert!(e.frame().iter().all(|c| c.is_some()));
        assert_ne!(e.frame()[0], e.frame()[1]);
    }
}
