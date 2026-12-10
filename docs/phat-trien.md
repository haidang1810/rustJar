# Phát triển rustJar

## Cấu trúc

```
crates/
  j2me-core/      máy ảo: không gọi hệ điều hành, mọi thứ bên ngoài qua trait Platform / Host
    src/          Rust: đọc class, giải mã bytecode, thông dịch, heap + GC, luồng, native
    rt/src/       thư viện chuẩn viết bằng Java (java.lang, java.util, MIDP, MMAPI, lcdui.game…)
    rt/rt.jar     thư viện đó đã biên dịch (tools/build-rt.sh), nhúng vào file chạy
    tests/        test: chương trình Java mẫu so với JVM thật, MIDlet mẫu
  j2me-host/      dịch vụ máy chủ chạy trên mọi hệ điều hành: mở jar, save game ra file, TCP,
                  PNG, chạy không cửa sổ, save state, điều khiển từ xa (control.rs)
  j2me-desktop/   rustjar.exe: cửa sổ Win32, font GDI, âm thanh waveOut / midiOut
  j2me-server/    rustjar-server: không cửa sổ, Linux / Windows
  rustjar-ctl/    rustjar-ctl: công cụ điều khiển
tools/
  build-rt.sh         biên dịch rt/src thành rt.jar (cần JDK 8)
  compile-fixtures.sh biên dịch chương trình test và lấy kết quả chuẩn từ JVM thật
  build-linux.sh      build bản Linux liên kết tĩnh vào dist/linux
```

Tên crate (`j2me-*`) là tên bên trong; tên người dùng thấy là rustJar.

### Máy ảo (`j2me-core`)

| File | Nội dung |
|---|---|
| `classfile.rs` | Đọc file class; hằng số 8 byte |
| `decode.rs` | Bytecode → lệnh nội bộ (`Insn`, 8 byte), gộp lệnh hay đi cùng (`Load2`, `LoadField`) |
| `interp.rs` | Vòng lặp thông dịch, gọi hàm, ngoại lệ |
| `class.rs` | Nạp / liên kết class, vtable, resolve hằng số (bảng resolve chỉ cho hằng số cần) |
| `heap.rs`, `thin.rs` | Object: ô 24 byte, dữ liệu sau con trỏ 8 byte (`Thin<T>`); field là word 32 bit theo kiểu |
| `gc.rs` | Mark-sweep; chạy khi heap tăng thêm 1/8 lượng đang sống (tối thiểu 1 MB) |
| `sched.rs` | Luồng xanh (green thread), monitor, sleep / wait, chờ sự kiện / mạng |
| `natives/` | Hàm native: `lang.rs`, `string.rs`, `rt.rs` (java.*), `midp.rs` (vẽ, ảnh, font, RMS, socket), `media.rs` (âm thanh) |
| `platform.rs` | Trait `Platform` (font, RMS, mạng, âm thanh) mà host cung cấp; `Input`, mã phím |
| `audio.rs` | Giải mã WAV, MIDI, chuỗi tone |
| `snapshot.rs` | Save state: ghi / đọc toàn bộ máy ảo |
| `png.rs` | Giải mã PNG (ảnh bảng màu giữ 1 byte / điểm) |
| `analyze.rs` | Liệt kê API game dùng mà giả lập chưa có |

Nguyên tắc:
- Lõi không có `static` toàn cục, không gọi hệ điều hành: một `Vm` là một struct, host gọi `vm.run_until(thời_gian, host)` và nhận khung hình / log qua `Host`.
- Thời gian là thời gian ảo do host đưa vào: chạy nhanh hơn thật được (test, tốc độ x8), tạm dừng được.
- Code giải mã bị bỏ sau 30 giây không dùng và đọc lại từ jar khi cần (tiết kiệm RAM).
- MIDP viết bằng Java trong `rt/src`, chỉ phần nặng (vẽ, giải mã ảnh, chuỗi) là native Rust.

### Thêm / sửa API Java

1. Sửa hoặc thêm file trong `crates/j2me-core/rt/src/...`.
2. Hàm `native`: thêm vào bảng `NATIVES` trong `natives/rt.rs`, `midp.rs` hoặc `media.rs` (test `rt_natives_match_declarations` báo nếu thiếu hoặc sai kiểu).
3. `sh tools/build-rt.sh` rồi `cargo build` (rt.jar được nhúng lúc build).

## Build và test

```sh
cargo build --release
cargo test --release
cargo clippy --release --all-targets
sh tools/build-linux.sh
```

Test chính (`crates/j2me-core/tests/fixtures.rs`):
- Chương trình Java mẫu (`tests/fixtures/*.java`) chạy trên rustJar, kết quả so từng dòng với JVM thật (`*.expected`, do `tools/compile-fixtures.sh` tạo).
- Cùng các chương trình đó chạy với GC liên tục và bỏ code liên tục; và bị lưu / tải trạng thái sang máy ảo mới hàng trăm lần giữa chừng.
- MIDlet mẫu: vẽ, phím, chuột, RMS, ô nhập, GameCanvas, `lcdui.game` (`GameTest.expected` theo spec MIDP; MicroEmulator làm sai phần xoay sprite), HTTP (máy chủ giả trong bộ nhớ), phím mềm.

## Biến môi trường để gỡ lỗi

Đặt trước khi chạy `rustjar` (hoặc `rustjar --shot`):

| Biến | Tác dụng |
|---|---|
| `J2ME_PROFILE=1` | Thời gian GC, native chậm nhất, hàm nóng, heap theo loại, RAM theo thời gian |
| `J2ME_TRACE=1` | In mọi ngoại lệ Java khi được ném, kèm vị trí |
| `J2ME_LOGCALL=lớp.hàm,...` | In mỗi lần gọi các hàm này, kèm tham số và nơi gọi |
| `J2ME_WATCH=lớp.field,...` | In mỗi lần ghi vào các field này |
| `J2ME_NETLOG=1` | In thời điểm và độ dài mỗi lần gửi / nhận mạng |
| `J2ME_DEBUG_TEXT=1` | In nội dung ô nhập mỗi lần game đọc (mật khẩu được che) |
| `J2ME_STATS=1` | Thống kê khi thoát |
| `J2ME_NO_EVICT=1` | Không bỏ code không dùng (để so RAM) |
| `J2ME_GC_MIN_KB`, `J2ME_GC_DIV` | Ngưỡng GC: tối thiểu (KB) và phần tăng thêm (live / DIV) |
| `J2ME_SOUND=1` | Bật tiếng khi chạy `--shot` |
| `J2ME_NO_MANIFEST=1` (lúc build) | Không nhúng manifest Segment Heap (để so RAM) |

Ví dụ đo một cảnh nặng 60 giây với save thật:

```sh
J2ME_PROFILE=1 rustjar --real-saves --shot out.png --ms 60000 --tap 120,305@8500 game.jar
```
