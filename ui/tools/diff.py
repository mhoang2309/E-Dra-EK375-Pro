"""Pixel-diff harness for the EK375 UI.

Usage (always run isolated):

    python -I ui/tools/diff.py <screen> [--actual out.png] [--tol 8]
                               [--region name=x,y,w,h ...] [--heat heat.png]
                               [--shot] [--bin path/to/ek375-ui.exe]

`<screen>` is a reference name from docs/ref-screens (00_splash, 02_customkey,
03_macro, ...), a unique prefix such as `02`, or a path to a reference PNG.

Without --actual the script runs `ek375-ui --screenshot <screen> <out>` first
(--shot forces that even if --actual is given). The comparison prints the
percentage of pixels whose every RGB channel is within --tol of the reference,
for the whole frame and for each region. Presets usable as `--region NAME`:

    rail    x0   y0  w71   h720   left icon rail
    title   x71  y0  w1129 h60    title band (logo, title, min/close)
    chrome  rail + title union (reported as one number)
    panel   x71  y60 w219  h660   grey left panel
    kbd     x404 y125 w682 h288   keyboard render area
    splash-kbd x155 y200 w890 h380 start-screen keyboard

The heat map (default <actual>.heat.png) shows matching pixels as the dimmed
reference and mismatching pixels in red (brighter = larger error).

Pure standard library (PIL is used for decoding only if importable), so it
works with `python -I` on a bare interpreter.
"""
import argparse
import os
import struct
import subprocess
import sys
import zlib

W, H = 1200, 720
PRESETS = {
    "rail": (0, 0, 71, 720),
    "title": (71, 0, 1129, 60),
    "panel": (71, 60, 219, 660),
    "kbd": (404, 125, 682, 288),
    "splash-kbd": (155, 200, 890, 380),
}


# ---------------------------------------------------------------- PNG I/O --
def read_png(path, rgba=False):
    """Return (w, h, bytes): RGB with alpha composited over black, or raw RGBA."""
    with open(path, "rb") as f:
        data = f.read()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"{path}: not a PNG")
    pos, idat, plte, trns = 8, [], None, None
    while pos < len(data):
        n, typ = struct.unpack(">I4s", data[pos:pos + 8])
        body = data[pos + 8:pos + 8 + n]
        pos += 12 + n
        if typ == b"IHDR":
            w, h, depth, ctype, _, _, interlace = struct.unpack(">IIBBBBB", body)
        elif typ == b"PLTE":
            plte = body
        elif typ == b"tRNS":
            trns = body
        elif typ == b"IDAT":
            idat.append(body)
        elif typ == b"IEND":
            break
    if depth != 8 or interlace:
        raise ValueError(f"{path}: only 8-bit non-interlaced PNG supported")
    ch = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}[ctype]
    raw = zlib.decompress(b"".join(idat))
    stride = w * ch
    out = bytearray(h * stride)
    prev = bytearray(stride)
    p = 0
    for y in range(h):
        ft = raw[p]
        row = bytearray(raw[p + 1:p + 1 + stride])
        p += 1 + stride
        if ft == 1:
            for i in range(ch, stride):
                row[i] = (row[i] + row[i - ch]) & 255
        elif ft == 2:
            for i in range(stride):
                row[i] = (row[i] + prev[i]) & 255
        elif ft == 3:
            for i in range(stride):
                a = row[i - ch] if i >= ch else 0
                row[i] = (row[i] + ((a + prev[i]) >> 1)) & 255
        elif ft == 4:
            for i in range(stride):
                a = row[i - ch] if i >= ch else 0
                b = prev[i]
                c = prev[i - ch] if i >= ch else 0
                pa, pb, pc = abs(b - c), abs(a - c), abs(a + b - 2 * c)
                pr = a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)
                row[i] = (row[i] + pr) & 255
        out[y * stride:(y + 1) * stride] = row
        prev = row
    if rgba:
        o = bytearray(w * h * 4)
        for i in range(w * h):
            if ctype == 6:
                o[i * 4:i * 4 + 4] = out[i * 4:i * 4 + 4]
            elif ctype == 2:
                o[i * 4:i * 4 + 4] = out[i * 3:i * 3 + 3] + b"\xff"
            elif ctype == 0:
                o[i * 4:i * 4 + 4] = bytes([out[i]]) * 3 + b"\xff"
            elif ctype == 4:
                o[i * 4:i * 4 + 4] = bytes([out[i * 2]]) * 3 + bytes([out[i * 2 + 1]])
            else:
                idx = out[i]
                o[i * 4:i * 4 + 4] = plte[idx * 3:idx * 3 + 3] + bytes([trns[idx] if trns and idx < len(trns) else 255])
        return w, h, bytes(o)
    rgb = bytearray(w * h * 3)
    if ctype == 2:
        rgb = out
    elif ctype == 6:
        for i in range(w * h):
            a = out[i * 4 + 3]
            for k in range(3):
                rgb[i * 3 + k] = out[i * 4 + k] * a // 255
    elif ctype == 0:
        for i in range(w * h):
            rgb[i * 3:i * 3 + 3] = bytes([out[i]]) * 3
    elif ctype == 4:
        for i in range(w * h):
            v = out[i * 2] * out[i * 2 + 1] // 255
            rgb[i * 3:i * 3 + 3] = bytes([v]) * 3
    elif ctype == 3:
        for i in range(w * h):
            idx = out[i]
            a = trns[idx] if trns and idx < len(trns) else 255
            for k in range(3):
                rgb[i * 3 + k] = plte[idx * 3 + k] * a // 255
    return w, h, bytes(rgb)


def write_png(path, w, h, rgb):
    def chunk(t, b):
        c = struct.pack(">I", len(b)) + t + b
        return c + struct.pack(">I", zlib.crc32(t + b) & 0xFFFFFFFF)
    raw = b"".join(b"\x00" + rgb[y * w * 3:(y + 1) * w * 3] for y in range(h))
    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n")
        f.write(chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)))
        f.write(chunk(b"IDAT", zlib.compress(raw, 6)))
        f.write(chunk(b"IEND", b""))


# ------------------------------------------------------------- comparison --
def compare(ref, act, tol, regions):
    (rw, rh, rp), (aw, ah, ap) = ref, act
    if (rw, rh) != (aw, ah):
        raise SystemExit(f"size mismatch: reference {rw}x{rh}, actual {aw}x{ah}")
    ok = bytearray(rw * rh)
    err = bytearray(rw * rh)
    for i in range(rw * rh):
        j = i * 3
        d = max(abs(rp[j] - ap[j]), abs(rp[j + 1] - ap[j + 1]), abs(rp[j + 2] - ap[j + 2]))
        err[i] = d
        ok[i] = d <= tol
    res = [("all", 100.0 * sum(ok) / len(ok))]
    for name, rects in regions:
        n = good = 0
        for (x, y, w, h) in rects:
            for yy in range(max(0, y), min(rh, y + h)):
                seg = ok[yy * rw + max(0, x):yy * rw + min(rw, x + w)]
                n += len(seg)
                good += sum(seg)
        if n:
            res.append((name, 100.0 * good / n))
    return res, ok, err


def heatmap(ref, ok, err, tol, path):
    w, h, rp = ref
    out = bytearray(w * h * 3)
    for i in range(w * h):
        j = i * 3
        if ok[i]:
            out[j] = rp[j] * 3 // 10
            out[j + 1] = rp[j + 1] * 3 // 10
            out[j + 2] = rp[j + 2] * 3 // 10
        else:
            out[j] = min(255, 128 + err[i] // 2)
            out[j + 1] = out[j + 2] = 0
    write_png(path, w, h, bytes(out))


def find_ref(name, root):
    if os.path.isfile(name):
        return name, os.path.splitext(os.path.basename(name))[0]
    d = os.path.join(root, "docs", "ref-screens")
    cands = sorted(f for f in os.listdir(d) if f.endswith(".png") and f.startswith(name))
    if not cands:
        raise SystemExit(f"no reference matching {name!r} in {d}")
    return os.path.join(d, cands[0]), cands[0][:-4]


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("screen")
    ap.add_argument("--actual", help="actual screenshot PNG (default: <scratch>/<ref>.png, rendered on demand)")
    ap.add_argument("--shot", action="store_true", help="(re)render the screenshot with the UI binary first")
    ap.add_argument("--bin", help="UI binary (default: ui/target/debug/ek375-ui[.exe])")
    ap.add_argument("--tol", type=int, default=8, help="max per-channel difference counted as a match")
    ap.add_argument("--region", action="append", default=[], help="preset name or name=x,y,w,h (repeatable)")
    ap.add_argument("--heat", help="heat map output PNG")
    a = ap.parse_args()

    here = os.path.dirname(os.path.abspath(__file__))
    root = os.path.abspath(os.path.join(here, "..", ".."))
    ref_path, ref_name = find_ref(a.screen, root)
    out_dir = os.path.join(root, "ui", "target", "diff")
    os.makedirs(out_dir, exist_ok=True)
    actual = a.actual or os.path.join(out_dir, ref_name + ".png")
    if a.shot or not a.actual:
        exe = a.bin or os.path.join(root, "ui", "target", "debug", "ek375-ui" + (".exe" if os.name == "nt" else ""))
        if not os.path.isfile(exe):
            raise SystemExit(f"UI binary not found: {exe} (run `cargo build` in ui/)")
        subprocess.run([exe, "--screenshot", ref_name, actual], check=True, timeout=120)
    ref, act = read_png(ref_path), read_png(actual)

    regions = []
    for spec in a.region or ["rail", "title", "chrome", "panel", "kbd"]:
        if "=" in spec:
            name, v = spec.split("=", 1)
            regions.append((name, [tuple(int(t) for t in v.split(","))]))
        elif spec == "chrome":
            regions.append(("chrome", [PRESETS["rail"], (71, 0, 1129, 60)]))
        elif spec in PRESETS:
            regions.append((spec, [PRESETS[spec]]))
        else:
            raise SystemExit(f"unknown region {spec!r}")
    res, ok, err = compare(ref, act, a.tol, regions)
    heat = a.heat or os.path.splitext(actual)[0] + ".heat.png"
    heatmap(ref, ok, err, a.tol, heat)
    print(f"reference: {ref_path}\nactual:    {actual}\ntolerance: {a.tol}")
    for name, pct in res:
        print(f"  {name:<10} {pct:7.3f}% match")
    print(f"heatmap:   {heat}")


if __name__ == "__main__":
    main()
