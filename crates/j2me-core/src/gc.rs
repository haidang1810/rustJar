//! Mark-sweep garbage collector.
//!
//! It only runs from the scheduler between thread quanta, when every thread's state is stored in
//! `Vm::threads` and no native code holds object ids on the Rust stack. Roots: thread stacks and
//! their pending/blocking objects, class statics, Class objects, resolved string literals and
//! the intern table.

use crate::class::Resolved;
use crate::sched::TState;
use crate::value::{ObjId, Value};
use crate::Vm;

impl Vm {
    pub(crate) fn gc(&mut self) {
        let t0 = self.prof.is_some().then(std::time::Instant::now);
        self.gc_inner();
        if let (Some(t0), Some(p)) = (t0, self.prof.as_mut()) {
            p.gc_ns += t0.elapsed().as_nanos() as u64;
        }
    }

    fn gc_inner(&mut self) {
        let mut marks = vec![0u64; self.heap.capacity().div_ceil(64)];
        let mut stack: Vec<ObjId> = Vec::with_capacity(1024);

        let push_val = |v: &Value, stack: &mut Vec<ObjId>| {
            if let Value::Ref(Some(o)) = v {
                stack.push(*o);
            }
        };
        for t in &self.threads {
            for v in &t.values {
                push_val(v, &mut stack);
            }
            stack.extend(t.obj);
            stack.extend(t.pending);
            stack.extend(t.frames.iter().filter_map(|f| f.sync));
            match t.state {
                TState::Waiting { obj, .. } | TState::Blocked { obj, .. } => stack.push(obj),
                TState::Joining { target, .. } => stack.push(target),
                _ => {}
            }
        }
        for c in &self.classes {
            for v in c.statics.iter() {
                push_val(v, &mut stack);
            }
            stack.extend(c.class_obj);
            for r in c.resolved.iter() {
                if let Resolved::String(o) = r {
                    stack.push(*o);
                }
            }
        }
        stack.extend(self.interned.values().copied());

        while let Some(o) = stack.pop() {
            let i = o.index();
            let (w, b) = (i / 64, 1u64 << (i % 64));
            if marks[w] & b != 0 {
                continue;
            }
            marks[w] |= b;
            let classes = &self.classes;
            self.heap.children(o, &mut stack, |c| &classes[c.0 as usize].ref_slots);
        }

        self.heap.sweep(&marks);
        self.gc_count += 1;
        self.gc_requested = false;
        self.gc_live = self.heap.bytes;
        // Collect again after the heap grows by a fraction of what survived (at least gc_min_bytes
        // in total): GC is cheap here (well under 1 ms a collection), RAM is what we save.
        self.gc_next = self.config.gc_min_bytes.max(self.heap.bytes + self.heap.bytes / self.config.gc_growth_div.max(1));
    }
}
