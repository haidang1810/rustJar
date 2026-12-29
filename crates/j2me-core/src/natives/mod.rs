//! Built-in classes implemented in Rust (CLDC/MIDP library). Static tables only: no mutable globals.

mod lang;
pub(crate) mod media;
mod midp;
mod rt;
pub(crate) mod string;

use crate::class::{AllocKind, ClassDef, ClassId, MethodBody};
use crate::classfile::{ACC_PUBLIC, ACC_STATIC};
use crate::heap::{JStr, ObjKind};
use crate::interp::{Exec, Thread};
use crate::value::{bad, Flow, JResult, ObjId, Ref, Value, VmError};
use crate::Vm;

pub(crate) type NativeFn = fn(&mut Vm, &mut Thread, &[Value]) -> JResult<Option<Value>>;

pub(crate) struct NMethod(pub &'static str, pub &'static str, pub u16, pub Option<NativeFn>);

pub(crate) struct NClass {
    pub name: &'static str,
    pub sup: Option<&'static str>,
    pub ifaces: &'static [&'static str],
    pub flags: u16,
    pub fields: &'static [(&'static str, &'static str, u16)],
    pub methods: &'static [NMethod],
    pub alloc: AllocKind,
}

pub(crate) const P: u16 = ACC_PUBLIC;
pub(crate) const PS: u16 = ACC_PUBLIC | ACC_STATIC;

fn all_classes() -> impl Iterator<Item = &'static NClass> {
    lang::CLASSES.iter().chain(string::CLASSES.iter()).copied()
}

/// Build the definition of a built-in class, if `name` is one.
pub(crate) fn native_class(name: &str) -> Option<ClassDef> {
    if name == "java/lang/StringBuilder" {
        // Java SE's StringBuilder: the same implementation as StringBuffer.
        let mut def = native_class("java/lang/StringBuffer")?;
        let fix = |s: &str| s.replace("Ljava/lang/StringBuffer;", "Ljava/lang/StringBuilder;");
        def.name = name.into();
        for m in def.methods.iter_mut() {
            m.1 = fix(&m.1).into();
        }
        // append(StringBuffer) stays as is; also accept a StringBuilder argument.
        let extra = def.methods.iter().find_map(|m| match m.3 {
            MethodBody::Native(f) if &*m.0 == "append" && &*m.1 == "(Ljava/lang/StringBuilder;)Ljava/lang/StringBuilder;" => {
                Some(("append".into(), "(Ljava/lang/StringBuffer;)Ljava/lang/StringBuilder;".into(), m.2, MethodBody::Native(f)))
            }
            _ => None,
        });
        def.methods.extend(extra);
        return Some(def);
    }
    if lang::primitive_desc(name).is_some() {
        return Some(ClassDef {
            name: name.into(),
            flags: ACC_PUBLIC | crate::classfile::ACC_ABSTRACT | crate::classfile::ACC_FINAL,
            super_name: None,
            interfaces: Vec::new(),
            constants: Vec::new(),
            strings: "".into(),
            ref_slots: 0,
            fields: Vec::new(),
            methods: Vec::new(),
            alloc: AllocKind::Fields,
        });
    }
    let nc = all_classes().find(|c| c.name == name)?;
    Some(ClassDef {
        name: nc.name.into(),
        flags: nc.flags,
        super_name: nc.sup.map(Into::into),
        interfaces: nc.ifaces.iter().map(|&i| i.into()).collect(),
        constants: Vec::new(),
        strings: "".into(),
        ref_slots: 0,
        fields: nc.fields.iter().map(|&(n, d, f)| (n.into(), d.into(), f, None)).collect(),
        methods: nc
            .methods
            .iter()
            .map(|m| {
                let body = match m.3 {
                    Some(f) => MethodBody::Native(f),
                    None => MethodBody::Abstract,
                };
                (m.0.into(), m.1.into(), m.2, body)
            })
            .collect(),
        alloc: nc.alloc,
    })
}

/// Implementation of a `native` method declared in a class file: the Java part of the library
/// (rt/src) and, later, vendor APIs.
pub(crate) fn lookup_override(class: &str, name: &str, desc: &str) -> Option<NativeFn> {
    rt::NATIVES
        .iter()
        .chain(midp::NATIVES.iter())
        .chain(media::NATIVES.iter())
        .find(|n| n.0 == class && n.1 == name && n.2 == desc)
        .map(|n| n.3)
}

// ---- helpers shared by native implementations ----

pub(crate) fn arg_ref(v: Value) -> JResult<Ref> {
    v.as_ref()
}

impl Vm {
    pub(crate) fn string_class(&mut self) -> ClassId {
        if let Some(c) = self.string_class_id {
            return c;
        }
        let c = self.load_class("java/lang/String").expect("java/lang/String is built in");
        self.string_class_id = Some(c);
        c
    }

    pub(crate) fn new_jstr(&mut self, j: JStr) -> ObjId {
        let c = self.string_class();
        self.heap.alloc(c, ObjKind::Str(j))
    }

    pub(crate) fn new_string(&mut self, s: &str) -> ObjId {
        self.new_jstr(JStr::from_str(s))
    }

    pub(crate) fn new_string_units(&mut self, u: &[u16]) -> ObjId {
        self.new_jstr(JStr::from_units(u))
    }

    pub(crate) fn intern(&mut self, j: JStr) -> ObjId {
        if let Some(&o) = self.interned.get(&j) {
            return o;
        }
        let o = self.new_jstr(j.clone());
        self.interned.insert(j, o);
        o
    }

    /// The string contents of a reference that must be a non-null String.
    pub(crate) fn jstr(&mut self, r: Ref) -> JResult<&JStr> {
        let Some(o) = r else { return Err(self.npe()) };
        match &self.heap.get(o).kind {
            ObjKind::Str(s) => Ok(s),
            _ => bad("expected a String"),
        }
    }

    pub(crate) fn rust_string(&mut self, r: Ref) -> JResult<String> {
        Ok(self.jstr(r)?.to_string_lossy())
    }

    pub(crate) fn class_object(&mut self, c: ClassId) -> ObjId {
        if let Some(o) = self.class(c).class_obj {
            return o;
        }
        let cc = self.load_class("java/lang/Class").expect("java/lang/Class is built in");
        let o = self.heap.alloc(cc, ObjKind::ClassObj(c));
        self.class_mut(c).class_obj = Some(o);
        o
    }

    /// `String.valueOf(Object)`: calls `toString()` for non-strings.
    pub(crate) fn obj_to_units(&mut self, t: &mut Thread, r: Ref) -> JResult<Vec<u16>> {
        let Some(o) = r else { return Ok("null".encode_utf16().collect()) };
        if let ObjKind::Str(s) = &self.heap.get(o).kind {
            return Ok(s.units());
        }
        let class = self.heap.get(o).class;
        let sel = self.sel_to_string;
        let m = self.find_virtual(class, sel).ok_or_else(|| Flow::Error(VmError::Link("no toString".into())))?;
        match self.invoke_nested(t, m, &[Value::Ref(Some(o))])? {
            Some(Value::Ref(Some(s))) => Ok(self.jstr(Some(s))?.units()),
            _ => Ok("null".encode_utf16().collect()),
        }
    }

    /// Initialize a class from native code, running `<clinit>` to completion.
    pub(crate) fn init_class_nested(&mut self, t: &mut Thread, c: ClassId) -> JResult<()> {
        self.nest += 1;
        let r = self.init_class_nested_inner(t, c);
        self.nest -= 1;
        r
    }

    fn init_class_nested_inner(&mut self, t: &mut Thread, c: ClassId) -> JResult<()> {
        loop {
            let depth = t.frames.len();
            if self.ensure_init(t, c)? {
                return Ok(());
            }
            if t.frames.len() == depth {
                // Another thread is initializing it; we cannot wait inside a callback.
                return Ok(());
            }
            let mut budget = u64::MAX;
            match self.execute(t, depth, &mut budget)? {
                Exec::Done => {}
                Exec::Threw(ex) => return Err(Flow::Throw(ex)),
                Exec::Yield => return bad("class initializer yielded"),
            }
        }
    }

    /// Allocate a primitive byte[] holding `data`.
    pub(crate) fn new_byte_array(&mut self, data: &[u8]) -> JResult<ObjId> {
        let c = self.load_class("[B").map_err(Flow::Error)?;
        let v: Box<[i8]> = data.iter().map(|&b| b as i8).collect();
        Ok(self.heap.alloc(c, ObjKind::ArrB(v.into())))
    }

    /// `new <class>(args)` from native code.
    pub(crate) fn new_object(&mut self, t: &mut Thread, class: &str, desc: &str, args: &[Value]) -> JResult<ObjId> {
        let c = self.load_class(class).map_err(Flow::Error)?;
        self.init_class_nested(t, c)?;
        let o = self.alloc_instance(c);
        let sel = self.selector("<init>", desc);
        let idx = self
            .class(c)
            .find_method(sel)
            .ok_or_else(|| Flow::Error(VmError::Link(format!("{class}.<init>{desc} not found"))))?;
        let mut all = Vec::with_capacity(args.len() + 1);
        all.push(Value::Ref(Some(o)));
        all.extend_from_slice(args);
        self.invoke_nested(t, crate::class::MethodId { class: c, index: idx }, &all)?;
        Ok(o)
    }
}

/// Java's `Double.toString` formatting.
pub(crate) fn fmt_double(v: f64) -> String {
    fmt_fp(v, v.is_sign_negative(), format!("{v}"), format!("{v:e}"))
}

/// Java's `Float.toString` formatting.
pub(crate) fn fmt_float(v: f32) -> String {
    fmt_fp(v as f64, v.is_sign_negative(), format!("{v}"), format!("{v:e}"))
}

fn fmt_fp(v: f64, neg: bool, plain: String, sci: String) -> String {
    if v.is_nan() {
        return "NaN".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "Infinity".into() } else { "-Infinity".into() };
    }
    if v == 0.0 {
        return if neg { "-0.0".into() } else { "0.0".into() };
    }
    let a = v.abs();
    if (1e-3..1e7).contains(&a) {
        if plain.contains('.') { plain } else { plain + ".0" }
    } else {
        let (m, e) = sci.split_once('e').unwrap_or((&sci, "0"));
        let m = if m.contains('.') { m.to_string() } else { format!("{m}.0") };
        format!("{m}E{e}")
    }
}

/// Text of a primitive value, by descriptor char.
pub(crate) fn prim_to_string(v: Value, kind: u8) -> JResult<String> {
    Ok(match kind {
        b'I' => v.as_int()?.to_string(),
        b'J' => v.as_long()?.to_string(),
        b'C' => char::from_u32(v.as_int()? as u16 as u32).unwrap_or('\u{FFFD}').to_string(),
        b'Z' => (if v.as_int()? != 0 { "true" } else { "false" }).to_string(),
        b'F' => fmt_float(v.as_float()?),
        b'D' => fmt_double(v.as_double()?),
        _ => return bad("bad primitive kind"),
    })
}

/// UTF-16 of a primitive value (keeps chars outside the BMP-safe path exact).
pub(crate) fn prim_to_units(v: Value, kind: u8) -> JResult<Vec<u16>> {
    if kind == b'C' {
        return Ok(vec![v.as_int()? as u16]);
    }
    Ok(prim_to_string(v, kind)?.encode_utf16().collect())
}

#[cfg(test)]
mod tests {
    use crate::classfile::ClassFile;
    use crate::jar::{ClassSource, Jar};

    /// Every `native` method of rt.jar has an implementation and every implementation matches a
    /// declared native method (catches descriptor typos).
    #[test]
    fn rt_natives_match_declarations() {
        let rt = Jar::new(Box::new(crate::RT_JAR)).unwrap();
        let mut declared = Vec::new();
        for name in rt.names().filter(|n| n.ends_with(".class")) {
            let cf = ClassFile::parse(&rt.read(name).unwrap()).unwrap();
            for m in &cf.methods {
                if m.flags & 0x0100 != 0 {
                    declared.push(format!("{}.{}{}", cf.this_class, m.name, m.desc));
                    assert!(
                        super::lookup_override(&cf.this_class, &m.name, &m.desc).is_some(),
                        "no implementation for {}.{}{}",
                        cf.this_class,
                        m.name,
                        m.desc
                    );
                }
            }
        }
        for n in super::rt::NATIVES.iter().chain(super::midp::NATIVES.iter()).chain(super::media::NATIVES.iter()) {
            let key = format!("{}.{}{}", n.0, n.1, n.2);
            assert!(declared.contains(&key), "implementation without a native declaration: {key}");
        }
    }
}
