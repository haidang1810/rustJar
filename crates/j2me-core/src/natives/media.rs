//! Natives of MMAPI (rt/src/javax/microedition/media): players decode their data here and the
//! host plays it (see `Platform::audio_*`). A host without sound simply ignores the calls;
//! players then behave as if playing silently.

use super::NativeFn;
use crate::heap::ObjKind;
use crate::interp::Thread;
use crate::value::{bad, JResult, Value};
use crate::Vm;

type R = JResult<Option<Value>>;

const P: &str = "javax/microedition/media/PlayerImpl";
const MGR: &str = "javax/microedition/media/Manager";

pub(crate) static NATIVES: &[(&str, &str, &str, NativeFn)] = &[
    (P, "load0", "([BIILjava/lang/String;)I", load),
    (P, "duration0", "(I)J", duration),
    (P, "play0", "(II)V", play),
    (P, "stop0", "(I)V", stop),
    (P, "close0", "(I)V", close),
    (P, "volume0", "(II)V", volume),
    (P, "seek0", "(IJ)V", seek),
    (P, "time0", "(I)J", time),
    (P, "post0", "(II)V", post),
    (MGR, "tone0", "(III)V", tone),
];

/// Event code shared with EventLoop.java (MEDIA: a = player handle, b = PlayerImpl event kind).
pub(crate) const EV_MEDIA: i32 = 15;
/// PlayerImpl event kind for the end of the media.
pub(crate) const END_OF_MEDIA: i32 = 3;

/// Decode a sound; a handle, or -1 if the format is not supported.
fn load(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let (off, len) = (a[1].as_int()?.max(0) as usize, a[2].as_int()?.max(0) as usize);
    let mime = match a[3].as_ref()? {
        Some(_) => vm.rust_string(a[3].as_ref()?)?,
        None => String::new(),
    };
    let Some(o) = a[0].as_ref()? else { return Err(vm.npe()) };
    let sound = match &vm.heap.get(o).kind {
        ObjKind::ArrB(b) => match b.get(off..off + len) {
            Some(s) => crate::audio::decode(bytemuck_i8(s), &mime),
            None => return bad("load0: range outside the array"),
        },
        _ => return bad("load0 needs byte[]"),
    };
    let Some(sound) = sound else { return Ok(Some(Value::Int(-1))) };
    let id = vm.next_sound;
    vm.next_sound += 1;
    vm.sound_durations.insert(id, sound.duration_us());
    vm.platform.audio_load(id, sound);
    Ok(Some(Value::Int(id)))
}

fn bytemuck_i8(s: &[i8]) -> &[u8] {
    // SAFETY: i8 and u8 have the same size and alignment, and every bit pattern is valid.
    unsafe { std::slice::from_raw_parts(s.as_ptr() as *const u8, s.len()) }
}

fn duration(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let d = vm.sound_durations.get(&a[0].as_int()?).map_or(-1, |&d| d as i64);
    Ok(Some(Value::Long(d)))
}

fn play(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    vm.platform.audio_play(a[0].as_int()?, a[1].as_int()?);
    Ok(None)
}

fn stop(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    vm.platform.audio_stop(a[0].as_int()?);
    Ok(None)
}

fn close(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let h = a[0].as_int()?;
    vm.sound_durations.remove(&h);
    vm.platform.audio_close(h);
    Ok(None)
}

fn volume(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    vm.platform.audio_volume(a[0].as_int()?, a[1].as_int()?.clamp(0, 100));
    Ok(None)
}

fn seek(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    vm.platform.audio_seek(a[0].as_int()?, a[1].as_long()?.max(0) as u64);
    Ok(None)
}

fn time(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    Ok(Some(Value::Long(vm.platform.audio_position(a[0].as_int()?) as i64)))
}

fn post(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    vm.post_event([EV_MEDIA, a[0].as_int()?, a[1].as_int()?]);
    Ok(None)
}

fn tone(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    vm.platform.audio_tone(a[0].as_int()?, a[1].as_int()?, a[2].as_int()?);
    Ok(None)
}
