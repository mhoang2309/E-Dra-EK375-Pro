//! TFT boot-animation upload (`0x72`), described in `docs/SPEC.md`.
//!
//! * `DeviceDriver.exe` `0x4237A0` (sender): frame count = list count capped at 255 (`cmovg 0xFF`),
//!   stream buffer `n * 0x7800 + 0x1100` bytes pre-filled with `0xFF` (`0x42385B`), header byte 0 =
//!   count, header byte `1 + i` = delay of frame `i`, frame `i` at `0x100 + i * 0x7800`.
//!   Per-frame delay byte (`0x423A19..0x423A34`): `v = delay_time / 2` (signed), byte = `v` when
//!   `v > 1` else `1`. `delay_time` is `t_ledframe_data.delay_time` (record `+0xC`: the record order
//!   matches the table `led_id, name, delay_time, frame_index, file_name`), the UI range is
//!   30..=500 ms (string 807), so one unit = 2 ms (INFERRED from that range fitting a byte).
//! * Pixels: `LCDViewList::GetImageRGB565Data` (`mui.dll 0x1004E8F0`): top-down 32bpp DIB of
//!   160 x 96, `pixel = (R&F8)<<8 | (G&FC)<<3 | B>>3`, stored little-endian (low byte first).
//!   The image is drawn centred and aspect-preserving into the 160 x 96 rect (`GetImageRect`,
//!   `mui.dll 0x1004FAB0`, see [`fit_rect`]); the rest stays black.
//! * Wire (`0x4237A0` from `0x423BDF`): feature `04 18`; feature `04 72` with record byte 2 =
//!   `LCDViewList::GetCurSel() + 1` (IAT `0x557864`), byte 8 = chunk count low, byte 9 = chunk
//!   count high, `chunk_count = ceil((n * 0x7800 + 0x100) / 4096)`; then `chunk_count` output
//!   reports (report id 0 + 4096 bytes via `0x4571F0`, MI_02) from the stream; feature `04 02`.
//!   No `0xF0`. Each feature report goes through `0x456E40` with its last argument 1 (Sleep 1 ms).
//!   After every chunk the progress bar gets `100 * i / chunk_count` (`SetProgress`, `0x423CE1`).
//!
//! `0x19` / `0x15` (`0x42F9A0`, 0xE00-byte glyph buffer) is NOT implemented: its glyph packing is
//! unresolved (SPEC 5.8) and the text overlay of the editor is baked into the frame pixels by the
//! host, so the upload does not need it.

use crate::protocol::{Command, CommandReport, FEATURE_REPORT_LEN};

pub const FRAME_W: usize = 160;
pub const FRAME_H: usize = 96;
/// RGB565 bytes per frame (`0xA0 * 0x60 * 2`).
pub const FRAME_BYTES: usize = FRAME_W * FRAME_H * 2;
pub const HEADER_LEN: usize = 0x100;
pub const MAX_FRAMES: usize = 255;
pub const CHUNK: usize = 4096;
/// After each chunk the original waits up to 300 ms for one input report on the same handle
/// (`0x4588B0`: `ReadFile` + `WaitForSingleObject(0x12C)`), i.e. the keyboard paces the upload.
pub const CHUNK_ACK_TIMEOUT_MS: u32 = 300;
/// UI delay limits in ms (string 807).
pub const DELAY_MIN_MS: u32 = 30;
pub const DELAY_MAX_MS: u32 = 500;
/// Delay-byte unit in ms (inferred, see module doc).
pub const DELAY_UNIT_MS: u32 = 2;

pub type Report = [u8; FEATURE_REPORT_LEN];

/// Delay byte for a frame delay in ms (`0x423A19..0x423A34`).
pub fn delay_byte(ms: u32) -> u8 {
    let v = (ms as i32) / 2;
    if v > 1 {
        v as u8
    } else {
        1
    }
}

/// One pixel as the two stream bytes.
pub fn rgb565_le(r: u8, g: u8, b: u8) -> [u8; 2] {
    let v = ((r as u16 & 0xF8) << 8) | ((g as u16 & 0xFC) << 3) | (b as u16 >> 3);
    v.to_le_bytes()
}

/// `0x160 x 0x60` RGBA (alpha over black) to the stream bytes.
pub fn rgba_to_rgb565(rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(FRAME_BYTES);
    for p in rgba.chunks_exact(4).take(FRAME_W * FRAME_H) {
        let a = p[3] as u32;
        let c = |v: u8| ((v as u32 * a + 127) / 255) as u8;
        out.extend_from_slice(&rgb565_le(c(p[0]), c(p[1]), c(p[2])));
    }
    out.resize(FRAME_BYTES, 0);
    out
}

/// Destination rectangle `(x, y, w, h)` of `GetImageRect` (`mui.dll 0x1004FAB0`) for an image of
/// `iw x ih` in a `rw x rh` rect: larger images are scaled to fit (ratio test `> 1.69` picks the
/// width fit when both sides overflow), smaller ones keep their size; always centred.
pub fn fit_rect(iw: usize, ih: usize, rw: usize, rh: usize) -> (i32, i32, i32, i32) {
    let (iw, ih, rw, rh) = (iw as i32, ih as i32, rw as i32, rh as i32);
    let (w, h) = if iw > rw {
        if ih > rh && (iw as f64 / ih as f64) <= 1.69 {
            (rh * iw / ih, rh)
        } else {
            (rw, rw * ih / iw)
        }
    } else if ih > rh {
        (rh * iw / ih, rh)
    } else {
        (iw, ih)
    };
    ((rw - w) / 2, (rh - h) / 2, w, h)
}

/// Scale `src` (RGBA, `sw x sh`) into a 160 x 96 RGBA frame like the original (letterboxed on
/// black, bilinear sampling; GDI+ default interpolation is not reproduced exactly).
pub fn fit_frame(src: &[u8], sw: usize, sh: usize) -> Vec<u8> {
    let mut out = vec![0u8; FRAME_W * FRAME_H * 4];
    for px in out.chunks_exact_mut(4) {
        px[3] = 255;
    }
    if sw == 0 || sh == 0 || src.len() < sw * sh * 4 {
        return out;
    }
    let (dx, dy, dw, dh) = fit_rect(sw, sh, FRAME_W, FRAME_H);
    for y in 0..dh.max(0) {
        for x in 0..dw.max(0) {
            let fx = ((x as f32 + 0.5) * sw as f32 / dw as f32 - 0.5).clamp(0.0, sw as f32 - 1.0);
            let fy = ((y as f32 + 0.5) * sh as f32 / dh as f32 - 0.5).clamp(0.0, sh as f32 - 1.0);
            let (x0, y0) = (fx as usize, fy as usize);
            let (x1, y1) = ((x0 + 1).min(sw - 1), (y0 + 1).min(sh - 1));
            let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
            let at = |xx: usize, yy: usize, c: usize| {
                let o = (yy * sw + xx) * 4;
                // alpha over black
                src[o + c] as f32 * src[o + 3] as f32 / 255.0
            };
            let o = ((dy + y) as usize * FRAME_W + (dx + x) as usize) * 4;
            for c in 0..3 {
                let top = at(x0, y0, c) * (1.0 - tx) + at(x1, y0, c) * tx;
                let bot = at(x0, y1, c) * (1.0 - tx) + at(x1, y1, c) * tx;
                out[o + c] = (top * (1.0 - ty) + bot * ty).round() as u8;
            }
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// `FRAME_BYTES` of RGB565 little-endian.
    pub rgb565: Vec<u8>,
    pub delay_ms: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Upload {
    /// `GetCurSel() + 1`.
    pub view: u8,
    pub frames: Vec<Frame>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    NoFrames,
    BadFrame(usize),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::NoFrames => write!(f, "the number of frames is 0"),
            Error::BadFrame(i) => write!(f, "frame {i} is not 160x96 RGB565"),
        }
    }
}

impl Upload {
    /// Frames sent: at most 255 (`cmovg 0xFF`).
    pub fn count(&self) -> usize {
        self.frames.len().min(MAX_FRAMES)
    }

    pub fn chunk_count(&self) -> usize {
        (self.count() * FRAME_BYTES + HEADER_LEN + CHUNK - 1) / CHUNK
    }

    fn check(&self) -> Result<(), Error> {
        if self.count() == 0 {
            return Err(Error::NoFrames);
        }
        match self.frames.iter().take(MAX_FRAMES).position(|f| f.rgb565.len() != FRAME_BYTES) {
            Some(i) => Err(Error::BadFrame(i)),
            None => Ok(()),
        }
    }

    /// The data stream (`n * 0x7800 + 0x1100` bytes, `0xFF` padded).
    pub fn stream(&self) -> Result<Vec<u8>, Error> {
        self.check()?;
        let n = self.count();
        let mut s = vec![0xFFu8; n * FRAME_BYTES + 0x1100];
        s[0] = n as u8;
        for (i, f) in self.frames.iter().take(n).enumerate() {
            s[1 + i] = delay_byte(f.delay_ms);
            let o = HEADER_LEN + i * FRAME_BYTES;
            s[o..o + FRAME_BYTES].copy_from_slice(&f.rgb565);
        }
        Ok(s)
    }

    /// `04 18`.
    pub fn begin_report(&self) -> Report {
        CommandReport::new(Command::Begin, &[]).expect("fixed").wire()
    }

    /// `04 72` header: byte 2 = view, byte 8 = chunks low, byte 9 = chunks high.
    pub fn header_report(&self) -> Report {
        let mut args = [0u8; 62];
        let c = self.chunk_count();
        args[0] = self.view;
        args[6] = c as u8;
        args[7] = (c >> 8) as u8;
        CommandReport::new(Command::Animation, &args).expect("fixed").wire()
    }

    /// `04 02`.
    pub fn commit_report(&self) -> Report {
        CommandReport::new(Command::Commit, &[]).expect("fixed").wire()
    }

    /// Payload of output chunk `i` (4096 bytes of the stream).
    pub fn chunk<'a>(stream: &'a [u8], i: usize) -> &'a [u8] {
        &stream[i * CHUNK..(i + 1) * CHUNK]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(v: u8, ms: u32) -> Frame {
        Frame { rgb565: vec![v; FRAME_BYTES], delay_ms: ms }
    }

    #[test]
    fn pixel_format_is_rgb565_little_endian() {
        assert_eq!(rgb565_le(255, 0, 0), [0x00, 0xF8]);
        assert_eq!(rgb565_le(0, 255, 0), [0xE0, 0x07]);
        assert_eq!(rgb565_le(0, 0, 255), [0x1F, 0x00]);
        assert_eq!(rgb565_le(255, 255, 255), [0xFF, 0xFF]);
        let rgba = [255u8, 0, 0, 255].repeat(FRAME_W * FRAME_H);
        let b = rgba_to_rgb565(&rgba);
        assert_eq!(b.len(), FRAME_BYTES);
        assert_eq!(b[..2], [0x00, 0xF8]);
    }

    #[test]
    fn delay_byte_matches_0x423a19() {
        assert_eq!(delay_byte(30), 15);
        assert_eq!(delay_byte(100), 50);
        assert_eq!(delay_byte(500), 250);
        assert_eq!(delay_byte(2), 1);
        assert_eq!(delay_byte(0), 1);
    }

    #[test]
    fn fit_rect_matches_get_image_rect() {
        assert_eq!(fit_rect(160, 96, 160, 96), (0, 0, 160, 96));
        assert_eq!(fit_rect(320, 192, 160, 96), (0, 0, 160, 96));
        assert_eq!(fit_rect(1920, 1080, 160, 96), (0, 3, 160, 90)); // 16:9 > 1.69: width fit
        assert_eq!(fit_rect(400, 300, 160, 96), (16, 0, 128, 96)); // 4:3: height fit
        assert_eq!(fit_rect(100, 100, 160, 96), (32, 0, 96, 96));
        assert_eq!(fit_rect(100, 40, 160, 96), (30, 28, 100, 40)); // smaller: native size
        assert_eq!(fit_rect(400, 40, 160, 96), (0, 40, 160, 16));
    }

    #[test]
    fn fit_frame_letterboxes_on_black() {
        let src = [255u8, 255, 255, 255].repeat(100 * 100);
        let f = fit_frame(&src, 100, 100);
        assert_eq!(f.len(), FRAME_W * FRAME_H * 4);
        assert_eq!(f[..4], [0, 0, 0, 255]);
        let mid = (48 * FRAME_W + 80) * 4;
        assert_eq!(f[mid..mid + 3], [255, 255, 255]);
    }

    #[test]
    fn stream_layout_and_chunks() {
        let up = Upload { view: 1, frames: vec![frame(0x11, 100), frame(0x22, 30)] };
        assert_eq!(up.chunk_count(), (2 * 0x7800 + 0x100 + 4095) / 4096);
        assert_eq!(up.chunk_count(), 16); // 61_696 / 4096 = 15.06
        let s = up.stream().unwrap();
        assert_eq!(s.len(), 2 * 0x7800 + 0x1100);
        assert_eq!(s[..3], [2, 50, 15]);
        assert_eq!(s[3], 0xFF);
        assert_eq!(s[0x100], 0x11);
        assert_eq!(s[0x100 + 0x7800], 0x22);
        assert_eq!(*s.last().unwrap(), 0xFF);
        assert!(s.len() >= up.chunk_count() * CHUNK);
        let ch = Upload::chunk(&s, 15);
        assert_eq!(ch.len(), 4096);
    }

    #[test]
    fn header_reports_exact_bytes() {
        let up = Upload { view: 1, frames: vec![frame(0, 100); 96] };
        // 96 * 0x7800 + 0x100 = 2_949_376 = 720.0625 chunks -> 721 = 0x02D1
        assert_eq!(up.chunk_count(), 721);
        let h = up.header_report();
        let mut want = [0u8; 65];
        want[1] = 0x04;
        want[2] = 0x72;
        want[3] = 1;
        want[9] = 0xD1;
        want[10] = 0x02;
        assert_eq!(h, want);
        assert_eq!(up.begin_report()[1..4], [0x04, 0x18, 0]);
        assert_eq!(up.commit_report()[1..4], [0x04, 0x02, 0]);
    }

    #[test]
    fn frame_limit_and_errors() {
        let up = Upload { view: 1, frames: vec![] };
        assert_eq!(up.stream(), Err(Error::NoFrames));
        let bad = Upload { view: 1, frames: vec![Frame { rgb565: vec![0; 10], delay_ms: 50 }] };
        assert_eq!(bad.stream(), Err(Error::BadFrame(0)));
        let many = Upload { view: 1, frames: vec![frame(0, 40); 300] };
        assert_eq!(many.count(), 255);
        assert_eq!(many.stream().unwrap()[0], 255);
    }
}
