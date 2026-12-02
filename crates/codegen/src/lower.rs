//! Production NativeJS IR (`njc-ir`) to LLVM IR lowering.
//!
//! Lowers verified [`IrProgram`]s into target-configured, verified LLVM
//! [`Module`]s using strict IEEE-754 floating-point semantics (zero fast-math
//! flags) and explicit completion status checks against `njc-runtime-abi`
//! (ADRs 0003, 0004, 0005).

use inkwell::attributes::{Attribute, AttributeLoc};
use inkwell::builder::Builder;
use inkwell::context::Context;
use inkwell::module::{Linkage, Module};
use inkwell::targets::TargetMachine;
use inkwell::types::{IntType, StructType};
use inkwell::values::{FloatValue, FunctionValue, IntValue, StructValue};
use inkwell::{AddressSpace, IntPredicate};
use njc_ir::{
    BinaryArithOp, HostOp, Instruction, IrProgram, Terminator, ValueCategory, verify_program,
};
use njc_runtime_abi::{
    COMPLETION_NORMAL, RUNTIME_ABI_MARKER_SYMBOL, RUNTIME_ABI_VERSION, RUNTIME_CONSOLE_LOG_SYMBOL,
    RUNTIME_INIT_SYMBOL, RUNTIME_NUMBER_EXP_SYMBOL, TAG_NUMBER, TAG_UNDEFINED,
};

use crate::{CodegenError, TargetConfig, configure_module, verify_module};

struct RuntimeDecls<'ctx> {
    rt_init: FunctionValue<'ctx>,
    rt_console_log: FunctionValue<'ctx>,
    rt_number_exp: FunctionValue<'ctx>,
}

fn declare_runtime<'ctx>(context: &'ctx Context, module: &Module<'ctx>) -> RuntimeDecls<'ctx> {
    let i8_type = context.i8_type();
    let i32_type = context.i32_type();
    let i64_type = context.i64_type();
    let f64_type = context.f64_type();
    let ptr_type = context.ptr_type(AddressSpace::default());

    let nounwind_kind = Attribute::get_named_enum_kind_id("nounwind");
    let nounwind_attr = context.create_enum_attribute(nounwind_kind, 0);

    // Declare the external ABI marker symbol without reading its byte (docs/runtime-abi.md).
    let marker = module.add_global(i8_type, None, RUNTIME_ABI_MARKER_SYMBOL);
    marker.set_linkage(Linkage::External);

    let rt_init = module.add_function(
        RUNTIME_INIT_SYMBOL,
        i32_type.fn_type(&[i32_type.into()], false),
        Some(Linkage::External),
    );
    rt_init.add_attribute(AttributeLoc::Function, nounwind_attr);

    let rt_console_log = module.add_function(
        RUNTIME_CONSOLE_LOG_SYMBOL,
        i32_type.fn_type(&[ptr_type.into(), i64_type.into()], false),
        Some(Linkage::External),
    );
    rt_console_log.add_attribute(AttributeLoc::Function, nounwind_attr);

    let rt_number_exp = module.add_function(
        RUNTIME_NUMBER_EXP_SYMBOL,
        f64_type.fn_type(&[f64_type.into(), f64_type.into()], false),
        Some(Linkage::External),
    );
    rt_number_exp.add_attribute(AttributeLoc::Function, nounwind_attr);

    RuntimeDecls {
        rt_init,
        rt_console_log,
        rt_number_exp,
    }
}

fn emit_completion_check<'ctx>(
    context: &'ctx Context,
    builder: &Builder<'ctx>,
    main_fn: FunctionValue<'ctx>,
    i32_type: IntType<'ctx>,
    status: IntValue<'ctx>,
    cont_name: &str,
    fatal_name: &str,
) {
    let normal = i32_type.const_int(u64::from(COMPLETION_NORMAL), false);
    let is_ok = builder
        .build_int_compare(IntPredicate::EQ, status, normal, "completion_ok")
        .expect("compare completion status");
    let cont_bb = context.append_basic_block(main_fn, cont_name);
    let fatal_bb = context.append_basic_block(main_fn, fatal_name);
    builder
        .build_conditional_branch(is_ok, cont_bb, fatal_bb)
        .expect("build completion check branch");

    builder.position_at_end(fatal_bb);
    builder
        .build_return(Some(&status))
        .expect("build fatal completion return");

    builder.position_at_end(cont_bb);
}

fn box_number<'ctx>(
    builder: &Builder<'ctx>,
    i64_type: IntType<'ctx>,
    js_value_type: StructType<'ctx>,
    value: FloatValue<'ctx>,
) -> StructValue<'ctx> {
    let tag_number = i64_type.const_int(TAG_NUMBER, false);
    let bits = builder
        .build_bit_cast(value, i64_type, "num_bits")
        .expect("bitcast f64 to i64")
        .into_int_value();
    let with_tag = builder
        .build_insert_value(js_value_type.get_undef(), tag_number, 0, "js_num_tag")
        .expect("insert number tag")
        .into_struct_value();
    builder
        .build_insert_value(with_tag, bits, 1, "js_num")
        .expect("insert number payload")
        .into_struct_value()
}

/// Lowers a NativeJS [`IrProgram`] into a target-configured, verified LLVM [`Module`].
///
/// Always validates `program` via [`njc_ir::verify_program`] first and returns
/// [`CodegenError::IrVerification`] without lowering malformed IR. Emits strict
/// IEEE-754 floating-point operations (zero fast-math flags), `nounwind`
/// declarations for `njc-runtime-abi` symbols, and explicit completion status
/// checks after `njc_rt_init` and every fallible host call.
///
/// # Errors
///
/// Returns:
/// - [`CodegenError::IrVerification`] if `program` fails IR verification.
/// - [`CodegenError::ModuleVerification`] if the lowered LLVM module fails verification.
pub fn lower_ir_to_module<'ctx>(
    context: &'ctx Context,
    program: &IrProgram,
    _target_config: &TargetConfig,
    target_machine: &TargetMachine,
) -> Result<Module<'ctx>, CodegenError> {
    if let Err(errors) = verify_program(program) {
        let details = errors
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("; ");
        return Err(CodegenError::IrVerification { details });
    }

    let module = context.create_module("njc_program");
    configure_module(&module, target_machine);

    let i32_type = context.i32_type();
    let i64_type = context.i64_type();
    let f64_type = context.f64_type();
    let ptr_type = context.ptr_type(AddressSpace::default());
    let js_value_type = context.struct_type(&[i64_type.into(), i64_type.into()], false);
    let undef_js_value = context.const_struct(
        &[
            i64_type.const_int(TAG_UNDEFINED, false).into(),
            i64_type.const_int(0, false).into(),
        ],
        false,
    );

    let rt = declare_runtime(context, &module);

    let nounwind_kind = Attribute::get_named_enum_kind_id("nounwind");
    let nounwind_attr = context.create_enum_attribute(nounwind_kind, 0);
    let main_fn = module.add_function(
        "main",
        i32_type.fn_type(&[], false),
        Some(Linkage::External),
    );
    main_fn.add_attribute(AttributeLoc::Function, nounwind_attr);

    let builder = context.create_builder();
    let entry_bb = context.append_basic_block(main_fn, "entry");
    builder.position_at_end(entry_bb);

    let abi_version = i32_type.const_int(u64::from(RUNTIME_ABI_VERSION), false);
    let init_status = builder
        .build_call(rt.rt_init, &[abi_version.into()], "init_status")
        .expect("call njc_rt_init")
        .try_as_basic_value()
        .basic()
        .expect("njc_rt_init returns i32")
        .into_int_value();

    emit_completion_check(
        context,
        &builder,
        main_fn,
        i32_type,
        init_status,
        "bb0",
        "init_fatal",
    );

    let func = &program.entry;
    let mut numbers: Vec<Option<FloatValue<'ctx>>> = vec![None; func.value_categories.len()];
    let mut dynamics: Vec<Option<StructValue<'ctx>>> = vec![None; func.value_categories.len()];

    let entry_block = &func.blocks[0];
    for inst in &entry_block.instructions {
        match inst {
            Instruction::NumberConst { result, value, .. } => {
                let bits = i64_type.const_int(value.to_bits(), false);
                let float_val = builder
                    .build_bit_cast(bits, f64_type, "")
                    .expect("bitcast f64 constant bits")
                    .into_float_value();
                numbers[result.index()] = Some(float_val);
            }
            Instruction::NumberBinary {
                result,
                op,
                lhs,
                rhs,
                ..
            } => {
                let lhs_val = numbers[lhs.index()].expect("verified number lhs");
                let rhs_val = numbers[rhs.index()].expect("verified number rhs");
                let out = match op {
                    BinaryArithOp::Add => builder
                        .build_float_add(lhs_val, rhs_val, "fadd")
                        .expect("build fadd"),
                    BinaryArithOp::Sub => builder
                        .build_float_sub(lhs_val, rhs_val, "fsub")
                        .expect("build fsub"),
                    BinaryArithOp::Mul => builder
                        .build_float_mul(lhs_val, rhs_val, "fmul")
                        .expect("build fmul"),
                    BinaryArithOp::Div => builder
                        .build_float_div(lhs_val, rhs_val, "fdiv")
                        .expect("build fdiv"),
                    BinaryArithOp::Rem => builder
                        .build_float_rem(lhs_val, rhs_val, "frem")
                        .expect("build frem"),
                    BinaryArithOp::Exp => builder
                        .build_call(rt.rt_number_exp, &[lhs_val.into(), rhs_val.into()], "fexp")
                        .expect("call njc_rt_number_exp")
                        .try_as_basic_value()
                        .basic()
                        .expect("njc_rt_number_exp returns f64")
                        .into_float_value(),
                };
                numbers[result.index()] = Some(out);
            }
            Instruction::HostCall {
                result,
                op: HostOp::ConsoleLog,
                args,
                ..
            } => {
                let (args_ptr, args_len) = if args.is_empty() {
                    (ptr_type.const_null(), i64_type.const_int(0, false))
                } else {
                    let array_type = js_value_type.array_type(args.len() as u32);
                    let args_alloca = builder
                        .build_alloca(array_type, "log_args")
                        .expect("alloca console.log args");
                    let mut arr = array_type.get_undef();
                    for (idx, &arg) in args.iter().enumerate() {
                        let js_val = match func.value_categories[arg.index()] {
                            ValueCategory::Number => {
                                let num = numbers[arg.index()].expect("verified number arg");
                                box_number(&builder, i64_type, js_value_type, num)
                            }
                            ValueCategory::Dynamic => {
                                dynamics[arg.index()].expect("verified dynamic arg")
                            }
                        };
                        arr = builder
                            .build_insert_value(arr, js_val, idx as u32, "log_args_arr")
                            .expect("insert console.log arg")
                            .into_array_value();
                    }
                    builder
                        .build_store(args_alloca, arr)
                        .expect("store console.log args");
                    (args_alloca, i64_type.const_int(args.len() as u64, false))
                };

                let log_status = builder
                    .build_call(
                        rt.rt_console_log,
                        &[args_ptr.into(), args_len.into()],
                        "log_status",
                    )
                    .expect("call njc_rt_console_log")
                    .try_as_basic_value()
                    .basic()
                    .expect("njc_rt_console_log returns i32")
                    .into_int_value();

                emit_completion_check(
                    context,
                    &builder,
                    main_fn,
                    i32_type,
                    log_status,
                    "host_cont",
                    "host_fatal",
                );

                if let Some(res) = result {
                    dynamics[res.index()] = Some(undef_js_value);
                }
            }
        }
    }

    match entry_block
        .terminator
        .as_ref()
        .expect("verified terminator")
    {
        Terminator::ReturnNormal { .. } => {
            let zero = i32_type.const_int(u64::from(COMPLETION_NORMAL), false);
            builder
                .build_return(Some(&zero))
                .expect("build main return");
        }
    }

    verify_module(&module).map(|()| module)
}

#[cfg(test)]
#[path = "../tests/unit/lower.rs"]
mod tests;
