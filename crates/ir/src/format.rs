//! Deterministic text formatter for NativeJS IR.

use std::fmt::{self, Write};

use njc_diagnostics::Span;

use crate::ir::{Instruction, IrFunction, IrProgram, Terminator, ValueId};

/// Formats an [`IrProgram`] deterministically as human-readable text.
#[must_use]
pub fn format_program(program: &IrProgram) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "source #{}", program.source_id.as_u32());
    write_function(&mut out, &program.entry);
    out
}

impl fmt::Display for IrProgram {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&format_program(self))
    }
}

impl fmt::Display for IrFunction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = String::new();
        write_function(&mut out, self);
        f.write_str(&out)
    }
}

fn write_function(out: &mut String, func: &IrFunction) {
    let _ = writeln!(out, "fn {}() {{", func.name);
    for block in &func.blocks {
        let _ = writeln!(out, "{}:", block.id);
        for inst in &block.instructions {
            write_instruction(out, func, inst);
        }
        match &block.terminator {
            Some(Terminator::ReturnNormal { value, span }) => {
                out.push_str("  ret");
                if let Some(val) = value {
                    let _ = write!(out, " {val}");
                }
                write_span(out, *span);
                out.push('\n');
            }
            None => {
                out.push_str("  <missing terminator>\n");
            }
        }
    }
    out.push('}');
}

fn write_instruction(out: &mut String, func: &IrFunction, inst: &Instruction) {
    match inst {
        Instruction::NumberConst {
            result,
            value,
            span,
        } => {
            write_binding(out, func, *result);
            let _ = write!(out, "const.f64 {}", format_f64(*value));
            write_span(out, *span);
        }
        Instruction::NumberBinary {
            result,
            op,
            lhs,
            rhs,
            span,
        } => {
            write_binding(out, func, *result);
            let _ = write!(out, "{op} {lhs}, {rhs}");
            write_span(out, *span);
        }
        Instruction::HostCall {
            result,
            op,
            args,
            span,
        } => {
            if let Some(res) = result {
                write_binding(out, func, *res);
            } else {
                out.push_str("  ");
            }
            let _ = write!(out, "host {op}(");
            for (i, arg) in args.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                let _ = write!(out, "{arg}");
            }
            out.push(')');
            write_span(out, *span);
        }
    }
    out.push('\n');
}

fn write_binding(out: &mut String, func: &IrFunction, id: ValueId) {
    match func.value_categories.get(id.index()) {
        Some(cat) => {
            let _ = write!(out, "  {id}: {cat} = ");
        }
        None => {
            let _ = write!(out, "  {id}: ? = ");
        }
    }
}

fn write_span(out: &mut String, span: Option<Span>) {
    if let Some(s) = span {
        let _ = write!(out, " @{}..{}", s.start, s.end);
    }
}

/// Formats an `f64` bit-preservingly, distinguishing `-0.0`, `inf`, `-inf`,
/// canonical `nan`, and non-canonical `nan(0x...)` payloads.
#[must_use]
pub fn format_f64(value: f64) -> String {
    if value.is_nan() {
        if value.to_bits() == f64::NAN.to_bits() {
            "nan".to_owned()
        } else {
            format!("nan(0x{:016x})", value.to_bits())
        }
    } else if value.is_infinite() {
        if value.is_sign_positive() {
            "inf".to_owned()
        } else {
            "-inf".to_owned()
        }
    } else if value == 0.0 && value.is_sign_negative() {
        "-0.0".to_owned()
    } else {
        value.to_string()
    }
}

#[cfg(test)]
#[path = "../tests/unit/format.rs"]
mod tests;
