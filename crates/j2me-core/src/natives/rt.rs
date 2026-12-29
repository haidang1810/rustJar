//! Implementations of `native` methods declared by the Java part of the library (rt/src).

use super::NativeFn;
use crate::heap::ObjKind;
use crate::interp::Thread;
use crate::value::{JResult, ObjId, Value};
use crate::Vm;

type R = JResult<Option<Value>>;

pub(crate) static NATIVES: &[(&str, &str, &str, NativeFn)] = &[
    ("java/io/DataInputStream", "decodeUTF0", "([BII)Ljava/lang/String;", decode_utf),
    ("java/lang/reflect/Method", "invoke0", "(IILjava/lang/Object;[Ljava/lang/Object;)Ljava/lang/Object;", super::lang::method_invoke),
    ("java/lang/reflect/Field", "set0", "(IIZLjava/lang/Object;Ljava/lang/Object;)V", super::lang::field_set),
    ("java/lang/reflect/Field", "get0", "(IIZLjava/lang/String;Ljava/lang/Object;)Ljava/lang/Object;", super::lang::field_get),
    ("java/io/DataOutputStream", "encodeUTF0", "(Ljava/lang/String;)[B", encode_utf),
    ("java/util/Arrays", "newLike", "([Ljava/lang/Object;I)[Ljava/lang/Object;", new_like),
    ("java/lang/Primitive", "type", "(Ljava/lang/String;)Ljava/lang/Class;", super::lang::primitive_type),
    ("java/lang/Thread", "start0", "()V", thread_start0),
    ("java/lang/Thread", "currentThread", "()Ljava/lang/Thread;", thread_current),
    ("java/lang/Thread", "sleep", "(J)V", thread_sleep),
    ("java/lang/Thread", "yield", "()V", thread_yield),
    ("java/lang/Thread", "activeCount", "()I", thread_active_count),
    ("java/lang/Thread", "isAlive", "()Z", thread_is_alive),
    ("java/lang/Thread", "interrupt", "()V", thread_interrupt),
    ("java/lang/Thread", "isInterrupted0", "()Z", thread_is_interrupted),
    ("java/lang/Thread", "interrupted0", "()Z", thread_interrupted),
    ("java/lang/Thread", "join0", "(J)V", thread_join0),
    ("java/lang/Runtime", "freeMemory", "()J", runtime_free),
    ("java/lang/Runtime", "totalMemory", "()J", runtime_total),
    ("java/lang/Long", "toString", "(JI)Ljava/lang/String;", long_to_string),
    ("java/lang/Long", "parseLong", "(Ljava/lang/String;I)J", long_parse),
    ("java/lang/Float", "floatToIntBits", "(F)I", float_to_bits),
    ("java/lang/Float", "intBitsToFloat", "(I)F", float_from_bits),
    ("java/lang/Double", "doubleToLongBits", "(D)J", double_to_bits),
    ("java/lang/Double", "longBitsToDouble", "(J)D", double_from_bits),
    ("java/lang/Double", "parseDouble", "(Ljava/lang/String;)D", double_parse),
    ("java/lang/Character", "isLowerCase", "(C)Z", char_is_lower),
    ("java/lang/Character", "isUpperCase", "(C)Z", char_is_upper),
    ("java/lang/Character", "toLowerCase", "(C)C", char_to_lower),
    ("java/lang/Character", "toUpperCase", "(C)C", char_to_upper),
];

fn this(a: &[Value]) -> JResult<ObjId> {
    Ok(a[0].as_ref()?.expect("this"))
}

// ---- modified UTF-8 (DataInput/DataOutput) ----

fn decode_utf(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let Some(arr) = a[0].as_ref()? else { return Err(vm.npe()) };
    let (off, len) = (a[1].as_int()? as usize, a[2].as_int()? as usize);
    let units = {
        let ObjKind::ArrB(b) = &vm.heap.get(arr).kind else { return crate::value::bad("decodeUTF0 needs byte[]") };
        let Some(b) = b.get(off..off + len) else { return Ok(Some(Value::NULL)) };
        let mut units: Vec<u16> = Vec::with_capacity(len);
        let mut i = 0;
        while i < b.len() {
            let c = b[i] as u8 as u32;
            let (u, n) = match c >> 4 {
                0..=7 => (c, 1),
                12 | 13 => match b.get(i + 1) {
                    Some(&c2) if (c2 as u8) & 0xC0 == 0x80 => (((c & 0x1F) << 6) | (c2 as u8 as u32 & 0x3F), 2),
                    _ => return Ok(Some(Value::NULL)),
                },
                14 => match (b.get(i + 1), b.get(i + 2)) {
                    (Some(&c2), Some(&c3)) if (c2 as u8) & 0xC0 == 0x80 && (c3 as u8) & 0xC0 == 0x80 => (
                        ((c & 0x0F) << 12) | ((c2 as u8 as u32 & 0x3F) << 6) | (c3 as u8 as u32 & 0x3F),
                        3,
                    ),
                    _ => return Ok(Some(Value::NULL)),
                },
                _ => return Ok(Some(Value::NULL)),
            };
            units.push(u as u16);
            i += n;
        }
        units
    };
    Ok(Some(Value::Ref(Some(vm.new_string_units(&units)))))
}

fn encode_utf(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let s = vm.jstr(a[0].as_ref()?)?;
    let mut out = vec![0u8, 0];
    for i in 0..s.len() {
        let c = s.at(i) as u32;
        match c {
            0x0001..=0x007F => out.push(c as u8),
            0x0800.. => out.extend_from_slice(&[0xE0 | (c >> 12) as u8 & 0x0F, 0x80 | (c >> 6) as u8 & 0x3F, 0x80 | c as u8 & 0x3F]),
            _ => out.extend_from_slice(&[0xC0 | (c >> 6) as u8 & 0x1F, 0x80 | c as u8 & 0x3F]),
        }
    }
    let n = out.len() - 2;
    if n > 65535 {
        return Ok(Some(Value::NULL));
    }
    out[0] = (n >> 8) as u8;
    out[1] = n as u8;
    Ok(Some(Value::Ref(Some(vm.new_byte_array(&out)?))))
}

// ---- Thread ----

fn thread_start0(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    vm.thread_start(this(a)?)?;
    Ok(None)
}

fn thread_current(vm: &mut Vm, t: &mut Thread, _: &[Value]) -> R {
    if let Some(o) = t.obj {
        return Ok(Some(Value::Ref(Some(o))));
    }
    // The main thread gets its Thread object on first use.
    let c = vm.load_class("java/lang/Thread").map_err(crate::value::Flow::Error)?;
    let o = vm.alloc_instance(c);
    let name = vm.new_string("main");
    let set = |vm: &mut Vm, field: &str, v: Value| {
        if let Some(slot) = vm.instance_field_slot(c, field) {
            vm.set_field(o, slot, v);
        }
    };
    set(vm, "name", Value::Ref(Some(name)));
    set(vm, "priority", Value::Int(5));
    set(vm, "started", Value::Int(1));
    t.obj = Some(o);
    Ok(Some(Value::Ref(Some(o))))
}

fn thread_sleep(vm: &mut Vm, t: &mut Thread, a: &[Value]) -> R {
    vm.thread_sleep(t, a[0].as_long()?)?;
    Ok(None)
}

fn thread_yield(vm: &mut Vm, _: &mut Thread, _: &[Value]) -> R {
    vm.thread_yield()?;
    Ok(None)
}

fn thread_active_count(vm: &mut Vm, _: &mut Thread, _: &[Value]) -> R {
    Ok(Some(Value::Int(vm.threads.len() as i32 + 1)))
}

fn thread_is_alive(vm: &mut Vm, t: &mut Thread, a: &[Value]) -> R {
    Ok(Some(Value::Int(vm.is_thread_alive(t, this(a)?) as i32)))
}

fn thread_interrupt(vm: &mut Vm, t: &mut Thread, a: &[Value]) -> R {
    vm.thread_interrupt(t, this(a)?)?;
    Ok(None)
}

fn thread_is_interrupted(vm: &mut Vm, t: &mut Thread, a: &[Value]) -> R {
    let o = this(a)?;
    let r = if t.obj == Some(o) {
        t.interrupted
    } else {
        vm.threads.iter().any(|x| x.obj == Some(o) && x.interrupted)
    };
    Ok(Some(Value::Int(r as i32)))
}

fn thread_interrupted(_: &mut Vm, t: &mut Thread, _: &[Value]) -> R {
    let r = t.interrupted;
    t.interrupted = false;
    Ok(Some(Value::Int(r as i32)))
}

fn thread_join0(vm: &mut Vm, t: &mut Thread, a: &[Value]) -> R {
    vm.thread_join(t, this(a)?, a[1].as_long()?)?;
    Ok(None)
}

// ---- Runtime ----

fn runtime_total(vm: &mut Vm, _: &mut Thread, _: &[Value]) -> R {
    let total = vm.config.reported_heap_bytes.max(vm.heap.bytes + (4 << 20));
    Ok(Some(Value::Long(total as i64)))
}

fn runtime_free(vm: &mut Vm, _: &mut Thread, _: &[Value]) -> R {
    let total = vm.config.reported_heap_bytes.max(vm.heap.bytes + (4 << 20));
    Ok(Some(Value::Long((total - vm.heap.bytes) as i64)))
}

// ---- Long ----

fn long_to_string(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let v = a[0].as_long()?;
    let mut radix = a[1].as_int()?;
    if !(2..=36).contains(&radix) {
        radix = 10;
    }
    let s = if radix == 10 { v.to_string() } else { radix_string(v, radix as u32) };
    Ok(Some(Value::Ref(Some(vm.new_string(&s)))))
}

fn radix_string(v: i64, radix: u32) -> String {
    let neg = v < 0;
    let mut n = v.unsigned_abs();
    let mut digits = Vec::new();
    loop {
        let d = (n % radix as u64) as u32;
        digits.push(std::char::from_digit(d, radix).unwrap_or('?'));
        n /= radix as u64;
        if n == 0 {
            break;
        }
    }
    if neg {
        digits.push('-');
    }
    digits.iter().rev().collect()
}

fn long_parse(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let s = vm.rust_string(a[0].as_ref()?)?;
    let radix = a[1].as_int()?;
    let ok = (2..=36).contains(&radix)
        && !s.is_empty()
        && !s.starts_with('+')
        && s != "-";
    match ok.then(|| i64::from_str_radix(&s, radix as u32).ok()).flatten() {
        Some(v) => Ok(Some(Value::Long(v))),
        None => Err(vm.throw("java/lang/NumberFormatException", Some(&s))),
    }
}

// ---- Float / Double ----

fn float_to_bits(_: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let f = a[0].as_float()?;
    // Java canonicalizes NaN in floatToIntBits.
    let bits = if f.is_nan() { 0x7fc0_0000 } else { f.to_bits() };
    Ok(Some(Value::Int(bits as i32)))
}

fn float_from_bits(_: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    Ok(Some(Value::Float(f32::from_bits(a[0].as_int()? as u32))))
}

fn double_to_bits(_: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let d = a[0].as_double()?;
    let bits = if d.is_nan() { 0x7ff8_0000_0000_0000 } else { d.to_bits() };
    Ok(Some(Value::Long(bits as i64)))
}

fn double_from_bits(_: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    Ok(Some(Value::Double(f64::from_bits(a[0].as_long()? as u64))))
}

fn double_parse(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let s = vm.rust_string(a[0].as_ref()?)?;
    let t = s.trim();
    let t = t.strip_suffix(['d', 'D', 'f', 'F']).unwrap_or(t);
    let parsed = match t {
        "NaN" => Some(f64::NAN),
        "Infinity" | "+Infinity" => Some(f64::INFINITY),
        "-Infinity" => Some(f64::NEG_INFINITY),
        // Rust accepts "inf"/"nan" spellings that Java rejects.
        _ if t.chars().any(|c| c.is_ascii_alphabetic() && c != 'e' && c != 'E') => None,
        _ => t.parse::<f64>().ok(),
    };
    match parsed {
        Some(v) => Ok(Some(Value::Double(v))),
        None => Err(vm.throw("java/lang/NumberFormatException", Some(&s))),
    }
}

// ---- Character ----

/// The UTF-16 unit, and the char it encodes (None for a lone surrogate).
fn ch(v: Value) -> JResult<(u16, Option<char>)> {
    let u = v.as_int()? as u16;
    Ok((u, char::from_u32(u as u32)))
}

fn char_is_lower(_: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    Ok(Some(Value::Int(ch(a[0])?.1.is_some_and(|c| c.is_lowercase()) as i32)))
}

fn char_is_upper(_: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    Ok(Some(Value::Int(ch(a[0])?.1.is_some_and(|c| c.is_uppercase()) as i32)))
}

/// Single-char case mapping; keeps the char when the mapping is not exactly one BMP char.
pub(crate) fn map_case(u: u16, upper: bool) -> u16 {
    let Some(c) = char::from_u32(u as u32) else { return u };
    let mut it: Box<dyn Iterator<Item = char>> =
        if upper { Box::new(c.to_uppercase()) } else { Box::new(c.to_lowercase()) };
    match (it.next(), it.next()) {
        (Some(m), None) if (m as u32) <= 0xFFFF => m as u16,
        _ => u,
    }
}

fn char_to_lower(_: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    Ok(Some(Value::Int(map_case(ch(a[0])?.0, false) as i32)))
}

fn char_to_upper(_: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    Ok(Some(Value::Int(map_case(ch(a[0])?.0, true) as i32)))
}

fn new_like(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let Some(src) = a[0].as_ref()? else { return Err(vm.npe()) };
    let class = vm.heap.get(src).class;
    let dst = vm.new_multi_array(class, &[a[1].as_int()?])?;
    Ok(Some(Value::Ref(Some(dst))))
}
