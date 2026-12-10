//! Static compatibility check of a jar: parse + decode every class and list the platform APIs
//! (classes and members outside the jar) the game uses, marking which ones are built in.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write;

use crate::classfile::{ClassFile, Constant};
use crate::jar::ClassSource;

#[derive(Default)]
pub struct Report {
    pub classes: usize,
    pub methods: usize,
    pub bytecode_bytes: usize,
    pub errors: Vec<String>,
    /// External class -> members ("name desc") used through it.
    pub external: BTreeMap<String, BTreeSet<String>>,
    /// `native` methods declared by game classes.
    pub game_natives: Vec<String>,
}

impl Report {
    /// (supported, missing) counts over external members.
    pub fn coverage(&self) -> (usize, usize) {
        let b = Builtins::new();
        let mut ok = 0;
        let mut miss = 0;
        for (c, members) in &self.external {
            for m in members {
                if b.has(c, m) {
                    ok += 1
                } else {
                    miss += 1
                }
            }
        }
        (ok, miss)
    }

    pub fn to_text(&self, only_missing: bool) -> String {
        let b = Builtins::new();
        let mut s = String::new();
        let (ok, miss) = self.coverage();
        let _ = writeln!(
            s,
            "classes={} methods={} bytecode={}B decode_errors={} external_classes={} members: built-in={} missing={}",
            self.classes,
            self.methods,
            self.bytecode_bytes,
            self.errors.len(),
            self.external.len(),
            ok,
            miss
        );
        for e in &self.errors {
            let _ = writeln!(s, "ERROR {e}");
        }
        for n in &self.game_natives {
            let _ = writeln!(s, "NATIVE {n}");
        }
        for (c, members) in &self.external {
            let class_known = b.class(c).is_some();
            let lines: Vec<String> = members
                .iter()
                .filter_map(|m| {
                    let have = b.has(c, m);
                    (!only_missing || !have).then(|| format!("  {} {m}", if have { "ok  " } else { "MISS" }))
                })
                .collect();
            if lines.is_empty() && class_known {
                continue;
            }
            let _ = writeln!(s, "{c}{}", if class_known { "" } else { "   [class missing]" });
            for l in lines {
                let _ = writeln!(s, "{l}");
            }
        }
        s
    }
}

/// The built-in library: classes implemented in Rust plus those in the embedded rt.jar.
struct Builtins {
    rt: HashMap<String, ClassFile>,
}

/// Members of a built-in class: (methods, fields, super, interfaces), each member as "name desc".
type Shape = (Vec<String>, Vec<String>, Option<String>, Vec<String>);

impl Builtins {
    fn new() -> Builtins {
        let mut rt = HashMap::new();
        if let Ok(jar) = crate::jar::Jar::new(Box::new(crate::RT_JAR)) {
            let names: Vec<String> = jar.names().filter(|n| n.ends_with(".class")).map(String::from).collect();
            for n in names {
                if let Some(cf) = jar.read(&n).and_then(|b| ClassFile::parse(&b).ok()) {
                    rt.insert(cf.this_class.to_string(), cf);
                }
            }
        }
        Builtins { rt }
    }

    fn class(&self, name: &str) -> Option<Shape> {
        if let Some(def) = crate::natives::native_class(name) {
            return Some((
                def.methods.iter().map(|(n, d, _, _)| format!("{n} {d}")).collect(),
                def.fields.iter().map(|(n, d, _, _)| format!("{n} {d}")).collect(),
                def.super_name.map(|s| s.to_string()),
                def.interfaces.iter().map(|i| i.to_string()).collect(),
            ));
        }
        let cf = self.rt.get(name)?;
        Some((
            cf.methods.iter().map(|m| format!("{} {}", m.name, m.desc)).collect(),
            cf.fields.iter().map(|f| format!("{} {}", f.name, f.desc)).collect(),
            cf.super_class.as_ref().map(|s| s.to_string()),
            cf.interfaces.iter().map(|i| i.to_string()).collect(),
        ))
    }

    /// Is `member` ("name desc") available on built-in class `class` or its supertypes?
    fn has(&self, class: &str, member: &str) -> bool {
        let mut cur = Some(class.to_string());
        let mut guard = 0;
        while let Some(c) = cur {
            guard += 1;
            if guard > 32 {
                break;
            }
            if c.starts_with('[') {
                if member.starts_with("clone ") {
                    return true;
                }
                cur = Some("java/lang/Object".into());
                continue;
            }
            let Some((methods, fields, sup, ifaces)) = self.class(&c) else { return false };
            if methods.iter().chain(fields.iter()).any(|m| m == member) {
                return true;
            }
            if ifaces.iter().any(|i| self.has(i, member)) {
                return true;
            }
            cur = sup;
        }
        false
    }
}

pub fn analyze(source: &dyn ClassSource, class_files: &[String]) -> Report {
    let mut r = Report::default();
    let mut parsed: HashMap<String, ClassFile> = HashMap::new();
    for path in class_files {
        let Some(bytes) = source.read(path) else {
            r.errors.push(format!("{path}: unreadable"));
            continue;
        };
        match ClassFile::parse(&bytes) {
            Ok(cf) => {
                parsed.insert(cf.this_class.to_string(), cf);
            }
            Err(e) => r.errors.push(format!("{path}: {e}")),
        }
    }
    r.classes = parsed.len();

    // Find which class actually declares a member, walking game classes; external owners are returned.
    let owner = |start: &str, name: &str, desc: &str, is_method: bool| -> Option<String> {
        let mut cur = start.to_string();
        for _ in 0..64 {
            let Some(cf) = parsed.get(&cur) else { return Some(cur) };
            let found = if is_method {
                cf.methods.iter().any(|m| &*m.name == name && &*m.desc == desc)
            } else {
                cf.fields.iter().any(|f| &*f.name == name && &*f.desc == desc)
            };
            if found {
                return None;
            }
            cur = cf.super_class.as_ref()?.to_string();
        }
        None
    };

    for (name, cf) in &parsed {
        for m in &cf.methods {
            r.methods += 1;
            if m.flags & crate::classfile::ACC_NATIVE != 0 {
                r.game_natives.push(format!("{name}.{}{}", m.name, m.desc));
            }
            if let Some(code) = &m.code {
                r.bytecode_bytes += code.code.len();
                if let Err(e) = crate::decode::decode(code) {
                    r.errors.push(format!("{name}.{}{}: {e}", m.name, m.desc));
                }
            }
        }
        // External references.
        let utf8 = |i: u16| crate::classfile::utf8_at(&cf.constants, &cf.strings, i).unwrap_or("").to_string();
        let class_name = |i: u16| match cf.constants.get(i as usize) {
            Some(Constant::Class { name, .. }) => utf8(*name),
            _ => String::new(),
        };
        for c in &cf.constants {
            match c {
                Constant::Class { name, .. } => {
                    let mut cn = utf8(*name);
                    // Strip array dimensions to the element class.
                    if cn.starts_with('[') {
                        let t = cn.trim_start_matches('[');
                        if let Some(inner) = t.strip_prefix('L').and_then(|t| t.strip_suffix(';')) {
                            cn = inner.to_string();
                        } else {
                            continue;
                        }
                    }
                    if !parsed.contains_key(&cn) {
                        r.external.entry(cn).or_default();
                    }
                }
                Constant::FieldRef { class, nat, .. }
                | Constant::MethodRef { class, nat, .. }
                | Constant::InterfaceMethodRef { class, nat, .. } => {
                    let is_method = !matches!(c, Constant::FieldRef { .. });
                    let cn = class_name(*class);
                    let (mn, md) = match cf.constants.get(*nat as usize) {
                        Some(Constant::NameAndType { name, desc }) => (utf8(*name), utf8(*desc)),
                        _ => continue,
                    };
                    let target = if cn.starts_with('[') { Some(cn.clone()) } else { owner(&cn, &mn, &md, is_method) };
                    if let Some(t) = target {
                        r.external.entry(t).or_default().insert(format!("{mn} {md}"));
                    }
                }
                _ => {}
            }
        }
    }
    r.errors.sort();
    r.game_natives.sort();
    r
}

/// Classes in `class_files` that extend `javax.microedition.midlet.MIDlet` directly, as dotted
/// names (for jars without a manifest).
pub fn find_midlets(source: &dyn ClassSource, class_files: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for n in class_files {
        let Some(cf) = source.read(n).and_then(|b| ClassFile::parse(&b).ok()) else { continue };
        if cf.super_class.as_deref() == Some("javax/microedition/midlet/MIDlet") && cf.flags & 0x0400 == 0 {
            out.push(cf.this_class.replace('/', "."));
        }
    }
    out
}
