# EK375 — công cụ mã nguồn mở cho bàn phím E-Dra EK375 Pro

Phần mềm quản lý bàn phím **E-Dra EK375 Pro** viết bằng Rust: một thư viện giao thức, một công cụ
dòng lệnh và một ứng dụng desktop có giao diện tiếng Việt (và tiếng Anh) quen thuộc với người dùng
app chính hãng. Ứng dụng chỉnh đèn, màu từng phím, đèn theo nhạc, ảnh động màn TFT, gán phím,
macro và đồng bộ giờ.

| Thành phần | Thư mục | Trạng thái |
|---|---|---|
| Thư viện giao thức `ek375` | `src/` | Mã hoá lệnh, keymap, đèn, macro, màn TFT, đèn theo nhạc; có test |
| Kết nối HID | `src/hid.rs` | Mở 3 interface riêng; đã chạy với bàn phím thật |
| CLI `ek375-cli` | `src/bin/ek375-cli.rs` | `list`, `read-colors`, `watch-colors`, `sync-time`, `set-effect`, `paint` |
| Ứng dụng `ek375-ui` | `ui/` | 9 màn hình, tiếng Việt và tiếng Anh |
| Tài liệu | `docs/` | Đặc tả giao thức (`SPEC.md`), giao diện (`UI.md`), build (`BUILD.md`), ảnh chuẩn |

> ⚠️ **Gán phím và macro mặc định ở chế độ thử (dry-run):** lệnh chỉ được ghi nhật ký, không gửi
> xuống bàn phím, cho tới khi bật "Gửi lệnh thật" ở trang Cài đặt. Đèn, màu từng phím, đèn theo
> nhạc, ảnh TFT và đồng bộ giờ được gửi thật. Xem mục [Rủi ro](#7-rủi-ro) trước khi bật.
---

## 1. Yêu cầu

### Chung
- **Rust** 1.75 trở lên (cài qua [rustup](https://rustup.rs)).
- **Python 3.10+**: chỉ cần khi chạy công cụ so pixel (`ui/tools/diff.py`).
- **Thư mục `E-Dra EK375Pro Driver/`** nằm ở gốc repo. Đây là bộ cài app gốc của E-Dra.
  Khi build, `ek375-ui` nhúng ảnh, icon, font và ảnh GIF từ thư mục `skins/`, `font/`, `led/`
  của nó. Thiếu thư mục này thì UI không build được.
  Các file này là tài sản của E-Dra: **không commit hay phát hành chúng** cùng mã nguồn.

### Windows (nền tảng chính)
- Windows 10/11 x64.
- Visual Studio Build Tools có thành phần **Desktop development with C++** (rustup sẽ nhắc cài).
- Không cần cài driver riêng: bàn phím dùng HID chuẩn của Windows.

### macOS / Linux
Xem [mục 6 — Kế hoạch macOS](#6-kế-hoạch-build-và-chạy-trên-macos). Linux cần thêm
`libudev-dev` và `libhidapi-dev` (hoặc dùng backend `linux-native` của hidapi), cùng quyền udev.

---

## 2. Cài đặt

```powershell
git clone https://github.com/mhoang2309/E-Dra-EK375-Pro
cd E-Dra-EK375-Pro
# Chép thư mục cài đặt gốc vào gốc repo, giữ đúng tên:
#   E-Dra-EK375-Pro\E-Dra EK375Pro Driver\DeviceDriver.exe
#   E-Dra-EK375-Pro\E-Dra EK375Pro Driver\skins\theme1\...
rustup default stable
```

---

## 3. Build

### Thư viện + CLI (gốc repo)
```powershell
cargo build --release          # build thư viện và ek375-cli
cargo test                     # chạy toàn bộ unit test (không cần bàn phím)
```
Feature `hid` được bật mặc định và kéo theo crate `hidapi`. Muốn build chỉ phần giao thức,
không có HID (ví dụ cho CI):
```powershell
cargo build --no-default-features
```

### Giao diện (`ui/`, workspace riêng)
```powershell
cd ui
cargo build --release
```
`ui/` là một crate độc lập: nó có dòng `[workspace]` riêng và trỏ tới thư viện qua
`ek375 = { path = ".." }`. Vì vậy phải chạy `cargo` **trong thư mục `ui/`**.

File chạy:
- `target\release\ek375-cli.exe`
- `ui\target\release\ek375-ui.exe`

### Bản desktop để phát hành (`tools\build-app.ps1`)
Hướng dẫn đầy đủ (chuẩn bị máy, các tuỳ chọn, kiểm tra gói, ra phiên bản, lỗi thường gặp):
**[docs/BUILD.md](docs/BUILD.md)**.
```powershell
powershell -ExecutionPolicy Bypass -File tools\build-app.ps1              # test + build release + đóng gói
powershell -ExecutionPolicy Bypass -File tools\build-app.ps1 -SkipTests   # bỏ qua test
powershell -ExecutionPolicy Bypass -File tools\build-app.ps1 -Install     # cài vào %LOCALAPPDATA%\Programs\EK375 + lối tắt
powershell -ExecutionPolicy Bypass -File tools\build-app.ps1 -Uninstall   # gỡ bản đã cài và lối tắt
powershell -ExecutionPolicy Bypass -File tools\build-app.ps1 -CloseRunning # tự đóng EK375.exe đang chạy từ dist\EK375
```
Script kiểm tra `cargo` và thư mục `E-Dra EK375Pro Driver/`, chạy test của thư viện và `ui/`,
build `ui` ở chế độ release, rồi tạo:
- `dist\EK375\EK375.exe`: file chạy, đã đổi tên và nhúng icon cùng thông tin phiên bản (lấy từ `Cargo.toml` ở gốc dự án).
- `dist\EK375\README.txt`: hướng dẫn chạy và cách bật gửi lệnh thật (tiếng Việt, nguồn `tools\README.vi.txt`).
- `dist\EK375-<phiên bản>-win64.zip`: gói để chia sẻ.

Build release dùng `opt-level = 3`, `lto = "thin"`, `codegen-units = 1`, `strip = true`
(xem `ui/Cargo.toml`). `panic` vẫn là `unwind` để lỗi trong luồng thiết bị không làm sập giao diện.
Icon lấy từ `ui/assets/app.ico`, được nhúng bằng `ui/build.rs` (crate `winresource`, cần Windows SDK `rc.exe`
đi kèm Visual Studio Build Tools).

---

## 4. Chạy

### CLI
```powershell
cargo run --release --bin ek375-cli -- list            # liệt kê interface HID của bàn phím
cargo run --release --bin ek375-cli -- read-colors 9   # đọc bảng màu (chỉ đọc)
```
Bàn phím được nhận theo VID `0x05AC` / PID `0x024F` và có 3 kênh chính:

| Interface | Usage page | Báo cáo (report) | Dùng cho |
|---|---|---|---|
| MI_03 | `0xFF13` | feature 65 byte | Lệnh / cấu hình |
| MI_02 | `0xFF68` | output 4097 byte | Gói dữ liệu lớn (ảnh LCD, animation) |
| MI_01 COL05 | `0xFFFF` | input 4 byte | Sự kiện từ bàn phím |

> Đóng app gốc (`DeviceDriver.exe`, kể cả icon dưới khay hệ thống) trước khi dùng CLI hoặc UI,
> để hai chương trình không tranh nhau thiết bị.

> **Lỗi đã biết:** `read-colors` hiện trả về 3 bản ghi đầu là bàn phím lặp lại lệnh vừa gửi
> (`04 F5 …`), không phải màu. Cách giải mã dữ liệu này vẫn đang được sửa.

### Bản desktop
Chạy `dist\EK375\EK375.exe` (sau `tools\build-app.ps1`) hoặc đã cài bằng `-Install` thì mở từ Start Menu.
Bản này là ứng dụng GUI, không mở cửa sổ console. Chỉ được mở một cửa sổ cùng lúc: lần mở thứ hai
đưa cửa sổ đang chạy lên trước.

**Gửi lệnh thật tới bàn phím:** mặc định mọi lệnh ghi chỉ được ghi nhật ký (dry-run). Có hai cách bật:
- Màn hình **09 Cài đặt**, đánh dấu ô "Gửi lệnh thật tới bàn phím (thử nghiệm)" ở cột trái.
  Lựa chọn được lưu trong `%APPDATA%\ek375\settings.json`. Ô này bị ẩn khi chụp `--screenshot`.
- Biến môi trường `EK375_DRY_RUN=0` (ghi đè khi khởi động; `EK375_DRY_RUN=1` luôn thử nghiệm).

Lệnh `0x17` (cài đặt hệ thống) vẫn luôn chạy thử, không bị ô này bật.

### Giao diện
```powershell
cd ui
cargo run --release                     # mở app (mặc định tiếng Việt)
cargo run --release -- --lang 1033      # mở bằng tiếng Anh
```
Mã ngôn ngữ (LCID): `1066` tiếng Việt, `1033` tiếng Anh. Khi app đang chạy, nhấn **Ctrl+L**
để đổi ngôn ngữ (hoặc chọn ở trang Cài đặt; lựa chọn được lưu).

Không có bàn phím thì app ở lại màn hình đầu (bàn phím đen trắng, không bấm được), giống app gốc.
Dùng `--no-device` để vào các trang mà không cần bàn phím.

---

## 5. So pixel với app gốc

Ảnh chuẩn chụp từ app gốc (1200×720, tiếng Việt) nằm ở `docs/ref-screens/`.
Mã màn: `00` khởi động, `02` Custom Key, `03` Macro, `04` Light Effect, `05` LCD,
`06` Custom Lighting Mode, `07` Custom Lighting, `08` Music, `09` Settings.

```powershell
cd ui
cargo run --release -- --screenshot <màn> target\shot.png     # chụp một màn của app Rust
python -I tools\diff.py 04                                    # so với docs\ref-screens\04_light.png
python -I tools\diff.py 04 --region panel --tol 8             # chỉ so một vùng
```
`diff.py` in ra % pixel khớp (sai số màu mặc định là 8) và ghi ảnh nhiệt chỗ lệch vào
`ui/target/diff/<màn>.heat.png`. Vùng có sẵn: `rail`, `title`, `chrome`, `panel`, `kbd`.
Muốn so một vùng tuỳ ý thì dùng `name=x,y,w,h`.

Kết quả hiện tại (toàn màn, sai số 8):

| 00 | 02 | 03 | 04 | 05 | 06 | 07 | 08 | 09 |
|---|---|---|---|---|---|---|---|---|
| 99,67 | 99,20 | 99,03 | 98,99 | 99,21 | 99,64 | 99,29 | 99,03 | 99,04 |

Màn 04 còn thiếu 0,006 điểm. Phần lệch còn lại chủ yếu là các nhãn hiện đầy đủ (bản gốc bị cắt)
và chữ ghi trên phím. Khi che các nhãn hiện đầy đủ, mọi màn đều đạt ≥ 99,07%.

Có hai chỗ cố ý khác app gốc:
- Chữ hiện đầy đủ, không bị cắt như bản gốc ("Không ch…", "Độ trễ m…").
- Sửa lỗi dịch: "lái xe" → "bàn phím", "帧数" → "Số khung".

Chữ được vẽ bằng **GDI+ ClearType** với font Open Sans (`ui/src/gditext.rs`), giống cách app gốc
vẽ chữ. Nhờ vậy chữ trùng với bản gốc tới từng pixel.

---

## 6. Kế hoạch build và chạy trên macOS

### 6.1 Hiện trạng từng phần

| Phần | Chạy được trên macOS? | Ghi chú |
|---|---|---|
| Thư viện giao thức | ✅ | Rust thuần |
| `hidapi` | ✅ | Backend IOKit `IOHIDManager`, có sẵn trong crate |
| `ek375-cli` | ⚠️ Cần sửa | Chọn interface theo `interface_number`. Trên macOS số này có thể là `-1`, nên phải chọn theo `usage_page` |
| `ek375-ui` (eframe + glow) | ✅ build được | eframe hỗ trợ macOS qua OpenGL/Metal |
| Vẽ chữ `gditext.rs` | ❌ Chỉ có trên Windows | Đã có nhánh dự phòng vẽ bằng egui, nhưng mức khớp pixel sẽ thấp hơn |
| Công cụ so pixel | ⚠️ | Ảnh chuẩn chụp trên Windows; trên macOS chỉ so được bố cục |
| Màn hình Retina | ⚠️ | Hiện ép 1 point = 1 pixel; cần xử lý hệ số 2× |

### 6.2 Các bước

**Giai đoạn 1 — Build được (khoảng 0,5 ngày)**
1. Cài Xcode Command Line Tools (`xcode-select --install`) và Rust qua rustup.
2. Đưa `gditext.rs` sau `#[cfg(windows)]`. Đảm bảo nhánh dự phòng dùng font Open Sans nhúng sẵn.
3. Kiểm tra mọi đường dẫn `include_bytes!` có dấu cách ("E-Dra EK375Pro Driver") vẫn build được.
   Có thể đổi sang một thư mục `ui/assets/vendor/` do script `tools/import_assets` sinh ra.
4. `cargo build` ở gốc repo và trong `ui/`, chạy `cargo test`.
5. Thêm CI GitHub Actions chạy trên `macos-14` (arm64) và `macos-13` (x86_64).

**Giai đoạn 2 — Kết nối HID (khoảng 1 ngày)**
1. Sửa `HidTransport::open()`: chọn interface theo cặp (`usage_page`, `usage`),
   gồm `0xFF13/0x01`, `0xFF68/0x61`, `0xFFFF/0x01`, không dựa vào `interface_number`.
2. **Rủi ro VID Apple:** bàn phím mạo danh VID `0x05AC` của Apple. Phải kiểm tra macOS có nhận
   nhầm thành bàn phím Apple, hoặc có giữ độc quyền interface không. Nếu `open` lỗi
   `kIOReturnExclusiveAccess`, cần mở thiết bị ở chế độ không độc quyền
   (`hidapi::HidApi::set_open_exclusive(false)`, có từ hidapi 2.4).
3. Cấp quyền **Input Monitoring** (System Settings → Privacy & Security) cho Terminal hoặc app.
   macOS chặn đọc HID khi chưa có quyền này.
4. Kiểm tra feature report 65 byte: trên macOS, byte 0 (report ID = 0) có thể phải bỏ đi khi gửi.
   Hành vi của hidapi khác nhau giữa các backend, cần đọc mã nguồn hidapi để xác nhận.
5. Chạy `ek375-cli list` và `ek375-cli read-colors 9`, rồi so kết quả với khi chạy trên Windows.

**Giai đoạn 3 — Giao diện (khoảng 1–2 ngày)**
1. Retina: bỏ việc ép 1:1 khi chạy thường. Chế độ `--screenshot` vẫn giữ 1:1 để so pixel.
2. Cửa sổ không viền: kiểm tra kéo cửa sổ và nút đóng/thu nhỏ, cùng phím tắt ⌘Q và ⌘M.
3. Vẽ chữ: dùng egui với Open Sans. Nếu cần khớp hơn, có thể vẽ chữ bằng CoreText qua `core-text-rs`.
   Mục tiêu trên macOS là khớp bố cục ≥ 97%, không phải 99%, vì cách làm mịn chữ khác nhau.
4. Màn Settings: ẩn các tuỳ chọn chỉ dành cho Windows (Alt+Tab, Alt+F4, phím Windows).
   Nếu muốn, đổi nhãn thành phím ⌘.

**Giai đoạn 4 — Đóng gói (khoảng 0,5 ngày)**
1. Dùng `cargo-bundle` (hoặc `cargo-packager`) để tạo `EK375.app` kèm `Info.plist`.
   Thêm `NSInputMonitoringUsageDescription` vào `Info.plist`.
2. Build universal binary:
   ```bash
   rustup target add aarch64-apple-darwin x86_64-apple-darwin
   cargo build --release --target aarch64-apple-darwin
   cargo build --release --target x86_64-apple-darwin
   lipo -create -output ek375-ui target/{aarch64,x86_64}-apple-darwin/release/ek375-ui
   ```
3. Ký và notarize (`codesign`, `xcrun notarytool`). Cần tài khoản Apple Developer, nếu không
   macOS sẽ chặn app khi mở lần đầu.

### 6.3 Lệnh dự kiến trên macOS (sau giai đoạn 1–2)
```bash
xcode-select --install
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
cd E-Dra-EK375-Pro
cargo test
cargo run --release --bin ek375-cli -- list
cd ui && cargo run --release
```

---

## 7. Rủi ro

- **Gán phím và macro chưa được thử trên thiết bị thật.** Gửi sai có thể làm bàn phím mất cấu hình.
  Chỉ bật "Gửi lệnh thật" khi đang theo dõi bàn phím, và chuẩn bị sẵn app chính hãng để khôi phục.
  Đèn, màu từng phím, ảnh TFT và đồng bộ giờ đã chạy trên bàn phím thật.
- **Firmware:** không có và không nên thêm chức năng nạp firmware khi chưa hiểu rõ giao thức.
- **Tài sản của E-Dra:** ảnh, icon, font, ảnh GIF trong `E-Dra EK375Pro Driver/` được nhúng vào
  bản build `ek375-ui`. Chỉ dùng cá nhân; muốn phát hành công khai phải thay bằng tài sản tự làm.
  Dòng copyright trên màn khởi động cũng cần đổi.

## 8. Cấu trúc thư mục

```
E-Dra-EK375-Pro/
├─ Cargo.toml              thư viện ek375 + ek375-cli
├─ src/
│  ├─ lib.rs, protocol.rs  mã hoá lệnh và báo cáo HID
│  ├─ device.rs            các thao tác cấp cao (keymap, đèn, giờ, đọc màu)
│  ├─ keymap.rs            81 phím vật lý + KeyAction 4 byte
│  ├─ transport.rs         trait Transport (có bản giả lập để test)
│  ├─ hid.rs               HidTransport dùng hidapi
│  └─ bin/ek375-cli.rs
├─ ui/                     ek375-ui (eframe/egui), workspace riêng
│  ├─ src/chrome.rs        khung cửa sổ, cột icon, tiêu đề
│  ├─ src/gditext.rs       vẽ chữ GDI+ ClearType (chỉ Windows)
│  ├─ src/screens/*.rs     9 màn hình
│  ├─ src/widgets/*.rs     bàn phím, bánh xe màu, thanh trượt, GIF...
│  ├─ assets/lang/*.json   chuỗi tiếng Việt và tiếng Anh
│  └─ tools/diff.py        so pixel với ảnh chuẩn
├─ docs/                   SPEC.md, UI.md, BUILD.md, ref-screens/
├─ tools/                  build-app.ps1 (build và đóng gói)
└─ LICENSE                 giấy phép MIT
```

## 9. Giấy phép

Mã nguồn của dự án được phát hành theo **giấy phép MIT**, xem [LICENSE](LICENSE).

Giấy phép này chỉ áp dụng cho mã nguồn và tài liệu trong repo. Tên, logo, ảnh, icon, font và
ảnh GIF của E-Dra (thư mục `E-Dra EK375Pro Driver/`, được nhúng vào bản build `ek375-ui`) là tài sản
của E-Dra, không thuộc giấy phép MIT và không được phát hành cùng dự án.
