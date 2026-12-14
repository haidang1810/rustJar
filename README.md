<div align="center">

# rustJar

**Giả lập game Java điện thoại (J2ME) viết bằng Rust: nhẹ, nhanh, không cần cài Java.**

[![Release](https://img.shields.io/github/v/release/haidang1810/rustJar?label=t%E1%BA%A3i%20v%E1%BB%81)](https://github.com/haidang1810/rustJar/releases/latest)
![Nền tảng](https://img.shields.io/badge/n%E1%BB%81n%20t%E1%BA%A3ng-Windows%20%7C%20Linux-blue)
![CLDC 1.1 / MIDP 2.0](https://img.shields.io/badge/J2ME-CLDC%201.1%20%2F%20MIDP%202.0-orange)
![Rust](https://img.shields.io/badge/Rust-stable-b7410e)

</div>

rustJar chạy file `.jar` của điện thoại Java đời cũ (CLDC 1.1 / MIDP 2.0) trên máy tính và máy chủ. Mục tiêu là thay MicroEmulator, với chi phí RAM và CPU thấp hơn nhiều, để chơi hoặc treo nhiều game cùng lúc.

## Điểm nổi bật

- **Nhẹ.** Một game online Việt (Ngọc Rồng, Hải Tặc Tí Hon…) dùng khoảng **15 MB RAM**. MicroEmulator chạy trên JVM cần từ 60–100 MB trở lên.
- **Không phụ thuộc.** Mỗi công cụ là một file chạy duy nhất. Không cần cài Java, không cần thư viện ngoài. Bản Linux liên kết tĩnh.
- **Máy ảo tự viết.** Gồm đọc class, thông dịch bytecode có tối ưu (quickening, inline cache, gộp lệnh), heap và GC riêng, luồng Java, cùng thư viện chuẩn MIDP nhúng sẵn.
- **Có ba cách dùng:**
  - chơi bằng cửa sổ trên Windows;
  - treo game không cửa sổ trên VPS;
  - điều khiển từ dòng lệnh kiểu `adb` để viết bot.
- **Tiết kiệm CPU khi treo game.** Chế độ `--paint-fps` giảm 33–45% CPU khi không ai xem màn hình; có thể đặt trần CPU và RAM cho từng game.
- **Hỗ trợ tiếng Việt.** Có font tiếng Việt, gõ chữ bằng bàn phím hoặc dán từ clipboard, và nhận được Unikey.

## Tải về

Vào trang [**Releases**](https://github.com/haidang1810/rustJar/releases/latest) để tải bản mới nhất:

| Gói | Nội dung |
|---|---|
| `rustjar-<phiên bản>-windows-x64.zip` | `rustjar.exe` (bản cửa sổ), `rustjar-server.exe`, `rustjar-ctl.exe` |
| `rustjar-<phiên bản>-linux-x64.tar.gz` | `rustjar-server`, `rustjar-ctl` (liên kết tĩnh, chạy trên mọi bản Linux x86_64) |

Giải nén ra là dùng được, không cần cài đặt.

## Bắt đầu nhanh

### Chơi game trên Windows

Mở `rustjar.exe`, rồi vào **Tệp ▸ Mở file JAR…** hoặc kéo thả file `.jar` vào cửa sổ. Cũng có thể mở từ dòng lệnh:

```bat
rustjar.exe "D:\games\HaiTacTiHon.jar"
```

| Phím trên máy tính | Phím trên điện thoại |
|---|---|
| Mũi tên | Lên / xuống / trái / phải |
| Enter | OK (Fire) |
| F1 / F2 (hoặc Esc) | Phím mềm trái / phải |
| 0–9, `*`, `/` trên bàn phím số | Phím số, `*`, `#` |
| Delete | C (xoá) |
| Ctrl+V | Dán chữ vào ô nhập |

Bản cửa sổ có thêm:
- bàn phím ảo;
- phóng to x1–x4 và chọn kích thước màn hình (128×160 → 480×800);
- tạm dừng và tăng tốc x0.5–x8;
- lưu / tải trạng thái (save state).

Xem chi tiết trong [Hướng dẫn sử dụng](docs/huong-dan-su-dung.md).

### Treo game trên máy chủ Linux

```sh
./rustjar-server run --ctl --saves ./saves game.jar &   # chạy nền, giữ save, cho phép điều khiển
./rustjar-ctl devices                                   # liệt kê các game đang chạy
./rustjar-ctl tap 120 200                               # chạm vào màn hình game
./rustjar-ctl screencap man-hinh.png                    # chụp màn hình
```

Khi không ai xem màn hình, thêm `--paint-fps 5` để giảm CPU. Có thể giới hạn tài nguyên cho từng game bằng `--cpu-limit` và `--max-memory`. Cách chạy như dịch vụ systemd nằm trong tài liệu [rustjar-server](docs/rustjar-server.md).

### Viết bot

`rustjar-ctl` có các lệnh bấm phím, chạm, vuốt, gõ chữ, chụp màn hình, lưu / tải trạng thái, và chạy được file kịch bản. Bot viết bằng ngôn ngữ khác (Python, Node…) có thể nói chuyện trực tiếp với giả lập qua một giao thức TCP dạng dòng lệnh đơn giản. Xem [rustjar-ctl](docs/rustjar-ctl.md).

### Kiểm tra tương thích hàng loạt

```sh
./rustjar-server compat --out bao-cao ./thu-muc-jar/   # chạy thử từng jar, xuất bảng kết quả
./rustjar-server analyze game.jar                      # liệt kê API mà game dùng nhưng giả lập chưa có
```

## Mức độ hỗ trợ

| Nhóm | Hỗ trợ |
|---|---|
| Nền tảng | CLDC 1.1, MIDP 2.0 |
| Giao diện | `Canvas`, `Graphics`, `Image` (PNG), `Form`, `TextBox`, `List`, `Alert`, font tiếng Việt |
| Game API | `GameCanvas`, `Sprite`, `TiledLayer`, `LayerManager` |
| Lưu trữ | `RecordStore` (save game ghi ra file) |
| Mạng | `socket://`, `http://` |
| Âm thanh (MMAPI) | WAV, MIDI, chuỗi tone, `Manager.playTone` |
| Java SE thường gặp | `StringBuilder`, `ArrayList`, `HashMap`, `String.format`, reflection cơ bản… |

**Chưa hỗ trợ:**
- `https://`
- Nokia UI API (`com.nokia.mid.ui`)
- bản cửa sổ cho Linux (X11)

## Tài liệu

| Tài liệu | Nội dung |
|---|---|
| [Hướng dẫn sử dụng](docs/huong-dan-su-dung.md) | Menu, phím, lưu / tải trạng thái, âm thanh, nơi lưu dữ liệu |
| [rustjar-server](docs/rustjar-server.md) | Chạy game không cửa sổ, systemd, tiết kiệm CPU, test hàng loạt |
| [rustjar-ctl](docs/rustjar-ctl.md) | Danh sách lệnh, file kịch bản, giao thức để viết bot |
| [Phát triển](docs/phat-trien.md) | Kiến trúc, build, test, biến môi trường để gỡ lỗi |
| [Báo cáo thiết kế](J2ME-Emulator-Rust-Bao-cao.md) | Mục tiêu, kiến trúc, lộ trình, số đo ban đầu |

## Build từ mã nguồn

Cần Rust bản ổn định mới. JDK 8 chỉ cần khi sửa thư viện Java dựng sẵn (`crates/j2me-core/rt`).

```sh
cargo build --release      # target/release/rustjar.exe, rustjar-server.exe, rustjar-ctl.exe
cargo test --release
sh tools/build-linux.sh    # dist/linux/rustjar-server, rustjar-ctl (build chéo từ Windows, không cần toolchain Linux)
```

## Cấu trúc dự án

```
crates/
  j2me-core/     máy ảo: đọc class, thông dịch, heap + GC, luồng, native, thư viện MIDP (rt.jar)
  j2me-host/     phần dùng chung giữa các hệ điều hành: jar, save, TCP, PNG, font, save state, điều khiển từ xa
  j2me-desktop/  rustjar.exe: cửa sổ Win32, âm thanh waveOut / midiOut
  j2me-server/   rustjar-server: bản không cửa sổ cho Linux / Windows
  rustjar-ctl/   rustjar-ctl: công cụ điều khiển
tools/           script build rt.jar, fixture test, bản Linux
docs/            tài liệu
```

## Giấy phép

Font DejaVu nhúng trong chương trình dùng giấy phép DejaVu Fonts, xem [`crates/j2me-host/fonts/LICENSE-DejaVu.txt`](crates/j2me-host/fonts/LICENSE-DejaVu.txt).

rustJar chỉ là trình giả lập và không kèm theo game nào. Quyền với các file `.jar` thuộc về chủ sở hữu của chúng.
