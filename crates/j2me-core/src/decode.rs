//! Pre-decoding: bytecode is translated once into a compact internal instruction list.
//! Branch targets become instruction indices; the original bytecode is dropped afterwards.

use crate::class::{ClassId, Intrinsic, MethodId};
use crate::heap::FKind;
use crate::classfile::CodeAttr;
use crate::value::VmError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IOp { Add, Sub, Mul, Div, Rem, Shl, Shr, Ushr, And, Or, Xor }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FOp { Add, Sub, Mul, Div, Rem }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cond { Eq, Ne, Lt, Ge, Gt, Le }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArrTy { Int, Long, Float, Double, Ref, Byte, Bool, Char, Short }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conv { I2L, I2F, I2D, L2I, L2F, L2D, F2I, F2L, F2D, D2I, D2L, D2F, I2B, I2C, I2S }

#[derive(Clone, Copy, Debug)]
pub enum Insn {
    Nop,
    AconstNull,
    Iconst(i32),
    Lconst(i32),
    Fconst(i32),
    Dconst(i32),
    Ldc(u16),
    Ldc2(u16),
    Load(u16),
    Store(u16),
    ArrLoad(ArrTy),
    ArrStore(ArrTy),
    Pop,
    Pop2,
    Dup,
    DupX1,
    DupX2,
    Dup2,
    Dup2X1,
    Dup2X2,
    Swap,
    IBin(IOp),
    LBin(IOp),
    FBin(FOp),
    DBin(FOp),
    INeg,
    LNeg,
    FNeg,
    DNeg,
    Iinc(u16, i16),
    Conv(Conv),
    Lcmp,
    Fcmp(bool), // true = fcmpg
    Dcmp(bool),
    If(Cond, u32),
    IfICmp(Cond, u32),
    IfACmp(bool, u32), // true = eq
    IfNull(bool, u32), // true = ifnull
    Goto(u32),
    Jsr(u32),
    Ret(u16),
    TableSwitch(u16),
    LookupSwitch(u16),
    Return,
    ReturnValue,
    GetStatic(u16),
    PutStatic(u16),
    GetField(u16),
    PutField(u16),
    InvokeVirtual(u16),
    InvokeSpecial(u16),
    InvokeStatic(u16),
    InvokeInterface(u16),
    New(u16),
    NewArray(ArrTy),
    ANewArray(u16),
    ArrayLength,
    Athrow,
    CheckCast(u16),
    InstanceOf(u16),
    MonitorEnter,
    MonitorExit,
    MultiANewArray(u16, u8),
    // Superinstructions: an instruction fused with the one after it (see `fuse`). The second
    // instruction stays in place, so branches to it still work; the fused one skips it.
    /// `Load(a); Load(b)`
    Load2(u16, u16),
    /// `Load(a); GetField(idx)`
    LoadField(u16, u16),
    /// `Iconst(k); IBin(op)`
    IBinK(IOp, i32),
    /// `Iconst(k); IfICmp(cond, target)` with a small k
    IfICmpK(Cond, i16, u32),
    // Quickened forms: the interpreter writes them over the instruction above once it has
    // been resolved, so later runs skip the constant pool. Same length and position.
    /// GetField: slot, kind
    GetFieldQ(u16, FKind),
    /// LoadField: local, slot, kind (still skips the GetField after it)
    LoadFieldQ(u16, u16, FKind),
    /// PutField: slot
    PutFieldQ(u16),
    /// GetStatic of an initialized class: declaring class, slot
    GetStaticQ(ClassId, u16),
    /// PutStatic of an initialized class: declaring class, slot
    PutStaticQ(ClassId, u16),
    /// InvokeVirtual/InvokeInterface through the vtable: slot, argument count with `this`
    InvokeVirtualQ(u16, u16),
    /// A call with a fixed target: invokespecial, a final/private virtual method, or a static
    /// method of an initialized class
    InvokeQ(MethodId),
    /// A String method run inline
    InvokeIntrinsic(Intrinsic),
}

#[derive(Debug, Clone)]
pub enum Switch {
    Table { low: i32, default: u32, targets: Box<[u32]> },
    Lookup { default: u32, pairs: Box<[(i32, u32)]> },
}

impl Switch {
    pub fn entries(&self) -> usize {
        match self {
            Switch::Table { targets, .. } => targets.len(),
            Switch::Lookup { pairs, .. } => pairs.len(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Handler {
    pub start: u32,
    pub end: u32,
    pub handler: u32,
    pub catch_type: u16,
}

#[derive(Debug)]
pub struct Code {
    /// Virtual second of the last call (see Vm::evict_cold_code).
    pub last_used: std::cell::Cell<u32>,
    pub max_locals: u16,
    #[allow(dead_code)] // for a future stack-depth check
    pub max_stack: u16,
    /// Cells: calls write quickened forms in place (see `Insn::GetFieldQ`).
    pub insns: Box<[std::cell::Cell<Insn>]>,
    pub handlers: Box<[Handler]>,
    pub switches: Box<[Switch]>,
}

/// Empty code, standing in for a frame's code until it is decoded (save states).
pub(crate) fn placeholder() -> std::rc::Rc<Code> {
    std::rc::Rc::new(Code {
        last_used: std::cell::Cell::new(0),
        max_locals: 0,
        max_stack: 0,
        insns: Box::new([]),
        handlers: Box::new([]),
        switches: Box::new([]),
    })
}

fn bad<T>(msg: String) -> Result<T, VmError> {
    Err(VmError::BadCode(msg))
}

struct Rd<'a> {
    c: &'a [u8],
    p: usize,
}

impl Rd<'_> {
    fn u8(&mut self) -> Result<u8, VmError> {
        let v = *self.c.get(self.p).ok_or_else(|| VmError::BadCode("truncated bytecode".into()))?;
        self.p += 1;
        Ok(v)
    }
    fn i8(&mut self) -> Result<i8, VmError> {
        Ok(self.u8()? as i8)
    }
    fn u16(&mut self) -> Result<u16, VmError> {
        Ok(((self.u8()? as u16) << 8) | self.u8()? as u16)
    }
    fn i16(&mut self) -> Result<i16, VmError> {
        Ok(self.u16()? as i16)
    }
    fn i32(&mut self) -> Result<i32, VmError> {
        Ok(((self.u16()? as u32) << 16 | self.u16()? as u32) as i32)
    }
}

pub fn decode(attr: &CodeAttr) -> Result<Code, VmError> {
    let c = &attr.code;
    let mut insns: Vec<Insn> = Vec::with_capacity(c.len() / 2);
    let mut switches: Vec<Switch> = Vec::new();
    // byte offset -> instruction index (u32::MAX = not an instruction start)
    let mut index_of = vec![u32::MAX; c.len() + 1];
    let mut r = Rd { c, p: 0 };

    // Pass 1: decode with branch targets as absolute byte offsets.
    while r.p < c.len() {
        let at = r.p;
        index_of[at] = insns.len() as u32;
        let op = r.u8()?;
        let target = |off: i32| -> Result<u32, VmError> {
            let t = at as i64 + off as i64;
            if t < 0 || t as usize >= c.len() {
                return bad(format!("branch target {t} out of range"));
            }
            Ok(t as u32)
        };
        use ArrTy as A;
        use Insn::*;
        let insn = match op {
            0 => Nop,
            1 => AconstNull,
            2..=8 => Iconst(op as i32 - 3),
            9 | 10 => Lconst(op as i32 - 9),
            11..=13 => Fconst(op as i32 - 11),
            14 | 15 => Dconst(op as i32 - 14),
            16 => Iconst(r.i8()? as i32),
            17 => Iconst(r.i16()? as i32),
            18 => Ldc(r.u8()? as u16),
            19 => Ldc(r.u16()?),
            20 => Ldc2(r.u16()?),
            21..=25 => Load(r.u8()? as u16),
            26..=45 => Load(((op - 26) % 4) as u16),
            46 => ArrLoad(A::Int),
            47 => ArrLoad(A::Long),
            48 => ArrLoad(A::Float),
            49 => ArrLoad(A::Double),
            50 => ArrLoad(A::Ref),
            51 => ArrLoad(A::Byte),
            52 => ArrLoad(A::Char),
            53 => ArrLoad(A::Short),
            54..=58 => Store(r.u8()? as u16),
            59..=78 => Store(((op - 59) % 4) as u16),
            79 => ArrStore(A::Int),
            80 => ArrStore(A::Long),
            81 => ArrStore(A::Float),
            82 => ArrStore(A::Double),
            83 => ArrStore(A::Ref),
            84 => ArrStore(A::Byte),
            85 => ArrStore(A::Char),
            86 => ArrStore(A::Short),
            87 => Pop,
            88 => Pop2,
            89 => Dup,
            90 => DupX1,
            91 => DupX2,
            92 => Dup2,
            93 => Dup2X1,
            94 => Dup2X2,
            95 => Swap,
            96..=115 => {
                let k = (op - 96) / 4;
                let fop = [FOp::Add, FOp::Sub, FOp::Mul, FOp::Div, FOp::Rem][k as usize];
                let iop = [IOp::Add, IOp::Sub, IOp::Mul, IOp::Div, IOp::Rem][k as usize];
                match (op - 96) % 4 {
                    0 => IBin(iop),
                    1 => LBin(iop),
                    2 => FBin(fop),
                    _ => DBin(fop),
                }
            }
            116 => INeg,
            117 => LNeg,
            118 => FNeg,
            119 => DNeg,
            120 => IBin(IOp::Shl),
            121 => LBin(IOp::Shl),
            122 => IBin(IOp::Shr),
            123 => LBin(IOp::Shr),
            124 => IBin(IOp::Ushr),
            125 => LBin(IOp::Ushr),
            126 => IBin(IOp::And),
            127 => LBin(IOp::And),
            128 => IBin(IOp::Or),
            129 => LBin(IOp::Or),
            130 => IBin(IOp::Xor),
            131 => LBin(IOp::Xor),
            132 => Iinc(r.u8()? as u16, r.i8()? as i16),
            133..=147 => {
                use self::Conv as C;
                Insn::Conv(
                    [
                        C::I2L, C::I2F, C::I2D, C::L2I, C::L2F, C::L2D, C::F2I, C::F2L, C::F2D,
                        C::D2I, C::D2L, C::D2F, C::I2B, C::I2C, C::I2S,
                    ][(op - 133) as usize],
                )
            }
            148 => Lcmp,
            149 => Fcmp(false),
            150 => Fcmp(true),
            151 => Dcmp(false),
            152 => Dcmp(true),
            153..=158 => If(cond(op - 153), target(r.i16()? as i32)?),
            159..=164 => IfICmp(cond(op - 159), target(r.i16()? as i32)?),
            165 => IfACmp(true, target(r.i16()? as i32)?),
            166 => IfACmp(false, target(r.i16()? as i32)?),
            167 => Goto(target(r.i16()? as i32)?),
            168 => Jsr(target(r.i16()? as i32)?),
            169 => Ret(r.u8()? as u16),
            170 | 171 => {
                r.p = (at + 4) & !3;
                let default = target(r.i32()?)?;
                if op == 170 {
                    let low = r.i32()?;
                    let high = r.i32()?;
                    if high < low || (high as i64 - low as i64) > 65535 {
                        return bad("bad tableswitch range".into());
                    }
                    let mut targets = Vec::with_capacity((high - low + 1) as usize);
                    for _ in low..=high {
                        targets.push(target(r.i32()?)?);
                    }
                    switches.push(Switch::Table { low, default, targets: targets.into() });
                } else {
                    let n = r.i32()?;
                    if !(0..=65535).contains(&n) {
                        return bad("bad lookupswitch size".into());
                    }
                    let mut pairs = Vec::with_capacity(n as usize);
                    for _ in 0..n {
                        let k = r.i32()?;
                        pairs.push((k, target(r.i32()?)?));
                    }
                    switches.push(Switch::Lookup { default, pairs: pairs.into() });
                }
                let idx = (switches.len() - 1) as u16;
                if op == 170 { TableSwitch(idx) } else { LookupSwitch(idx) }
            }
            172..=176 => ReturnValue,
            177 => Return,
            178 => GetStatic(r.u16()?),
            179 => PutStatic(r.u16()?),
            180 => GetField(r.u16()?),
            181 => PutField(r.u16()?),
            182 => InvokeVirtual(r.u16()?),
            183 => InvokeSpecial(r.u16()?),
            184 => InvokeStatic(r.u16()?),
            185 => {
                let i = r.u16()?;
                r.u8()?;
                r.u8()?;
                InvokeInterface(i)
            }
            187 => New(r.u16()?),
            188 => NewArray(match r.u8()? {
                4 => A::Bool,
                5 => A::Char,
                6 => A::Float,
                7 => A::Double,
                8 => A::Byte,
                9 => A::Short,
                10 => A::Int,
                11 => A::Long,
                t => return bad(format!("bad newarray type {t}")),
            }),
            189 => ANewArray(r.u16()?),
            190 => ArrayLength,
            191 => Athrow,
            192 => CheckCast(r.u16()?),
            193 => InstanceOf(r.u16()?),
            194 => MonitorEnter,
            195 => MonitorExit,
            196 => {
                let op2 = r.u8()?;
                match op2 {
                    21..=25 => Load(r.u16()?),
                    54..=58 => Store(r.u16()?),
                    132 => Iinc(r.u16()?, r.i16()?),
                    169 => Ret(r.u16()?),
                    _ => return bad(format!("bad wide opcode {op2}")),
                }
            }
            197 => MultiANewArray(r.u16()?, r.u8()?),
            198 => IfNull(true, target(r.i16()? as i32)?),
            199 => IfNull(false, target(r.i16()? as i32)?),
            200 => Goto(target(r.i32()?)?),
            201 => Jsr(target(r.i32()?)?),
            _ => return bad(format!("unsupported opcode {op} at {at}")),
        };
        insns.push(insn);
    }
    index_of[c.len()] = insns.len() as u32;

    // Pass 2: byte offsets -> instruction indices.
    let map = |off: u32| -> Result<u32, VmError> {
        match index_of.get(off as usize) {
            Some(&i) if i != u32::MAX => Ok(i),
            _ => bad(format!("branch into the middle of an instruction ({off})")),
        }
    };
    for insn in insns.iter_mut() {
        use Insn::*;
        match insn {
            If(_, t) | IfICmp(_, t) | IfACmp(_, t) | IfNull(_, t) | Goto(t) | Jsr(t) => *t = map(*t)?,
            _ => {}
        }
    }
    for s in switches.iter_mut() {
        match s {
            Switch::Table { default, targets, .. } => {
                *default = map(*default)?;
                for t in targets.iter_mut() {
                    *t = map(*t)?;
                }
            }
            Switch::Lookup { default, pairs } => {
                *default = map(*default)?;
                for (_, t) in pairs.iter_mut() {
                    *t = map(*t)?;
                }
            }
        }
    }
    let mut handlers = Vec::with_capacity(attr.handlers.len());
    for h in &attr.handlers {
        handlers.push(Handler {
            start: map(h.start as u32)?,
            end: map(h.end as u32)?,
            handler: map(h.handler as u32)?,
            catch_type: h.catch_type,
        });
    }

    fuse(&mut insns);
    insns.shrink_to_fit();
    Ok(Code {
        last_used: std::cell::Cell::new(0),
        max_locals: attr.max_locals,
        max_stack: attr.max_stack,
        insns: insns.into_iter().map(std::cell::Cell::new).collect(),
        handlers: handlers.into(),
        switches: switches.into(),
    })
}

/// Replace common instruction pairs by superinstructions (fewer dispatches in the interpreter).
fn fuse(insns: &mut [Insn]) {
    for i in 0..insns.len().saturating_sub(1) {
        insns[i] = match (insns[i], insns[i + 1]) {
            (Insn::Load(a), Insn::Load(b)) => Insn::Load2(a, b),
            (Insn::Load(a), Insn::GetField(f)) => Insn::LoadField(a, f),
            (Insn::Iconst(k), Insn::IBin(op)) => Insn::IBinK(op, k),
            (Insn::Iconst(k), Insn::IfICmp(c, target)) if i16::try_from(k).is_ok() => {
                Insn::IfICmpK(c, k as i16, target)
            }
            (x, _) => x,
        };
    }
}

fn cond(k: u8) -> Cond {
    [Cond::Eq, Cond::Ne, Cond::Lt, Cond::Ge, Cond::Gt, Cond::Le][k as usize]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn insn_is_small() {
        assert!(std::mem::size_of::<Insn>() <= 8);
    }
}
