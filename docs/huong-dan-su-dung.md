# Hướng dẫn sử dụng bản cửa sổ (`rustjar.exe`)

## Mở game

- Chạy `rustjar.exe` rồi vào **Tệp ▸ Mở file JAR...**, hoặc **kéo thả** file `.jar` vào cửa sổ.
- **Tệp ▸ Mở gần đây**: 8 game mở gần nhất.
- Từ dòng lệnh: `rustjar.exe "đường\dẫn\game.jar"`.
- Mở game khác khi đang chơi: game cũ được báo đóng (`destroyApp`) để kịp lưu, rồi game mới mở trong cùng cửa sổ.
- Jar không có `MIDlet-1` trong manifest: giả lập tự tìm lớp MIDlet.

## Điều khiển

**Chuột**: bấm, giữ, kéo thẳng trên màn hình game (như màn hình cảm ứng).

**Bàn phím ảo** (dưới màn hình game): Trái / Phải là hai phím mềm, ▲▼◀▶ và OK là phím điều hướng, các số, `*`, `#`, C (xóa). Tắt / bật ở **Tùy chọn ▸ Hiện bàn phím ảo** (game cảm ứng không cần). Phím ảo to dần theo bề ngang cửa sổ.

**Bàn phím máy tính:**

| Phím | Điện thoại |
|---|---|
| Mũi tên | Lên / xuống / trái / phải |
| Enter | OK (Fire) |
| F1 | Phím mềm trái |
| F2, Esc | Phím mềm phải |
| 0–9, phím số bên phải | Số |
| `*` trên phím số bên phải | `*` |
| `/` trên phím số bên phải | `#` |
| Delete | C (xóa) |
| Space | Dấu cách (gõ chữ), mã 32 như MicroEmulator |
| Chữ cái | Gõ chữ vào ô nhập; ở màn hình game được gửi như phím có mã ký tự |
| Backspace | Xóa ký tự trong ô nhập |
| Ctrl+V, Shift+Insert | Dán chữ (ví dụ mã save) vào ô nhập |

**Gõ tiếng Việt**: mặc định giả lập đọc phím thô, bỏ qua Unikey (điện thoại thật cũng không có Telex, và Unikey có thể biến "vcxj" thành chữ có dấu, làm sai tên nhân vật). Muốn gõ có dấu: **Tùy chọn ▸ Gõ tiếng Việt (Unikey)**; tiêu đề cửa sổ hiện "[gõ tiếng Việt]".

## Cửa sổ

- Kéo giãn tùy ý: game tự co giãn vừa khung, giữ đúng tỉ lệ (sắc nét ở mức phóng nguyên x2, x3…, mịn ở mức lẻ).
- **Tùy chọn ▸ Phóng to cửa sổ ▸ x1..x4**: đặt đúng cỡ.
- **Tùy chọn ▸ Kích thước màn hình**: 128x160, 176x208, 176x220, 240x320 (mặc định), 320x240, 360x640, 480x800. Game tự khởi động lại. Nhiều game tự đổi giao diện theo kích thước.
- Vị trí, cỡ cửa sổ và các tùy chọn được nhớ cho lần sau.

## Tạm dừng và tốc độ

- **Tùy chọn ▸ Tạm dừng game**: đồng hồ game đứng yên (game online có thể mất kết nối nếu dừng lâu).
- **Tùy chọn ▸ Tốc độ game**: x0.5, x1, x2, x4, x8. Hợp với game offline (cày nhanh). Game online nên để x1: máy chủ có thể coi là gian lận hoặc ngắt kết nối.
- Tiêu đề cửa sổ hiện "[tạm dừng]" hoặc "[x4]".

## Lưu / tải trạng thái (save state)

Lưu **toàn bộ** game tại thời điểm đó (như chụp ảnh bộ nhớ), khác với save trong game.

- **Tệp ▸ Lưu trạng thái**: lưu ngay, hiện thông báo "Đã lưu trạng thái …" trên màn hình.
- **Tệp ▸ Tải trạng thái ▸ …**: danh sách bản lưu của game đang chơi (dòng đầu ghi tên game), mới nhất ở trên. Bấm để tải.
- **Tải trạng thái ▸ Mở thư mục lưu**: mở thư mục trong Explorer.
- Mỗi game giữ **10 bản mới nhất**. File nằm ở `%LOCALAPPDATA%\rustJar\states\<tên game>\` (đuôi `.rjs`).

Lưu ý:
- **Chỉ dùng cho game offline.** Kết nối mạng không lưu được: tải trạng thái của game online thì game thấy mất kết nối.
- Bản lưu chỉ tải được vào đúng game đó và đúng kích thước màn hình (sai thì báo lỗi, không ảnh hưởng game đang chạy).
- Save trong game (RecordStore) cũng được đưa về đúng thời điểm lưu.
- Nhạc đang phát lúc lưu không tự phát lại sau khi tải; game phát lại thì có tiếng.

## Âm thanh

Game có tiếng (WAV, MIDI, tone) phát qua loa máy tính. Thiết bị âm thanh chỉ mở khi game phát tiếng và tự đóng sau 5 giây im lặng, nên game không tiếng không tốn thêm RAM.

## Dữ liệu được lưu ở đâu

Tất cả trong `%LOCALAPPDATA%\rustJar\`:

| Thư mục / file | Nội dung |
|---|---|
| `rms\<game>\*.rms` | Save trong game (RecordStore), mỗi game một thư mục theo tên file jar |
| `states\<game>\*.rjs` | Save state |
| `settings.ini` | Tùy chọn, cỡ cửa sổ, game gần đây |
| `instances\` | Thông tin cho `rustjar-ctl` (tự xóa khi đóng giả lập) |

Phiên bản cũ dùng thư mục `j2me-emu`: tự được chuyển sang `rustJar` ở lần chạy đầu.

## Điều khiển từ bên ngoài

Cửa sổ luôn mở sẵn cổng điều khiển cho `rustjar-ctl` (chỉ máy này truy cập được). Xem [rustjar-ctl](rustjar-ctl.md).

## Dòng lệnh

```
rustjar [tùy chọn] [game.jar]
  --size WxH        kích thước màn hình (thay cho tùy chọn trong menu)
  --scale N         phóng to cửa sổ xN
  --midlet LỚP      chọn MIDlet (mặc định: MIDlet-1 trong manifest)

  --shot out.png    chạy không cửa sổ theo đồng hồ ảo và lưu màn hình cuối (để test)
    --ms N            chạy N mili giây (mặc định 5000)
    --every N         lưu thêm một ảnh mỗi N ms (out_001.png ...)
    --tap x,y@ms      bấm vào màn hình tại thời điểm ms (lặp lại được)
    --key mã@ms       bấm phím (mã MIDP, ví dụ -5 là OK)
    --type chữ@ms     gõ chữ
    --real-saves      chạy trên bản sao save của game (không ghi lại)
    --realtime        theo đồng hồ thật (cần cho game online)

rustjar --analyze game.jar [--missing]     API game dùng mà giả lập chưa có
rustjar --main LỚP classpath               chạy chương trình Java có main() (test)
```

## Gặp lỗi

- Game báo lỗi rồi dừng: giả lập hiện hộp thoại "Game bị lỗi và phải dừng" kèm lý do.
- Để xem log của game: chạy `rustjar.exe` từ cửa sổ dòng lệnh (log in ra đó), hoặc `rustjar-ctl logcat`.
- Khi báo lỗi, gửi kèm: tên game, ảnh chụp, thao tác vừa làm, log nếu có.
