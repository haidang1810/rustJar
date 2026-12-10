# rustJar

Giả lập game Java điện thoại (J2ME: CLDC 1.1 / MIDP 2.0) viết bằng Rust, thay cho MicroEmulator, với mục tiêu **rất nhẹ RAM và CPU**.

- Game online Việt (Ngọc Rồng, Hải Tặc Tí Hon…) chạy khoảng **15 MB RAM** mỗi game; MicroEmulator (JVM) cần 60–100 MB trở lên.
- Không cần cài Java. Một file chạy, không thư viện ngoài.
- Bản cửa sổ cho Windows, bản headless (không cửa sổ) cho Ubuntu Server, công cụ điều khiển kiểu adb để viết bot.

## Các thành phần

| File | Dùng để |
|---|---|
| `rustjar.exe` | Giả lập có cửa sổ (Windows): chơi game bằng chuột / bàn phím / bàn phím ảo |
| `rustjar-server` | Giả lập không cửa sổ (Linux, Windows): treo game trên VPS, chạy bot, test hàng loạt jar |
| `rustjar-ctl` | Điều khiển giả lập đang chạy từ dòng lệnh / script: bấm, vuốt, chụp màn hình, lưu trạng thái… |

## Chạy nhanh

**Chơi game (Windows):** mở `rustjar.exe`, vào **Tệp ▸ Mở file JAR...** hoặc kéo thả file `.jar` vào cửa sổ. Hoặc từ dòng lệnh:

```
rustjar.exe "D:\games\HaiTacTiHon.jar"
```

**Treo game trên Ubuntu Server:**

```sh
./rustjar-server run --ctl game.jar &      # chạy nền, cho phép điều khiển
./rustjar-ctl devices                      # xem các game đang chạy
./rustjar-ctl tap 120 200                  # bấm vào màn hình game
./rustjar-ctl screencap man-hinh.png       # chụp màn hình
```

**Test nhiều game một lúc:**

```sh
./rustjar-server compat --out bao-cao ./thu-muc-jar/
```

## Tài liệu

- [Hướng dẫn sử dụng bản cửa sổ](docs/huong-dan-su-dung.md): menu, phím, lưu / tải trạng thái, cài đặt.
- [rustjar-ctl: điều khiển và viết bot](docs/rustjar-ctl.md): danh sách lệnh, file kịch bản, giao thức để viết bot bằng ngôn ngữ khác.
- [rustjar-server: bản không cửa sổ, chạy trên VPS](docs/rustjar-server.md): chạy game, bảng tương thích, build cho Linux.
- [Phát triển](docs/phat-trien.md): kiến trúc, build, test, biến môi trường để gỡ lỗi.
- [Báo cáo thiết kế ban đầu](J2ME-Emulator-Rust-Bao-cao.md): mục tiêu, kiến trúc, lộ trình, số đo.

## Build

Cần Rust (bản ổn định mới) và, chỉ khi sửa thư viện Java dựng sẵn, JDK 8.

```sh
cargo build --release                # target/release/rustjar.exe, rustjar-server.exe, rustjar-ctl.exe
sh tools/build-linux.sh              # dist/linux/rustjar-server, rustjar-ctl (Linux, liên kết tĩnh)
cargo test --release
```

## Hỗ trợ

- CLDC 1.1, MIDP 2.0: Canvas, Graphics, Image (PNG), Font tiếng Việt, Form / TextBox / List / Alert, RecordStore (lưu game), `lcdui.game` (GameCanvas, Sprite, TiledLayer, LayerManager).
- Mạng: `socket://`, `http://` (chưa có `https://`).
- Âm thanh (MMAPI): WAV, MIDI, chuỗi tone, `Manager.playTone`.
- Một số API Java SE mà game build bằng JDK desktop hay dùng (StringBuilder, ArrayList, HashMap, String.format, reflection cơ bản…).
- Không làm: Nokia UI API (`com.nokia.mid.ui`), bản cửa sổ cho Linux (X11) để sau.
