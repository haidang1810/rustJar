//! java.lang (except String/StringBuffer) and java.io.PrintStream.

use super::{arg_ref, prim_to_string, NClass, NMethod, P, PS};
use crate::class::AllocKind;
use crate::classfile::{ACC_ABSTRACT, ACC_FINAL, ACC_INTERFACE, ACC_PUBLIC, ACC_STATIC};
use crate::heap::ObjKind;
use crate::interp::Thread;
use crate::value::{bad, JResult, Value};
use crate::Vm;

type R = JResult<Option<Value>>;

pub(crate) static CLASSES: &[&NClass] = &[
    &OBJECT, &CLASS, &SYSTEM, &PRINT_STREAM, &MATH, &INTEGER, &RUNNABLE, &THROWABLE, &EXCEPTION, &ERROR,
    &RUNTIME_EXCEPTION, &ARITHMETIC, &INDEX_OOB, &ARRAY_INDEX_OOB, &STRING_INDEX_OOB, &NPE, &CLASS_CAST,
    &NEG_ARRAY_SIZE, &ILLEGAL_ARG, &NUMBER_FORMAT, &ILLEGAL_STATE, &INTERRUPTED, &ARRAY_STORE,
    &CLASS_NOT_FOUND, &INSTANTIATION_EXC, &IO_EXCEPTION, &VM_ERROR, &OOM, &STACK_OVERFLOW, &LINKAGE_ERROR,
    &NO_CLASS_DEF, &INCOMPATIBLE_CLASS_CHANGE, &NO_SUCH_METHOD, &NO_SUCH_FIELD, &INSTANTIATION_ERR, &ABSTRACT_METHOD, &EXC_IN_INIT,
];

// ---------------------------------------------------------------- Object

static OBJECT: NClass = NClass {
    name: "java/lang/Object",
    sup: None,
    ifaces: &[],
    flags: ACC_PUBLIC,
    fields: &[],
    methods: &[
        NMethod("<init>", "()V", P, Some(nop)),
        NMethod("hashCode", "()I", P, Some(object_hash_code)),
        NMethod("equals", "(Ljava/lang/Object;)Z", P, Some(object_equals)),
        NMethod("toString", "()Ljava/lang/String;", P, Some(object_to_string)),
        NMethod("getClass", "()Ljava/lang/Class;", P | ACC_FINAL, Some(object_get_class)),
        NMethod("wait", "()V", P | ACC_FINAL, Some(object_wait0)),
        NMethod("wait", "(J)V", P | ACC_FINAL, Some(object_wait)),
        NMethod("notify", "()V", P | ACC_FINAL, Some(object_notify)),
        NMethod("notifyAll", "()V", P | ACC_FINAL, Some(object_notify_all)),
        NMethod("clone", "()Ljava/lang/Object;", 0x0004, Some(object_clone)),
    ],
    alloc: AllocKind::Fields,
};

fn nop(_: &mut Vm, _: &mut Thread, _: &[Value]) -> R {
    Ok(None)
}

fn identity_hash(v: Value) -> JResult<i32> {
    Ok(v.as_ref()?.map(|o| o.raw() as i32).unwrap_or(0))
}

fn object_hash_code(_: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    Ok(Some(Value::Int(identity_hash(a[0])?)))
}

fn object_equals(_: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    Ok(Some(Value::Int((a[0].as_ref()? == a[1].as_ref()?) as i32)))
}

fn object_to_string(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let o = a[0].as_ref()?.expect("this");
    let name = vm.class(vm.heap.get(o).class).name.replace('/', ".");
    let s = vm.new_string(&format!("{name}@{:x}", o.raw()));
    Ok(Some(Value::Ref(Some(s))))
}

fn object_wait0(vm: &mut Vm, t: &mut Thread, a: &[Value]) -> R {
    let o = a[0].as_ref()?.expect("this");
    vm.object_wait(t, o, 0)?;
    Ok(None)
}

fn object_wait(vm: &mut Vm, t: &mut Thread, a: &[Value]) -> R {
    let o = a[0].as_ref()?.expect("this");
    vm.object_wait(t, o, a[1].as_long()?)?;
    Ok(None)
}

fn object_notify(vm: &mut Vm, t: &mut Thread, a: &[Value]) -> R {
    let o = a[0].as_ref()?.expect("this");
    vm.object_notify(t, o, false)?;
    Ok(None)
}

fn object_notify_all(vm: &mut Vm, t: &mut Thread, a: &[Value]) -> R {
    let o = a[0].as_ref()?.expect("this");
    vm.object_notify(t, o, true)?;
    Ok(None)
}

/// Shallow copy (arrays, and objects of JDK-compiled code that call super.clone()).
fn object_clone(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let o = a[0].as_ref()?.expect("this");
    let obj = vm.heap.get(o);
    let class = obj.class;
    let kind = match &obj.kind {
        ObjKind::Fields(f) => ObjKind::Fields(f.clone()),
        ObjKind::Str(s) => ObjKind::Str(s.clone()),
        ObjKind::StrBuf(v) => ObjKind::StrBuf(v.clone()),
        ObjKind::ClassObj(c) => ObjKind::ClassObj(*c),
        ObjKind::ArrI(x) => ObjKind::ArrI(x.clone()),
        ObjKind::ArrJ(x) => ObjKind::ArrJ(x.clone()),
        ObjKind::ArrF(x) => ObjKind::ArrF(x.clone()),
        ObjKind::ArrD(x) => ObjKind::ArrD(x.clone()),
        ObjKind::ArrB(x) => ObjKind::ArrB(x.clone()),
        ObjKind::ArrC(x) => ObjKind::ArrC(x.clone()),
        ObjKind::ArrS(x) => ObjKind::ArrS(x.clone()),
        ObjKind::ArrRef(x) => ObjKind::ArrRef(x.clone()),
    };
    let n = vm.heap.alloc(class, kind);
    Ok(Some(Value::Ref(Some(n))))
}

fn object_get_class(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let o = a[0].as_ref()?.expect("this");
    let c = vm.heap.get(o).class;
    Ok(Some(Value::Ref(Some(vm.class_object(c)))))
}

// ---------------------------------------------------------------- Class

static CLASS: NClass = NClass {
    name: "java/lang/Class",
    sup: Some("java/lang/Object"),
    ifaces: &[],
    flags: ACC_PUBLIC | ACC_FINAL,
    fields: &[],
    methods: &[
        NMethod("getSuperclass", "()Ljava/lang/Class;", P, Some(class_get_superclass)),
        NMethod("isEnum", "()Z", P, Some(class_is_enum)),
        NMethod("getEnumConstants", "()[Ljava/lang/Object;", P, Some(class_enum_constants)),
        NMethod("getName", "()Ljava/lang/String;", P, Some(class_get_name)),
        NMethod("toString", "()Ljava/lang/String;", P, Some(class_to_string)),
        NMethod("forName", "(Ljava/lang/String;)Ljava/lang/Class;", PS, Some(class_for_name)),
        NMethod("getField", "(Ljava/lang/String;)Ljava/lang/reflect/Field;", P, Some(class_get_field)),
        NMethod("getMethod", "(Ljava/lang/String;[Ljava/lang/Class;)Ljava/lang/reflect/Method;", P, Some(class_get_method)),
        NMethod("newInstance", "()Ljava/lang/Object;", P, Some(class_new_instance)),
        NMethod("isInstance", "(Ljava/lang/Object;)Z", P, Some(class_is_instance)),
        NMethod("isArray", "()Z", P, Some(class_is_array)),
        NMethod("isInterface", "()Z", P, Some(class_is_interface)),
        NMethod("getResourceAsStream", "(Ljava/lang/String;)Ljava/io/InputStream;", P, Some(class_get_resource)),
    ],
    alloc: AllocKind::Fields,
};

fn class_of(vm: &Vm, v: Value) -> JResult<crate::class::ClassId> {
    let o = v.as_ref()?.expect("this");
    match vm.heap.get(o).kind {
        ObjKind::ClassObj(c) => Ok(c),
        _ => bad("not a Class object"),
    }
}

fn class_get_superclass(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let cl = vm.class(class_of(vm, a[0])?);
    let parent = cl.super_class.filter(|_| cl.flags & ACC_INTERFACE == 0);
    Ok(Some(Value::Ref(parent.map(|c| vm.class_object(c)))))
}

fn is_enum(vm: &Vm, c: crate::class::ClassId) -> bool {
    const ACC_ENUM: u16 = 0x4000;
    let cl = vm.class(c);
    cl.flags & ACC_ENUM != 0 && cl.super_class.is_some_and(|p| vm.class(p).name.as_ref() == "java/lang/Enum")
}

fn class_is_enum(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    Ok(Some(Value::Int(is_enum(vm, class_of(vm, a[0])?) as i32)))
}

fn class_enum_constants(vm: &mut Vm, t: &mut Thread, a: &[Value]) -> R {
    let c = class_of(vm, a[0])?;
    if !is_enum(vm, c) {
        return Ok(Some(Value::Ref(None)));
    }
    // javac generates a static values() returning a fresh, correctly typed array.
    let desc = format!("()[L{};", vm.class(c).name);
    let sel = vm.selector("values", &desc);
    let Some(index) = vm.class(c).find_method(sel) else {
        return Ok(Some(Value::Ref(None)));
    };
    let m = crate::class::MethodId { class: c, index };
    if vm.method(m).flags & ACC_STATIC == 0 {
        return Ok(Some(Value::Ref(None)));
    }
    vm.init_class_nested(t, c)?;
    vm.invoke_nested(t, m, &[])
}

fn class_get_name(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let c = class_of(vm, a[0])?;
    let name = vm.class(c).name.replace('/', ".");
    Ok(Some(Value::Ref(Some(vm.new_string(&name)))))
}

fn class_to_string(vm: &mut Vm, _thread: &mut Thread, a: &[Value]) -> R {
    let c = class_of(vm, a[0])?;
    let cl = vm.class(c);
    if primitive_desc(&cl.name).is_some() {
        return class_get_name(vm, _thread, a);
    }
    let kind = if cl.is_interface() { "interface " } else { "class " };
    let s = format!("{kind}{}", cl.name.replace('/', "."));
    Ok(Some(Value::Ref(Some(vm.new_string(&s)))))
}

fn class_for_name(vm: &mut Vm, t: &mut Thread, a: &[Value]) -> R {
    let name = vm.rust_string(a[0].as_ref()?)?;
    if primitive_desc(&name).is_some() {
        return Err(vm.throw("java/lang/ClassNotFoundException", Some(&name)));
    }
    let c = match vm.load_class(&name.replace('.', "/")) {
        Ok(c) => c,
        Err(_) => return Err(vm.throw("java/lang/ClassNotFoundException", Some(&name))),
    };
    vm.init_class_nested(t, c)?;
    Ok(Some(Value::Ref(Some(vm.class_object(c)))))
}

fn class_new_instance(vm: &mut Vm, t: &mut Thread, a: &[Value]) -> R {
    let c = class_of(vm, a[0])?;
    if vm.class(c).flags & (ACC_ABSTRACT | ACC_INTERFACE) != 0 || vm.class(c).array_elem.is_some() {
        let n = vm.class(c).name.replace('/', ".");
        return Err(vm.throw("java/lang/InstantiationException", Some(&n)));
    }
    vm.init_class_nested(t, c)?;
    let o = vm.alloc_instance(c);
    let sel = vm.selector("<init>", "()V");
    let Some(idx) = vm.class(c).find_method(sel) else {
        let n = vm.class(c).name.replace('/', ".");
        return Err(vm.throw("java/lang/InstantiationException", Some(&n)));
    };
    let m = crate::class::MethodId { class: c, index: idx };
    vm.invoke_nested(t, m, &[Value::Ref(Some(o))])?;
    Ok(Some(Value::Ref(Some(o))))
}

fn class_is_instance(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let c = class_of(vm, a[0])?;
    let r = match a[1].as_ref()? {
        Some(o) => vm.is_assignable(vm.heap.get(o).class, c),
        None => false,
    };
    Ok(Some(Value::Int(r as i32)))
}

fn class_is_array(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let c = class_of(vm, a[0])?;
    Ok(Some(Value::Int(vm.class(c).array_elem.is_some() as i32)))
}

/// Resources come from the game jar. A relative name is resolved against the class's package.
fn class_get_resource(vm: &mut Vm, t: &mut Thread, a: &[Value]) -> R {
    let c = class_of(vm, a[0])?;
    let Some(name) = a[1].as_ref()? else { return Err(vm.npe()) };
    let name = vm.rust_string(Some(name))?;
    let path = match name.strip_prefix('/') {
        Some(abs) => abs.to_string(),
        None => match vm.class(c).name.rsplit_once('/') {
            Some((pkg, _)) => format!("{pkg}/{name}"),
            None => name,
        },
    };
    let Some(bytes) = vm.read_resource(&path) else { return Ok(Some(Value::Ref(None))) };
    let arr = vm.new_byte_array(&bytes)?;
    drop(bytes);
    let s = vm.new_object(t, "java/io/ByteArrayInputStream", "([B)V", &[Value::Ref(Some(arr))])?;
    Ok(Some(Value::Ref(Some(s))))
}

fn class_is_interface(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let c = class_of(vm, a[0])?;
    Ok(Some(Value::Int(vm.class(c).is_interface() as i32)))
}

// ---------------------------------------------------------------- System

static SYSTEM: NClass = NClass {
    name: "java/lang/System",
    sup: Some("java/lang/Object"),
    ifaces: &[],
    flags: ACC_PUBLIC | ACC_FINAL,
    fields: &[("out", "Ljava/io/PrintStream;", PS | ACC_FINAL), ("err", "Ljava/io/PrintStream;", PS | ACC_FINAL)],
    methods: &[
        NMethod("<clinit>", "()V", ACC_STATIC, Some(system_clinit)),
        NMethod("currentTimeMillis", "()J", PS, Some(system_time)),
        NMethod("nanoTime", "()J", PS, Some(system_nano_time)),
        NMethod("arraycopy", "(Ljava/lang/Object;ILjava/lang/Object;II)V", PS, Some(system_arraycopy)),
        NMethod("gc", "()V", PS, Some(system_gc)),
        NMethod("exit", "(I)V", PS, Some(system_exit)),
        NMethod("getProperty", "(Ljava/lang/String;)Ljava/lang/String;", PS, Some(system_get_property)),
        NMethod("identityHashCode", "(Ljava/lang/Object;)I", PS, Some(object_hash_code)),
    ],
    alloc: AllocKind::Fields,
};

fn system_clinit(vm: &mut Vm, _: &mut Thread, _: &[Value]) -> R {
    let ps = vm.load_class("java/io/PrintStream")?;
    let sys = vm.load_class("java/lang/System")?;
    for (slot, fd) in [(0usize, 1), (1, 2)] {
        let o = vm.alloc_instance(ps);
        vm.set_field(o, 0, Value::Int(fd));
        vm.class_mut(sys).statics[slot] = Value::Ref(Some(o));
    }
    Ok(None)
}

fn system_time(vm: &mut Vm, _: &mut Thread, _: &[Value]) -> R {
    Ok(Some(Value::Long(vm.config.epoch_ms.wrapping_add(vm.now_ms) as i64)))
}

fn system_exit(vm: &mut Vm, _: &mut Thread, _: &[Value]) -> R {
    vm.exited = true;
    vm.thread_yield()?;
    Ok(None)
}

/// Games often call System.gc() every frame; only collect once enough has been allocated.
fn system_gc(vm: &mut Vm, _: &mut Thread, _: &[Value]) -> R {
    if vm.heap.bytes >= vm.gc_live + (256 << 10) {
        vm.gc_requested = true;
        vm.thread_yield()?;
    }
    Ok(None)
}

fn system_get_property(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let key = vm.rust_string(a[0].as_ref()?)?;
    let val = vm.config.properties.iter().find(|(k, _)| *k == key).map(|(_, v)| v.clone());
    Ok(Some(match val {
        Some(v) => Value::Ref(Some(vm.new_string(&v))),
        None => Value::NULL,
    }))
}

fn system_arraycopy(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let (Some(src), Some(dst)) = (arg_ref(a[0])?, arg_ref(a[2])?) else { return Err(vm.npe()) };
    let (sp, dp, n) = (a[1].as_int()?, a[3].as_int()?, a[4].as_int()?);
    let len_of = |k: &ObjKind| -> Option<usize> {
        Some(match k {
            ObjKind::ArrI(x) => x.len(),
            ObjKind::ArrJ(x) => x.len(),
            ObjKind::ArrF(x) => x.len(),
            ObjKind::ArrD(x) => x.len(),
            ObjKind::ArrB(x) => x.len(),
            ObjKind::ArrC(x) => x.len(),
            ObjKind::ArrS(x) => x.len(),
            ObjKind::ArrRef(x) => x.len(),
            _ => return None,
        })
    };
    let (Some(sl), Some(dl)) = (len_of(&vm.heap.get(src).kind), len_of(&vm.heap.get(dst).kind)) else {
        return Err(vm.throw("java/lang/ArrayStoreException", None));
    };
    if sp < 0 || dp < 0 || n < 0 || sp as usize + n as usize > sl || dp as usize + n as usize > dl {
        return Err(vm.throw("java/lang/ArrayIndexOutOfBoundsException", None));
    }
    let (sp, dp, n) = (sp as usize, dp as usize, n as usize);
    if n == 0 {
        return Ok(None);
    }
    macro_rules! copy {
        ($variant:ident) => {{
            if src == dst {
                if let ObjKind::$variant(x) = &mut vm.heap.get_mut(src).kind {
                    x.copy_within(sp..sp + n, dp);
                }
                return Ok(None);
            }
            let tmp = match &vm.heap.get(src).kind {
                ObjKind::$variant(x) => x[sp..sp + n].to_vec(),
                _ => unreachable!(),
            };
            match &mut vm.heap.get_mut(dst).kind {
                ObjKind::$variant(y) => y[dp..dp + n].copy_from_slice(&tmp),
                _ => return Err(vm.throw("java/lang/ArrayStoreException", None)),
            }
        }};
    }
    match &vm.heap.get(src).kind {
        ObjKind::ArrI(_) => copy!(ArrI),
        ObjKind::ArrJ(_) => copy!(ArrJ),
        ObjKind::ArrF(_) => copy!(ArrF),
        ObjKind::ArrD(_) => copy!(ArrD),
        ObjKind::ArrB(_) => copy!(ArrB),
        ObjKind::ArrC(_) => copy!(ArrC),
        ObjKind::ArrS(_) => copy!(ArrS),
        ObjKind::ArrRef(_) => {
            if src != dst {
                // Element type check when the array classes differ.
                let (sc, dc) = (vm.heap.get(src).class, vm.heap.get(dst).class);
                if sc != dc {
                    if let Some(crate::class::ArrayElem::Ref(ec)) = vm.class(dc).array_elem {
                        let items = match &vm.heap.get(src).kind {
                            ObjKind::ArrRef(x) => x[sp..sp + n].to_vec(),
                            _ => unreachable!(),
                        };
                        for o in items.into_iter().flatten() {
                            if !vm.is_assignable(vm.heap.get(o).class, ec) {
                                return Err(vm.throw("java/lang/ArrayStoreException", None));
                            }
                        }
                    }
                }
            }
            copy!(ArrRef)
        }
        _ => unreachable!(),
    }
    Ok(None)
}

// ---------------------------------------------------------------- PrintStream

macro_rules! print_fns {
    ($($fname:ident, $kind:expr, $nl:expr;)*) => {$(
        fn $fname(vm: &mut Vm, t: &mut Thread, a: &[Value]) -> R {
            let text = match $kind {
                0u8 => String::new(),
                b'L' => String::from_utf16_lossy(&vm.obj_to_units(t, a[1].as_ref()?)?),
                b'A' => match a[1].as_ref()? {
                    Some(o) => match &vm.heap.get(o).kind {
                        ObjKind::ArrC(c) => String::from_utf16_lossy(c),
                        _ => return bad("print([C) on a non-char array"),
                    },
                    None => return Err(vm.npe()),
                },
                k => prim_to_string(a[1], k)?,
            };
            print_to(vm, a[0], &text, $nl)
        }
    )*};
}

print_fns! {
    ps_println, 0u8, true;
    ps_println_s, b'L', true;
    ps_println_o, b'L', true;
    ps_println_i, b'I', true;
    ps_println_j, b'J', true;
    ps_println_c, b'C', true;
    ps_println_z, b'Z', true;
    ps_println_f, b'F', true;
    ps_println_d, b'D', true;
    ps_println_ca, b'A', true;
    ps_print_s, b'L', false;
    ps_print_o, b'L', false;
    ps_print_i, b'I', false;
    ps_print_j, b'J', false;
    ps_print_c, b'C', false;
    ps_print_z, b'Z', false;
    ps_print_f, b'F', false;
    ps_print_d, b'D', false;
    ps_print_ca, b'A', false;
}

fn print_to(vm: &mut Vm, stream: Value, text: &str, newline: bool) -> R {
    let o = stream.as_ref()?.expect("this");
    let fd = vm.get_field(o, 0).as_int().unwrap_or(1);
    let buf = if fd == 2 { &mut vm.err_buf } else { &mut vm.out_buf };
    buf.push_str(text);
    if newline {
        buf.push('\n');
    }
    Ok(None)
}

static PRINT_STREAM: NClass = NClass {
    name: "java/io/PrintStream",
    sup: Some("java/lang/Object"),
    ifaces: &[],
    flags: ACC_PUBLIC,
    fields: &[("fd", "I", 0)],
    methods: &[
        NMethod("println", "()V", P, Some(ps_println)),
        NMethod("println", "(Ljava/lang/String;)V", P, Some(ps_println_s)),
        NMethod("println", "(Ljava/lang/Object;)V", P, Some(ps_println_o)),
        NMethod("println", "(I)V", P, Some(ps_println_i)),
        NMethod("println", "(J)V", P, Some(ps_println_j)),
        NMethod("println", "(C)V", P, Some(ps_println_c)),
        NMethod("println", "(Z)V", P, Some(ps_println_z)),
        NMethod("println", "(F)V", P, Some(ps_println_f)),
        NMethod("println", "(D)V", P, Some(ps_println_d)),
        NMethod("println", "([C)V", P, Some(ps_println_ca)),
        NMethod("print", "(Ljava/lang/String;)V", P, Some(ps_print_s)),
        NMethod("print", "(Ljava/lang/Object;)V", P, Some(ps_print_o)),
        NMethod("print", "(I)V", P, Some(ps_print_i)),
        NMethod("print", "(J)V", P, Some(ps_print_j)),
        NMethod("print", "(C)V", P, Some(ps_print_c)),
        NMethod("print", "(Z)V", P, Some(ps_print_z)),
        NMethod("print", "(F)V", P, Some(ps_print_f)),
        NMethod("print", "(D)V", P, Some(ps_print_d)),
        NMethod("print", "([C)V", P, Some(ps_print_ca)),
        NMethod("flush", "()V", P, Some(nop)),
    ],
    alloc: AllocKind::Fields,
};

// ---------------------------------------------------------------- Math

macro_rules! math_fns {
    ($($fname:ident($($p:ident: $acc:ident),*) -> $wrap:ident $body:expr;)*) => {$(
        fn $fname(_: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
            let mut _i = 0;
            $( let $p = a[_i].$acc()?; _i += 1; )*
            Ok(Some(Value::$wrap($body)))
        }
    )*};
}

math_fns! {
    abs_i(x: as_int) -> Int x.wrapping_abs();
    abs_j(x: as_long) -> Long x.wrapping_abs();
    abs_f(x: as_float) -> Float x.abs();
    abs_d(x: as_double) -> Double x.abs();
    max_i(x: as_int, y: as_int) -> Int x.max(y);
    max_j(x: as_long, y: as_long) -> Long x.max(y);
    max_f(x: as_float, y: as_float) -> Float if x.is_nan() || y.is_nan() { f32::NAN } else { x.max(y) };
    max_d(x: as_double, y: as_double) -> Double if x.is_nan() || y.is_nan() { f64::NAN } else { x.max(y) };
    min_i(x: as_int, y: as_int) -> Int x.min(y);
    min_j(x: as_long, y: as_long) -> Long x.min(y);
    min_f(x: as_float, y: as_float) -> Float if x.is_nan() || y.is_nan() { f32::NAN } else { x.min(y) };
    min_d(x: as_double, y: as_double) -> Double if x.is_nan() || y.is_nan() { f64::NAN } else { x.min(y) };
    pow_d(x: as_double, y: as_double) -> Double x.powf(y);
    atan2_d(y: as_double, x: as_double) -> Double y.atan2(x);
    bit_count(x: as_int) -> Int x.count_ones() as i32;
    signum_i(x: as_int) -> Int x.signum();
    sqrt_d(x: as_double) -> Double x.sqrt();
    sin_d(x: as_double) -> Double x.sin();
    cos_d(x: as_double) -> Double x.cos();
    tan_d(x: as_double) -> Double x.tan();
    floor_d(x: as_double) -> Double x.floor();
    ceil_d(x: as_double) -> Double x.ceil();
    to_radians(x: as_double) -> Double x.to_radians();
    to_degrees(x: as_double) -> Double x.to_degrees();
}

static MATH: NClass = NClass {
    name: "java/lang/Math",
    sup: Some("java/lang/Object"),
    ifaces: &[],
    flags: ACC_PUBLIC | ACC_FINAL,
    fields: &[],
    methods: &[
        NMethod("abs", "(I)I", PS, Some(abs_i)),
        NMethod("abs", "(J)J", PS, Some(abs_j)),
        NMethod("abs", "(F)F", PS, Some(abs_f)),
        NMethod("abs", "(D)D", PS, Some(abs_d)),
        NMethod("max", "(II)I", PS, Some(max_i)),
        NMethod("max", "(JJ)J", PS, Some(max_j)),
        NMethod("max", "(FF)F", PS, Some(max_f)),
        NMethod("max", "(DD)D", PS, Some(max_d)),
        NMethod("min", "(II)I", PS, Some(min_i)),
        NMethod("min", "(JJ)J", PS, Some(min_j)),
        NMethod("min", "(FF)F", PS, Some(min_f)),
        NMethod("min", "(DD)D", PS, Some(min_d)),
        NMethod("pow", "(DD)D", PS, Some(pow_d)),
        NMethod("atan2", "(DD)D", PS, Some(atan2_d)),
        NMethod("sqrt", "(D)D", PS, Some(sqrt_d)),
        NMethod("round", "(D)J", PS, Some(round_d)),
        NMethod("round", "(F)I", PS, Some(round_f)),
        NMethod("sin", "(D)D", PS, Some(sin_d)),
        NMethod("cos", "(D)D", PS, Some(cos_d)),
        NMethod("tan", "(D)D", PS, Some(tan_d)),
        NMethod("floor", "(D)D", PS, Some(floor_d)),
        NMethod("ceil", "(D)D", PS, Some(ceil_d)),
        NMethod("toRadians", "(D)D", PS, Some(to_radians)),
        NMethod("toDegrees", "(D)D", PS, Some(to_degrees)),
    ],
    alloc: AllocKind::Fields,
};

// ---------------------------------------------------------------- Integer

static INTEGER: NClass = NClass {
    name: "java/lang/Integer",
    sup: Some("java/lang/Number"),
    ifaces: &[],
    flags: ACC_PUBLIC | ACC_FINAL,
    fields: &[("value", "I", ACC_FINAL), ("TYPE", "Ljava/lang/Class;", PS | ACC_FINAL)],
    methods: &[
        NMethod("<clinit>", "()V", ACC_STATIC, Some(integer_clinit)),
        NMethod("<init>", "(I)V", P, Some(integer_init)),
        NMethod("bitCount", "(I)I", PS, Some(bit_count)),
        NMethod("signum", "(I)I", PS, Some(signum_i)),
        NMethod("byteValue", "()B", P, Some(integer_byte)),
        NMethod("shortValue", "()S", P, Some(integer_short)),
        NMethod("longValue", "()J", P, Some(integer_long)),
        NMethod("floatValue", "()F", P, Some(integer_float)),
        NMethod("doubleValue", "()D", P, Some(integer_double)),
        NMethod("intValue", "()I", P, Some(integer_value)),
        NMethod("hashCode", "()I", P, Some(integer_value)),
        NMethod("equals", "(Ljava/lang/Object;)Z", P, Some(integer_equals)),
        NMethod("toString", "()Ljava/lang/String;", P, Some(integer_to_string_this)),
        NMethod("toString", "(I)Ljava/lang/String;", PS, Some(integer_to_string)),
        NMethod("toString", "(II)Ljava/lang/String;", PS, Some(integer_to_string_radix)),
        NMethod("toHexString", "(I)Ljava/lang/String;", PS, Some(integer_to_hex)),
        NMethod("toBinaryString", "(I)Ljava/lang/String;", PS, Some(integer_to_bin)),
        NMethod("toOctalString", "(I)Ljava/lang/String;", PS, Some(integer_to_oct)),
        NMethod("parseInt", "(Ljava/lang/String;)I", PS, Some(integer_parse)),
        NMethod("parseInt", "(Ljava/lang/String;I)I", PS, Some(integer_parse_radix)),
        NMethod("valueOf", "(Ljava/lang/String;)Ljava/lang/Integer;", PS, Some(integer_value_of)),
        NMethod("valueOf", "(I)Ljava/lang/Integer;", PS, Some(integer_value_of_int)),
    ],
    alloc: AllocKind::Fields,
};

fn integer_byte(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    Ok(Some(Value::Int(integer_field(vm, a[0])? as i8 as i32)))
}
fn integer_short(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    Ok(Some(Value::Int(integer_field(vm, a[0])? as i16 as i32)))
}
fn integer_long(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    Ok(Some(Value::Long(integer_field(vm, a[0])? as i64)))
}
fn integer_float(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    Ok(Some(Value::Float(integer_field(vm, a[0])? as f32)))
}
fn integer_double(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    Ok(Some(Value::Double(integer_field(vm, a[0])? as f64)))
}
fn integer_field(vm: &Vm, v: Value) -> JResult<i32> {
    let o = v.as_ref()?.expect("this");
    match &vm.heap.get(o).kind {
        ObjKind::Fields(_) => vm.get_field(o, 0).as_int(),
        _ => bad("not an Integer"),
    }
}

fn integer_init(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let o = a[0].as_ref()?.expect("this");
    vm.set_field(o, 0, a[1]);
    Ok(None)
}

fn integer_value(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    Ok(Some(Value::Int(integer_field(vm, a[0])?)))
}

fn integer_equals(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let Some(other) = a[1].as_ref()? else { return Ok(Some(Value::Int(0))) };
    let same_class = vm.heap.get(other).class == vm.heap.get(a[0].as_ref()?.expect("this")).class;
    let eq = same_class && integer_field(vm, a[0])? == integer_field(vm, a[1])?;
    Ok(Some(Value::Int(eq as i32)))
}

fn str_result(vm: &mut Vm, s: &str) -> R {
    Ok(Some(Value::Ref(Some(vm.new_string(s)))))
}

fn integer_to_string_this(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let v = integer_field(vm, a[0])?;
    str_result(vm, &v.to_string())
}

fn integer_to_string(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    str_result(vm, &a[0].as_int()?.to_string())
}

fn to_radix(v: i64, radix: u32) -> String {
    let radix = if (2..=36).contains(&radix) { radix } else { 10 };
    if v == 0 {
        return "0".into();
    }
    let neg = v < 0;
    let mut n = v.unsigned_abs();
    let mut digits = Vec::new();
    while n > 0 {
        digits.push(std::char::from_digit((n % radix as u64) as u32, radix).unwrap());
        n /= radix as u64;
    }
    if neg {
        digits.push('-');
    }
    digits.iter().rev().collect()
}

fn integer_to_string_radix(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let s = to_radix(a[0].as_int()? as i64, a[1].as_int()? as u32);
    str_result(vm, &s)
}

fn integer_to_hex(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    str_result(vm, &format!("{:x}", a[0].as_int()? as u32))
}

fn integer_to_bin(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    str_result(vm, &format!("{:b}", a[0].as_int()? as u32))
}

fn integer_to_oct(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    str_result(vm, &format!("{:o}", a[0].as_int()? as u32))
}

pub(crate) fn parse_int(vm: &mut Vm, s: Value, radix: i32) -> JResult<i32> {
    let text = match s.as_ref()? {
        Some(_) => vm.rust_string(s.as_ref()?)?,
        None => return Err(vm.throw("java/lang/NumberFormatException", Some("null"))),
    };
    let ok = (2..=36).contains(&radix) && !text.starts_with('+');
    match ok.then(|| i32::from_str_radix(&text, radix as u32).ok()).flatten() {
        Some(v) => Ok(v),
        None => Err(vm.throw("java/lang/NumberFormatException", Some(&text))),
    }
}

fn integer_parse(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    Ok(Some(Value::Int(parse_int(vm, a[0], 10)?)))
}

fn integer_parse_radix(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let r = a[1].as_int()?;
    Ok(Some(Value::Int(parse_int(vm, a[0], r)?)))
}

fn integer_value_of(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let v = parse_int(vm, a[0], 10)?;
    let c = vm.load_class("java/lang/Integer")?;
    let o = vm.alloc_instance(c);
    vm.set_field(o, 0, Value::Int(v));
    Ok(Some(Value::Ref(Some(o))))
}

// ---------------------------------------------------------------- Runnable

static RUNNABLE: NClass = NClass {
    name: "java/lang/Runnable",
    sup: Some("java/lang/Object"),
    ifaces: &[],
    flags: ACC_PUBLIC | ACC_INTERFACE | ACC_ABSTRACT,
    fields: &[],
    methods: &[NMethod("run", "()V", P | ACC_ABSTRACT, None)],
    alloc: AllocKind::Fields,
};

// ---------------------------------------------------------------- Throwable and subclasses

static THROWABLE: NClass = NClass {
    name: "java/lang/Throwable",
    sup: Some("java/lang/Object"),
    ifaces: &[],
    flags: ACC_PUBLIC,
    // `message` must stay slot 0: Vm::new_throwable relies on it.
    fields: &[("message", "Ljava/lang/String;", 0), ("cause", "Ljava/lang/Throwable;", 0)],
    methods: &[
        NMethod("<init>", "()V", P, Some(nop)),
        NMethod("<init>", "(Ljava/lang/String;)V", P, Some(throwable_init_msg)),
        NMethod("getCause", "()Ljava/lang/Throwable;", P, Some(throwable_cause)),
        NMethod("initCause", "(Ljava/lang/Throwable;)Ljava/lang/Throwable;", P, Some(throwable_init_cause)),
        NMethod("getMessage", "()Ljava/lang/String;", P, Some(throwable_get_message)),
        NMethod("toString", "()Ljava/lang/String;", P, Some(throwable_to_string)),
        NMethod("printStackTrace", "()V", P, Some(throwable_print_stack_trace)),
    ],
    alloc: AllocKind::Fields,
};

static ARRAY_INDEX_OOB: NClass = NClass {
    name: "java/lang/ArrayIndexOutOfBoundsException",
    sup: Some("java/lang/IndexOutOfBoundsException"),
    ifaces: &[],
    flags: ACC_PUBLIC,
    fields: &[],
    methods: &[NMethod("<init>", "(I)V", P, Some(aioobe_init_index))],
    alloc: AllocKind::Fields,
};

fn aioobe_init_index(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let o = a[0].as_ref()?.expect("this");
    let msg = vm.new_string(&format!("Array index out of range: {}", a[1].as_int()?));
    vm.set_field(o, 0, Value::Ref(Some(msg)));
    Ok(None)
}

fn throwable_init_msg(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let o = a[0].as_ref()?.expect("this");
    vm.set_field(o, 0, a[1]);
    Ok(None)
}

fn throwable_cause(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    Ok(Some(vm.get_field(a[0].as_ref()?.expect("this"), 1)))
}

fn throwable_init_cause(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let o = a[0].as_ref()?.expect("this");
    if a[1].as_ref()? == Some(o) {
        return Err(vm.throw("java/lang/IllegalArgumentException", None));
    }
    if vm.get_field(o, 1).as_ref()?.is_some() {
        return Err(vm.throw("java/lang/IllegalStateException", None));
    }
    vm.set_field(o, 1, a[1]);
    Ok(Some(a[0]))
}

fn throwable_get_message(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let o = a[0].as_ref()?.expect("this");
    match &vm.heap.get(o).kind {
        ObjKind::Fields(_) => Ok(Some(vm.get_field(o, 0))),
        _ => bad("not a Throwable"),
    }
}

fn throwable_to_string(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let o = a[0].as_ref()?.expect("this");
    let name = vm.class(vm.heap.get(o).class).name.replace('/', ".");
    let msg = match &vm.heap.get(o).kind {
        ObjKind::Fields(_) => vm.get_field(o, 0).as_ref()?,
        _ => None,
    };
    let s = match msg {
        Some(m) => format!("{name}: {}", vm.rust_string(Some(m))?),
        None => name,
    };
    str_result(vm, &s)
}

fn throwable_print_stack_trace(vm: &mut Vm, t: &mut Thread, a: &[Value]) -> R {
    let o = a[0].as_ref()?.expect("this");
    let s = vm.throwable_to_string(t, o);
    vm.err_buf.push_str(&s);
    vm.err_buf.push('\n');
    Ok(None)
}

macro_rules! throwables {
    ($($id:ident = $name:literal : $sup:literal;)*) => {$(
        static $id: NClass = NClass {
            name: $name,
            sup: Some($sup),
            ifaces: &[],
            flags: ACC_PUBLIC,
            fields: &[],
            methods: &[],
            alloc: AllocKind::Fields,
        };
    )*};
}

throwables! {
    EXCEPTION = "java/lang/Exception" : "java/lang/Throwable";
    ERROR = "java/lang/Error" : "java/lang/Throwable";
    RUNTIME_EXCEPTION = "java/lang/RuntimeException" : "java/lang/Exception";
    ARITHMETIC = "java/lang/ArithmeticException" : "java/lang/RuntimeException";
    INDEX_OOB = "java/lang/IndexOutOfBoundsException" : "java/lang/RuntimeException";
    STRING_INDEX_OOB = "java/lang/StringIndexOutOfBoundsException" : "java/lang/IndexOutOfBoundsException";
    NPE = "java/lang/NullPointerException" : "java/lang/RuntimeException";
    CLASS_CAST = "java/lang/ClassCastException" : "java/lang/RuntimeException";
    NEG_ARRAY_SIZE = "java/lang/NegativeArraySizeException" : "java/lang/RuntimeException";
    ILLEGAL_ARG = "java/lang/IllegalArgumentException" : "java/lang/RuntimeException";
    NUMBER_FORMAT = "java/lang/NumberFormatException" : "java/lang/IllegalArgumentException";
    ILLEGAL_STATE = "java/lang/IllegalStateException" : "java/lang/RuntimeException";
    ARRAY_STORE = "java/lang/ArrayStoreException" : "java/lang/RuntimeException";
    INTERRUPTED = "java/lang/InterruptedException" : "java/lang/Exception";
    CLASS_NOT_FOUND = "java/lang/ClassNotFoundException" : "java/lang/Exception";
    INSTANTIATION_EXC = "java/lang/InstantiationException" : "java/lang/Exception";
    IO_EXCEPTION = "java/io/IOException" : "java/lang/Exception";
    VM_ERROR = "java/lang/VirtualMachineError" : "java/lang/Error";
    OOM = "java/lang/OutOfMemoryError" : "java/lang/VirtualMachineError";
    STACK_OVERFLOW = "java/lang/StackOverflowError" : "java/lang/VirtualMachineError";
    LINKAGE_ERROR = "java/lang/LinkageError" : "java/lang/Error";
    NO_CLASS_DEF = "java/lang/NoClassDefFoundError" : "java/lang/LinkageError";
    INCOMPATIBLE_CLASS_CHANGE = "java/lang/IncompatibleClassChangeError" : "java/lang/LinkageError";
    NO_SUCH_METHOD = "java/lang/NoSuchMethodError" : "java/lang/IncompatibleClassChangeError";
    NO_SUCH_FIELD = "java/lang/NoSuchFieldError" : "java/lang/IncompatibleClassChangeError";
    INSTANTIATION_ERR = "java/lang/InstantiationError" : "java/lang/LinkageError";
    ABSTRACT_METHOD = "java/lang/AbstractMethodError" : "java/lang/LinkageError";
    EXC_IN_INIT = "java/lang/ExceptionInInitializerError" : "java/lang/LinkageError";
}

// ---------------------------------------------------------------- Java SE additions

fn integer_value_of_int(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let v = a[0].as_int()?;
    let c = vm.load_class("java/lang/Integer")?;
    let o = vm.alloc_instance(c);
    vm.set_field(o, 0, Value::Int(v));
    Ok(Some(Value::Ref(Some(o))))
}

/// Math.round: floor(x + 0.5), NaN -> 0, saturating.
fn round_d(_: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let x = a[0].as_double()?;
    let r = if x.is_nan() { 0 } else { (x + 0.5).floor() as i64 };
    Ok(Some(Value::Long(r)))
}

fn round_f(_: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let x = a[0].as_float()?;
    let r = if x.is_nan() { 0 } else { (x + 0.5).floor() as i32 };
    Ok(Some(Value::Int(r)))
}

fn system_nano_time(vm: &mut Vm, _: &mut Thread, _: &[Value]) -> R {
    Ok(Some(Value::Long(vm.now_ms.wrapping_mul(1_000_000) as i64)))
}

// ---- minimal reflection: public methods and fields by name ----

pub(super) fn primitive_desc(name: &str) -> Option<&'static str> {
    Some(match name {
        "boolean" => "Z",
        "byte" => "B",
        "char" => "C",
        "double" => "D",
        "float" => "F",
        "int" => "I",
        "long" => "J",
        "short" => "S",
        "void" => "V",
        _ => return None,
    })
}

pub(super) fn primitive_type(vm: &mut Vm, _: &mut Thread, a: &[Value]) -> R {
    let name = vm.rust_string(a[0].as_ref()?)?;
    if primitive_desc(&name).is_none() {
        return Err(vm.throw("java/lang/IllegalArgumentException", None));
    }
    let c = vm.load_class(&name)?;
    Ok(Some(Value::Ref(Some(vm.class_object(c)))))
}

fn integer_clinit(vm: &mut Vm, _: &mut Thread, _: &[Value]) -> R {
    let c = vm.load_class("int")?;
    let obj = vm.class_object(c);
    let integer = vm.load_class("java/lang/Integer")?;
    vm.class_mut(integer).statics[0] = Value::Ref(Some(obj));
    Ok(None)
}

/// Descriptor of a class object as a parameter type.
fn class_desc(vm: &Vm, c: crate::class::ClassId) -> String {
    let n = &vm.class(c).name;
    if let Some(desc) = primitive_desc(n) {
        desc.to_string()
    } else if n.starts_with('[') {
        n.to_string()
    } else {
        format!("L{n};")
    }
}

fn class_get_method(vm: &mut Vm, t: &mut Thread, a: &[Value]) -> R {
    let c = class_of(vm, a[0])?;
    let name = vm.rust_string(a[1].as_ref()?)?;
    let mut prefix = String::from("(");
    if let Some(arr) = a[2].as_ref()? {
        let elems: Vec<crate::value::Ref> = match &vm.heap.get(arr).kind {
            ObjKind::ArrRef(e) => e.to_vec(),
            _ => return bad("getMethod parameter types are not Class[]"),
        };
        for e in elems {
            let pc = class_of(vm, Value::Ref(e))?;
            prefix.push_str(&class_desc(vm, pc));
        }
    }
    prefix.push(')');
    let mut cur = Some(c);
    while let Some(k) = cur {
        let cl = vm.class(k);
        if let Some(i) = cl.methods.iter().position(|m| *m.name == *name && m.desc.starts_with(&prefix) && m.flags & ACC_PUBLIC != 0) {
            let args = [Value::Int(k.0 as i32), Value::Int(i as i32), Value::Ref(a[1].as_ref()?)];
            let o = vm.new_object(t, "java/lang/reflect/Method", "(IILjava/lang/String;)V", &args)?;
            return Ok(Some(Value::Ref(Some(o))));
        }
        cur = cl.super_class;
    }
    Err(vm.throw("java/lang/NoSuchMethodException", Some(&name)))
}

fn class_get_field(vm: &mut Vm, t: &mut Thread, a: &[Value]) -> R {
    let c = class_of(vm, a[0])?;
    let name = vm.rust_string(a[1].as_ref()?)?;
    let mut cur = Some(c);
    while let Some(k) = cur {
        let cl = vm.class(k);
        if let Some(f) = cl.fields.iter().find(|f| *f.name == *name && f.flags & ACC_PUBLIC != 0) {
            let (slot, is_static, desc) = (f.slot, f.flags & ACC_STATIC != 0, f.desc.to_string());
            let desc = Value::Ref(Some(vm.new_string(&desc)));
            let args = [Value::Int(k.0 as i32), Value::Int(slot as i32), Value::Int(is_static as i32), Value::Ref(a[1].as_ref()?), desc];
            let o = vm.new_object(t, "java/lang/reflect/Field", "(IIZLjava/lang/String;Ljava/lang/String;)V", &args)?;
            return Ok(Some(Value::Ref(Some(o))));
        }
        cur = cl.super_class;
    }
    Err(vm.throw("java/lang/NoSuchFieldException", Some(&name)))
}

/// Box a primitive for reflection results (desc: the type's first descriptor char).
fn box_value(vm: &mut Vm, t: &mut Thread, v: Value, desc: u8) -> JResult<Value> {
    let (class, ctor) = match desc {
        b'I' => return integer_value_of_int(vm, t, &[v]).map(|r| r.unwrap_or(Value::NULL)),
        b'Z' => ("java/lang/Boolean", "(Z)V"),
        b'J' => ("java/lang/Long", "(J)V"),
        b'F' => ("java/lang/Float", "(F)V"),
        b'D' => ("java/lang/Double", "(D)V"),
        b'S' => ("java/lang/Short", "(S)V"),
        b'B' => ("java/lang/Byte", "(B)V"),
        b'C' => ("java/lang/Character", "(C)V"),
        _ => return Ok(v),
    };
    Ok(Value::Ref(Some(vm.new_object(t, class, ctor, &[v])?)))
}

/// Unbox a wrapper object for a primitive parameter.
fn unbox_value(vm: &mut Vm, v: Value, desc: u8) -> JResult<Value> {
    if !matches!(desc, b'I' | b'Z' | b'J' | b'F' | b'D' | b'S' | b'B' | b'C') {
        return Ok(v);
    }
    let Some(o) = v.as_ref()? else { return Err(vm.npe()) };
    let c = vm.heap.get(o).class;
    let slot = vm.instance_field_slot(c, "value").unwrap_or(0);
    let raw = match &vm.heap.get(o).kind {
        ObjKind::Fields(_) => vm.get_field(o, slot),
        _ => return Err(vm.throw("java/lang/IllegalArgumentException", Some("argument type mismatch"))),
    };
    Ok(match (desc, raw) {
        (b'J', Value::Int(i)) => Value::Long(i as i64),
        (b'F', Value::Int(i)) => Value::Float(i as f32),
        (b'D', Value::Int(i)) => Value::Double(i as f64),
        (b'D', Value::Float(f)) => Value::Double(f as f64),
        (b'D', Value::Long(l)) => Value::Double(l as f64),
        (b'F', Value::Long(l)) => Value::Float(l as f32),
        (_, r) => r,
    })
}

/// The first descriptor char of each parameter, and of the return type.
fn desc_kinds(desc: &str) -> (Vec<u8>, u8) {
    let b = desc.as_bytes();
    let mut params = Vec::new();
    let mut i = 1;
    while i < b.len() && b[i] != b')' {
        let start = b[i];
        while b[i] == b'[' {
            i += 1;
        }
        if b[i] == b'L' {
            while b[i] != b';' {
                i += 1;
            }
        }
        i += 1;
        params.push(if start == b'[' { b'L' } else { start });
    }
    let ret = b.get(i + 1).copied().unwrap_or(b'V');
    (params, if ret == b'[' { b'L' } else { ret })
}

pub(super) fn method_invoke(vm: &mut Vm, t: &mut Thread, a: &[Value]) -> R {
    let m = crate::class::MethodId { class: crate::class::ClassId(a[0].as_int()? as u32), index: a[1].as_int()? as u16 };
    let (desc, is_static, sel) = {
        let meth = vm.method(m);
        (meth.desc.to_string(), meth.flags & ACC_STATIC != 0, meth.selector)
    };
    let (kinds, ret) = desc_kinds(&desc);
    let given: Vec<Value> = match a[3].as_ref()? {
        Some(arr) => match &vm.heap.get(arr).kind {
            ObjKind::ArrRef(e) => e.iter().map(|r| Value::Ref(*r)).collect(),
            _ => return bad("invoke arguments are not Object[]"),
        },
        None => Vec::new(),
    };
    if given.len() != kinds.len() {
        return Err(vm.throw("java/lang/IllegalArgumentException", Some("wrong number of arguments")));
    }
    let mut args = Vec::with_capacity(kinds.len() + 1);
    let mut target = m;
    if !is_static {
        let Some(o) = a[2].as_ref()? else { return Err(vm.npe()) };
        let oc = vm.heap.get(o).class;
        if let Some(v) = vm.find_virtual(oc, sel) {
            target = v;
        }
        args.push(Value::Ref(Some(o)));
    } else {
        vm.init_class_nested(t, m.class)?;
    }
    for (v, k) in given.into_iter().zip(kinds) {
        args.push(unbox_value(vm, v, k)?);
    }
    let r = vm.invoke_nested(t, target, &args)?;
    match r {
        Some(v) => Ok(Some(box_value(vm, t, v, ret)?)),
        None => Ok(Some(Value::NULL)),
    }
}

pub(super) fn field_get(vm: &mut Vm, t: &mut Thread, a: &[Value]) -> R {
    let c = crate::class::ClassId(a[0].as_int()? as u32);
    let slot = a[1].as_int()? as usize;
    let is_static = a[2].as_int()? != 0;
    let desc = vm.rust_string(a[3].as_ref()?)?;
    let v = if is_static {
        vm.init_class_nested(t, c)?;
        vm.class(c).statics.get(slot).copied().unwrap_or(Value::NULL)
    } else {
        let Some(o) = a[4].as_ref()? else { return Err(vm.npe()) };
        match &vm.heap.get(o).kind {
            ObjKind::Fields(_) => vm.get_field(o, slot),
            _ => return bad("field of a non-object"),
        }
    };
    let kind = desc.as_bytes().first().copied().unwrap_or(b'L');
    Ok(Some(box_value(vm, t, v, kind)?))
}

pub(super) fn field_set(vm: &mut Vm, t: &mut Thread, a: &[Value]) -> R {
    let c = crate::class::ClassId(a[0].as_int()? as u32);
    let slot = a[1].as_int()? as usize;
    let is_static = a[2].as_int()? != 0;
    let field = vm.classes.get(c.0 as usize).and_then(|cl| {
        cl.fields.iter().find(|f| {
            f.slot as usize == slot && (f.flags & ACC_STATIC != 0) == is_static
                && f.flags & (ACC_FINAL | ACC_PUBLIC) == ACC_PUBLIC
        })
    });
    let Some(f) = field else { return Err(vm.throw("java/lang/IllegalAccessException", None)) };
    let desc = f.desc.to_string();
    let kind = desc.as_bytes()[0];
    let value = a[4].as_ref()?;
    if kind == b'L' || kind == b'[' {
        if let Some(o) = value {
            let name = if kind == b'L' { &desc[1..desc.len() - 1] } else { &desc };
            let target = vm.load_class(name)?;
            if !vm.is_assignable(vm.heap.get(o).class, target) {
                return Err(vm.throw("java/lang/IllegalArgumentException", None));
            }
        }
    } else {
        let Some(o) = value else { return Err(vm.throw("java/lang/IllegalArgumentException", None)) };
        let allowed = match &*vm.class(vm.heap.get(o).class).name {
            "java/lang/Boolean" => "Z",
            "java/lang/Byte" => "BSIJFD",
            "java/lang/Short" => "SIJFD",
            "java/lang/Character" => "CIJFD",
            "java/lang/Integer" => "IJFD",
            "java/lang/Long" => "JFD",
            "java/lang/Float" => "FD",
            "java/lang/Double" => "D",
            _ => "",
        };
        if !allowed.as_bytes().contains(&kind) {
            return Err(vm.throw("java/lang/IllegalArgumentException", None));
        }
    }
    let v = unbox_value(vm, a[4], kind)?;
    if is_static {
        vm.init_class_nested(t, c)?;
        vm.class_mut(c).statics[slot] = v;
    } else {
        let Some(o) = a[3].as_ref()? else { return Err(vm.npe()) };
        if !vm.is_assignable(vm.heap.get(o).class, c) {
            return Err(vm.throw("java/lang/IllegalArgumentException", None));
        }
        vm.set_field(o, slot, v);
    }
    Ok(None)
}
