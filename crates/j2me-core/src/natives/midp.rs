//! Natives of the MIDP part of the library (rt/src/javax/microedition): drawing, images, fonts,
//! the event queue, MIDlet properties and record stores.

use super::NativeFn;
use crate::heap::ObjKind;
use crate::interp::Thread;
use crate::sched::TState;
use crate::value::{bad, Flow, JResult, ObjId, Value};
use crate::Vm;

type R = JResult<Option<Value>>;

const D: &str = "javax/microedition/lcdui/Display";
const G: &str = "javax/microedition/lcdui/Graphics";
const F: &str = "javax/microedition/lcdui/Font";
const I: &str = "javax/microedition/lcdui/Image";
const M: &str = "javax/microedition/midlet/MIDlet";
const RS: &str = "javax/microedition/rms/RecordStore";
const SK: &str = "javax/microedition/io/SocketImpl";

pub(crate) static NATIVES: &[(&str, &str, &str, NativeFn)] = &[
    (D, "width0", "()I", display_width),
    (D, "height0", "()I", display_height),
    (D, "post0", "(III)V", display_post),
    (D, "nextEvent0", "([I)Z", display_next_event),
    (D, "waitEvent0", "()V", display_wait_event),
    (D, "flush0", "([I)V", display_flush),
    (D, "paintAllowed0", "()Z", display_paint_allowed),
    (G, "fill0", "([IIIIIIIIIII)V", g_fill),
    (G, "line0", "([IIIIIIIIIIII)V", g_line),
    (G, "tri0", "([IIIIIIIIIIIII)V", g_tri),
    (G, "arc0", "([IIIIIIIIIIIIIZ)V", g_arc),
    (G, "rrect0", "([IIIIIIIIIIIII)V", g_rrect),
    (G, "blit0", "([IIIIIILjava/lang/Object;[IIIIIIIIIII)V", g_blit),
    (G, "rgb0", "([IIIIII[IIIIIIIZ)V", g_rgb),
    (G, "text0", "([IIIIIILjava/lang/String;IIII)V", g_text),
    (F, "width0", "(ILjava/lang/String;)I", font_width),
    (F, "height0", "(I)I", font_height),
    (F, "ascent0", "(I)I", font_ascent),
    (I, "load0", "(Ljava/lang/String;)Ljavax/microedition/lcdui/Image;", image_load),
    (I, "decode0", "([BII)Ljavax/microedition/lcdui/Image;", image_decode),
    (I, "compact0", "(II[I)Ljavax/microedition/lcdui/Image;", image_compact),
    (M, "prop0", "(Ljava/lang/String;)Ljava/lang/String;", midlet_prop),
    (M, "exit0", "()V", midlet_exit),
    (M, "request0", "(Ljava/lang/String;)Z", midlet_request),
    (RS, "load0", "(Ljava/lang/String;)[B", rms_load),
    (RS, "save0", "(Ljava/lang/String;[B)V", rms_save),
    (RS, "list0", "()[Ljava/lang/String;", rms_list),
    (SK, "open0", "(Ljava/lang/String;I)I", sock_open),
    (SK, "status0", "(I)I", sock_status),
    (SK, "waitConnect0", "(I)V", sock_wait_connect),
    (SK, "waitData0", "(I)V", sock_wait_data),
    (SK, "read0", "(I[BII)I", sock_read),
    (SK, "available0", "(I)I", sock_available),
    (SK, "write0", "(I[BII)Z", sock_write),
    (SK, "write1", "(II)Z", sock_write1),
    (SK, "close0", "(I)V", sock_close),
];

fn int(v: Value) -> JResult<i32> {
    v.as_int()
}

fn obj(vm: &mut Vm, v: Value) -> JResult<ObjId> {
    match v.as_ref()? {
        Some(o) => Ok(o),
        None => Err(vm.npe()),
    }
}

// ---------------------------------------------------------------- Display and events

fn display_width(vm: &mut Vm, _: &mut Thread, _: &[Value]) -> R {
    Ok(Some(Value::Int(vm.config.screen_width as i32)))
}

fn display_height(vm: &mut Vm, _: &mut Thread, _: &[Value]) -> R {
    Ok(Some(Value::Int(vm.config.screen_height as i32)))
}

fn display_post(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    vm.post_event([int(a[0])?, int(a[1])?, int(a[2])?]);
    Ok(None)
}

fn display_next_event(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let o = obj(vm, a[0])?;
    let Some(ev) = vm.events.pop_front() else { return Ok(Some(Value::Int(0))) };
    match &mut vm.heap.get_mut(o).kind {
        ObjKind::ArrI(arr) if arr.len() >= 3 => arr[..3].copy_from_slice(&ev),
        _ => return bad("nextEvent0 needs int[3]"),
    }
    Ok(Some(Value::Int(1)))
}

fn display_wait_event(vm: &mut Vm, t: &mut Thread, _: &[Value]) -> R {
    if vm.events.is_empty() && vm.nest == 0 {
        t.state = TState::WaitEvent;
        return Err(Flow::Yield);
    }
    Ok(None)
}

fn display_paint_allowed(vm: &mut Vm, _: &mut Thread, _: &[Value]) -> R {
    let iv = vm.config.paint_interval_ms;
    let ok = iv == 0 || vm.last_paint_ms.is_none_or(|t| vm.now_ms >= t + iv || vm.now_ms < t);
    if ok {
        vm.last_paint_ms = Some(vm.now_ms);
    }
    Ok(Some(Value::Int(ok as i32)))
}

fn display_flush(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let o = obj(vm, a[0])?;
    vm.screen_obj = Some(o);
    if vm.config.skip_screen_pixels {
        return Ok(None);
    }
    let ObjKind::ArrI(px) = &vm.heap.get(o).kind else { return bad("flush0 needs int[]") };
    vm.frame.clear();
    vm.frame.extend(px.iter().map(|&p| p as u32 | 0xFF00_0000));
    vm.frame_ready = true;
    Ok(None)
}

// ---------------------------------------------------------------- Graphics

/// A drawing target taken out of the heap for the duration of a native call.
struct Target {
    obj: ObjId,
    px: crate::thin::Thin<i32>,
    w: i32,
    /// Clip, inside the target, end exclusive.
    x1: i32,
    y1: i32,
    x2: i32,
    y2: i32,
}

impl Target {
    /// From the common native prefix (buf, bw, cx, cy, cx2, cy2).
    fn take(vm: &mut Vm, a: &[Value]) -> JResult<Target> {
        let o = obj(vm, a[0])?;
        let w = int(a[1])?;
        let px = match &mut vm.heap.get_mut(o).kind {
            ObjKind::ArrI(p) => std::mem::take(p),
            _ => return bad("graphics target is not int[]"),
        };
        let h = if w > 0 { (px.len() / w as usize) as i32 } else { 0 };
        Ok(Target {
            obj: o,
            px,
            w,
            x1: int(a[2])?.clamp(0, w.max(0)),
            y1: int(a[3])?.clamp(0, h),
            x2: int(a[4])?.clamp(0, w.max(0)),
            y2: int(a[5])?.clamp(0, h),
        })
    }

    fn restore(self, vm: &mut Vm) {
        if let ObjKind::ArrI(p) = &mut vm.heap.get_mut(self.obj).kind {
            *p = self.px;
        }
    }

    #[inline]
    fn inside(&self, x: i32, y: i32) -> bool {
        x >= self.x1 && x < self.x2 && y >= self.y1 && y < self.y2
    }

    #[inline]
    fn put(&mut self, x: i32, y: i32, c: i32) {
        if self.inside(x, y) {
            self.px[(y * self.w + x) as usize] = c;
        }
    }

    /// Fill a horizontal span [xa, xb) on row y (unclipped input).
    #[inline]
    fn span(&mut self, xa: i32, xb: i32, y: i32, c: i32) {
        if y < self.y1 || y >= self.y2 {
            return;
        }
        let (xa, xb) = (xa.max(self.x1), xb.min(self.x2));
        if xa < xb {
            let row = (y * self.w) as usize;
            self.px[row + xa as usize..row + xb as usize].fill(c);
        }
    }
}

/// Run `f` on the target of a Graphics native and put the pixels back, even on error.
fn draw(vm: &mut Vm, a: &[Value], f: impl FnOnce(&mut Vm, &mut Target) -> JResult<()>) -> R {
    if vm.config.skip_screen_pixels && vm.screen_obj.is_some() && a[0].as_ref()? == vm.screen_obj {
        return Ok(None);
    }
    let mut t = Target::take(vm, a)?;
    let r = f(vm, &mut t);
    t.restore(vm);
    r.map(|_| None)
}

#[inline]
fn opaque(color: i32) -> i32 {
    color | 0xFF00_0000u32 as i32
}

#[inline]
fn blend(dst: i32, src: i32) -> i32 {
    let a = (src as u32) >> 24;
    match a {
        255 => src,
        0 => dst,
        _ => {
            let (s, d) = (src as u32, dst as u32);
            let na = 255 - a;
            let r = (((s >> 16) & 0xFF) * a + ((d >> 16) & 0xFF) * na) / 255;
            let g = (((s >> 8) & 0xFF) * a + ((d >> 8) & 0xFF) * na) / 255;
            let b = ((s & 0xFF) * a + (d & 0xFF) * na) / 255;
            (0xFF00_0000 | r << 16 | g << 8 | b) as i32
        }
    }
}

fn g_fill(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let (x, y, w, h, c) = (int(a[6])?, int(a[7])?, int(a[8])?, int(a[9])?, opaque(int(a[10])?));
    draw(vm, a, |_, t| {
        if w <= 0 || h <= 0 {
            return Ok(());
        }
        let (ya, yb) = (y.max(t.y1), y.saturating_add(h).min(t.y2));
        for yy in ya..yb {
            t.span(x, x.saturating_add(w), yy, c);
        }
        Ok(())
    })
}

fn g_line(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let (mut x0, mut y0, x1, y1) = (int(a[6])?, int(a[7])?, int(a[8])?, int(a[9])?);
    let c = opaque(int(a[10])?);
    let dotted = int(a[11])? != 0;
    draw(vm, a, |_, t| {
        if y0 == y1 && !dotted {
            t.span(x0.min(x1), x0.max(x1) + 1, y0, c);
            return Ok(());
        }
        let (dx, dy) = ((x1 - x0).abs(), -(y1 - y0).abs());
        let (sx, sy) = (if x0 < x1 { 1 } else { -1 }, if y0 < y1 { 1 } else { -1 });
        let mut err = dx + dy;
        // Bound the walk for absurd coordinates.
        for n in 0..=(dx.max(-dy) as u32).min(1 << 16) {
            if !dotted || n & 2 == 0 {
                t.put(x0, y0, c);
            }
            if x0 == x1 && y0 == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x0 += sx;
            }
            if e2 <= dx {
                err += dx;
                y0 += sy;
            }
        }
        Ok(())
    })
}

fn g_tri(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let p: Vec<i64> = (6..12).map(|i| int(a[i]).map(|v| v as i64)).collect::<JResult<_>>()?;
    let c = opaque(int(a[12])?);
    draw(vm, a, |_, t| {
        let (x1, y1, x2, y2, x3, y3) = (p[0], p[1], p[2], p[3], p[4], p[5]);
        let minx = x1.min(x2).min(x3).max(t.x1 as i64);
        let maxx = x1.max(x2).max(x3).min(t.x2 as i64 - 1);
        let miny = y1.min(y2).min(y3).max(t.y1 as i64);
        let maxy = y1.max(y2).max(y3).min(t.y2 as i64 - 1);
        // Edge functions at pixel centers, in doubled coordinates.
        let edge = |ax: i64, ay: i64, bx: i64, by: i64, px: i64, py: i64| {
            (bx - ax) * (2 * py + 1 - 2 * ay) - (by - ay) * (2 * px + 1 - 2 * ax)
        };
        for y in miny..=maxy {
            for x in minx..=maxx {
                let e1 = edge(x1, y1, x2, y2, x, y);
                let e2 = edge(x2, y2, x3, y3, x, y);
                let e3 = edge(x3, y3, x1, y1, x, y);
                if (e1 >= 0 && e2 >= 0 && e3 >= 0) || (e1 <= 0 && e2 <= 0 && e3 <= 0) {
                    t.px[(y * t.w as i64 + x) as usize] = c;
                }
            }
        }
        Ok(())
    })
}

/// Is the angle (degrees, counter-clockwise from 3 o'clock) inside the arc?
fn in_arc(angle: f32, start: i32, arc: i32) -> bool {
    let (mut s, mut a) = (start, arc);
    if a < 0 {
        s += a;
        a = -a;
    }
    if a >= 360 {
        return true;
    }
    let s = s.rem_euclid(360) as f32;
    let d = (angle - s).rem_euclid(360.0);
    d <= a as f32
}

fn g_arc(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let (x, y, w, h) = (int(a[6])?, int(a[7])?, int(a[8])?, int(a[9])?);
    let (start, arc, c) = (int(a[10])?, int(a[11])?, opaque(int(a[12])?));
    let fill = int(a[13])? != 0;
    draw(vm, a, |_, t| {
        if w < 0 || h < 0 || arc == 0 {
            return Ok(());
        }
        // A drawn arc covers w+1 x h+1 pixels, a filled one w x h.
        let (bw, bh) = if fill { (w, h) } else { (w + 1, h + 1) };
        let (rx, ry) = (bw as f32 / 2.0, bh as f32 / 2.0);
        let (cx, cy) = (x as f32 + rx, y as f32 + ry);
        if rx <= 0.0 || ry <= 0.0 {
            return Ok(());
        }
        let (ya, yb) = (y.max(t.y1), (y + bh).min(t.y2));
        let (xa, xb) = (x.max(t.x1), (x + bw).min(t.x2));
        for py in ya..yb {
            for px in xa..xb {
                let dx = px as f32 + 0.5 - cx;
                let dy = py as f32 + 0.5 - cy;
                let (nx, ny) = (dx / rx, dy / ry);
                let d = nx * nx + ny * ny;
                if d > 1.0 {
                    continue;
                }
                if !fill {
                    // Outline: inside the ellipse but not inside one shrunk by a pixel.
                    let (ix, iy) = ((rx - 1.0).max(0.01), (ry - 1.0).max(0.01));
                    let (mx, my) = (dx / ix, dy / iy);
                    if mx * mx + my * my <= 1.0 && rx > 1.0 && ry > 1.0 {
                        continue;
                    }
                }
                let angle = (-ny).atan2(nx).to_degrees();
                if in_arc(angle, start, arc) {
                    t.px[(py * t.w + px) as usize] = c;
                }
            }
        }
        Ok(())
    })
}

fn g_rrect(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let (x, y, w, h) = (int(a[6])?, int(a[7])?, int(a[8])?, int(a[9])?);
    let (aw, ah, c) = (int(a[10])?, int(a[11])?, opaque(int(a[12])?));
    draw(vm, a, |_, t| {
        if w <= 0 || h <= 0 {
            return Ok(());
        }
        let rx = aw.min(w) as f32 / 2.0;
        let ry = ah.min(h) as f32 / 2.0;
        for row in 0..h {
            let yc = row as f32 + 0.5;
            let dy = if yc < ry {
                ry - yc
            } else if yc > h as f32 - ry {
                yc - (h as f32 - ry)
            } else {
                0.0
            };
            let inset = if dy > 0.0 && ry > 0.0 {
                let k = (dy / ry).min(1.0);
                (rx - rx * (1.0 - k * k).sqrt()).round() as i32
            } else {
                0
            };
            t.span(x + inset, x + w - inset, y + row, c);
        }
        Ok(())
    })
}

/// Index steps through the source region for each MIDP transform:
/// (start (u, v) relative to the region, step per dest x, step per dest y) in (du, dv) units.
fn transform_steps(tr: i32, w: i32, h: i32) -> ((i32, i32), (i32, i32), (i32, i32)) {
    match tr {
        1 => ((0, h - 1), (1, 0), (0, -1)),          // MIRROR_ROT180
        2 => ((w - 1, 0), (-1, 0), (0, 1)),          // MIRROR
        3 => ((w - 1, h - 1), (-1, 0), (0, -1)),     // ROT180
        4 => ((0, 0), (0, 1), (1, 0)),               // MIRROR_ROT270
        5 => ((0, h - 1), (0, -1), (1, 0)),          // ROT90
        6 => ((w - 1, 0), (0, 1), (-1, 0)),          // ROT270
        7 => ((w - 1, h - 1), (0, -1), (-1, 0)),     // MIRROR_ROT90
        _ => ((0, 0), (1, 0), (0, 1)),               // NONE
    }
}

/// Source pixels of a blit: ARGB, or palette indexes with their 256-entry palette.
enum Src<'a> {
    Argb(&'a [i32]),
    Indexed(&'a [i8], &'a [i32]),
    /// Up to 65536 colors; indexes are below the palette's length (see compact).
    Indexed16(&'a [i16], &'a [i32]),
}

impl Src<'_> {
    fn len(&self) -> usize {
        match self {
            Src::Argb(p) => p.len(),
            Src::Indexed(p, _) => p.len(),
            Src::Indexed16(p, _) => p.len(),
        }
    }
}

fn g_blit(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let src_obj = obj(vm, a[6])?;
    let pal_obj = a[7].as_ref()?;
    let (sw, sh, sx, sy) = (int(a[8])?, int(a[9])?, int(a[10])?, int(a[11])?);
    let (w, h, tr, mut dx, mut dy) = (int(a[12])?, int(a[13])?, int(a[14])?, int(a[15])?, int(a[16])?);
    let mode = int(a[17])?;
    let copy = mode & 1 == 1;
    let anchor = mode >> 1;
    if !(0..=7).contains(&tr) || w < 0 || h < 0 || sx < 0 || sy < 0 || sx + w > sw || sy + h > sh {
        return Err(vm.throw("java/lang/IllegalArgumentException", None));
    }
    {
        let (dw, dh) = if tr & 4 != 0 { (h, w) } else { (w, h) };
        if anchor & 1 != 0 {
            dx -= dw / 2; // HCENTER
        } else if anchor & 8 != 0 {
            dx -= dw; // RIGHT
        }
        if anchor & 2 != 0 {
            dy -= dh / 2; // VCENTER
        } else if anchor & 32 != 0 {
            dy -= dh; // BOTTOM
        }
    }
    draw(vm, a, |vm, t| {
        let copy_of_target;
        let src: Src = if src_obj == t.obj {
            copy_of_target = t.px.clone();
            Src::Argb(&copy_of_target)
        } else {
            match &vm.heap.get(src_obj).kind {
                ObjKind::ArrI(p) => Src::Argb(p),
                ObjKind::ArrB(ix) => {
                    let pal = match pal_obj.map(|p| &vm.heap.get(p).kind) {
                        Some(ObjKind::ArrI(pal)) if pal.len() == 256 => pal,
                        _ => return bad("indexed image without a 256-color palette"),
                    };
                    Src::Indexed(ix, pal)
                }
                ObjKind::ArrS(ix) => match pal_obj.map(|p| &vm.heap.get(p).kind) {
                    Some(ObjKind::ArrI(pal)) => Src::Indexed16(ix, pal),
                    _ => return bad("indexed image without a palette"),
                },
                _ => return bad("blit source is not int[], byte[] or short[]"),
            }
        };
        if w <= 0 || h <= 0 || sx < 0 || sy < 0 || sx + w > sw || sy + h > sh || (sw as i64 * sh as i64) > src.len() as i64
        {
            return Ok(());
        }
        let (dw, dh) = if tr & 4 != 0 { (h, w) } else { (w, h) };
        let ((u0, v0), (ux, vx), (uy, vy)) = transform_steps(tr, w, h);
        let i0 = (t.x1 - dx).max(0);
        let i1 = (t.x2 - dx).min(dw);
        let j0 = (t.y1 - dy).max(0);
        let j1 = (t.y2 - dy).min(dh);
        if i0 >= i1 || j0 >= j1 {
            return Ok(());
        }
        let step_i = (vx * sw + ux) as isize;
        for j in j0..j1 {
            let u = u0 + ux * i0 + uy * j;
            let v = v0 + vx * i0 + vy * j;
            let mut si = ((sy + v) * sw + sx + u) as isize;
            // dx can be negative when the sprite is clipped on the left.
            let row = ((dy + j) * t.w + (dx + i0)) as usize;
            let dst = &mut t.px[row..row + (i1 - i0) as usize];
            match (&src, copy) {
                (Src::Argb(src), true) => {
                    for d in dst.iter_mut() {
                        *d = src[si as usize];
                        si += step_i;
                    }
                }
                (Src::Argb(src), false) => {
                    for d in dst.iter_mut() {
                        put_blend(d, src[si as usize]);
                        si += step_i;
                    }
                }
                (Src::Indexed(ix, pal), true) => {
                    for d in dst.iter_mut() {
                        *d = pal[ix[si as usize] as u8 as usize];
                        si += step_i;
                    }
                }
                (Src::Indexed(ix, pal), false) => {
                    for d in dst.iter_mut() {
                        put_blend(d, pal[ix[si as usize] as u8 as usize]);
                        si += step_i;
                    }
                }
                (Src::Indexed16(ix, pal), true) => {
                    for d in dst.iter_mut() {
                        *d = pal.get(ix[si as usize] as u16 as usize).copied().unwrap_or(0);
                        si += step_i;
                    }
                }
                (Src::Indexed16(ix, pal), false) => {
                    for d in dst.iter_mut() {
                        put_blend(d, pal.get(ix[si as usize] as u16 as usize).copied().unwrap_or(0));
                        si += step_i;
                    }
                }
            }
        }
        Ok(())
    })
}

#[inline(always)]
fn put_blend(d: &mut i32, s: i32) {
    if (s as u32) >= 0xFF00_0000 {
        *d = s;
    } else if (s as u32) >= 0x0100_0000 {
        *d = blend(*d, s);
    }
}

fn g_rgb(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let src_obj = obj(vm, a[6])?;
    let (off, scan, x, y, w, h) = (int(a[7])?, int(a[8])?, int(a[9])?, int(a[10])?, int(a[11])?, int(a[12])?);
    let alpha = int(a[13])? != 0;
    let mut oob = false;
    let r = draw(vm, a, |vm, t| {
        let ObjKind::ArrI(src) = &vm.heap.get(src_obj).kind else { return bad("drawRGB source is not int[]") };
        for j in 0..h {
            let yy = y + j;
            if yy < t.y1 || yy >= t.y2 {
                continue;
            }
            for i in 0..w {
                let xx = x + i;
                if xx < t.x1 || xx >= t.x2 {
                    continue;
                }
                let si = off as i64 + j as i64 * scan as i64 + i as i64;
                let Some(&s) = usize::try_from(si).ok().and_then(|k| src.get(k)) else {
                    oob = true;
                    return Ok(());
                };
                let d = &mut t.px[(yy * t.w + xx) as usize];
                *d = if alpha { blend(*d, s) } else { opaque(s) };
            }
        }
        Ok(())
    });
    if oob {
        return Err(vm.throw("java/lang/ArrayIndexOutOfBoundsException", None));
    }
    r
}

fn g_text(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let s = vm.jstr(a[6].as_ref()?)?.units();
    let (x, y, color, font) = (int(a[7])?, int(a[8])?, int(a[9])? & 0xFF_FFFF, int(a[10])?);
    for &ch in &s {
        vm.ensure_glyph(font, ch);
    }
    draw(vm, a, |vm, t| {
        let mut pen = x;
        for &ch in &s {
            let g = &vm.glyphs[&(font, ch)];
            let (gx, gy) = (pen + g.left, y + g.top);
            for r in 0..g.height as i32 {
                let yy = gy + r;
                if yy < t.y1 || yy >= t.y2 {
                    continue;
                }
                for c in 0..g.width as i32 {
                    let xx = gx + c;
                    if xx < t.x1 || xx >= t.x2 {
                        continue;
                    }
                    let al = g.alpha[(r * g.width as i32 + c) as usize] as i32;
                    if al != 0 {
                        let d = &mut t.px[(yy * t.w + xx) as usize];
                        *d = blend(*d, (al << 24) | color);
                    }
                }
            }
            pen += g.advance;
        }
        Ok(())
    })
}

// ---------------------------------------------------------------- Font

fn font_width(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let font = int(a[0])?;
    let s = vm.jstr(a[1].as_ref()?)?.units();
    let mut w = 0;
    for ch in s {
        vm.ensure_glyph(font, ch);
        w += vm.glyphs[&(font, ch)].advance;
    }
    Ok(Some(Value::Int(w)))
}

fn font_height(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    Ok(Some(Value::Int(vm.font_metrics(int(a[0])?).0)))
}

fn font_ascent(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    Ok(Some(Value::Int(vm.font_metrics(int(a[0])?).1)))
}

// ---------------------------------------------------------------- Image

fn make_image(vm: &mut Vm, t: &mut Thread, data: &[u8]) -> R {
    let Ok(img) = crate::png::decode(data) else { return Ok(Some(Value::NULL)) };
    let (w, h) = (Value::Int(img.width as i32), Value::Int(img.height as i32));
    let int_arr = vm.load_class("[I").map_err(Flow::Error)?;
    let o = match img.pixels {
        crate::png::Pixels::Argb(argb) => return new_compact_image(vm, t, img.width as i32, img.height as i32, argb),
        crate::png::Pixels::Indexed { palette, index } => {
            let byte_arr = vm.load_class("[B").map_err(Flow::Error)?;
            let ix: Box<[i8]> = index.into_iter().map(|b| b as i8).collect();
            let ix = vm.heap.alloc(byte_arr, ObjKind::ArrB(ix.into()));
            let pal = vm.heap.alloc(int_arr, ObjKind::ArrI(palette.into()));
            vm.new_object(t, I, "(II[B[I)V", &[w, h, Value::Ref(Some(ix)), Value::Ref(Some(pal))])?
        }
    };
    Ok(Some(Value::Ref(Some(o))))
}

/// Palette form of ARGB pixels: indexes and palette.
enum Compact {
    /// Up to 256 colors (palette padded to 256 entries).
    Bytes(Vec<i8>, Vec<i32>),
    /// Up to 65536 colors.
    Shorts(Vec<i16>, Vec<i32>),
}

/// Palette form of ARGB pixels if there are at most 65536 colors.
fn compact(argb: &[i32]) -> Option<Compact> {
    let mut map: crate::FxMap<i32, u16> = crate::FxMap::default();
    let mut pal: Vec<i32> = Vec::new();
    let mut idx: Vec<u16> = Vec::with_capacity(argb.len());
    let (mut last, mut last_i) = (None, 0u16);
    for &c in argb {
        if last != Some(c) {
            last_i = match map.get(&c) {
                Some(&i) => i,
                None => {
                    if pal.len() == 65536 {
                        return None;
                    }
                    let i = pal.len() as u16;
                    map.insert(c, i);
                    pal.push(c);
                    i
                }
            };
            last = Some(c);
        }
        idx.push(last_i);
    }
    if pal.len() <= 256 {
        pal.resize(256, 0);
        return Some(Compact::Bytes(idx.into_iter().map(|i| i as u8 as i8).collect(), pal));
    }
    Some(Compact::Shorts(idx.into_iter().map(|i| i as i16).collect(), pal))
}

/// An immutable Image object for ARGB pixels, in the most compact exact form.
fn new_compact_image(vm: &mut Vm, t: &mut Thread, w: i32, h: i32, argb: Vec<i32>) -> R {
    let int_arr = vm.load_class("[I").map_err(Flow::Error)?;
    let (wv, hv) = (Value::Int(w), Value::Int(h));
    let o = match compact(&argb) {
        Some(Compact::Bytes(ix, pal)) => {
            let byte_arr = vm.load_class("[B").map_err(Flow::Error)?;
            let ix = vm.heap.alloc(byte_arr, ObjKind::ArrB(ix.into()));
            let pal = vm.heap.alloc(int_arr, ObjKind::ArrI(pal.into()));
            vm.new_object(t, I, "(II[B[I)V", &[wv, hv, Value::Ref(Some(ix)), Value::Ref(Some(pal))])?
        }
        Some(Compact::Shorts(ix, pal)) => {
            let short_arr = vm.load_class("[S").map_err(Flow::Error)?;
            let ix = vm.heap.alloc(short_arr, ObjKind::ArrS(ix.into()));
            let pal = vm.heap.alloc(int_arr, ObjKind::ArrI(pal.into()));
            vm.new_object(t, I, "(II[S[I)V", &[wv, hv, Value::Ref(Some(ix)), Value::Ref(Some(pal))])?
        }
        None => {
            let px = vm.heap.alloc(int_arr, ObjKind::ArrI(argb.into()));
            vm.new_object(t, I, "(II[IZ)V", &[wv, hv, Value::Ref(Some(px)), Value::Int(0)])?
        }
    };
    Ok(Some(Value::Ref(Some(o))))
}

fn image_compact(vm: &mut Vm, t: &mut Thread, a: &[Value]) -> R {
    let (w, h) = (int(a[0])?, int(a[1])?);
    let o = obj(vm, a[2])?;
    let argb: Vec<i32> = match &vm.heap.get(o).kind {
        ObjKind::ArrI(p) => p.to_vec(),
        _ => return bad("compact0 needs int[]"),
    };
    new_compact_image(vm, t, w, h, argb)
}

fn image_load(vm: &mut Vm, t: &mut Thread, a: &[Value]) -> R {
    let name = vm.rust_string(a[0].as_ref()?)?;
    let Some(data) = vm.read_resource(name.trim_start_matches('/')) else { return Ok(Some(Value::NULL)) };
    make_image(vm, t, &data)
}

fn image_decode(vm: &mut Vm, t: &mut Thread, a: &[Value]) -> R {
    let o = obj(vm, a[0])?;
    let (off, len) = (int(a[1])? as usize, int(a[2])? as usize);
    let data: Vec<u8> = match &vm.heap.get(o).kind {
        ObjKind::ArrB(b) => match b.get(off..off + len) {
            Some(s) => s.iter().map(|&v| v as u8).collect(),
            None => return Ok(Some(Value::NULL)),
        },
        _ => return bad("decode0 needs byte[]"),
    };
    make_image(vm, t, &data)
}

// ---------------------------------------------------------------- MIDlet

fn midlet_prop(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let key = vm.rust_string(a[0].as_ref()?)?;
    let v = vm.app_property(&key);
    Ok(Some(match v {
        Some(v) => Value::Ref(Some(vm.new_string(&v))),
        None => Value::NULL,
    }))
}

fn midlet_exit(vm: &mut Vm, _: &mut Thread, _: &[Value]) -> R {
    vm.exited = true;
    vm.thread_yield()?;
    Ok(None)
}

fn midlet_request(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let url = match a[0].as_ref()? {
        Some(o) => vm.rust_string(Some(o))?,
        None => String::new(),
    };
    let r = vm.platform.platform_request(&url);
    Ok(Some(Value::Int(r as i32)))
}

// ---------------------------------------------------------------- RecordStore

fn rms_load(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let name = vm.rust_string(a[0].as_ref()?)?;
    match vm.platform.rms_load(&name) {
        Some(d) => Ok(Some(Value::Ref(Some(vm.new_byte_array(&d)?)))),
        None => Ok(Some(Value::NULL)),
    }
}

fn rms_save(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let name = vm.rust_string(a[0].as_ref()?)?;
    let data: Option<Vec<u8>> = match a[1].as_ref()? {
        Some(o) => match &vm.heap.get(o).kind {
            ObjKind::ArrB(b) => Some(b.iter().map(|&v| v as u8).collect()),
            _ => return bad("save0 needs byte[]"),
        },
        None => None,
    };
    vm.platform.rms_save(&name, data.as_deref());
    Ok(None)
}

fn rms_list(vm: &mut Vm, _: &mut Thread, _: &[Value]) -> R {
    let names = vm.platform.rms_list();
    let c = vm.load_class("[Ljava/lang/String;").map_err(Flow::Error)?;
    let refs: Box<[crate::value::Ref]> = names.iter().map(|n| Some(vm.new_string(n))).collect();
    Ok(Some(Value::Ref(Some(vm.heap.alloc(c, ObjKind::ArrRef(refs.into()))))))
}

// ---------------------------------------------------------------- sockets

fn sock_open(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let host = vm.rust_string(a[0].as_ref()?)?;
    let port = int(a[1])?;
    let h = if (1..=65535).contains(&port) { vm.platform.net_open(&host, port as u16) } else { -1 };
    Ok(Some(Value::Int(h)))
}

fn sock_status(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    use crate::NetStatus::*;
    let st = match vm.platform.net_status(int(a[0])?) {
        Connecting => 0,
        Open => 1,
        Closed => 2,
        Error => 3,
    };
    Ok(Some(Value::Int(st)))
}

fn sock_wait(vm: &mut Vm, t: &mut Thread, h: i32, connect: bool) -> R {
    if vm.nest == 0 {
        t.state = TState::WaitIo { handle: h, connect };
        return Err(Flow::Yield);
    }
    Ok(None)
}

fn sock_wait_connect(vm: &mut Vm, t: &mut Thread, a: &[Value]) -> R {
    sock_wait(vm, t, int(a[0])?, true)
}

fn sock_wait_data(vm: &mut Vm, t: &mut Thread, a: &[Value]) -> R {
    sock_wait(vm, t, int(a[0])?, false)
}

fn sock_read(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let h = int(a[0])?;
    let o = obj(vm, a[1])?;
    let (off, len) = (int(a[2])? as usize, int(a[3])? as usize);
    let avail = vm.platform.net_available(h);
    if avail == 0 {
        let r = match vm.platform.net_status(h) {
            crate::NetStatus::Connecting | crate::NetStatus::Open => 0,
            crate::NetStatus::Closed => -1,
            crate::NetStatus::Error => -2,
        };
        return Ok(Some(Value::Int(r)));
    }
    let mut buf = vec![0u8; len.min(avail)];
    let n = vm.platform.net_read(h, &mut buf);
    match &mut vm.heap.get_mut(o).kind {
        ObjKind::ArrB(b) if off + n <= b.len() => {
            for (d, s) in b[off..off + n].iter_mut().zip(&buf[..n]) {
                *d = *s as i8;
            }
        }
        _ => return bad("read0 needs a large enough byte[]"),
    }
    Ok(Some(Value::Int(n as i32)))
}

fn sock_available(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let n = vm.platform.net_available(int(a[0])?);
    Ok(Some(Value::Int(n.min(i32::MAX as usize) as i32)))
}

fn sock_write(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let h = int(a[0])?;
    let o = obj(vm, a[1])?;
    let (off, len) = (int(a[2])? as usize, int(a[3])? as usize);
    let data: Vec<u8> = match &vm.heap.get(o).kind {
        ObjKind::ArrB(b) => match b.get(off..off + len) {
            Some(s) => s.iter().map(|&v| v as u8).collect(),
            None => return bad("write0 range out of bounds"),
        },
        _ => return bad("write0 needs byte[]"),
    };
    let ok = vm.platform.net_write(h, &data);
    Ok(Some(Value::Int(ok as i32)))
}

fn sock_write1(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let ok = vm.platform.net_write(int(a[0])?, &[int(a[1])? as u8]);
    Ok(Some(Value::Int(ok as i32)))
}

fn sock_close(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    vm.platform.net_close(int(a[0])?);
    Ok(None)
}
