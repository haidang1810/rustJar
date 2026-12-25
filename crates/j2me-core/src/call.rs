//! Running the game's own code from outside, for bots: `call` a method, `spawn` it on a new
//! thread, `poke` a field.
//!
//! A method is named `Class.name(desc)` (`Service.openMenu(I)V`); the descriptor can be left out
//! when only one method of that class has the name. Arguments follow it, separated by spaces:
//! numbers, `true`/`false`, `null`, `"text"` (a new String) or `@path`, a value read the way `peek`
//! reads it. An instance method takes its object first, as `@path`.
//!
//! These run between time slices, on the VM's own OS thread, so they never race the game. `call`
//! runs the method to its end at once and answers with what it returned; a method that has to
//! wait (for a lock another thread holds, a sleep, the network) fails there, and `spawn`, which
//! runs it as a new Java thread the scheduler interleaves with the others, is the way to run it.

use crate::class::{ClassId, MethodId};
use crate::classfile::ACC_STATIC;
use crate::heap::ObjKind;
use crate::inspect::Step;
use crate::value::{Flow, Value};
use crate::Vm;

/// Split arguments on spaces, keeping `"quoted text"` (with `\"` and `\\`) together.
fn tokens(s: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut chars = s.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
            continue;
        }
        let mut tok = String::new();
        if c == '"' {
            tok.push(chars.next().unwrap());
            loop {
                match chars.next() {
                    None => return Err("missing closing \"".into()),
                    Some('\\') => match chars.next() {
                        Some('n') => tok.push('\n'),
                        Some(e) => tok.push(e),
                        None => return Err("\\ at the end".into()),
                    },
                    Some('"') => break,
                    Some(ch) => tok.push(ch),
                }
            }
            tok.push('"');
        } else {
            while let Some(&ch) = chars.peek() {
                if ch.is_whitespace() {
                    break;
                }
                tok.push(ch);
                chars.next();
            }
        }
        out.push(tok);
    }
    Ok(out)
}

/// Parameter types of a method descriptor, each as its own descriptor.
fn param_types(desc: &str) -> Result<Vec<&str>, String> {
    let inner = desc
        .strip_prefix('(')
        .and_then(|d| d.split_once(')'))
        .map(|(p, _)| p)
        .ok_or_else(|| format!("bad descriptor {desc:?}"))?;
    let mut out = Vec::new();
    let b = inner.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let start = i;
        while b[i] == b'[' {
            i += 1;
        }
        if b[i] == b'L' {
            i += inner[i..].find(';').ok_or("bad descriptor")?;
        }
        i += 1;
        out.push(&inner[start..i]);
    }
    Ok(out)
}

impl Vm {
    /// A value of type `desc` from one argument token.
    fn arg_value(&mut self, desc: &str, tok: &str) -> Result<Value, String> {
        let bad = || format!("{tok:?} is not a {desc}");
        if let Some(path) = tok.strip_prefix('@') {
            let v = self.path_value(path)?;
            let fits = match (desc, v) {
                ("J", Value::Long(_)) | ("F", Value::Float(_)) | ("D", Value::Double(_)) => true,
                ("Z" | "I" | "B" | "S" | "C", Value::Int(_)) => true,
                (d, Value::Ref(r)) if d.starts_with('L') || d.starts_with('[') => match r {
                    None => true,
                    // Only class types are checked; arrays and interfaces pass.
                    Some(o) => match d.strip_prefix('L').and_then(|d| d.strip_suffix(';')) {
                        Some(cname) => match self.class_by_name.get(cname) {
                            Some(&want) => self.is_assignable(self.heap.get(o).class, want),
                            None => true,
                        },
                        None => true,
                    },
                },
                _ => false,
            };
            if !fits {
                return Err(format!("@{path} = {} is not a {desc}", self.brief(v)));
            }
            return Ok(v);
        }
        Ok(match desc {
            "Z" => Value::Int(match tok {
                "true" | "1" => 1,
                "false" | "0" => 0,
                _ => return Err(bad()),
            }),
            "I" | "B" | "S" | "C" => {
                if let Some(c) = tok.strip_prefix('\'').and_then(|t| t.strip_suffix('\'')) {
                    Value::Int(c.chars().next().ok_or_else(bad)? as i32)
                } else {
                    Value::Int(tok.parse::<i64>().map_err(|_| bad())? as i32)
                }
            }
            "J" => Value::Long(tok.trim_end_matches(['L', 'l']).parse().map_err(|_| bad())?),
            "F" => Value::Float(tok.parse().map_err(|_| bad())?),
            "D" => Value::Double(tok.parse().map_err(|_| bad())?),
            _ => {
                if tok == "null" {
                    Value::Ref(None)
                } else if let Some(s) = tok.strip_prefix('"').and_then(|t| t.strip_suffix('"')) {
                    Value::Ref(Some(self.new_string(s)))
                } else {
                    return Err(bad());
                }
            }
        })
    }

    /// The method `Class.name[(desc)]` and its arguments as values, receiver first.
    fn call_setup(&mut self, spec: &str) -> Result<(MethodId, Vec<Value>), String> {
        let spec = spec.trim();
        let (target, args) = match spec.find(|c: char| c.is_whitespace()) {
            Some(i) => (&spec[..i], &spec[i..]),
            None => (spec, ""),
        };
        let (head, desc) = match target.find('(') {
            Some(i) => (&target[..i], Some(&target[i..])),
            None => (target, None),
        };
        let (cname, mname) = head.rsplit_once('.').ok_or("call CLASS.METHOD[(DESC)] [ARGS...]")?;
        let class = self.find_class_for_call(cname)?;
        let m = self.find_method_named(class, mname, desc)?;
        let method = self.method(m);
        let mdesc = method.desc.to_string();
        let is_static = method.flags & ACC_STATIC != 0;
        let toks = tokens(args)?;
        let params = param_types(&mdesc)?;
        let want = params.len() + usize::from(!is_static);
        if toks.len() != want {
            return Err(format!(
                "{cname}.{mname}{mdesc} takes {want} argument(s){}, got {}",
                if is_static { "" } else { " (the object first, as @path)" },
                toks.len()
            ));
        }
        let mut vals = Vec::with_capacity(want);
        let mut it = toks.iter();
        if !is_static {
            let own = format!("L{};", self.class(m.class).name);
            let recv = self.arg_value(&own, it.next().unwrap())?;
            if recv == Value::Ref(None) {
                return Err("the object is null".into());
            }
            vals.push(recv);
        }
        for (p, t) in params.iter().zip(it) {
            vals.push(self.arg_value(p, t)?);
        }
        Ok((m, vals))
    }

    fn find_class_for_call(&mut self, name: &str) -> Result<ClassId, String> {
        let n = name.replace('.', "/");
        match self.class_by_name.get(n.as_str()) {
            Some(c) => Ok(*c),
            None => self.load_class(&n).map_err(|e| format!("class {name}: {e:?}")),
        }
    }

    /// Method `name` of `class` or a superclass; with `desc` when given, otherwise the only one
    /// by that name.
    fn find_method_named(&self, class: ClassId, name: &str, desc: Option<&str>) -> Result<MethodId, String> {
        let mut cur = Some(class);
        while let Some(c) = cur {
            let cl = self.class(c);
            let found: Vec<u16> = (0..cl.methods.len() as u16)
                .filter(|&i| {
                    let m = &cl.methods[i as usize];
                    &*m.name == name && desc.is_none_or(|d| d == &*m.desc)
                })
                .collect();
            match found.as_slice() {
                [i] => return Ok(MethodId { class: c, index: *i }),
                [] => cur = cl.super_class,
                _ => {
                    let list: Vec<String> = found.iter().map(|&i| format!("{name}{}", cl.methods[i as usize].desc)).collect();
                    return Err(format!("several methods {name}, give the descriptor: {}", list.join(", ")));
                }
            }
        }
        Err(format!("no method {name}{} in {}", desc.unwrap_or(""), self.class(class).name.replace('/', ".")))
    }

    /// Run a method to its end now and show what it returned.
    pub fn call(&mut self, spec: &str) -> Result<String, String> {
        let (m, args) = self.call_setup(spec)?;
        let mut t = self.new_thread(None);
        self.nest += 1;
        let init = self.ensure_init(&mut t, m.class);
        self.nest -= 1;
        if !t.frames.is_empty() || init.is_err() {
            return Err("the class is not initialized yet; use spawn".into());
        }
        let r = self.invoke_nested(&mut t, m, &args);
        match r {
            Ok(Some(v)) => Ok(self.brief(v)),
            Ok(None) => Ok("done".into()),
            Err(Flow::Throw(ex)) => {
                let text = self.throwable_to_string(&mut t, ex);
                Err(format!("threw {text}"))
            }
            Err(Flow::Error(e)) => Err(format!("{e:?} (spawn runs methods that have to wait)")),
            Err(Flow::Yield) => Err("the method had to wait; use spawn".into()),
        }
    }

    /// Start a method on a new Java thread and return at once with the thread's id. An exception
    /// it does not catch shows on the console like any thread's.
    pub fn spawn(&mut self, spec: &str) -> Result<String, String> {
        let (m, args) = self.call_setup(spec)?;
        let mut t = self.new_thread(None);
        for a in &args {
            t.push(*a);
        }
        self.push_frame(&mut t, m).map_err(|_| "could not start the method".to_string())?;
        // The class initializer, if it has not run, goes on top and runs first.
        if self.ensure_init(&mut t, m.class).is_err() {
            return Err("the class failed to initialize".into());
        }
        let id = t.id;
        self.threads.push(t);
        Ok(format!("thread {id}"))
    }

    /// Set the field (or array element) at the end of `path` to the value `tok`.
    pub fn poke(&mut self, path: &str, tok: &str) -> Result<String, String> {
        let (class, steps) = self.split_path(path)?;
        let Some((last, before)) = steps.split_last() else {
            return Err("poke CLASS.FIELD[.FIELD|[i]]... VALUE".into());
        };
        // The object holding the last step, or None for a static field of `class`.
        let holder = if before.is_empty() {
            None
        } else {
            match self.path_values(class, before)?.into_iter().find_map(|(_, v)| match v {
                Value::Ref(Some(o)) => Some(o),
                _ => None,
            }) {
                Some(o) => Some(o),
                None => return Err("not an object before the last step".into()),
            }
        };
        match (*last, holder) {
            (Step::Field(name, desc), None) => {
                let mut cur = Some(class);
                while let Some(c) = cur {
                    let cl = self.class(c);
                    let f = cl.fields.iter().find(|f| f.flags & ACC_STATIC != 0 && &*f.name == name && desc.is_none_or(|d| d == &*f.desc));
                    if let Some(f) = f {
                        let (slot, fdesc) = (f.slot as usize, f.desc.to_string());
                        let v = self.arg_value(&fdesc, tok)?;
                        self.class_mut(c).statics[slot] = v;
                        return Ok(format!("{name}:{fdesc} = {}", self.brief(v)));
                    }
                    cur = cl.super_class;
                }
                Err(format!("no static field {name}"))
            }
            (Step::Field(name, desc), Some(o)) => {
                let mut cur = Some(self.heap.get(o).class);
                while let Some(c) = cur {
                    let cl = self.class(c);
                    let f = cl.fields.iter().find(|f| f.flags & ACC_STATIC == 0 && &*f.name == name && desc.is_none_or(|d| d == &*f.desc));
                    if let Some(f) = f {
                        let (slot, fdesc) = (f.slot as usize, f.desc.to_string());
                        let v = self.arg_value(&fdesc, tok)?;
                        self.set_field(o, slot, v);
                        return Ok(format!("{name}:{fdesc} = {}", self.brief(v)));
                    }
                    cur = cl.super_class;
                }
                Err(format!("no field {name} in {}", self.class_name_of(o)))
            }
            (Step::Index(i), Some(o)) => {
                let elem = match &self.heap.get(o).kind {
                    ObjKind::ArrI(_) => "I",
                    ObjKind::ArrJ(_) => "J",
                    ObjKind::ArrF(_) => "F",
                    ObjKind::ArrD(_) => "D",
                    ObjKind::ArrB(_) => "B",
                    ObjKind::ArrC(_) => "C",
                    ObjKind::ArrS(_) => "S",
                    ObjKind::ArrRef(_) => "Ljava/lang/Object;",
                    _ => return Err("not an array".into()),
                };
                let v = self.arg_value(elem, tok)?;
                let oob = || format!("index {i} out of bounds");
                match (&mut self.heap.get_mut(o).kind, v) {
                    (ObjKind::ArrI(a), Value::Int(x)) => *a.get_mut(i).ok_or_else(oob)? = x,
                    (ObjKind::ArrJ(a), Value::Long(x)) => *a.get_mut(i).ok_or_else(oob)? = x,
                    (ObjKind::ArrF(a), Value::Float(x)) => *a.get_mut(i).ok_or_else(oob)? = x,
                    (ObjKind::ArrD(a), Value::Double(x)) => *a.get_mut(i).ok_or_else(oob)? = x,
                    (ObjKind::ArrB(a), Value::Int(x)) => *a.get_mut(i).ok_or_else(oob)? = x as i8,
                    (ObjKind::ArrC(a), Value::Int(x)) => *a.get_mut(i).ok_or_else(oob)? = x as u16,
                    (ObjKind::ArrS(a), Value::Int(x)) => *a.get_mut(i).ok_or_else(oob)? = x as i16,
                    (ObjKind::ArrRef(a), Value::Ref(x)) => *a.get_mut(i).ok_or_else(oob)? = x,
                    _ => return Err("value does not fit the array".into()),
                }
                Ok(format!("[{i}] = {}", self.brief(v)))
            }
            (Step::Index(_), None) => Err("a class has no elements".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_tokens_and_params() {
        assert_eq!(tokens(r#"@A.b 5 "hi there" "q\"x""#).unwrap(), vec!["@A.b", "5", "\"hi there\"", "\"q\"x\""]);
        assert_eq!(param_types("(I[BLjava/lang/String;[[LFoo;J)V").unwrap(), vec!["I", "[B", "Ljava/lang/String;", "[[LFoo;", "J"]);
        assert!(param_types("()V").unwrap().is_empty());
    }
}
