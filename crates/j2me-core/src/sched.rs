//! Green threads: scheduler, monitors, wait/notify, sleep and join.
//!
//! All Java threads run on the host's single OS thread. A thread runs until its quantum is used
//! up or it blocks; blocking natives record the new state and return `Flow::Yield`, which makes
//! the interpreter loop return to the scheduler. Threads never switch inside a native-to-Java
//! callback (`Vm::nest > 0`).

use crate::interp::{Exec, Thread};
use crate::value::{Flow, JResult, ObjId, Value, VmError};
use crate::{Vm, Wake};

/// "Wait forever".
pub(crate) const NEVER: u64 = u64::MAX;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TState {
    Runnable,
    Sleeping { until: u64 },
    /// In `Object.wait`: the monitor was released and `count` must be restored on wake-up.
    Waiting { obj: ObjId, until: u64, count: u32 },
    /// Waiting to (re)acquire a monitor; the scheduler hands it over with `count`.
    Blocked { obj: ObjId, count: u32 },
    Joining { target: ObjId, until: u64 },
    /// The MIDP event thread, waiting for the event queue to fill.
    WaitEvent,
    /// Waiting for a socket: to finish connecting (`connect`) or to receive data.
    WaitIo { handle: i32, connect: bool },
}

const COUNT_MASK: u32 = 0xFFFF;

impl Vm {
    pub(crate) fn new_thread(&mut self, obj: Option<ObjId>) -> Thread {
        let id = self.next_tid;
        // Ids fit in the 16 owner bits of an object lock; 0 means "unowned".
        self.next_tid = if self.next_tid >= 0xFFFF { 1 } else { self.next_tid + 1 };
        Thread::new(id, obj)
    }

    // ---- monitors ----

    /// Acquire `o`'s monitor. If another thread owns it, the thread becomes Blocked and stops;
    /// the scheduler gives it the monitor before it runs again.
    pub(crate) fn monitor_enter(&mut self, t: &mut Thread, o: ObjId) -> JResult<()> {
        let tid = t.id;
        let lock = self.heap.get(o).lock;
        if lock == 0 {
            self.heap.get_mut(o).lock = (tid << 16) | 1;
        } else if lock >> 16 == tid {
            if lock & COUNT_MASK == COUNT_MASK {
                return Err(Flow::Error(VmError::Unsupported("monitor recursion too deep".into())));
            }
            self.heap.get_mut(o).lock = lock + 1;
        } else {
            if self.nest > 0 {
                return Err(Flow::Error(VmError::Unsupported(
                    "monitor contention inside a native callback".into(),
                )));
            }
            t.state = TState::Blocked { obj: o, count: 1 };
            return Err(Flow::Yield);
        }
        Ok(())
    }

    pub(crate) fn monitor_exit(&mut self, t: &Thread, o: ObjId) -> JResult<()> {
        let lock = self.heap.get(o).lock;
        if lock >> 16 != t.id || lock == 0 {
            return Err(self.throw("java/lang/IllegalMonitorStateException", None));
        }
        self.heap.get_mut(o).lock = if lock & COUNT_MASK == 1 { 0 } else { lock - 1 };
        Ok(())
    }

    fn check_owner(&mut self, t: &Thread, o: ObjId) -> JResult<u32> {
        let lock = self.heap.get(o).lock;
        if lock == 0 || lock >> 16 != t.id {
            return Err(self.throw("java/lang/IllegalMonitorStateException", Some("current thread not owner")));
        }
        Ok(lock & COUNT_MASK)
    }

    pub(crate) fn object_wait(&mut self, t: &mut Thread, o: ObjId, ms: i64) -> JResult<()> {
        let count = self.check_owner(t, o)?;
        if ms < 0 {
            return Err(self.throw("java/lang/IllegalArgumentException", Some("timeout value is negative")));
        }
        if t.interrupted {
            t.interrupted = false;
            return Err(self.throw("java/lang/InterruptedException", None));
        }
        if self.nest > 0 {
            return Err(Flow::Error(VmError::Unsupported("Object.wait inside a native callback".into())));
        }
        self.heap.get_mut(o).lock = 0;
        let until = if ms == 0 { NEVER } else { self.now_ms.saturating_add(ms as u64) };
        t.state = TState::Waiting { obj: o, until, count };
        Err(Flow::Yield)
    }

    pub(crate) fn object_notify(&mut self, t: &Thread, o: ObjId, all: bool) -> JResult<()> {
        self.check_owner(t, o)?;
        for th in self.threads.iter_mut() {
            if let TState::Waiting { obj, count, .. } = th.state {
                if obj == o {
                    th.state = TState::Blocked { obj, count };
                    if !all {
                        break;
                    }
                }
            }
        }
        Ok(())
    }

    // ---- sleeping, joining, interrupts ----

    pub(crate) fn thread_sleep(&mut self, t: &mut Thread, ms: i64) -> JResult<()> {
        if ms < 0 {
            return Err(self.throw("java/lang/IllegalArgumentException", Some("timeout value is negative")));
        }
        if t.interrupted {
            t.interrupted = false;
            return Err(self.throw("java/lang/InterruptedException", None));
        }
        if self.nest > 0 {
            return Ok(()); // cannot switch threads inside a callback; return at once
        }
        if ms > 0 {
            t.state = TState::Sleeping { until: self.now_ms.saturating_add(ms as u64) };
        }
        Err(Flow::Yield)
    }

    /// Give up the CPU (`Err(Flow::Yield)`), unless inside a callback.
    pub(crate) fn thread_yield(&mut self) -> JResult<()> {
        if self.nest == 0 {
            Err(Flow::Yield)
        } else {
            Ok(())
        }
    }

    pub(crate) fn is_thread_alive(&self, t: &Thread, obj: ObjId) -> bool {
        t.obj == Some(obj) || self.threads.iter().any(|x| x.obj == Some(obj))
    }

    pub(crate) fn thread_join(&mut self, t: &mut Thread, target: ObjId, ms: i64) -> JResult<()> {
        if t.interrupted {
            t.interrupted = false;
            return Err(self.throw("java/lang/InterruptedException", None));
        }
        if !self.is_thread_alive(t, target) || t.obj == Some(target) {
            return Ok(());
        }
        if self.nest > 0 {
            return Err(Flow::Error(VmError::Unsupported("Thread.join inside a native callback".into())));
        }
        let until = if ms == 0 { NEVER } else { self.now_ms.saturating_add(ms as u64) };
        t.state = TState::Joining { target, until };
        Err(Flow::Yield)
    }

    pub(crate) fn thread_interrupt(&mut self, t: &mut Thread, target: ObjId) -> JResult<()> {
        if t.obj == Some(target) {
            t.interrupted = true;
            return Ok(());
        }
        let Some(i) = self.threads.iter().position(|x| x.obj == Some(target)) else { return Ok(()) };
        let state = self.threads[i].state;
        let woken = match state {
            TState::Sleeping { .. } | TState::Joining { .. } => Some(TState::Runnable),
            TState::Waiting { obj, count, .. } => Some(TState::Blocked { obj, count }),
            _ => None,
        };
        match woken {
            Some(s) => {
                let ex = self.new_throwable("java/lang/InterruptedException", None).map_err(Flow::Error)?;
                let th = &mut self.threads[i];
                th.state = s;
                th.pending = Some(ex);
            }
            None => self.threads[i].interrupted = true,
        }
        Ok(())
    }

    /// `Thread.start()`: a new thread that runs `obj.run()`.
    pub(crate) fn thread_start(&mut self, obj: ObjId) -> JResult<()> {
        let class = self.heap.get(obj).class;
        let sel = self.selector("run", "()V");
        let Some(m) = self.find_virtual(class, sel) else {
            return Err(self.throw("java/lang/AbstractMethodError", Some("run")));
        };
        let mut nt = self.new_thread(Some(obj));
        nt.push(Value::Ref(Some(obj)));
        match self.invoke(&mut nt, m) {
            // Yield: a synchronized run() whose monitor is taken; the new thread starts Blocked.
            Ok(()) | Err(Flow::Yield) => {}
            Err(e) => return Err(e),
        }
        self.threads.push(nt);
        Ok(())
    }

    // ---- the scheduler ----

    /// Move threads whose condition is met back to Runnable.
    fn update_waits(&mut self) {
        let now = self.now_ms;
        for i in 0..self.threads.len() {
            let state = self.threads[i].state;
            let next = match state {
                TState::Runnable => continue,
                TState::WaitEvent if !self.events.is_empty() => TState::Runnable,
                TState::WaitIo { handle, connect } => {
                    let st = self.platform.net_status(handle);
                    let ready = if connect {
                        st != crate::NetStatus::Connecting
                    } else {
                        st != crate::NetStatus::Open || self.platform.net_available(handle) > 0
                    };
                    if ready {
                        TState::Runnable
                    } else {
                        continue;
                    }
                }
                TState::Sleeping { until } if until <= now => TState::Runnable,
                TState::Waiting { obj, until, count } if until <= now => TState::Blocked { obj, count },
                TState::Joining { target, until } => {
                    if until <= now || !self.threads.iter().any(|x| x.obj == Some(target)) {
                        TState::Runnable
                    } else {
                        continue;
                    }
                }
                other => other,
            };
            self.threads[i].state = next;
            if let TState::Blocked { obj, count } = next {
                let id = self.threads[i].id;
                let o = self.heap.get_mut(obj);
                if o.lock == 0 {
                    o.lock = (id << 16) | count;
                    self.threads[i].state = TState::Runnable;
                }
            }
        }
    }

    /// What to tell the host when no thread can run now.
    fn idle_wake(&self) -> Wake {
        if self.threads.is_empty() {
            return Wake::Exited;
        }
        let mut next = NEVER;
        for t in &self.threads {
            let until = match t.state {
                TState::Sleeping { until } => until,
                TState::Waiting { until, .. } => until,
                TState::Joining { until, .. } => until,
                _ => NEVER,
            };
            next = next.min(until);
        }
        if next == NEVER {
            Wake::OnInput
        } else {
            Wake::At(next)
        }
    }

    pub(crate) fn run_slice(&mut self) -> Result<Wake, VmError> {
        let mut budget = self.config.slice_insns;
        loop {
            if self.exited {
                self.threads.clear();
                return Ok(Wake::Exited);
            }
            if self.gc_requested || self.heap.bytes > self.gc_next {
                self.gc();
                let max = self.config.max_heap_bytes;
                if max > 0 && self.heap.bytes > max {
                    return Err(VmError::Unsupported(format!(
                        "the game uses {:.1} MB of live data, above the {:.1} MB limit",
                        self.heap.bytes as f64 / 1048576.0,
                        max as f64 / 1048576.0
                    )));
                }
            }
            self.update_waits();
            let n = self.threads.len();
            let Some(i) = (0..n).map(|k| (self.rr + k) % n.max(1)).find(|&i| self.threads[i].state == TState::Runnable)
            else {
                return Ok(self.idle_wake());
            };
            let mut t = self.threads.remove(i);
            let quantum = budget.min(self.config.quantum_insns);
            let mut left = quantum;
            let r = self.execute(&mut t, 0, &mut left);
            let used = quantum - left;
            budget -= used;
            self.insn_count += used;
            match r {
                Ok(Exec::Yield) => {
                    self.threads.insert(i, t);
                    self.rr = i + 1;
                }
                // A finished thread is dropped; monitors it held were released as its frames
                // returned or unwound.
                Ok(Exec::Done) => self.rr = i,
                Ok(Exec::Threw(ex)) => {
                    self.report_uncaught(&mut t, ex);
                    self.rr = i;
                }
                Err(e) => {
                    self.threads.insert(i, t);
                    return Err(e);
                }
            }
            if budget == 0 {
                return Ok(if self.exited { Wake::Exited } else { Wake::At(self.now_ms) });
            }
        }
    }
}
