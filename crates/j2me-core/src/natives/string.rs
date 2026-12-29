//! java.lang.String and java.lang.StringBuffer.

use super::{prim_to_units, NClass, NMethod, P, PS};
use crate::class::AllocKind;
use crate::classfile::{ACC_FINAL, ACC_PUBLIC};
use crate::heap::{JStr, ObjKind};
use crate::interp::Thread;
use crate::value::{bad, JResult, ObjId, Ref, Value};
use crate::Vm;

type R = JResult<Option<Value>>;

pub(crate) static CLASSES: &[&NClass] = &[&STRING, &STRING_BUFFER];

fn this(v: Value) -> JResult<ObjId> {
    match v.as_ref()? {
        Some(o) => Ok(o),
        None => bad("null this"),
    }
}

fn ret_str(vm: &mut Vm, units: &[u16]) -> R {
    Ok(Some(Value::Ref(Some(vm.new_string_units(units)))))
}

fn ret_int(v: i32) -> R {
    Ok(Some(Value::Int(v)))
}

fn ret_bool(v: bool) -> R {
    Ok(Some(Value::Int(v as i32)))
}

/// Contents of a `char[]` argument.
fn char_array(vm: &mut Vm, r: Ref) -> JResult<Vec<u16>> {
    let Some(o) = r else { return Err(vm.npe()) };
    match &vm.heap.get(o).kind {
        ObjKind::ArrC(c) => Ok(c.to_vec()),
        _ => bad("expected char[]"),
    }
}

fn byte_array(vm: &mut Vm, r: Ref) -> JResult<Vec<u8>> {
    let Some(o) = r else { return Err(vm.npe()) };
    match &vm.heap.get(o).kind {
        ObjKind::ArrB(b) => Ok(b.iter().map(|&x| x as u8).collect()),
        _ => bad("expected byte[]"),
    }
}

pub(crate) fn sioobe(vm: &mut Vm, i: i32) -> crate::value::Flow {
    vm.throw("java/lang/StringIndexOutOfBoundsException", Some(&format!("String index out of range: {i}")))
}

/// Check `0 <= off <= off+len <= total`.
fn check_range(vm: &mut Vm, off: i32, len: i32, total: usize) -> JResult<(usize, usize)> {
    if off < 0 || len < 0 || off as i64 + len as i64 > total as i64 {
        return Err(sioobe(vm, if off < 0 { off } else { off + len }));
    }
    Ok((off as usize, len as usize))
}

fn decode_bytes(bytes: &[u8], enc: Option<&str>) -> Vec<u16> {
    match enc.map(|e| e.to_ascii_uppercase()) {
        Some(e) if e == "ISO-8859-1" || e == "ISO8859_1" || e == "US-ASCII" => {
            bytes.iter().map(|&b| b as u16).collect()
        }
        _ => String::from_utf8_lossy(bytes).encode_utf16().collect(),
    }
}

fn encode_units(units: &[u16], enc: Option<&str>) -> Vec<u8> {
    match enc.map(|e| e.to_ascii_uppercase()) {
        Some(e) if e == "ISO-8859-1" || e == "ISO8859_1" || e == "US-ASCII" => {
            units.iter().map(|&u| if u <= 0xFF { u as u8 } else { b'?' }).collect()
        }
        _ => String::from_utf16_lossy(units).into_bytes(),
    }
}

fn set_string(vm: &mut Vm, o: ObjId, units: &[u16]) {
    let j = JStr::from_units(units);
    vm.heap.bytes += j.len();
    vm.heap.get_mut(o).kind = ObjKind::Str(j);
}

// ---------------------------------------------------------------- String

static STRING: NClass = NClass {
    name: "java/lang/String",
    sup: Some("java/lang/Object"),
    ifaces: &["java/lang/CharSequence"],
    flags: ACC_PUBLIC | ACC_FINAL,
    fields: &[],
    methods: &[
        NMethod("<init>", "()V", P, Some(s_init)),
        NMethod("<init>", "(Ljava/lang/String;)V", P, Some(s_init_s)),
        NMethod("<init>", "([C)V", P, Some(s_init_ca)),
        NMethod("<init>", "([CII)V", P, Some(s_init_ca_range)),
        NMethod("<init>", "([B)V", P, Some(s_init_ba)),
        NMethod("<init>", "([BII)V", P, Some(s_init_ba_range)),
        NMethod("<init>", "([BLjava/lang/String;)V", P, Some(s_init_ba_enc)),
        NMethod("<init>", "([BIILjava/lang/String;)V", P, Some(s_init_ba_range_enc)),
        NMethod("<init>", "(Ljava/lang/StringBuffer;)V", P, Some(s_init_sb)),
        NMethod("length", "()I", P, Some(s_length)),
        NMethod("charAt", "(I)C", P, Some(s_char_at)),
        NMethod("equals", "(Ljava/lang/Object;)Z", P, Some(s_equals)),
        NMethod("equalsIgnoreCase", "(Ljava/lang/String;)Z", P, Some(s_equals_ignore_case)),
        NMethod("hashCode", "()I", P, Some(s_hash_code)),
        NMethod("compareTo", "(Ljava/lang/String;)I", P, Some(s_compare_to)),
        // Java SE additions used by games built against a desktop JDK.
        NMethod("isEmpty", "()Z", P, Some(s_is_empty)),
        NMethod("split", "(Ljava/lang/String;)[Ljava/lang/String;", P, Some(s_split)),
        NMethod("split", "(Ljava/lang/String;I)[Ljava/lang/String;", P, Some(s_split_limit)),
        NMethod("format", "(Ljava/lang/String;[Ljava/lang/Object;)Ljava/lang/String;", PS, Some(s_format)),
        NMethod("indexOf", "(I)I", P, Some(s_index_of_c)),
        NMethod("indexOf", "(II)I", P, Some(s_index_of_c_from)),
        NMethod("indexOf", "(Ljava/lang/String;)I", P, Some(s_index_of_s)),
        NMethod("indexOf", "(Ljava/lang/String;I)I", P, Some(s_index_of_s_from)),
        NMethod("lastIndexOf", "(I)I", P, Some(s_last_index_of_c)),
        NMethod("lastIndexOf", "(II)I", P, Some(s_last_index_of_c_from)),
        NMethod("lastIndexOf", "(Ljava/lang/String;)I", P, Some(s_last_index_of_s)),
        NMethod("substring", "(I)Ljava/lang/String;", P, Some(s_substring)),
        NMethod("subSequence", "(II)Ljava/lang/CharSequence;", P, Some(s_substring2)),
        NMethod("substring", "(II)Ljava/lang/String;", P, Some(s_substring2)),
        NMethod("concat", "(Ljava/lang/String;)Ljava/lang/String;", P, Some(s_concat)),
        NMethod("replace", "(CC)Ljava/lang/String;", P, Some(s_replace)),
        NMethod("contains", "(Ljava/lang/CharSequence;)Z", P, Some(s_contains)),
        NMethod("toLowerCase", "(Ljava/util/Locale;)Ljava/lang/String;", P, Some(s_lower)),
        NMethod("toLowerCase", "()Ljava/lang/String;", P, Some(s_lower)),
        NMethod("toUpperCase", "()Ljava/lang/String;", P, Some(s_upper)),
        NMethod("trim", "()Ljava/lang/String;", P, Some(s_trim)),
        NMethod("startsWith", "(Ljava/lang/String;)Z", P, Some(s_starts_with)),
        NMethod("startsWith", "(Ljava/lang/String;I)Z", P, Some(s_starts_with_from)),
        NMethod("endsWith", "(Ljava/lang/String;)Z", P, Some(s_ends_with)),
        NMethod("toCharArray", "()[C", P, Some(s_to_char_array)),
        NMethod("getChars", "(II[CI)V", P, Some(s_get_chars)),
        NMethod("getBytes", "()[B", P, Some(s_get_bytes)),
        NMethod("getBytes", "(Ljava/lang/String;)[B", P, Some(s_get_bytes_enc)),
        NMethod("toString", "()Ljava/lang/String;", P, Some(s_to_string)),
        NMethod("intern", "()Ljava/lang/String;", P, Some(s_intern)),
        NMethod("regionMatches", "(ZILjava/lang/String;II)Z", P, Some(s_region_matches)),
        NMethod("valueOf", "(Ljava/lang/Object;)Ljava/lang/String;", PS, Some(s_value_of_o)),
        NMethod("valueOf", "([C)Ljava/lang/String;", PS, Some(s_value_of_ca)),
        NMethod("valueOf", "([CII)Ljava/lang/String;", PS, Some(s_value_of_ca_range)),
        NMethod("valueOf", "(Z)Ljava/lang/String;", PS, Some(s_value_of_z)),
        NMethod("valueOf", "(C)Ljava/lang/String;", PS, Some(s_value_of_c)),
        NMethod("valueOf", "(I)Ljava/lang/String;", PS, Some(s_value_of_i)),
        NMethod("valueOf", "(J)Ljava/lang/String;", PS, Some(s_value_of_j)),
        NMethod("valueOf", "(F)Ljava/lang/String;", PS, Some(s_value_of_f)),
        NMethod("valueOf", "(D)Ljava/lang/String;", PS, Some(s_value_of_d)),
    ],
    alloc: AllocKind::Str,
};

fn units_of(vm: &mut Vm, v: Value) -> JResult<Vec<u16>> {
    Ok(vm.jstr(v.as_ref()?)?.units())
}

fn s_init(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    set_string(vm, this(a[0])?, &[]);
    Ok(None)
}

fn s_init_s(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let u = units_of(vm, a[1])?;
    set_string(vm, this(a[0])?, &u);
    Ok(None)
}

fn s_init_ca(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let u = char_array(vm, a[1].as_ref()?)?;
    set_string(vm, this(a[0])?, &u);
    Ok(None)
}

fn s_init_ca_range(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let u = char_array(vm, a[1].as_ref()?)?;
    let (off, len) = check_range(vm, a[2].as_int()?, a[3].as_int()?, u.len())?;
    set_string(vm, this(a[0])?, &u[off..off + len]);
    Ok(None)
}

fn s_init_ba(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let b = byte_array(vm, a[1].as_ref()?)?;
    set_string(vm, this(a[0])?, &decode_bytes(&b, None));
    Ok(None)
}

fn s_init_ba_range(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let b = byte_array(vm, a[1].as_ref()?)?;
    let (off, len) = check_range(vm, a[2].as_int()?, a[3].as_int()?, b.len())?;
    set_string(vm, this(a[0])?, &decode_bytes(&b[off..off + len], None));
    Ok(None)
}

fn s_init_ba_enc(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let b = byte_array(vm, a[1].as_ref()?)?;
    let enc = vm.rust_string(a[2].as_ref()?)?;
    set_string(vm, this(a[0])?, &decode_bytes(&b, Some(&enc)));
    Ok(None)
}

fn s_init_ba_range_enc(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let b = byte_array(vm, a[1].as_ref()?)?;
    let (off, len) = check_range(vm, a[2].as_int()?, a[3].as_int()?, b.len())?;
    let enc = vm.rust_string(a[4].as_ref()?)?;
    set_string(vm, this(a[0])?, &decode_bytes(&b[off..off + len], Some(&enc)));
    Ok(None)
}

fn s_init_sb(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let u = sb_units(vm, a[1])?.to_vec();
    set_string(vm, this(a[0])?, &u);
    Ok(None)
}

fn s_length(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    ret_int(vm.jstr(a[0].as_ref()?)?.len() as i32)
}

fn s_char_at(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let i = a[1].as_int()?;
    let s = vm.jstr(a[0].as_ref()?)?;
    if i < 0 || i as usize >= s.len() {
        return Err(sioobe(vm, i));
    }
    ret_int(s.at(i as usize) as i32)
}

fn s_equals(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let Some(other) = a[1].as_ref()? else { return ret_bool(false) };
    let me = this(a[0])?;
    let eq = match (&vm.heap.get(me).kind, &vm.heap.get(other).kind) {
        (ObjKind::Str(x), ObjKind::Str(y)) => x == y,
        _ => false,
    };
    ret_bool(eq)
}

fn lower(u: u16) -> u16 {
    char::from_u32(u as u32)
        .and_then(|c| {
            let mut l = c.to_lowercase();
            let first = l.next()?;
            (l.next().is_none() && (first as u32) < 0x10000).then_some(first as u16)
        })
        .unwrap_or(u)
}

fn upper(u: u16) -> u16 {
    char::from_u32(u as u32)
        .and_then(|c| {
            let mut l = c.to_uppercase();
            let first = l.next()?;
            (l.next().is_none() && (first as u32) < 0x10000).then_some(first as u16)
        })
        .unwrap_or(u)
}

fn s_equals_ignore_case(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    if a[1].as_ref()?.is_none() {
        return ret_bool(false);
    }
    let x = units_of(vm, a[0])?;
    let y = units_of(vm, a[1])?;
    ret_bool(x.len() == y.len() && x.iter().zip(&y).all(|(&p, &q)| p == q || upper(p) == upper(q) || lower(p) == lower(q)))
}

fn s_hash_code(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    ret_int(vm.jstr(a[0].as_ref()?)?.java_hash())
}

fn s_compare_to(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let x = units_of(vm, a[0])?;
    let y = units_of(vm, a[1])?;
    for (p, q) in x.iter().zip(&y) {
        if p != q {
            return ret_int(*p as i32 - *q as i32);
        }
    }
    ret_int(x.len() as i32 - y.len() as i32)
}

fn index_of(hay: &[u16], needle: &[u16], from: i32) -> i32 {
    let from = from.max(0) as usize;
    if needle.is_empty() {
        return from.min(hay.len()) as i32;
    }
    if needle.len() > hay.len() {
        return -1;
    }
    (from..=hay.len() - needle.len()).find(|&i| &hay[i..i + needle.len()] == needle).map(|i| i as i32).unwrap_or(-1)
}

fn last_index_of(hay: &[u16], needle: &[u16], from: i32) -> i32 {
    if from < 0 || needle.len() > hay.len() {
        return -1;
    }
    let start = (from as usize).min(hay.len() - needle.len());
    (0..=start).rev().find(|&i| &hay[i..i + needle.len()] == needle).map(|i| i as i32).unwrap_or(-1)
}

fn s_index_of_c(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let h = units_of(vm, a[0])?;
    ret_int(index_of(&h, &[a[1].as_int()? as u16], 0))
}

fn s_index_of_c_from(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let h = units_of(vm, a[0])?;
    ret_int(index_of(&h, &[a[1].as_int()? as u16], a[2].as_int()?))
}

fn s_contains(vm: &mut Vm, t: &mut Thread, a: &[Value]) -> R {
    if a[1].as_ref()?.is_none() {
        return Err(vm.npe());
    }
    let s = s_value_of_o(vm, t, &a[1..])?.unwrap();
    let pos = s_index_of_s(vm, t, &[a[0], s])?.unwrap().as_int()?;
    Ok(Some(Value::Int((pos >= 0) as i32)))
}

fn s_index_of_s(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let h = units_of(vm, a[0])?;
    let n = units_of(vm, a[1])?;
    ret_int(index_of(&h, &n, 0))
}

fn s_index_of_s_from(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let h = units_of(vm, a[0])?;
    let n = units_of(vm, a[1])?;
    ret_int(index_of(&h, &n, a[2].as_int()?))
}

fn s_last_index_of_c(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let h = units_of(vm, a[0])?;
    ret_int(last_index_of(&h, &[a[1].as_int()? as u16], i32::MAX))
}

fn s_last_index_of_c_from(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let h = units_of(vm, a[0])?;
    ret_int(last_index_of(&h, &[a[1].as_int()? as u16], a[2].as_int()?))
}

fn s_last_index_of_s(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let h = units_of(vm, a[0])?;
    let n = units_of(vm, a[1])?;
    ret_int(last_index_of(&h, &n, i32::MAX))
}

fn s_substring(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let u = units_of(vm, a[0])?;
    let b = a[1].as_int()?;
    if b < 0 || b as usize > u.len() {
        return Err(sioobe(vm, b));
    }
    if b == 0 {
        return Ok(Some(a[0]));
    }
    ret_str(vm, &u[b as usize..])
}

fn s_substring2(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let u = units_of(vm, a[0])?;
    let (b, e) = (a[1].as_int()?, a[2].as_int()?);
    if b < 0 || e as i64 > u.len() as i64 || b > e {
        return Err(sioobe(vm, if b < 0 { b } else { e }));
    }
    ret_str(vm, &u[b as usize..e as usize])
}

fn s_concat(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let mut u = units_of(vm, a[0])?;
    let v = units_of(vm, a[1])?;
    if v.is_empty() {
        return Ok(Some(a[0]));
    }
    u.extend_from_slice(&v);
    ret_str(vm, &u)
}

fn s_replace(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let (from, to) = (a[1].as_int()? as u16, a[2].as_int()? as u16);
    let u: Vec<u16> = units_of(vm, a[0])?.into_iter().map(|c| if c == from { to } else { c }).collect();
    ret_str(vm, &u)
}

fn s_lower(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let u: Vec<u16> = units_of(vm, a[0])?.into_iter().map(lower).collect();
    ret_str(vm, &u)
}

fn s_upper(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let u: Vec<u16> = units_of(vm, a[0])?.into_iter().map(upper).collect();
    ret_str(vm, &u)
}

fn s_trim(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let u = units_of(vm, a[0])?;
    let start = u.iter().position(|&c| c > 0x20).unwrap_or(u.len());
    let end = u.iter().rposition(|&c| c > 0x20).map(|i| i + 1).unwrap_or(start);
    if start == 0 && end == u.len() {
        return Ok(Some(a[0]));
    }
    ret_str(vm, &u[start..end])
}

fn starts_with(h: &[u16], p: &[u16], from: i32) -> bool {
    from >= 0 && (from as usize) <= h.len() && h[from as usize..].starts_with(p)
}

fn s_starts_with(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let h = units_of(vm, a[0])?;
    let p = units_of(vm, a[1])?;
    ret_bool(starts_with(&h, &p, 0))
}

fn s_starts_with_from(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let h = units_of(vm, a[0])?;
    let p = units_of(vm, a[1])?;
    ret_bool(starts_with(&h, &p, a[2].as_int()?))
}

fn s_ends_with(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let h = units_of(vm, a[0])?;
    let p = units_of(vm, a[1])?;
    ret_bool(h.ends_with(&p))
}

fn s_to_char_array(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let u = units_of(vm, a[0])?;
    let arr = vm.new_prim_array(crate::decode::ArrTy::Char, u.len() as i32)?;
    if let ObjKind::ArrC(c) = &mut vm.heap.get_mut(arr).kind {
        c.copy_from_slice(&u);
    }
    Ok(Some(Value::Ref(Some(arr))))
}

fn s_get_chars(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let u = units_of(vm, a[0])?;
    let (sb, se, db) = (a[1].as_int()?, a[2].as_int()?, a[4].as_int()?);
    if sb < 0 || sb > se || se as usize > u.len() {
        return Err(sioobe(vm, sb));
    }
    let Some(dst) = a[3].as_ref()? else { return Err(vm.npe()) };
    let n = (se - sb) as usize;
    let ok = match &mut vm.heap.get_mut(dst).kind {
        ObjKind::ArrC(c) if db >= 0 && db as usize + n <= c.len() => {
            c[db as usize..db as usize + n].copy_from_slice(&u[sb as usize..se as usize]);
            true
        }
        ObjKind::ArrC(_) => false,
        _ => return bad("getChars into a non-char array"),
    };
    if !ok {
        return Err(vm.throw("java/lang/ArrayIndexOutOfBoundsException", None));
    }
    Ok(None)
}

fn bytes_result(vm: &mut Vm, b: &[u8]) -> R {
    let arr = vm.new_prim_array(crate::decode::ArrTy::Byte, b.len() as i32)?;
    if let ObjKind::ArrB(x) = &mut vm.heap.get_mut(arr).kind {
        for (d, s) in x.iter_mut().zip(b) {
            *d = *s as i8;
        }
    }
    Ok(Some(Value::Ref(Some(arr))))
}

fn s_get_bytes(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let u = units_of(vm, a[0])?;
    bytes_result(vm, &encode_units(&u, None))
}

fn s_get_bytes_enc(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let u = units_of(vm, a[0])?;
    let enc = vm.rust_string(a[1].as_ref()?)?;
    bytes_result(vm, &encode_units(&u, Some(&enc)))
}

fn s_to_string(_: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    Ok(Some(a[0]))
}

fn s_intern(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let j = vm.jstr(a[0].as_ref()?)?.clone();
    Ok(Some(Value::Ref(Some(vm.intern(j)))))
}

fn s_region_matches(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let ignore = a[1].as_int()? != 0;
    let h = units_of(vm, a[0])?;
    let (to, oo, len) = (a[2].as_int()?, a[4].as_int()?, a[5].as_int()?);
    let o = units_of(vm, a[3])?;
    if to < 0 || oo < 0 || to as i64 + len as i64 > h.len() as i64 || oo as i64 + len as i64 > o.len() as i64 {
        return ret_bool(false);
    }
    if len <= 0 {
        return ret_bool(true);
    }
    let x = &h[to as usize..(to + len) as usize];
    let y = &o[oo as usize..(oo + len) as usize];
    ret_bool(x.iter().zip(y).all(|(&p, &q)| p == q || (ignore && (upper(p) == upper(q) || lower(p) == lower(q)))))
}

fn s_value_of_o(vm: &mut Vm, t: &mut Thread, a: &[Value]) -> R {
    if let Some(o) = a[0].as_ref()? {
        if matches!(vm.heap.get(o).kind, ObjKind::Str(_)) {
            return Ok(Some(a[0]));
        }
    }
    let u = vm.obj_to_units(t, a[0].as_ref()?)?;
    ret_str(vm, &u)
}

fn s_value_of_ca(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let u = char_array(vm, a[0].as_ref()?)?;
    ret_str(vm, &u)
}

fn s_value_of_ca_range(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let u = char_array(vm, a[0].as_ref()?)?;
    let (off, len) = check_range(vm, a[1].as_int()?, a[2].as_int()?, u.len())?;
    ret_str(vm, &u[off..off + len])
}

macro_rules! value_of_prim {
    ($($fname:ident, $k:expr;)*) => {$(
        fn $fname(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
            let u = prim_to_units(a[0], $k)?;
            ret_str(vm, &u)
        }
    )*};
}

value_of_prim! {
    s_value_of_z, b'Z';
    s_value_of_c, b'C';
    s_value_of_i, b'I';
    s_value_of_j, b'J';
    s_value_of_f, b'F';
    s_value_of_d, b'D';
}

// ---------------------------------------------------------------- StringBuffer

static STRING_BUFFER: NClass = NClass {
    name: "java/lang/StringBuffer",
    sup: Some("java/lang/Object"),
    ifaces: &[],
    flags: ACC_PUBLIC | ACC_FINAL,
    fields: &[],
    methods: &[
        NMethod("<init>", "()V", P, Some(sb_init)),
        NMethod("<init>", "(I)V", P, Some(sb_init_cap)),
        NMethod("<init>", "(Ljava/lang/String;)V", P, Some(sb_init_s)),
        NMethod("append", "(Ljava/lang/String;)Ljava/lang/StringBuffer;", P, Some(sb_append_o)),
        NMethod("append", "(Ljava/lang/Object;)Ljava/lang/StringBuffer;", P, Some(sb_append_o)),
        NMethod("append", "(Ljava/lang/StringBuffer;)Ljava/lang/StringBuffer;", P, Some(sb_append_o)),
        NMethod("append", "([C)Ljava/lang/StringBuffer;", P, Some(sb_append_ca)),
        NMethod("append", "([CII)Ljava/lang/StringBuffer;", P, Some(sb_append_ca_range)),
        NMethod("append", "(I)Ljava/lang/StringBuffer;", P, Some(sb_append_i)),
        NMethod("append", "(J)Ljava/lang/StringBuffer;", P, Some(sb_append_j)),
        NMethod("append", "(C)Ljava/lang/StringBuffer;", P, Some(sb_append_c)),
        NMethod("append", "(Z)Ljava/lang/StringBuffer;", P, Some(sb_append_z)),
        NMethod("append", "(F)Ljava/lang/StringBuffer;", P, Some(sb_append_f)),
        NMethod("append", "(D)Ljava/lang/StringBuffer;", P, Some(sb_append_d)),
        NMethod("insert", "(ILjava/lang/String;)Ljava/lang/StringBuffer;", P, Some(sb_insert_o)),
        NMethod("insert", "(ILjava/lang/Object;)Ljava/lang/StringBuffer;", P, Some(sb_insert_o)),
        NMethod("insert", "(I[C)Ljava/lang/StringBuffer;", P, Some(sb_insert_ca)),
        NMethod("insert", "(II)Ljava/lang/StringBuffer;", P, Some(sb_insert_i)),
        NMethod("insert", "(IJ)Ljava/lang/StringBuffer;", P, Some(sb_insert_j)),
        NMethod("insert", "(IC)Ljava/lang/StringBuffer;", P, Some(sb_insert_c)),
        NMethod("insert", "(IZ)Ljava/lang/StringBuffer;", P, Some(sb_insert_z)),
        NMethod("insert", "(IF)Ljava/lang/StringBuffer;", P, Some(sb_insert_f)),
        NMethod("insert", "(ID)Ljava/lang/StringBuffer;", P, Some(sb_insert_d)),
        NMethod("toString", "()Ljava/lang/String;", P, Some(sb_to_string)),
        NMethod("length", "()I", P, Some(sb_length)),
        NMethod("capacity", "()I", P, Some(sb_capacity)),
        NMethod("ensureCapacity", "(I)V", P, Some(sb_ensure_capacity)),
        NMethod("charAt", "(I)C", P, Some(sb_char_at)),
        NMethod("setCharAt", "(IC)V", P, Some(sb_set_char_at)),
        NMethod("setLength", "(I)V", P, Some(sb_set_length)),
        NMethod("reverse", "()Ljava/lang/StringBuffer;", P, Some(sb_reverse)),
        NMethod("delete", "(II)Ljava/lang/StringBuffer;", P, Some(sb_delete)),
        NMethod("deleteCharAt", "(I)Ljava/lang/StringBuffer;", P, Some(sb_delete_char_at)),
        NMethod("getChars", "(II[CI)V", P, Some(sb_get_chars)),
    ],
    alloc: AllocKind::StrBuf,
};

fn sb_units(vm: &mut Vm, v: Value) -> JResult<&mut Vec<u16>> {
    let Some(o) = v.as_ref()? else { return Err(vm.npe()) };
    match &mut vm.heap.get_mut(o).kind {
        ObjKind::StrBuf(b) => Ok(b),
        _ => bad("expected a StringBuffer"),
    }
}

fn sb_init(_: &mut Vm, _: &mut Thread, _: &[Value]) -> R {
    Ok(None)
}

fn sb_init_cap(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let n = a[1].as_int()?;
    if n < 0 {
        return Err(vm.throw("java/lang/NegativeArraySizeException", None));
    }
    sb_units(vm, a[0])?.reserve(n.min(1 << 16) as usize);
    Ok(None)
}

fn sb_init_s(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let u = units_of(vm, a[1])?;
    sb_units(vm, a[0])?.extend_from_slice(&u);
    Ok(None)
}

fn sb_push(vm: &mut Vm, sb: Value, u: &[u16]) -> R {
    sb_units(vm, sb)?.extend_from_slice(u);
    Ok(Some(sb))
}

fn sb_append_o(vm: &mut Vm, t: &mut Thread, a: &[Value]) -> R {
    let r = a[1].as_ref()?;
    let u = match r {
        Some(o) => match &vm.heap.get(o).kind {
            ObjKind::StrBuf(b) => b.to_vec(),
            _ => vm.obj_to_units(t, r)?,
        },
        None => vm.obj_to_units(t, r)?,
    };
    sb_push(vm, a[0], &u)
}

fn sb_append_ca(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let u = char_array(vm, a[1].as_ref()?)?;
    sb_push(vm, a[0], &u)
}

fn sb_append_ca_range(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let u = char_array(vm, a[1].as_ref()?)?;
    let (off, len) = check_range(vm, a[2].as_int()?, a[3].as_int()?, u.len())?;
    sb_push(vm, a[0], &u[off..off + len])
}

macro_rules! sb_append_prim {
    ($($fname:ident, $k:expr;)*) => {$(
        fn $fname(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
            let u = prim_to_units(a[1], $k)?;
            sb_push(vm, a[0], &u)
        }
    )*};
}

sb_append_prim! {
    sb_append_i, b'I';
    sb_append_j, b'J';
    sb_append_c, b'C';
    sb_append_z, b'Z';
    sb_append_f, b'F';
    sb_append_d, b'D';
}

fn sb_insert_units(vm: &mut Vm, a: &[Value], u: &[u16]) -> R {
    let at = a[1].as_int()?;
    let buf = sb_units(vm, a[0])?;
    if at < 0 || at as usize > buf.len() {
        return Err(sioobe(vm, at));
    }
    let at = at as usize;
    buf.splice(at..at, u.iter().copied());
    Ok(Some(a[0]))
}

fn sb_insert_o(vm: &mut Vm, t: &mut Thread, a: &[Value]) -> R {
    let u = vm.obj_to_units(t, a[2].as_ref()?)?;
    sb_insert_units(vm, a, &u)
}

fn sb_insert_ca(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let u = char_array(vm, a[2].as_ref()?)?;
    sb_insert_units(vm, a, &u)
}

macro_rules! sb_insert_prim {
    ($($fname:ident, $k:expr;)*) => {$(
        fn $fname(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
            let u = prim_to_units(a[2], $k)?;
            sb_insert_units(vm, a, &u)
        }
    )*};
}

sb_insert_prim! {
    sb_insert_i, b'I';
    sb_insert_j, b'J';
    sb_insert_c, b'C';
    sb_insert_z, b'Z';
    sb_insert_f, b'F';
    sb_insert_d, b'D';
}

fn sb_to_string(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let u = sb_units(vm, a[0])?.clone();
    ret_str(vm, &u)
}

fn sb_length(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    ret_int(sb_units(vm, a[0])?.len() as i32)
}

fn sb_capacity(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    ret_int(sb_units(vm, a[0])?.capacity().max(16) as i32)
}

fn sb_ensure_capacity(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let n = a[1].as_int()?.clamp(0, 1 << 16) as usize;
    let b = sb_units(vm, a[0])?;
    let extra = n.saturating_sub(b.len());
    b.reserve(extra);
    Ok(None)
}

fn sb_char_at(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let i = a[1].as_int()?;
    let b = sb_units(vm, a[0])?;
    match (i >= 0).then(|| b.get(i as usize)).flatten() {
        Some(&c) => ret_int(c as i32),
        None => Err(sioobe(vm, i)),
    }
}

fn sb_set_char_at(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let i = a[1].as_int()?;
    let c = a[2].as_int()? as u16;
    let b = sb_units(vm, a[0])?;
    match (i >= 0).then(|| b.get_mut(i as usize)).flatten() {
        Some(x) => {
            *x = c;
            Ok(None)
        }
        None => Err(sioobe(vm, i)),
    }
}

fn sb_set_length(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let n = a[1].as_int()?;
    if n < 0 {
        return Err(sioobe(vm, n));
    }
    sb_units(vm, a[0])?.resize(n as usize, 0);
    Ok(None)
}

fn sb_reverse(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    sb_units(vm, a[0])?.reverse();
    Ok(Some(a[0]))
}

fn sb_delete(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let (s, e) = (a[1].as_int()?, a[2].as_int()?);
    let b = sb_units(vm, a[0])?;
    let len = b.len() as i32;
    if s < 0 || s > e.min(len).max(s) || s > len {
        return Err(sioobe(vm, s));
    }
    let e = e.min(len);
    b.drain(s as usize..e as usize);
    Ok(Some(a[0]))
}

fn sb_delete_char_at(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let i = a[1].as_int()?;
    let b = sb_units(vm, a[0])?;
    if i < 0 || i as usize >= b.len() {
        return Err(sioobe(vm, i));
    }
    b.remove(i as usize);
    Ok(Some(a[0]))
}

fn sb_get_chars(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let u = sb_units(vm, a[0])?.clone();
    let (sb, se, db) = (a[1].as_int()?, a[2].as_int()?, a[4].as_int()?);
    if sb < 0 || sb > se || se as usize > u.len() {
        return Err(sioobe(vm, sb));
    }
    let Some(dst) = a[3].as_ref()? else { return Err(vm.npe()) };
    let n = (se - sb) as usize;
    match &mut vm.heap.get_mut(dst).kind {
        ObjKind::ArrC(c) if db >= 0 && db as usize + n <= c.len() => {
            c[db as usize..db as usize + n].copy_from_slice(&u[sb as usize..se as usize]);
            Ok(None)
        }
        _ => Err(vm.throw("java/lang/ArrayIndexOutOfBoundsException", None)),
    }
}

// ---------------------------------------------------------------- Java SE additions

fn s_is_empty(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let n = vm.jstr(Some(this(a[0])?))?.len();
    Ok(Some(Value::Int((n == 0) as i32)))
}

/// What a `split` regex matches, for the patterns games use: a literal (possibly escaped)
/// string, or a whitespace run.
enum Sep {
    Literal(Vec<u16>),
    Whitespace,
}

fn parse_split_regex(re: &str) -> Sep {
    match re {
        "\\s+" | "\\s" | " +" => return Sep::Whitespace,
        _ => {}
    }
    let mut lit = String::new();
    let mut chars = re.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(n) = chars.next() {
                lit.push(match n {
                    't' => '\t',
                    'n' => '\n',
                    'r' => '\r',
                    o => o,
                });
            }
        } else if c == '[' && chars.clone().nth(1) == Some(']') {
            // "[|]" style single-character class
            if let Some(n) = chars.next() {
                lit.push(n);
            }
            chars.next();
        } else {
            lit.push(c);
        }
    }
    Sep::Literal(lit.encode_utf16().collect())
}

fn split_units(s: &[u16], sep: &Sep, limit: i32) -> Vec<Vec<u16>> {
    let mut parts: Vec<Vec<u16>> = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i < s.len() {
        if limit > 0 && parts.len() as i32 == limit - 1 {
            break;
        }
        let m = match sep {
            Sep::Literal(l) if !l.is_empty() && s[i..].starts_with(l) => l.len(),
            Sep::Literal(l) if l.is_empty() => {
                // split("") splits between characters (Java 8 skips the leading empty string)
                if i > 0 {
                    parts.push(s[start..i].to_vec());
                    start = i;
                }
                i += 1;
                continue;
            }
            Sep::Whitespace if (s[i] as u8 as char).is_ascii_whitespace() && s[i] < 0x80 => {
                let mut j = i;
                while j < s.len() && s[j] < 0x80 && (s[j] as u8 as char).is_ascii_whitespace() {
                    j += 1;
                }
                j - i
            }
            _ => 0,
        };
        if m > 0 {
            // A match at index 0 that would give a leading empty string is kept, like Java
            // (except for zero-width matches, handled above).
            parts.push(s[start..i].to_vec());
            i += m;
            start = i;
        } else {
            i += 1;
        }
    }
    parts.push(s[start..].to_vec());
    if limit == 0 {
        while parts.len() > 1 && parts.last().is_some_and(|p| p.is_empty()) {
            parts.pop();
        }
        if parts.len() == 1 && parts[0].is_empty() && !s.is_empty() {
            parts.clear();
        }
    }
    parts
}

fn split_impl(vm: &mut Vm, a: &[Value], limit: i32) -> R {
    let s = vm.jstr(Some(this(a[0])?))?.units();
    let re = vm.rust_string(a[1].as_ref()?)?;
    let parts = split_units(&s, &parse_split_regex(&re), limit);
    let c = vm.load_class("[Ljava/lang/String;").map_err(crate::value::Flow::Error)?;
    let refs: Box<[crate::value::Ref]> = parts.iter().map(|p| Some(vm.new_string_units(p))).collect();
    Ok(Some(Value::Ref(Some(vm.heap.alloc(c, ObjKind::ArrRef(refs.into()))))))
}

fn s_split(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    split_impl(vm, a, 0)
}

fn s_split_limit(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let limit = a[2].as_int()?;
    split_impl(vm, a, limit)
}

/// String.format: implemented in Java (rt/src/java/lang/StringFormat.java).
fn s_format(vm: &mut Vm, t: &mut Thread, a: &[Value]) -> R {
    let c = vm.load_class("java/lang/StringFormat").map_err(crate::value::Flow::Error)?;
    vm.init_class_nested(t, c)?;
    let sel = vm.selector("format", "(Ljava/lang/String;[Ljava/lang/Object;)Ljava/lang/String;");
    let Some(idx) = vm.class(c).find_method(sel) else { return crate::value::bad("StringFormat.format missing") };
    vm.invoke_nested(t, crate::class::MethodId { class: c, index: idx }, &[a[0], a[1]])
}

#[cfg(test)]
mod split_tests {
    use super::*;

    fn split(s: &str, re: &str, limit: i32) -> Vec<String> {
        let u: Vec<u16> = s.encode_utf16().collect();
        split_units(&u, &parse_split_regex(re), limit).iter().map(|p| String::from_utf16_lossy(p)).collect()
    }

    #[test]
    fn like_java() {
        assert_eq!(split("a,b,,c,,", ",", 0), ["a", "b", "", "c"]);
        assert_eq!(split("a|b|c", "\\|", 0), ["a", "b", "c"]);
        assert_eq!(split("a|b|c", "\\|", 2), ["a", "b|c"]);
        assert_eq!(split("  a  b ", "\\s+", 0), ["", "a", "b"]);
        assert_eq!(split("", ",", 0), [""]);
        assert_eq!(split("a.b", "\\.", 0), ["a", "b"]);
        assert_eq!(split(",,", ",", 0), Vec::<String>::new());
    }
}
