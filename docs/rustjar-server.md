# rustjar-server: giả lập không cửa sổ

Chạy game J2ME không cần màn hình, chuột hay loa: treo game trên VPS / Ubuntu Server, chạy bot, test hàng loạt jar. Không có code cửa sổ hay âm thanh, nên chạy được trên máy chủ không có giao diện.

Số đo thật (Ubuntu 24.04, VPS 12 nhân): mỗi game online khoảng **15 MB RAM**, 5 game cùng lúc làm CPU cả máy chỉ 2–4%.

## Cài lên Ubuntu Server

Bản Linux là **một file liên kết tĩnh**: không cần Java, không cần thư viện, chạy trên mọi Linux 64-bit (x86_64).

```sh
# trên máy Windows (trong thư mục dự án)
sh tools/build-linux.sh                       # tạo dist/linux/rustjar-server và rustjar-ctl
scp dist/linux/rustjar-server dist/linux/rustjar-ctl user@server:~/

# trên máy chủ
chmod +x rustjar-server rustjar-ctl
./rustjar-server run --ctl game.jar
```

## Chạy một game: `run`

```
rustjar-server run [tùy chọn] game.jar
  --ctl             cho phép điều khiển bằng rustjar-ctl (theo đồng hồ thật)
  --saves THƯ_MỤC   lưu save trong game vào thư mục này
                    (mặc định: trong bộ nhớ, MẤT khi tắt)
  --stdin           nhận lệnh từ stdin (xem dưới)
  --realtime        theo đồng hồ thật (game online cần); --ctl và --stdin tự bật
  --ms N            dừng sau N mili giây (mặc định: chạy tới khi game thoát hoặc quit)
  --shot out.png    lưu màn hình cuối vào đây
  --every N         lưu thêm một ảnh mỗi N ms (out_001.png, out_002.png …)
  --tap x,y@ms      bấm vào màn hình tại thời điểm ms (lặp lại được)
  --key mã@ms       bấm phím (mã MIDP, ví dụ -5 là OK)
  --type chữ@ms     gõ chữ
  --keep-alive      game lỗi hoặc tự thoát thì tự chạy lại (vẫn save cũ), chờ 2 s, 4 s, 8 s…
                    tối đa 5 phút giữa các lần; chỉ dừng hẳn khi nhận quit
  --cpu-limit N     dùng tối đa N% một nhân CPU (chạy theo đồng hồ thật); vượt thì bị chậm lại
  --max-memory MB   RAM của cả tiến trình giả lập vượt MB thì dừng (có --keep-alive thì chạy lại)
  --max-heap MB     dữ liệu sống của game vượt MB thì dừng (có --keep-alive thì chạy lại).
                    Mặc định không giới hạn: game mod nặng vài chục MB là bình thường
  --paint-fps N     chỉ gọi paint() của game tối đa N lần / giây (tiết kiệm CPU khi không ai xem;
                    ảnh chụp cũ tối đa 1/N giây)
  --draw none       bỏ phần tô pixel lên màn hình (ảnh chụp không cập nhật)
  --size WxH        kích thước màn hình (mặc định 240x320)
  --midlet LỚP      chọn MIDlet (mặc định: MIDlet-1 trong manifest)
```

**Quan trọng**: không có `--saves` thì save trong game chỉ nằm trong bộ nhớ. Treo tài khoản lâu dài thì luôn dùng `--saves`, **mỗi tài khoản một thư mục riêng**:

```sh
mkdir -p saves/acc1 saves/acc2
nohup ./rustjar-server run --ctl --saves saves/acc1 game.jar > acc1.log 2>&1 &
nohup ./rustjar-server run --ctl --saves saves/acc2 game.jar > acc2.log 2>&1 &
./rustjar-ctl devices
```

Hai tài khoản cùng một game thì `-s` theo tên sẽ trùng: dùng số thứ tự hoặc pid (`./rustjar-ctl -s 2 info`).

Log của game (System.out / System.err) in ra stderr / stdout của tiến trình; với `--ctl` xem được bằng `rustjar-ctl logcat`.

### Lệnh qua stdin (`--stdin`)

Mỗi dòng một lệnh: `tap X Y`, `key MÃ`, `type CHỮ`, `shot FILE.png`, `save FILE`, `load FILE`, `quit`. Hết stdin thì dừng.

```sh
(sleep 5; echo "tap 120 218"; sleep 10; echo "shot a.png"; echo quit) | ./rustjar-server run --stdin game.jar
```

`--ctl` mạnh hơn (đủ lệnh, nhiều kết nối, chọn máy) nên ưu tiên dùng `--ctl` + [rustjar-ctl](rustjar-ctl.md).

### Chạy như dịch vụ (systemd)

```ini
# /etc/systemd/system/rustjar-acc1.service
[Unit]
Description=rustJar acc1
After=network-online.target

[Service]
WorkingDirectory=/root/rustjar
ExecStart=/root/rustjar/rustjar-server run --ctl --saves saves/acc1 game.jar
Restart=always
RestartSec=5

[Install]
WantedBy=multi-user.target
```

```sh
systemctl daemon-reload && systemctl enable --now rustjar-acc1
```

Chạy dưới cùng người dùng (ví dụ root) với người dùng gọi `rustjar-ctl`: danh sách giả lập nằm trong thư mục dữ liệu của người dùng đó (`~/.local/share/rustjar/instances`).

### Tiết kiệm CPU khi treo game

Không ai xem màn hình thì không cần vẽ 28 khung / giây. Đo trên VPS (Hải Tặc offline, cùng save, 120 giây thời gian game):

| Chế độ | Đánh nhau liên tục | Treo đứng yên |
|---|---|---|
| Mặc định | 47 s CPU | 35 s CPU |
| `--paint-fps 5` | 26,6 s (−43%) | 23,7 s (−33%) |
| `--paint-fps 1 --draw none` | 26 s (−45%) | 22,3 s (−37%) |

`--paint-fps 5` là đủ: thấp hơn nữa không bớt thêm, phần còn lại là logic của game. Game vẫn chạy đúng (Hải Tặc không tính logic trong lúc vẽ); game nào tính logic trong `paint()` có thể chạy chậm đi ở chế độ này.

## Test hàng loạt: `compat`

```
rustjar-server compat [--ms N] [--out THƯ_MỤC] [--jobs N] [--realtime] <file jar hoặc thư mục>...
```

- Chạy từng game N mili giây (mặc định 15000, đồng hồ ảo nên nhanh hơn thời gian thật nhiều), không bấm gì.
- Mỗi game một tiến trình con có giới hạn thời gian: game treo hay lỗi không làm hỏng cả loạt.
- `--jobs N`: chạy song song N game.
- Kết quả trong thư mục `--out` (mặc định `compat`): `report.md`, `report.csv`, ảnh màn hình và log của từng game.

Cột trong báo cáo:

| Cột | Ý nghĩa |
|---|---|
| Status | `ok`: chạy và vẽ được; `no frame`: chưa vẽ gì; `vm error`, `error`: lỗi; `timeout`: quá giờ; `bad jar`: jar hỏng |
| Frames | Số lần game vẽ màn hình |
| Uncaught exceptions | Lỗi Java không được game bắt |
| Missing APIs | Số hàm thư viện game tham chiếu mà giả lập chưa có (không phải hàm nào cũng được gọi) |

Ví dụ: `./rustjar-server compat --jobs 6 --out bao-cao jars/` → 6 game trong khoảng 3 giây.

## Xem API còn thiếu: `analyze`

```
rustjar-server analyze game.jar [--missing]
```

Liệt kê các lớp / hàm game dùng từ thư viện; `--missing` chỉ in những cái giả lập chưa có. Dùng khi một game lỗi để biết cần bổ sung gì.

## Giới hạn

- Không có âm thanh (không cần trên máy chủ).
- Font hệ thống: bản server có sẵn font DejaVu Sans (thu gọn: chữ Latin, tiếng Việt đủ dấu, một số ký hiệu) cho chữ game vẽ bằng font của máy (Form, TextBox, nhãn phím mềm…), cùng cỡ với bản desktop. Ký tự ngoài bộ này (ví dụ chữ Trung) hiện thành ô vuông.
- Không có `https://`.
