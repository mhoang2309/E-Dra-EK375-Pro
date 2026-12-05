EK375 Keyboard Manager - phiên bản {VERSION}
==============================================

Đây là công cụ mở để điều khiển bàn phím E-Dra EK375 Pro. Không cần cài Python hay Rust:
chỉ cần chạy EK375.exe.


1. CÁCH CHẠY
------------
1. Giải nén file zip vào một thư mục (hoặc dùng trực tiếp thư mục này).
2. Chạy EK375.exe.
3. Cắm bàn phím E-Dra EK375 Pro bằng cáp USB. Ở góc dưới bên trái:
   - "Keyboard connected": đã kết nối.
   - "No keyboard": chưa thấy bàn phím. Ứng dụng tự thử lại mỗi 2 giây.
   Ứng dụng chỉ tìm bàn phím cắm cáp, không dùng đầu thu 2.4G.
   Khi chưa có bàn phím, màn hình đầu hiện bàn phím đen trắng và không bấm vào được.
   Khi đã kết nối, bấm vào hình bàn phím để vào các trang chỉnh sửa. Rút cáp thì
   ứng dụng quay về màn hình đầu.
4. Chỉ chạy được một cửa sổ cùng lúc. Mở lần thứ hai sẽ đưa cửa sổ đang chạy
   lên trước (hoặc hiện thông báo nếu không tìm thấy cửa sổ đó).
5. Nút đóng (X) không thoát ứng dụng mà ẩn nó xuống khay hệ thống (cạnh đồng hồ,
   có thể nằm trong mũi tên ^). Ứng dụng vẫn chạy nền: đèn theo nhạc và hiệu ứng
   đèn tuỳ chỉnh đang chạy vẫn tiếp tục. Bấm vào icon EK375 ở khay (hoặc chuột phải >
   "Mở EK375") để hiện lại cửa sổ. Muốn thoát hẳn: chuột phải icon > "Thoát".


2. CHẾ ĐỘ THỬ NGHIỆM (MẶC ĐỊNH)
--------------------------------
Mặc định ứng dụng ở chế độ thử nghiệm (dry-run): mọi lệnh ghi chỉ được ghi vào nhật ký,
KHÔNG gửi tới bàn phím. Việc đọc dữ liệu từ bàn phím (ví dụ màu đèn từng phím) vẫn
lấy từ bàn phím thật. Dòng trạng thái dưới cùng hiện "[dry-run]" khi đang ở chế độ này.


3. CÁCH BẬT GỬI LỆNH THẬT TỚI BÀN PHÍM
---------------------------------------
Cách 1 (khuyên dùng): mở màn hình 09 (Cài đặt), đánh dấu ô
"Gửi lệnh thật tới bàn phím (thử nghiệm)" ở cột trái, bên dưới các nút đặt lại.
- Lựa chọn được lưu trong %APPDATA%\ek375\settings.json và giữ lại sau khi khởi động lại.
- Bỏ dấu ô để quay lại chế độ thử nghiệm.

Cách 2 (dùng khi cần ghi đè lúc khởi động): đặt biến môi trường trước khi chạy:
- EK375_DRY_RUN=0  gửi lệnh thật ngay khi khởi động.
- EK375_DRY_RUN=1  luôn chế độ thử nghiệm, kể cả khi ô đã được đánh dấu.

Lưu ý:
- Lệnh cài đặt hệ thống (0x17: chế độ game, Alt+Tab, Alt+F4, phím Windows, thời gian
  phản hồi) vẫn luôn chạy thử, chưa gửi thật, dù ô đã được bật.
- Chỉ bật gửi thật khi bạn đã hiểu rõ thao tác sẽ làm thay đổi bàn phím.
  Khi xong, nên bỏ dấu ô.
- Nên giữ cáp cắm ổn định trong lúc ứng dụng đang gửi lệnh.


4. CÀI ĐẶT VÀO MÁY (TÙY CHỌN)
-----------------------------
Từ thư mục mã nguồn, chạy trong PowerShell:
    tools\build-app.ps1 -Install
Lệnh này copy ứng dụng vào %LOCALAPPDATA%\Programs\EK375 và tạo lối tắt trong
Start Menu và trên Desktop.

Gỡ cài đặt:
    tools\build-app.ps1 -Uninstall
Thư mục cài đặt và lối tắt sẽ bị xóa. Cài đặt của người dùng trong %APPDATA%\ek375
được giữ lại; xóa thủ công nếu muốn.


5. THƯ MỤC NÀY
--------------
- EK375.exe   ứng dụng (một file, không cần DLL phụ).
- README.txt  tài liệu này.
