//! The interpreter: frames on a shared per-thread value stack, executing pre-decoded instructions.

use std::cell::Cell;
use std::rc::Rc;

use crate::class::{ArrayElem, ClassId, InitState, MethodBody, MethodId, Resolved};
use crate::classfile::{Constant, ACC_ABSTRACT, ACC_INTERFACE, ACC_STATIC, ACC_SYNCHRONIZED};
use crate::decode::{ArrTy, Code, Cond, Conv, FOp, IOp, Insn, Switch};
use crate::thin::Thin;
use crate::heap::{JStr, ObjKind};
use crate::sched::TState;
use crate::value::{bad, Flow, JResult, ObjId, Ref, Value, VmError};
use crate::Vm;

pub(crate) struct Frame {
    pub method: MethodId,
    pub code: Rc<Code>,
    pub pc: u32,
    /// Start of local variables in `Thread::values`.
    pub base: u32,
    /// Start of the operand stack (= base + max_locals).
    pub sp_base: u32,
    pub is_clinit: bool,
    /// Monitor held because the method is `synchronized`; released on return or unwind.
    pub sync: Option<ObjId>,
}

pub(crate) struct Thread {
    pub id: u32,
    /// The java.lang.Thread object (created lazily for the main thread).
    pub obj: Option<ObjId>,
    pub state: TState,
    pub interrupted: bool,
    /// Exception to throw as soon as the thread runs again (InterruptedException from interrupt()).
    pub pending: Option<ObjId>,
    pub values: Vec<Value>,
    pub frames: Vec<Frame>,
    scratch: Vec<Value>,
}

pub(crate) enum Exec {
    /// The frames above the stop depth have all returned.
    Done,
    /// The instruction budget ran out.
    Yield,
    /// An exception escaped past the stop depth.
    Threw(ObjId),
}

impl Thread {
    pub fn new(id: u32, obj: Option<ObjId>) -> Thread {
        Thread {
            id,
            obj,
            state: TState::Runnable,
            interrupted: false,
            pending: None,
            values: Vec::with_capacity(64),
            frames: Vec::with_capacity(16),
            scratch: Vec::new(),
        }
    }
    #[inline]
    pub fn push(&mut self, v: Value) {
        self.values.push(v);
    }
    #[inline]
    pub fn pop(&mut self) -> JResult<Value> {
        match self.values.pop() {
            Some(v) => Ok(v),
            None => bad("operand stack underflow"),
        }
    }
    #[inline]
    fn pop_i(&mut self) -> JResult<i32> {
        self.pop()?.as_int()
    }
    #[inline]
    fn pop_l(&mut self) -> JResult<i64> {
        self.pop()?.as_long()
    }
    #[inline]
    fn pop_f(&mut self) -> JResult<f32> {
        self.pop()?.as_float()
    }
    #[inline]
    fn pop_d(&mut self) -> JResult<f64> {
        self.pop()?.as_double()
    }
    #[inline]
    fn pop_r(&mut self) -> JResult<Ref> {
        self.pop()?.as_ref()
    }
    fn peek(&self, depth_from_top: usize) -> JResult<Value> {
        let n = self.values.len();
        if depth_from_top >= n {
            return bad("operand stack underflow");
        }
        Ok(self.values[n - 1 - depth_from_top])
    }
}

/// Take a monitor that is free or already held by `tid` (the lock word as in `sched`: owner
/// thread in the high 16 bits, count in the low 16). False: contended, or the count would
/// overflow; the general path handles it.
#[inline(always)]
fn monitor_try_enter(lock: &mut u32, tid: u32) -> bool {
    if *lock == 0 {
        *lock = (tid << 16) | 1;
        true
    } else if *lock >> 16 == tid && *lock & 0xFFFF != 0xFFFF {
        *lock += 1;
        true
    } else {
        false
    }
}

/// Release a monitor held by `tid`. False when it is not held by `tid` (general path throws).
#[inline(always)]
fn monitor_try_exit(lock: &mut u32, tid: u32) -> bool {
    if *lock == 0 || *lock >> 16 != tid {
        return false;
    }
    *lock = if *lock & 0xFFFF == 1 { 0 } else { *lock - 1 };
    true
}

/// An int operation; None for a division by zero.
#[inline(always)]
fn ibin(op: IOp, a: i32, b: i32) -> Option<i32> {
    Some(match op {
        IOp::Add => a.wrapping_add(b),
        IOp::Sub => a.wrapping_sub(b),
        IOp::Mul => a.wrapping_mul(b),
        IOp::Div | IOp::Rem if b == 0 => return None,
        IOp::Div => a.wrapping_div(b),
        IOp::Rem => a.wrapping_rem(b),
        IOp::Shl => a.wrapping_shl(b as u32),
        IOp::Shr => a.wrapping_shr(b as u32),
        IOp::Ushr => ((a as u32).wrapping_shr(b as u32)) as i32,
        IOp::And => a & b,
        IOp::Or => a | b,
        IOp::Xor => a ^ b,
    })
}

fn cond(c: Cond, v: i32) -> bool {
    match c {
        Cond::Eq => v == 0,
        Cond::Ne => v != 0,
        Cond::Lt => v < 0,
        Cond::Ge => v >= 0,
        Cond::Gt => v > 0,
        Cond::Le => v <= 0,
    }
}

impl Vm {
    // ---- exceptions created by the VM ----

    /// Allocate an exception object of a built-in class and return it as a `Flow::Throw`.
    pub(crate) fn throw(&mut self, class: &str, msg: Option<&str>) -> Flow {
        match self.new_throwable(class, msg) {
            Ok(o) => Flow::Throw(o),
            Err(e) => Flow::Error(e),
        }
    }

    pub(crate) fn new_throwable(&mut self, class: &str, msg: Option<&str>) -> Result<ObjId, VmError> {
        let c = self.load_class(class)?;
        let obj = self.alloc_instance(c);
        if let Some(m) = msg {
            let s = self.new_string(m);
            // Throwable.message is slot 0 (Object has no fields).
            self.set_field(obj, 0, Value::Ref(Some(s)));
        }
        Ok(obj)
    }

    pub(crate) fn npe(&mut self) -> Flow {
        self.throw("java/lang/NullPointerException", None)
    }

    pub(crate) fn alloc_instance(&mut self, c: ClassId) -> ObjId {
        let cl = self.class(c);
        let kind = match cl.alloc {
            crate::class::AllocKind::Fields => ObjKind::Fields(crate::thin::Thin::zeroed(cl.n_instance_slots as usize)),
            crate::class::AllocKind::Str => ObjKind::Str(JStr::Latin1(Default::default())),
            crate::class::AllocKind::StrBuf => ObjKind::StrBuf(Box::default()),
        };
        self.heap.alloc(c, kind)
    }

    // ---- class initialization ----

    /// Make sure `c` is initialized. Returns `false` if a `<clinit>` frame was pushed: the caller
    /// must re-execute its instruction after that frame returns.
    pub(crate) fn ensure_init(&mut self, t: &mut Thread, c: ClassId) -> JResult<bool> {
        loop {
            match self.class(c).init {
                InitState::Done => return Ok(true),
                InitState::InProgress(tid) if tid == t.id => return Ok(true),
                InitState::InProgress(_) => {
                    // Another thread is running <clinit>: retry this instruction until it is done.
                    return Ok(false);
                }
                InitState::Failed => {
                    let name = self.class(c).name.replace('/', ".");
                    return Err(self.throw("java/lang/NoClassDefFoundError", Some(&name)));
                }
                InitState::NotInit => {}
            }
            if let Some(s) = self.class(c).super_class {
                if self.class(s).init == InitState::NotInit {
                    if !self.ensure_init(t, s)? {
                        return Ok(false);
                    }
                    continue;
                }
            }
            self.class_mut(c).init = InitState::InProgress(t.id);
            self.apply_string_consts(c);
            let sel = self.sel_clinit;
            let Some(idx) = self.class(c).find_method(sel) else {
                self.class_mut(c).init = InitState::Done;
                return Ok(true);
            };
            let m = MethodId { class: c, index: idx };
            match &self.method(m).body {
                MethodBody::Native(f) => {
                    let f = *f;
                    if let Err(e) = f(self, t, &[]) {
                        self.class_mut(c).init = InitState::Failed;
                        return Err(e);
                    }
                    self.class_mut(c).init = InitState::Done;
                    return Ok(true);
                }
                _ => {
                    self.push_frame(t, m)?;
                    return Ok(false);
                }
            }
        }
    }

    fn apply_string_consts(&mut self, c: ClassId) {
        let mut i = 0;
        while i < self.pending_string_consts.len() {
            let (pc, slot, cv) = self.pending_string_consts[i];
            if pc != c {
                i += 1;
                continue;
            }
            self.pending_string_consts.swap_remove(i);
            let s = match self.class(c).constants.get(cv as usize) {
                Some(Constant::String { utf8, .. }) => self.class(c).utf8(*utf8).ok().map(|s| s.to_owned()),
                _ => None,
            };
            if let Some(s) = s {
                let o = self.intern(JStr::from_str(&s));
                self.class_mut(c).statics[slot as usize] = Value::Ref(Some(o));
            }
        }
    }

    // ---- calls ----

    /// Push a frame for bytecode method `m`; its arguments are on top of the operand stack.
    pub(crate) fn push_frame(&mut self, t: &mut Thread, m: MethodId) -> JResult<()> {
        let code = self.method_code(m)?;
        code.last_used.set(self.code_clock);
        let method = self.method(m);
        let n_args = method.n_args as usize;
        let is_clinit = method.selector == self.sel_clinit;
        if t.frames.len() >= self.config.max_frames {
            return Err(self.throw("java/lang/StackOverflowError", None));
        }
        if t.values.len() < n_args {
            return bad("not enough arguments on the stack");
        }
        let start = t.values.len() - n_args;
        let base = start;
        // Spread arguments into local slots: long/double take two.
        if t.values[start..].iter().any(|v| v.is_wide()) {
            let mut scratch = std::mem::take(&mut t.scratch);
            scratch.clear();
            scratch.extend(t.values.drain(start..));
            for v in &scratch {
                t.values.push(*v);
                if v.is_wide() {
                    t.values.push(Value::Top);
                }
            }
            t.scratch = scratch;
        }
        let locals_end = (base + code.max_locals as usize).max(t.values.len());
        t.values.resize(locals_end, Value::Top);
        t.frames.push(Frame {
            method: m,
            code,
            pc: 0,
            base: base as u32,
            sp_base: locals_end as u32,
            is_clinit,
            sync: None,
        });
        Ok(())
    }

    /// The decoded code of a bytecode method, decoding it on first use.
    pub(crate) fn method_code(&mut self, m: MethodId) -> JResult<Rc<Code>> {
        match &self.method(m).body {
            MethodBody::Bytecode(c) => return Ok(c.clone()),
            MethodBody::Lazy(_) => {}
            MethodBody::Evicted => return self.reload_code(m),
            _ => return bad("push_frame on non-bytecode method"),
        }
        let class_name = self.class(m.class).name.clone();
        let method = &mut self.classes[m.class.0 as usize].methods[m.index as usize];
        let MethodBody::Lazy(attr) = std::mem::replace(&mut method.body, MethodBody::Missing) else {
            return bad("method body changed while decoding");
        };
        match crate::decode::decode(&attr) {
            Ok(code) => {
                let code = Rc::new(code);
                method.body = MethodBody::Bytecode(code.clone());
                Ok(code)
            }
            Err(e) => {
                let msg = format!("{class_name}.{}{}: {e}", method.name, method.desc);
                method.body = MethodBody::Lazy(attr);
                Err(Flow::Error(VmError::BadCode(msg)))
            }
        }
    }

    /// Decode an evicted method again from its class file.
    fn reload_code(&mut self, m: MethodId) -> JResult<Rc<Code>> {
        let cname = self.class(m.class).name.to_string();
        let (mname, mdesc) = {
            let meth = self.method(m);
            (meth.name.to_string(), meth.desc.to_string())
        };
        let err = |what: &str| Flow::Error(VmError::BadCode(format!("{cname}.{mname}{mdesc}: {what}")));
        // Methods of one class are usually first called together: keep the last parsed class's
        // code until a method of another class is needed.
        let take = |cache: &mut Option<crate::CodeCache>| {
            cache
                .as_mut()
                .filter(|(c, _)| *c == { m.class })
                .and_then(|(_, codes)| codes.iter_mut().find(|x| *x.0 == *mname && *x.1 == *mdesc))
                .and_then(|x| x.2.take())
        };
        let attr = match take(&mut self.code_cache) {
            Some(a) => a,
            None => {
                let bytes = self.class_bytes(&cname).ok_or_else(|| err("class file vanished"))?;
                let cf = crate::classfile::ClassFile::parse(&bytes).map_err(Flow::Error)?;
                let codes = cf.methods.into_iter().map(|x| (x.name, x.desc, x.code)).collect();
                self.code_cache = Some((m.class, codes));
                take(&mut self.code_cache).ok_or_else(|| err("method missing from the class file"))?
            }
        };
        let code = Rc::new(crate::decode::decode(&attr).map_err(|e| err(&e.to_string()))?);
        self.classes[m.class.0 as usize].methods[m.index as usize].body = MethodBody::Bytecode(code.clone());
        Ok(code)
    }

    /// Invoke `m` with its arguments on top of the operand stack.
    pub(crate) fn invoke(&mut self, t: &mut Thread, m: MethodId) -> JResult<()> {
        if !self.config.log_calls.is_empty() {
            self.log_call(t, m);
        }
        let method = self.method(m);
        match &method.body {
            MethodBody::Bytecode(_) | MethodBody::Lazy(_) | MethodBody::Evicted => {
                if method.flags & ACC_SYNCHRONIZED != 0 {
                    let lock = if method.flags & ACC_STATIC != 0 {
                        self.class_object(m.class)
                    } else {
                        let n = method.n_args as usize;
                        match t.values.len().checked_sub(n).and_then(|i| t.values.get(i)) {
                            Some(Value::Ref(Some(o))) => *o,
                            _ => return bad("synchronized method without receiver"),
                        }
                    };
                    self.push_frame(t, m)?;
                    t.frames.last_mut().expect("frame").sync = Some(lock);
                    self.monitor_enter(t, lock)
                } else {
                    self.push_frame(t, m)
                }
            }
            MethodBody::Native(f) => {
                let f = *f;
                let n = method.n_args as usize;
                if t.values.len() < n {
                    return bad("not enough arguments on the stack");
                }
                let start = t.values.len() - n;
                // Most natives take few arguments; drawing ones take up to 18. Keep them off the heap.
                let mut small = [Value::Top; 4];
                let mut big: [Value; 20];
                let args: Vec<Value>;
                let a: &[Value] = if n <= small.len() {
                    small[..n].copy_from_slice(&t.values[start..]);
                    t.values.truncate(start);
                    &small[..n]
                } else if n <= 20 {
                    big = [Value::Top; 20];
                    big[..n].copy_from_slice(&t.values[start..]);
                    t.values.truncate(start);
                    &big[..n]
                } else {
                    args = t.values.drain(start..).collect();
                    &args
                };
                let r = if self.prof.is_some() {
                    let t0 = std::time::Instant::now();
                    let r = f(self, t, a);
                    let ns = t0.elapsed().as_nanos() as u64;
                    if let Some(p) = self.prof.as_mut() {
                        let e = p.natives.entry(m).or_default();
                        e.0 += 1;
                        e.1 += ns;
                    }
                    r?
                } else {
                    f(self, t, a)?
                };
                if let Some(v) = r {
                    t.push(v);
                }
                Ok(())
            }
            MethodBody::Abstract => {
                let msg = format!("{}.{}{}", self.class(m.class).name, method.name, method.desc);
                Err(self.throw("java/lang/AbstractMethodError", Some(&msg)))
            }
            MethodBody::Missing => {
                let msg = format!("{}.{}{}", self.class(m.class).name.replace('/', "."), method.name, method.desc);
                Err(Flow::Error(VmError::Unsupported(format!("native method {msg}"))))
            }
        }
    }

    /// Call a Java method from native code and wait for its result.
    pub(crate) fn invoke_nested(&mut self, t: &mut Thread, m: MethodId, args: &[Value]) -> JResult<Option<Value>> {
        self.nest += 1;
        let r = self.invoke_nested_inner(t, m, args);
        self.nest -= 1;
        r
    }

    fn invoke_nested_inner(&mut self, t: &mut Thread, m: MethodId, args: &[Value]) -> JResult<Option<Value>> {
        let depth = t.frames.len();
        let before = t.values.len();
        for a in args {
            t.push(*a);
        }
        self.invoke(t, m)?;
        if t.frames.len() > depth {
            let mut budget = u64::MAX;
            match self.execute(t, depth, &mut budget)? {
                Exec::Done => {}
                Exec::Threw(ex) => return Err(Flow::Throw(ex)),
                Exec::Yield => return bad("nested call yielded"),
            }
        }
        if self.method(m).returns_value && t.values.len() > before {
            Ok(Some(t.pop()?))
        } else {
            t.values.truncate(before);
            Ok(None)
        }
    }

    /// Run until the frame count drops to `stop_depth`, the budget runs out, or an exception escapes.
    pub(crate) fn execute(&mut self, t: &mut Thread, stop_depth: usize, budget: &mut u64) -> Result<Exec, VmError> {
        if let Some(ex) = t.pending.take() {
            if let Some(ex) = self.unwind(t, ex, stop_depth)? {
                return Ok(Exec::Threw(ex));
            }
        }
        loop {
            if t.frames.len() <= stop_depth {
                return Ok(Exec::Done);
            }
            if *budget & 0x3FF == 0 {
                if *budget == 0 {
                    return Ok(Exec::Yield);
                }
                if self.prof.is_some() {
                    self.sample(t);
                }
                // Let the scheduler collect garbage when the heap has grown enough.
                if self.nest == 0 && self.heap.bytes > self.gc_next {
                    return Ok(Exec::Yield);
                }
            }
            // Common simple instructions run in a tight loop; anything else (or anything unusual,
            // like a null or an index out of range) goes through `step`, which also raises the
            // exceptions.
            if self.fast(t, budget, stop_depth) > 0 {
                continue;
            }
            *budget -= 1;
            if let Some(p) = self.prof.as_mut() {
                p.slow += 1;
                if let Some(f) = t.frames.last() {
                    if let Some(i) = f.code.insns.get(f.pc as usize) {
                        let s = format!("{:?}", i.get());
                        let op = s.split(|c: char| !c.is_alphanumeric()).next().unwrap_or("").to_string();
                        *p.slow_ops.entry(op).or_default() += 1;
                    }
                }
            }
            match self.step(t) {
                Ok(()) => {}
                Err(Flow::Throw(ex)) => {
                    if let Some(ex) = self.unwind(t, ex, stop_depth)? {
                        return Ok(Exec::Threw(ex));
                    }
                }
                Err(Flow::Yield) => return Ok(Exec::Yield),
                Err(Flow::Error(e)) => {
                    // A missing class, method or field is a Java error the game may catch (real
                    // phones throw NoClassDefFoundError etc.), not a reason to stop the VM.
                    let class = match &e {
                        VmError::ClassNotFound(_) | VmError::ClassFormat(_) => "java/lang/NoClassDefFoundError",
                        VmError::Link(m) if m.starts_with("no method") => "java/lang/NoSuchMethodError",
                        VmError::Link(m) if m.starts_with("no field") || m.starts_with("no static field") => {
                            "java/lang/NoSuchFieldError"
                        }
                        VmError::Link(_) => "java/lang/NoClassDefFoundError",
                        _ => return Err(e),
                    };
                    let msg = e.to_string();
                    let Ok(ex) = self.new_throwable(class, Some(&msg)) else { return Err(e) };
                    self.err_buf.push_str(&format!("[vm] {msg}
"));
                    if let Some(ex) = self.unwind(t, ex, stop_depth)? {
                        return Ok(Exec::Threw(ex));
                    }
                }
            }
        }
    }

    /// Find a handler for `ex`. Returns `Some(ex)` if it escapes past `stop_depth`.
    fn unwind(&mut self, t: &mut Thread, ex: ObjId, stop_depth: usize) -> Result<Option<ObjId>, VmError> {
        let ex_class = self.heap.get(ex).class;
        if self.config.trace_exceptions {
            self.trace_throw(t, ex);
        }
        loop {
            if t.frames.len() <= stop_depth {
                return Ok(Some(ex));
            }
            let f = t.frames.last().expect("frame");
            let pc = f.pc.saturating_sub(1);
            let ctx = f.method.class;
            let code = f.code.clone();
            for h in code.handlers.iter() {
                if h.start <= pc && pc < h.end {
                    // A catch type that cannot be loaded cannot match any thrown object.
                    let matches = h.catch_type == 0
                        || match self.resolve_class(ctx, h.catch_type) {
                            Ok(c) => self.is_assignable(ex_class, c),
                            Err(_) => false,
                        };
                    if matches {
                        let f = t.frames.last_mut().expect("frame");
                        t.values.truncate(f.sp_base as usize);
                        t.values.push(Value::Ref(Some(ex)));
                        f.pc = h.handler;
                        return Ok(None);
                    }
                }
            }
            let f = t.frames.pop().expect("frame");
            t.values.truncate(f.base as usize);
            if let Some(o) = f.sync {
                let _ = self.monitor_exit(t, o);
            }
            if f.is_clinit {
                self.class_mut(f.method.class).init = InitState::Failed;
                // The caller was rewound to re-run its instruction; point it back at it.
                if let Some(caller) = t.frames.last_mut() {
                    caller.pc += 1;
                }
            }
        }
    }

    /// Debugging: print calls to the methods listed in `VmConfig::log_calls`, with their arguments.
    #[cold]
    fn log_call(&mut self, t: &Thread, m: MethodId) {
        let meth = self.method(m);
        let short = format!("{}.{}", self.class(m.class).name.replace('/', "."), meth.name);
        if !self.config.log_calls.contains(&short) {
            return;
        }
        let n = meth.n_args as usize;
        let args = &t.values[t.values.len().saturating_sub(n)..];
        let mut s = format!("[call] {short}{}(", meth.desc);
        for (i, v) in args.iter().enumerate() {
            if i > 0 {
                s.push_str(", ");
            }
            match v {
                Value::Ref(Some(o)) => match &self.heap.get(*o).kind {
                    ObjKind::Str(js) => s.push_str(&format!("{:?}", js.to_string_lossy())),
                    ObjKind::Fields(f) => {
                        let name = self.class(self.heap.get(*o).class).name.replace('/', ".");
                        s.push_str(&format!("{name}#{} {:?}", o.raw(), &f[..f.len().min(12)]));
                    }
                    _ => s.push_str(&self.class(self.heap.get(*o).class).name.replace('/', ".")),
                },
                Value::Ref(None) => s.push_str("null"),
                Value::Int(x) => s.push_str(&x.to_string()),
                Value::Long(x) => s.push_str(&x.to_string()),
                other => s.push_str(&format!("{other:?}")),
            }
        }
        s.push_str(")
");
        for f in t.frames.iter().rev().take(4) {
            let m = self.method(f.method);
            s.push_str(&format!("    from {}.{}{} pc={}
", self.class(f.method.class).name, m.name, m.desc, f.pc));
        }
        self.err_buf.push_str(&s);
    }

    /// Debugging: report writes to the fields in `VmConfig::watch_fields` ("pkg.Class.field"),
    /// both through their own field reference and through any reference hitting the same slot.
    #[cold]
    fn watch_putfield(&mut self, t: &Thread, ctx: ClassId, idx: u16, o: ObjId, slot: usize, v: Value) {
        let Ok((cn, name, _)) = self.class(ctx).member_ref(idx) else { return };
        let by_ref = format!("{}.{name}", cn.replace('/', "."));
        let oc = self.heap.get(o).class;
        let ocn = self.class(oc).name.replace('/', ".");
        let hit = self.config.watch_fields.iter().any(|w| {
            *w == by_ref
                || w.rsplit_once('.').is_some_and(|(c, f)| c == ocn && self.instance_field_slot(oc, f) == Some(slot))
        });
        if !hit {
            return;
        }
        let mut s = format!("[putfield] {by_ref} slot {slot} on {ocn}#{} = {v:?}
", o.raw());
        for f in t.frames.iter().rev().take(4) {
            let m = self.method(f.method);
            s.push_str(&format!("    from {}.{}{} pc={}
", self.class(f.method.class).name, m.name, m.desc, f.pc));
        }
        self.err_buf.push_str(&s);
    }

    /// Debugging: print every exception as it is thrown, with where.
    #[cold]
    fn trace_throw(&mut self, t: &Thread, ex: ObjId) {
        let name = self.class(self.heap.get(ex).class).name.replace('/', ".");
        let msg = match &self.heap.get(ex).kind {
            ObjKind::Fields(_) => match self.get_field(ex, 0) {
                Value::Ref(Some(m)) => match &self.heap.get(m).kind {
                    ObjKind::Str(s) => format!(": {}", s.to_string_lossy()),
                    _ => String::new(),
                },
                _ => String::new(),
            },
            _ => String::new(),
        };
        let mut s = format!("[throw] {name}{msg} (thread {})
", t.id);
        for f in t.frames.iter().rev().take(6) {
            let m = self.method(f.method);
            s.push_str(&format!("    at {}.{}{} pc={}
", self.class(f.method.class).name, m.name, m.desc, f.pc));
        }
        self.err_buf.push_str(&s);
    }

    /// Profiling: record the running method and instruction (every 1024 instructions).
    #[cold]
    fn sample(&mut self, t: &Thread) {
        let Some(f) = t.frames.last() else { return };
        let name = |i: Insn| {
            let s = format!("{i:?}");
            s.split(|c: char| !c.is_alphanumeric()).next().unwrap_or("").to_string()
        };
        let pc = f.pc as usize;
        let op = f.code.insns.get(pc).map(|i| i.get());
        // The instruction after it in the code (fused ones cover two).
        let next = op.and_then(|i| {
            let len = if matches!(i, Insn::Load2(..) | Insn::LoadField(..) | Insn::LoadFieldQ(..) | Insn::IBinK(..) | Insn::IfICmpK(..)) { 2 } else { 1 };
            f.code.insns.get(pc + len).map(|i| i.get())
        });
        if let Some(p) = self.prof.as_mut() {
            *p.methods.entry(f.method).or_default() += 1;
            if let Some(op) = op {
                let op = name(op);
                if let Some(next) = next {
                    *p.pairs.entry(format!("{op}+{}", name(next))).or_default() += 1;
                }
                *p.ops.entry(op).or_default() += 1;
            }
        }
    }

    pub(crate) fn report_uncaught(&mut self, t: &mut Thread, ex: ObjId) {
        let text = self.throwable_to_string(t, ex);
        self.err_buf.push_str("Uncaught exception: ");
        self.err_buf.push_str(&text);
        self.err_buf.push('\n');
    }

    pub(crate) fn throwable_to_string(&mut self, t: &mut Thread, ex: ObjId) -> String {
        let sel = self.sel_to_string;
        let class = self.heap.get(ex).class;
        if let Some(m) = self.find_virtual(class, sel) {
            if let Ok(Some(Value::Ref(Some(s)))) = self.invoke_nested(t, m, &[Value::Ref(Some(ex))]) {
                if let ObjKind::Str(js) = &self.heap.get(s).kind {
                    return js.to_string_lossy();
                }
            }
        }
        self.class(class).name.replace('/', ".")
    }

    // ---- array helpers ----

    fn array_class_for(&mut self, ty: ArrTy) -> Result<ClassId, VmError> {
        let k = ty as usize;
        if k < 9 {
            if let Some(c) = self.prim_array_classes[k] {
                return Ok(c);
            }
        }
        let c = self.load_class(match ty {
            ArrTy::Int => "[I",
            ArrTy::Long => "[J",
            ArrTy::Float => "[F",
            ArrTy::Double => "[D",
            ArrTy::Byte => "[B",
            ArrTy::Bool => "[Z",
            ArrTy::Char => "[C",
            ArrTy::Short => "[S",
            ArrTy::Ref => "[Ljava/lang/Object;",
        })?;
        if k < 9 {
            self.prim_array_classes[k] = Some(c);
        }
        Ok(c)
    }

    pub(crate) fn new_prim_array(&mut self, ty: ArrTy, n: i32) -> JResult<ObjId> {
        if n < 0 {
            return Err(self.throw("java/lang/NegativeArraySizeException", Some(&n.to_string())));
        }
        let n = n as usize;
        let c = self.array_class_for(ty)?;
        let kind = match ty {
            ArrTy::Int => ObjKind::ArrI(Thin::zeroed(n)),
            ArrTy::Long => ObjKind::ArrJ(Thin::zeroed(n)),
            ArrTy::Float => ObjKind::ArrF(Thin::zeroed(n)),
            ArrTy::Double => ObjKind::ArrD(Thin::zeroed(n)),
            ArrTy::Byte | ArrTy::Bool => ObjKind::ArrB(Thin::zeroed(n)),
            ArrTy::Char => ObjKind::ArrC(Thin::zeroed(n)),
            ArrTy::Short => ObjKind::ArrS(Thin::zeroed(n)),
            ArrTy::Ref => ObjKind::ArrRef(Thin::zeroed(n)),
        };
        Ok(self.heap.alloc(c, kind))
    }

    /// Allocate an array of class `array_class` (e.g. `[[I`) with the given dimensions.
    pub(crate) fn new_multi_array(&mut self, array_class: ClassId, dims: &[i32]) -> JResult<ObjId> {
        let n = dims[0];
        if n < 0 {
            return Err(self.throw("java/lang/NegativeArraySizeException", Some(&n.to_string())));
        }
        let elem = self.class(array_class).array_elem;
        match elem {
            Some(ArrayElem::Prim(p)) => {
                let ty = match p {
                    b'I' => ArrTy::Int,
                    b'J' => ArrTy::Long,
                    b'F' => ArrTy::Float,
                    b'D' => ArrTy::Double,
                    b'B' => ArrTy::Byte,
                    b'Z' => ArrTy::Bool,
                    b'C' => ArrTy::Char,
                    _ => ArrTy::Short,
                };
                self.new_prim_array(ty, n)
            }
            Some(ArrayElem::Ref(ec)) => {
                let mut items: Vec<Ref> = vec![None; n as usize];
                if dims.len() > 1 {
                    for item in items.iter_mut() {
                        *item = Some(self.new_multi_array(ec, &dims[1..])?);
                    }
                }
                Ok(self.heap.alloc(array_class, ObjKind::ArrRef(items.into())))
            }
            None => bad("multianewarray on a non-array class"),
        }
    }

    fn aioobe(&mut self, i: i32) -> Flow {
        self.throw("java/lang/ArrayIndexOutOfBoundsException", Some(&i.to_string()))
    }

    // ---- the instruction loop ----

    /// Run simple instructions, and plain calls and returns, until one needs the general path
    /// (`step`) or the budget reaches a multiple of 1024 (where `execute` does its periodic
    /// checks). Returns how many instructions ran. Never raises an exception: whenever an
    /// instruction could, it stops before touching any state and leaves it to `step`.
    fn fast(&mut self, t: &mut Thread, budget: &mut u64, stop_depth: usize) -> u64 {
        // Calls and returns go through the general path while debugging tools watch them.
        let plain_calls = self.config.log_calls.is_empty() && self.prof.is_none();
        let mut n = 0u64;
        'frame: loop {
        let fi = t.frames.len() - 1;
        let (code, base, sp_base, start_pc) = {
            let f = &t.frames[fi];
            (Rc::as_ptr(&f.code), f.base as usize, f.sp_base as usize, f.pc as usize)
        };
        // SAFETY: frame `fi` holds an Rc of this code until it is popped, and nothing below
        // drops code (no GC, no eviction); after popping or pushing a frame the loop restarts
        // at 'frame and takes the new top frame's code.
        let code: &Code = unsafe { &*code };
        let insns: &[Cell<Insn>] = &code.insns;
        let mut pc = start_pc;
        let v = &mut t.values;
        // Room for the operand stack, so that pushes below never grow the Vec (they check and
        // stop instead: the general path grows it).
        v.reserve(code.max_stack as usize + 2);
        // Push without growing; stops (before changing anything) when there is no room.
        macro_rules! push {
            ($x:expr) => {{
                let x = $x;
                if v.len() == v.capacity() {
                    break;
                }
                // SAFETY: len < capacity, checked above.
                unsafe {
                    let l = v.len();
                    v.as_mut_ptr().add(l).write(x);
                    v.set_len(l + 1);
                }
            }};
        }
        loop {
            if *budget & 0x3FF == 0 {
                break;
            }
            let Some(insn) = insns.get(pc).map(Cell::get) else { break };
            let len = v.len();
            match insn {
                Insn::Load(i) => {
                    let idx = base + i as usize;
                    if idx >= sp_base {
                        break;
                    }
                    let x = v[idx];
                    push!(x);
                    pc += 1;
                }
                Insn::Load2(a, b) => {
                    let (ia, ib) = (base + a as usize, base + b as usize);
                    if ia >= sp_base || ib >= sp_base {
                        break;
                    }
                    if v.capacity() - len < 2 {
                        break;
                    }
                    let (xa, xb) = (v[ia], v[ib]);
                    push!(xa);
                    push!(xb);
                    pc += 2;
                }
                Insn::Iconst(c) => {
                    push!(Value::Int(c));
                    pc += 1;
                }
                Insn::IBinK(op, b) => {
                    if len <= sp_base {
                        break;
                    }
                    let Value::Int(a) = v[len - 1] else { break };
                    let Some(r) = ibin(op, a, b) else { break };
                    v[len - 1] = Value::Int(r);
                    pc += 2;
                }
                Insn::IfICmpK(c, b, target) => {
                    if len <= sp_base {
                        break;
                    }
                    let Value::Int(a) = v[len - 1] else { break };
                    let b = b as i32;
                    v.truncate(len - 1);
                    pc = if cond(c, (a > b) as i32 - (a < b) as i32) { target as usize } else { pc + 2 };
                }
                Insn::Store(i) => {
                    let idx = base + i as usize;
                    // Wide values also clear the next slot: general path.
                    if idx >= sp_base || len <= sp_base || v[len - 1].is_wide() {
                        break;
                    }
                    let x = v.pop().expect("checked");
                    v[idx] = x;
                    pc += 1;
                }
                Insn::Iinc(i, d) => {
                    let idx = base + i as usize;
                    if idx >= sp_base {
                        break;
                    }
                    let Value::Int(x) = v[idx] else { break };
                    v[idx] = Value::Int(x.wrapping_add(d as i32));
                    pc += 1;
                }
                Insn::IBin(op) => {
                    if len < sp_base + 2 {
                        break;
                    }
                    let (Value::Int(a), Value::Int(b)) = (v[len - 2], v[len - 1]) else { break };
                    let r = match op {
                        IOp::Add => a.wrapping_add(b),
                        IOp::Sub => a.wrapping_sub(b),
                        IOp::Mul => a.wrapping_mul(b),
                        IOp::Div | IOp::Rem if b == 0 => break,
                        IOp::Div => a.wrapping_div(b),
                        IOp::Rem => a.wrapping_rem(b),
                        IOp::Shl => a.wrapping_shl(b as u32),
                        IOp::Shr => a.wrapping_shr(b as u32),
                        IOp::Ushr => ((a as u32).wrapping_shr(b as u32)) as i32,
                        IOp::And => a & b,
                        IOp::Or => a | b,
                        IOp::Xor => a ^ b,
                    };
                    v.truncate(len - 2);
                    push!(Value::Int(r));
                    pc += 1;
                }
                Insn::If(c, target) => {
                    if len <= sp_base {
                        break;
                    }
                    let Value::Int(x) = v[len - 1] else { break };
                    v.truncate(len - 1);
                    pc = if cond(c, x) { target as usize } else { pc + 1 };
                }
                Insn::IfICmp(c, target) => {
                    if len < sp_base + 2 {
                        break;
                    }
                    let (Value::Int(a), Value::Int(b)) = (v[len - 2], v[len - 1]) else { break };
                    v.truncate(len - 2);
                    pc = if cond(c, (a > b) as i32 - (a < b) as i32) { target as usize } else { pc + 1 };
                }
                Insn::IfNull(is_null, target) => {
                    if len <= sp_base {
                        break;
                    }
                    let Value::Ref(r) = v[len - 1] else { break };
                    v.truncate(len - 1);
                    pc = if r.is_none() == is_null { target as usize } else { pc + 1 };
                }
                Insn::Goto(target) => pc = target as usize,
                Insn::Dup => {
                    if len <= sp_base || v[len - 1].is_wide() {
                        break;
                    }
                    let x = v[len - 1];
                    push!(x);
                    pc += 1;
                }
                Insn::Pop => {
                    if len <= sp_base || v[len - 1].is_wide() {
                        break;
                    }
                    v.truncate(len - 1);
                    pc += 1;
                }
                Insn::ArrayLength => {
                    if len <= sp_base {
                        break;
                    }
                    let Value::Ref(Some(o)) = v[len - 1] else { break };
                    let n = match &self.heap.get(o).kind {
                        ObjKind::ArrI(a) => a.len(),
                        ObjKind::ArrB(a) => a.len(),
                        ObjKind::ArrC(a) => a.len(),
                        ObjKind::ArrS(a) => a.len(),
                        ObjKind::ArrRef(a) => a.len(),
                        ObjKind::ArrJ(a) => a.len(),
                        ObjKind::ArrF(a) => a.len(),
                        ObjKind::ArrD(a) => a.len(),
                        _ => break,
                    };
                    v[len - 1] = Value::Int(n as i32);
                    pc += 1;
                }
                Insn::ArrLoad(ty) => {
                    if len < sp_base + 2 {
                        break;
                    }
                    let (Value::Ref(Some(o)), Value::Int(i)) = (v[len - 2], v[len - 1]) else { break };
                    if i < 0 {
                        break;
                    }
                    let i = i as usize;
                    let x = match (&self.heap.get(o).kind, ty) {
                        (ObjKind::ArrI(a), ArrTy::Int) => a.get(i).map(|&x| Value::Int(x)),
                        (ObjKind::ArrB(a), ArrTy::Byte | ArrTy::Bool) => a.get(i).map(|&x| Value::Int(x as i32)),
                        (ObjKind::ArrC(a), ArrTy::Char) => a.get(i).map(|&x| Value::Int(x as i32)),
                        (ObjKind::ArrS(a), ArrTy::Short) => a.get(i).map(|&x| Value::Int(x as i32)),
                        (ObjKind::ArrRef(a), ArrTy::Ref) => a.get(i).map(|&x| Value::Ref(x)),
                        _ => None,
                    };
                    let Some(x) = x else { break };
                    v.truncate(len - 2);
                    push!(x);
                    pc += 1;
                }
                Insn::GetFieldQ(slot, kind) | Insn::LoadFieldQ(_, slot, kind) => {
                    let (obj, next) = match insn {
                        Insn::LoadFieldQ(a, _, _) => {
                            let ia = base + a as usize;
                            if ia >= sp_base {
                                break;
                            }
                            (v[ia], pc + 2)
                        }
                        _ => {
                            if len <= sp_base {
                                break;
                            }
                            (v[len - 1], pc + 1)
                        }
                    };
                    let Value::Ref(Some(o)) = obj else { break };
                    let x = match &self.heap.get(o).kind {
                        ObjKind::Fields(f) => crate::heap::read_field(f, slot as usize, kind),
                        _ => None,
                    };
                    let Some(x) = x else { break };
                    if matches!(insn, Insn::GetFieldQ(..)) {
                        v.truncate(len - 1);
                    }
                    push!(x);
                    pc = next;
                }
                Insn::ArrStore(ty) => {
                    if len < sp_base + 3 {
                        break;
                    }
                    let (Value::Ref(Some(o)), Value::Int(i), x) = (v[len - 3], v[len - 2], v[len - 1]) else { break };
                    if i < 0 {
                        break;
                    }
                    let i = i as usize;
                    // Reference stores need a type check: only null and same-class stores here.
                    if let (ArrTy::Ref, Value::Ref(Some(e))) = (ty, x) {
                        let ac = self.heap.get(o).class;
                        let Some(crate::class::ArrayElem::Ref(ec)) = self.class(ac).array_elem else { break };
                        if self.heap.get(e).class != ec {
                            break;
                        }
                    }
                    let ok = match (&mut self.heap.get_mut(o).kind, ty, x) {
                        (ObjKind::ArrI(a), ArrTy::Int, Value::Int(x)) => a.get_mut(i).map(|d| *d = x).is_some(),
                        (ObjKind::ArrB(a), ArrTy::Byte | ArrTy::Bool, Value::Int(x)) => a.get_mut(i).map(|d| *d = x as i8).is_some(),
                        (ObjKind::ArrC(a), ArrTy::Char, Value::Int(x)) => a.get_mut(i).map(|d| *d = x as u16).is_some(),
                        (ObjKind::ArrS(a), ArrTy::Short, Value::Int(x)) => a.get_mut(i).map(|d| *d = x as i16).is_some(),
                        (ObjKind::ArrRef(a), ArrTy::Ref, Value::Ref(x)) => a.get_mut(i).map(|d| *d = x).is_some(),
                        _ => false,
                    };
                    if !ok {
                        break;
                    }
                    v.truncate(len - 3);
                    pc += 1;
                }
                Insn::Conv(c) => {
                    if len <= sp_base {
                        break;
                    }
                    let x = match (c, v[len - 1]) {
                        (Conv::I2B, Value::Int(x)) => Value::Int(x as i8 as i32),
                        (Conv::I2C, Value::Int(x)) => Value::Int(x as u16 as i32),
                        (Conv::I2S, Value::Int(x)) => Value::Int(x as i16 as i32),
                        (Conv::I2L, Value::Int(x)) => Value::Long(x as i64),
                        (Conv::L2I, Value::Long(x)) => Value::Int(x as i32),
                        _ => break,
                    };
                    v[len - 1] = x;
                    pc += 1;
                }
                Insn::GetStaticQ(class, slot) | Insn::PutStaticQ(class, slot) => {
                    if matches!(insn, Insn::GetStaticQ(..)) {
                        let Some(&x) = self.class(class).statics.get(slot as usize) else { break };
                        push!(x);
                    } else {
                        if len <= sp_base {
                            break;
                        }
                        let x = v[len - 1];
                        let Some(d) = self.class_mut(class).statics.get_mut(slot as usize) else { break };
                        *d = x;
                        v.truncate(len - 1);
                    }
                    pc += 1;
                }
                Insn::PutFieldQ(slot) => {
                    if len < sp_base + 2 {
                        break;
                    }
                    let (Value::Ref(Some(o)), x) = (v[len - 2], v[len - 1]) else { break };
                    let ok = match &mut self.heap.get_mut(o).kind {
                        ObjKind::Fields(f) => crate::heap::write_field(f, slot as usize, x),
                        _ => false,
                    };
                    if !ok {
                        break;
                    }
                    v.truncate(len - 2);
                    pc += 1;
                }
                Insn::TableSwitch(sw) | Insn::LookupSwitch(sw) => {
                    if len <= sp_base {
                        break;
                    }
                    let Value::Int(key) = v[len - 1] else { break };
                    let target = match code.switches.get(sw as usize) {
                        Some(Switch::Table { low, default, targets }) => {
                            let off = key as i64 - *low as i64;
                            if off >= 0 && (off as usize) < targets.len() {
                                targets[off as usize]
                            } else {
                                *default
                            }
                        }
                        Some(Switch::Lookup { default, pairs }) => match pairs.binary_search_by_key(&key, |p| p.0) {
                            Ok(i) => pairs[i].1,
                            Err(_) => pairs.iter().find(|p| p.0 == key).map(|p| p.1).unwrap_or(*default),
                        },
                        None => break,
                    };
                    v.truncate(len - 1);
                    pc = target as usize;
                }
                Insn::DupX1 => {
                    if len < sp_base + 2 {
                        break;
                    }
                    if v.len() == v.capacity() {
                        break;
                    }
                    let (a, b) = (v[len - 2], v[len - 1]);
                    v[len - 2] = b;
                    v[len - 1] = a;
                    push!(b);
                    pc += 1;
                }
                Insn::AconstNull => {
                    push!(Value::NULL);
                    pc += 1;
                }
                Insn::IfACmp(eq, target) => {
                    if len < sp_base + 2 {
                        break;
                    }
                    let (Value::Ref(a), Value::Ref(b)) = (v[len - 2], v[len - 1]) else { break };
                    v.truncate(len - 2);
                    pc = if (a == b) == eq { target as usize } else { pc + 1 };
                }
                Insn::InvokeIntrinsic(k) => {
                    use crate::class::Intrinsic;
                    let x = match k {
                        Intrinsic::StrLength => {
                            if len <= sp_base {
                                break;
                            }
                            let Value::Ref(Some(o)) = v[len - 1] else { break };
                            let ObjKind::Str(js) = &self.heap.get(o).kind else { break };
                            v.truncate(len - 1);
                            js.len() as i32
                        }
                        Intrinsic::StrCharAt => {
                            if len < sp_base + 2 {
                                break;
                            }
                            let (Value::Ref(Some(o)), Value::Int(i)) = (v[len - 2], v[len - 1]) else { break };
                            let ObjKind::Str(js) = &self.heap.get(o).kind else { break };
                            if i < 0 || i as usize >= js.len() {
                                break;
                            }
                            let c = js.at(i as usize);
                            v.truncate(len - 2);
                            c as i32
                        }
                    };
                    push!(Value::Int(x));
                    pc += 1;
                }
                Insn::InvokeVirtualQ(..) | Insn::InvokeQ(_) if plain_calls => {
                    let target = match insn {
                        Insn::InvokeVirtualQ(slot, nargs) => {
                            let Some(&Value::Ref(Some(recv))) = len.checked_sub(nargs as usize).and_then(|i| v.get(i)) else { break };
                            let rc = self.heap.get(recv).class;
                            match self.class(rc).vtable.get(slot as usize) {
                                Some(&m) => m,
                                None => break,
                            }
                        }
                        Insn::InvokeQ(m) => {
                            let meth = self.method(m);
                            if meth.flags & ACC_STATIC == 0 {
                                let nargs = meth.n_args as usize;
                                let Some(&Value::Ref(Some(_))) = len.checked_sub(nargs).and_then(|i| v.get(i)) else { break };
                            }
                            m
                        }
                        _ => break,
                    };
                    let meth = self.method(target);
                    let MethodBody::Bytecode(callee) = &meth.body else { break };
                    let nargs = meth.n_args as usize;
                    let synced = meth.flags & ACC_SYNCHRONIZED != 0;
                    if (synced && meth.flags & ACC_STATIC != 0)
                        || len < sp_base + nargs
                        || t.frames.len() >= self.config.max_frames
                        || v[len - nargs..].iter().any(|x| x.is_wide())
                    {
                        break;
                    }
                    let callee = callee.clone();
                    // Synchronized instance methods (most library streams and collections):
                    // take the receiver's monitor here when it is free or already ours.
                    let sync = if synced {
                        let Value::Ref(Some(o)) = v[len - nargs] else { break };
                        if !monitor_try_enter(&mut self.heap.get_mut(o).lock, t.id) {
                            break;
                        }
                        Some(o)
                    } else {
                        None
                    };
                    callee.last_used.set(self.code_clock);
                    let new_base = len - nargs;
                    let locals_end = (new_base + callee.max_locals as usize).max(len);
                    v.resize(locals_end, Value::Top);
                    t.frames[fi].pc = (pc + 1) as u32;
                    t.frames.push(Frame {
                        method: target,
                        code: callee,
                        pc: 0,
                        base: new_base as u32,
                        sp_base: locals_end as u32,
                        is_clinit: false,
                        sync,
                    });
                    *budget -= 1;
                    n += 1;
                    continue 'frame;
                }
                Insn::MonitorEnter | Insn::MonitorExit => {
                    if len <= sp_base {
                        break;
                    }
                    let Value::Ref(Some(o)) = v[len - 1] else { break };
                    let lock = &mut self.heap.get_mut(o).lock;
                    let ok = if matches!(insn, Insn::MonitorEnter) {
                        monitor_try_enter(lock, t.id)
                    } else {
                        monitor_try_exit(lock, t.id)
                    };
                    if !ok {
                        break;
                    }
                    v.truncate(len - 1);
                    pc += 1;
                }
                Insn::Return | Insn::ReturnValue => {
                    let f = &t.frames[fi];
                    if f.is_clinit || fi <= stop_depth || !plain_calls {
                        break;
                    }
                    let rv = if matches!(insn, Insn::ReturnValue) {
                        if len <= sp_base {
                            break;
                        }
                        Some(v[len - 1])
                    } else {
                        None
                    };
                    if let Some(o) = f.sync {
                        if !monitor_try_exit(&mut self.heap.get_mut(o).lock, t.id) {
                            break;
                        }
                    }
                    v.truncate(base);
                    if let Some(x) = rv {
                        push!(x);
                    }
                    t.frames.pop();
                    *budget -= 1;
                    n += 1;
                    continue 'frame;
                }
                _ => break,
            }
            *budget -= 1;
            n += 1;
        }
        // Stopped inside this frame: save where.
        if pc != start_pc {
            t.frames[fi].pc = pc as u32;
        }
        return n;
        }
    }

    #[inline(always)]
    fn step(&mut self, t: &mut Thread) -> JResult<()> {
        let fi = t.frames.len() - 1;
        let (insn, ctx, at) = {
            let f = &mut t.frames[fi];
            let at = f.pc as usize;
            let Some(insn) = f.code.insns.get(at).map(Cell::get) else {
                return bad("fell off the end of the code");
            };
            f.pc += 1;
            (insn, f.method.class, at)
        };
        // Replace the instruction being run by its resolved form.
        macro_rules! quicken {
            ($q:expr) => {{
                t.frames[fi].code.insns[at].set($q);
            }};
        }
        macro_rules! jump {
            ($target:expr) => {{
                t.frames[fi].pc = $target;
            }};
        }
        macro_rules! local_index {
            ($i:expr) => {{
                let f = &t.frames[fi];
                let idx = f.base as usize + $i as usize;
                if idx >= f.sp_base as usize {
                    return bad("local variable index out of range");
                }
                idx
            }};
        }
        macro_rules! null_check {
            ($r:expr) => {
                match $r {
                    Some(o) => o,
                    None => return Err(self.npe()),
                }
            };
        }
        match insn {
            Insn::Nop => {}
            Insn::AconstNull => t.push(Value::NULL),
            Insn::Iconst(v) => t.push(Value::Int(v)),
            Insn::Lconst(v) => t.push(Value::Long(v as i64)),
            Insn::Fconst(v) => t.push(Value::Float(v as f32)),
            Insn::Dconst(v) => t.push(Value::Double(v as f64)),
            Insn::Ldc(idx) | Insn::Ldc2(idx) => {
                let v = self.load_constant(ctx, idx)?;
                t.push(v);
            }
            Insn::Load(i) => {
                let idx = local_index!(i);
                let v = t.values[idx];
                t.push(v);
            }
            Insn::Load2(a, b) => {
                let (ia, ib) = (local_index!(a), local_index!(b));
                t.frames[fi].pc += 1;
                let (va, vb) = (t.values[ia], t.values[ib]);
                t.push(va);
                t.push(vb);
            }
            Insn::LoadField(a, idx) => {
                let ia = local_index!(a);
                // Point past the GetField first: an exception must be raised "at" it.
                t.frames[fi].pc += 1;
                let (slot, kind) = self.resolve_instance_field(ctx, idx)?;
                if let Ok(q) = u16::try_from(slot) {
                    quicken!(Insn::LoadFieldQ(a, q, kind));
                }
                let o = null_check!(t.values[ia].as_ref()?);
                match &self.heap.get(o).kind {
                    ObjKind::Fields(f) => match crate::heap::read_field(f, slot, kind) {
                        Some(v) => t.push(v),
                        None => return bad("getfield on an object without that field"),
                    },
                    _ => return bad("getfield on an object without that field"),
                }
            }
            Insn::Store(i) => {
                let v = t.pop()?;
                let idx = local_index!(i);
                t.values[idx] = v;
                if v.is_wide() {
                    let idx2 = local_index!(i as usize + 1);
                    t.values[idx2] = Value::Top;
                }
            }
            Insn::ArrLoad(ty) => {
                let i = t.pop_i()?;
                let arr = null_check!(t.pop_r()?);
                let v = match (&self.heap.get(arr).kind, ty) {
                    (ObjKind::ArrI(a), ArrTy::Int) => a.get(i as usize).map(|&x| Value::Int(x)),
                    (ObjKind::ArrB(a), ArrTy::Byte | ArrTy::Bool) => a.get(i as usize).map(|&x| Value::Int(x as i32)),
                    (ObjKind::ArrC(a), ArrTy::Char) => a.get(i as usize).map(|&x| Value::Int(x as i32)),
                    (ObjKind::ArrS(a), ArrTy::Short) => a.get(i as usize).map(|&x| Value::Int(x as i32)),
                    (ObjKind::ArrJ(a), ArrTy::Long) => a.get(i as usize).map(|&x| Value::Long(x)),
                    (ObjKind::ArrF(a), ArrTy::Float) => a.get(i as usize).map(|&x| Value::Float(x)),
                    (ObjKind::ArrD(a), ArrTy::Double) => a.get(i as usize).map(|&x| Value::Double(x)),
                    (ObjKind::ArrRef(a), ArrTy::Ref) => a.get(i as usize).map(|&x| Value::Ref(x)),
                    _ => return bad(format!("array load {ty:?} on wrong array type")),
                };
                match v {
                    Some(v) if i >= 0 => t.push(v),
                    _ => return Err(self.aioobe(i)),
                }
            }
            Insn::ArrStore(ty) => {
                let v = t.pop()?;
                let i = t.pop_i()?;
                let arr = null_check!(t.pop_r()?);
                if ty == ArrTy::Ref {
                    if let Value::Ref(Some(o)) = v {
                        let ac = self.heap.get(arr).class;
                        if let Some(ArrayElem::Ref(ec)) = self.class(ac).array_elem {
                            let oc = self.heap.get(o).class;
                            if !self.is_assignable(oc, ec) {
                                let n = self.class(oc).name.replace('/', ".");
                                return Err(self.throw("java/lang/ArrayStoreException", Some(&n)));
                            }
                        }
                    }
                }
                let ok = {
                    let kind = &mut self.heap.get_mut(arr).kind;
                    let iu = i as usize;
                    macro_rules! st {
                        ($a:expr, $x:expr) => {
                            if i >= 0 && iu < $a.len() {
                                $a[iu] = $x;
                                true
                            } else {
                                false
                            }
                        };
                    }
                    match (kind, ty) {
                        (ObjKind::ArrI(a), ArrTy::Int) => st!(a, v.as_int()?),
                        (ObjKind::ArrB(a), ArrTy::Byte | ArrTy::Bool) => st!(a, v.as_int()? as i8),
                        (ObjKind::ArrC(a), ArrTy::Char) => st!(a, v.as_int()? as u16),
                        (ObjKind::ArrS(a), ArrTy::Short) => st!(a, v.as_int()? as i16),
                        (ObjKind::ArrJ(a), ArrTy::Long) => st!(a, v.as_long()?),
                        (ObjKind::ArrF(a), ArrTy::Float) => st!(a, v.as_float()?),
                        (ObjKind::ArrD(a), ArrTy::Double) => st!(a, v.as_double()?),
                        (ObjKind::ArrRef(a), ArrTy::Ref) => st!(a, v.as_ref()?),
                        _ => return bad(format!("array store {ty:?} on wrong array type")),
                    }
                };
                if !ok {
                    return Err(self.aioobe(i));
                }
            }
            Insn::Pop => {
                t.pop()?;
            }
            Insn::Pop2 => {
                if !t.pop()?.is_wide() {
                    t.pop()?;
                }
            }
            Insn::Dup => {
                let v = t.peek(0)?;
                t.push(v);
            }
            Insn::DupX1 => {
                let v1 = t.pop()?;
                let v2 = t.pop()?;
                t.push(v1);
                t.push(v2);
                t.push(v1);
            }
            Insn::DupX2 => {
                let v1 = t.pop()?;
                let v2 = t.pop()?;
                if v2.is_wide() {
                    t.push(v1);
                    t.push(v2);
                    t.push(v1);
                } else {
                    let v3 = t.pop()?;
                    t.push(v1);
                    t.push(v3);
                    t.push(v2);
                    t.push(v1);
                }
            }
            Insn::Dup2 => {
                let v1 = t.peek(0)?;
                if v1.is_wide() {
                    t.push(v1);
                } else {
                    let v2 = t.peek(1)?;
                    t.push(v2);
                    t.push(v1);
                }
            }
            Insn::Dup2X1 => {
                let v1 = t.pop()?;
                if v1.is_wide() {
                    let v2 = t.pop()?;
                    t.push(v1);
                    t.push(v2);
                    t.push(v1);
                } else {
                    let v2 = t.pop()?;
                    let v3 = t.pop()?;
                    t.push(v2);
                    t.push(v1);
                    t.push(v3);
                    t.push(v2);
                    t.push(v1);
                }
            }
            Insn::Dup2X2 => {
                let v1 = t.pop()?;
                if v1.is_wide() {
                    let v2 = t.pop()?;
                    if v2.is_wide() {
                        t.push(v1);
                        t.push(v2);
                        t.push(v1);
                    } else {
                        let v3 = t.pop()?;
                        t.push(v1);
                        t.push(v3);
                        t.push(v2);
                        t.push(v1);
                    }
                } else {
                    let v2 = t.pop()?;
                    let v3 = t.pop()?;
                    if v3.is_wide() {
                        t.push(v2);
                        t.push(v1);
                        t.push(v3);
                        t.push(v2);
                        t.push(v1);
                    } else {
                        let v4 = t.pop()?;
                        t.push(v2);
                        t.push(v1);
                        t.push(v4);
                        t.push(v3);
                        t.push(v2);
                        t.push(v1);
                    }
                }
            }
            Insn::Swap => {
                let v1 = t.pop()?;
                let v2 = t.pop()?;
                t.push(v1);
                t.push(v2);
            }
            Insn::IBin(op) => {
                let b = t.pop_i()?;
                let a = t.pop_i()?;
                let r = match op {
                    IOp::Add => a.wrapping_add(b),
                    IOp::Sub => a.wrapping_sub(b),
                    IOp::Mul => a.wrapping_mul(b),
                    IOp::Div | IOp::Rem if b == 0 => {
                        return Err(self.throw("java/lang/ArithmeticException", Some("/ by zero")))
                    }
                    IOp::Div => a.wrapping_div(b),
                    IOp::Rem => a.wrapping_rem(b),
                    IOp::Shl => a.wrapping_shl(b as u32),
                    IOp::Shr => a.wrapping_shr(b as u32),
                    IOp::Ushr => ((a as u32).wrapping_shr(b as u32)) as i32,
                    IOp::And => a & b,
                    IOp::Or => a | b,
                    IOp::Xor => a ^ b,
                };
                t.push(Value::Int(r));
            }
            Insn::LBin(op) => {
                let r = match op {
                    IOp::Shl | IOp::Shr | IOp::Ushr => {
                        let s = t.pop_i()? as u32;
                        let a = t.pop_l()?;
                        match op {
                            IOp::Shl => a.wrapping_shl(s),
                            IOp::Shr => a.wrapping_shr(s),
                            _ => ((a as u64).wrapping_shr(s)) as i64,
                        }
                    }
                    _ => {
                        let b = t.pop_l()?;
                        let a = t.pop_l()?;
                        match op {
                            IOp::Add => a.wrapping_add(b),
                            IOp::Sub => a.wrapping_sub(b),
                            IOp::Mul => a.wrapping_mul(b),
                            IOp::Div | IOp::Rem if b == 0 => {
                                return Err(self.throw("java/lang/ArithmeticException", Some("/ by zero")))
                            }
                            IOp::Div => a.wrapping_div(b),
                            IOp::Rem => a.wrapping_rem(b),
                            IOp::And => a & b,
                            IOp::Or => a | b,
                            _ => a ^ b,
                        }
                    }
                };
                t.push(Value::Long(r));
            }
            Insn::FBin(op) => {
                let b = t.pop_f()?;
                let a = t.pop_f()?;
                t.push(Value::Float(match op {
                    FOp::Add => a + b,
                    FOp::Sub => a - b,
                    FOp::Mul => a * b,
                    FOp::Div => a / b,
                    FOp::Rem => a % b,
                }));
            }
            Insn::DBin(op) => {
                let b = t.pop_d()?;
                let a = t.pop_d()?;
                t.push(Value::Double(match op {
                    FOp::Add => a + b,
                    FOp::Sub => a - b,
                    FOp::Mul => a * b,
                    FOp::Div => a / b,
                    FOp::Rem => a % b,
                }));
            }
            Insn::INeg => {
                let a = t.pop_i()?;
                t.push(Value::Int(a.wrapping_neg()));
            }
            Insn::LNeg => {
                let a = t.pop_l()?;
                t.push(Value::Long(a.wrapping_neg()));
            }
            Insn::FNeg => {
                let a = t.pop_f()?;
                t.push(Value::Float(-a));
            }
            Insn::DNeg => {
                let a = t.pop_d()?;
                t.push(Value::Double(-a));
            }
            Insn::Iinc(i, d) => {
                let idx = local_index!(i);
                let v = t.values[idx].as_int()?;
                t.values[idx] = Value::Int(v.wrapping_add(d as i32));
            }
            Insn::Conv(c) => {
                let v = t.pop()?;
                t.push(match c {
                    Conv::I2L => Value::Long(v.as_int()? as i64),
                    Conv::I2F => Value::Float(v.as_int()? as f32),
                    Conv::I2D => Value::Double(v.as_int()? as f64),
                    Conv::L2I => Value::Int(v.as_long()? as i32),
                    Conv::L2F => Value::Float(v.as_long()? as f32),
                    Conv::L2D => Value::Double(v.as_long()? as f64),
                    Conv::F2I => Value::Int(v.as_float()? as i32),
                    Conv::F2L => Value::Long(v.as_float()? as i64),
                    Conv::F2D => Value::Double(v.as_float()? as f64),
                    Conv::D2I => Value::Int(v.as_double()? as i32),
                    Conv::D2L => Value::Long(v.as_double()? as i64),
                    Conv::D2F => Value::Float(v.as_double()? as f32),
                    Conv::I2B => Value::Int(v.as_int()? as i8 as i32),
                    Conv::I2C => Value::Int(v.as_int()? as u16 as i32),
                    Conv::I2S => Value::Int(v.as_int()? as i16 as i32),
                });
            }
            Insn::Lcmp => {
                let b = t.pop_l()?;
                let a = t.pop_l()?;
                t.push(Value::Int((a > b) as i32 - (a < b) as i32));
            }
            Insn::Fcmp(g) => {
                let b = t.pop_f()?;
                let a = t.pop_f()?;
                let r = if a.is_nan() || b.is_nan() { if g { 1 } else { -1 } } else { (a > b) as i32 - (a < b) as i32 };
                t.push(Value::Int(r));
            }
            Insn::Dcmp(g) => {
                let b = t.pop_d()?;
                let a = t.pop_d()?;
                let r = if a.is_nan() || b.is_nan() { if g { 1 } else { -1 } } else { (a > b) as i32 - (a < b) as i32 };
                t.push(Value::Int(r));
            }
            Insn::If(c, target) => {
                if cond(c, t.pop_i()?) {
                    jump!(target);
                }
            }
            Insn::IfICmp(c, target) => {
                let b = t.pop_i()?;
                let a = t.pop_i()?;
                if cond(c, (a > b) as i32 - (a < b) as i32) {
                    jump!(target);
                }
            }
            Insn::IfACmp(eq, target) => {
                let b = t.pop_r()?;
                let a = t.pop_r()?;
                if (a == b) == eq {
                    jump!(target);
                }
            }
            Insn::IfNull(is_null, target) => {
                if t.pop_r()?.is_none() == is_null {
                    jump!(target);
                }
            }
            Insn::Goto(target) => jump!(target),
            Insn::Jsr(target) => {
                let ret = t.frames[fi].pc;
                t.push(Value::RetAddr(ret));
                jump!(target);
            }
            Insn::Ret(i) => {
                let idx = local_index!(i);
                match t.values[idx] {
                    Value::RetAddr(a) => jump!(a),
                    _ => return bad("ret on a non-address local"),
                }
            }
            Insn::TableSwitch(s) | Insn::LookupSwitch(s) => {
                let key = t.pop_i()?;
                let target = match t.frames[fi].code.switches.get(s as usize) {
                    Some(Switch::Table { low, default, targets }) => {
                        let off = key as i64 - *low as i64;
                        if off >= 0 && (off as usize) < targets.len() {
                            targets[off as usize]
                        } else {
                            *default
                        }
                    }
                    Some(Switch::Lookup { default, pairs }) => {
                        match pairs.binary_search_by_key(&key, |p| p.0) {
                            Ok(i) => pairs[i].1,
                            Err(_) => pairs.iter().find(|p| p.0 == key).map(|p| p.1).unwrap_or(*default),
                        }
                    }
                    None => return bad("bad switch index"),
                };
                jump!(target);
            }
            Insn::Return | Insn::ReturnValue => {
                let rv = if matches!(insn, Insn::ReturnValue) { Some(t.pop()?) } else { None };
                let f = t.frames.pop().expect("frame");
                t.values.truncate(f.base as usize);
                if let Some(v) = rv {
                    t.push(v);
                }
                if let Some(o) = f.sync {
                    self.monitor_exit(t, o)?;
                }
                if f.is_clinit {
                    self.class_mut(f.method.class).init = InitState::Done;
                }
            }
            Insn::GetStatic(idx) => {
                let (c, slot) = self.resolve_static_field(ctx, idx)?;
                if !self.ensure_init(t, c)? {
                    t.frames[fi].pc -= 1;
                    return Ok(());
                }
                if self.class(c).init == InitState::Done {
                    quicken!(Insn::GetStaticQ(c, slot));
                }
                let v = self.class(c).statics[slot as usize];
                t.push(v);
            }
            Insn::PutStatic(idx) => {
                let (c, slot) = self.resolve_static_field(ctx, idx)?;
                if !self.ensure_init(t, c)? {
                    t.frames[fi].pc -= 1;
                    return Ok(());
                }
                if self.class(c).init == InitState::Done {
                    quicken!(Insn::PutStaticQ(c, slot));
                }
                let v = t.pop()?;
                self.class_mut(c).statics[slot as usize] = v;
            }
            Insn::GetField(idx) => {
                let (slot, kind) = self.resolve_instance_field(ctx, idx)?;
                if let Ok(q) = u16::try_from(slot) {
                    quicken!(Insn::GetFieldQ(q, kind));
                }
                let o = null_check!(t.pop_r()?);
                match &self.heap.get(o).kind {
                    ObjKind::Fields(f) => match crate::heap::read_field(f, slot, kind) {
                        Some(v) => t.push(v),
                        None => return bad("getfield on an object without that field"),
                    },
                    _ => return bad("getfield on an object without that field"),
                }
            }
            Insn::PutField(idx) => {
                let (slot, _) = self.resolve_instance_field(ctx, idx)?;
                if let (Ok(q), true) = (u16::try_from(slot), self.config.watch_fields.is_empty()) {
                    quicken!(Insn::PutFieldQ(q));
                }
                let v = t.pop()?;
                let o = null_check!(t.pop_r()?);
                if !self.config.watch_fields.is_empty() {
                    self.watch_putfield(t, ctx, idx, o, slot, v);
                }
                let ok = match &mut self.heap.get_mut(o).kind {
                    ObjKind::Fields(f) => crate::heap::write_field(f, slot, v),
                    _ => false,
                };
                if !ok {
                    return bad("putfield on an object without that field");
                }
            }
            Insn::InvokeVirtual(idx) | Insn::InvokeInterface(idx) => {
                let r = self.resolve_virtual(ctx, idx)?;
                match r {
                    Resolved::Direct(m) => quicken!(Insn::InvokeQ(m)),
                    Resolved::Virtual(slot, n) => quicken!(Insn::InvokeVirtualQ(slot, n)),
                    Resolved::Intrinsic(k) => quicken!(Insn::InvokeIntrinsic(k)),
                    _ => {}
                }
                let m = match r {
                    Resolved::Direct(m) => {
                        let n = self.method(m).n_args as usize;
                        null_check!(t.peek(n - 1)?.as_ref()?);
                        m
                    }
                    Resolved::Virtual(slot, n) => {
                        let recv = null_check!(t.peek(n as usize - 1)?.as_ref()?);
                        let rc = self.heap.get(recv).class;
                        match self.class(rc).vtable.get(slot as usize) {
                            Some(&m) => m,
                            None => return bad("vtable slot out of range"),
                        }
                    }
                    Resolved::BySelector(sel, n) => {
                        let recv = null_check!(t.peek(n as usize - 1)?.as_ref()?);
                        let rc = self.heap.get(recv).class;
                        match self.find_virtual(rc, sel).or_else(|| self.find_method_in_hierarchy(rc, sel)) {
                            Some(m) => m,
                            None => {
                                let name = self.class(rc).name.replace('/', ".");
                                return Err(self.throw("java/lang/AbstractMethodError", Some(&name)));
                            }
                        }
                    }
                    Resolved::Intrinsic(k) => return self.intrinsic(t, k),
                    _ => return bad("bad virtual resolution"),
                };
                self.invoke(t, m)?;
            }
            Insn::InvokeSpecial(idx) => {
                let m = self.resolve_method(ctx, idx)?;
                quicken!(Insn::InvokeQ(m));
                let n = self.method(m).n_args as usize;
                null_check!(t.peek(n - 1)?.as_ref()?);
                self.invoke(t, m)?;
            }
            Insn::InvokeStatic(idx) => {
                let m = self.resolve_method(ctx, idx)?;
                if !self.ensure_init(t, m.class)? {
                    t.frames[fi].pc -= 1;
                    return Ok(());
                }
                if self.class(m.class).init == InitState::Done {
                    quicken!(Insn::InvokeQ(m));
                }
                self.invoke(t, m)?;
            }
            Insn::New(idx) => {
                let c = self.resolve_class(ctx, idx)?;
                if self.class(c).flags & (ACC_ABSTRACT | ACC_INTERFACE) != 0 {
                    let n = self.class(c).name.replace('/', ".");
                    return Err(self.throw("java/lang/InstantiationError", Some(&n)));
                }
                if !self.ensure_init(t, c)? {
                    t.frames[fi].pc -= 1;
                    return Ok(());
                }
                let o = self.alloc_instance(c);
                t.push(Value::Ref(Some(o)));
            }
            Insn::NewArray(ty) => {
                let n = t.pop_i()?;
                let o = self.new_prim_array(ty, n)?;
                t.push(Value::Ref(Some(o)));
            }
            Insn::ANewArray(idx) => {
                let ec = self.resolve_class(ctx, idx)?;
                let n = t.pop_i()?;
                if n < 0 {
                    return Err(self.throw("java/lang/NegativeArraySizeException", Some(&n.to_string())));
                }
                let ac = self.array_class_of(ec)?;
                let o = self.heap.alloc(ac, ObjKind::ArrRef(Thin::zeroed(n as usize)));
                t.push(Value::Ref(Some(o)));
            }
            Insn::MultiANewArray(idx, dims) => {
                let ac = self.resolve_class(ctx, idx)?;
                let mut counts = vec![0i32; dims as usize];
                for i in (0..dims as usize).rev() {
                    counts[i] = t.pop_i()?;
                }
                if counts.is_empty() {
                    return bad("multianewarray with zero dimensions");
                }
                let o = self.new_multi_array(ac, &counts)?;
                t.push(Value::Ref(Some(o)));
            }
            Insn::ArrayLength => {
                let o = null_check!(t.pop_r()?);
                let n = match &self.heap.get(o).kind {
                    ObjKind::ArrI(a) => a.len(),
                    ObjKind::ArrJ(a) => a.len(),
                    ObjKind::ArrF(a) => a.len(),
                    ObjKind::ArrD(a) => a.len(),
                    ObjKind::ArrB(a) => a.len(),
                    ObjKind::ArrC(a) => a.len(),
                    ObjKind::ArrS(a) => a.len(),
                    ObjKind::ArrRef(a) => a.len(),
                    _ => return bad("arraylength on a non-array"),
                };
                t.push(Value::Int(n as i32));
            }
            Insn::Athrow => {
                let o = null_check!(t.pop_r()?);
                return Err(Flow::Throw(o));
            }
            Insn::CheckCast(idx) => {
                if let Some(o) = t.peek(0)?.as_ref()? {
                    let c = self.resolve_class(ctx, idx)?;
                    let oc = self.heap.get(o).class;
                    if !self.is_assignable(oc, c) {
                        let msg = format!(
                            "{} cannot be cast to {}",
                            self.class(oc).name.replace('/', "."),
                            self.class(c).name.replace('/', ".")
                        );
                        return Err(self.throw("java/lang/ClassCastException", Some(&msg)));
                    }
                }
            }
            Insn::InstanceOf(idx) => {
                let r = match t.pop_r()? {
                    Some(o) => {
                        let c = self.resolve_class(ctx, idx)?;
                        let oc = self.heap.get(o).class;
                        self.is_assignable(oc, c) as i32
                    }
                    None => 0,
                };
                t.push(Value::Int(r));
            }
            Insn::GetFieldQ(slot, kind) => {
                let o = null_check!(t.pop_r()?);
                let v = self.field_value(o, slot, kind)?;
                t.push(v);
            }
            Insn::LoadFieldQ(a, slot, kind) => {
                let ia = local_index!(a);
                // Point past the GetField first: an exception must be raised "at" it.
                t.frames[fi].pc += 1;
                let o = null_check!(t.values[ia].as_ref()?);
                let v = self.field_value(o, slot, kind)?;
                t.push(v);
            }
            Insn::PutFieldQ(slot) => {
                let v = t.pop()?;
                let o = null_check!(t.pop_r()?);
                let ok = match &mut self.heap.get_mut(o).kind {
                    ObjKind::Fields(f) => crate::heap::write_field(f, slot as usize, v),
                    _ => false,
                };
                if !ok {
                    return bad("putfield on an object without that field");
                }
            }
            Insn::GetStaticQ(c, slot) => {
                let v = self.class(c).statics[slot as usize];
                t.push(v);
            }
            Insn::PutStaticQ(c, slot) => {
                let v = t.pop()?;
                self.class_mut(c).statics[slot as usize] = v;
            }
            Insn::InvokeVirtualQ(slot, n) => {
                let recv = null_check!(t.peek(n as usize - 1)?.as_ref()?);
                let rc = self.heap.get(recv).class;
                let m = match self.class(rc).vtable.get(slot as usize) {
                    Some(&m) => m,
                    None => return bad("vtable slot out of range"),
                };
                self.invoke(t, m)?;
            }
            Insn::InvokeQ(m) => {
                let meth = self.method(m);
                if meth.flags & ACC_STATIC == 0 {
                    let n = meth.n_args as usize;
                    null_check!(t.peek(n - 1)?.as_ref()?);
                }
                self.invoke(t, m)?;
            }
            Insn::InvokeIntrinsic(k) => self.intrinsic(t, k)?,
            Insn::IBinK(op, b) => {
                // Point past the IBin first: an exception must be raised "at" it.
                t.frames[fi].pc += 1;
                let a = t.pop_i()?;
                match ibin(op, a, b) {
                    Some(r) => t.push(Value::Int(r)),
                    None => return Err(self.throw("java/lang/ArithmeticException", Some("/ by zero"))),
                }
            }
            Insn::IfICmpK(c, b, target) => {
                let a = t.pop_i()?;
                let b = b as i32;
                if cond(c, (a > b) as i32 - (a < b) as i32) {
                    jump!(target);
                } else {
                    t.frames[fi].pc += 1;
                }
            }
            Insn::MonitorEnter => {
                let o = null_check!(t.pop_r()?);
                self.monitor_enter(t, o)?;
            }
            Insn::MonitorExit => {
                let o = null_check!(t.pop_r()?);
                self.monitor_exit(t, o)?;
            }
        }
        Ok(())
    }

    /// Value of an instance field (slot and kind resolved).
    #[inline(always)]
    fn field_value(&self, o: ObjId, slot: u16, kind: crate::heap::FKind) -> JResult<Value> {
        match &self.heap.get(o).kind {
            ObjKind::Fields(f) => match crate::heap::read_field(f, slot as usize, kind) {
                Some(v) => Ok(v),
                None => bad("getfield on an object without that field"),
            },
            _ => bad("getfield on an object without that field"),
        }
    }

    /// Run a String method inline (see `Intrinsic`).
    fn intrinsic(&mut self, t: &mut Thread, k: crate::class::Intrinsic) -> JResult<()> {
        match k {
            crate::class::Intrinsic::StrLength => {
                let Some(s) = t.pop_r()? else { return Err(self.npe()) };
                let n = match &self.heap.get(s).kind {
                    ObjKind::Str(js) => js.len(),
                    _ => return bad("String.length on a non-string"),
                };
                t.push(Value::Int(n as i32));
            }
            crate::class::Intrinsic::StrCharAt => {
                let i = t.pop_i()?;
                let Some(s) = t.pop_r()? else { return Err(self.npe()) };
                let c = match &self.heap.get(s).kind {
                    ObjKind::Str(js) if i >= 0 && (i as usize) < js.len() => js.at(i as usize),
                    ObjKind::Str(_) => return Err(crate::natives::string::sioobe(self, i)),
                    _ => return bad("String.charAt on a non-string"),
                };
                t.push(Value::Int(c as i32));
            }
        }
        Ok(())
    }

    fn wide_const(&self, ctx: ClassId, idx: u16) -> JResult<u64> {
        match crate::classfile::wide_at(&self.class(ctx).constants, idx) {
            Some(v) => Ok(v),
            None => bad(format!("bad long/double constant {idx}")),
        }
    }

    fn load_constant(&mut self, ctx: ClassId, idx: u16) -> JResult<Value> {
        if let Some(Resolved::String(o)) = self.class(ctx).resolved_at(idx) {
            return Ok(Value::Ref(Some(*o)));
        }
        let c = self.class(ctx).constants.get(idx as usize).cloned();
        Ok(match c {
            Some(Constant::Integer(i)) => Value::Int(i),
            Some(Constant::Float(f)) => Value::Float(f),
            Some(Constant::Long(_)) => Value::Long(self.wide_const(ctx, idx)? as i64),
            Some(Constant::Double(_)) => Value::Double(f64::from_bits(self.wide_const(ctx, idx)?)),
            Some(Constant::String { utf8, .. }) => {
                let s = self.class(ctx).utf8(utf8)?.to_owned();
                let o = self.intern(JStr::from_str(&s));
                *self.class_mut(ctx).resolved_mut(idx) = Resolved::String(o);
                Value::Ref(Some(o))
            }
            Some(Constant::Class { .. }) => {
                let c = self.resolve_class(ctx, idx)?;
                Value::Ref(Some(self.class_object(c)))
            }
            _ => return bad(format!("ldc of unsupported constant {idx}")),
        })
    }
}
