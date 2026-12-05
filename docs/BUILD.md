# Build và đóng gói EK375 Keyboard Manager (Windows)

Tài liệu này đi từ máy trắng đến file `EK375-<phiên bản>-win64.zip`. Mọi lệnh chạy trong
**PowerShell**, tại thư mục gốc repo (`E-Dra-EK375-Pro\`), trừ khi ghi khác.

---

## 1. Chuẩn bị máy (làm một lần)

| Cần có | Cách cài / kiểm tra |
|---|---|
| Windows 10/11 x64 | — |
| Rust (toolchain MSVC, stable ≥ 1.75) | Cài từ <https://rustup.rs>, rồi `rustup default stable`. Kiểm tra: `cargo --version` |
| Visual Studio Build Tools, thành phần **Desktop development with C++** | rustup nhắc cài khi thiếu. Cần `link.exe` và `rc.exe` (Windows SDK) để nhúng icon vào exe |
| Thư mục app gốc `E-Dra EK375Pro Driver\` ở gốc repo | Chép nguyên thư mục cài đặt của E-Dra vào, giữ đúng tên. Phải có `E-Dra EK375Pro Driver\skins\theme1\keyboard\img_keyboard_k870T.png` |
| Python 3.10+ (không bắt buộc) | Chỉ để so pixel bằng `ui\tools\diff.py` |

Ảnh, font và icon của giao diện được **nhúng vào exe lúc build** từ thư mục app gốc. Vì vậy
exe sau khi build chạy một mình được, không cần thư mục đó nữa.

> **Bản quyền:** các file trong `E-Dra EK375Pro Driver\` là tài sản của E-Dra. Không commit
> thư mục này (đã có trong `.gitignore`) và không phát hành công khai gói zip có nhúng các file đó.
> Gói zip chỉ dùng trong nội bộ / cho máy của bạn.

Lần build đầu tải và biên dịch các thư viện nên mất vài phút. Các lần sau chỉ vài giây.

---

## 2. Build và đóng gói bằng một lệnh

```powershell
powershell -ExecutionPolicy Bypass -File tools\build-app.ps1
```

Script làm theo thứ tự:

1. **Prerequisites:** kiểm tra có `cargo`, có thư mục app gốc, đọc phiên bản từ `Cargo.toml` ở gốc dự án.
2. **Tests:** chạy test thư viện + CLI (gốc repo), rồi test giao diện (`ui\`). Không cần bàn phím.
3. **Release build:** `cargo build --release` trong `ui\` ra `ui\target\release\ek375-ui.exe`.
4. **Packaging:** xoá rồi tạo lại `dist\EK375\`, chép exe thành `EK375.exe`, tạo `README.txt`
   (từ mẫu `tools\README.vi.txt`, thay `{VERSION}`, lưu UTF-8 có BOM để Notepad hiện đúng tiếng Việt).
5. **Zip:** nén `dist\EK375\` thành `dist\EK375-<phiên bản>-win64.zip`.
6. **Produced:** in đường dẫn và kích thước các file đã tạo.

### Các tuỳ chọn

| Lệnh | Tác dụng |
|---|---|
| `tools\build-app.ps1` | Test + build + đóng gói |
| `tools\build-app.ps1 -SkipTests` | Bỏ qua bước test (nhanh hơn, dùng khi vừa chạy test xong) |
| `tools\build-app.ps1 -CloseRunning` | Nếu EK375.exe đang chạy từ thư mục sắp bị thay, tự đóng nó trước (đóng cửa sổ, đợi 5 giây, rồi mới buộc dừng) |
| `tools\build-app.ps1 -Install` | Build + đóng gói, rồi cài vào `%LOCALAPPDATA%\Programs\EK375` và tạo lối tắt ở Start Menu + Desktop |
| `tools\build-app.ps1 -Uninstall` | Gỡ bản đã cài và các lối tắt (không cần build) |

Các tuỳ chọn ghép được, ví dụ `tools\build-app.ps1 -SkipTests -CloseRunning -Install`.

Script **không bao giờ** đụng tới `%APPDATA%\ek375` (cài đặt, cấu hình phím, macro, cấu hình đèn
của người dùng).

---

## 3. Kết quả

```
dist\
  EK375\
    EK375.exe        ứng dụng, một file duy nhất (không cần DLL), có icon + thông tin phiên bản
    README.txt       hướng dẫn cho người dùng (tiếng Việt)
  EK375-0.1.0-win64.zip
```

- `dist\` nằm trong `.gitignore`, không commit.
- Exe là ứng dụng GUI: mở từ Explorer thì không có cửa sổ console. Mở từ terminal thì thông báo
  của luồng thiết bị (`device: ...`, `dry-run ...`) vẫn in ra terminal đó.
- Build release dùng `opt-level = 3`, `lto = "thin"`, `codegen-units = 1`, `strip = true`
  (xem `ui\Cargo.toml`). Icon lấy từ `ui\assets\app.ico`, nhúng bằng `ui\build.rs`.

---

## 4. Kiểm tra gói trước khi gửi đi

1. Giải nén zip vào một thư mục khác (ví dụ Desktop) và chạy `EK375.exe` từ đó.
2. **Chưa cắm bàn phím:** màn hình đầu hiện bàn phím đen trắng, không bấm vào được, có dòng
   "Chưa kết nối bàn phím". Góc dưới trái ghi "No keyboard".
3. **Cắm cáp USB:** trong khoảng 2 giây hình bàn phím có màu, góc dưới trái ghi "Keyboard connected".
   Bấm vào hình bàn phím để vào các trang chỉnh sửa.
4. **Rút cáp khi đang ở một trang:** app quay về màn hình đầu trong khoảng 1 giây.
5. Mở `EK375.exe` lần thứ hai: cửa sổ đang chạy được đưa lên trước, không mở thêm cửa sổ.
6. Bấm nút đóng (X): cửa sổ ẩn đi, icon EK375 vẫn ở khay hệ thống (macOS: thanh menu). Bấm icon
   (hoặc menu "Mở EK375") thì cửa sổ hiện lại. Nếu lúc đóng đang ở trang Đèn theo nhạc hoặc Đèn tuỳ
   chỉnh, đèn vẫn tiếp tục chạy. Menu "Thoát" mới tắt hẳn app.
7. Mặc định là chế độ thử (dry-run): góc dưới trái có `[dry-run]`, các lệnh ghi không được gửi.
   Chỉ bật "Gửi lệnh thật" ở trang Cài đặt khi đang theo dõi bàn phím.

Nên đóng app gốc của E-Dra (`DeviceDriver.exe`, kể cả icon dưới khay hệ thống) trước khi thử để hai
chương trình không tranh nhau bàn phím.

---

## 5. Ra phiên bản mới

1. Sửa `version = "x.y.z"` trong `Cargo.toml` ở gốc dự án, và ghi cùng số đó vào `ui\Cargo.toml`
   (build báo lỗi nếu hai số khác nhau). Số phiên bản trên màn hình khởi động (`ver: x.y.z`), trong
   thông tin file `EK375.exe`, tên zip và `README.txt` đều lấy từ đây.
2. Cập nhật `tools\README.vi.txt` nếu hành vi cho người dùng thay đổi.
3. Chạy `tools\build-app.ps1` (có test).
4. Kiểm tra gói theo mục 4.
5. Commit thay đổi mã nguồn. **Không** commit `dist\` hay thư mục app gốc.

---

## 6. Build từng phần (khi phát triển)

```powershell
# Thư viện + CLI (gốc repo)
cargo build --release
cargo test

# Giao diện: ui\ là crate riêng (có [workspace] riêng), phải chạy cargo TRONG ui\
cd ui
cargo test --release
cargo run --release                         # mở app
cargo run --release -- --lang 1033          # mở bằng tiếng Anh (1066 = tiếng Việt)
cargo run --release -- --no-device          # không dùng bàn phím: vào được mọi trang để xem giao diện
cargo run --release -- --screenshot 02 out.png          # chụp một trang ra PNG 1200x720 rồi thoát
cargo run --release -- --screenshot splash-offline o.png # màn hình đầu khi chưa có bàn phím
```

Chạy thẳng `ui\target\release\ek375-ui.exe` cũng được. File này giống hệt `EK375.exe` trong gói,
chỉ khác tên.

---

## 7. Lỗi thường gặp

| Thông báo | Nguyên nhân và cách sửa |
|---|---|
| `EK375.exe is still running from the folder this script replaces: PID ...: ...\dist\EK375\EK375.exe` | App đang mở từ chính thư mục `dist\EK375` (hoặc thư mục cài đặt khi dùng `-Install`/`-Uninstall`), nên Windows khoá file và script không xoá được. Đóng cửa sổ app (nút X), hoặc `Stop-Process -Id <PID>`, hoặc chạy lại với `-CloseRunning`. Bản chạy ở nơi khác (ví dụ zip đã giải nén ra Desktop) không chặn build |
| `cargo not found` | Chưa cài Rust, hoặc chưa mở PowerShell mới sau khi cài |
| `Vendor folder missing or incomplete` | Thiếu thư mục `E-Dra EK375Pro Driver\` ở gốc repo, hoặc sai tên |
| `cargo test ... failed` | Một test bị hỏng: đọc dòng `FAILED` / `panicked` phía trên. Có thể build tạm bằng `-SkipTests`, nhưng không nên phát hành bản đó |
| `link.exe not found` / lỗi `rc.exe` | Thiếu Visual Studio Build Tools (Desktop development with C++) hoặc Windows SDK |
| `Compress-Archive` báo file đang dùng | Thường do Explorer hoặc phần mềm diệt virus đang mở zip cũ. Đóng chúng rồi chạy lại |
| `running scripts is disabled on this system` | Chạy qua `powershell -ExecutionPolicy Bypass -File tools\build-app.ps1` như trên, không gọi trực tiếp |
