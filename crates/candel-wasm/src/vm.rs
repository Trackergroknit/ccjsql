// free signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Pure-Rust, zero-ambient-authority WebAssembly MVP binary (`\0asm\x01\0\0\0`) virtual machine
//! with deterministic CPU instruction fuel metering and bounded linear memory.

use thiserror::Error;

const WASM_MAGIC: &[u8; 4] = b"\0asm";
const WASM_VERSION: &[u8; 4] = &[1, 0, 0, 0];
const MAX_MEMORY_PAGES: usize = 16; // 1 MiB strict sandbox ceiling

#[derive(Debug, Error)]
pub enum WasmError {
    #[error("invalid WebAssembly binary header or malformed section: {0}")]
    InvalidModule(String),
    #[error("ambient authority denied: module attempts to import external host capability '{0}'")]
    ImportDenied(String),
    #[error("memory limit exceeded: requested {0} pages (max {MAX_MEMORY_PAGES})")]
    MemoryLimitExceeded(usize),
    #[error("WASM plugin CPU fuel exhausted (limit: {0} instructions)")]
    FuelExhausted(u64),
    #[error("exported function '{0}' not found in .wasm module")]
    ExportNotFound(String),
    #[error("WASM runtime trap: {0}")]
    Trap(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValType {
    I32,
    I64,
    F32,
    F64,
}

#[derive(Debug, Clone, Copy)]
pub enum WasmVal {
    I32(i32),
    I64(i64),
    F32(f32),
    F64(f64),
}

impl WasmVal {
    pub fn as_f64(self) -> f64 {
        match self {
            Self::F64(v) => v,
            Self::F32(v) => v as f64,
            Self::I32(v) => v as f64,
            Self::I64(v) => v as f64,
        }
    }

    fn as_i32(self) -> Result<i32, WasmError> {
        match self {
            Self::I32(v) => Ok(v),
            _ => Err(WasmError::Trap("expected i32 on stack".into())),
        }
    }

    fn as_f64_strict(self) -> Result<f64, WasmError> {
        match self {
            Self::F64(v) => Ok(v),
            _ => Err(WasmError::Trap("expected f64 on stack".into())),
        }
    }

    fn zero(ty: ValType) -> Self {
        match ty {
            ValType::I32 => Self::I32(0),
            ValType::I64 => Self::I64(0),
            ValType::F32 => Self::F32(0.0),
            ValType::F64 => Self::F64(0.0),
        }
    }
}

#[derive(Debug, Clone)]
pub struct FuncType {
    pub params: Vec<ValType>,
    pub results: Vec<ValType>,
}

#[derive(Debug, Clone)]
struct FuncBody {
    type_idx: usize,
    locals: Vec<ValType>,
    code: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct WasmInstance {
    types: Vec<FuncType>,
    funcs: Vec<FuncBody>,
    globals: Vec<WasmVal>,
    memory: Vec<u8>,
    exports: Vec<(String, u8, usize)>,
}

struct ByteReader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> ByteReader<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.buf.len()
    }

    fn read_u8(&mut self) -> Result<u8, WasmError> {
        if self.pos >= self.buf.len() {
            return Err(WasmError::InvalidModule("unexpected EOF".into()));
        }
        let b = self.buf[self.pos];
        self.pos += 1;
        Ok(b)
    }

    fn read_bytes(&mut self, len: usize) -> Result<&'a [u8], WasmError> {
        if self.pos + len > self.buf.len() {
            return Err(WasmError::InvalidModule(
                "section length out of bounds".into(),
            ));
        }
        let s = &self.buf[self.pos..self.pos + len];
        self.pos += len;
        Ok(s)
    }

    fn read_uleb128(&mut self) -> Result<u64, WasmError> {
        let mut result = 0u64;
        let mut shift = 0u32;
        loop {
            let byte = self.read_u8()?;
            result |= ((byte & 0x7F) as u64) << shift;
            if (byte & 0x80) == 0 {
                return Ok(result);
            }
            shift += 7;
            if shift >= 64 {
                return Err(WasmError::InvalidModule("LEB128 overflow".into()));
            }
        }
    }

    fn read_sleb128(&mut self) -> Result<i64, WasmError> {
        let mut result = 0i64;
        let mut shift = 0u32;
        let mut byte;
        loop {
            byte = self.read_u8()?;
            result |= ((byte & 0x7F) as i64) << shift;
            shift += 7;
            if (byte & 0x80) == 0 {
                break;
            }
            if shift >= 64 {
                return Err(WasmError::InvalidModule("signed LEB128 overflow".into()));
            }
        }
        if shift < 64 && (byte & 0x40) != 0 {
            result |= !0i64 << shift;
        }
        Ok(result)
    }

    fn read_f64(&mut self) -> Result<f64, WasmError> {
        let b = self.read_bytes(8)?;
        let mut arr = [0u8; 8];
        arr.copy_from_slice(b);
        Ok(f64::from_le_bytes(arr))
    }

    fn read_valtype(&mut self) -> Result<ValType, WasmError> {
        match self.read_u8()? {
            0x7F => Ok(ValType::I32),
            0x7E => Ok(ValType::I64),
            0x7D => Ok(ValType::F32),
            0x7C => Ok(ValType::F64),
            other => Err(WasmError::InvalidModule(format!(
                "unsupported value type 0x{other:02x}"
            ))),
        }
    }

    fn read_string(&mut self) -> Result<String, WasmError> {
        let len = self.read_uleb128()? as usize;
        let bytes = self.read_bytes(len)?;
        std::str::from_utf8(bytes)
            .map(|s| s.to_string())
            .map_err(|e| WasmError::InvalidModule(e.to_string()))
    }
}

impl WasmInstance {
    /// Parses, validates, and instantiates a `.wasm` binary module with zero ambient imports.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, WasmError> {
        if bytes.len() < 8 || &bytes[0..4] != WASM_MAGIC || &bytes[4..8] != WASM_VERSION {
            return Err(WasmError::InvalidModule(
                "missing \\0asm v1 binary magic header".into(),
            ));
        }

        let mut r = ByteReader::new(&bytes[8..]);
        let mut types = Vec::new();
        let mut func_type_indices = Vec::new();
        let mut globals = Vec::new();
        let mut memory = Vec::new();
        let mut exports = Vec::new();
        let mut funcs = Vec::new();

        while !r.is_eof() {
            let section_id = r.read_u8()?;
            let section_len = r.read_uleb128()? as usize;
            let sec_bytes = r.read_bytes(section_len)?;
            let mut sr = ByteReader::new(sec_bytes);

            match section_id {
                0 => {
                    // Custom section (debug names / metadata) — safely ignored
                }
                1 => {
                    // Type section
                    let count = sr.read_uleb128()? as usize;
                    for _ in 0..count {
                        let form = sr.read_u8()?;
                        if form != 0x60 {
                            return Err(WasmError::InvalidModule("expected functype 0x60".into()));
                        }
                        let p_cnt = sr.read_uleb128()? as usize;
                        let mut params = Vec::with_capacity(p_cnt);
                        for _ in 0..p_cnt {
                            params.push(sr.read_valtype()?);
                        }
                        let r_cnt = sr.read_uleb128()? as usize;
                        let mut results = Vec::with_capacity(r_cnt);
                        for _ in 0..r_cnt {
                            results.push(sr.read_valtype()?);
                        }
                        types.push(FuncType { params, results });
                    }
                }
                2 => {
                    // Import section: strict zero-ambient-authority check!
                    let count = sr.read_uleb128()? as usize;
                    if count > 0 {
                        let mod_name = sr.read_string().unwrap_or_else(|_| "env".into());
                        let field_name = sr.read_string().unwrap_or_else(|_| "unknown".into());
                        return Err(WasmError::ImportDenied(format!("{mod_name}.{field_name}")));
                    }
                }
                3 => {
                    // Function section
                    let count = sr.read_uleb128()? as usize;
                    for _ in 0..count {
                        func_type_indices.push(sr.read_uleb128()? as usize);
                    }
                }
                5 => {
                    // Memory section
                    let count = sr.read_uleb128()? as usize;
                    for _ in 0..count {
                        let flags = sr.read_u8()?;
                        let initial_pages = sr.read_uleb128()? as usize;
                        if (flags & 0x01) != 0 {
                            let max_pages = sr.read_uleb128()? as usize;
                            if max_pages > MAX_MEMORY_PAGES {
                                return Err(WasmError::MemoryLimitExceeded(max_pages));
                            }
                        }
                        if initial_pages > MAX_MEMORY_PAGES {
                            return Err(WasmError::MemoryLimitExceeded(initial_pages));
                        }
                        memory = vec![0u8; initial_pages * 65536];
                    }
                }
                6 => {
                    // Global section (constant init expressions)
                    let count = sr.read_uleb128()? as usize;
                    for _ in 0..count {
                        let vty = sr.read_valtype()?;
                        let _mutability = sr.read_u8()?;
                        let init_op = sr.read_u8()?;
                        let val = match init_op {
                            0x41 => WasmVal::I32(sr.read_sleb128()? as i32),
                            0x42 => WasmVal::I64(sr.read_sleb128()?),
                            0x44 => WasmVal::F64(sr.read_f64()?),
                            _ => WasmVal::zero(vty),
                        };
                        let end_op = sr.read_u8()?;
                        if end_op != 0x0B {
                            return Err(WasmError::InvalidModule(
                                "global init missing 0x0B end".into(),
                            ));
                        }
                        globals.push(val);
                    }
                }
                7 => {
                    // Export section
                    let count = sr.read_uleb128()? as usize;
                    for _ in 0..count {
                        let name = sr.read_string()?;
                        let kind = sr.read_u8()?;
                        let idx = sr.read_uleb128()? as usize;
                        exports.push((name, kind, idx));
                    }
                }
                10 => {
                    // Code section
                    let count = sr.read_uleb128()? as usize;
                    if count != func_type_indices.len() {
                        return Err(WasmError::InvalidModule(
                            "function and code section counts mismatch".into(),
                        ));
                    }
                    for (i, &type_idx) in func_type_indices.iter().enumerate() {
                        let body_size = sr.read_uleb128()? as usize;
                        let body_bytes = sr.read_bytes(body_size)?;
                        let mut br = ByteReader::new(body_bytes);
                        let local_decl_cnt = br.read_uleb128()? as usize;
                        let mut locals = Vec::new();
                        for _ in 0..local_decl_cnt {
                            let n = br.read_uleb128()? as usize;
                            let ty = br.read_valtype()?;
                            if locals.len() + n > 256 {
                                return Err(WasmError::InvalidModule("too many locals".into()));
                            }
                            for _ in 0..n {
                                locals.push(ty);
                            }
                        }
                        let code = body_bytes[br.pos..].to_vec();
                        let _ = i;
                        funcs.push(FuncBody {
                            type_idx,
                            locals,
                            code,
                        });
                    }
                }
                _ => {}
            }
        }

        Ok(Self {
            types,
            funcs,
            globals,
            memory,
            exports,
        })
    }

    pub fn exported_functions(&self) -> Vec<String> {
        self.exports
            .iter()
            .filter(|(_, kind, _)| *kind == 0)
            .map(|(name, _, _)| name.clone())
            .collect()
    }

    pub fn has_export(&self, name: &str) -> bool {
        self.exports
            .iter()
            .any(|(n, kind, _)| *kind == 0 && n == name)
    }

    /// Invokes an exported WASM function with deterministic CPU instruction fuel metering.
    pub fn call_export(
        &mut self,
        name: &str,
        args: &[WasmVal],
        fuel_limit: u64,
    ) -> Result<(Option<WasmVal>, u64), WasmError> {
        let func_idx = self
            .exports
            .iter()
            .find(|(n, kind, _)| *kind == 0 && n == name)
            .map(|(_, _, idx)| *idx)
            .ok_or_else(|| WasmError::ExportNotFound(name.to_string()))?;

        let mut fuel_used = 0u64;
        let res = self.exec_func(func_idx, args, &mut fuel_used, fuel_limit)?;
        Ok((res, fuel_used))
    }

    fn exec_func(
        &mut self,
        func_idx: usize,
        args: &[WasmVal],
        fuel_used: &mut u64,
        fuel_limit: u64,
    ) -> Result<Option<WasmVal>, WasmError> {
        let func = self
            .funcs
            .get(func_idx)
            .cloned()
            .ok_or_else(|| WasmError::Trap("invalid function index".into()))?;
        let ftype = self
            .types
            .get(func.type_idx)
            .cloned()
            .ok_or_else(|| WasmError::Trap("invalid type index".into()))?;

        if args.len() != ftype.params.len() {
            return Err(WasmError::Trap(format!(
                "arity mismatch: expected {}, got {}",
                ftype.params.len(),
                args.len()
            )));
        }

        let mut locals = Vec::with_capacity(args.len() + func.locals.len());
        locals.extend_from_slice(args);
        for &lty in &func.locals {
            locals.push(WasmVal::zero(lty));
        }

        let mut stack: Vec<WasmVal> = Vec::with_capacity(32);
        // Control frame: (is_loop, start_pc, end_pc, stack_height, has_result)
        let mut ctrl: Vec<(bool, usize, usize, usize, bool)> = Vec::new();
        let mut r = ByteReader::new(&func.code);

        while !r.is_eof() {
            *fuel_used += 1;
            if *fuel_used > fuel_limit {
                return Err(WasmError::FuelExhausted(fuel_limit));
            }

            let op = r.read_u8()?;
            match op {
                0x00 => return Err(WasmError::Trap("unreachable executed".into())),
                0x01 => {} // nop
                0x02 | 0x03 => {
                    // block (0x02) | loop (0x03)
                    let block_ty = r.read_u8()?;
                    let has_res = block_ty != 0x40;
                    let start_pc = r.pos;
                    let end_pc = find_matching_end(&func.code, start_pc)?;
                    ctrl.push((op == 0x03, start_pc, end_pc, stack.len(), has_res));
                }
                0x04 => {
                    // if
                    let block_ty = r.read_u8()?;
                    let has_res = block_ty != 0x40;
                    let cond = stack
                        .pop()
                        .ok_or_else(|| WasmError::Trap("stack underflow".into()))?
                        .as_i32()?;
                    let start_pc = r.pos;
                    let (else_pc, end_pc) = find_if_targets(&func.code, start_pc)?;
                    ctrl.push((false, start_pc, end_pc, stack.len(), has_res));
                    if cond == 0 {
                        if let Some(ep) = else_pc {
                            r.pos = ep;
                        } else {
                            ctrl.pop();
                            r.pos = end_pc;
                        }
                    }
                }
                0x05 => {
                    // else (reached from end of true-branch -> jump to matching end)
                    if let Some(&(_, _, end_pc, _, _)) = ctrl.last() {
                        ctrl.pop();
                        r.pos = end_pc;
                    }
                }
                0x0B => {
                    // end
                    if ctrl.pop().is_none() {
                        break;
                    }
                }
                0x0C | 0x0D => {
                    // br | br_if
                    let depth = r.read_uleb128()? as usize;
                    let do_branch = if op == 0x0D {
                        stack
                            .pop()
                            .ok_or_else(|| WasmError::Trap("stack underflow".into()))?
                            .as_i32()?
                            != 0
                    } else {
                        true
                    };
                    if do_branch {
                        if depth >= ctrl.len() {
                            break;
                        }
                        let target_idx = ctrl.len() - 1 - depth;
                        let (is_loop, start_pc, end_pc, sh, has_res) = ctrl[target_idx];
                        let top_res = if has_res && !is_loop {
                            stack.pop()
                        } else {
                            None
                        };
                        if is_loop {
                            ctrl.truncate(target_idx + 1);
                            stack.truncate(sh);
                            r.pos = start_pc;
                        } else {
                            ctrl.truncate(target_idx);
                            stack.truncate(sh);
                            if let Some(v) = top_res {
                                stack.push(v);
                            }
                            r.pos = end_pc;
                        }
                    }
                }
                0x0F => break, // return
                0x10 => {
                    // call
                    let callee = r.read_uleb128()? as usize;
                    let c_ty_idx = self
                        .funcs
                        .get(callee)
                        .map(|f| f.type_idx)
                        .ok_or_else(|| WasmError::Trap("bad call index".into()))?;
                    let p_len = self.types[c_ty_idx].params.len();
                    if stack.len() < p_len {
                        return Err(WasmError::Trap("call stack underflow".into()));
                    }
                    let call_args = stack.split_off(stack.len() - p_len);
                    if let Some(ret) = self.exec_func(callee, &call_args, fuel_used, fuel_limit)? {
                        stack.push(ret);
                    }
                }
                0x1A => {
                    // drop
                    let _ = stack.pop();
                }
                0x1B => {
                    // select
                    let c = stack
                        .pop()
                        .ok_or_else(|| WasmError::Trap("underflow".into()))?
                        .as_i32()?;
                    let v2 = stack
                        .pop()
                        .ok_or_else(|| WasmError::Trap("underflow".into()))?;
                    let v1 = stack
                        .pop()
                        .ok_or_else(|| WasmError::Trap("underflow".into()))?;
                    stack.push(if c != 0 { v1 } else { v2 });
                }
                0x20 => {
                    // local.get
                    let idx = r.read_uleb128()? as usize;
                    stack.push(
                        *locals
                            .get(idx)
                            .ok_or_else(|| WasmError::Trap("local out of range".into()))?,
                    );
                }
                0x21 => {
                    // local.set
                    let idx = r.read_uleb128()? as usize;
                    let v = stack
                        .pop()
                        .ok_or_else(|| WasmError::Trap("underflow".into()))?;
                    *locals
                        .get_mut(idx)
                        .ok_or_else(|| WasmError::Trap("local out of range".into()))? = v;
                }
                0x22 => {
                    // local.tee
                    let idx = r.read_uleb128()? as usize;
                    let v = *stack
                        .last()
                        .ok_or_else(|| WasmError::Trap("underflow".into()))?;
                    *locals
                        .get_mut(idx)
                        .ok_or_else(|| WasmError::Trap("local out of range".into()))? = v;
                }
                0x23 => {
                    // global.get
                    let idx = r.read_uleb128()? as usize;
                    stack.push(
                        *self
                            .globals
                            .get(idx)
                            .ok_or_else(|| WasmError::Trap("global out of range".into()))?,
                    );
                }
                0x24 => {
                    // global.set
                    let idx = r.read_uleb128()? as usize;
                    let v = stack
                        .pop()
                        .ok_or_else(|| WasmError::Trap("underflow".into()))?;
                    *self
                        .globals
                        .get_mut(idx)
                        .ok_or_else(|| WasmError::Trap("global out of range".into()))? = v;
                }
                0x2B => {
                    // f64.load
                    let _align = r.read_uleb128()?;
                    let offset = r.read_uleb128()? as usize;
                    let base = stack
                        .pop()
                        .ok_or_else(|| WasmError::Trap("underflow".into()))?
                        .as_i32()? as usize;
                    let addr = base.saturating_add(offset);
                    if addr + 8 > self.memory.len() {
                        return Err(WasmError::Trap("f64.load out of bounds".into()));
                    }
                    let mut arr = [0u8; 8];
                    arr.copy_from_slice(&self.memory[addr..addr + 8]);
                    stack.push(WasmVal::F64(f64::from_le_bytes(arr)));
                }
                0x39 => {
                    // f64.store
                    let _align = r.read_uleb128()?;
                    let offset = r.read_uleb128()? as usize;
                    let val = stack
                        .pop()
                        .ok_or_else(|| WasmError::Trap("underflow".into()))?
                        .as_f64_strict()?;
                    let base = stack
                        .pop()
                        .ok_or_else(|| WasmError::Trap("underflow".into()))?
                        .as_i32()? as usize;
                    let addr = base.saturating_add(offset);
                    if addr + 8 > self.memory.len() {
                        return Err(WasmError::Trap("f64.store out of bounds".into()));
                    }
                    self.memory[addr..addr + 8].copy_from_slice(&val.to_le_bytes());
                }
                0x41 => stack.push(WasmVal::I32(r.read_sleb128()? as i32)),
                0x42 => stack.push(WasmVal::I64(r.read_sleb128()?)),
                0x44 => stack.push(WasmVal::F64(r.read_f64()?)),
                0x45 => {
                    let a = stack
                        .pop()
                        .ok_or_else(|| WasmError::Trap("underflow".into()))?
                        .as_i32()?;
                    stack.push(WasmVal::I32(i32::from(a == 0)));
                }
                0x46..=0x4F => {
                    let b = stack
                        .pop()
                        .ok_or_else(|| WasmError::Trap("underflow".into()))?
                        .as_i32()?;
                    let a = stack
                        .pop()
                        .ok_or_else(|| WasmError::Trap("underflow".into()))?
                        .as_i32()?;
                    let res = match op {
                        0x46 => a == b,
                        0x47 => a != b,
                        0x48 => a < b,
                        0x49 => (a as u32) < (b as u32),
                        0x4A => a > b,
                        0x4B => (a as u32) > (b as u32),
                        0x4C => a <= b,
                        0x4D => (a as u32) <= (b as u32),
                        0x4E => a >= b,
                        _ => (a as u32) >= (b as u32),
                    };
                    stack.push(WasmVal::I32(i32::from(res)));
                }
                0x61..=0x66 => {
                    let b = stack
                        .pop()
                        .ok_or_else(|| WasmError::Trap("underflow".into()))?
                        .as_f64_strict()?;
                    let a = stack
                        .pop()
                        .ok_or_else(|| WasmError::Trap("underflow".into()))?
                        .as_f64_strict()?;
                    let res = match op {
                        0x61 => a == b,
                        0x62 => a != b,
                        0x63 => a < b,
                        0x64 => a > b,
                        0x65 => a <= b,
                        _ => a >= b,
                    };
                    stack.push(WasmVal::I32(i32::from(res)));
                }
                0x6A..=0x78 => {
                    let b = stack
                        .pop()
                        .ok_or_else(|| WasmError::Trap("underflow".into()))?
                        .as_i32()?;
                    let a = stack
                        .pop()
                        .ok_or_else(|| WasmError::Trap("underflow".into()))?
                        .as_i32()?;
                    let res = match op {
                        0x6A => a.wrapping_add(b),
                        0x6B => a.wrapping_sub(b),
                        0x6C => a.wrapping_mul(b),
                        0x6D => {
                            if b == 0 {
                                return Err(WasmError::Trap("i32 divide by zero".into()));
                            }
                            a.wrapping_div(b)
                        }
                        0x71 => a & b,
                        0x72 => a | b,
                        0x73 => a ^ b,
                        0x74 => a.wrapping_shl(b as u32),
                        0x75 => a.wrapping_shr(b as u32),
                        _ => ((a as u32).wrapping_shr(b as u32)) as i32,
                    };
                    stack.push(WasmVal::I32(res));
                }
                0x99..=0x9F => {
                    let a = stack
                        .pop()
                        .ok_or_else(|| WasmError::Trap("underflow".into()))?
                        .as_f64_strict()?;
                    let res = match op {
                        0x99 => a.abs(),
                        0x9A => -a,
                        0x9B => a.ceil(),
                        0x9C => a.floor(),
                        0x9D => a.trunc(),
                        0x9E => a.round(),
                        _ => a.sqrt(),
                    };
                    stack.push(WasmVal::F64(res));
                }
                0xA0..=0xA5 => {
                    let b = stack
                        .pop()
                        .ok_or_else(|| WasmError::Trap("underflow".into()))?
                        .as_f64_strict()?;
                    let a = stack
                        .pop()
                        .ok_or_else(|| WasmError::Trap("underflow".into()))?
                        .as_f64_strict()?;
                    let res = match op {
                        0xA0 => a + b,
                        0xA1 => a - b,
                        0xA2 => a * b,
                        0xA3 => a / b,
                        0xA4 => a.min(b),
                        _ => a.max(b),
                    };
                    stack.push(WasmVal::F64(res));
                }
                0xB7 => {
                    // f64.convert_i32_s
                    let a = stack
                        .pop()
                        .ok_or_else(|| WasmError::Trap("underflow".into()))?
                        .as_i32()?;
                    stack.push(WasmVal::F64(a as f64));
                }
                other => {
                    return Err(WasmError::Trap(format!(
                        "unsupported WASM opcode 0x{other:02x}"
                    )));
                }
            }
        }

        if ftype.results.is_empty() {
            Ok(None)
        } else {
            stack
                .pop()
                .map(Some)
                .ok_or_else(|| WasmError::Trap("missing return value".into()))
        }
    }
}

fn skip_immediate(r: &mut ByteReader<'_>, op: u8) -> Result<(), WasmError> {
    match op {
        0x02..=0x04 => {
            let _ = r.read_u8()?;
        }
        0x0C | 0x0D | 0x10 | 0x20..=0x24 => {
            let _ = r.read_uleb128()?;
        }
        0x28..=0x3E => {
            let _ = r.read_uleb128()?;
            let _ = r.read_uleb128()?;
        }
        0x41 | 0x42 => {
            let _ = r.read_sleb128()?;
        }
        0x43 => {
            let _ = r.read_bytes(4)?;
        }
        0x44 => {
            let _ = r.read_bytes(8)?;
        }
        _ => {}
    }
    Ok(())
}

fn find_matching_end(code: &[u8], start_pc: usize) -> Result<usize, WasmError> {
    let mut r = ByteReader {
        buf: code,
        pos: start_pc,
    };
    let mut depth = 1usize;
    while !r.is_eof() {
        let op = r.read_u8()?;
        match op {
            0x02..=0x04 => {
                let _ = r.read_u8()?;
                depth += 1;
            }
            0x0B => {
                depth -= 1;
                if depth == 0 {
                    return Ok(r.pos);
                }
            }
            other => skip_immediate(&mut r, other)?,
        }
    }
    Err(WasmError::InvalidModule("unterminated block".into()))
}

fn find_if_targets(code: &[u8], start_pc: usize) -> Result<(Option<usize>, usize), WasmError> {
    let mut r = ByteReader {
        buf: code,
        pos: start_pc,
    };
    let mut depth = 1usize;
    let mut else_pc = None;
    while !r.is_eof() {
        let op = r.read_u8()?;
        match op {
            0x02..=0x04 => {
                let _ = r.read_u8()?;
                depth += 1;
            }
            0x05 if depth == 1 => {
                else_pc = Some(r.pos);
            }
            0x0B => {
                depth -= 1;
                if depth == 0 {
                    return Ok((else_pc, r.pos));
                }
            }
            other => skip_immediate(&mut r, other)?,
        }
    }
    Err(WasmError::InvalidModule("unterminated if block".into()))
}
