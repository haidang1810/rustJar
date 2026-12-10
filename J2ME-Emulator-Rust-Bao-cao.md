# Giả lập J2ME bằng Rust — Báo cáo tổng hợp hướng làm

> Dự án mang tên **rustJar**. Tài liệu sử dụng và phát triển hiện tại: [README](README.md) và thư mục [docs](docs/). File này là báo cáo thiết kế ban đầu và nhật ký tiến độ.

## 1. Mục tiêu

Viết lại một trình giả lập J2ME (chạy file `.jar` / `.jad` của điện thoại đời cũ) bằng Rust, thay cho MicroEmulator, với các yêu cầu:

- Chạy native, không cần cài Java.
- **Siêu nhẹ, siêu mượt:** tốn cực kỳ ít RAM và CPU, nhẹ hơn MicroEmulator rất nhiều lần.
- **Hai cách chạy từ cùng một lõi:**
  - **Bản desktop:** chạy độc lập trên Windows và Ubuntu Desktop như một giả lập bình thường, có cửa sổ, âm thanh, điều khiển bằng bàn phím.
  - **Bản headless:** chạy trên Ubuntu Server không có giao diện.
- Kiến trúc chừa sẵn đường để sau này mở rộng (chạy nhiều máy giả lập trên một máy chủ, điều khiển từ xa) mà **không làm nặng** bản desktop. Phần mở rộng này chưa làm ở giai đoạn hiện tại.

---

## 2. Mốc so sánh: MicroEmulator

Số đo thực tế trên máy:

| Trạng thái | MicroEmulator | RAM chủ yếu dùng cho |
|---|---|---|
| Mở emulator, chưa chạy game | ~30 MB | Bản thân JVM (HotSpot, Swing/AWT, metaspace, code cache) |
| Mở game, màn hình đứng yên | ~60 MB | Class của game, ảnh giải mã thành `BufferedImage` 4 byte/pixel, buffer vẽ của Swing |
| Đang chơi (chạy, đánh nhau) | 100–130 MB, dao động | Phần lớn là rác chưa được GC dọn, heap Java phình ra |

Nhận xét: dữ liệu thật mà một game J2ME cần thường chỉ **1–4 MB**, vì game được viết cho máy có heap cỡ đó. Phần còn lại là chi phí của JVM desktop và cách GC dùng bộ nhớ "thoải mái".

Gợi ý đo đối thủ công bằng hơn: ép MicroEmulator chạy heap nhỏ để biết mức tối thiểu thật của nó.

```bash
java -Xmx8m -Xss256k -XX:+UseSerialGC -XX:TieredStopAtLevel=1 -jar microemulator.jar game.jar
```

---

## 3. Mục tiêu tài nguyên (mức cực đoan)

| Trạng thái | Mục tiêu |
|---|---|
| Mở emulator, chưa chạy game | **1,5–3 MB** |
| Đang chạy game | **4–8 MB**, gần như không dao động |
| CPU khi game đứng yên ở menu | Gần **0%** |
| Kích thước file chạy | Vài MB |
| Thời gian khởi động | Dưới 100 ms |

Phần không giảm thêm được là chi phí cửa sổ của hệ điều hành (một cửa sổ trống trên Windows đã tốn khoảng 1–2 MB).

---

## 4. Kiến trúc tổng thể

```
                 ┌──────────────────────────────┐
                 │  j2me-core (thư viện thuần)  │
                 │  VM + CLDC/MIDP API          │
                 │  vào: phím, thời gian        │
                 │  ra: vùng ảnh thay đổi,      │
                 │      sự kiện âm thanh        │
                 └──────────────┬───────────────┘
              ┌─────────────────┴─────────────────┐
     ┌────────▼────────┐                 ┌────────▼─────────┐
     │ j2me-desktop    │                 │ j2me-server      │
     │ binary: j2me-emu│                 │ binary headless  │
     │ Win32 / X11     │                 │ không X11 / ALSA │
     │ loa, bàn phím   │                 │ không cửa sổ     │
     └─────────────────┘                 └──────────────────┘
```

### Đã chọn: hai file chạy riêng

```
j2me-emu        → bản desktop, mở cửa sổ như giả lập bình thường
j2me-server     → bản headless, không giao diện
```

- Bản headless **không link** gì tới X11, Wayland, ALSA, nên chạy được trên Ubuntu Server trống trơn.
- Bản desktop chỉ chứa phần cần cho máy cá nhân, không bị phần headless làm nặng.
- Cả hai dùng chung `j2me-core`.

### Cargo workspace

```
j2me/
├── Cargo.toml            # workspace
├── crates/
│   ├── j2me-core/        # VM + CLDC/MIDP, không phụ thuộc hệ điều hành
│   ├── j2me-desktop/     # binary j2me-emu: Win32 (Windows), X11 (Linux)
│   └── j2me-server/      # binary headless
└── tools/
    └── bench/            # đo RAM/CPU, so sánh với MicroEmulator
```

### Nguyên tắc bắt buộc từ ngày đầu

1. **Lõi không bao giờ tự gọi cửa sổ, loa, mạng hay đồng hồ hệ thống.** Lõi chỉ nhận vào phím + thời gian, trả ra vùng ảnh thay đổi + sự kiện âm thanh.
2. **Lõi không có biến `static` toàn cục.** Mọi trạng thái nằm trong struct `Vm`. Nhờ vậy một tiến trình có thể giữ nhiều VM cùng lúc sau này.
3. **Định dạng dữ liệu compact ngay từ đầu** (ảnh, chuỗi, lệnh đã decode), vì sửa về sau rất tốn công.

### Phác thảo giao diện giữa lõi và lớp vỏ

```rust
/// Đầu vào lõi nhận từ lớp vỏ
pub enum InputEvent {
    KeyDown(KeyCode),
    KeyUp(KeyCode),
    PointerDown { x: i32, y: i32 },
    PointerUp { x: i32, y: i32 },
    PointerMove { x: i32, y: i32 },
}

/// Âm thanh dạng sự kiện, không phải PCM
pub enum AudioEvent {
    MidiMessage { data: [u8; 3] },
    Tone { note: u8, duration_ms: u32, volume: u8 },
    PlayClip { clip_id: u32 },
    StopClip { clip_id: u32 },
}

/// Lớp vỏ (desktop hoặc headless) cài trait này
pub trait Host {
    /// Màn hình có vùng thay đổi
    fn present(&mut self, fb: &Framebuffer, dirty: &[Rect]);
    /// Lấy sự kiện âm thanh do game phát ra
    fn audio(&mut self, ev: AudioEvent);
    /// Lưu / đọc dữ liệu RMS của game
    fn storage(&mut self) -> &mut dyn RecordStore;
}

pub struct Vm { /* toàn bộ trạng thái, không có static */ }

impl Vm {
    pub fn load(jar: SharedJar, config: VmConfig) -> Result<Self, LoadError>;
    pub fn push_input(&mut self, ev: InputEvent);
    /// Chạy đến thời điểm `now_ms` (thời gian ảo do host cấp).
    /// Trả về thời điểm cần được gọi lại (để host ngủ đúng lúc).
    pub fn run_until(&mut self, now_ms: u64, host: &mut dyn Host) -> Wake;
    pub fn pause(&mut self);
    pub fn resume(&mut self);
}

pub enum Wake {
    At(u64),          // gọi lại lúc này
    OnInput,          // mọi thread đang chờ, chỉ cần dậy khi có phím
    Exited,
}
```

`SharedJar` là dữ liệu chỉ-đọc của game (class đã parse, bytecode đã decode, ảnh gốc), bọc trong `Arc` để sau này nhiều VM chạy cùng một game dùng chung.

---

## 5. `j2me-core` — lõi giả lập

### 5.1 Phạm vi hỗ trợ

- CLDC 1.1 + MIDP 2.0 trước.
- Mở rộng sau: Nokia UI API, MMAPI (JSR-135), JSR-75 (file), API riêng của Siemens / Sony Ericsson / Samsung.
- M3G (3D, JSR-184) để cuối cùng hoặc bỏ.

CLDC là tập con nhỏ của Java: không reflection, không `invokedynamic`, không lambda, không classloader tùy biến, class file đã preverify sẵn. Vì vậy có thể tự viết một JVM nhỏ thay vì dùng JVM có sẵn.

### 5.2 Nạp class

- Đọc jar bằng crate `zip`. Chỉ đọc class khi cần (**lazy loading**), không giải nén cả jar.
- Parse class file → resolve constant pool.
- **Bỏ qua verifier**, chỉ kiểm tra những chỗ cần để VM không crash.
- Xử lý static initializer (`<clinit>`) đúng thứ tự.

### 5.3 Interpreter

- **Pre-decode:** khi nạp method, dịch bytecode sang dạng lệnh nội bộ, resolve sẵn field offset và method pointer. Mỗi lệnh không phải tra cứu chuỗi nữa.
- Lệnh đã decode lưu gọn (toán hạng `u16`). **Giải phóng bytecode gốc** sau khi decode.
- **Không cần JIT.** Game J2ME viết cho CPU vài chục MHz, một interpreter tốt bằng Rust đã dư sức.

### 5.4 Object model

- Header object khoảng 8 byte (class id + mark bits), field xếp liền nhau.
- Mảng primitive (`byte[]`, `int[]`…) lưu thẳng dạng `Vec<u8>`, `Vec<i32>`.
- **Chuỗi lưu Latin-1** (1 byte/ký tự) khi được, chỉ dùng UTF-16 khi bắt buộc.

### 5.5 Luồng (thread)

- **Green threads:** mọi thread của game chạy trong **1 OS thread**. Interpreter tự lập lịch, mỗi thread chạy một lượng lệnh nhất định rồi chuyển.
- Lợi ích: không cần lock, chạy ổn định (deterministic), dễ debug, không tốn stack OS cho mỗi thread.
- Hỗ trợ `synchronized`, `wait/notify`, `Thread.sleep`, `Thread.yield`.

### 5.6 Bộ nhớ và GC

- Heap **bắt đầu nhỏ (1–2 MB)**, chỉ nới ra khi game thực sự cần, có giới hạn trên (chỉnh được, ví dụ 4–8 MB).
- GC dọn khi đầy, không để heap phình ra như JVM desktop.
- Mark-sweep là đủ cho giai đoạn đầu.
- Không dùng allocator cấp phát trước nhiều (ví dụ `mimalloc`).

### 5.7 Thời gian ảo

- VM **không đọc đồng hồ hệ thống**. Host cấp thời gian qua `run_until(now_ms)`.
- Nhờ vậy dễ pause/resume, giới hạn FPS, chia CPU, và sau này lưu/khôi phục trạng thái.

### 5.8 Thư viện chuẩn (viết native bằng Rust)

- `java.lang`: `Object`, `String`, `StringBuffer`, `Math`, `Integer`, `Thread`, `System`, exceptions…
- `java.util`: `Vector`, `Hashtable`, `Random`, `Stack`, `Enumeration`, `Timer`…
- `javax.microedition.midlet`, `lcdui` (`Display`, `Canvas`, `Graphics`, `Image`, `Font`, `Form`, `List`, `Alert`…), `lcdui.game` (`GameCanvas`, `Sprite`, `TiledLayer`, `LayerManager`), `rms`, `media`.
- Cài trực tiếp bằng Rust thay vì chạy bytecode Java: đây là chỗ được lợi tốc độ nhiều nhất.
- **Không lấy class library từ phoneME/OpenJDK** (vướng GPL và nặng hơn mức cần).

### 5.9 Đồ họa trong lõi

- **Framebuffer phần mềm** kích thước bằng màn hình game (ví dụ 240x320, khoảng 300 KB).
- Tự viết rasterizer: `fillRect`, `drawLine`, `drawArc`, `drawImage`, `drawRegion` (xoay/lật), `drawRGB`, clip, translate.
- **Ảnh PNG dạng bảng màu (palette)** — phần lớn ảnh trong game J2ME — giữ nguyên 1 byte/pixel + bảng màu, không giải mã ra ARGB 4 byte/pixel.
- Chỉ giải mã ảnh khi game gọi `createImage`.
- **Bitmap font nhúng** vào binary (vài KB), không dùng font hệ thống.
- Theo dõi **vùng thay đổi (dirty rect)** để lớp vỏ chỉ cập nhật phần cần thiết.

### 5.10 Âm thanh trong lõi

- Lõi **không tổng hợp âm thanh**, chỉ phát ra `AudioEvent` (MIDI, tone, clip). Lớp vỏ quyết định phát thế nào.

### 5.11 An toàn

- Game là code không tin cậy, nhưng vì chạy qua interpreter nên **không thể chạy mã máy thật**.
- Giới hạn heap và số lệnh mỗi lượt chạy để game lỗi / vòng lặp vô hạn không treo cả chương trình.
- Lỗi trong VM trả về `Result`, không `panic` ra ngoài.

---

## 6. `j2me-desktop` — bản desktop (`j2me-emu`)

Chạy độc lập trên Windows và Ubuntu Desktop như giả lập bình thường.

### 6.1 Cửa sổ và hiển thị

| | Windows | Linux |
|---|---|---|
| Cửa sổ | Win32 qua `windows-sys` | X11 qua `x11rb` |
| Vẽ | GDI `StretchDIBits` | `XPutImage` / XShm, scale bằng XRender |

- **Không dùng** `winit`, `softbuffer`, SDL, OpenGL, Vulkan, DirectX, wgpu: riêng khởi tạo driver đồ họa đã tốn 10–30 MB.
- **Để hệ điều hành tự phóng to ảnh**, không tự scale ra buffer lớn. Một buffer 1920x1080 ARGB đã khoảng 8 MB, trong khi màn game chỉ khoảng 300 KB.
- Chỉ vẽ lại khi game gọi `repaint()` / có dirty rect.

### 6.2 Âm thanh

- **Chỉ khởi tạo thiết bị âm thanh khi game thực sự phát tiếng** (mở WASAPI/ALSA đã tốn vài MB).
- Windows: gửi MIDI qua `winmm` (`midiOutOpen`) để dùng bộ tổng hợp có sẵn của hệ điều hành, không nhúng soundfont.
- Linux: bộ tổng hợp FM/wavetable nhỏ tự viết (vài chục KB), phát qua ALSA. Không dùng soundfont SF2.
- WAV/AMR: giải mã và phát trực tiếp.

### 6.3 Điều khiển

- Ánh xạ bàn phím máy tính sang phím điện thoại: số 0–9, `*`, `#`, 4 hướng, Fire, phím mềm trái/phải.
- Bảng mã phím khác nhau theo hãng (Nokia dùng -6/-7 cho phím mềm, Siemens/Motorola khác). Cho chọn profile thiết bị.
- Hỗ trợ chuột như màn hình cảm ứng cho game có pointer.

### 6.4 Tiết kiệm CPU

- Khi mọi green thread đang `sleep()` / `wait()`, **cho OS thread ngủ** đến đúng deadline gần nhất (`Wake::At`) hoặc đến khi có phím (`Wake::OnInput`). **Không busy-loop.**
- Giới hạn FPS theo nhịp `repaint` / `serviceRepaints` của game.

### 6.5 Tính năng người dùng (sau khi lõi ổn)

- Mở file `.jar` / `.jad`, chọn kích thước màn hình và profile thiết bị.
- Phóng to ×1, ×2, ×3…, toàn màn hình.
- Lưu RMS vào thư mục riêng theo từng game.
- Lưu / khôi phục trạng thái (save state).

---

## 7. `j2me-server` — bản headless

Chạy trên Ubuntu Server không có giao diện.

### 7.1 Build

- **Không phụ thuộc** X11, Wayland, ALSA hay bất kỳ thư viện đồ họa/âm thanh nào.
- Build tĩnh bằng target `x86_64-unknown-linux-musl`: chép một file binary lên server là chạy.

### 7.2 Hành vi giai đoạn đầu

- Chạy game không có cửa sổ, nhận phím và xuất kết quả theo cách đơn giản, ví dụ:
  - Xuất frame ra file PNG (dùng để test tự động, kiểm tra tương thích hàng loạt game).
  - Nhận phím từ file kịch bản hoặc stdin.
- Đây cũng là công cụ test chính cho lõi trong quá trình phát triển: chạy hàng trăm game, chụp màn hình, so sánh.

### 7.3 Đường chừa sẵn cho tương lai

Kiến trúc lõi đã cho phép mà không cần sửa lại:

- **Nhiều VM trong một tiến trình:** nhờ lõi không có `static` và dùng green threads, mỗi VM chỉ là một struct. Chạy xoay vòng trên 1 OS thread mỗi nhân CPU, không tốn chi phí tiến trình cho từng máy.
- **Dùng chung dữ liệu game:** nhiều VM chạy cùng một game chỉ giữ một bản `SharedJar`.
- **Pause / snapshot:** thời gian ảo + trạng thái nằm gọn trong `Vm` cho phép tạm dừng, lưu ra đĩa, khôi phục.
- **Đầu ra gọn để truyền đi:** vùng ảnh thay đổi (nén LZ4/zstd được) và sự kiện âm thanh, không cần mã hóa video hay tổng hợp âm thanh phía máy chủ.
- **Giao tiếp ngoài:** sau này thêm giao thức qua Unix socket (phím vào, frame + âm thanh ra). Mọi phần điều khiển từ xa nằm ở một chương trình riêng bên ngoài, không làm nặng giả lập.
- **Cách ly lỗi:** bắt lỗi riêng từng VM (`catch_unwind`), giới hạn heap/CPU, RMS trong thư mục ảo riêng, API mạng của game tắt hoặc qua proxy.

Ước lượng sơ bộ (cần đo thật): khoảng 2–5 MB RAM mỗi VM đang chạy, vài phần trăm của 1 nhân CPU cho game 2D 20–30 FPS.

---

## 8. Cấu hình build

```toml
[profile.release]
opt-level = "s"
lto = "fat"
codegen-units = 1
panic = "abort"
strip = true
```

- Hạn chế dependency: binary được map vào RAM nên file càng nhỏ càng tốt.
- Dependency dự kiến tối thiểu: `zip` (hoặc tự viết inflate), `png` (hoặc tự viết decoder palette), `windows-sys` (Windows), `x11rb` (Linux desktop).

---

## 9. Lộ trình (đã sắp lại theo mục 13)

| Giai đoạn | Nội dung | Kết quả kiểm tra |
|---|---|---|
| 1 | Workspace, parser class file, interpreter cơ bản | `Hello World` in ra console |
| 2 | Exceptions, `<clinit>`, long/double, monitor, green threads, GC | Chạy được chương trình đa luồng nhỏ |
| 3 | lcdui tối thiểu: `MIDlet`, `Display`, `Canvas`, `Graphics`, `Image`; `j2me-desktop` cửa sổ Win32 hiện màn hình game | Hải Tặc Tí Hon (bản offline) hiện màn hình đầu tiên |
| 4 | Click chuột thẳng vào game (pointer), bàn phím ảo cạnh màn hình, map bàn phím PC, ngủ đúng lúc | Chơi được Hải Tặc Tí Hon offline bằng chuột |
| 5 | `GameCanvas`, `Sprite`, `TiledLayer`, RMS (đọc theo nhu cầu), phím mềm, profile phím | Chơi được phần lớn game 2D |
| 6 | Mạng: `SocketConnection`, `HttpConnection` qua trait `Network` của host, socket non-blocking, `Wake::OnIo` | Kết nối được server game online |
| 7 | Nhập chữ: phím PC gửi mã ký tự (QWERTY), `TextBox`/`TextField`, dán chữ; font bitmap có tiếng Việt | Đăng nhập và đi lại được trong Ngọc Rồng Online / Hải Tặc Tí Hon online |
| 8 | Bản X11 cho Ubuntu Desktop, âm thanh (MIDI, tone, WAV/AMR) | Game có tiếng, chạy trên Ubuntu |
| 9 | Form UI còn lại (`List`, `Form`, `Alert`). Không làm Nokia UI API (xem mục 13) | Game có menu dạng form chạy đúng |
| 10 | `j2me-server` headless (xuất PNG, test tương thích hàng loạt) | Bảng tương thích |
| 11 | Tối ưu: ảnh palette, heap nhỏ, đo lại; save state | Đạt mục tiêu tài nguyên (đo lại trên game online) |

---

## 10. Phần khó thật sự

Phần khó là **tương thích**, không phải tốc độ:

- Mã phím khác nhau giữa các hãng.
- Ngữ nghĩa của `serviceRepaints`, `callSerially`, thứ tự `showNotify` / `hideNotify` / `sizeChanged`.
- Game kiểm tra `System.getProperty("microedition.platform")` để chọn bản build theo hãng → cần giả lập đúng chuỗi.
- API riêng của từng hãng (Siemens, Samsung, Sony Ericsson…).
- M3G 3D.
- Game bị làm rối mã (ProGuard) không phải vấn đề với VM, nhưng gây khó khi debug.

---

## 11. Đo đạc (benchmark)

- Làm bộ đo từ sớm (`tools/bench`), chạy lại sau mỗi lần tối ưu.
- Đo cùng một chỉ số cho cả hai bên:
  - Windows: "Memory (private working set)" trong Task Manager.
  - Linux: RSS (`ps -o rss`, `htop`).
- Đo cả CPU khi game đứng yên ở menu và khi đang chơi.
- Cố định một bộ vài game để so sánh qua các phiên bản, đối chiếu với số đo MicroEmulator ở mục 2.

---

## 12. Tham khảo

- **`wie`** (GitHub, tác giả dlunch): emulator viết bằng Rust cho WIPI/SKVM và J2ME, có JVM riêng `RustJava`. Nên đọc để tham khảo cách tổ chức VM và native API.
- **FreeJ2ME / FreeJ2ME-Plus:** tham khảo cách xử lý các ca tương thích.
- **KEmulator nnmod:** dùng làm chuẩn so sánh tương thích.
- **MicroEmulator:** mốc so sánh tài nguyên.

---

## 13. Quyết định đã chốt (09/12/2026)

- **Làm bản desktop trước**, bản headless (`j2me-server`) để sau.
- **Giao diện:** chỉ màn hình game + bàn phím ảo gọn bên cạnh, không vẽ skin nguyên chiếc điện thoại.
- **Chuột là cách điều khiển chính:** click thẳng vào màn hình game (pointer events như MicroEmulator), `hasPointerEvents()` trả `true`. Bàn phím PC vẫn dùng được, gửi cả mã ký tự để gõ chữ.
- **Game mục tiêu:** game online Việt kiểu Ngọc Rồng Online, Hải Tặc Tí Hon. Đang có sẵn Hải Tặc Tí Hon bản offline để test sớm; bản online sẽ kiếm sau.
- **Không làm Nokia UI API** (`com.nokia.mid.ui`: FullCanvas, DirectGraphics…): bàn phím ảo và các nút như hiện tại là đủ.
- **Mỗi tiến trình giả lập chỉ chạy 1 game / 1 tài khoản.** Không cần nhiều VM trong một tiến trình trên desktop (vẫn giữ nguyên tắc không `static` trong lõi).
- **Hệ quả cần lưu ý:**
  - Lõi cần trait `Network` do host cấp; socket non-blocking để green thread chờ mạng không chặn cả game.
  - Game phải chạy tiếp khi cửa sổ bị thu nhỏ (giữ kết nối), GC ổn định khi treo nhiều giờ.
  - Mục tiêu RAM 4–8 MB có thể phải nới cho game online (tài nguyên tải về lưu RMS, ảnh tạo động có alpha). Đo trên game thật rồi chốt.
  - Chọn được độ phân giải màn hình (game tự đổi giao diện theo `getWidth`/`getHeight`).

---

## 14. Tiến độ

### Giai đoạn 1 — xong (09/12/2026)

Đọc class/jar, giải mã bytecode, trình thông dịch đủ tập lệnh CLDC, exception, `<clinit>`, `String`/`StringBuffer`/`System`/`Math`/`Integer`. Chương trình test khớp từng dòng với JVM thật.

### Giai đoạn 2 — xong (09/12/2026)

- **Green threads:** `Thread` (start, sleep, join, interrupt, yield, currentThread), `synchronized` (method và block), `wait`/`notify`/`notifyAll` có timeout. Khóa monitor nằm ngay trong header object (không HashMap). Bộ lập lịch round-robin theo quantum lệnh; thread chặn thì trả `Flow::Yield` về bộ lập lịch, vòng lặp lệnh không tốn thêm phép kiểm tra nào.
- **GC mark-sweep:** chạy giữa các quantum (lúc không có native nào đang giữ tham chiếu). Ngưỡng = max(4 MB, 2 × dữ liệu sống). `System.gc()` gọi liên tục mỗi frame chỉ thu gom khi đã cấp phát thêm ≥ 256 KB.
- **Thư viện viết bằng Java** (`crates/j2me-core/rt/src`, build bằng `tools/build-rt.sh` thành `rt.jar` 34 KB nhúng vào binary): `java.util` (Vector, Stack, Hashtable, Enumeration, Random cùng thuật toán JDK, Date, TimeZone, Calendar, Timer/TimerTask), `java.io` (Input/OutputStream, ByteArray*, Data*, Filter*, Reader/Writer UTF-8, các exception), `java.lang` (Thread, Runtime, Boolean, Byte, Short, Long, Float, Double, Character). Phần cần native khai báo `native` và cài trong `natives/rt.rs`.
- **Jar đọc từ đĩa theo yêu cầu:** chỉ giữ mục lục trong RAM (trước đây đọc cả file: 29 MB với Hải Tặc).
- **Giải mã lười:** method chỉ được giải mã khi gọi lần đầu. Chuỗi UTF-8 của constant pool gom thành một khối mỗi class.
- **`j2me-emu --analyze game.jar [--missing]`:** đọc + giải mã toàn bộ class, link thử, liệt kê API nền tảng game dùng và cái nào còn thiếu.

Số đo (Windows, bản release):

| Hạng mục | Kết quả |
|---|---|
| Test | 8 chương trình so khớp với JVM thật, chạy lại cả bộ với GC liên tục |
| Tốc độ thông dịch | ~120 triệu lệnh/giây (fib(30): 204 ms) |
| RAM chương trình nhỏ | 0,7 MB private |
| Hải Tặc Tí Hon offline (bản mod, 289 class, 1 MB bytecode) | giải mã 100% không lỗi; link hết trừ 4 class cần lcdui/MIDlet; nạp+link toàn bộ: 6,6 MB private (trước tối ưu: 12,2 MB) |
| API game còn thiếu | chỉ còn `javax.microedition.*` (lcdui, midlet, rms, io) |
| Binary | ~510 KB |

Ghi chú cho sau này:
- Object nhỏ tốn ~64 byte (slot trong arena + mảng field `Value` 16 byte/field cấp phát riêng). Có thể giảm ở giai đoạn 11 (field 8 byte theo kiểu khai báo, bảng bit tham chiếu cho GC).
- Bảng `resolved` (12 byte × mọi hằng số) và tên method/field dạng `Box<str>` còn có thể gọn thêm ~1 MB với game cỡ này.
- Native gọi ngược vào Java (`invoke_nested`, ví dụ `toString`) không được chuyển thread bên trong; tranh chấp monitor ở đó báo lỗi rõ ràng. Nên chuyển dần các chỗ này sang Java trong `rt`.

### Giai đoạn 3 — xong (09/12/2026), kèm một phần giai đoạn 4, 5, 7, 9, 10

Kết quả: **Hải Tặc Tí Hon offline chạy trong cửa sổ**, qua được màn tạo nhân vật (gõ tên → OK → nhân vật "Lv 1" xuất hiện, game ghi save).

- **MIDP viết bằng Java trong `rt`** (rt.jar 71 KB): `MIDlet`, `Display`, `Displayable`, `Canvas`, `Screen`, `TextBox`, `Alert`, `Command`/`CommandListener`, `Graphics`, `Image`, `Font`, `Ticker`, `Item`/`Gauge` tối thiểu; `RecordStore` đủ API (enumeration, filter, comparator, listener); interface `javax.microedition.io` (`Connector.open` hiện báo không có mạng).
- **Luồng sự kiện MIDP:** hàng đợi sự kiện trong VM; thread sự kiện ngủ ở trạng thái `WaitEvent` (không tốn CPU) tới khi host gửi phím/chuột/ký tự. `repaint()` gộp lại, `serviceRepaints()` vẽ ngay trên thread gọi; vẽ và xử lý sự kiện cùng một khóa như máy thật. Khởi động: `<clinit>` + constructor của MIDlet chạy trên thread khởi động, rồi `startApp()`, rồi thread đó thành thread sự kiện.
- **Vẽ (native, `natives/midp.rs`):** fillRect, line (có nét chấm), triangle, arc/fillArc, fillRoundRect, drawImage/drawRegion với đủ 8 phép biến đổi, drawRGB, copyArea, clip/translate, alpha blending. Ảnh là `int[]` ARGB trong heap Java nên GC lo luôn.
- **PNG:** bộ giải mã riêng (`png.rs`): mọi kiểu màu, độ sâu 1–16 bit, tRNS, interlace Adam7; bỏ qua CRC (game J2ME hay có CRC sai).
- **Trait `Platform` (host cung cấp):** font (desktop dùng GDI, font Tahoma, có tiếng Việt), lưu RMS (desktop ghi `%LOCALAPPDATA%\j2me-emu\rms\<tên jar>\*.rms`, ghi file tạm rồi đổi tên), `platformRequest`. Test dùng `MemPlatform`.
- **Cửa sổ Win32 (`win.rs`, FFI thuần, không thư viện):** phóng to nguyên lần (tự chọn mức lớn nhất vừa màn hình), bàn phím ảo 3×5 bên dưới (Trái/Phải mềm, ▲▼◀▶, OK, số, `*`, `#`, C). Chuột: nhấn/kéo/thả vào game. Bàn phím PC: mũi tên, Enter/Space = OK, F1/F2/Esc = phím mềm, số, numpad; gõ chữ cho TextBox (kể cả Unikey). Ngủ bằng waitable timer độ phân giải cao (không tăng tần số timer toàn hệ thống). Đóng cửa sổ thì gọi `destroyApp` (chờ tối đa 1,5 giây).
- **Chạy không cửa sổ để test:** `j2me-emu --shot out.png --ms 9000 --every 1000 --tap x,y@ms --type text@ms --key code@ms game.jar` chạy trên đồng hồ ảo và lưu PNG.
- **Test mới:** MIDlet test (vẽ, xoay ảnh, clip, phím, chuột, RMS, TextBox + command, thuộc tính manifest); test đối chiếu mọi phương thức `native` trong rt.jar với bảng native Rust (bắt lỗi gõ sai descriptor).

Số đo với Hải Tặc Tí Hon offline (bản release, 240×320 phóng ×2):

| Hạng mục | Kết quả |
|---|---|
| CPU khi đứng ở màn tạo nhân vật (có hoạt hình) | ~5% một nhân |
| RAM | ~18 MB private, ~29 MB working set (heap Java ~8,5 MB, phần lớn là ảnh ARGB) |
| Không cửa sổ | 9 giây đồng hồ game chạy trong 0,3 giây |
| Binary | 668 KB |

Việc tiếp theo:
- **RAM ảnh:** 525/573 ảnh PNG của game là ảnh palette 8 bit; giữ ảnh bất biến ở dạng chỉ số màu (1 byte/điểm) thay vì ARGB (4 byte/điểm) sẽ giảm mạnh heap. Cần đo xem ảnh chiếm bao nhiêu trong 8,5 MB trước.
- Chơi thử lâu hơn để tìm API/lỗi còn thiếu (giai đoạn 4–5): `GameCanvas`, `Sprite`, `TiledLayer`, `List`/`Form`.
- Âm thanh (MMAPI `Player`) chưa có; game offline chưa gọi tới ở màn đầu.

### Tối ưu sau khi đo trên cảnh nặng (09/12/2026)

Đo bằng save thật của người chơi (`--real-saves`: chép save vào bộ nhớ, không ghi lại), cảnh làng có quái và hiệu ứng, 60 giây đồng hồ game, `J2ME_PROFILE=1` để in thời gian GC, từng native, method nóng (lấy mẫu mỗi 1024 lệnh) và heap theo loại.

| | Trước | Sau |
|---|---|---|
| CPU cho 60 giây game (chạy ngầm) | 6,8 s (~11% một nhân) | ~4,9 s (~8%) |
| Số lệnh phải điều phối | 575 triệu | 487 triệu |
| Dữ liệu Java còn sống | 6,6 MB | 3,9 MB |
| RAM tiến trình (chạy ngầm) | ~29 MB | ~20 MB |
| Binary | 684 KB | 804 KB |

Đã làm:
- **Ảnh palette giữ 1 byte/điểm** (+ bảng 256 màu) thay vì ARGB 4 byte; vẽ thẳng từ chỉ số màu.
- **GC chạy khi heap vượt 1,5 × dữ liệu sống** (trước: 2 ×), tối thiểu 3 MB. Thời gian GC gần như không đổi (~80 ms/phút).
- **Trình thông dịch:** `step` inline vào vòng lặp; crate lõi build `opt-level = 3` (phần còn lại vẫn tối ưu kích thước); superinstruction `Load2`, `LoadField`; bộ đệm tham số native nhỏ; hàm băm Fx thay SipHash; cache lớp `String` và lớp mảng nguyên thủy.
- **Thư viện:** `readUTF`/`writeUTF` và phần giải/mã UTF-8 làm bằng native, đọc thẳng từ `ByteArrayInputStream`; `drawImage`/`drawRegion` tính anchor và kiểm tra trong native.

Nhận xét: 26% lệnh ở cảnh này nằm trong `DataInputStream`/`DataOutputStream` **riêng của bản mod** (engine offline đóng gói và đọc lại gói tin liên tục). Sửa trong mod (dùng lớp `java.io` có sẵn) sẽ giảm thêm nhiều CPU. Hướng tiếp cho trình thông dịch: quickening (ghi kết quả resolve vào lệnh), inline cache cho gọi interface.

### Sau giai đoạn 3 (10/12/2026)

| Việc | Kết quả |
|---|---|
| Mạng (socket, http) | Ngọc Rồng / Hải Tặc online đăng nhập và chơi được |
| Form, TextField, ChoiceGroup, nhập chữ thô (bỏ qua Unikey), dán chữ | Tạo nhân vật đúng tên |
| API Java SE thường gặp, reflection cơ bản | Game build bằng JDK desktop (haitacgenz) chạy được |
| Giảm RAM (bỏ code không dùng, hằng số 8 byte, field 32 bit, ô object 24 byte, Segment Heap, GC dày hơn) | Game online ~20,6 MB → ~14,7 MB |
| Âm thanh (WAV, MIDI, tone) | Phát qua waveOut / midiOut, chỉ mở thiết bị khi có tiếng |
| `lcdui.game` | Theo spec MIDP (MicroEmulator làm sai phần xoay sprite) |
| Bản headless `rustjar-server` | Linux liên kết tĩnh 1,4 MB; VPS: ~15 MB / game, 5 game CPU 2–4% |
| Giao diện | Menu, mở / kéo thả jar, cửa sổ co giãn, phím ảo to và tắt được, tạm dừng, tốc độ x0.5–x8 |
| Save state | Lưu / tải toàn bộ máy ảo từ menu; test lưu / tải hàng trăm lần vẫn khớp JVM |
| `rustjar-ctl` | Điều khiển kiểu adb cho bot, cả cửa sổ lẫn máy chủ |

Chưa làm: bản cửa sổ Linux (X11), `https://`, font cho bản server. Không làm: Nokia UI API.

