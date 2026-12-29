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

## Tham khảo lệnh

### `rustjar` (bản cửa sổ)

```
rustjar [tùy chọn] [game.jar]
  --size WxH        kích thước màn hình (mặc định 240x320)
  --scale N         phóng to cửa sổ xN
  --midlet LỚP      chọn MIDlet (mặc định: MIDlet-1 trong manifest)

rustjar --analyze game.jar [--missing]   liệt kê API game dùng mà giả lập chưa có
```

### `rustjar-server` (không cửa sổ)

```
rustjar-server run [tùy chọn] game.jar
  --ctl             cho phép điều khiển bằng rustjar-ctl (chạy theo đồng hồ thật)
  --saves THƯ_MỤC   lưu save game vào thư mục này (mặc định: trong bộ nhớ, MẤT khi tắt)
  --stdin           nhận lệnh từ stdin: tap X Y, key MÃ, type CHỮ, shot FILE, save FILE, load FILE, quit
  --realtime        theo đồng hồ thật (game online cần); --ctl và --stdin tự bật
  --keep-alive      game lỗi hoặc tự thoát thì tự chạy lại, giữ save
  --cpu-limit N     dùng tối đa N% một nhân CPU
  --max-memory MB   RAM của tiến trình vượt MB thì dừng (có --keep-alive thì chạy lại)
  --max-heap MB     dữ liệu sống của game vượt MB thì dừng
  --paint-fps N     chỉ vẽ tối đa N lần / giây (tiết kiệm CPU khi không ai xem)
  --draw none       bỏ phần tô pixel (ảnh chụp không cập nhật)
  --size WxH        kích thước màn hình (mặc định 240x320)
  --midlet LỚP      chọn MIDlet
  --ms N            dừng sau N mili giây
  --shot out.png    lưu màn hình cuối; --every N lưu thêm mỗi N ms
  --tap x,y@ms  --key mã@ms  --type chữ@ms     thao tác hẹn giờ (lặp lại được)

rustjar-server compat [--ms N] [--out THƯ_MỤC] [--jobs N] [--realtime] <jar hoặc thư mục>...
rustjar-server analyze game.jar [--missing]
```

Treo lâu dài thì luôn dùng `--saves`, **mỗi tài khoản một thư mục riêng**.

### `rustjar-ctl` (điều khiển giả lập đang chạy)

```
rustjar-ctl devices                 liệt kê giả lập đang chạy
rustjar-ctl [-s THIẾT_BỊ] LỆNH ...  THIẾT_BỊ: số thứ tự, pid hoặc một phần tên game
```

Toạ độ tính theo pixel của màn hình game (240×320 mặc định), góc trên trái là `0 0`.

| Lệnh | Tác dụng |
|---|---|
| `info` | Tên game, kích thước màn hình, thời gian game, tốc độ, FPS, heap, RAM, pid |
| `tap X Y` | Chạm rồi nhả |
| `down X Y` / `move X Y` / `up X Y` | Chạm giữ / kéo / nhả |
| `swipe X1 Y1 X2 Y2 [MS]` | Vuốt trong MS mili giây (mặc định 300) |
| `key PHÍM` / `keydown PHÍM` / `keyup PHÍM` | Bấm / giữ / nhả phím |
| `longpress PHÍM MS` | Giữ phím MS mili giây |
| `type CHỮ` | Gõ chữ vào ô nhập đang mở |
| `screencap FILE.png` | Chụp màn hình (`-` để ghi ra stdout) |
| `pixel X Y` | Màu điểm ảnh dạng `RRGGBB` |
| `frame SEQ` | Lấy khung hình mới nếu màn hình đã đổi (dùng để phát hình) |
| `render FPS` | Vẽ tối đa FPS lần / giây (0: mọi khung) |
| `cpu PHẦN_TRĂM` | Đổi giới hạn CPU khi đang chạy (chỉ `rustjar-server`) |
| `peek LỚP[.TRƯỜNG\|[i]]...` / `poke ĐƯỜNG_DẪN GIÁ_TRỊ` | Đọc / ghi biến của game |
| `classes [CHỮ]` | Các lớp game đã nạp (có chứa CHỮ) |
| `call LỚP.HÀM[(DESC)] [THAM_SỐ...]` / `spawn ...` | Chạy một hàm của game ngay / trên luồng Java mới |
| `savestate [FILE]` / `loadstate [FILE \| latest]` | Lưu / tải toàn bộ trạng thái |
| `rms list` / `rms pull TÊN FILE` / `rms push TÊN FILE` / `rms rm TÊN` | Đọc / ghi / xoá save game (RecordStore) |
| `pause` / `resume` / `speed X` | Dừng / chạy tiếp / đổi tốc độ đồng hồ game (0.25–8) |
| `logcat` | Theo dõi log của game (System.out / System.err) |
| `open JAR` / `restart` | Mở game khác / khởi động lại (chỉ bản cửa sổ) |
| `quit` | Đóng giả lập (game được báo để kịp lưu) |
| `shell [FILE]` | Chạy kịch bản từ file hoặc stdin (xem dưới) |

**Tên phím:**
- `up` `down` `left` `right`
- `fire` (hoặc `ok`)
- `soft1` (phím mềm trái), `soft2` (phím mềm phải)
- `clear`, `star` (`*`), `pound` (`#`), `0`..`9`
- hoặc mã phím MIDP, ví dụ `-5`

Lệnh sai thì in `error: …` và trả mã thoát 1.

### Kịch bản `shell`

`rustjar-ctl shell` chạy nhiều lệnh liên tiếp. Mỗi dòng là một lệnh trong bảng trên, cộng thêm:

| Lệnh | Tác dụng |
|---|---|
| `wait MS` | Chờ MS mili giây (thời gian thật) |
| `echo CHỮ` | In ra màn hình |
| `# …` | Chú thích: cả dòng bắt đầu bằng `#`, hoặc cuối dòng sau ` # ` (có dấu cách hai bên, nên `key #` vẫn là bấm phím #). Dòng `type` / `echo` giữ nguyên chữ |

Ví dụ `vao-game.txt`:

```
# Vào game từ màn hình đầu
echo bắt đầu
wait 8000
tap 120 305        # nút Chơi
wait 2500
tap 90 225         # chọn nhân vật
wait 3000
screencap vao-game.png
pixel 10 10
```

```sh
rustjar-ctl -s haitac shell vao-game.txt
```

Khi không có tên file, `shell` đọc lệnh từ stdin và **mỗi lệnh trả đúng một dòng**: kết quả của lệnh, `OK` nếu lệnh không có gì để in (`tap`, `key`, `wait`…), hoặc `ERR …` khi lỗi. Nhờ vậy chương trình khác có thể chạy `rustjar-ctl shell` làm tiến trình con và trao đổi qua stdin / stdout, ví dụ trong Python:

```python
import subprocess
ctl = subprocess.Popen(["rustjar-ctl", "-s", "haitac", "shell"],
                       stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)

def cmd(line):
    ctl.stdin.write(line + "\n")
    return ctl.stdout.readline().strip()

cmd("tap 120 305")
if cmd("pixel 10 10") == "FF0000":
    cmd("key fire")
```

Cần nhanh hơn nữa thì nói chuyện trực tiếp với giả lập qua TCP. Xem [giao thức trong rustjar-ctl](docs/rustjar-ctl.md#giao-thức).

## Mức độ hỗ trợ

| Nhóm | Hỗ trợ |
|---|---|
| Nền tảng | CLDC 1.1, MIDP 2.0 |
| Giao diện | `Canvas`, `Graphics`, `Image` (PNG), `Form`, `TextBox`, `List`, `Alert`, font tiếng Việt |
| Game API | `GameCanvas`, `Sprite`, `TiledLayer`, `LayerManager` |
| Lưu trữ | `RecordStore` (save game ghi ra file) |
| Mạng | `socket://`, `http://` |
| Âm thanh (MMAPI) | WAV, MIDI, chuỗi tone, `Manager.playTone` |
| Java SE thường gặp | `StringBuilder`, `ArrayList`, `HashMap`, `WeakHashMap`, `String.format`, `CRC32`, luồng đọc và ghi có bộ đệm, reflection cơ bản |
| Đa luồng | Một số phương thức của `ThreadLocal`, `LinkedBlockingDeque`, `ConcurrentHashMap`, `CopyOnWriteArrayList`, `ReentrantLock` và bộ hẹn giờ dùng một luồng |

rustJar chỉ triển khai một phần API Java SE. Game có thể lưu dữ liệu lâu dài bằng `RecordStore` (RMS). Các lớp `java.io.File` và `FileOutputStream` không cho game ghi trực tiếp ra hệ thống tệp của máy.

**Chưa hỗ trợ:**
- MP3 (`audio/mpeg`)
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
