//! Reading the game's variables from outside (the `peek` control command), for bots.
//!
//! A path names a static field and may go on through fields of the objects and elements of the
//! arrays it reaches: `pkg.Class.field.field[3].field`. Obfuscated games give several fields the
//! same name; `name:desc` (`count:I`) picks one, otherwise every match is shown at the end of the
//! path and the first object one is followed in the middle of it.
//!
//! Only classes the game has already loaded are looked at, and nothing runs: peeking never changes
//! the game.

use crate::class::ClassId;
use crate::classfile::ACC_STATIC;
use crate::heap::ObjKind;
use crate::value::{ObjId, Value};
use crate::Vm;

/// Elements of an array shown at most.
const MAX_ELEMS: usize = 64;

#[derive(Clone, Copy)]
pub(crate) enum Step<'a> {
    Field(&'a str, Option<&'a str>),
    Index(usize),
}

pub(crate) fn parse_steps(rest: &str) -> Result<Vec<Step<'_>>, String> {
    let mut steps = Vec::new();
    for part in rest.split('.').filter(|p| !p.is_empty()) {
        let (name, mut idx) = match part.find('[') {
            Some(i) => (&part[..i], &part[i..]),
            None => (part, ""),
        };
        if !name.is_empty() {
            let (n, d) = match name.split_once(':') {
                Some((n, d)) => (n, Some(d)),
                None => (name, None),
            };
            steps.push(Step::Field(n, d));
        }
        while let Some(r) = idx.strip_prefix('[') {
            let end = r.find(']').ok_or_else(|| format!("missing ] in {part:?}"))?;
            steps.push(Step::Index(r[..end].trim().parse().map_err(|_| format!("bad index in {part:?}"))?));
            idx = &r[end + 1..];
        }
        if !idx.is_empty() {
            return Err(format!("bad path part {part:?}"));
        }
    }
    Ok(steps)
}

impl Vm {
    /// The class loaded under `name` ("a.b.C" or "a/b/C").
    fn loaded_class(&self, name: &str) -> Option<ClassId> {
        self.class_by_name.get(name.replace('.', "/").as_str()).copied()
    }

    /// Names of the loaded classes of the game (not the built-in library), one per line.
    pub fn loaded_classes(&self, filter: &str) -> String {
        let f = filter.to_ascii_lowercase();
        let mut names: Vec<String> = self
            .classes
            .iter()
            .map(|c| c.name.replace('/', "."))
            .filter(|n| !n.starts_with('[') && !n.starts_with("java.") && !n.starts_with("javax.") && !n.starts_with("com.sun."))
            .filter(|n| n.to_ascii_lowercase().contains(&f))
            .collect();
        names.sort();
        names.join("\n")
    }

    /// Show the value at `path` (see the module documentation). A class alone lists its static
    /// fields; an object at the end of the path lists its fields.
    pub fn peek(&self, path: &str) -> Result<String, String> {
        let (class, steps) = self.split_path(path)?;
        if steps.is_empty() {
            return Ok(self.dump_statics(class));
        }
        let cands = self.path_values(class, &steps)?;
        let mut out = String::new();
        for (label, v) in &cands {
            out.push_str(&format!("{label} = {}\n", self.brief(*v)));
        }
        if let [(_, Value::Ref(Some(o)))] = cands.as_slice() {
            out.push_str(&self.dump_object(*o));
        }
        Ok(out.trim_end().to_string())
    }

    /// The value at `path`; the first match where a name has several.
    pub(crate) fn path_value(&self, path: &str) -> Result<Value, String> {
        let (class, steps) = self.split_path(path)?;
        if steps.is_empty() {
            return Err(format!("{path:?} is a class, not a value"));
        }
        Ok(self.path_values(class, &steps)?[0].1)
    }

    /// The loaded class a path starts with (its longest dotted prefix) and the steps after it.
    pub(crate) fn split_path<'a>(&self, path: &'a str) -> Result<(ClassId, Vec<Step<'a>>), String> {
        let path = path.trim();
        if path.is_empty() {
            return Err("empty path: CLASS[.FIELD[.FIELD|[i]]...]".into());
        }
        let head_end = path.find('[').unwrap_or(path.len());
        let mut i = head_end;
        loop {
            if let Some(c) = self.loaded_class(&path[..i]) {
                return Ok((c, parse_steps(&path[i..])?));
            }
            match path[..i].rfind('.') {
                Some(d) => i = d,
                None => return Err(format!("no loaded class at the start of {path:?}")),
            }
        }
    }

    /// The values `steps` reach from class `c`: (label, value), several when the last name matches
    /// several fields.
    pub(crate) fn path_values(&self, class: ClassId, steps: &[Step]) -> Result<Vec<(String, Value)>, String> {
        let Step::Field(name, desc) = steps[0] else {
            return Err("a class has no elements".into());
        };
        let cands = self.static_fields(class, name, desc);
        if cands.is_empty() {
            return Err(format!("no static field {name} in {}", self.class(class).name.replace('/', ".")));
        }
        self.walk(cands, &steps[1..])
    }

    /// Static fields `name` (of type `desc` if given) of `c` and its superclasses: (label, value).
    pub(crate) fn static_fields(&self, c: ClassId, name: &str, desc: Option<&str>) -> Vec<(String, Value)> {
        let mut out = Vec::new();
        let mut cur = Some(c);
        while let Some(x) = cur {
            let cl = self.class(x);
            for f in cl.fields.iter().filter(|f| f.flags & ACC_STATIC != 0 && &*f.name == name) {
                if desc.is_none_or(|d| d == &*f.desc) {
                    let v = cl.statics.get(f.slot as usize).copied().unwrap_or_default();
                    out.push((format!("{}:{}", f.name, f.desc), v));
                }
            }
            if !out.is_empty() {
                break;
            }
            cur = cl.super_class;
        }
        out
    }

    /// Instance fields `name` of object `o`: (label, value).
    pub(crate) fn object_fields(&self, o: ObjId, name: &str, desc: Option<&str>) -> Vec<(String, Value)> {
        let mut out = Vec::new();
        let mut cur = Some(self.heap.get(o).class);
        while let Some(x) = cur {
            let cl = self.class(x);
            for f in cl.fields.iter().filter(|f| f.flags & ACC_STATIC == 0 && &*f.name == name) {
                if desc.is_none_or(|d| d == &*f.desc) {
                    out.push((format!("{}:{}", f.name, f.desc), self.get_field(o, f.slot as usize)));
                }
            }
            cur = cl.super_class;
        }
        out
    }

    fn walk(&self, mut cands: Vec<(String, Value)>, steps: &[Step]) -> Result<Vec<(String, Value)>, String> {
        for (n, step) in steps.iter().enumerate() {
            // Follow the first candidate that is an object.
            let Some(o) = cands.iter().find_map(|(_, v)| match v {
                Value::Ref(Some(o)) => Some(*o),
                _ => None,
            }) else {
                let what = cands.first().map(|(l, v)| format!("{l} = {}", self.brief(*v))).unwrap_or_default();
                return Err(format!("not an object at step {}: {what}", n + 1));
            };
            cands = match *step {
                Step::Field(name, desc) => {
                    let c = self.object_fields(o, name, desc);
                    if c.is_empty() {
                        return Err(format!("no field {name} in {}", self.class_name_of(o)));
                    }
                    c
                }
                Step::Index(i) => vec![(format!("[{i}]"), self.element(o, i)?)],
            };
        }
        Ok(cands)
    }

    pub(crate) fn element(&self, o: ObjId, i: usize) -> Result<Value, String> {
        let oob = || format!("index {i} out of bounds");
        Ok(match &self.heap.get(o).kind {
            ObjKind::ArrI(a) => Value::Int(*a.get(i).ok_or_else(oob)?),
            ObjKind::ArrJ(a) => Value::Long(*a.get(i).ok_or_else(oob)?),
            ObjKind::ArrF(a) => Value::Float(*a.get(i).ok_or_else(oob)?),
            ObjKind::ArrD(a) => Value::Double(*a.get(i).ok_or_else(oob)?),
            ObjKind::ArrB(a) => Value::Int(*a.get(i).ok_or_else(oob)? as i32),
            ObjKind::ArrC(a) => Value::Int(*a.get(i).ok_or_else(oob)? as i32),
            ObjKind::ArrS(a) => Value::Int(*a.get(i).ok_or_else(oob)? as i32),
            ObjKind::ArrRef(a) => Value::Ref(*a.get(i).ok_or_else(oob)?),
            _ => return Err(format!("{} is not an array", self.class_name_of(o))),
        })
    }

    pub(crate) fn class_name_of(&self, o: ObjId) -> String {
        self.class(self.heap.get(o).class).name.replace('/', ".")
    }

    /// One-line description of a value: numbers, quoted strings, `Class#id`, `int[n]`.
    pub(crate) fn brief(&self, v: Value) -> String {
        match v {
            Value::Int(i) => i.to_string(),
            Value::Long(l) => l.to_string(),
            Value::Float(f) => f.to_string(),
            Value::Double(d) => d.to_string(),
            Value::Ref(None) => "null".into(),
            Value::Ref(Some(o)) => {
                let obj = self.heap.get(o);
                match &obj.kind {
                    ObjKind::Str(s) => quote(&s.to_string_lossy()),
                    ObjKind::StrBuf(b) => format!("StringBuffer {}", quote(&String::from_utf16_lossy(b))),
                    ObjKind::ClassObj(c) => format!("class {}", self.class(*c).name.replace('/', ".")),
                    ObjKind::Fields(_) => format!("{}#{}", self.class_name_of(o), o.raw()),
                    ObjKind::ArrI(a) => format!("int[{}] {}", a.len(), list(a.iter())),
                    ObjKind::ArrJ(a) => format!("long[{}] {}", a.len(), list(a.iter())),
                    ObjKind::ArrF(a) => format!("float[{}] {}", a.len(), list(a.iter())),
                    ObjKind::ArrD(a) => format!("double[{}] {}", a.len(), list(a.iter())),
                    ObjKind::ArrB(a) => format!("byte[{}] {}", a.len(), list(a.iter())),
                    ObjKind::ArrS(a) => format!("short[{}] {}", a.len(), list(a.iter())),
                    ObjKind::ArrC(a) => format!("char[{}] {}", a.len(), quote(&String::from_utf16_lossy(a))),
                    ObjKind::ArrRef(a) => {
                        let items: Vec<String> = a.iter().take(MAX_ELEMS).map(|r| self.brief_shallow(*r)).collect();
                        let more = if a.len() > MAX_ELEMS { ", …" } else { "" };
                        format!("{}[{}] [{}{more}]", self.class_name_of(o).trim_start_matches('['), a.len(), items.join(", "))
                    }
                }
            }
            Value::Top | Value::RetAddr(_) => "?".into(),
        }
    }

    /// Like `brief`, but arrays inside arrays only by size (keeps nested arrays short).
    fn brief_shallow(&self, r: Option<ObjId>) -> String {
        match r {
            Some(o) if !matches!(self.heap.get(o).kind, ObjKind::Str(_) | ObjKind::Fields(_) | ObjKind::ClassObj(_)) => {
                format!("{}#{}", self.class_name_of(o), o.raw())
            }
            _ => self.brief(Value::Ref(r)),
        }
    }

    fn dump_statics(&self, c: ClassId) -> String {
        let cl = self.class(c);
        let mut out = format!("class {}", cl.name.replace('/', "."));
        if let Some(s) = cl.super_class {
            out.push_str(&format!(" extends {}", self.class(s).name.replace('/', ".")));
        }
        out.push('\n');
        for f in cl.fields.iter().filter(|f| f.flags & ACC_STATIC != 0) {
            let v = cl.statics.get(f.slot as usize).copied().unwrap_or_default();
            out.push_str(&format!("  static {}:{} = {}\n", f.name, f.desc, self.brief(v)));
        }
        out.trim_end().to_string()
    }

    fn dump_object(&self, o: ObjId) -> String {
        let obj = self.heap.get(o);
        if !matches!(obj.kind, ObjKind::Fields(_)) {
            return String::new();
        }
        let mut out = String::new();
        let mut chain = Vec::new();
        let mut cur = Some(obj.class);
        while let Some(x) = cur {
            chain.push(x);
            cur = self.class(x).super_class;
        }
        for &x in chain.iter().rev() {
            let cl = self.class(x);
            for f in cl.fields.iter().filter(|f| f.flags & ACC_STATIC == 0) {
                let v = self.get_field(o, f.slot as usize);
                out.push_str(&format!("\n  {}:{} = {}", f.name, f.desc, self.brief(v)));
            }
        }
        out
    }
}

fn quote(s: &str) -> String {
    let mut out = String::from('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn list<T: std::fmt::Display>(it: impl ExactSizeIterator<Item = T>) -> String {
    let n = it.len();
    let items: Vec<String> = it.take(MAX_ELEMS).map(|x| x.to_string()).collect();
    format!("[{}{}]", items.join(", "), if n > MAX_ELEMS { ", …" } else { "" })
}
