# rustjar-ctl: điều khiển giả lập và viết bot

`rustjar-ctl` điều khiển các giả lập rustJar **đang chạy** trên cùng máy, giống `adb` của giả lập Android: bấm, vuốt, gõ phím, chụp màn hình, đọc màu điểm ảnh, lưu / tải trạng thái, đọc / ghi save game, xem log.

Dùng được với:
- cửa sổ `rustjar.exe` (luôn bật sẵn),
- `rustjar-server run --ctl game.jar` (máy chủ, không cửa sổ; xem [rustjar-server](rustjar-server.md)).

## Chọn giả lập

```
rustjar-ctl devices
1	pid 16594	server	Dragonboy250 v5.0
2	pid 16596	server	haitacgenz
```

Lệnh khác nhận `-s THIẾT_BỊ` ngay sau `rustjar-ctl`:
- số thứ tự trong `devices` (`-s 2`),
- pid (`-s 16596`),
- một phần tên game, không phân biệt hoa thường (`-s genz`).

Chỉ có một giả lập đang chạy thì không cần `-s`.

## Lệnh

Tọa độ là **pixel của màn hình game** (240x320 mặc định), không phụ thuộc cửa sổ to hay nhỏ: góc trên trái là `0 0`.

| Lệnh | Tác dụng |
|---|---|
| `info` | Tên game, kích thước màn hình, thời gian game (ms), tốc độ, tạm dừng, FPS, heap, RAM, pid |
| `tap X Y` | Chạm rồi nhả (60 ms) |
| `down X Y` / `move X Y` / `up X Y` | Chạm giữ / kéo tới / nhả: tự ghép thao tác phức tạp |
| `swipe X1 Y1 X2 Y2 [MS]` | Vuốt từ điểm 1 tới điểm 2 trong MS mili giây (mặc định 300) |
| `key PHÍM` | Bấm rồi nhả một phím |
| `keydown PHÍM` / `keyup PHÍM` | Giữ / nhả phím (ví dụ giữ để nhân vật đi liên tục) |
| `longpress PHÍM MS` | Giữ phím MS mili giây (có lặp phím như điện thoại: sau 500 ms, mỗi 100 ms) |
| `type CHỮ` | Gõ chữ vào ô nhập đang mở (phần còn lại của dòng sau một dấu cách, giữ nguyên cả dấu cách đầu / cuối) |
| `screencap FILE.png` | Chụp màn hình game ra PNG (`-` để ghi ra stdout) |
| `frame SEQ` | Cho việc truyền hình: nếu màn hình đã đổi kể từ khung số SEQ thì trả 8 byte số thứ tự khung mới (little-endian) + PNG; chưa đổi thì trả rỗng. Bắt đầu với `frame 0` |
| `render FPS` | Vẽ tối đa FPS lần / giây (0: mọi khung). Không ai xem thì để thấp (ví dụ 5) cho đỡ CPU, có người xem thì `render 0` |
| `cpu PHẦN_TRĂM` | Chỉ `rustjar-server`: đổi `--cpu-limit` khi đang chạy (0: không giới hạn). Ví dụ có người xem thì `cpu 40` (vẽ mọi khung + nén ảnh cần thêm CPU), không ai xem thì trả về `cpu 10`. Chạy lại trong tiến trình (`--keep-alive`) thì về giá trị lúc khởi động |
| `pixel X Y` | Màu điểm ảnh dạng `RRGGBB` (ví dụ `FF0000` là đỏ): bot dùng để "nhìn" màn hình |
| `peek LỚP[.TRƯỜNG\|[i]]...` | Đọc biến của game, ví dụ `peek a.b.Game.player.hp` hay `peek Game.items[3]`. Chỉ một lớp: liệt kê các trường static; một object: liệt kê các trường của nó. Game bị làm rối có nhiều trường trùng tên thì chọn bằng `tên:desc` (`count:I`). Không chạy code của game nên không làm thay đổi game |
| `classes [CHỮ]` | Tên các lớp game đã nạp (có chứa CHỮ) |
| `call LỚP.HÀM[(DESC)] [THAM_SỐ...]` | Chạy một hàm của game ngay và trả về kết quả. Bỏ được `(DESC)` khi lớp chỉ có một hàm tên đó. Tham số: số, `true`/`false`, `null`, `"chữ"` (String mới), `'c'` (ký tự) hoặc `@ĐƯỜNG_DẪN` (giá trị đọc như `peek`); hàm không static thì object đứng đầu, dạng `@ĐƯỜNG_DẪN` |
| `spawn LỚP.HÀM[(DESC)] [THAM_SỐ...]` | Như `call` nhưng chạy trên một luồng Java mới, dùng cho hàm phải chờ (khoá, sleep, mạng) |
| `poke ĐƯỜNG_DẪN GIÁ_TRỊ` | Ghi biến của game (GIÁ_TRỊ như tham số của `call`) |
| `savestate [FILE]` | Lưu toàn bộ trạng thái (mặc định vào thư mục save state của game) |
| `loadstate [FILE \| latest]` | Tải trạng thái (mặc định bản mới nhất) |
| `rms list` | Tên các save trong game (RecordStore) |
| `rms pull TÊN FILE` | Lấy một save ra file |
| `rms push TÊN FILE` | Ghi file vào save (game thấy khi mở lại save đó; thường là lúc khởi động lại game) |
| `rms rm TÊN` | Xóa một save |
| `pause` / `resume` | Dừng / chạy tiếp đồng hồ game |
| `speed X` | Tốc độ đồng hồ game, 0.25 tới 8 (1 là bình thường) |
| `logcat` | Theo dõi log của game (System.out / System.err), Ctrl+C để thoát |
| `open JAR` | Mở game khác (chỉ bản cửa sổ) |
| `restart` | Khởi động lại game (chỉ bản cửa sổ) |
| `quit` | Đóng giả lập (game được báo `destroyApp` để kịp lưu) |
| `shell [FILE]` | Chạy nhiều lệnh từ file hoặc stdin (xem dưới) |

Ở `rustjar-server`, lệnh được trả lời ngay khi tới (không chờ hết lượt chạy của game); `frame` nén PNG nhanh (mức 2) để phát 25–30 hình/giây.

**Tên phím**: `up` `down` `left` `right`, `fire` (hoặc `ok`), `soft1` (phím mềm trái), `soft2` (phím mềm phải), `clear`, `star` (hoặc `*`), `pound` (hoặc `#`), `0`..`9`, hoặc mã phím MIDP (ví dụ `-5`).

Lệnh sai thì in `error: …` và trả mã thoát 1.

## File kịch bản (`shell`)

Mỗi dòng một lệnh như trên, thêm:
- `wait MS`: chờ MS mili giây (thời gian thật),
- `echo CHỮ`: in ra,
- chú thích: dòng bắt đầu bằng `#`, hoặc phần cuối dòng sau ` # ` (có dấu cách hai bên, nên `key #` vẫn là bấm phím #; dòng `type` / `echo` giữ nguyên chữ).

Ví dụ `vao-game.txt`:

```
# Vào game Hải Tặc từ màn hình đầu
echo bắt đầu
wait 8000
tap 120 305        # nút Chơi
wait 2500
tap 90 225         # chọn nhân vật
wait 3000
screencap vao-game.png
pixel 10 10
```

```
rustjar-ctl -s haitac shell vao-game.txt
```

Không có tên file thì `shell` đọc lệnh từ stdin và mỗi lệnh trả đúng một dòng: kết quả, `OK` nếu lệnh không có gì để in (`tap`, `key`, `wait`…), hoặc `ERR …` khi lỗi. Chương trình khác có thể mở `rustjar-ctl shell` làm tiến trình con, gửi một dòng rồi đọc một dòng.

## Viết bot bằng ngôn ngữ khác

Hai cách:

1. **Gọi `rustjar-ctl`** cho từng lệnh (đơn giản, mỗi lệnh khoảng vài mili giây):

   ```python
   import subprocess

   def ctl(*args, device="haitac"):
       return subprocess.run(["rustjar-ctl", "-s", device, *map(str, args)],
                             capture_output=True, text=True, check=True).stdout.strip()

   ctl("tap", 120, 305)
   if ctl("pixel", 10, 10) == "FF0000":
       ctl("key", "fire")
   ```

2. **Nói chuyện trực tiếp qua TCP** (nhanh nhất, giữ một kết nối): xem giao thức bên dưới.

### Ví dụ bot Python dùng giao thức trực tiếp

```python
import os, socket, time, pathlib

def find(game_part):
    # Windows: %LOCALAPPDATA%\rustJar\instances ; Linux: ~/.local/share/rustjar/instances
    base = os.environ.get("LOCALAPPDATA")
    folder = pathlib.Path(base, "rustJar") if base else pathlib.Path.home() / ".local/share/rustjar"
    for f in (folder / "instances").glob("*.txt"):
        info = dict(line.split("=", 1) for line in f.read_text(encoding="utf-8").splitlines() if "=" in line)
        if game_part.lower() in info.get("game", "").lower():
            return int(info["port"]), info["token"]
    raise SystemExit("không thấy giả lập")

class Emu:
    def __init__(self, game_part):
        port, token = find(game_part)
        self.s = socket.create_connection(("127.0.0.1", port))
        self.r = self.s.makefile("rb")
        self.s.sendall(f"TOKEN {token}\n".encode())

    def cmd(self, line):
        self.s.sendall((line + "\n").encode("utf-8"))
        head = self.r.readline().decode().rstrip("\n")
        if head.startswith("ERR "):
            raise RuntimeError(head[4:])
        n = int(head[3:])
        return self.r.read(n)

emu = Emu("haitac")
print(emu.cmd("info").decode())
emu.cmd("tap 120 305")
time.sleep(1)
open("man-hinh.png", "wb").write(emu.cmd("screencap"))
while emu.cmd("pixel 200 40").decode() != "FFFFFF":   # chờ tới khi điểm này chuyển trắng
    time.sleep(0.5)
emu.cmd("key fire")
```

## Giao thức

- Mỗi giả lập nghe ở một cổng TCP **chỉ trên 127.0.0.1** và ghi file `instances/<pid>.txt` trong thư mục dữ liệu:
  ```
  port=54321
  token=9f2c…
  kind=desktop        (hoặc server)
  game=Hải tặc
  pid=24296
  ```
  Thư mục dữ liệu: `%LOCALAPPDATA%\rustJar` (Windows), `~/.local/share/rustjar` hoặc `$XDG_DATA_HOME/rustjar` (Linux). File bị xóa khi giả lập đóng; file còn sót của giả lập đã chết được `rustjar-ctl devices` dọn.
- Kết nối xong, gửi `TOKEN <token>\n`. Sai token thì bị ngắt.
- Sau đó gửi từng lệnh một dòng (UTF-8, giống bảng lệnh ở trên, trừ `screencap FILE` / `rms pull TÊN FILE` / `rms push TÊN FILE`: qua giao thức thì không có tên file, xem dưới). Một kết nối gửi được nhiều lệnh.
- Mỗi lệnh nhận đúng một câu trả lời:
  - `OK <n>\n` rồi n byte dữ liệu (văn bản UTF-8, hoặc PNG với `screencap`, hoặc nội dung save với `rms pull`; n có thể là 0),
  - hoặc `ERR <thông báo>\n` (xuống dòng trong thông báo được viết thành `\n`).
- `screencap` trả về PNG; `rms pull TÊN` trả về nội dung save.
- `rms push <số byte> <TÊN>\n` theo sau là đúng số byte đó.
- `logs <số thứ tự>`: lấy log từ dòng thứ đó. Trả về văn bản: dòng đầu là số thứ tự cho lần hỏi sau, các dòng sau là log (giữ tối đa 2000 dòng gần nhất). `logcat` của `rustjar-ctl` hỏi lặp lại mỗi 200 ms.
- Các lệnh bấm / phím trả lời ngay khi đã xếp vào hàng đợi; thao tác thật diễn ra theo đồng hồ game (ví dụ `swipe … 400` kéo dài 400 ms thời gian game, `speed 4` thì nhanh gấp 4).

## Gợi ý viết bot

- Dùng `pixel` để kiểm tra trạng thái màn hình thay vì chờ cố định: nhanh và chắc hơn.
- Game offline: `speed 4` hoặc `speed 8` để chạy nhanh; `savestate` trước bước rủi ro, `loadstate latest` nếu hỏng.
- Treo nhiều tài khoản trên VPS: mỗi tài khoản một `rustjar-server run --ctl --saves THƯ_MỤC_RIÊNG game.jar`, điều khiển bằng `-s` (pid hoặc tên).
- Thời gian trong lệnh (`wait`, độ dài `swipe`) là ms: `wait` là thời gian thật, còn độ dài thao tác là thời gian game.
