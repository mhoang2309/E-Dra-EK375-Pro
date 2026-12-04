//! Minimal GIF89a decoder (LZW, local/global palettes, transparency, disposal) used to
//! show the bundled `led/0.gif` animation in the LCD editor without extra dependencies.

pub struct Frame {
    /// Full-canvas RGBA (unmultiplied), `w * h * 4` bytes.
    pub rgba: Vec<u8>,
    /// Frame delay in milliseconds.
    pub delay_ms: u32,
}

pub struct Gif {
    pub w: usize,
    pub h: usize,
    pub frames: Vec<Frame>,
}

fn u16le(b: &[u8], i: usize) -> usize {
    b[i] as usize | (b[i + 1] as usize) << 8
}

/// Read a chain of data sub-blocks starting at `i`; returns (data, next index).
fn sub_blocks(b: &[u8], mut i: usize) -> (Vec<u8>, usize) {
    let mut out = Vec::new();
    while i < b.len() && b[i] != 0 {
        let n = b[i] as usize;
        let end = (i + 1 + n).min(b.len());
        out.extend_from_slice(&b[i + 1..end]);
        i = end;
    }
    (out, i + 1)
}

fn lzw(data: &[u8], min_code: u32, npix: usize) -> Vec<u8> {
    let clear = 1u32 << min_code;
    let eoi = clear + 1;
    let mut size = min_code + 1;
    let mut next = eoi + 1;
    // dictionary: prefix code + suffix byte
    let mut prefix = vec![0u16; 4096];
    let mut suffix = vec![0u8; 4096];
    let mut out = Vec::with_capacity(npix);
    let mut prev: Option<u32> = None;
    let (mut bits, mut nbits, mut pos) = (0u32, 0u32, 0usize);
    let mut stack: Vec<u8> = Vec::new();
    while out.len() < npix {
        while nbits < size {
            if pos >= data.len() {
                return out;
            }
            bits |= (data[pos] as u32) << nbits;
            pos += 1;
            nbits += 8;
        }
        let code = bits & ((1 << size) - 1);
        bits >>= size;
        nbits -= size;
        if code == clear {
            size = min_code + 1;
            next = eoi + 1;
            prev = None;
            continue;
        }
        if code == eoi {
            break;
        }
        let first;
        stack.clear();
        let mut c = code;
        if code >= next {
            // KwKwK case
            let Some(p) = prev else { break };
            let mut q = p;
            while q >= clear {
                q = prefix[q as usize] as u32;
            }
            stack.push(q as u8);
            c = p;
        }
        while c >= clear {
            stack.push(suffix[c as usize]);
            c = prefix[c as usize] as u32;
        }
        stack.push(c as u8);
        first = *stack.last().unwrap();
        out.extend(stack.iter().rev());
        if let Some(p) = prev {
            if next < 4096 {
                prefix[next as usize] = p as u16;
                suffix[next as usize] = first;
                next += 1;
                if next == (1 << size) && size < 12 {
                    size += 1;
                }
            }
        }
        prev = Some(code);
    }
    out
}

/// Decode at most `max_frames` composited frames.
pub fn decode(b: &[u8], max_frames: usize) -> Option<Gif> {
    if b.len() < 13 || &b[0..3] != b"GIF" {
        return None;
    }
    let (w, h) = (u16le(b, 6), u16le(b, 8));
    let packed = b[10];
    let mut i = 13;
    let mut global: Vec<u8> = Vec::new();
    if packed & 0x80 != 0 {
        let n = 3 << ((packed & 7) + 1);
        global = b.get(i..i + n)?.to_vec();
        i += n;
    }
    let mut canvas = vec![0u8; w * h * 4];
    let mut frames = Vec::new();
    let (mut delay, mut transp, mut disposal) = (10u32, None::<u8>, 0u8);
    while i < b.len() && frames.len() < max_frames {
        match b[i] {
            0x21 => {
                let label = *b.get(i + 1)?;
                if label == 0xF9 && b.get(i + 2) == Some(&4) {
                    let p = b[i + 3];
                    disposal = (p >> 2) & 7;
                    delay = u16le(b, i + 4) as u32 * 10;
                    transp = if p & 1 != 0 { Some(b[i + 7]) } else { None };
                }
                i = sub_blocks(b, i + 2).1;
            }
            0x2C => {
                let (fx, fy, fw, fh) = (u16le(b, i + 1), u16le(b, i + 3), u16le(b, i + 5), u16le(b, i + 7));
                let p = b[i + 9];
                i += 10;
                let mut pal = global.clone();
                if p & 0x80 != 0 {
                    let n = 3 << ((p & 7) + 1);
                    pal = b.get(i..i + n)?.to_vec();
                    i += n;
                }
                let min_code = *b.get(i)? as u32;
                let (data, next) = sub_blocks(b, i + 1);
                i = next;
                let idx = lzw(&data, min_code, fw * fh);
                let interlaced = p & 0x40 != 0;
                let rows: Vec<usize> = if interlaced {
                    let mut r = Vec::new();
                    for (start, step) in [(0, 8), (4, 8), (2, 4), (1, 2)] {
                        r.extend((start..fh).step_by(step));
                    }
                    r
                } else {
                    (0..fh).collect()
                };
                let saved = if disposal == 3 { Some(canvas.clone()) } else { None };
                for (n, &row) in rows.iter().enumerate() {
                    for x in 0..fw {
                        let Some(&c) = idx.get(n * fw + x) else { continue };
                        if Some(c) == transp {
                            continue;
                        }
                        let (cx, cy) = (fx + x, fy + row);
                        if cx >= w || cy >= h || (c as usize) * 3 + 2 >= pal.len() {
                            continue;
                        }
                        let o = (cy * w + cx) * 4;
                        canvas[o..o + 3].copy_from_slice(&pal[c as usize * 3..c as usize * 3 + 3]);
                        canvas[o + 3] = 255;
                    }
                }
                frames.push(Frame { rgba: canvas.clone(), delay_ms: delay });
                match disposal {
                    2 => {
                        for y in fy..(fy + fh).min(h) {
                            for x in fx..(fx + fw).min(w) {
                                canvas[(y * w + x) * 4 + 3] = 0;
                            }
                        }
                    }
                    3 => canvas = saved.unwrap(),
                    _ => {}
                }
                transp = None;
                disposal = 0;
            }
            0x3B => break,
            _ => return None,
        }
    }
    Some(Gif { w, h, frames })
}
