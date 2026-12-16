//! Runtime classes: loading, linking (field layout, vtables) and symbolic resolution.

use std::rc::Rc;

use crate::jar::ClassSource;
use crate::classfile::{self, ClassFile, CodeAttr, Constant, ACC_ABSTRACT, ACC_INTERFACE, ACC_NATIVE, ACC_PRIVATE, ACC_STATIC};
use crate::decode::{self, Code};
use crate::natives::{self, NativeFn};
use crate::value::{ObjId, Value, VmError};
use crate::heap::FKind;
use crate::Vm;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ClassId(pub u32);

/// Packed to 6 bytes so that `Resolved` (and vtables) stay small.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(C, packed(2))]
pub struct MethodId {
    pub class: ClassId,
    pub index: u16,
}

pub type SelectorId = u32;

pub enum MethodBody {
    /// Not called yet: raw bytecode, decoded on the first call (most methods of a big game never run).
    Lazy(Box<CodeAttr>),
    Bytecode(Rc<Code>),
    Native(NativeFn),
    Abstract,
    /// Declared `native` in a class file but not provided by the emulator.
    Missing,
    /// Not decoded (never called, or dropped because it was not called for a while): read
    /// from the class file on the next call.
    Evicted,
}

pub struct Method {
    pub name: Box<str>,
    pub desc: Box<str>,
    pub selector: SelectorId,
    pub flags: u16,
    pub body: MethodBody,
    /// Argument count in values, including `this` for instance methods.
    pub n_args: u16,
    pub returns_value: bool,
}

pub struct Field {
    pub name: Box<str>,
    pub desc: Box<str>,
    pub flags: u16,
    /// Index into the instance slots or into the class's static values.
    pub slot: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InitState {
    NotInit,
    /// `<clinit>` is running on this thread id.
    InProgress(u32),
    Done,
    Failed,
}

/// What `new` allocates for instances of this class.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AllocKind {
    Fields,
    Str,
    StrBuf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArrayElem {
    /// Primitive descriptor char ('I', 'B', 'Z', ...)
    Prim(u8),
    Ref(ClassId),
}

/// Methods the interpreter runs inline (hot in string-heavy game code).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intrinsic {
    StrCharAt,
    StrLength,
}

/// Resolved constant pool entries, filled lazily.
#[derive(Clone, Copy, Debug)]
pub enum Resolved {
    None,
    Class(ClassId),
    StaticField { class: ClassId, slot: u16 },
    InstanceField { slot: u16, kind: FKind },
    /// invokestatic / invokespecial target
    Method(MethodId),
    /// invokevirtual of a private method: called without dispatch. Kept apart from `Method`
    /// because one Methodref constant can serve both invokespecial and invokevirtual.
    Direct(MethodId),
    /// invokevirtual: vtable index and argument count (with `this`)
    Virtual(u16, u16),
    /// invokevirtual/invokeinterface by selector lookup, argument count (with `this`)
    BySelector(SelectorId, u16),
    /// invokevirtual of a String method handled inline by the interpreter (no native call).
    Intrinsic(Intrinsic),
    String(ObjId),
}

pub struct Class {
    pub name: Box<str>,
    pub flags: u16,
    pub super_class: Option<ClassId>,
    pub interfaces: Vec<ClassId>,
    pub constants: Box<[Constant]>,
    /// Text of the Utf8 constants.
    pub strings: Box<str>,
    /// Resolution of the resolvable constants, by `classfile::ref_slot`.
    pub resolved: Box<[Resolved]>,
    pub methods: Vec<Method>,
    pub fields: Vec<Field>,
    /// Instance size in 32-bit words.
    pub n_instance_slots: u16,
    /// Type of each instance word (inherited prefix first).
    pub slot_kinds: Rc<[FKind]>,
    /// Instance words that hold references (for the GC).
    pub ref_slots: Box<[u16]>,
    /// For java.lang.ref.Reference and its subclasses: the `referent` word. It is left out of
    /// `ref_slots` and cleared by the GC when nothing else keeps the referent alive.
    pub weak_slot: Option<u16>,
    pub statics: Vec<Value>,
    pub vtable: Vec<MethodId>,
    pub vtable_map: crate::FxMap<SelectorId, u16>,
    pub init: InitState,
    pub alloc: AllocKind,
    pub array_elem: Option<ArrayElem>,
    pub class_obj: Option<ObjId>,
}

impl Class {
    pub fn is_interface(&self) -> bool {
        self.flags & ACC_INTERFACE != 0
    }
    pub fn find_method(&self, sel: SelectorId) -> Option<u16> {
        self.methods.iter().position(|m| m.selector == sel).map(|i| i as u16)
    }
    pub fn find_field(&self, name: &str, desc: &str) -> Option<&Field> {
        self.fields.iter().find(|f| &*f.name == name && &*f.desc == desc)
    }
    pub fn utf8(&self, i: u16) -> Result<&str, VmError> {
        match classfile::utf8_at(&self.constants, &self.strings, i) {
            Some(s) => Ok(s),
            None => Err(VmError::ClassFormat(format!("{}: constant {i} is not Utf8", self.name))),
        }
    }
    /// Resolution-table slot of constant `i`.
    #[inline]
    pub fn rslot(&self, i: u16) -> Option<usize> {
        self.constants.get(i as usize).and_then(classfile::ref_slot).map(|s| s as usize)
    }
    #[inline]
    pub fn resolved_at(&self, i: u16) -> Option<&Resolved> {
        self.rslot(i).and_then(|s| self.resolved.get(s))
    }
    /// Resolution entry of constant `i`. Callers resolved the constant first, which fails for a
    /// constant of a kind that cannot be resolved.
    pub fn resolved_mut(&mut self, i: u16) -> &mut Resolved {
        match self.rslot(i) {
            Some(s) => &mut self.resolved[s],
            None => panic!("{}: constant {i} is not resolvable", self.name),
        }
    }
    pub fn class_ref_name(&self, i: u16) -> Result<&str, VmError> {
        match self.constants.get(i as usize) {
            Some(Constant::Class { name, .. }) => self.utf8(*name),
            _ => Err(VmError::ClassFormat(format!("{}: constant {i} is not Class", self.name))),
        }
    }
    /// (class name, member name, descriptor) of a Field/Method/InterfaceMethod ref.
    pub fn member_ref(&self, i: u16) -> Result<(&str, &str, &str), VmError> {
        let (c, nat) = match self.constants.get(i as usize) {
            Some(Constant::FieldRef { class, nat, .. })
            | Some(Constant::MethodRef { class, nat, .. })
            | Some(Constant::InterfaceMethodRef { class, nat, .. }) => (*class, *nat),
            _ => return Err(VmError::ClassFormat(format!("{}: constant {i} is not a member ref", self.name))),
        };
        let (n, d) = match self.constants.get(nat as usize) {
            Some(Constant::NameAndType { name, desc }) => (*name, *desc),
            _ => return Err(VmError::ClassFormat(format!("{}: bad NameAndType", self.name))),
        };
        Ok((self.class_ref_name(c)?, self.utf8(n)?, self.utf8(d)?))
    }
}

/// Description used to build a class, from a class file or from a native table.
pub(crate) struct ClassDef {
    pub name: Box<str>,
    pub flags: u16,
    pub super_name: Option<Box<str>>,
    pub interfaces: Vec<Box<str>>,
    pub constants: Vec<Constant>,
    pub strings: Box<str>,
    pub ref_slots: u16,
    /// (name, descriptor, flags, ConstantValue index)
    #[allow(clippy::type_complexity)]
    pub fields: Vec<(Box<str>, Box<str>, u16, Option<u16>)>,
    pub methods: Vec<(Box<str>, Box<str>, u16, MethodBody)>,
    pub alloc: AllocKind,
}

impl ClassDef {
    fn from_classfile(cf: ClassFile) -> Result<ClassDef, VmError> {
        let name = cf.this_class.clone();
        let mut methods = Vec::with_capacity(cf.methods.len());
        for m in cf.methods {
            // Bytecode is not kept: it is read again from the class file on the first call (most
            // methods of a big game never run, and the raw code would just sit in memory).
            let body = if m.code.is_some() {
                MethodBody::Evicted
            } else if m.flags & ACC_NATIVE != 0 {
                natives::lookup_override(&name, &m.name, &m.desc).map(MethodBody::Native).unwrap_or(MethodBody::Missing)
            } else {
                MethodBody::Abstract
            };
            methods.push((m.name, m.desc, m.flags, body));
        }
        Ok(ClassDef {
            name,
            flags: cf.flags,
            super_name: cf.super_class,
            interfaces: cf.interfaces,
            constants: cf.constants,
            strings: cf.strings.into_boxed_str(),
            ref_slots: cf.ref_slots,
            fields: cf.fields.into_iter().map(|f| (f.name, f.desc, f.flags, f.const_value)).collect(),
            methods,
            alloc: AllocKind::Fields,
        })
    }
}

impl Vm {
    /// Rough breakdown of class metadata memory (for tuning; see `rustjar --analyze`).
    pub fn metadata_report(&self) -> String {
        let (mut insns, mut handlers, mut switch_entries, mut consts, mut utf8, mut resolved) = (0, 0, 0, 0, 0, 0);
        let (mut methods, mut vt, mut vmap, mut lazy_bytes, mut clinit_insns, mut evicted) = (0, 0, 0, 0, 0, 0);
        let mut biggest: Vec<(usize, String)> = Vec::new();
        let (mut kinds, mut used) = ([0usize; 5], 0);
        for c in &self.classes {
            consts += c.constants.len();
            resolved += c.resolved.len();
            for k in c.constants.iter() {
                let kind = match k {
                    Constant::Utf8 { .. } => 0,
                    Constant::NameAndType { .. } => 1,
                    Constant::Class { .. } | Constant::String { .. } => 2,
                    Constant::FieldRef { .. } | Constant::MethodRef { .. } | Constant::InterfaceMethodRef { .. } => 3,
                    _ => 4,
                };
                kinds[kind] += 1;
            }
            used += c.resolved.iter().filter(|r| !matches!(r, Resolved::None)).count();
            utf8 += c.strings.len();
            methods += c.methods.len();
            vt += c.vtable.len();
            vmap += c.vtable_map.len();
            for m in &c.methods {
                match &m.body {
                    MethodBody::Bytecode(code) => {
                        insns += code.insns.len();
                        if &*m.name == "<clinit>" {
                            clinit_insns += code.insns.len();
                        }
                        biggest.push((code.insns.len(), format!("{}.{}", c.name, m.name)));
                        handlers += code.handlers.len();
                        switch_entries += code.switches.iter().map(|s| s.entries()).sum::<usize>();
                    }
                    MethodBody::Lazy(attr) => lazy_bytes += attr.code.len(),
                    MethodBody::Evicted => evicted += 1,
                    _ => {}
                }
            }
        }
        format!(
            "classes={} methods={methods} undecoded={} KB insns={insns} ({} KB) handlers={handlers} switch_entries={switch_entries}              constants={consts} ({} KB as enum) utf8={} KB resolved={resolved} ({} KB) vtable={vt} vtable_map={vmap}              selectors={}",
            self.classes.len(),
            lazy_bytes / 1024,
            insns * std::mem::size_of::<decode::Insn>() / 1024,
            consts * std::mem::size_of::<Constant>() / 1024,
            utf8 / 1024,
            resolved * std::mem::size_of::<Resolved>() / 1024,
            self.selectors.len()
        ) + &{
            biggest.sort_by_key(|b| std::cmp::Reverse(b.0));
            let top: Vec<String> = biggest.iter().take(8).map(|(n, m)| format!("{m}={n}")).collect();
            format!(" kinds(utf8,nat,class/str,member,other)={kinds:?} resolved_used={used} clinit_insns={clinit_insns} evicted_methods={evicted} biggest: {}", top.join(" "))
        }
    }

    pub(crate) fn selector(&mut self, name: &str, desc: &str) -> SelectorId {
        let key = format!("{name}{desc}");
        if let Some(&s) = self.selectors.get(key.as_str()) {
            return s;
        }
        let s = self.selectors.len() as SelectorId;
        self.selectors.insert(key.into_boxed_str(), s);
        s
    }

    pub(crate) fn class(&self, c: ClassId) -> &Class {
        &self.classes[c.0 as usize]
    }

    pub(crate) fn class_mut(&mut self, c: ClassId) -> &mut Class {
        &mut self.classes[c.0 as usize]
    }

    pub(crate) fn method(&self, m: MethodId) -> &Method {
        &self.classes[m.class.0 as usize].methods[m.index as usize]
    }

    /// The class file of `name`. Platform classes come from the built-in library; a game jar may
    /// not replace them.
    pub(crate) fn class_bytes(&self, name: &str) -> Option<Vec<u8>> {
        let path = format!("{name}.class");
        if name.starts_with("java/") {
            self.rt.read(&path)
        } else if name.starts_with("javax/") {
            self.rt.read(&path).or_else(|| self.source.read(&path))
        } else {
            self.source.read(&path)
        }
    }

    /// Drop the decoded code of methods not called for `idle_secs` (virtual time) and not on any
    /// thread's stack. Big games run much of their code only once (loading, login, menus).
    pub(crate) fn evict_cold_code(&mut self, idle_secs: u32) {
        let now = self.code_clock;
        for c in self.classes.iter_mut() {
            for m in c.methods.iter_mut() {
                if let MethodBody::Bytecode(code) = &m.body {
                    // A frame running the method holds another reference.
                    if Rc::strong_count(code) == 1 && now.saturating_sub(code.last_used.get()) >= idle_secs {
                        m.body = MethodBody::Evicted;
                    }
                }
            }
        }
    }

    /// Find a loaded class or load it (class file from the jar, native table, or array class).
    pub(crate) fn load_class(&mut self, name: &str) -> Result<ClassId, VmError> {
        if let Some(&c) = self.class_by_name.get(name) {
            return Ok(c);
        }
        if name.starts_with('[') {
            return self.load_array_class(name);
        }
        if !self.loading.insert(name.into()) {
            return Err(VmError::Link(format!("circular class hierarchy at {name}")));
        }
        let result = self.load_class_inner(name);
        self.loading.remove(name);
        result
    }

    fn load_class_inner(&mut self, name: &str) -> Result<ClassId, VmError> {
        let def = if let Some(def) = natives::native_class(name) {
            def
        } else {
            let bytes = self.class_bytes(name).ok_or_else(|| VmError::ClassNotFound(name.replace('/', ".")))?;
            let cf = ClassFile::parse(&bytes)?;
            if &*cf.this_class != name {
                return Err(VmError::ClassNotFound(format!("{name} (file declares {})", cf.this_class)));
            }
            ClassDef::from_classfile(cf)?
        };
        self.define_class(def)
    }

    pub(crate) fn define_class(&mut self, def: ClassDef) -> Result<ClassId, VmError> {
        let super_class = match &def.super_name {
            Some(s) => Some(self.load_class(s)?),
            None => None,
        };
        let mut interfaces = Vec::with_capacity(def.interfaces.len());
        for i in &def.interfaces {
            interfaces.push(self.load_class(i)?);
        }

        let id = ClassId(self.classes.len() as u32);

        // Fields: instance slots continue after the superclass's.
        let (mut n_slots, mut template, mut alloc) = match super_class {
            Some(s) => {
                let sc = self.class(s);
                (sc.n_instance_slots, sc.slot_kinds.to_vec(), sc.alloc)
            }
            None => (0, Vec::new(), AllocKind::Fields),
        };
        if def.alloc != AllocKind::Fields {
            alloc = def.alloc;
        }
        let mut weak_slot = super_class.and_then(|s| self.class(s).weak_slot);
        let mut fields = Vec::with_capacity(def.fields.len());
        let mut statics = Vec::new();
        let mut const_inits = Vec::new();
        for (name, desc, flags, cv) in def.fields {
            let slot;
            if flags & ACC_STATIC != 0 {
                slot = statics.len() as u16;
                statics.push(Value::default_for(&desc));
                if let Some(cv) = cv {
                    const_inits.push((slot, cv));
                }
            } else {
                slot = n_slots;
                let k = FKind::of_desc(&desc);
                n_slots += k.words() as u16;
                template.push(k);
                if k.words() == 2 {
                    template.push(FKind::Hi);
                }
            }
            if flags & ACC_STATIC == 0 && &*def.name == "java/lang/ref/Reference" && &*name == "referent" {
                weak_slot = Some(slot);
            }
            fields.push(Field { name, desc, flags, slot });
        }

        // Methods.
        let mut methods = Vec::with_capacity(def.methods.len());
        for (name, desc, flags, body) in def.methods {
            let md = classfile::parse_method_desc(&desc)?;
            let n_args = md.params.len() as u16 + if flags & ACC_STATIC != 0 { 0 } else { 1 };
            let selector = self.selector(&name, &desc);
            methods.push(Method { name, desc, selector, flags, body, n_args, returns_value: md.ret != b'V' });
        }

        // Vtable: copy the parent's, then override or append.
        let (mut vtable, mut vtable_map) = match super_class {
            Some(s) => (self.class(s).vtable.clone(), self.class(s).vtable_map.clone()),
            None => (Vec::new(), crate::FxMap::default()),
        };
        for (i, m) in methods.iter().enumerate() {
            if m.flags & (ACC_STATIC | ACC_PRIVATE) != 0 || m.name.starts_with('<') {
                continue;
            }
            let mid = MethodId { class: id, index: i as u16 };
            match vtable_map.get(&m.selector) {
                Some(&slot) => vtable[slot as usize] = mid,
                None => {
                    vtable_map.insert(m.selector, vtable.len() as u16);
                    vtable.push(mid);
                }
            }
        }

        let constants: Box<[Constant]> = def.constants.into();
        let resolved = vec![Resolved::None; def.ref_slots as usize].into_boxed_slice();
        let mut class = Class {
            name: def.name.clone(),
            flags: def.flags,
            super_class,
            interfaces,
            constants,
            strings: def.strings,
            resolved,
            methods,
            fields,
            n_instance_slots: n_slots,
            ref_slots: template
                .iter()
                .enumerate()
                .filter(|&(i, k)| *k == FKind::Ref && weak_slot != Some(i as u16))
                .map(|(i, _)| i as u16)
                .collect(),
            weak_slot,
            slot_kinds: template.into(),
            statics,
            vtable,
            vtable_map,
            init: InitState::NotInit,
            alloc,
            array_elem: None,
            class_obj: None,
        };
        // ConstantValue attributes for static fields (strings are interned lazily at init).
        for (slot, cv) in const_inits {
            let v = match class.constants.get(cv as usize) {
                Some(Constant::Integer(i)) => Value::Int(*i),
                Some(Constant::Float(f)) => Value::Float(*f),
                Some(Constant::Long(_)) => Value::Long(classfile::wide_at(&class.constants, cv).unwrap_or(0) as i64),
                Some(Constant::Double(_)) => Value::Double(f64::from_bits(classfile::wide_at(&class.constants, cv).unwrap_or(0))),
                Some(Constant::String { .. }) => {
                    self.pending_string_consts.push((id, slot, cv));
                    continue;
                }
                _ => continue,
            };
            class.statics[slot as usize] = v;
        }
        self.classes.push(class);
        self.class_by_name.insert(def.name, id);
        Ok(id)
    }

    fn load_array_class(&mut self, name: &str) -> Result<ClassId, VmError> {
        let elem_desc = &name[1..];
        let elem = match elem_desc.as_bytes().first() {
            Some(b'L') => {
                let inner = elem_desc
                    .strip_prefix('L')
                    .and_then(|s| s.strip_suffix(';'))
                    .ok_or_else(|| VmError::ClassFormat(format!("bad array class {name}")))?;
                ArrayElem::Ref(self.load_class(inner)?)
            }
            Some(b'[') => ArrayElem::Ref(self.load_class(elem_desc)?),
            Some(&c) if b"ZBCSIJFD".contains(&c) && elem_desc.len() == 1 => ArrayElem::Prim(c),
            _ => return Err(VmError::ClassFormat(format!("bad array class {name}"))),
        };
        let object = self.load_class("java/lang/Object")?;
        let oc = self.class(object);
        let class = Class {
            name: name.into(),
            flags: classfile::ACC_PUBLIC | classfile::ACC_FINAL | ACC_ABSTRACT,
            super_class: Some(object),
            interfaces: Vec::new(),
            constants: Box::new([]),
            strings: "".into(),
            resolved: Box::new([]),
            methods: Vec::new(),
            fields: Vec::new(),
            n_instance_slots: 0,
            slot_kinds: Rc::from(Vec::new()),
            ref_slots: Box::new([]),
            weak_slot: None,
            statics: Vec::new(),
            vtable: oc.vtable.clone(),
            vtable_map: oc.vtable_map.clone(),
            init: InitState::Done,
            alloc: AllocKind::Fields,
            array_elem: Some(elem),
            class_obj: None,
        };
        let id = ClassId(self.classes.len() as u32);
        self.classes.push(class);
        self.class_by_name.insert(name.into(), id);
        Ok(id)
    }

    /// Array class whose elements are instances of `elem`.
    pub(crate) fn array_class_of(&mut self, elem: ClassId) -> Result<ClassId, VmError> {
        let en = self.class(elem).name.clone();
        let name = if en.starts_with('[') { format!("[{en}") } else { format!("[L{en};") };
        self.load_class(&name)
    }

    /// Is an instance of `sub` assignable to `sup`?
    pub(crate) fn is_assignable(&self, sub: ClassId, sup: ClassId) -> bool {
        if sub == sup {
            return true;
        }
        let sc = self.class(sub);
        let tc = self.class(sup);
        if let Some(se) = sc.array_elem {
            return match tc.array_elem {
                None => &*tc.name == "java/lang/Object",
                Some(te) => match (se, te) {
                    (ArrayElem::Prim(a), ArrayElem::Prim(b)) => a == b,
                    (ArrayElem::Ref(a), ArrayElem::Ref(b)) => self.is_assignable(a, b),
                    _ => false,
                },
            };
        }
        if tc.is_interface() {
            return self.implements(sub, sup);
        }
        let mut c = sc.super_class;
        while let Some(x) = c {
            if x == sup {
                return true;
            }
            c = self.class(x).super_class;
        }
        false
    }

    fn implements(&self, c: ClassId, iface: ClassId) -> bool {
        let mut cur = Some(c);
        while let Some(x) = cur {
            let cl = self.class(x);
            for &i in &cl.interfaces {
                if i == iface || self.implements(i, iface) {
                    return true;
                }
            }
            cur = cl.super_class;
        }
        false
    }

    /// Find a method by selector in `c`, its superclasses, then its interfaces.
    pub(crate) fn find_method_in_hierarchy(&self, c: ClassId, sel: SelectorId) -> Option<MethodId> {
        let mut cur = Some(c);
        while let Some(x) = cur {
            if let Some(i) = self.class(x).find_method(sel) {
                return Some(MethodId { class: x, index: i });
            }
            cur = self.class(x).super_class;
        }
        let mut cur = Some(c);
        while let Some(x) = cur {
            for &i in &self.class(x).interfaces {
                if let Some(m) = self.find_method_in_hierarchy(i, sel) {
                    return Some(m);
                }
            }
            cur = self.class(x).super_class;
        }
        None
    }

    /// Virtual dispatch by selector on the runtime class.
    pub(crate) fn find_virtual(&self, c: ClassId, sel: SelectorId) -> Option<MethodId> {
        let cl = self.class(c);
        cl.vtable_map.get(&sel).map(|&i| cl.vtable[i as usize])
    }

    // ---- constant pool resolution ----

    pub(crate) fn resolve_class(&mut self, ctx: ClassId, idx: u16) -> Result<ClassId, VmError> {
        if let Some(Resolved::Class(c)) = self.class(ctx).resolved_at(idx) {
            return Ok(*c);
        }
        let name = self.class(ctx).class_ref_name(idx)?.to_owned();
        let c = self.load_class(&name)?;
        *self.class_mut(ctx).resolved_mut(idx) = Resolved::Class(c);
        Ok(c)
    }

    /// Returns (declaring class, static slot) for a static field.
    pub(crate) fn resolve_static_field(&mut self, ctx: ClassId, idx: u16) -> Result<(ClassId, u16), VmError> {
        if let Some(Resolved::StaticField { class, slot }) = self.class(ctx).resolved_at(idx) {
            return Ok((*class, *slot));
        }
        let (cn, name, desc) = self.class(ctx).member_ref(idx)?;
        let (cn, name, desc) = (cn.to_owned(), name.to_owned(), desc.to_owned());
        let c = self.load_class(&cn)?;
        let (class, slot) = self
            .find_field(c, &name, &desc, true)
            .ok_or_else(|| VmError::Link(format!("no static field {cn}.{name} {desc}")))?;
        *self.class_mut(ctx).resolved_mut(idx) = Resolved::StaticField { class, slot };
        Ok((class, slot))
    }

    /// Word index and type of an instance field.
    #[inline]
    pub(crate) fn resolve_instance_field(&mut self, ctx: ClassId, idx: u16) -> Result<(usize, FKind), VmError> {
        if let Some(Resolved::InstanceField { slot, kind }) = self.class(ctx).resolved_at(idx) {
            return Ok((*slot as usize, *kind));
        }
        self.resolve_instance_field_slow(ctx, idx)
    }

    #[cold]
    fn resolve_instance_field_slow(&mut self, ctx: ClassId, idx: u16) -> Result<(usize, FKind), VmError> {
        let (cn, name, desc) = self.class(ctx).member_ref(idx)?;
        let (cn, name, desc) = (cn.to_owned(), name.to_owned(), desc.to_owned());
        let c = self.load_class(&cn)?;
        let (_, slot) = self
            .find_field(c, &name, &desc, false)
            .ok_or_else(|| VmError::Link(format!("no field {cn}.{name} {desc}")))?;
        let kind = FKind::of_desc(&desc);
        *self.class_mut(ctx).resolved_mut(idx) = Resolved::InstanceField { slot, kind };
        Ok((slot as usize, kind))
    }

    /// Instance field word `slot` of `o`, typed by its class (natives and debugging tools).
    pub(crate) fn get_field(&self, o: ObjId, slot: usize) -> Value {
        let obj = self.heap.get(o);
        let k = self.class(obj.class).slot_kinds.get(slot).copied().unwrap_or(FKind::Int);
        match &obj.kind {
            crate::heap::ObjKind::Fields(f) => crate::heap::read_field(f, slot, k).unwrap_or(Value::Int(0)),
            _ => Value::Int(0),
        }
    }

    /// Store into instance field word `slot` of `o` (ignored if `o` has no such field).
    pub(crate) fn set_field(&mut self, o: ObjId, slot: usize, v: Value) {
        if let crate::heap::ObjKind::Fields(f) = &mut self.heap.get_mut(o).kind {
            crate::heap::write_field(f, slot, v);
        }
    }

    /// Slot of the instance field `name` declared by `c` or a superclass (natives use this to reach
    /// fields of library classes written in Java).
    pub(crate) fn instance_field_slot(&self, c: ClassId, name: &str) -> Option<usize> {
        let mut cur = Some(c);
        while let Some(x) = cur {
            let cl = self.class(x);
            if let Some(f) = cl.fields.iter().find(|f| &*f.name == name && f.flags & ACC_STATIC == 0) {
                return Some(f.slot as usize);
            }
            cur = cl.super_class;
        }
        None
    }

    fn find_field(&self, c: ClassId, name: &str, desc: &str, is_static: bool) -> Option<(ClassId, u16)> {
        let mut cur = Some(c);
        while let Some(x) = cur {
            let cl = self.class(x);
            if let Some(f) = cl.find_field(name, desc) {
                if (f.flags & ACC_STATIC != 0) == is_static {
                    return Some((x, f.slot));
                }
            }
            if is_static {
                for &i in &cl.interfaces {
                    if let Some(r) = self.find_field(i, name, desc, true) {
                        return Some(r);
                    }
                }
            }
            cur = cl.super_class;
        }
        None
    }

    /// Resolve a method ref for invokestatic / invokespecial.
    pub(crate) fn resolve_method(&mut self, ctx: ClassId, idx: u16) -> Result<MethodId, VmError> {
        if let Some(Resolved::Method(m)) = self.class(ctx).resolved_at(idx) {
            return Ok(*m);
        }
        let (cn, name, desc) = self.class(ctx).member_ref(idx)?;
        let (cn, name, desc) = (cn.to_owned(), name.to_owned(), desc.to_owned());
        let c = self.load_class(&cn)?;
        let sel = self.selector(&name, &desc);
        let m = self
            .find_method_in_hierarchy(c, sel)
            .ok_or_else(|| VmError::Link(format!("no method {}.{name}{desc}", cn.replace('/', "."))))?;
        // Do not replace a virtual resolution of the same constant (see Resolved::Direct).
        let slot = self.class_mut(ctx).resolved_mut(idx);
        if matches!(slot, Resolved::None) {
            *slot = Resolved::Method(m);
        }
        Ok(m)
    }

    /// Resolve a method ref for invokevirtual / invokeinterface.
    pub(crate) fn resolve_virtual(&mut self, ctx: ClassId, idx: u16) -> Result<Resolved, VmError> {
        match self.class(ctx).resolved_at(idx) {
            Some(r @ Resolved::Virtual(..))
            | Some(r @ Resolved::BySelector(..))
            | Some(r @ Resolved::Direct(_))
            | Some(r @ Resolved::Intrinsic(_)) => {
                return Ok(*r)
            }
            _ => {}
        }
        let (cn, name, desc) = self.class(ctx).member_ref(idx)?;
        let (cn, name, desc) = (cn.to_owned(), name.to_owned(), desc.to_owned());
        let c = self.load_class(&cn)?;
        let sel = self.selector(&name, &desc);
        let n_args = classfile::parse_method_desc(&desc)?.params.len() as u16 + 1;
        let cl = self.class(c);
        let r = if &*cl.name == "java/lang/String" && name == "charAt" && desc == "(I)C" {
            Resolved::Intrinsic(Intrinsic::StrCharAt)
        } else if &*cl.name == "java/lang/String" && name == "length" && desc == "()I" {
            Resolved::Intrinsic(Intrinsic::StrLength)
        } else if cl.is_interface() {
            Resolved::BySelector(sel, n_args)
        } else if let Some(&i) = cl.vtable_map.get(&sel) {
            Resolved::Virtual(i, n_args)
        } else {
            // Private/final methods are not in the vtable; abstract classes may
            // call interface methods they do not declare.
            match self.find_method_in_hierarchy(c, sel) {
                Some(m) if self.method(m).flags & ACC_PRIVATE != 0 => Resolved::Direct(m),
                Some(_) => Resolved::BySelector(sel, n_args),
                None => {
                    return Err(VmError::Link(format!("no method {}.{name}{desc}", cn.replace('/', "."))));
                }
            }
        };
        let slot = self.class_mut(ctx).resolved_mut(idx);
        if matches!(slot, Resolved::None) {
            *slot = r;
        }
        Ok(r)
    }
}

#[cfg(test)]
mod size_tests {
    #[test]
    fn small_tables() {
        assert_eq!(std::mem::size_of::<super::Resolved>(), 8);
        assert_eq!(std::mem::size_of::<super::MethodId>(), 6);
    }
}
