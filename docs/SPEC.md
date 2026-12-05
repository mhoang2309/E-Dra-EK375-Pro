# EK375 Pro HID Protocol Specification

Status: protocol of the E-Dra EK375 Pro keyboard as used by its Windows
configuration software (`DeviceDriver.exe`).

This document describes the USB HID protocol as used by the vendor
software. Hex values such as `0x456E40` name routines of that software and are kept as
cross-references.

## 1. Device identity

| Field | Value |
|---|---|
| XML identity | `RKGK890` |
| USB VID | `0x05AC` |
| USB PID | `0x024F` |
| Product name | `Gaming Keyboard` |
| Device type | `1` |
| HID interface class | `HIDClass` |

The driver enumerates HID interfaces with SetupAPI, filters the device class
string to `HIDClass`, opens each interface path with `CreateFileA`, and keeps
the interface whose feature report length is `0x41` (65 bytes). It also expects
an output report length of `0x1001` (4097 bytes) for firmware/LED-image paths.

Relevant functions:

| Address | Purpose |
|---|---|
| `0x458090` | Load `hid.dll` and resolve HID exports dynamically |
| `0x4581A0` | Enumerate HID interfaces, build device list |
| `0x457960` | Match VID/PID/product name against configured device list |
| `0x457570` | High-level open: enumerate, match, open interface, build device object |
| `0x458620` | Low-level open: `CreateFileA`, `HidD_GetPreparsedData`, `HidP_GetCaps`, allocate buffers |
| `0x458010` | Close/free low-level HID object |

Low-level HID object layout (`0x38` bytes, allocated in `0x458620`):

| Offset | Size | Meaning |
|---|---|---|
| `+0x00` | 4 | `HANDLE` from `CreateFileA` |
| `+0x04` | 4 | device index (starts at 1) |
| `+0x08` | 2 | `OutputReportByteLength` |
| `+0x0C` | 4 | `InputReportByteLength` |
| `+0x10` | 2 | `FeatureReportByteLength` |
| `+0x14` | 4 | event handle for overlapped I/O |
| `+0x18` | 4 | reserved |
| `+0x1C` | 4 | reserved |
| `+0x20` | 4 | input buffer (`InputReportByteLength` bytes) |
| `+0x24` | 16 | `OVERLAPPED` |
| `+0x34` | 4 | manual-reset event handle |

## 2. Report framing

### 2.1 Feature reports

All feature reports written by the transport helpers have **report ID `0x00`**.
The helpers zero a 65-byte local buffer, copy up to 64 bytes of caller data to
`buffer + 1`, then call `HidD_SetFeature(handle, buffer, 0x41)`.

Consequences:

- On the wire, byte 0 is always `0x00`.
- The caller's first data byte appears at wire byte 1.
- A command packet is therefore:

```text
wire:  00 04 <opcode> <args...>
       ^  ^  ^
       |  |  +-- command byte
       |  +----- constant command marker 0x04
       +-------- HID report ID
```

`0x04` is **not** the report ID and **not** a length; it is the fixed command
marker. Earlier notes that called it "report ID 4" were incorrect.

### 2.2 Feature data transfers

`0x456E40` (write feature data, optional verify) and `0x4570D0` (bulk feature
write) split arbitrary data into 64-byte chunks:

```text
for each 64-byte chunk:
    report[0] = 0x00
    report[1..64] = chunk
    HidD_SetFeature(handle, report, 0x41)
    Sleep(2)
```

`0x456E40` additionally supports a verify/read step through
`DeviceIoControl`; `0x4570D0` uses a 100 ms overall timeout.

### 2.2a Verified feature write (ground truth, hid.dll proxy capture 2026-12-05)

**Every command the original sends uses `0x456E40(data, 0x41, [this+0x814], [this+0x850], verify=1)`.**
Signature: `(data, len, device_index, sleep_ms, verify)`. `device_index` (`[this+0x814]`) is
the position in the list built by `0x457570`: one entry per enumerated interface matching
VID/PID (and product name) whose `FeatureReportByteLength == 0x41`, i.e. `MI_03` (usage page
`0xFF13`) of the cable keyboard. The interface with `OutputReportByteLength == 0x1001` (`MI_02`)
is kept separately at `+0x28`. There is no `0x0A` device index: in `0x437B20` that value is the
sleep argument. The receiver was not enumerated in the capture.

Sequence per report (`verify=1`):

```text
Sleep(d); HidD_SetFeature(MI_03, 00 <64 bytes>, 65)
Sleep(d); DeviceIoControl(IOCTL_HID_GET_FEATURE 0xB0192, 65)  -> echo, data[3] = 0x01 when accepted
if data[3] == 0xFF: SetFeature again; Sleep(d); GET again
```

Measured with `tools/hidproxy` (logging proxy `hid.dll` + exe IAT hooks): d ≈ 11 ms while the
app runs (≈ 36 ms in the start-up sequence). Time sync captured from the original:

```text
SET 00 04 18 00..          GET 00 04 18 00 01 ..
SET 00 04 28 00 .. 01 ..   GET 00 04 28 00 01 .. 01 ..
SET 00 00 01 5A 1A 0C 05 0B 10 05 .. AA 55   GET (echo of the record)
SET 00 04 02 00..          GET 00 04 02 00 01 ..
```

Payload chunks carry **no** `0x04` marker (raw data at wire byte 1). The `0x02` end GET
sometimes returns extra bytes (`04 02 00 01 03 01`, `04 02 00 01 12 02`).

**Root cause of "writes are ignored":** the Rust transport sent the same bytes to the same
interface but back-to-back (2 ms gap) with no verify GET; the keyboard accepted every
SetFeature at the HID level and did nothing. `HidTransport::write_feature` now performs the
sequence above with d = 10 ms (`src/hid.rs::feature_write_with`); a command report (`04 ..`)
whose final status is not `0x01` is an error.

Writes *without* the verify GET (`Transport::write_feature_unverified`), from the arguments
of every builder's `0x456E40` / `0x4570D0` arguments `(data, len, dev, sleep, verify)`:

| Report | Original | Unverified write |
|---|---|---|
| `0x13` effect record (`0x42D290`) | `0x456E40(rec, 0x41, dev, [0x850], 0)` (captured: no GET) | `Sleep(10)`, SET |
| `0x80` custom selector record (`0x42D7C0`) | `0x456E40(rec, 0x41, dev, [0x850], 0)` | `Sleep(10)`, SET |
| `0x23` table chunks (`0x42D440`) | `0x456E40(tbl, 0x240, ..)`: bulk branch, per chunk SET + `Sleep([0x850])`, up to 10 retries | SET, `Sleep(10)` |
| `0x20` table chunks (`0x427C40`, `0x435870`) | `0x4570D0(tbl, 0x200, dev)`: per chunk SET + `Sleep(2)`, abort after 100 ms | SET, `Sleep(2)` |

All command reports (`04 18`, `04 13`, `04 23`, `04 20`, `04 02`, `04 F0`) are verified.
`0x42D440` ends with `call 0x42D7C0`: every `0x23` upload is followed by the mode `0x80`
selector (row of mode `0x14`, defaults colortype 0, `FF 00 00`, direction 0, 5/5).

Effect list variant: `0x439C9F` picks the 20-entry list (mode = index + 1, LED Off = 0) when
`[this+0x83E] != 0`, else an 18-entry list without Colourful/Spectrum (renumbered 1..=0x11).
The constructor sets `[this+0x83B] = 0x01010001` (`0x413F9D`), so `0x83E = 1`: the 20-entry
list applies (as implemented in `src/lighting.rs`). Start-up capture: the original applies the
stored effect `0B FF 00 00 00 00 00 01 05 03 00 00 00 AA 55` (Rolling, red, random, 5/3,
direction 0), byte-identical to our default Rolling.

### 2.3 Output reports

`0x4571F0` sends 4096-byte payloads:

```text
report[0] = 0x00
report[1..4096] = payload
WriteFile(handle, report, 0x1001)
```

The output report is used for LED/animation bulk data. After writing, the
driver reads one input report.

### 2.4 Input reports

Input reports are 4 bytes:

```text
[0x05, 0xA5, b2, b3]
```

The read worker posts window message `0x445`:

- `wParam = b2`
- `lParam = b3`

The first two bytes are a fixed event marker. The meaning of `b2`/`b3` is still
unknown; likely key/consumer event data.

### 2.5 Low-level transport functions

| Address | Signature / behavior |
|---|---|
| `0x4587C0` | `write_output_report(handle, data, len)`; WriteFile; 4097-byte buffer |
| `0x4588B0` | `read_input_report(handle, timeout=0x12C)`; overlapped ReadFile |
| `0x4589F0` | `HidD_SetFeature(handle, buffer, 0x41)` thunk |
| `0x456E40` | `feature_write(data, len, dev, path?, wait)`; chunks + optional verify; `ret 0x14` |
| `0x4570D0` | `bulk_feature_write(data, len, dev)`; 64-byte chunks; `ret 0xC` |
| `0x4571F0` | `output_write(data, len, dev)`; 4096-byte payload; `ret 8` |
| `0x4572B0` | `feature_read(command, request_len, dev)`; SetFeature then DeviceIoControl IOCTL `0x000B0192`; `ret 0xC` |
| `0x457900` | Resolve low-level device object by device index |
| `0x458A20` | `DeviceIoControl` wrapper |

The global singleton at `[0x596128]` owns HID state; each high-level device
stores its low-level object at `[device + 0x28]`.

## 3. Command lifecycle

A typical write operation is:

```text
feature_write([04, 18, 0...])          ; begin transaction
feature_write(<payload chunks>)        ; command-specific data
feature_write([04, 02, 0...])          ; commit
feature_write([04, F0, 0...])          ; finalize (some commands)
```

Some commands do not use `0x18`/`0x02`/`0xF0`; see the command table.

## 4. Command table

All opcodes are wire byte 2 (caller byte 1). Unless noted, the command report is
65 bytes with all unused bytes zero.

| Opcode | Direction | Meaning | Payload / notes |
|---|---|---|---|
| `0x02` | write | Commit / end transaction | No arguments |
| `0x11` | write | Upload base-layer key map | `byte[8]=9`; then `0x2B6` bytes of key table; then `0x02`, `0xF0` |
| `0x13` | write | Lighting effect configuration | `byte[8]=1`; then 64-byte effect data report; then `0x02`, `0xF0` |
| `0x15` | write | LCD data transfer | `byte[8]=chunk_count`; then LCD data; then `0x02` |
| `0x17` | write | System settings | `byte[2]=flag`, `byte[8]=1`; then 64-byte settings report; then `0x02` |
| `0x18` | write | Begin transaction | No arguments |
| `0x19` | write | Begin LCD update | No arguments |
| `0x20` | write | Upload per-key RGB table | `byte[8]=3` or `8`; data length `0x200` or `0xC0`; then `0x02` |
| `0x23` | write | Upload custom-light color table | `byte[8]=3` or `9`; data length `0x240` or `0xC0`; then `0x02`, `0xF0` |
| `0x27` | write | Upload FN-layer key map | `byte[8]=9`; then `0x2AC` bytes of key table; then `0x02`, `0xF0` |
| `0x28` | write | Time/date sync | `byte[8]=1`; then 64-byte time report; then `0x02` |
| `0x72` | write | Upload LED animation | `byte[2]=frame_count`, `byte[9..10]=chunk_count`; then 4096-byte output chunks; then `0x02` |
| `0xF0` | write | Finalize | No arguments |
| `0xF5` | read | Read per-key colors | `byte[8]=3` or `9`; response is 9 × 64 bytes |

## 5. Command details

### 5.1 `0x18` / `0x02` / `0xF0`

Empty 65-byte feature reports:

```text
00 04 18 00 ... 00
00 04 02 00 ... 00
00 04 F0 00 ... 00
```

`0x18` opens an update window, `0x02` commits, `0xF0` finalizes. Some commands
omit `0xF0`.

### 5.2 `0x11` — base key map

Implementation: `0x416400` (function start), actual send loop at `0x416750`.

```text
00 04 11 00 00 00 00 00 09 00 ...   ; byte 8 = 9
<0x2B6 bytes key table, 64-byte chunks>
00 04 02 ...
00 04 F0 ...
```

Key table source buffer is `0x30C` bytes, zeroed before filling. The driver
sends only `0x2B6` bytes of it. Observed marker `0x55AA` at table offset
`0x23E`.

Key entry layout is 4 bytes, indexed by key slot:

| Byte | Meaning |
|---|---|
| `+0` | action type |
| `+1` | parameter low |
| `+2` | parameter high |
| `+3` | extra / modifier |

Entry action types:

| Type | Meaning (observed) |
|---|---|
| `1` | Keyboard key; bytes `+1..+2` hold a 16-bit key code |
| `2` | Mouse/system action; bytes `+1..+2` hold a 16-bit code (e.g. `0x0708`, `0x0808`, `0x2B04`) |
| `3` | Consumer/system key; byte `+1` holds a code (`0xCD`, `0xB7`, `0xB6`, `0xB5`, `0xE9`, `0xEA`, `0xE2`) |
| `5` | Hotkey/compound action; byte `+1` = `2` or `3`, byte `+2` = subtype |
| `6` | Macro playback; byte `+1` holds macro slot index |
| `7` | Extended action; bytes `+1..+3` hold parameters |

The table trailer and the meaning of the final `0x78` bytes are not yet
documented. The exact conversion from XML macro item types is in
section 6.

### 5.3 `0x27` — FN-layer key map

Implementation: `0x416F30`.

```text
00 04 27 00 00 00 00 00 09 00 ...   ; byte 8 = 9
<0x2AC bytes key table, 64-byte chunks>
00 04 02 ...
00 04 F0 ...
```

Same 4-byte key entry format as `0x11`. Marker `0x55AA` at table offset
`0x23E`. The FN table is `0x2AC` bytes, i.e. 10 bytes shorter than the base
table.

### 5.4 `0x13` — lighting effect configuration

Implementation: `0x42D290` and `0x42D7C0`.

```text
00 04 13 00 00 00 00 00 01 00 ...   ; byte 8 = 1
<64-byte effect data>
00 04 02 ...
00 04 F0 ...
```

Effect data record (64 bytes after report ID):

| Offset | Meaning |
|---|---|
| `0` | effect/mode id (e.g. `0x01`, `0x80`) |
| `1..7` | effect parameters |
| `8..13` | zero in observed packets |
| `14..15` | `0x55AA` marker |

`0x42D7C0` is a variant with `byte[0]=0x80`, `byte[9..10]=0x0505`, and
parameters at `1..3` and `4`; it is called after `0x23` to select the custom
effect.

The meaning of each parameter depends on the effect id. Not yet fully mapped.

### 5.5 `0x23` — custom-light color table

Implementation: `0x42D440`.

```text
00 04 23 00 00 00 00 00 <3|9> ...   ; byte 8 = 3 or 9
<0x240 or 0xC0 bytes color table>
00 04 02 ...
00 04 F0 ...
```

Full-size variant (`[device+0x83E] != 0`): 4-byte color entries
`[index, R, G, B]`, data length `0x240`, marker `0x55AA` at offset `0x23E`.

Small variant: one byte per key, data length `0xC0`, marker at offset `0xBE`.

After the commit, the driver calls `0x42D7C0` to select the custom effect.

### 5.6 `0x20` — per-key RGB table

Implementation: `0x4357C0` and `0x427C40`.

```text
00 04 20 ... 00 <3|8> ...           ; byte 8 = 3 or 8
<0x200 or 0xC0 bytes RGB table, 64-byte chunks via 0x4570D0>
00 04 02 ...
```

The driver builds the table from the per-key lighting list and sends it with
`0x4570D0` (report ID 0, 64-byte chunks). `0x200` bytes for the full variant,
`0xC0` for the small variant. `0x4357C0` also reads key records from
`0x56BC80..0x56BD0A` and `0x596440..0x59649C`.

### 5.7 `0x72` — LED animation upload

Implementation: `0x4237A0`.

Command header (before report-ID shift):

```text
byte 0..1 : 04 72
byte 2    : frame_count
byte 3..8 : 0
byte 9    : chunk_count high byte
byte 10   : chunk_count low byte
byte 11..63: 0
```

`chunk_count = ceil((frame_count * 0x7800 + 0x100) / 0x1000)`.

Data payload:

```text
+0x000 : 0x100-byte frame header
         byte 0 = frame count
         byte 1..frame_count = per-frame delay
+0x100 : frame 0, 0x7800 bytes RGB565, 160 x 96 pixels
+0x7900: frame 1, ...
```

The data is sent in 4096-byte output reports via `0x4571F0` (report ID 0 +
4096 payload). After all chunks, send `0x02`.

### 5.8 `0x19` / `0x15` — LCD content

Implementation: `0x42F9A0`.

```text
00 04 19 ...                        ; begin LCD update
00 04 15 ... 00 <chunk_count> ...   ; byte 8 = chunk count
<LCD data, 64-byte chunks>
00 04 02 ...
```

The driver builds a `0xE00`-byte LCD bitmap/glyph buffer from text lines, using
Unicode-to-font lookup at `0x4598B0`. The exact glyph packing and the extra
padding around the `0x55AA` marker are not yet documented.

### 5.9 `0x17` — system settings

Implementation: `0x436B20`.

```text
00 04 17 00 <flag> ... 00 01 ...    ; byte 2 = flag, byte 8 = 1
<64-byte settings data>
00 04 02 ...
```

Full sequence (`0x436B20`, buffer base `ebp-0x58`; all with device index
`[this+0x850]`): `04 18` begin; `04 17` with **byte 2 = `[this+0x818]`** and byte 8 = 1; the 64-byte
settings record; `04 02` commit. No `0xF0`. Called from the dialog message handler (case 7) and
after every game-mode/Alt+Tab/Alt+F4/Win check-box click (`0x436ACE`).

Settings data record (**corrected**: the earlier "GetKeyState lock-key" reading was wrong; the
bytes are dialog control states, `CCheckButton::GetCheck` = IAT `0x557960`):

| Offset | Meaning | Source |
|---|---|---|
| `0` | 0 | |
| `1` | game mode on | check `[this+0x4273c]` (config key `gamemode`) |
| `2` | Alt+Tab disabled | check `[+0x42740]` (`disable_alttab`); 0 unless game mode on |
| `3` | Alt+F4 disabled | check `[+0x42744]` (`disable_altf4`); 0 unless game mode on |
| `4` | Windows key disabled | check `[+0x42748]` (`disable_win`); 0 unless game mode on |
| `5` | `KeyLayerButton` checked | `[+0x42398]`, `KeyLayerButton::GetCheck` (not on the settings screen) |
| `6` | `sleep_light` value | `_wtoi` of the stored setting `sleep_light` (config lookup `0x401BE0`) |
| `7` | 0 | |
| `8` | response time | `MComboBox::GetCurData` of `[+0x42708]`; items added with data 1..5 (`0x43FFD1..0x440032`), initial `SetCurSel(2)` |
| `9..61` | zero | |
| `62..63` | `0x55AA` marker | |

Order evidence for the four check boxes: creation `0x44064F/0x44070A/0x4407C5/0x440860`, and the
config load at `0x436900..0x436AC0` sets them from `gamemode`, `disable_alttab`, `disable_altf4`,
`disable_win` in that order; when game mode is off the other three are cleared and disabled.

Rust: `SystemSettings::data` / `Device::apply_system_settings` (exact bytes unit-tested).
**Unresolved, so `0x17` is dry-run only** (`live::SYSTEM_SETTINGS_REAL_SEND`): byte 5 and byte 6
(state outside the settings screen), the command flag `[this+0x818]` (0 assumed).

### 5.10 `0x28` — time/date sync

Implementation: `0x437B20`.

```text
00 04 18 ...                        ; begin (device index 0x0A)
00 04 28 ... 00 01 ...              ; byte 8 = 1
<64-byte time data>
00 04 02 ...                        ; commit, no 0xF0
```

Time data record (**corrected** against `0x437B20`, buffer base `ebp-0x48`; the previous table was
shifted by one byte and used `year / 2000`; the code does `div 0x7D0` and stores the *remainder*):

| Offset | Meaning |
|---|---|
| `0` | 0 |
| `1` | `LCDViewList::GetCurSel() + 1` (selected LCD view; 0 if none; the UI sends 1) |
| `2` | `0x5A` |
| `3` | `year % 2000` |
| `4` | month |
| `5` | day |
| `6` | hour |
| `7` | minute |
| `8` | second (`wDayOfWeek` unused) |
| `9..61` | zero |
| `62..63` | `0x55AA` marker |

Rust: `TimeFields::data` / `Device::sync_time`. The original also sends it once after connecting.
The time is obtained with the Windows local-time API (`GetLocalTime`) and packed as above.
The `0x0A` this function passes to `0x456E40` is the **sleep** argument (10 ms), not a device
index; the target is the same `MI_03` feature interface as every other command (verified by
capture, see 2.2a). CLI: `ek375-cli sync-time [HH:MM]`.

### 5.11 `0xF5` — read per-key colors

Implementation: `0x42D960`.

```text
00 04 F5 ... 00 <3|9> ...           ; byte 8 = 3 or 9
```

`0x4572B0(buf, variant, device)`:

1. `SetFeature` of the 65-byte request (`00 04 F5 .. byte[8]=3|9`).
2. **One status GET** (IOCTL `0x000B0192`, retried up to 10 times, 10 ms apart).
   It returns an echo of the request header (`04 F5 00 01 ...`, `data[3] == 1`
   means "data ready"). This chunk is **not** payload; the original discards it.
3. **Always 9** GET chunks of 64 bytes (3 ms apart, max 360 ms each), copied
   back-to-back into the 576-byte buffer. The variant does not change the chunk count.

The earlier implementation treated the status echo as payload chunk 0, which is
why records 0..2 looked like the request.

End of read (`0x42DB25` -> `0x456E40` with verify=1; implemented in
`hid::feature_read_with`): `Sleep(d)`, SetFeature `00 04 02 00 ..`, `Sleep(d)`, GET;
if `data[3] == 0xFF` SetFeature the same report once more, `Sleep(d)`, GET; success
needs `data[3] == 1`. `d` is `[this+0x850]` (not recovered; 5 ms used). With this
terminator the cable keyboard sustained 17.0 reads/s (57-60 ms per read, 170 reads in
10 s, 0 errors), versus 0.5 reads/s without it.

Hardware findings (cable keyboard, 2026-12-04): the status chunk is
`04 F5 00 01 ...` when ready and `04 F5 00 FF ...` when the device is not ready.
The original waits `Sleep(3)` before and `Sleep(10)` after the SetFeature and does
not poll; it then sends `0x02` (end of transaction) after every read. Without that
`0x02` the status stays `FF` for about 2 s after a read (measured: 5 successful
reads in 10 s, 0.5 reads/s). In the payload byte 0 of record `i` is `i` itself
(`payload[4*i] == i`, 16 records per chunk, record 0 is `00 xx xx xx`), so bytes
1..3 are the colour triple. The values change over time (live effect output, 47 to
68 of 81 keys differ between consecutive reads), i.e. `0xF5` returns the live state.

Full-size response (variant 9): the record for a key is the 4 bytes at
`payload[light_index * 4]` where `light_index` is `PhysicalKey::index` in
`src/keymap.rs` (1..121 with gaps, record 0 unused). `0x42D960` builds the key
colour `dword = b3<<16 | b2<<8 | b1` (`record+1..+3`) and stores it at key item
`+0x30`, the same location from which `0x20` uploads `[index, +0x30, +0x31, +0x32]`
(**Inferred**: `record = [?][R][G][B]`; the older note said B,G,R and is
unverified; byte 0 is ignored by the original). Variant 3: one byte per key at
`payload[light_index]`, `g = v*255 >> 8`, shown as grey.

Implemented as `ek375::device::decode_key_colors`. After reading the original
sends `0x02` (commit).

## 6. Key-action encoding

`0x416400` converts each configured action record (`+0x18` = type,
`+0x1C` = subtype, `+0x20`/`+0x24` = parameters) into a 4-byte entry.
The entry is `[action_type, param_lo, param_hi, extra]`.

| Record type | Entry bytes | Notes |
|---|---|---|
| `1` | `05 03 00 00` | Later adjusted by `0x41BD50` using the key name |
| `2` | `02 ... ... ...` | Subtype `F1`/`F2`/`F3`: byte 2 = first char, byte 3 = subtype; `D3`: byte 2 = `0xD3`; subtypes `E0..E7`: byte 1/2 = resolved codes |
| `3` | `06 <slot> <b20> <b24>` | Macro slot; `slot` is the index in the macro list |
| `4` | none | Ignored |
| `5` | `01 <lo> <hi> 00` | Keyboard key; subtype mapping below |
| `6` | `03 <code> 00 00` | Consumer/system key; subtype mapping below |
| `7` | `02 <lo> <hi> 00` | Mouse/system action; subtype mapping below |
| `8..11` | `05 02 <subtype> 00` | Hotkey/compound action |
| `12` | `03 <b0> <b1> 00` | `0x415090` resolves the two parameter bytes |
| `13` | `07 <b1C> <b20> <b24>` | Extended action |

Type `5` (keyboard) subtype mapping, stored at entry `+1`:

| Subtype | Word | Entry |
|---|---|---|
| `1` | `0x0101` | `01 01 01 00` |
| `2` | `0x0401` | `01 01 04 00` |
| `3` | `0x0201` | `01 01 02 00` |
| `4` | `0x0301` | `01 01 03 00` |
| `5` | `0x0103` | `01 03 01 00` |
| `6` | `0x03FF` | `01 FF 03 00` |
| `7` | `0x0108` | `01 08 01 00` |
| `8` | `0x1001` | `01 01 10 00` |

Type `6` (consumer) subtype mapping, stored at entry `+1`:

| Subtype | Code |
|---|---|
| `1` | `0xCD` |
| `2` | `0xB7` |
| `3` | `0xB6` |
| `4` | `0xB5` |
| `5` | `0xE9` |
| `6` | `0xEA` |
| `7` | `0xE2` |

Type `7` (mouse/system) subtype mapping, stored at entry `+1`:

| Subtype | Word | Entry |
|---|---|---|
| `1` | `0x0708` | `02 08 07 00` |
| `2` | `0x0808` | `02 08 08 00` |
| `3` | `0x0F08` | `02 08 0F 00` |
| `4` | `0x1A01` | `02 01 1A 00` |
| `5` | `0x2B04` | `02 04 2B 00` |
| `6` | `0x0601` | `02 01 06 00` |
| `7` | `0x1901` | `02 01 19 00` |
| `8` | `0x1B01` | `02 01 1B 00` |
| `0xA` | `0x0202` at entry `+0` | `02 02 00 00` |
| `0xB` | `0x0102` at entry `+0` | `02 01 00 00` |

`0x2B04` is a type-7 subtype-5 value, not a command opcode. The `0x23`
command's `0x240` table and the `0x20` command's `0x200` table are separate
color tables; neither shares this key-action encoding.

## 7. Rust implementation plan

Recommended crate: `hidapi`.

```rust
const VID: u16 = 0x05AC;
const PID: u16 = 0x024F;
const FEATURE_LEN: usize = 65;
const OUTPUT_LEN: usize = 4097;
const CMD_MARKER: u8 = 0x04;
```

Device selection:

Measured on hardware (Windows, VID `0x05AC` PID `0x024F`): the channels are
spread over **separate HID interfaces**, not one interface with both a 65-byte
feature report and a 4097-byte output report. The transport opens one handle
per channel, selected by interface number and usage page:

| Channel | Interface | Usage page | Input | Output | Feature |
|---|---|---|---|---|---|
| Feature / command | `MI_03` | `0xFF13` | 65 | 65 | 65 |
| Big output payload | `MI_02` | `0xFF68` | 65 | 4097 | 0 |
| Input events | `MI_01` (`COL05`) | `0xFFFF` | 4 | – | – |

Device selection:

1. Enumerate HID interfaces and keep the VID/PID match.
2. Commands and feature data (`send_feature_report` / `get_feature_report`):
   open usage page `0xFF13`, interface 3.
3. `write_output` (4097-byte reports): open usage page `0xFF68`, interface 2.
4. `read_input` (4-byte events): open usage page `0xFFFF`, interface 1.

Each handle is independent; a channel that cannot be opened only disables the
operations that need it. The `ek375::hid::HidTransport` type implements this.

Transport:

```rust
fn feature_write(dev: &HidDevice, data: &[u8]) -> Result<()> {
    for chunk in data.chunks(64) {
        let mut report = [0u8; 65];
        report[1..1 + chunk.len()].copy_from_slice(chunk);
        dev.send_feature_report(&report)?;
        std::thread::sleep(Duration::from_millis(2));
    }
    Ok(())
}

fn command(dev: &HidDevice, opcode: u8, args: &[u8]) -> Result<()> {
    let mut buf = [0u8; 64];
    buf[0] = CMD_MARKER;
    buf[1] = opcode;
    buf[2..2 + args.len()].copy_from_slice(args);
    feature_write(dev, &buf)
}

fn output_write(dev: &HidDevice, payload: &[u8]) -> Result<()> {
    let mut report = vec![0u8; 4097];
    report[1..1 + payload.len()].copy_from_slice(payload);
    dev.write(&report)?;
    Ok(())
}
```

Note: `hidapi` on Windows passes the buffer to `HidD_SetFeature` / `WriteFile`
unchanged, so byte 0 must be the report ID (`0x00`).

## 8. Open questions

1. Exact `0x11`/`0x27` key-table trailer and entry count.
2. Complete action-type code table (keyboard, mouse, consumer, macro, hotkey).
3. `0x13` effect parameter layout per effect id.
4. `0x17` system-settings flag semantics.
5. `0x19`/`0x15` LCD glyph/bitmap packing.
6. `0x4572B0` IOCTL `0x000B0192` response status and retry semantics.
7. Device-variant flag `[device+0x83E]`: values select 3/8/9 and `0x200`/
   `0xC0`/`0x240` payload sizes.
8. Input report `b2`/`b3` event encoding.

## 9. Address map

| Address | Function |
|---|---|
| `0x416400` | Build/send base key map (`0x11`) |
| `0x416F30` | Build/send FN key map (`0x27`) |
| `0x4237A0` | LED animation upload (`0x72`) |
| `0x427C40` | Per-key RGB upload (`0x20`) |
| `0x42D290` | Lighting effect config (`0x13`) |
| `0x42D440` | Custom-light table (`0x23`) |
| `0x42D7C0` | Custom effect selector (`0x13` variant) |
| `0x42D960` | Read per-key colors (`0xF5`) |
| `0x42F9A0` | LCD update (`0x19`/`0x15`) |
| `0x4357C0` | Per-key RGB upload (`0x20`) |
| `0x436B20` | System settings (`0x17`) |
| `0x437B20` | Time sync (`0x28`) |
| `0x433520` | Higher-level device controller caller |
| `0x436EC0` | Central device method: opens device and calls `0x4237A0`, `0x42D960`, `0x457570` |
| `0x450B50` | Alternate open path (possibly firmware/port enumeration) |
| `0x457570` | High-level open |
| `0x4581A0` | HID enumeration |
| `0x458620` | Low-level open |
| `0x456E40` | Feature write with optional verify |
| `0x4570D0` | Bulk feature write |
| `0x4571F0` | Output report write |
| `0x4572B0` | Feature read via IOCTL `0x000B0192` |
| `0x4587C0` | WriteFile wrapper |
| `0x4588B0` | ReadFile input report |
| `0x4589F0` | SetFeature wrapper |
| `0x458A20` | DeviceIoControl wrapper |
| `0x449460` | 4-byte input read worker |
| `0x448C10` | Input read thread |

### 5.12 `0x11` / `0x27` key maps, layout and encoding (resolves open question 1)

Rust: `ek375::keymap_table` (tables, sequence, profiles), `ek375::keymap::KeyAction` (entries),
UI `ui/src/screens/customkey.rs`, hook `device_hook_keymap.rs`, `DeviceCmd::KeyMap`.

Builders `0x416400` (record to entry conversion; send loop `0x416750`) and `0x416F30`:

* Buffer `[ebp-0x360]`, `0x30C` bytes, zeroed (`0x4167DF`). Entry of a record = 4 bytes at
  `key_index * 4`, `key_index` from the name map built from `KeyboardLayout.xml` (`0x41A3C0`
  lookup; fallback `0x458AB0`). Entries 0..=142 precede the marker.
* Marker: `mov word [ebp-0x122], 0x55AA` (`0x4169FB`, `0x417688`) = bytes `AA 55` at table
  offset `0x23E` (`0x360 - 0x122`). Sent length: `0x2B6` (`push 0x2B6`, `0x416A10`) for `0x11`,
  `0x2AC` (`push 0x2AC`, `0x417697`) for `0x27`; the rest of the buffer is never sent.
* Records of type 0 and 4 write nothing. The configuration comes from the SQLite table
  `t_key_data(profile, keyvalue, fnlayer, ...)`; the default configuration has no rows, so the
  default table is all zero plus the marker (an all-zero entry = no override). The Fn builder
  skips keys in the `fnlayer_disable` map (none in `KeyboardLayout.xml`).
* Sequence per layer (each its own transaction): `04 18`; `04 11|27` with data `byte[8] = 9`
  (`mov byte [ebp-0x4c], 9`); table in 64-byte chunks (11 reports, last one zero padded);
  `04 02`; `04 F0`.

Entry conversion (as implemented; supersedes the guessed names in section 6):

| Record type | Entry | Source |
|---|---|---|
| 2 normal key (`+0x1C` code, `+0x20` modifier) | `02 conv(mod) conv(code) 00`; modifier key alone: `02 conv(code) 00 00` | `0x416A8E..0x416AEC`; `conv` = `0x459EC0` (HID `E0..E7` -> `1 << (x-E0)`, else unchanged) |
| 5 mouse | `01` + word | words `0x101 0x401 0x201 0x301 0x103 0xFF03 0x801 0x1001` stored little-endian at `+1` |
| 6 consumer | `03 code 00 00` | `CD B7 B6 B5 E9 EA E2` |
| 7 shortcut | `02` + word | words `0x708 0x808 0xF08 0x1A01 0x2B04 0x601 0x1901 0x1B01` (= Win+D, Win+E, Win+L, Ctrl+W, Alt+Tab, Ctrl+C/V/X: modifier mask, key) |
| 12 consumer usage | `03 lo hi 00` | `0x415090`, codes 500..517 (jump table `0x415238`): `0194 0192 018A 0183 CD B7 B6 B5 E9 EA E2 0223 0227 0226 0224 0225 022A 0221` = the 18 function icons |

Corrections to section 6: the type 5 words 6 and 7 are `0xFF03` and `0x0801` (entries
`01 03 FF 00` wheel down, `01 01 08 00` button 4), not `0x03FF`/`0x0108`; `ek375::keymap` was fixed.
Type 1 writes `05 03 00 00` (not used by the UI).

Left UI-only / unsent: the Momentary / Toggle Fn links (record types 8..11 and the Fn key record
are not tied to those labels with confidence); F1-F3/D3 custom records and macro slots are not
created by the UI. The unconfigured table (all zero) is exactly the original default; real
writes stay behind `EK375_DRY_RUN`.

### 5.7a `0x72` TFT boot-animation upload (verified rebuild, `src/lcd.rs`)

Verified against `DeviceDriver.exe` `0x4237A0` and `mui.dll` (`GetImageRGB565Data` `0x1004E8F0`,
`GetImageRect` `0x1004FAB0`). This corrects 5.7 above:

* Sequence: feature `04 18`; feature `04 72`; `chunk_count` output reports (report id 0 + 4096 bytes,
  `0x4571F0`, MI_02); feature `04 02`. No `0xF0`. Feature reports use `0x456E40` with Sleep(1 ms).
* `04 72` header (buffer byte index = SPEC "byte[n]"): byte 2 = `LCDViewList::GetCurSel() + 1`
  (IAT `0x557864`; NOT the frame count), byte 8 = chunk count low, byte 9 = chunk count high.
  `chunk_count = ceil((n * 0x7800 + 0x100) / 4096)`, `n = min(frames, 255)` (`0x423800`).
* Stream: `n * 0x7800 + 0x1100` bytes pre-filled `0xFF`; byte 0 = n; byte `1 + i` = delay of frame
  `i`; frame `i` at `0x100 + i * 0x7800`; chunk `k` = stream bytes `k * 4096 ..`.
* Pixels: 160 x 96, top-down, `(R&F8)<<8 | (G&FC)<<3 | B>>3` stored low byte first (little-endian
  RGB565). The source image is drawn centred, aspect preserved, into the 160 x 96 rect: larger
  images scale to fit (both sides larger: width fit when `w/h > 1.69`, else height fit), smaller
  images keep their size; the rest is black.
* Delay byte: `v = delay_time / 2`; byte = `v` if `v > 1` else 1 (`0x423A19..0x423A34`).
  `delay_time` = `t_ledframe_data.delay_time` (record `+0xC`), UI range 30..500 ms (string 807), so
  the unit is 2 ms. This unit is INFERRED (range fits a byte); hence `0x72` is forced to dry-run
  (`live::LCD_UPLOAD_REAL_SEND = false`).
* Progress: after chunk `i`, `SetProgress(100 * i / chunk_count)` (`0x423CE1`).
* Buttons (screen 05): "Tải lên bàn phím" (string 821/848 "Save data and upload boot animation")
  = this upload of the selected view; "Mới"/"Nhập" create / import a view (GIF decode, no device I/O);
  "Lưu GIF" persists the edit locally, "Xuất GIF" exports it. None of these write to the keyboard.
* `0x19`/`0x15` (`0x42F9A0`): glyph packing still unresolved, not implemented. The editor's text
  overlay is drawn into the frame pixels by the host (`ImageView::AddText`), so the upload does not
  use it; the Văn bản / Cỡ chữ controls stay UI-only here (placement/font not recovered).


### 5.14 Music rhythm lighting (screen 08, `src/music.rs`, `ui/src/screens/music_audio.rs`)

Host-computed frames sent with `0x20` (same builder path as 5.6, `crate::perkey`); no new command.

* Audio object embedded at `this+0x91C` (`0x463060` init, `0x463940` starts thread `0x464450`). Source:
  WASAPI loopback of the default render device (`"Default Loopback Device"` `0x576E00`,
  `IAudioCaptureClient::GetBuffer` = vtable `+0xC` at `0x4633A4`; float samples). Implemented with cpal's WASAPI host.
* Thread period `Sleep(0xF)` = 15 ms (`0x464978`), idle `0x1F4`. Analysis `0x463320`: spectrum x `0x414/100` (0.8) decay;
  every 4 floats (2 stereo frames) -> `sum*0.25*2*gain` pushed twice into a 512-float ring (`0x597278`);
  Hann-type window table `0x404C4` over the first 256 floats (`0x462260`); FFT `0x462320`; weight `0x596D28`
  (`0.04 + i/256*0.5`); `m = sqrt(re²+im²)`; `v = min(1, log10(1.1 m)*0.5 + 0.9 m)` (`0x576ECC/EB4/EB8`,
  `_libm_sse2_log10_precise`); 64 bins x 4 columns, `spec = max(spec, v)`; box smoothing radius 8 (`0x408=1`, `0x40C=8`);
  display easing factor `[0x40450]` = 1.0 (no easing).
* `gain = amplitude slider * 10` (`0x436410`: `[this+0xD20] = pos*10` = `obj+0x404`, default `0x10E`).
  "Biên độ" = that slider; "Độ sáng nền" = `[this+0x40D4C]` (= `obj+0x40430`, 0..100) -> background image brightness
  `int(pct*2.55)`; foreground image always 100 %. Combos: `[0x40D70]` (= `obj+0x40454`, visualisation) and
  `[0x40D50]` (= `obj+0x40434`, background) are the `GetCurSel` index = mode of the `0x4640C0` switch (21 cases,
  table `0x4643FC`).
* Modes: 0..8 solid COLORREF (`0`, white, red, orange `0x40FF`, yellow, green, cyan, blue, purple `0xFF0040`) = strings
  670..678 (`mode = string id - 670`); 9..14 vertical palette gradients (`0x463A90`: 9 green/yellow/red = string 679,
  10 green/white/red, 11 blue/cyan/white, 12 red/white/blue, 13 rainbow, 14 reversed rainbow); 15 rainbow across columns
  scrolling with the phase (`0x463CA0`); 16 HSV, columns counted down (`0x463E10`); 17/18 hue wheel around a centre
  (`0x463EB0`, radius `0x20`/`0x40`); 19 solid HSV hue = phase; 20 solid sine colour (`0x463FA0`). Phase `+= 500/100`
  per tick, reset at 360 (`0x404BC`). All 21 are implemented. UI items map by string id (685 Rainbow = 15, 686 Rainbow
  Reverse = 16, 687 Chromatography = 17, 688 Spectrum Cycle = 18, 670..673 = 0..3): **Inferred** from the colour names
  matching cases 0..8 exactly; the exe default `obj+0x40454 = 0xF` is the saved-profile index, not verified.
* Frame (`0x464450`): 256x64 image, pixel = foreground when `spec[col] > (64-row)*0.015625`, else background. Keys
  (`0x435870`/`0x4357C0`): grid `0x56BC80` (6x23 HID codes), sample row `2+10r+5` = 7,17..57, column `11c`.
  Upload only when a key is non-black (`0x435950`); the rebuild also sends one dark frame when the last lit frame ends.
* Not recovered: absolute FFT scale (`0x462320` normalisation; `FFT_NORM = 1/256` is a calibration), packed output order
  (assumed re, im per bin), the silence-fade flags `0x40438/0x40439/0x418C7` (all default 0 = not used), smoothing modes
  other than the default, window types 2/3.
* **Added by the rebuild (not in the original):** modes 21 custom colour, 22 custom gradient (user's low/mid/high
  colours, smooth vertical), 23 colour by loudness (whole bar green -> yellow -> red by its level), 24 peak hold
  (spectrum-cycle bars, white cap on the highest key row reached, held 30 frames then falling 0.015 per frame),
  25 bass pulse (whole keyboard blends from the background to a slowly turning hue by the mean of the lowest
  48 columns); a speed slider (phase step = speed/100, 50 % = the original's fixed 500); both lists offer every
  mode (original entries first) and the choices are saved in `%APPDATA%\ek375\music.json`. Each user colour
  is a `ColorSpec`: one colour, random colours (one vivid hue per key column, fading to a new set every
  120 frames at the default speed, xorshift32 with a fixed seed) or a rainbow across the columns that scrolls
  with the phase; gradient stops may mix the three kinds. Still host-computed
  `0x20` frames: nothing new is sent to the keyboard.
* Rate: the original calls the frame at its 15 ms tick; the rebuild computes at 15 ms and queues `Action::Live`
  requests at most every 150 ms (`live.rs` coalesces/throttles; faster rate not verified for the real device).

### 5.15 Macros: `0x19` / `0x15` upload (screen 03, `src/macros.rs`, `ui/src/screens/device_hook_macro.rs`)

**Correction of 5.8:** `0x42F9A0` is not an LCD routine. It is the macro upload: it calls the macro list
(`0x403A40`, `SELECT * FROM t_macro_data`) and the record loader (`0x403F20`,
`SELECT * FROM t_macrorecord WHERE macro_id = ? ORDER BY record_index`), and its only caller is the
macro-save handler `0x432DD0` (which stores the records with `0x403CC0` first). There is no other
macro command: every caller of the feature write `0x456E40` (`0x416400 0x416F30 0x4237A0 0x427C40
0x42D290 0x42D440 0x42D7C0 0x42D960 0x42F9A0 0x4357C0 0x436B20 0x437B20`) and of `0x4570D0` /
`0x4571F0` is accounted for. `SendInput` (`0x447D00`/`0x447E90`) only types the "Send Text" action; macros are
played by the keyboard from the uploaded table.

Storage of the original: SQLite `t_macro_data(macro_id, play_times, delay_type, delay_time, name)` and
`t_macrorecord(macro_id, type, record_index, desc, value)`. Record types (recorder `0x4300A0`,
`0x430350..0x4303A4`): `1` delay (value ms), `2` key down, `3` key up (value = Windows VK), `4` mouse
down, `5` mouse up (value 1 left, 2 middle, 3 right). Recorder: delay mode 1 = "record delay"
(`GetTickCount` difference, clamped to `0x7918` = 31000 ms, none before the first event), mode 3 = fixed
delay, otherwise none; recording stops when the table is full (strings 560..562).

Table built in a `0xE00`-byte zeroed stack buffer (`sub esp, 0xEA4`, buffer `[ebp-0xE54]`):

| Offset | Content |
|---|---|
| `0x000..0x190` | 100 index dwords, `slot*4`: macro offset as 16-bit LE + `00 00` (`0x42FB69`); `FF FF FF FF` for a macro without records (`0x42FE06`); unused slots 0 |
| `offset` | `u16` LE event count (`0x42FDD5`), 6 zero bytes, then the events; next macro at `offset + 8 + 4*count` |
| event (4 bytes) | `[lo, hi, code, flags]` (`0x42FC17..0x42FD4F`) |

Events: key down `00 00 hid B0`, key up `00 00 hid 30` (`hid = 0x4598B0(VK)`, full table in `ek375::macros::vk_to_hid`,
85 entries + ranges, checked against the vendor table), mouse down `00 00 btn 90`, mouse up `00 00 btn 10`
(`btn` 1 left, 4 middle, 2 right: record value 1/2/3), delay `lo hi 00 50`. Between two non-delay events
without a delay record the builder inserts `0A 00 00 50` (10 ms, `0x42FC47..0x42FC92`; never before the
first event, never next to a recorded delay). The delay unit (ms) follows the recorder (`GetTickCount`
difference) and the 10 default; the keyboard side is not observable.

Tail: `used` = end of the last macro (at least `0x190`); `n = ceil(used / 64) + 1` (`0x42FEC2..0x42FEE2`);
`AA 55` at `n*64 - 2` (`mov word [ebp+edi-0xE56], 0x55AA`, `0x42FF07`); `(n + 1) * 64` bytes are sent
(`push edi+0x40`, `0x42FF2B`); an empty table is `n = 8`, 9 chunks. Limits used by the rebuild: 100
macros (index table), `used <= 54*64 = 3456` (the original has no bound check on the event writes, only
on the automatic delays against `0xE00`; the rebuild bounds `(n+1)*64` by the buffer). The original also
skips the whole upload when `(count + 2*len)*4 - 0xA8C > 0` (`0x42F9FC`, both operands are UI objects not
recovered); not reproduced.

Sequence (no `0x18`, no `0xF0`): `04 19`; `04 15` with `data[8] = n`; `Sleep(0x1E)`; table in 64-byte
chunks; `Sleep(0x1E)`; `04 02`. Dry-run of macro `A` (down, up) in slot 0, `cargo test macro_upload_dry_run`:

```text
dry-run feature: 00 04 19 00 (+61 zero bytes)
dry-run feature: 00 04 15 00 00 00 00 00 00 08 (+55 zero bytes)
dry-run feature: 00 90 01 00 (+61 zero bytes)                 ; index: slot 0 -> offset 0x190
... zero chunks 1..5, chunk 6 (0-based): 03 00 | 6 zero | 00 00 04 B0 | 0A 00 00 50 | 00 00 04 30 at 0x190
dry-run feature: 00 ... 00 AA 55                              ; chunk 7 (0-based), bytes 62..63 (offset 510)
dry-run feature: 00 00 00 00 (+61 zero bytes)                 ; padding chunk 8
dry-run feature: 00 04 02 00 (+61 zero bytes)
```

Key entry (record type 3, builder `0x416B46..0x416BF4`): `06 slot mode count`. `slot` = index of the
macro in the list (the original resolves the stored macro id `record+0x1C` to the list position),
`mode` = radio value (`0x4119F6`: 196 play once = 0, 197 play multiple times = 1, 198 stop when the key
is pressed again = 2) and `count` = loop count `1..=255` read from the edit box (`0x411A5F`, clamped,
empty = 1), 0 for the other modes. `ek375::keymap::KeyAction::macro_play`.

Rebuild decisions: slots are stable (a deleted macro leaves a gap that is uploaded as `FF FF FF FF`,
so `06 slot ..` entries of saved key profiles stay valid; the original compacts the list). Macros are
JSON files `%APPDATA%\ek375\macros\<slot>_<name>.json` (`{"name","slot","delay","events":[[type,value]..]}`),
import reads `import\`, export writes `export\`. Screen 03 Save stores the macro and queues the table
(`DeviceCmd::MacroUpload`); screen 02 Apply queues it before `0x11`/`0x27` when any key plays a macro.
All writes stay behind `EK375_DRY_RUN`. Not sent / UI-only: the per-macro `play_times`, `delay_type`
and `delay_time` of `t_macro_data` (never uploaded by `0x42F9A0`; only the recorder uses them).
Recording uses `GetAsyncKeyState` (window focused only), so key order inside one frame (~8 ms) is by VK.