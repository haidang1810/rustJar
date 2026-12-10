//! Class file parser. Bounds-checked: malformed input returns an error, never panics.

use crate::value::VmError;

pub const ACC_PUBLIC: u16 = 0x0001;
pub const ACC_PRIVATE: u16 = 0x0002;
pub const ACC_STATIC: u16 = 0x0008;
pub const ACC_FINAL: u16 = 0x0010;
pub const ACC_SYNCHRONIZED: u16 = 0x0020;
pub const ACC_NATIVE: u16 = 0x0100;
pub const ACC_INTERFACE: u16 = 0x0200;
pub const ACC_ABSTRACT: u16 = 0x0400;

/// A 64-bit constant stored as two words, so `Constant` stays 12 bytes.
#[derive(Debug, Clone, Copy)]
pub struct Wide(pub [u32; 2]);

impl Wide {
    pub fn i64(self) -> i64 {
        (((self.0[0] as u64) << 32) | self.0[1] as u64) as i64
    }
    pub fn f64(self) -> f64 {
        f64::from_bits(self.i64() as u64)
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Constant {
    /// Slot 0 and the slot after a long/double.
    Unusable,
    /// A string in the class's `strings` blob.
    Utf8 { off: u32, len: u32 },
    Integer(i32),
    Float(f32),
    Long(Wide),
    Double(Wide),
    Class(u16),
    String(u16),
    FieldRef { class: u16, nat: u16 },
    MethodRef { class: u16, nat: u16 },
    InterfaceMethodRef { class: u16, nat: u16 },
    NameAndType { name: u16, desc: u16 },
    /// Java 7+ constants; CLDC classes never use them.
    Other,
}

#[derive(Debug, Clone)]
pub struct ExceptionEntry {
    pub start: u16,
    pub end: u16,
    pub handler: u16,
    pub catch_type: u16,
}

#[derive(Debug, Clone)]
pub struct CodeAttr {
    pub max_stack: u16,
    pub max_locals: u16,
    pub code: Box<[u8]>,
    pub handlers: Box<[ExceptionEntry]>,
}

#[derive(Debug, Clone)]
pub struct FieldInfo {
    pub flags: u16,
    pub name: Box<str>,
    pub desc: Box<str>,
    /// Constant pool index of a ConstantValue attribute.
    pub const_value: Option<u16>,
}

#[derive(Debug, Clone)]
pub struct MethodInfo {
    pub flags: u16,
    pub name: Box<str>,
    pub desc: Box<str>,
    pub code: Option<CodeAttr>,
}

/// The text of Utf8 constant `i`.
pub fn utf8_at<'a>(constants: &[Constant], strings: &'a str, i: u16) -> Option<&'a str> {
    match constants.get(i as usize) {
        Some(Constant::Utf8 { off, len }) => strings.get(*off as usize..(*off + *len) as usize),
        _ => None,
    }
}

#[derive(Debug, Clone)]
pub struct ClassFile {
    pub constants: Vec<Constant>,
    /// All Utf8 constants, concatenated (one allocation instead of one per string).
    pub strings: String,
    pub flags: u16,
    pub this_class: Box<str>,
    pub super_class: Option<Box<str>>,
    pub interfaces: Vec<Box<str>>,
    pub fields: Vec<FieldInfo>,
    pub methods: Vec<MethodInfo>,
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

fn err<T>(msg: &str) -> Result<T, VmError> {
    Err(VmError::ClassFormat(msg.to_string()))
}

impl<'a> Reader<'a> {
    fn bytes(&mut self, n: usize) -> Result<&'a [u8], VmError> {
        let end = self.pos.checked_add(n).filter(|&e| e <= self.data.len());
        match end {
            Some(end) => {
                let s = &self.data[self.pos..end];
                self.pos = end;
                Ok(s)
            }
            None => err("unexpected end of class file"),
        }
    }
    fn u8(&mut self) -> Result<u8, VmError> {
        Ok(self.bytes(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, VmError> {
        let b = self.bytes(2)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }
    fn u32(&mut self) -> Result<u32, VmError> {
        let b = self.bytes(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }
}

/// Decode Java "modified UTF-8" into UTF-16 code units.
pub fn decode_mutf8(bytes: &[u8]) -> Vec<u16> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let a = bytes[i] as u16;
        if a & 0x80 == 0 {
            out.push(a);
            i += 1;
        } else if a & 0xE0 == 0xC0 && i + 1 < bytes.len() {
            let b = bytes[i + 1] as u16;
            out.push(((a & 0x1F) << 6) | (b & 0x3F));
            i += 2;
        } else if a & 0xF0 == 0xE0 && i + 2 < bytes.len() {
            let b = bytes[i + 1] as u16;
            let c = bytes[i + 2] as u16;
            out.push(((a & 0x0F) << 12) | ((b & 0x3F) << 6) | (c & 0x3F));
            i += 3;
        } else {
            out.push(0xFFFD);
            i += 1;
        }
    }
    out
}

impl ClassFile {
    pub fn parse(data: &[u8]) -> Result<ClassFile, VmError> {
        let mut r = Reader { data, pos: 0 };
        if r.u32()? != 0xCAFEBABE {
            return err("bad magic");
        }
        let _minor = r.u16()?;
        let _major = r.u16()?;

        let count = r.u16()? as usize;
        let mut constants = Vec::with_capacity(count);
        let mut strings = String::new();
        constants.push(Constant::Unusable);
        while constants.len() < count {
            let tag = r.u8()?;
            let c = match tag {
                1 => {
                    let len = r.u16()? as usize;
                    let units = decode_mutf8(r.bytes(len)?);
                    let off = strings.len() as u32;
                    strings.extend(char::decode_utf16(units).map(|c| c.unwrap_or('\u{FFFD}')));
                    Constant::Utf8 { off, len: strings.len() as u32 - off }
                }
                3 => Constant::Integer(r.u32()? as i32),
                4 => Constant::Float(f32::from_bits(r.u32()?)),
                5 => Constant::Long(Wide([r.u32()?, r.u32()?])),
                6 => Constant::Double(Wide([r.u32()?, r.u32()?])),
                7 => Constant::Class(r.u16()?),
                8 => Constant::String(r.u16()?),
                9 => Constant::FieldRef { class: r.u16()?, nat: r.u16()? },
                10 => Constant::MethodRef { class: r.u16()?, nat: r.u16()? },
                11 => Constant::InterfaceMethodRef { class: r.u16()?, nat: r.u16()? },
                12 => Constant::NameAndType { name: r.u16()?, desc: r.u16()? },
                15 => {
                    r.bytes(3)?;
                    Constant::Other
                }
                16 => {
                    r.bytes(2)?;
                    Constant::Other
                }
                18 => {
                    r.bytes(4)?;
                    Constant::Other
                }
                _ => return err(&format!("bad constant tag {tag}")),
            };
            let wide = matches!(c, Constant::Long(_) | Constant::Double(_));
            constants.push(c);
            if wide {
                constants.push(Constant::Unusable);
            }
        }

        strings.shrink_to_fit();
        let utf8 = |i: u16| -> Result<Box<str>, VmError> {
            match utf8_at(&constants, &strings, i) {
                Some(s) => Ok(s.into()),
                None => err(&format!("constant {i} is not Utf8")),
            }
        };
        let class_name = |i: u16| -> Result<Box<str>, VmError> {
            match constants.get(i as usize) {
                Some(Constant::Class(n)) => utf8(*n),
                _ => err(&format!("constant {i} is not Class")),
            }
        };

        let flags = r.u16()?;
        let this_class = class_name(r.u16()?)?;
        let super_idx = r.u16()?;
        let super_class = if super_idx == 0 { None } else { Some(class_name(super_idx)?) };
        let n = r.u16()?;
        let mut interfaces = Vec::with_capacity(n as usize);
        for _ in 0..n {
            interfaces.push(class_name(r.u16()?)?);
        }

        let n = r.u16()?;
        let mut fields = Vec::with_capacity(n as usize);
        for _ in 0..n {
            let flags = r.u16()?;
            let name = utf8(r.u16()?)?;
            let desc = utf8(r.u16()?)?;
            let mut const_value = None;
            let attrs = r.u16()?;
            for _ in 0..attrs {
                let an = utf8(r.u16()?)?;
                let len = r.u32()? as usize;
                let body = r.bytes(len)?;
                if &*an == "ConstantValue" && len == 2 {
                    const_value = Some(u16::from_be_bytes([body[0], body[1]]));
                }
            }
            fields.push(FieldInfo { flags, name, desc, const_value });
        }

        let n = r.u16()?;
        let mut methods = Vec::with_capacity(n as usize);
        for _ in 0..n {
            let flags = r.u16()?;
            let name = utf8(r.u16()?)?;
            let desc = utf8(r.u16()?)?;
            let mut code = None;
            let attrs = r.u16()?;
            for _ in 0..attrs {
                let an = utf8(r.u16()?)?;
                let len = r.u32()? as usize;
                let body = r.bytes(len)?;
                if &*an == "Code" {
                    code = Some(parse_code(body)?);
                }
            }
            methods.push(MethodInfo { flags, name, desc, code });
        }
        // Class attributes (SourceFile etc.) are not needed.

        Ok(ClassFile { constants, strings, flags, this_class, super_class, interfaces, fields, methods })
    }

}

fn parse_code(body: &[u8]) -> Result<CodeAttr, VmError> {
    let mut r = Reader { data: body, pos: 0 };
    let max_stack = r.u16()?;
    let max_locals = r.u16()?;
    let len = r.u32()? as usize;
    let code: Box<[u8]> = r.bytes(len)?.into();
    let n = r.u16()?;
    let mut handlers = Vec::with_capacity(n as usize);
    for _ in 0..n {
        handlers.push(ExceptionEntry {
            start: r.u16()?,
            end: r.u16()?,
            handler: r.u16()?,
            catch_type: r.u16()?,
        });
    }
    // Code sub-attributes (LineNumberTable, StackMap...) are skipped.
    Ok(CodeAttr { max_stack, max_locals, code, handlers: handlers.into() })
}

/// Parsed method descriptor: number of parameters, which are wide, and the return kind.
#[derive(Debug, Clone)]
pub struct MethodDesc {
    pub params: Vec<u8>, // first byte of each parameter descriptor ('I', 'J', 'L', '[', ...)
    pub ret: u8,         // 'V' for void
}

pub fn parse_method_desc(desc: &str) -> Result<MethodDesc, VmError> {
    let b = desc.as_bytes();
    if b.first() != Some(&b'(') {
        return err(&format!("bad method descriptor {desc}"));
    }
    let mut i = 1;
    let mut params = Vec::new();
    while i < b.len() && b[i] != b')' {
        let start = b[i];
        while i < b.len() && b[i] == b'[' {
            i += 1;
        }
        if i >= b.len() {
            return err(&format!("bad method descriptor {desc}"));
        }
        if b[i] == b'L' {
            while i < b.len() && b[i] != b';' {
                i += 1;
            }
        }
        i += 1;
        params.push(start);
    }
    let ret = *b.get(i + 1).ok_or_else(|| VmError::ClassFormat(format!("bad method descriptor {desc}")))?;
    Ok(MethodDesc { params, ret })
}
