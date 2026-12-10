//! Values on the operand stack, in local variables and in fields.

use std::num::NonZeroU32;

/// Handle to a heap object. Index + 1 into the heap arena, so `Option<ObjId>` is 4 bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ObjId(pub(crate) NonZeroU32);

impl ObjId {
    #[inline]
    pub(crate) fn index(self) -> usize {
        self.0.get() as usize - 1
    }
    #[inline]
    pub(crate) fn from_index(i: usize) -> ObjId {
        ObjId(NonZeroU32::new(i as u32 + 1).expect("heap index overflow"))
    }
    /// Stable identity number (used for identityHashCode).
    pub fn raw(self) -> u32 {
        self.0.get()
    }
}

/// A nullable reference.
pub type Ref = Option<ObjId>;

/// A typed JVM value. Long and double take one entry on the operand stack;
/// in local variables they are followed by a `Top` filler slot, as in the JVM.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Value {
    #[default]
    Top,
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    Ref(Ref),
    RetAddr(u32),
}

impl Value {
    pub const NULL: Value = Value::Ref(None);

    #[inline]
    pub fn is_wide(&self) -> bool {
        matches!(self, Value::Long(_) | Value::Double(_))
    }

    /// Zero value for a field descriptor.
    pub fn default_for(desc: &str) -> Value {
        match desc.as_bytes().first() {
            Some(b'J') => Value::Long(0),
            Some(b'D') => Value::Double(0.0),
            Some(b'F') => Value::Float(0.0),
            Some(b'L') | Some(b'[') => Value::NULL,
            _ => Value::Int(0),
        }
    }
}

/// Errors that stop the VM (as opposed to Java exceptions, which the game can catch).
#[derive(Debug, Clone, PartialEq)]
pub enum VmError {
    ClassFormat(String),
    ClassNotFound(String),
    Link(String),
    /// Bytecode does something the (non-verifying) interpreter cannot accept.
    BadCode(String),
    Unsupported(String),
    Jar(String),
}

impl std::fmt::Display for VmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VmError::ClassFormat(s) => write!(f, "class format error: {s}"),
            VmError::ClassNotFound(s) => write!(f, "class not found: {s}"),
            VmError::Link(s) => write!(f, "link error: {s}"),
            VmError::BadCode(s) => write!(f, "bad bytecode: {s}"),
            VmError::Unsupported(s) => write!(f, "unsupported: {s}"),
            VmError::Jar(s) => write!(f, "jar error: {s}"),
        }
    }
}

impl std::error::Error for VmError {}

/// Non-local control flow inside the interpreter.
#[derive(Debug)]
pub(crate) enum Flow {
    /// A Java exception object is being thrown.
    Throw(ObjId),
    /// A fatal VM error.
    Error(VmError),
    /// The current thread blocked, slept, yielded or exited: its instruction is complete and the
    /// scheduler must switch threads. Never produced inside a native callback (`Vm::nest > 0`).
    Yield,
}

impl From<VmError> for Flow {
    fn from(e: VmError) -> Self {
        Flow::Error(e)
    }
}

pub(crate) type JResult<T> = Result<T, Flow>;

pub(crate) fn bad<T>(msg: impl Into<String>) -> JResult<T> {
    Err(Flow::Error(VmError::BadCode(msg.into())))
}

macro_rules! accessor {
    ($name:ident, $variant:ident, $t:ty, $what:literal) => {
        impl Value {
            #[inline]
            pub(crate) fn $name(self) -> JResult<$t> {
                match self {
                    Value::$variant(v) => Ok(v),
                    other => bad(format!(concat!("expected ", $what, ", got {:?}"), other)),
                }
            }
        }
    };
}
accessor!(as_int, Int, i32, "int");
accessor!(as_long, Long, i64, "long");
accessor!(as_float, Float, f32, "float");
accessor!(as_double, Double, f64, "double");
accessor!(as_ref, Ref, Ref, "reference");
