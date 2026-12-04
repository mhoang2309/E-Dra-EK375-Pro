# EK375 Pro Vendor UI Reference

Status: describes the vendor app `E-Dra EK375Pro Driver/DeviceDriver.exe`
and its data files. Items marked **Observed** come directly from resources,
assets, language files, or strings in the binary. Items marked **Inferred**
are reconstructions from naming, layout, and control flow; they should be
validated against a running copy of the vendor application.

Related documents:

- `docs/SPEC.md` - HID protocol and command payloads.

## 1. Summary

**Observed**

- The application is a custom-drawn MFC desktop application, not a standard
  Win32 dialog application. Only the About dialog and one menu are embedded as
  resources; all main screens are created in code.
- The main window is a fixed `1200x720` composition built on
  `skins/theme1/main_bkg.png`.
- It uses an icon-only vertical tab rail, a large device render, and a content
  area made of skinned controls and PNG sprite sheets.
- The UI is localized through four `.lan` files: Traditional Chinese (`1028`),
  English (`1033`), Vietnamese (`1066`), and Simplified Chinese (`2052`).
- Product naming is inconsistent across the platform: the window title string is
  `HFD RGB Keyboard`, the keyboard layout is `Keyboard87` with an
  `img_keyboard_k870T.png` image, and the supported device identity is
  `RKGK890` / EK375 Pro.

**Inferred**

- The intended information architecture is: Home -> lighting -> per-key
  customization -> macros -> device settings -> LCD -> music -> profiles.
- The vendor UI is a white-label platform shared by several keyboard and mouse
  models. Mouse-only tabs are hidden by capability flags, which explains the
  unused `tab_mousedpi`, `tab_mousereport`, and `tab_mousespeed` assets.

## 2. Visual language

### 2.1 Palette

Sampled from the shipped PNGs:

| Token | Value | Use |
|---|---|---|
| `bg.base` | `#000000` | Main background |
| `bg.panel` | `#0D0D0D` | Centered panel area |
| `bg.edge` | `#050505` | Vignette / edge falloff |
| `accent.icon` | `#CA5100` | Orange icon art |
| `accent.select` | `#FFE100` | Selected tab fill |
| `glow.warm` | `#5A3926` | Warm hexagonal background glow |
| `text.primary` | `#FFFFFF` | Labels and legends |
| `text.muted` | `#BEBEBE` | Disabled tab icon |
| `key.top` | `#41557B` | Keyboard keycap highlight |
| `key.body` | `#35415D` | Keyboard keycap body |
| `case` | `#192030` | Keyboard case |
| `device.highlight` | `#5D6E8C` | Device render highlight |
| `device.body` | `#2D3750` | Device render midtone |
| `device.shadow` | `#1C2232` | Device render shadow |

The result is a black "gaming" surface with a warm orange glow and yellow
selection state. White artwork is tinted or composited by code on the dark
background.

### 2.2 Typography

**Observed**

- `font/OpenSans-Regular.ttf`
- `font/OpenSans-Semibold.ttf`
- `font/OpenSans-Bold.ttf`
- `font/OpenSans-ExtraBold.ttf`
- Embedded About dialog uses `MS Shell Dlg` 9 pt.

**Inferred**

- ExtraBold for screen titles and large numerals; Semibold for section labels;
  Regular for body copy and form values.

### 2.3 Shape and depth

- Flat dark panels with thin low-contrast separators.
- State changes are conveyed mostly by fill color and sprite state, not by
  elevation or shadow.
- The selected tab is a solid yellow block. Tab icon states are white
  (normal/selected), orange (hover or emphasis), and gray (disabled).
- The keyboard and device renders are photographic/isometric PNG artwork, not
  vector drawings.

## 3. Main window composition

**Observed dimensions**

| Asset | Size | Role |
|---|---|---|
| `main_bkg.png` | `1200x720` | Full window background |
| `singledevice_keyboardK870T.png` | `1000x400` | Device hero render |
| `img_keyboard_k870T.png` | `800x300` | Interactive keyboard map |
| `img_tab_v.png` | `304x48` | Four-state tab background, so `76x48` per state |
| `icon/tab_*.png` | `144x36` | Three-state tab icon, so `48x36` per state |
| `icon/icon_*.png` | mostly `48x48` | Home feature tile icons |
| `icon/icon_customlayout.png` | `30x30` | Compact home tile icon |
| `icon/icon_*.png` (small) | `20x20` | Inline action icons |
| `icon_lcd_add.png` | `60x60` | LCD add-frame tile |

**Inferred layout**

```
+------------------------------------------------------------------+
|  title / product selector                 device status   _ [] X  |
+------+-----------------------------------------------------------+
|      |                                                           |
| 76px |                     content area                          |
| rail |                                                           |
|      |                                                           |
| 9 x  |                                                           |
| 48px |                                                           |
| tabs |                                                           |
|      |                                                           |
+------+-----------------------------------------------------------+
|  status / connection / profile / apply state                     |
+------------------------------------------------------------------+
```

- Left rail: icon-only vertical tabs, `76x48` each. The tab background sprite
  has four states: normal black, selected yellow, focused black with a white
  border, and disabled gray.
- Content: roughly `1124x720` minus title and status bands. Most screens place
  the keyboard or device render in the center and put controls around it.
- Title bar is custom. Window actions are `Close Window`, `Minimize Window`,
  and `Maximize Window` (`MAIN.DIALOG` ids 2-4), with `Exit` (id 7).
- Multi-device controls exist: `Previous Device`, `Next Device`, `Previous`,
  `Next Page`, `Shop`, `Home`, and `Battery` (`MAIN.DIALOG` ids 8-13, 20).
  These are likely hidden when only one device is present.

**Implementation surface**

Observed class and control names from the binary:

- `MainDlg`, `MainSysSetDlg`, `KeyboardDlg`, `CustomKeyDlg`
- `LCDDelayEditDlg`, `LEDWaitDlg`, `LEDWaitDlg2`
- `UpdateTipDlg`, `SoftwareUpdateDlg`
- `MUI::MTabCtrl`, `MUI::KeyboardCtrl`, `MUI::CDeviceCtrl`

`MTabCtrl` exposes `SetTabCtrlWidth`, `SetTabCtrlHeight`, `SetItemWidth`,
`SetItemHeight`, `InsertItem`, `SetSelectItem`, and padding setters.
`KeyboardCtrl` exposes `SetKeyboardImage`, `AddKeyItem`, `SetKeyDesc`,
`SetTipKey`, `SetKeyCheck`, `SetCurrentKeyValue`, `SetKeyboardCtrlMode`,
`SetCustomModeColor`, `ResetAllItemsColor`, and `SetKeyboardType`.

## 4. Information architecture

**Observed tab assets**

- `tab_home`
- `tab_light`
- `tab_lcd`
- `tab_customkey`
- `tab_macro`
- `tab_music`
- `tab_config`
- `tab_customlightmode`
- `tab_customlight`

Unused on this keyboard: `tab_mousedpi`, `tab_mousereport`,
`tab_mousespeed`.

**Inferred navigation**

| Order | Screen | Primary strings |
|---|---|---|
| 1 | Home | `Back To Homepage` (27), device status |
| 2 | Light Effect Mode | `Light Effect Mode` (22), effects 200-221 |
| 3 | LCD | `Device Information` (660), LCD editor 800-887 |
| 4 | Custom Key | `Custom Key` (28), key functions 120-199 |
| 5 | Macro Manager | `Macro Manager` (21/29), macro strings 500-562 |
| 6 | Music | `Music` (665), music strings 660-688 |
| 7 | Configuration File | `Configuration File` (20), profiles 100-105 |
| 8 | Custom Lighting Mode | `Custom Lighting Mode` (31) |
| 9 | Custom Lighting | `Custom Lighting` (25), `Key light customization` (33) |

The exact tab order is **Inferred** from asset naming and string ordering. The
important grouping is stable: device overview, lighting, per-key editing,
macros, music, profiles, LCD, and system settings.

## 5. Screen inventory

### 5.1 Home

**Observed**

- Hero render: `singledevice_keyboardK870T.png`, `1000x400`.
- Feature tile icons are mostly `48x48` white glyphs
  (`icon_keyboard`, `icon_lightmode`, `icon_customlight`, `icon_macro`,
  `icon_music`, `icon_config`), with `icon_customlayout` at `30x30` and
  `icon_lcd_add` at `60x60`.
- Strings: `Shop` (8), `Home` (9), `Battery` (20), `HFD RGB Keyboard` (30),
  `Back To Homepage` (27).

**Inferred**

- The home screen is a device dashboard: large product render, connection and
  battery state, product name, and a grid of feature tiles that deep-link into
  each tab.
- When multiple devices are connected, a carousel or pager switches the active
  device and the feature set.
- `Shop` opens the vendor store; it is a promotional action, not a device
  control.

### 5.2 Light Effect Mode

**Observed**

- Effect names 200-221: Static, SingleOn, SingleOff, Glittering, Falling,
  Colourful, Breath, Spectrum, Outward, Scrolling, Rolling, Rotating, Explode,
  Launch, Ripples, Flowing, Pulsating, Tilt, Shuttle, LED Off, Inwards,
  Floweriness.
- Controls: `Random Color` (260), `Preset Color` (261), `Brightness` (262),
  `Speed` (263), `Direction` (284), `Select All` (285), `Number` (286),
  `Reset Selected` (287), `Apply` (60).
- Layer strings: `Top layer` (95), `Fn layer` (96), `Fn switch function` (97),
  `Momentary` (98), `Toggle` (99).

**Inferred**

- The screen shows the interactive keyboard map with effect preview, an effect
  list or grid, and a parameter panel for color, brightness, speed, and
  direction.
- `Select All` and `Reset Selected` operate on the current key selection.
- Applying an effect writes opcode `0x13` with the effect id and parameters.
- Per-key customization is a separate deeper flow (`Key light customization`,
  id 33) that writes `0x20` and `0x23`.

### 5.3 Custom Lighting

**Observed**

- Scheme commands: `Add custom lighting scheme` (300), delete (301), import
  (303), export (304), select (320), export (321).
- `Keyboard Layout` (105). `Right - click for more functions!` (111).
- Color wheel asset `img_circlepalette.png`, `240x240`.
- `Reset Selected` (287), `Apply` (60).

**Inferred**

- A per-key paint editor: click or drag over the `800x300` keyboard map, choose
  a color from the HSV wheel, then apply. Right-click opens a context menu for
  copy, paste, clear, or reset.
- Multiple named schemes are supported. Import/export uses a file format that
  contains key-to-color assignments.
- Protocol path: per-key RGB through `0x20`, custom light table through `0x23`,
  then commit with `0x02`.

### 5.4 Custom Lighting Mode

**Observed**

- Same scheme management strings 300-304 and 320-321.
- Layer and play-mode strings 95-99.
- Direction (284), speed (263), brightness (262), random/preset color
  (260-261).

**Inferred**

- An editor for user-defined animated lighting modes: choose a layer, paint or
  assign colors per key, select a play behavior (`Play once`, `Play multiple
  times`, `Stop when key again`, loop count 1-255), and set direction and speed.
- This screen is likely the "advanced" sibling of Custom Lighting: static
  per-key paint versus animated/user modes.
- It should reuse the keyboard map, color wheel, scheme list, and preview
  transport from the static editor.

### 5.5 Macro Manager

**Observed**

- `Macro List` (500), `Insertion Event` (501), `Insert Event Before` (502),
  `Insert Event After` (503), `Keyboard` (504), `Mouse` (505), `Delay` (506),
  mouse buttons 507-509, `Insert` (510), `New` (511), `Delete` (512),
  `Repeats` (516), `Recording Delay` (517), `No Delay` (518), `Default` (519),
  `ms` (520), `Record` (521), `Stop Recording` (522), `Macro Record` (523),
  `Save` (524), `Modify the delay time` (525), `Move Up` (526),
  `Move Down` (527), `Rename Failed, name cannot be empty` (530),
  `New Macro` (531), `Please select a macro list item` (540),
  `Export Macro` (541).
- Capacity warnings 560-562.

**Inferred**

- Two-pane editor: macro list on the left, event timeline on the right.
- Recording captures keyboard and mouse events with optional delays; the user
  can insert, delete, reorder, and edit delay events.
- Macros are stored in device memory, so capacity warnings appear before and
  during recording.
- Export writes a macro file; import is likely the generic import button.
- `Repeats` and loop behavior are stored with the macro metadata.

### 5.6 Custom Key

**Observed**

- Function categories: `Disabled` (120), `Key Functions` (121),
  `Macro Definition` (122), `Mouse Function` (124), `Multimedia` (125),
  `Windows Shortcut` (126), `Open Program` (127), `Open Website` (128),
  `Send Text` (129), `Switch Configuration` (130), `Multiple keys` (131).
- Key type: `Default Function` (160), `Disable Key` (161),
  `Custom Functions` (162), `Key Type` (163), `Open File` (164).
- Mouse actions 170-178; multimedia 179-185; Windows actions 186-194.
- `Please select a type` (195), `Please select a configuration plan item`
  (151), `This key cannot be set` (155).
- `Reset Selected` (287), `Apply` (60).

**Inferred**

- Left: `800x300` keyboard map with selected key highlight and layer switch
  (top layer / Fn layer).
- Right: function catalog organized by category, with a parameter panel that
  changes by function type.
- Assignable actions include disabled, default, mouse button/scroll,
  multimedia, Windows shortcut, macro, open program/file/website, send text,
  switch profile, and multi-key sequence.
- Multi-key assignment captures a chord or sequence.
- Fn-layer editing uses `Momentary` or `Toggle` behavior for the Fn key.
- Applying writes the base key map (`0x11`) and the Fn key map (`0x27`), then
  commits.

### 5.7 Configuration File

**Observed**

- `Add Configuration Scheme` (100), delete (101), rename (102), import (103),
  export (104), `Keyboard Layout` (105), `New Configuration` (150),
  `Please select a configuration plan item` (151),
  `Export configuration scheme` (152), rename validation (153).
- `Apply` (60).

**Inferred**

- Profile manager with named configuration schemes stored on the host and/or
  device.
- Each scheme can bundle key maps, lighting, macros, and settings.
- Import/export moves a scheme between machines.
- `Keyboard Layout` may select the physical layout variant (ANSI/ISO) or open a
  layout preview.

### 5.8 Keyboard Settings and System Settings

**Observed**

- `Language` (400), `Auto Run` (401), `Key Response Time` (402),
  `Reset Keyboard Data` (410), `Restore Factory Settings` (411),
  `Game Mode` (420).
- `Light Sleep Time` (269), `Not Sleep` (270), `1 min` (271), `5 min` (272),
  `30 min` (273).
- `Firmware Upgrade` (289), `Keyboard is already up to date...` (290),
  `Reset` (360).
- `MainSysSetDlg`, `KeyboardDlg`.

**Inferred**

- Split between device behavior (`KeyboardDlg`) and application behavior
  (`MainSysSetDlg`).
- Device settings: response time / polling rate, game mode (likely disables the
  Windows key), light sleep timeout, reset data, factory reset, firmware.
- Application settings: language, auto-start, software update, About.
- Destructive reset flows use confirmation text 80-83 and 360.

### 5.9 Music

**Observed**

- `Device Information` (660), `Visualization Mode` (661),
  `Background Mode` (662), `Background Brightness` (663), `Music` (665),
  `Speed` (666), `Amplitude` (667).
- Color presets: `None` (670), `White` (671), `Red` (672), `Orange` (673),
  `Yellow` (674), `Green` (675), `Cyan` (676), `Blue` (677), `Purple` (678),
  `Green/Yellow/Red` (679), `Rainbow` (685), `Rainbow Reverse` (686),
  `Chromatography` (687), `Spectrum Cycle` (688).

**Inferred**

- Two visualization families: a foreground visualization and a background
  effect, each with mode, color, brightness, speed, and amplitude controls.
- The application captures system audio or microphone input, performs a
  frequency analysis, and streams frames to the keyboard's LED animation path
  (opcode `0x72`) or a device-resident music mode.
- A live preview of the keyboard lighting is likely shown in the content area.
- This screen has privacy implications because it may request audio capture.

### 5.10 LCD Editor

**Observed**

- Canvas is `160x96`, RGB565, up to `255` frames.
- Strings: `Name:` (800), `LED screen preview:` (801),
  `Maximum allowable 255 frames` (802), `New` (803), `Import` (804),
  `Delete` (805), `Image preview:` (806), frame delay help (807),
  `Editing` (808), `Preview` (809), `Text input:` (810), `Color settings:`
  (812), `Add text` (813), `Create a new frame` (814),
  `Copy previous frame` (815), `Brush` (816), `Eraser` (817),
  `Delete selected frame` (818), `Save GIF` (819), `Export GIF` (820),
  `Upload to keyboard` (821), `Current frame delay:` (825),
  `All frame delays:` (826), `Time Syns` (827), `Import GIF` (834),
  `Delete current LCD data?` (835), `Delete LED` (836), `Delay time` (837),
  `Please enter text` (838), `Add text` (839), frame copy/delete validation
  840-846, `Save data and upload boot animation` (848), editing tips 850-852,
  `FontSize` (860), `Animation Upload` (861), `Grid` (862), brush sizes
  880-882, `Proportion 100%` (883), `Clear edit` (884),
  `Undo modification` (885), `Original image` (886), `Save` (887).
- Assets: `lcdlist_item_normal.png` (`174x129`) for frame thumbnails,
  `imageview_item_normal.png` (`182x106`) for image library thumbnails,
  `btn_lcdbutton1.png` (`880x27`) for the toolbar,
  `btn_lcdbutton2.png` (`120x30`) for a secondary action,
  `icon_lcd_add.png` (`60x60`).
- Dialogs: `LCDDelayEditDlg`, `LEDWaitDlg`, `LEDWaitDlg2`.

**Inferred**

- Three-column editor: tool palette, canvas, frame timeline, plus an image
  preview and text/color panels.
- Tools: brush with three thickness presets, eraser, text with wheel-adjusted
  font size, grid overlay, undo, clear, original-image compare.
- Frame timeline supports add, copy previous, delete, reorder, per-frame delay
  (30-500 ms per string 807, despite the `30-500M` typo), and all-frame delay
  adjustment.
- Import accepts images and GIFs; export saves GIF; upload sends the animation
  to the keyboard.
- Upload path: `0x19` begins LCD transfer, `0x15` carries data, `0x28` syncs
  time, then commit/finalize.
- Unsaved changes prompt (830) appears before closing or switching screens.

### 5.11 Firmware and Software Update

**Observed**

- `Firmware Upgrade` (289/600), warning not to unplug (601), start (602),
  success (603), progress (604), disconnect other keyboards (606).
- Firmware-found prompt 710-716 with two warnings, `Warning` (713),
  `Upgrade` (715), `Cancel` (716).
- `Software upgrade` (620), new version (621), confirm (622), upgrade (623),
  cancel (625), progress (626).
- `UpdateTipDlg`, `SoftwareUpdateDlg`, `LEDWaitDlg`, `LEDWaitDlg2`.

**Inferred**

- Firmware update is a modal, multi-step flow: detect version, warn, erase and
  write, verify, reboot, report success/failure.
- Software update checks a remote manifest, shows version and release notes,
  downloads, and restarts the application.
- Both flows disable navigation and warn against unplugging or restarting.
- Failure handling is retry-oriented; there is no visible rollback UI.

### 5.12 About, Menu, and Tray

**Observed**

- Embedded dialog `103`: `170x62`, title `关于 DeviceDriver`, four items:
  icon, `DeviceDriver，1.0 版`, `Copyright (C) 2019`, `确定`.
- Embedded menu `109`: `件(&F)` -> `退出(&X)`, `助(&H)` -> `关于(&A) ...`.
- String table `7`: `DeviceDriver`.
- `MAIN.DIALOG`: `Driver Management Software` (1), `Close Window` (2),
  `Minimize Window` (3), `Maximize Window` (4), `Exit` (7).

**Inferred**

- The visible application uses a skinned title bar and custom About screen;
  the embedded dialog/menu are fallbacks or legacy resources.
- A tray icon may keep the application running for macros and lighting, with
  `Exit` as the only menu action besides About.

## 6. Keyboard map and key model

**Observed**

`KeyboardLayout.xml`:

```xml
<Layout109K name="Keyboard" identify="Keyboard87" type="3"
  image="keyboard//img_keyboard_k870T.png" width="800" height="300">
```

- 81 keys, `key_index`/`light_index` in `1..121` with gaps.
- Key groups: function, number, characters, decoration, arrow keys, function
  key, keypad (`KB.DIALOG` ids 70-76).
- `KeyboardCtrl` supports static and custom color modes, per-key selection,
  key descriptions, tooltips, and multiple keyboard types.

**Inferred**

- The XML is the single source of truth for hit regions, key labels, and LED
  indices. The renderer draws the PNG, then overlays selection, hover, and
  per-key color.
- The gaps in `key_index`/`light_index` are reserved for keys that exist on
  larger layouts; the UI must not assume contiguous indices.
- A reimplementation should parse the XML rather than hard-code the 81-key
  layout, and should support alternate layout files for other models.

## 7. Interaction and state model

**Inferred flows**

1. **Startup**: enumerate HID devices -> select matching `RKGK890` -> read
   current state -> show Home with connection and battery status.
2. **Edit and apply**: open a tab -> modify a draft -> `Apply` writes the
   relevant opcodes and commits with `0x02` -> show success/failure inline.
3. **Unsaved changes**: switching tabs, closing, or importing prompts
   `Would you like to save the current modification?` (830).
4. **Recording**: macro/LCD/music modes enter an exclusive state that disables
   conflicting controls and shows a stop action.
5. **Update**: firmware/software update enters a modal blocking state with
   progress and a hard warning against unplugging.
6. **Disconnect**: device removal disables device actions, preserves drafts,
   and shows a reconnect state.

**State that must be tracked**

- Active device, connection state, battery, firmware version.
- Active tab, selected layer, selected key set.
- Draft vs applied state per subsystem: key map, Fn map, lighting, per-key
  colors, macros, profiles, LCD frames, settings.
- Macro recording state and remaining capacity.
- LCD current frame, playback state, dirty flag.
- Update state and progress.
- Language and window/application preferences.

## 8. Localization

**Observed**

- Four locales, INI-like sections `[MAIN.DIALOG]` and `[KB.DIALOG]`.
- English has 18 main keys and 299 keyboard keys.
- Vietnamese is missing key 155; Vietnamese and Simplified Chinese are missing
  key 807.
- Some strings are English-only tokens even in localized files, e.g.
  `SingleOn`, `SingleOff`, `LED Off`, `FontSize`, `Time Syns`.
- Quality issues in the English base: `Foreward` (585), `Time Syns` (827),
  `30-500M` instead of `30-500 ms` (807), `Volume-` (184), mixed
  `Colourful`/`Color` spelling.

**Inferred**

- The UI loads strings by numeric id from the selected `.lan` file and falls
  back to `1033` for missing entries.
- Fixed-width skinned controls are a clipping risk for Vietnamese and any
  future locale with longer text.
- A reimplementation should use semantic message keys, not raw numeric ids, and
  should support pluralization and runtime locale switching.

## 9. UX and quality observations

**Strengths**

- Strong, consistent gaming visual identity.
- Device render and keyboard map make the physical result legible.
- Clear separation of lighting, keys, macros, LCD, and settings.
- Destructive actions generally have confirmation text.
- Per-key editing supports selection, reset, and right-click shortcuts.

**Weaknesses**

- Icon-only navigation without persistent labels hurts discoverability.
- Fixed `1200x720` layout does not scale for high-DPI or small screens.
- Custom-drawn controls have poor keyboard navigation and accessibility.
- Selection is conveyed mainly by color (yellow/orange), which is weak for
  color-vision deficiencies.
- Product identity is inconsistent: `HFD RGB Keyboard`, `Keyboard87`,
  `K870T`, `RKGK890`, `EK375 Pro`.
- Macro capacity is communicated only through warnings, not a visible budget.
- Firmware update has no visible rollback or recovery path.
- Music mode lacks a clear explanation of what audio is captured.
- LCD delay unit is mistranslated as `30-500M`.
- Some mouse-only tabs remain in the asset set and must be filtered by
  capability.

## 10. Reimplementation guidance

### 10.1 Architecture

- Separate a `DeviceState` (applied) from a `DraftState` (edited) per subsystem.
  Apply should diff and write only changed payloads.
- Use a screen/view-model layer rather than one monolithic dialog. Each tab
  owns its draft, validation, apply action, and dirty flag.
- Centralize device capability flags (`has_lcd`, `has_mouse`, `has_music`,
  `key_count`, `layout_file`) and hide unavailable tabs.
- Serialize all device I/O through one queue with progress and cancellation.

### 10.2 Layout and assets

- Recreate the visual language with vector/9-slice controls instead of fixed
  sprite offsets where possible; retain the black/orange/yellow palette and
  Open Sans typography.
- Parse `KeyboardLayout.xml` for key geometry and LED indices; do not hard-code
  81 keys.
- Treat PNG sprite sheets as atlases with explicit state counts; document each
  state (normal, hover, active, disabled, focus).
- Support scaling from a `1200x720` design baseline, with a minimum window size
  and DPI-aware rendering.

### 10.3 Screen mapping to protocol

| Screen | Primary opcodes |
|---|---|
| Light Effect Mode | `0x13`, `0x02` |
| Custom Lighting | `0x20`, `0x23`, `0x02` |
| Custom Lighting Mode | `0x20`, `0x23`, `0x72`, `0x02` |
| Custom Key | `0x11`, `0x27`, `0x02` |
| Macro Manager | key map / macro payload, `0x02` |
| Keyboard Settings | `0x17`, `0x02` |
| Music | `0x72` |
| LCD Editor | `0x19`, `0x15`, `0x28`, `0xF0` |
| Firmware update | vendor update path, not covered by `docs/SPEC.md` |

### 10.4 Accessibility and i18n

- Give every icon-only tab a visible label or accessible name and a tooltip.
- Support full keyboard traversal, focus rings, and high-contrast state.
- Do not encode state with color alone; pair with icon, checkmark, or text.
- Import the existing `.lan` files for parity, but expose semantic keys and a
  missing-string report.
- Allow text to wrap or ellipsize with a tooltip; test Vietnamese and Chinese.

### 10.5 LCD and macro specifics

- LCD canvas is `160x96` RGB565; keep an RGBA working buffer and convert on
  upload. Enforce 255 frames and 30-500 ms per-frame delay.
- Provide frame thumbnails, per-frame delay editing, GIF import/export, undo,
  and a clear unsaved-changes prompt.
- Macro recorder should capture keyboard and mouse events with timestamps,
  coalesce delays, enforce device capacity, and support reorder/edit.
- Show remaining macro capacity continuously, not only at the limit.

## 11. Open questions

- Exact tab order and whether the rail can collapse or show labels.
- Whether Music uses host audio capture or a device-resident microphone.
- Exact semantics of "Custom Lighting Mode" layers and frame model.
- Firmware update transport and recovery behavior.
- Whether the application persists profiles on the host, the device, or both.
- High-DPI behavior and whether the vendor app is DPI-aware.
- Exact mapping of `key_index` gaps to physical keys and alternate layouts.

## 12. Source map

| Path | Contents |
|---|---|
| `E-Dra EK375Pro Driver/DeviceDriver.exe` | UI code, embedded About/menu, strings |
| `E-Dra EK375Pro Driver/language/*.lan` | Localized UI strings |
| `E-Dra EK375Pro Driver/KeyboardLayout.xml` | Key geometry and indices |
| `E-Dra EK375Pro Driver/skins/theme1/` | Background, controls, icons, keyboard, device |
| `E-Dra EK375Pro Driver/skins/theme1/icon/` | Tab, feature, and action icons |
| `E-Dra EK375Pro Driver/font/` | Open Sans font family |
