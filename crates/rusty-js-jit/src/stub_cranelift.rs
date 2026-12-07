
use crate::stub::ICSiteId;

pub fn emit_stub_pattern(
    builder: &mut cranelift_frontend::FunctionBuilder,
    recv_shape: cranelift_codegen::ir::Value,
    cached_shape: cranelift_codegen::ir::Value,
    cached_slot: cranelift_codegen::ir::Value,
    values_base: cranelift_codegen::ir::Value,
    slow_path_result: cranelift_codegen::ir::Value,
) -> cranelift_codegen::ir::Value {
    use cranelift_codegen::ir::{condcodes::IntCC, types::I64, InstBuilder, MemFlags};

    let hit_block = builder.create_block();
    let miss_block = builder.create_block();
    let merge_block = builder.create_block();
    builder.append_block_param(merge_block, I64);

    let eq = builder.ins().icmp(IntCC::Equal, recv_shape, cached_shape);
    builder.ins().brif(eq, hit_block, &[], miss_block, &[]);

    builder.switch_to_block(hit_block);
    builder.seal_block(hit_block);
    let eight = builder.ins().iconst(I64, 8);
    let offset = builder.ins().imul(cached_slot, eight);
    let addr = builder.ins().iadd(values_base, offset);
    let loaded = builder.ins().load(I64, MemFlags::trusted(), addr, 0);
    builder.ins().jump(merge_block, &[loaded]);

    builder.switch_to_block(miss_block);
    builder.seal_block(miss_block);
    builder.ins().jump(merge_block, &[slow_path_result]);

    builder.switch_to_block(merge_block);
    builder.seal_block(merge_block);
    builder.block_params(merge_block)[0]
}

pub fn build_stub_pattern_module() -> Result<extern "C" fn(i64, i64, i64, i64, i64) -> i64, String>
{
    use cranelift_codegen::ir::{
        types::I64, AbiParam, Function, InstBuilder, Signature, UserFuncName,
    };
    use cranelift_codegen::isa::CallConv;
    use cranelift_codegen::settings::{self, Configurable};
    use cranelift_codegen::Context;
    use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
    use cranelift_jit::{JITBuilder, JITModule};
    use cranelift_module::{Linkage, Module};

    let mut flag_builder = settings::builder();
    flag_builder
        .set("use_colocated_libcalls", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    flag_builder
        .set("is_pic", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    let isa_builder = cranelift_native::builder().map_err(|e| format!("isa: {e}"))?;
    let isa = isa_builder
        .finish(settings::Flags::new(flag_builder))
        .map_err(|e| format!("isa: {e:?}"))?;
    let jit_builder = JITBuilder::with_isa(isa, cranelift_module::default_libcall_names());
    let mut module = JITModule::new(jit_builder);

    let mut sig = Signature::new(CallConv::SystemV);
    for _ in 0..5 {
        sig.params.push(AbiParam::new(I64));
    }
    sig.returns.push(AbiParam::new(I64));

    let func_id = module
        .declare_function("stub_pattern", Linkage::Export, &sig)
        .map_err(|e| format!("declare_function: {e}"))?;

    let mut ctx = Context::new();
    ctx.func = Function::with_name_signature(UserFuncName::user(0, 0), sig);

    let mut fb_ctx = FunctionBuilderContext::new();
    {
        let mut builder = FunctionBuilder::new(&mut ctx.func, &mut fb_ctx);
        let entry = builder.create_block();
        builder.append_block_params_for_function_params(entry);
        builder.switch_to_block(entry);
        builder.seal_block(entry);
        let params: Vec<_> = builder.block_params(entry).to_vec();
        let result = emit_stub_pattern(
            &mut builder,
            params[0],
            params[1],
            params[2],
            params[3],
            params[4],
        );
        builder.ins().return_(&[result]);
        builder.finalize();
    }

    module
        .define_function(func_id, &mut ctx)
        .map_err(|e| format!("define_function: {e}"))?;
    module
        .finalize_definitions()
        .map_err(|e| format!("finalize_definitions: {e}"))?;
    let raw = module.get_finalized_function(func_id);
    let f: extern "C" fn(i64, i64, i64, i64, i64) -> i64 = unsafe { std::mem::transmute(raw) };
    Ok(f)
}

#[allow(unused_variables)]
pub fn emit_getprop_stub(site_id: ICSiteId) {
    let _ = site_id;
}

pub fn emit_packed_array_read_probe(
    builder: &mut cranelift_frontend::FunctionBuilder,
    receiver: cranelift_codegen::ir::Value,
    index_i64: cranelift_codegen::ir::Value,
    giref: cranelift_codegen::ir::FuncRef,
    layout: &crate::deopt::InlineIcLayout,
) -> cranelift_codegen::ir::Value {
    use cranelift_codegen::ir::MemFlags;

    let m = MemFlags::trusted();
    let obj_addr = emit_array_object_addr(builder, receiver, layout);

    emit_packed_array_read_from_obj_addr(builder, receiver, index_i64, obj_addr, giref, layout, m)
}

pub fn emit_array_object_addr(
    builder: &mut cranelift_frontend::FunctionBuilder,
    receiver: cranelift_codegen::ir::Value,
    layout: &crate::deopt::InlineIcLayout,
) -> cranelift_codegen::ir::Value {
    let scaled = emit_array_object_scaled_off(builder, receiver, layout);
    emit_array_object_addr_from_scaled(builder, scaled)
}

pub fn emit_array_object_scaled_off(
    builder: &mut cranelift_frontend::FunctionBuilder,
    receiver: cranelift_codegen::ir::Value,
    layout: &crate::deopt::InlineIcLayout,
) -> cranelift_codegen::ir::Value {
    use cranelift_codegen::ir::{types::I64, InstBuilder};

    let mask = builder.ins().iconst(I64, 0x003F_FFFF);
    let id = builder.ins().band(receiver, mask);
    let stride = builder.ins().iconst(I64, layout.slot_stride as i64);
    let scaled = builder.ins().imul(id, stride);
    builder
        .ins()
        .iadd_imm(scaled, layout.slot_payload_off as i64)
}

pub fn emit_array_object_addr_from_scaled(
    builder: &mut cranelift_frontend::FunctionBuilder,
    scaled_off: cranelift_codegen::ir::Value,
) -> cranelift_codegen::ir::Value {
    use cranelift_codegen::ir::{types::I64, InstBuilder, MemFlags};

    let m = MemFlags::trusted();
    let hb_addr = builder
        .ins()
        .iconst(I64, crate::deopt::inline_ic_heap_base_addr() as i64);
    let heap_base = builder.ins().load(I64, m, hb_addr, 0);
    builder.ins().iadd(heap_base, scaled_off)
}

pub fn emit_packed_array_read_from_obj_addr(
    builder: &mut cranelift_frontend::FunctionBuilder,
    receiver: cranelift_codegen::ir::Value,
    index_i64: cranelift_codegen::ir::Value,
    obj_addr: cranelift_codegen::ir::Value,
    giref: cranelift_codegen::ir::FuncRef,
    layout: &crate::deopt::InlineIcLayout,
    m: cranelift_codegen::ir::MemFlags,
) -> cranelift_codegen::ir::Value {
    use cranelift_codegen::ir::{condcodes::IntCC, types::F64, types::I64, InstBuilder};

    let fast_blk = builder.create_block();
    let slow_blk = builder.create_block();
    let cont_blk = builder.create_block();
    builder.append_block_param(cont_blk, F64);

    let len = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_dense_doubles_off + layout.vec_len_off,
    );
    let in_bounds = builder.ins().icmp(IntCC::UnsignedLessThan, index_i64, len);
    builder.ins().brif(in_bounds, fast_blk, &[], slow_blk, &[]);

    builder.switch_to_block(fast_blk);
    builder.seal_block(fast_blk);
    let data = builder.ins().load(
        I64,
        m,
        obj_addr,
        layout.object_dense_doubles_off + layout.vec_ptr_off,
    );
    let eight = builder.ins().iconst(I64, 8);
    let elem_off = builder.ins().imul(index_i64, eight);
    let elem_addr = builder.ins().iadd(data, elem_off);
    let val = builder.ins().load(F64, m, elem_addr, 0);
    builder.ins().jump(cont_blk, &[val]);

    builder.switch_to_block(slow_blk);
    builder.seal_block(slow_blk);
    let call_inst = builder.ins().call(giref, &[receiver, index_i64]);
    let r_f64 = builder.inst_results(call_inst)[0];
    builder.ins().jump(cont_blk, &[r_f64]);

    builder.switch_to_block(cont_blk);
    builder.seal_block(cont_blk);
    builder.block_params(cont_blk)[0]
}

pub fn emit_packed_array_read_from_meta(
    builder: &mut cranelift_frontend::FunctionBuilder,
    receiver: cranelift_codegen::ir::Value,
    index_i64: cranelift_codegen::ir::Value,
    packed_len: cranelift_codegen::ir::Value,
    packed_data: cranelift_codegen::ir::Value,
    giref: cranelift_codegen::ir::FuncRef,
    m: cranelift_codegen::ir::MemFlags,
) -> cranelift_codegen::ir::Value {
    use cranelift_codegen::ir::{condcodes::IntCC, types::F64, types::I64, InstBuilder};

    let fast_blk = builder.create_block();
    let slow_blk = builder.create_block();
    let cont_blk = builder.create_block();
    builder.append_block_param(cont_blk, F64);

    let in_bounds = builder
        .ins()
        .icmp(IntCC::UnsignedLessThan, index_i64, packed_len);
    builder.ins().brif(in_bounds, fast_blk, &[], slow_blk, &[]);

    builder.switch_to_block(fast_blk);
    builder.seal_block(fast_blk);
    let eight = builder.ins().iconst(I64, 8);
    let elem_off = builder.ins().imul(index_i64, eight);
    let elem_addr = builder.ins().iadd(packed_data, elem_off);
    let val = builder.ins().load(F64, m, elem_addr, 0);
    builder.ins().jump(cont_blk, &[val]);

    builder.switch_to_block(slow_blk);
    builder.seal_block(slow_blk);
    let call_inst = builder.ins().call(giref, &[receiver, index_i64]);
    let r_f64 = builder.inst_results(call_inst)[0];
    builder.ins().jump(cont_blk, &[r_f64]);

    builder.switch_to_block(cont_blk);
    builder.seal_block(cont_blk);
    builder.block_params(cont_blk)[0]
}

pub fn emit_packed_array_read_inbounds_from_meta(
    builder: &mut cranelift_frontend::FunctionBuilder,
    index_i64: cranelift_codegen::ir::Value,
    packed_data: cranelift_codegen::ir::Value,
    m: cranelift_codegen::ir::MemFlags,
) -> cranelift_codegen::ir::Value {
    use cranelift_codegen::ir::{types::F64, types::I64, InstBuilder};

    let eight = builder.ins().iconst(I64, 8);
    let elem_off = builder.ins().imul(index_i64, eight);
    let elem_addr = builder.ins().iadd(packed_data, elem_off);
    builder.ins().load(F64, m, elem_addr, 0)
}

pub fn emit_packed_array_write_inbounds_from_meta(
    builder: &mut cranelift_frontend::FunctionBuilder,
    index_i64: cranelift_codegen::ir::Value,
    packed_data: cranelift_codegen::ir::Value,
    value_f64: cranelift_codegen::ir::Value,
    m: cranelift_codegen::ir::MemFlags,
) {
    use cranelift_codegen::ir::{types::I64, InstBuilder};

    let eight = builder.ins().iconst(I64, 8);
    let elem_off = builder.ins().imul(index_i64, eight);
    let elem_addr = builder.ins().iadd(packed_data, elem_off);
    builder.ins().store(m, value_f64, elem_addr, 0);
}

pub fn build_packed_array_write_probe_module() -> Result<extern "C" fn(i64, i64, f64), String> {
    use cranelift_codegen::ir::{
        types::{F64, I64},
        AbiParam, Function, InstBuilder, MemFlags, Signature, UserFuncName,
    };
    use cranelift_codegen::isa::CallConv;
    use cranelift_codegen::settings::{self, Configurable};
    use cranelift_codegen::Context;
    use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
    use cranelift_jit::{JITBuilder, JITModule};
    use cranelift_module::{Linkage, Module};

    let mut flag_builder = settings::builder();
    flag_builder
        .set("use_colocated_libcalls", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    flag_builder
        .set("is_pic", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    let isa_builder = cranelift_native::builder().map_err(|e| format!("isa: {e}"))?;
    let isa = isa_builder
        .finish(settings::Flags::new(flag_builder))
        .map_err(|e| format!("isa: {e:?}"))?;
    let jit_builder = JITBuilder::with_isa(isa, cranelift_module::default_libcall_names());
    let mut module = JITModule::new(jit_builder);

    let mut sig = Signature::new(CallConv::SystemV);
    sig.params.push(AbiParam::new(I64));
    sig.params.push(AbiParam::new(I64));
    sig.params.push(AbiParam::new(F64));

    let func_id = module
        .declare_function("packed_array_write_probe", Linkage::Export, &sig)
        .map_err(|e| format!("declare_function: {e}"))?;

    let mut ctx = Context::new();
    ctx.func = Function::with_name_signature(UserFuncName::user(0, 0), sig);

    let mut fb_ctx = FunctionBuilderContext::new();
    {
        let mut builder = FunctionBuilder::new(&mut ctx.func, &mut fb_ctx);
        let entry = builder.create_block();
        builder.append_block_params_for_function_params(entry);
        builder.switch_to_block(entry);
        builder.seal_block(entry);
        let params: Vec<_> = builder.block_params(entry).to_vec();
        emit_packed_array_write_inbounds_from_meta(
            &mut builder,
            params[1],
            params[0],
            params[2],
            MemFlags::trusted(),
        );
        builder.ins().return_(&[]);
        builder.finalize();
    }

    module
        .define_function(func_id, &mut ctx)
        .map_err(|e| format!("define_function: {e}"))?;
    module
        .finalize_definitions()
        .map_err(|e| format!("finalize_definitions: {e}"))?;
    let raw = module.get_finalized_function(func_id);
    let f: extern "C" fn(i64, i64, f64) = unsafe { std::mem::transmute(raw) };
    Box::leak(Box::new(module));
    Ok(f)
}

pub fn build_fannkuch_active_row_writeback_pc_probe_module(
) -> Result<extern "C" fn(i64, i64, i64, i64, i64, i64, i64) -> i64, String> {
    use cranelift_codegen::ir::{
        types::I64, AbiParam, Function, InstBuilder, MemFlags, Signature, UserFuncName,
    };
    use cranelift_codegen::isa::CallConv;
    use cranelift_codegen::settings::{self, Configurable};
    use cranelift_codegen::Context;
    use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
    use cranelift_jit::{JITBuilder, JITModule};
    use cranelift_module::{Linkage, Module};

    let mut flag_builder = settings::builder();
    flag_builder
        .set("use_colocated_libcalls", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    flag_builder
        .set("is_pic", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    let isa_builder = cranelift_native::builder().map_err(|e| format!("isa: {e}"))?;
    let isa = isa_builder
        .finish(settings::Flags::new(flag_builder))
        .map_err(|e| format!("isa: {e:?}"))?;
    let jit_builder = JITBuilder::with_isa(isa, cranelift_module::default_libcall_names());
    let mut module = JITModule::new(jit_builder);

    let mut sig = Signature::new(CallConv::SystemV);
    for _ in 0..7 {
        sig.params.push(AbiParam::new(I64));
    }
    sig.returns.push(AbiParam::new(I64));

    let func_id = module
        .declare_function(
            "fannkuch_active_row_writeback_pc_probe",
            Linkage::Export,
            &sig,
        )
        .map_err(|e| format!("declare_function: {e}"))?;

    let mut ctx = Context::new();
    ctx.func = Function::with_name_signature(UserFuncName::user(0, 0), sig);

    let mut fb_ctx = FunctionBuilderContext::new();
    {
        let mut builder = FunctionBuilder::new(&mut ctx.func, &mut fb_ctx);
        let entry = builder.create_block();
        builder.append_block_params_for_function_params(entry);
        builder.switch_to_block(entry);
        builder.seal_block(entry);
        let params: Vec<_> = builder.block_params(entry).to_vec();
        let read_data = params[0];
        let write_data = params[1];
        let locals = params[2];
        let read_index = params[3];
        let write_index = params[4];
        let storeback_slot = params[5];
        let next_pc = params[6];
        let m = MemFlags::trusted();

        let value =
            emit_packed_array_read_inbounds_from_meta(&mut builder, read_index, read_data, m);
        emit_packed_array_write_inbounds_from_meta(&mut builder, write_index, write_data, value, m);

        let eight = builder.ins().iconst(I64, 8);
        let local_off = builder.ins().imul(storeback_slot, eight);
        let local_addr = builder.ins().iadd(locals, local_off);
        builder.ins().store(m, value, local_addr, 0);
        builder.ins().return_(&[next_pc]);
        builder.finalize();
    }

    module
        .define_function(func_id, &mut ctx)
        .map_err(|e| format!("define_function: {e}"))?;
    module
        .finalize_definitions()
        .map_err(|e| format!("finalize_definitions: {e}"))?;
    let raw = module.get_finalized_function(func_id);
    let f: extern "C" fn(i64, i64, i64, i64, i64, i64, i64) -> i64 =
        unsafe { std::mem::transmute(raw) };
    Box::leak(Box::new(module));
    Ok(f)
}

pub fn build_fannkuch_site314_active_row_probe_module(
) -> Result<extern "C" fn(i64, i64, i64, i64, i64) -> i64, String> {
    use cranelift_codegen::ir::{
        types::I64, AbiParam, Function, InstBuilder, MemFlags, Signature, UserFuncName,
    };
    use cranelift_codegen::isa::CallConv;
    use cranelift_codegen::settings::{self, Configurable};
    use cranelift_codegen::Context;
    use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
    use cranelift_jit::{JITBuilder, JITModule};
    use cranelift_module::{Linkage, Module};

    let mut flag_builder = settings::builder();
    flag_builder
        .set("use_colocated_libcalls", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    flag_builder
        .set("is_pic", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    let isa_builder = cranelift_native::builder().map_err(|e| format!("isa: {e}"))?;
    let isa = isa_builder
        .finish(settings::Flags::new(flag_builder))
        .map_err(|e| format!("isa: {e:?}"))?;
    let jit_builder = JITBuilder::with_isa(isa, cranelift_module::default_libcall_names());
    let mut module = JITModule::new(jit_builder);

    let mut sig = Signature::new(CallConv::SystemV);
    for _ in 0..5 {
        sig.params.push(AbiParam::new(I64));
    }
    sig.returns.push(AbiParam::new(I64));

    let func_id = module
        .declare_function("fannkuch_site314_active_row_probe", Linkage::Export, &sig)
        .map_err(|e| format!("declare_function: {e}"))?;

    let mut ctx = Context::new();
    ctx.func = Function::with_name_signature(UserFuncName::user(0, 0), sig);

    let mut fb_ctx = FunctionBuilderContext::new();
    {
        let mut builder = FunctionBuilder::new(&mut ctx.func, &mut fb_ctx);
        let entry = builder.create_block();
        builder.append_block_params_for_function_params(entry);
        builder.switch_to_block(entry);
        builder.seal_block(entry);
        let params: Vec<_> = builder.block_params(entry).to_vec();
        let read_data = params[0];
        let write_data = params[1];
        let locals = params[2];
        let read_index = params[3];
        let write_index = params[4];
        let m = MemFlags::trusted();

        let value =
            emit_packed_array_read_inbounds_from_meta(&mut builder, read_index, read_data, m);
        emit_packed_array_write_inbounds_from_meta(&mut builder, write_index, write_data, value, m);

        let local_addr = builder.ins().iadd_imm(locals, 15 * 8);
        builder.ins().store(m, value, local_addr, 0);
        let next_pc = builder.ins().iconst(I64, 256);
        builder.ins().return_(&[next_pc]);
        builder.finalize();
    }

    module
        .define_function(func_id, &mut ctx)
        .map_err(|e| format!("define_function: {e}"))?;
    module
        .finalize_definitions()
        .map_err(|e| format!("finalize_definitions: {e}"))?;
    let raw = module.get_finalized_function(func_id);
    let f: extern "C" fn(i64, i64, i64, i64, i64) -> i64 = unsafe { std::mem::transmute(raw) };
    Box::leak(Box::new(module));
    Ok(f)
}

pub fn build_fannkuch_site314_receiver_temp_probe_module(
) -> Result<extern "C" fn(i64, i64, i64) -> i64, String> {
    use cranelift_codegen::ir::{
        types::{F64, I64},
        AbiParam, Function, InstBuilder, MemFlags, Signature, UserFuncName,
    };
    use cranelift_codegen::isa::CallConv;
    use cranelift_codegen::settings::{self, Configurable};
    use cranelift_codegen::Context;
    use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
    use cranelift_jit::{JITBuilder, JITModule};
    use cranelift_module::{Linkage, Module};

    let mut flag_builder = settings::builder();
    flag_builder
        .set("use_colocated_libcalls", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    flag_builder
        .set("is_pic", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    let isa_builder = cranelift_native::builder().map_err(|e| format!("isa: {e}"))?;
    let isa = isa_builder
        .finish(settings::Flags::new(flag_builder))
        .map_err(|e| format!("isa: {e:?}"))?;
    let jit_builder = JITBuilder::with_isa(isa, cranelift_module::default_libcall_names());
    let mut module = JITModule::new(jit_builder);

    let mut sig = Signature::new(CallConv::SystemV);
    for _ in 0..3 {
        sig.params.push(AbiParam::new(I64));
    }
    sig.returns.push(AbiParam::new(I64));

    let func_id = module
        .declare_function(
            "fannkuch_site314_receiver_temp_probe",
            Linkage::Export,
            &sig,
        )
        .map_err(|e| format!("declare_function: {e}"))?;

    let mut ctx = Context::new();
    ctx.func = Function::with_name_signature(UserFuncName::user(0, 0), sig);

    let mut fb_ctx = FunctionBuilderContext::new();
    {
        let mut builder = FunctionBuilder::new(&mut ctx.func, &mut fb_ctx);
        let entry = builder.create_block();
        builder.append_block_params_for_function_params(entry);
        builder.switch_to_block(entry);
        builder.seal_block(entry);
        let params: Vec<_> = builder.block_params(entry).to_vec();
        let receiver_data_table = params[0];
        let locals = params[1];
        let scalar = params[2];
        let m = MemFlags::trusted();

        let write_data = builder.ins().load(I64, m, receiver_data_table, 1 * 8);
        let read_data = builder.ins().load(I64, m, receiver_data_table, 2 * 8);
        let value = emit_packed_array_read_inbounds_from_meta(&mut builder, scalar, read_data, m);
        emit_packed_array_write_inbounds_from_meta(&mut builder, scalar, write_data, value, m);

        let one = builder.ins().iconst(I64, 1);
        let next_induction = builder.ins().iadd(scalar, one);
        let pre_tmp = builder.ins().fcvt_from_sint(F64, scalar);
        let post_tmp = builder.ins().fcvt_from_sint(F64, next_induction);
        builder.ins().store(m, post_tmp, locals, 15 * 8);
        builder.ins().store(m, pre_tmp, locals, 16 * 8);
        builder.ins().store(m, post_tmp, locals, 17 * 8);

        let next_pc = builder.ins().iconst(I64, 256);
        builder.ins().return_(&[next_pc]);
        builder.finalize();
    }

    module
        .define_function(func_id, &mut ctx)
        .map_err(|e| format!("define_function: {e}"))?;
    module
        .finalize_definitions()
        .map_err(|e| format!("finalize_definitions: {e}"))?;
    let raw = module.get_finalized_function(func_id);
    let f: extern "C" fn(i64, i64, i64) -> i64 = unsafe { std::mem::transmute(raw) };
    Box::leak(Box::new(module));
    Ok(f)
}

pub fn build_fannkuch_site314_wide_loop_probe_module(
) -> Result<extern "C" fn(i64, i64, i64, i64) -> i64, String> {
    use cranelift_codegen::ir::{
        condcodes::IntCC,
        types::{F64, I64},
        AbiParam, Function, InstBuilder, MemFlags, Signature, UserFuncName,
    };
    use cranelift_codegen::isa::CallConv;
    use cranelift_codegen::settings::{self, Configurable};
    use cranelift_codegen::Context;
    use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
    use cranelift_jit::{JITBuilder, JITModule};
    use cranelift_module::{Linkage, Module};

    let mut flag_builder = settings::builder();
    flag_builder
        .set("use_colocated_libcalls", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    flag_builder
        .set("is_pic", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    let isa_builder = cranelift_native::builder().map_err(|e| format!("isa: {e}"))?;
    let isa = isa_builder
        .finish(settings::Flags::new(flag_builder))
        .map_err(|e| format!("isa: {e:?}"))?;
    let jit_builder = JITBuilder::with_isa(isa, cranelift_module::default_libcall_names());
    let mut module = JITModule::new(jit_builder);

    let mut sig = Signature::new(CallConv::SystemV);
    for _ in 0..4 {
        sig.params.push(AbiParam::new(I64));
    }
    sig.returns.push(AbiParam::new(I64));

    let func_id = module
        .declare_function("fannkuch_site314_wide_loop_probe", Linkage::Export, &sig)
        .map_err(|e| format!("declare_function: {e}"))?;

    let mut ctx = Context::new();
    ctx.func = Function::with_name_signature(UserFuncName::user(0, 0), sig);

    let mut fb_ctx = FunctionBuilderContext::new();
    {
        let mut builder = FunctionBuilder::new(&mut ctx.func, &mut fb_ctx);
        let entry = builder.create_block();
        let loop_header = builder.create_block();
        let loop_body = builder.create_block();
        let done = builder.create_block();
        builder.append_block_params_for_function_params(entry);
        builder.append_block_param(loop_header, I64);
        builder.append_block_param(loop_body, I64);
        builder.append_block_param(done, I64);
        builder.append_block_param(done, I64);
        builder.switch_to_block(entry);
        builder.seal_block(entry);
        let params: Vec<_> = builder.block_params(entry).to_vec();
        let receiver_data_table = params[0];
        let locals = params[1];
        let scalar = params[2];
        let bound = params[3];
        let m = MemFlags::trusted();

        builder.ins().jump(loop_header, &[scalar]);
        builder.switch_to_block(loop_header);
        let i = builder.block_params(loop_header)[0];
        let keep_going = builder.ins().icmp(IntCC::SignedLessThan, i, bound);
        builder
            .ins()
            .brif(keep_going, loop_body, &[i], done, &[i, bound]);

        builder.switch_to_block(loop_body);
        let i_body = builder.block_params(loop_body)[0];
        let write_data = builder.ins().load(I64, m, receiver_data_table, 1 * 8);
        let read_data = builder.ins().load(I64, m, receiver_data_table, 2 * 8);
        let value = emit_packed_array_read_inbounds_from_meta(&mut builder, i_body, read_data, m);
        emit_packed_array_write_inbounds_from_meta(&mut builder, i_body, write_data, value, m);
        let one = builder.ins().iconst(I64, 1);
        let next_i = builder.ins().iadd(i_body, one);
        builder.ins().jump(loop_header, &[next_i]);
        builder.seal_block(loop_body);

        builder.switch_to_block(done);
        let terminal_i = builder.block_params(done)[0];
        let terminal_bound = builder.block_params(done)[1];
        let pre_i = builder.ins().iadd_imm(terminal_i, -1);
        let pre_tmp = builder.ins().fcvt_from_sint(F64, pre_i);
        let post_tmp = builder.ins().fcvt_from_sint(F64, terminal_i);
        let bound_tmp = builder.ins().fcvt_from_sint(F64, terminal_bound);
        builder.ins().store(m, bound_tmp, locals, 15 * 8);
        builder.ins().store(m, pre_tmp, locals, 16 * 8);
        builder.ins().store(m, post_tmp, locals, 17 * 8);
        let next_pc = builder.ins().iconst(I64, 319);
        builder.ins().return_(&[next_pc]);
        builder.seal_block(loop_header);
        builder.seal_block(done);
        builder.finalize();
    }

    module
        .define_function(func_id, &mut ctx)
        .map_err(|e| format!("define_function: {e}"))?;
    module
        .finalize_definitions()
        .map_err(|e| format!("finalize_definitions: {e}"))?;
    let raw = module.get_finalized_function(func_id);
    let f: extern "C" fn(i64, i64, i64, i64) -> i64 = unsafe { std::mem::transmute(raw) };
    Box::leak(Box::new(module));
    Ok(f)
}

pub fn build_fannkuch_site721_receiver_temp_probe_module(
) -> Result<extern "C" fn(i64, i64, i64) -> i64, String> {
    use cranelift_codegen::ir::{
        condcodes::IntCC,
        types::{F64, I64},
        AbiParam, Function, InstBuilder, MemFlags, Signature, UserFuncName,
    };
    use cranelift_codegen::isa::CallConv;
    use cranelift_codegen::settings::{self, Configurable};
    use cranelift_codegen::Context;
    use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
    use cranelift_jit::{JITBuilder, JITModule};
    use cranelift_module::{Linkage, Module};

    let mut flag_builder = settings::builder();
    flag_builder
        .set("use_colocated_libcalls", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    flag_builder
        .set("is_pic", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    let isa_builder = cranelift_native::builder().map_err(|e| format!("isa: {e}"))?;
    let isa = isa_builder
        .finish(settings::Flags::new(flag_builder))
        .map_err(|e| format!("isa: {e:?}"))?;
    let jit_builder = JITBuilder::with_isa(isa, cranelift_module::default_libcall_names());
    let mut module = JITModule::new(jit_builder);

    let mut sig = Signature::new(CallConv::SystemV);
    for _ in 0..3 {
        sig.params.push(AbiParam::new(I64));
    }
    sig.returns.push(AbiParam::new(I64));

    let func_id = module
        .declare_function(
            "fannkuch_site721_receiver_temp_probe",
            Linkage::Export,
            &sig,
        )
        .map_err(|e| format!("declare_function: {e}"))?;

    let mut ctx = Context::new();
    ctx.func = Function::with_name_signature(UserFuncName::user(0, 0), sig);

    let mut fb_ctx = FunctionBuilderContext::new();
    {
        let mut builder = FunctionBuilder::new(&mut ctx.func, &mut fb_ctx);
        let entry = builder.create_block();
        builder.append_block_params_for_function_params(entry);
        builder.switch_to_block(entry);
        builder.seal_block(entry);
        let params: Vec<_> = builder.block_params(entry).to_vec();
        let receiver_data_table = params[0];
        let locals = params[1];
        let scalar = params[2];
        let m = MemFlags::trusted();

        let receiver_data = builder.ins().load(I64, m, receiver_data_table, 2 * 8);
        let bound_f64 = builder.ins().load(F64, m, locals, 4 * 8);
        let bound_value = builder.ins().fcvt_to_sint(I64, bound_f64);
        let one = builder.ins().iconst(I64, 1);
        let next_induction = builder.ins().iadd(scalar, one);
        let value = emit_packed_array_read_inbounds_from_meta(
            &mut builder,
            next_induction,
            receiver_data,
            m,
        );
        emit_packed_array_write_inbounds_from_meta(&mut builder, scalar, receiver_data, value, m);

        let pre_tmp = builder.ins().fcvt_from_sint(F64, scalar);
        let post_tmp = builder.ins().fcvt_from_sint(F64, next_induction);
        builder.ins().store(m, post_tmp, locals, 28 * 8);
        builder.ins().store(m, pre_tmp, locals, 29 * 8);
        builder.ins().store(m, post_tmp, locals, 30 * 8);

        let active_pc = builder.ins().iconst(I64, 666);
        let terminal_pc = builder.ins().iconst(I64, 726);
        let still_active = builder
            .ins()
            .icmp(IntCC::SignedLessThan, next_induction, bound_value);
        let next_pc = builder.ins().select(still_active, active_pc, terminal_pc);
        builder.ins().return_(&[next_pc]);
        builder.finalize();
    }

    module
        .define_function(func_id, &mut ctx)
        .map_err(|e| format!("define_function: {e}"))?;
    module
        .finalize_definitions()
        .map_err(|e| format!("finalize_definitions: {e}"))?;
    let raw = module.get_finalized_function(func_id);
    let f: extern "C" fn(i64, i64, i64) -> i64 = unsafe { std::mem::transmute(raw) };
    Box::leak(Box::new(module));
    Ok(f)
}

pub fn build_fannkuch_site721_wide_loop_probe_module(
) -> Result<extern "C" fn(i64, i64, i64, i64) -> i64, String> {
    use cranelift_codegen::ir::{
        condcodes::IntCC,
        types::{F64, I64},
        AbiParam, Function, InstBuilder, MemFlags, Signature, UserFuncName,
    };
    use cranelift_codegen::isa::CallConv;
    use cranelift_codegen::settings::{self, Configurable};
    use cranelift_codegen::Context;
    use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
    use cranelift_jit::{JITBuilder, JITModule};
    use cranelift_module::{Linkage, Module};

    let mut flag_builder = settings::builder();
    flag_builder
        .set("use_colocated_libcalls", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    flag_builder
        .set("is_pic", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    let isa_builder = cranelift_native::builder().map_err(|e| format!("isa: {e}"))?;
    let isa = isa_builder
        .finish(settings::Flags::new(flag_builder))
        .map_err(|e| format!("isa: {e:?}"))?;
    let jit_builder = JITBuilder::with_isa(isa, cranelift_module::default_libcall_names());
    let mut module = JITModule::new(jit_builder);

    let mut sig = Signature::new(CallConv::SystemV);
    for _ in 0..4 {
        sig.params.push(AbiParam::new(I64));
    }
    sig.returns.push(AbiParam::new(I64));

    let func_id = module
        .declare_function("fannkuch_site721_wide_loop_probe", Linkage::Export, &sig)
        .map_err(|e| format!("declare_function: {e}"))?;

    let mut ctx = Context::new();
    ctx.func = Function::with_name_signature(UserFuncName::user(0, 0), sig);

    let mut fb_ctx = FunctionBuilderContext::new();
    {
        let mut builder = FunctionBuilder::new(&mut ctx.func, &mut fb_ctx);
        let entry = builder.create_block();
        let loop_header = builder.create_block();
        let loop_body = builder.create_block();
        let done = builder.create_block();
        builder.append_block_params_for_function_params(entry);
        builder.append_block_param(loop_header, I64);
        builder.append_block_param(loop_body, I64);
        builder.append_block_param(done, I64);
        builder.append_block_param(done, I64);
        builder.switch_to_block(entry);
        builder.seal_block(entry);
        let params: Vec<_> = builder.block_params(entry).to_vec();
        let receiver_data_table = params[0];
        let locals = params[1];
        let scalar = params[2];
        let bound = params[3];
        let m = MemFlags::trusted();

        builder.ins().jump(loop_header, &[scalar]);
        builder.switch_to_block(loop_header);
        let i = builder.block_params(loop_header)[0];
        let keep_going = builder.ins().icmp(IntCC::SignedLessThan, i, bound);
        builder
            .ins()
            .brif(keep_going, loop_body, &[i], done, &[i, bound]);

        builder.switch_to_block(loop_body);
        let i_body = builder.block_params(loop_body)[0];
        let receiver_data = builder.ins().load(I64, m, receiver_data_table, 2 * 8);
        let one = builder.ins().iconst(I64, 1);
        let read_index = builder.ins().iadd(i_body, one);
        let value =
            emit_packed_array_read_inbounds_from_meta(&mut builder, read_index, receiver_data, m);
        emit_packed_array_write_inbounds_from_meta(&mut builder, i_body, receiver_data, value, m);
        let next_i = builder.ins().iadd(i_body, one);
        builder.ins().jump(loop_header, &[next_i]);
        builder.seal_block(loop_body);

        builder.switch_to_block(done);
        let terminal_i = builder.block_params(done)[0];
        let terminal_bound = builder.block_params(done)[1];
        let pre_i = builder.ins().iadd_imm(terminal_i, -1);
        let pre_tmp = builder.ins().fcvt_from_sint(F64, pre_i);
        let post_tmp = builder.ins().fcvt_from_sint(F64, terminal_i);
        let bound_tmp = builder.ins().fcvt_from_sint(F64, terminal_bound);
        builder.ins().store(m, bound_tmp, locals, 28 * 8);
        builder.ins().store(m, pre_tmp, locals, 29 * 8);
        builder.ins().store(m, post_tmp, locals, 30 * 8);
        let next_pc = builder.ins().iconst(I64, 726);
        builder.ins().return_(&[next_pc]);
        builder.seal_block(loop_header);
        builder.seal_block(done);
        builder.finalize();
    }

    module
        .define_function(func_id, &mut ctx)
        .map_err(|e| format!("define_function: {e}"))?;
    module
        .finalize_definitions()
        .map_err(|e| format!("finalize_definitions: {e}"))?;
    let raw = module.get_finalized_function(func_id);
    let f: extern "C" fn(i64, i64, i64, i64) -> i64 = unsafe { std::mem::transmute(raw) };
    Box::leak(Box::new(module));
    Ok(f)
}

pub fn build_fannkuch_site485_swap_trip_probe_module(
) -> Result<extern "C" fn(i64, i64, i64, i64, i64) -> i64, String> {
    use cranelift_codegen::ir::{
        condcodes::IntCC,
        types::{F64, I64},
        AbiParam, Function, InstBuilder, MemFlags, Signature, UserFuncName,
    };
    use cranelift_codegen::isa::CallConv;
    use cranelift_codegen::settings::{self, Configurable};
    use cranelift_codegen::Context;
    use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
    use cranelift_jit::{JITBuilder, JITModule};
    use cranelift_module::{Linkage, Module};

    let mut flag_builder = settings::builder();
    flag_builder
        .set("use_colocated_libcalls", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    flag_builder
        .set("is_pic", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    let isa_builder = cranelift_native::builder().map_err(|e| format!("isa: {e}"))?;
    let isa = isa_builder
        .finish(settings::Flags::new(flag_builder))
        .map_err(|e| format!("isa: {e:?}"))?;
    let jit_builder = JITBuilder::with_isa(isa, cranelift_module::default_libcall_names());
    let mut module = JITModule::new(jit_builder);

    let mut sig = Signature::new(CallConv::SystemV);
    for _ in 0..5 {
        sig.params.push(AbiParam::new(I64));
    }
    sig.returns.push(AbiParam::new(I64));

    let func_id = module
        .declare_function("fannkuch_site485_swap_trip_probe", Linkage::Export, &sig)
        .map_err(|e| format!("declare_function: {e}"))?;

    let mut ctx = Context::new();
    ctx.func = Function::with_name_signature(UserFuncName::user(0, 0), sig);

    let mut fb_ctx = FunctionBuilderContext::new();
    {
        let mut builder = FunctionBuilder::new(&mut ctx.func, &mut fb_ctx);
        let entry = builder.create_block();
        builder.append_block_params_for_function_params(entry);
        builder.switch_to_block(entry);
        builder.seal_block(entry);
        let params: Vec<_> = builder.block_params(entry).to_vec();
        let receiver_data_table = params[0];
        let locals = params[1];
        let scalar = params[2];
        let k_value = params[3];
        let bound_value = params[4];
        let m = MemFlags::trusted();

        let receiver_data = builder.ins().load(I64, m, receiver_data_table, 1 * 8);
        let right_index = builder.ins().isub(k_value, scalar);
        let left_value =
            emit_packed_array_read_inbounds_from_meta(&mut builder, scalar, receiver_data, m);
        let right_value =
            emit_packed_array_read_inbounds_from_meta(&mut builder, right_index, receiver_data, m);
        emit_packed_array_write_inbounds_from_meta(
            &mut builder,
            scalar,
            receiver_data,
            right_value,
            m,
        );
        emit_packed_array_write_inbounds_from_meta(
            &mut builder,
            right_index,
            receiver_data,
            left_value,
            m,
        );

        let one = builder.ins().iconst(I64, 1);
        let next_induction = builder.ins().iadd(scalar, one);
        let scalar_tmp = builder.ins().fcvt_from_sint(F64, scalar);
        let post_tmp = builder.ins().fcvt_from_sint(F64, next_induction);
        builder.ins().store(m, left_value, locals, 20 * 8);
        builder.ins().store(m, scalar_tmp, locals, 21 * 8);
        builder.ins().store(m, post_tmp, locals, 22 * 8);
        builder.ins().store(m, post_tmp, locals, 19 * 8);

        let active_pc = builder.ins().iconst(I64, 394);
        let terminal_pc = builder.ins().iconst(I64, 490);
        let still_active = builder
            .ins()
            .icmp(IntCC::SignedLessThan, next_induction, bound_value);
        let next_pc = builder.ins().select(still_active, active_pc, terminal_pc);
        builder.ins().return_(&[next_pc]);
        builder.finalize();
    }

    module
        .define_function(func_id, &mut ctx)
        .map_err(|e| format!("define_function: {e}"))?;
    module
        .finalize_definitions()
        .map_err(|e| format!("finalize_definitions: {e}"))?;
    let raw = module.get_finalized_function(func_id);
    let f: extern "C" fn(i64, i64, i64, i64, i64) -> i64 = unsafe { std::mem::transmute(raw) };
    Box::leak(Box::new(module));
    Ok(f)
}

pub fn build_fannkuch_post319_whole_region_probe_module(
) -> Result<extern "C" fn(i64, i64) -> i64, String> {
    use cranelift_codegen::ir::{
        condcodes::IntCC,
        types::{F64, I64},
        AbiParam, Function, InstBuilder, MemFlags, Signature, UserFuncName,
    };
    use cranelift_codegen::isa::CallConv;
    use cranelift_codegen::settings::{self, Configurable};
    use cranelift_codegen::Context;
    use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
    use cranelift_jit::{JITBuilder, JITModule};
    use cranelift_module::{Linkage, Module};

    let mut flag_builder = settings::builder();
    flag_builder
        .set("use_colocated_libcalls", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    flag_builder
        .set("is_pic", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    let isa_builder = cranelift_native::builder().map_err(|e| format!("isa: {e}"))?;
    let isa = isa_builder
        .finish(settings::Flags::new(flag_builder))
        .map_err(|e| format!("isa: {e:?}"))?;
    let jit_builder = JITBuilder::with_isa(isa, cranelift_module::default_libcall_names());
    let mut module = JITModule::new(jit_builder);

    let mut sig = Signature::new(CallConv::SystemV);
    for _ in 0..2 {
        sig.params.push(AbiParam::new(I64));
    }
    sig.returns.push(AbiParam::new(I64));

    let func_id = module
        .declare_function("fannkuch_post319_whole_region_probe", Linkage::Export, &sig)
        .map_err(|e| format!("declare_function: {e}"))?;

    let mut ctx = Context::new();
    ctx.func = Function::with_name_signature(UserFuncName::user(0, 0), sig);

    let mut fb_ctx = FunctionBuilderContext::new();
    {
        let mut builder = FunctionBuilder::new(&mut ctx.func, &mut fb_ctx);
        let entry = builder.create_block();
        let outer_header = builder.create_block();
        let reverse_header = builder.create_block();
        let reverse_body = builder.create_block();
        let outer_continue = builder.create_block();
        let done = builder.create_block();
        builder.append_block_params_for_function_params(entry);
        builder.append_block_param(outer_header, I64);
        builder.append_block_param(reverse_header, I64);
        builder.append_block_param(reverse_header, I64);
        builder.append_block_param(reverse_header, I64);
        builder.append_block_param(reverse_body, I64);
        builder.append_block_param(reverse_body, I64);
        builder.append_block_param(reverse_body, I64);
        builder.append_block_param(outer_continue, I64);
        builder.append_block_param(outer_continue, I64);
        builder.append_block_param(done, I64);
        builder.append_block_param(done, I64);
        builder.append_block_param(done, I64);
        builder.switch_to_block(entry);
        builder.seal_block(entry);
        let params: Vec<_> = builder.block_params(entry).to_vec();
        let receiver_data_table = params[0];
        let locals = params[1];
        let m = MemFlags::trusted();
        let zero = builder.ins().iconst(I64, 0);
        let perm_data = builder.ins().load(I64, m, receiver_data_table, 1 * 8);

        builder.ins().jump(outer_header, &[zero]);

        builder.switch_to_block(outer_header);
        let flips = builder.block_params(outer_header)[0];
        let k_f64 = emit_packed_array_read_inbounds_from_meta(&mut builder, zero, perm_data, m);
        let k_value = builder.ins().fcvt_to_sint(I64, k_f64);
        let active = builder.ins().icmp_imm(IntCC::NotEqual, k_value, 0);
        builder.ins().brif(
            active,
            reverse_header,
            &[flips, k_value, zero],
            done,
            &[flips, k_value, zero],
        );

        builder.switch_to_block(reverse_header);
        let flips_in = builder.block_params(reverse_header)[0];
        let k_in = builder.block_params(reverse_header)[1];
        let i = builder.block_params(reverse_header)[2];
        let bound_plus = builder.ins().iadd_imm(k_in, 1);
        let bound = builder.ins().sshr_imm(bound_plus, 1);
        let keep_reversing = builder.ins().icmp(IntCC::SignedLessThan, i, bound);
        builder.ins().brif(
            keep_reversing,
            reverse_body,
            &[flips_in, k_in, i],
            outer_continue,
            &[flips_in, k_in],
        );

        builder.switch_to_block(reverse_body);
        let flips_body = builder.block_params(reverse_body)[0];
        let k_body = builder.block_params(reverse_body)[1];
        let i_body = builder.block_params(reverse_body)[2];
        let right_index = builder.ins().isub(k_body, i_body);
        let left_value =
            emit_packed_array_read_inbounds_from_meta(&mut builder, i_body, perm_data, m);
        let right_value =
            emit_packed_array_read_inbounds_from_meta(&mut builder, right_index, perm_data, m);
        emit_packed_array_write_inbounds_from_meta(&mut builder, i_body, perm_data, right_value, m);
        emit_packed_array_write_inbounds_from_meta(
            &mut builder,
            right_index,
            perm_data,
            left_value,
            m,
        );
        let next_i = builder.ins().iadd_imm(i_body, 1);
        builder
            .ins()
            .jump(reverse_header, &[flips_body, k_body, next_i]);
        builder.seal_block(reverse_body);

        builder.switch_to_block(outer_continue);
        let flips_before_inc = builder.block_params(outer_continue)[0];
        let k_finished = builder.block_params(outer_continue)[1];
        let next_flips = builder.ins().iadd_imm(flips_before_inc, 1);
        builder.ins().jump(outer_header, &[next_flips]);
        builder.seal_block(outer_continue);

        builder.switch_to_block(done);
        let final_flips = builder.block_params(done)[0];
        let final_k = builder.block_params(done)[1];
        let final_i = builder.block_params(done)[2];
        let final_flips_f64 = builder.ins().fcvt_from_sint(F64, final_flips);
        let final_k_f64 = builder.ins().fcvt_from_sint(F64, final_k);
        let final_i_f64 = builder.ins().fcvt_from_sint(F64, final_i);
        let one = builder.ins().iconst(I64, 1);
        let final_k_plus_one = builder.ins().iadd(final_k, one);
        let final_k2 = builder.ins().sshr_imm(final_k_plus_one, 1);
        let final_k2_f64 = builder.ins().fcvt_from_sint(F64, final_k2);
        builder.ins().store(m, final_flips_f64, locals, 11 * 8);
        builder.ins().store(m, final_k_f64, locals, 12 * 8);
        builder.ins().store(m, final_k2_f64, locals, 18 * 8);
        builder.ins().store(m, final_i_f64, locals, 19 * 8);
        builder.ins().store(m, final_flips_f64, locals, 24 * 8);
        let next_pc = builder.ins().iconst(I64, 517);
        builder.ins().return_(&[next_pc]);
        builder.seal_block(outer_header);
        builder.seal_block(reverse_header);
        builder.seal_block(done);
        builder.finalize();
        let _ = k_finished;
    }

    module
        .define_function(func_id, &mut ctx)
        .map_err(|e| format!("define_function: {e}"))?;
    module
        .finalize_definitions()
        .map_err(|e| format!("finalize_definitions: {e}"))?;
    let raw = module.get_finalized_function(func_id);
    let f: extern "C" fn(i64, i64) -> i64 = unsafe { std::mem::transmute(raw) };
    Box::leak(Box::new(module));
    Ok(f)
}

pub fn build_fannkuch_permutation_advance_probe_module(
) -> Result<extern "C" fn(i64, i64) -> i64, String> {
    use cranelift_codegen::ir::{
        condcodes::{FloatCC, IntCC},
        types::{F64, I64},
        AbiParam, Function, InstBuilder, MemFlags, Signature, UserFuncName,
    };
    use cranelift_codegen::isa::CallConv;
    use cranelift_codegen::settings::{self, Configurable};
    use cranelift_codegen::Context;
    use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
    use cranelift_jit::{JITBuilder, JITModule};
    use cranelift_module::{Linkage, Module};

    let mut flag_builder = settings::builder();
    flag_builder
        .set("use_colocated_libcalls", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    flag_builder
        .set("is_pic", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    let isa_builder = cranelift_native::builder().map_err(|e| format!("isa: {e}"))?;
    let isa = isa_builder
        .finish(settings::Flags::new(flag_builder))
        .map_err(|e| format!("isa: {e:?}"))?;
    let jit_builder = JITBuilder::with_isa(isa, cranelift_module::default_libcall_names());
    let mut module = JITModule::new(jit_builder);

    let mut sig = Signature::new(CallConv::SystemV);
    for _ in 0..2 {
        sig.params.push(AbiParam::new(I64));
    }
    sig.returns.push(AbiParam::new(I64));

    let func_id = module
        .declare_function("fannkuch_permutation_advance_probe", Linkage::Export, &sig)
        .map_err(|e| format!("declare_function: {e}"))?;

    let mut ctx = Context::new();
    ctx.func = Function::with_name_signature(UserFuncName::user(0, 0), sig);

    let mut fb_ctx = FunctionBuilderContext::new();
    {
        let mut builder = FunctionBuilder::new(&mut ctx.func, &mut fb_ctx);
        let entry = builder.create_block();
        let header = builder.create_block();
        let shift_header = builder.create_block();
        let shift_body = builder.create_block();
        let after_shift = builder.create_block();
        let break_done = builder.create_block();
        let return_done = builder.create_block();
        builder.append_block_params_for_function_params(entry);
        builder.append_block_param(header, I64);
        builder.append_block_param(shift_header, I64);
        builder.append_block_param(shift_header, I64);
        builder.append_block_param(shift_header, F64);
        builder.append_block_param(shift_body, I64);
        builder.append_block_param(shift_body, I64);
        builder.append_block_param(shift_body, F64);
        builder.append_block_param(after_shift, I64);
        builder.append_block_param(after_shift, F64);
        builder.append_block_param(break_done, I64);
        builder.append_block_param(break_done, F64);
        builder.append_block_param(break_done, I64);
        builder.append_block_param(return_done, I64);

        builder.switch_to_block(entry);
        builder.seal_block(entry);
        let params: Vec<_> = builder.block_params(entry).to_vec();
        let receiver_data_table = params[0];
        let locals = params[1];
        let m = MemFlags::trusted();
        let perm1_data = builder.ins().load(I64, m, receiver_data_table, 2 * 8);
        let count_data = builder.ins().load(I64, m, receiver_data_table, 3 * 8);
        let n_f64 = builder.ins().load(F64, m, locals, 0 * 8);
        let n_value = builder.ins().fcvt_to_sint(I64, n_f64);
        let r_f64 = builder.ins().load(F64, m, locals, 4 * 8);
        let r_value = builder.ins().fcvt_to_sint(I64, r_f64);
        builder.ins().jump(header, &[r_value]);

        builder.switch_to_block(header);
        let r = builder.block_params(header)[0];
        let at_return = builder.ins().icmp(IntCC::Equal, r, n_value);
        let zero = builder.ins().iconst(I64, 0);
        let perm0 = emit_packed_array_read_inbounds_from_meta(&mut builder, zero, perm1_data, m);
        builder.ins().brif(
            at_return,
            return_done,
            &[r],
            shift_header,
            &[r, zero, perm0],
        );

        builder.switch_to_block(shift_header);
        let r_shift = builder.block_params(shift_header)[0];
        let i = builder.block_params(shift_header)[1];
        let perm0_shift = builder.block_params(shift_header)[2];
        let keep_shifting = builder.ins().icmp(IntCC::SignedLessThan, i, r_shift);
        builder.ins().brif(
            keep_shifting,
            shift_body,
            &[r_shift, i, perm0_shift],
            after_shift,
            &[r_shift, perm0_shift],
        );

        builder.switch_to_block(shift_body);
        let r_body = builder.block_params(shift_body)[0];
        let i_body = builder.block_params(shift_body)[1];
        let perm0_body = builder.block_params(shift_body)[2];
        let next_i = builder.ins().iadd_imm(i_body, 1);
        let shifted =
            emit_packed_array_read_inbounds_from_meta(&mut builder, next_i, perm1_data, m);
        emit_packed_array_write_inbounds_from_meta(&mut builder, i_body, perm1_data, shifted, m);
        builder
            .ins()
            .jump(shift_header, &[r_body, next_i, perm0_body]);
        builder.seal_block(shift_body);

        builder.switch_to_block(after_shift);
        let r_after = builder.block_params(after_shift)[0];
        let perm0_after = builder.block_params(after_shift)[1];
        emit_packed_array_write_inbounds_from_meta(
            &mut builder,
            r_after,
            perm1_data,
            perm0_after,
            m,
        );
        let count_value =
            emit_packed_array_read_inbounds_from_meta(&mut builder, r_after, count_data, m);
        let one_f64 = builder.ins().f64const(1.0);
        let decremented = builder.ins().fsub(count_value, one_f64);
        emit_packed_array_write_inbounds_from_meta(
            &mut builder,
            r_after,
            count_data,
            decremented,
            m,
        );
        let zero_f64 = builder.ins().f64const(0.0);
        let should_break = builder
            .ins()
            .fcmp(FloatCC::GreaterThan, decremented, zero_f64);
        let next_r = builder.ins().iadd_imm(r_after, 1);
        builder.ins().brif(
            should_break,
            break_done,
            &[r_after, perm0_after, r_after],
            header,
            &[next_r],
        );
        builder.seal_block(after_shift);

        builder.switch_to_block(break_done);
        let final_r = builder.block_params(break_done)[0];
        let final_perm0 = builder.block_params(break_done)[1];
        let final_i = builder.block_params(break_done)[2];
        let final_r_f64 = builder.ins().fcvt_from_sint(F64, final_r);
        let final_i_f64 = builder.ins().fcvt_from_sint(F64, final_i);
        builder.ins().store(m, final_r_f64, locals, 4 * 8);
        builder.ins().store(m, final_perm0, locals, 27 * 8);
        builder.ins().store(m, final_i_f64, locals, 28 * 8);
        let break_pc = builder.ins().iconst(I64, 841);
        builder.ins().return_(&[break_pc]);

        builder.switch_to_block(return_done);
        let return_r = builder.block_params(return_done)[0];
        let return_r_f64 = builder.ins().fcvt_from_sint(F64, return_r);
        builder.ins().store(m, return_r_f64, locals, 4 * 8);
        let return_pc = builder.ins().iconst(I64, 600);
        builder.ins().return_(&[return_pc]);

        builder.seal_block(header);
        builder.seal_block(shift_header);
        builder.seal_block(break_done);
        builder.seal_block(return_done);
        builder.finalize();
    }

    module
        .define_function(func_id, &mut ctx)
        .map_err(|e| format!("define_function: {e}"))?;
    module
        .finalize_definitions()
        .map_err(|e| format!("finalize_definitions: {e}"))?;
    let raw = module.get_finalized_function(func_id);
    let f: extern "C" fn(i64, i64) -> i64 = unsafe { std::mem::transmute(raw) };
    Box::leak(Box::new(module));
    Ok(f)
}

pub fn build_fannkuch_score_advance_probe_module() -> Result<extern "C" fn(i64, i64) -> i64, String>
{
    use cranelift_codegen::ir::{
        condcodes::{FloatCC, IntCC},
        types::{F64, I64},
        AbiParam, Function, InstBuilder, MemFlags, Signature, UserFuncName,
    };
    use cranelift_codegen::isa::CallConv;
    use cranelift_codegen::settings::{self, Configurable};
    use cranelift_codegen::Context;
    use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
    use cranelift_jit::{JITBuilder, JITModule};
    use cranelift_module::{Linkage, Module};

    let mut flag_builder = settings::builder();
    flag_builder
        .set("use_colocated_libcalls", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    flag_builder
        .set("is_pic", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    let isa_builder = cranelift_native::builder().map_err(|e| format!("isa: {e}"))?;
    let isa = isa_builder
        .finish(settings::Flags::new(flag_builder))
        .map_err(|e| format!("isa: {e:?}"))?;
    let jit_builder = JITBuilder::with_isa(isa, cranelift_module::default_libcall_names());
    let mut module = JITModule::new(jit_builder);

    let mut sig = Signature::new(CallConv::SystemV);
    for _ in 0..2 {
        sig.params.push(AbiParam::new(I64));
    }
    sig.returns.push(AbiParam::new(I64));

    let func_id = module
        .declare_function("fannkuch_score_advance_probe", Linkage::Export, &sig)
        .map_err(|e| format!("declare_function: {e}"))?;

    let mut ctx = Context::new();
    ctx.func = Function::with_name_signature(UserFuncName::user(0, 0), sig);

    let mut fb_ctx = FunctionBuilderContext::new();
    {
        let mut builder = FunctionBuilder::new(&mut ctx.func, &mut fb_ctx);
        let entry = builder.create_block();
        let header = builder.create_block();
        let shift_header = builder.create_block();
        let shift_body = builder.create_block();
        let after_shift = builder.create_block();
        let break_done = builder.create_block();
        let return_done = builder.create_block();
        builder.append_block_params_for_function_params(entry);
        builder.append_block_param(header, I64);
        builder.append_block_param(shift_header, I64);
        builder.append_block_param(shift_header, I64);
        builder.append_block_param(shift_header, F64);
        builder.append_block_param(shift_body, I64);
        builder.append_block_param(shift_body, I64);
        builder.append_block_param(shift_body, F64);
        builder.append_block_param(after_shift, I64);
        builder.append_block_param(after_shift, F64);
        builder.append_block_param(break_done, I64);
        builder.append_block_param(break_done, F64);
        builder.append_block_param(break_done, I64);
        builder.append_block_param(return_done, I64);

        builder.switch_to_block(entry);
        builder.seal_block(entry);
        let params: Vec<_> = builder.block_params(entry).to_vec();
        let receiver_data_table = params[0];
        let locals = params[1];
        let m = MemFlags::trusted();
        let perm1_data = builder.ins().load(I64, m, receiver_data_table, 2 * 8);
        let count_data = builder.ins().load(I64, m, receiver_data_table, 3 * 8);
        let n_f64 = builder.ins().load(F64, m, locals, 0 * 8);
        let n_value = builder.ins().fcvt_to_sint(I64, n_f64);
        let r_f64 = builder.ins().load(F64, m, locals, 4 * 8);
        let r_value = builder.ins().fcvt_to_sint(I64, r_f64);
        let max_flips = builder.ins().load(F64, m, locals, 5 * 8);
        let checksum = builder.ins().load(F64, m, locals, 6 * 8);
        let perm_count = builder.ins().load(F64, m, locals, 7 * 8);
        let flips = builder.ins().load(F64, m, locals, 11 * 8);
        let flips_gt_max = builder.ins().fcmp(FloatCC::GreaterThan, flips, max_flips);
        let next_max = builder.ins().select(flips_gt_max, flips, max_flips);
        let perm_count_i64 = builder.ins().fcvt_to_sint(I64, perm_count);
        let one_i64 = builder.ins().iconst(I64, 1);
        let parity = builder.ins().band(perm_count_i64, one_i64);
        let even = builder.ins().icmp_imm(IntCC::Equal, parity, 0);
        let neg_flips = builder.ins().fneg(flips);
        let signed_flips = builder.ins().select(even, flips, neg_flips);
        let next_checksum = builder.ins().fadd(checksum, signed_flips);
        let one_f64 = builder.ins().f64const(1.0);
        let next_perm_count = builder.ins().fadd(perm_count, one_f64);
        builder.ins().store(m, next_max, locals, 5 * 8);
        builder.ins().store(m, next_checksum, locals, 6 * 8);
        builder.ins().store(m, next_perm_count, locals, 7 * 8);
        builder.ins().store(m, perm_count, locals, 25 * 8);
        builder.ins().store(m, next_perm_count, locals, 26 * 8);
        builder.ins().jump(header, &[r_value]);

        builder.switch_to_block(header);
        let r = builder.block_params(header)[0];
        let at_return = builder.ins().icmp(IntCC::Equal, r, n_value);
        let zero = builder.ins().iconst(I64, 0);
        let perm0 = emit_packed_array_read_inbounds_from_meta(&mut builder, zero, perm1_data, m);
        builder.ins().brif(
            at_return,
            return_done,
            &[r],
            shift_header,
            &[r, zero, perm0],
        );

        builder.switch_to_block(shift_header);
        let r_shift = builder.block_params(shift_header)[0];
        let i = builder.block_params(shift_header)[1];
        let perm0_shift = builder.block_params(shift_header)[2];
        let keep_shifting = builder.ins().icmp(IntCC::SignedLessThan, i, r_shift);
        builder.ins().brif(
            keep_shifting,
            shift_body,
            &[r_shift, i, perm0_shift],
            after_shift,
            &[r_shift, perm0_shift],
        );

        builder.switch_to_block(shift_body);
        let r_body = builder.block_params(shift_body)[0];
        let i_body = builder.block_params(shift_body)[1];
        let perm0_body = builder.block_params(shift_body)[2];
        let next_i = builder.ins().iadd_imm(i_body, 1);
        let shifted =
            emit_packed_array_read_inbounds_from_meta(&mut builder, next_i, perm1_data, m);
        emit_packed_array_write_inbounds_from_meta(&mut builder, i_body, perm1_data, shifted, m);
        builder
            .ins()
            .jump(shift_header, &[r_body, next_i, perm0_body]);
        builder.seal_block(shift_body);

        builder.switch_to_block(after_shift);
        let r_after = builder.block_params(after_shift)[0];
        let perm0_after = builder.block_params(after_shift)[1];
        emit_packed_array_write_inbounds_from_meta(
            &mut builder,
            r_after,
            perm1_data,
            perm0_after,
            m,
        );
        let count_value =
            emit_packed_array_read_inbounds_from_meta(&mut builder, r_after, count_data, m);
        let decremented = builder.ins().fsub(count_value, one_f64);
        emit_packed_array_write_inbounds_from_meta(
            &mut builder,
            r_after,
            count_data,
            decremented,
            m,
        );
        let zero_f64 = builder.ins().f64const(0.0);
        let should_break = builder
            .ins()
            .fcmp(FloatCC::GreaterThan, decremented, zero_f64);
        let next_r = builder.ins().iadd_imm(r_after, 1);
        builder.ins().brif(
            should_break,
            break_done,
            &[r_after, perm0_after, r_after],
            header,
            &[next_r],
        );
        builder.seal_block(after_shift);

        builder.switch_to_block(break_done);
        let final_r = builder.block_params(break_done)[0];
        let final_perm0 = builder.block_params(break_done)[1];
        let final_i = builder.block_params(break_done)[2];
        let final_r_f64 = builder.ins().fcvt_from_sint(F64, final_r);
        let final_i_f64 = builder.ins().fcvt_from_sint(F64, final_i);
        builder.ins().store(m, final_r_f64, locals, 4 * 8);
        builder.ins().store(m, final_perm0, locals, 27 * 8);
        builder.ins().store(m, final_i_f64, locals, 28 * 8);
        let break_pc = builder.ins().iconst(I64, 841);
        builder.ins().return_(&[break_pc]);

        builder.switch_to_block(return_done);
        let return_r = builder.block_params(return_done)[0];
        let return_r_f64 = builder.ins().fcvt_from_sint(F64, return_r);
        builder.ins().store(m, return_r_f64, locals, 4 * 8);
        let return_pc = builder.ins().iconst(I64, 600);
        builder.ins().return_(&[return_pc]);

        builder.seal_block(header);
        builder.seal_block(shift_header);
        builder.seal_block(break_done);
        builder.seal_block(return_done);
        builder.finalize();
    }

    module
        .define_function(func_id, &mut ctx)
        .map_err(|e| format!("define_function: {e}"))?;
    module
        .finalize_definitions()
        .map_err(|e| format!("finalize_definitions: {e}"))?;
    let raw = module.get_finalized_function(func_id);
    let f: extern "C" fn(i64, i64) -> i64 = unsafe { std::mem::transmute(raw) };
    Box::leak(Box::new(module));
    Ok(f)
}

pub fn build_fannkuch_reset_tail_probe_module() -> Result<extern "C" fn(i64, i64) -> i64, String> {
    use cranelift_codegen::ir::{
        condcodes::IntCC,
        types::{F64, I64},
        AbiParam, Function, InstBuilder, MemFlags, Signature, UserFuncName,
    };
    use cranelift_codegen::isa::CallConv;
    use cranelift_codegen::settings::{self, Configurable};
    use cranelift_codegen::Context;
    use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
    use cranelift_jit::{JITBuilder, JITModule};
    use cranelift_module::{Linkage, Module};

    let mut flag_builder = settings::builder();
    flag_builder
        .set("use_colocated_libcalls", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    flag_builder
        .set("is_pic", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    let isa_builder = cranelift_native::builder().map_err(|e| format!("isa: {e}"))?;
    let isa = isa_builder
        .finish(settings::Flags::new(flag_builder))
        .map_err(|e| format!("isa: {e:?}"))?;
    let jit_builder = JITBuilder::with_isa(isa, cranelift_module::default_libcall_names());
    let mut module = JITModule::new(jit_builder);

    let mut sig = Signature::new(CallConv::SystemV);
    for _ in 0..2 {
        sig.params.push(AbiParam::new(I64));
    }
    sig.returns.push(AbiParam::new(I64));

    let func_id = module
        .declare_function("fannkuch_reset_tail_probe", Linkage::Export, &sig)
        .map_err(|e| format!("declare_function: {e}"))?;

    let mut ctx = Context::new();
    ctx.func = Function::with_name_signature(UserFuncName::user(0, 0), sig);

    let mut fb_ctx = FunctionBuilderContext::new();
    {
        let mut builder = FunctionBuilder::new(&mut ctx.func, &mut fb_ctx);
        let entry = builder.create_block();
        let count_header = builder.create_block();
        let count_body = builder.create_block();
        let copy_header = builder.create_block();
        let copy_body = builder.create_block();
        let done = builder.create_block();
        builder.append_block_params_for_function_params(entry);
        builder.append_block_param(count_header, I64);
        builder.append_block_param(count_body, I64);
        builder.append_block_param(copy_header, I64);
        builder.append_block_param(copy_body, I64);

        builder.switch_to_block(entry);
        builder.seal_block(entry);
        let params: Vec<_> = builder.block_params(entry).to_vec();
        let receiver_data_table = params[0];
        let locals = params[1];
        let m = MemFlags::trusted();
        let perm_data = builder.ins().load(I64, m, receiver_data_table, 1 * 8);
        let perm1_data = builder.ins().load(I64, m, receiver_data_table, 2 * 8);
        let count_data = builder.ins().load(I64, m, receiver_data_table, 3 * 8);
        let n_f64 = builder.ins().load(F64, m, locals, 0 * 8);
        let n_value = builder.ins().fcvt_to_sint(I64, n_f64);
        let r_f64 = builder.ins().load(F64, m, locals, 4 * 8);
        let r_value = builder.ins().fcvt_to_sint(I64, r_f64);
        builder.ins().jump(count_header, &[r_value]);

        builder.switch_to_block(count_header);
        let r = builder.block_params(count_header)[0];
        let refill = builder.ins().icmp_imm(IntCC::SignedGreaterThan, r, 1);
        let zero = builder.ins().iconst(I64, 0);
        builder
            .ins()
            .brif(refill, count_body, &[r], copy_header, &[zero]);

        builder.switch_to_block(count_body);
        let r_body = builder.block_params(count_body)[0];
        let index = builder.ins().iadd_imm(r_body, -1);
        let r_body_f64 = builder.ins().fcvt_from_sint(F64, r_body);
        emit_packed_array_write_inbounds_from_meta(&mut builder, index, count_data, r_body_f64, m);
        let next_r = builder.ins().iadd_imm(r_body, -1);
        builder.ins().jump(count_header, &[next_r]);
        builder.seal_block(count_body);

        builder.switch_to_block(copy_header);
        let i = builder.block_params(copy_header)[0];
        let copying = builder.ins().icmp(IntCC::SignedLessThan, i, n_value);
        builder.ins().brif(copying, copy_body, &[i], done, &[]);

        builder.switch_to_block(copy_body);
        let i_body = builder.block_params(copy_body)[0];
        let value = emit_packed_array_read_inbounds_from_meta(&mut builder, i_body, perm1_data, m);
        emit_packed_array_write_inbounds_from_meta(&mut builder, i_body, perm_data, value, m);
        let next_i = builder.ins().iadd_imm(i_body, 1);
        builder.ins().jump(copy_header, &[next_i]);
        builder.seal_block(copy_body);

        builder.switch_to_block(done);
        let one_f64 = builder.ins().f64const(1.0);
        builder.ins().store(m, one_f64, locals, 4 * 8);
        let next_pc = builder.ins().iconst(I64, 319);
        builder.ins().return_(&[next_pc]);

        builder.seal_block(count_header);
        builder.seal_block(copy_header);
        builder.seal_block(done);
        builder.finalize();
    }

    module
        .define_function(func_id, &mut ctx)
        .map_err(|e| format!("define_function: {e}"))?;
    module
        .finalize_definitions()
        .map_err(|e| format!("finalize_definitions: {e}"))?;
    let raw = module.get_finalized_function(func_id);
    let f: extern "C" fn(i64, i64) -> i64 = unsafe { std::mem::transmute(raw) };
    Box::leak(Box::new(module));
    Ok(f)
}

pub fn build_fannkuch_whole_body_probe_module() -> Result<extern "C" fn(i64, i64) -> i64, String> {
    use cranelift_codegen::ir::{
        condcodes::{FloatCC, IntCC},
        types::{F64, I64},
        AbiParam, Function, InstBuilder, MemFlags, Signature, UserFuncName,
    };
    use cranelift_codegen::isa::CallConv;
    use cranelift_codegen::settings::{self, Configurable};
    use cranelift_codegen::Context;
    use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
    use cranelift_jit::{JITBuilder, JITModule};
    use cranelift_module::{Linkage, Module};

    let mut flag_builder = settings::builder();
    flag_builder
        .set("use_colocated_libcalls", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    flag_builder
        .set("is_pic", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    flag_builder
        .set("opt_level", "speed")
        .map_err(|e| format!("flag: {e:?}"))?;
    let isa_builder = cranelift_native::builder().map_err(|e| format!("isa: {e}"))?;
    let isa = isa_builder
        .finish(settings::Flags::new(flag_builder))
        .map_err(|e| format!("isa: {e:?}"))?;
    let jit_builder = JITBuilder::with_isa(isa, cranelift_module::default_libcall_names());
    let mut module = JITModule::new(jit_builder);

    let mut sig = Signature::new(CallConv::SystemV);
    for _ in 0..2 {
        sig.params.push(AbiParam::new(I64));
    }
    sig.returns.push(AbiParam::new(I64));

    let func_id = module
        .declare_function("fannkuch_whole_body_probe", Linkage::Export, &sig)
        .map_err(|e| format!("declare_function: {e}"))?;

    let mut ctx = Context::new();
    ctx.func = Function::with_name_signature(UserFuncName::user(0, 0), sig);

    let mut fb_ctx = FunctionBuilderContext::new();
    {
        let mut builder = FunctionBuilder::new(&mut ctx.func, &mut fb_ctx);
        let entry = builder.create_block();
        let return_done = builder.create_block();
        let count_header = builder.create_block();
        let count_body = builder.create_block();
        let copy_header = builder.create_block();
        let flip_outer = builder.create_block();
        let reverse_header = builder.create_block();
        let reverse_body = builder.create_block();
        let reverse_after = builder.create_block();
        let score = builder.create_block();
        let advance_header = builder.create_block();
        let shift_header = builder.create_block();
        let shift_body = builder.create_block();
        let after_shift = builder.create_block();

        builder.append_block_params_for_function_params(entry);
        builder.append_block_param(return_done, I64);
        builder.append_block_param(return_done, I64);
        builder.append_block_param(return_done, I64);
        builder.append_block_param(return_done, I64);
        builder.append_block_param(count_header, I64);
        builder.append_block_param(count_header, I64);
        builder.append_block_param(count_header, I64);
        builder.append_block_param(count_header, I64);
        builder.append_block_param(count_body, I64);
        builder.append_block_param(count_body, I64);
        builder.append_block_param(count_body, I64);
        builder.append_block_param(count_body, I64);
        builder.append_block_param(copy_header, I64);
        builder.append_block_param(copy_header, I64);
        builder.append_block_param(copy_header, I64);
        builder.append_block_param(copy_header, I64);
        builder.append_block_param(copy_header, I64);
        builder.append_block_param(flip_outer, I64);
        builder.append_block_param(flip_outer, I64);
        builder.append_block_param(flip_outer, I64);
        builder.append_block_param(flip_outer, I64);
        builder.append_block_param(flip_outer, I64);
        builder.append_block_param(reverse_header, I64);
        builder.append_block_param(reverse_header, I64);
        builder.append_block_param(reverse_header, I64);
        builder.append_block_param(reverse_header, I64);
        builder.append_block_param(reverse_header, I64);
        builder.append_block_param(reverse_header, I64);
        builder.append_block_param(reverse_body, I64);
        builder.append_block_param(reverse_body, I64);
        builder.append_block_param(reverse_body, I64);
        builder.append_block_param(reverse_body, I64);
        builder.append_block_param(reverse_body, I64);
        builder.append_block_param(reverse_body, I64);
        builder.append_block_param(reverse_body, I64);
        builder.append_block_param(reverse_after, I64);
        builder.append_block_param(reverse_after, I64);
        builder.append_block_param(reverse_after, I64);
        builder.append_block_param(reverse_after, I64);
        builder.append_block_param(reverse_after, I64);
        builder.append_block_param(score, I64);
        builder.append_block_param(score, I64);
        builder.append_block_param(score, I64);
        builder.append_block_param(score, I64);
        builder.append_block_param(score, I64);
        builder.append_block_param(advance_header, I64);
        builder.append_block_param(advance_header, I64);
        builder.append_block_param(advance_header, I64);
        builder.append_block_param(advance_header, I64);
        builder.append_block_param(shift_header, I64);
        builder.append_block_param(shift_header, I64);
        builder.append_block_param(shift_header, I64);
        builder.append_block_param(shift_header, I64);
        builder.append_block_param(shift_header, F64);
        builder.append_block_param(shift_body, I64);
        builder.append_block_param(shift_body, I64);
        builder.append_block_param(shift_body, I64);
        builder.append_block_param(shift_body, I64);
        builder.append_block_param(shift_body, F64);
        builder.append_block_param(after_shift, I64);
        builder.append_block_param(after_shift, I64);
        builder.append_block_param(after_shift, I64);
        builder.append_block_param(after_shift, I64);
        builder.append_block_param(after_shift, F64);

        builder.switch_to_block(entry);
        builder.seal_block(entry);
        let params: Vec<_> = builder.block_params(entry).to_vec();
        let receiver_data_table = params[0];
        let locals = params[1];
        let m = MemFlags::trusted();
        let perm_data = builder.ins().load(I64, m, receiver_data_table, 1 * 8);
        let perm1_data = builder.ins().load(I64, m, receiver_data_table, 2 * 8);
        let count_data = builder.ins().load(I64, m, receiver_data_table, 3 * 8);
        let n_f64 = builder.ins().load(F64, m, locals, 0 * 8);
        let n = builder.ins().fcvt_to_sint(I64, n_f64);
        let r_f64 = builder.ins().load(F64, m, locals, 4 * 8);
        let r = builder.ins().fcvt_to_sint(I64, r_f64);
        let max_flips_f64 = builder.ins().load(F64, m, locals, 5 * 8);
        let max_flips = builder.ins().fcvt_to_sint(I64, max_flips_f64);
        let checksum_f64 = builder.ins().load(F64, m, locals, 6 * 8);
        let checksum = builder.ins().fcvt_to_sint(I64, checksum_f64);
        let perm_count_f64 = builder.ins().load(F64, m, locals, 7 * 8);
        let perm_count = builder.ins().fcvt_to_sint(I64, perm_count_f64);
        let n_positive = builder.ins().icmp_imm(IntCC::SignedGreaterThan, n, 0);
        builder.ins().brif(
            n_positive,
            count_header,
            &[r, max_flips, checksum, perm_count],
            return_done,
            &[r, max_flips, checksum, perm_count],
        );

        builder.switch_to_block(count_header);
        let r_count = builder.block_params(count_header)[0];
        let max_count = builder.block_params(count_header)[1];
        let checksum_count = builder.block_params(count_header)[2];
        let perm_count_count = builder.block_params(count_header)[3];
        let one_i64 = builder.ins().iconst(I64, 1);
        let needs_count = builder.ins().icmp(IntCC::NotEqual, r_count, one_i64);
        let count_index = builder.ins().iadd_imm(r_count, -1);
        let r_count_f64 = builder.ins().fcvt_from_sint(F64, r_count);
        let zero_for_copy = builder.ins().iconst(I64, 0);
        builder.ins().brif(
            needs_count,
            count_body,
            &[r_count, max_count, checksum_count, perm_count_count],
            copy_header,
            &[
                r_count,
                max_count,
                checksum_count,
                perm_count_count,
                zero_for_copy,
            ],
        );

        builder.switch_to_block(count_body);
        let rb = builder.block_params(count_body)[0];
        let mb = builder.block_params(count_body)[1];
        let cb = builder.block_params(count_body)[2];
        let pcb = builder.block_params(count_body)[3];
        emit_packed_array_write_inbounds_from_meta(
            &mut builder,
            count_index,
            count_data,
            r_count_f64,
            m,
        );
        let next_r = builder.ins().iadd_imm(rb, -1);
        builder.ins().jump(count_header, &[next_r, mb, cb, pcb]);
        builder.seal_block(count_body);

        builder.switch_to_block(copy_header);
        let r_copy = builder.block_params(copy_header)[0];
        let max_copy = builder.block_params(copy_header)[1];
        let checksum_copy = builder.block_params(copy_header)[2];
        let perm_count_copy = builder.block_params(copy_header)[3];
        let i_copy = builder.block_params(copy_header)[4];
        let keep_copy = builder.ins().icmp(IntCC::SignedLessThan, i_copy, n);
        let copy_body = builder.create_block();
        builder.append_block_param(copy_body, I64);
        builder.append_block_param(copy_body, I64);
        builder.append_block_param(copy_body, I64);
        builder.append_block_param(copy_body, I64);
        builder.append_block_param(copy_body, I64);
        builder.ins().brif(
            keep_copy,
            copy_body,
            &[r_copy, max_copy, checksum_copy, perm_count_copy, i_copy],
            flip_outer,
            &[
                r_copy,
                max_copy,
                checksum_copy,
                perm_count_copy,
                zero_for_copy,
            ],
        );

        builder.switch_to_block(copy_body);
        let r_copy_body = builder.block_params(copy_body)[0];
        let max_copy_body = builder.block_params(copy_body)[1];
        let checksum_copy_body = builder.block_params(copy_body)[2];
        let perm_count_copy_body = builder.block_params(copy_body)[3];
        let i_copy_body = builder.block_params(copy_body)[4];
        let copied =
            emit_packed_array_read_inbounds_from_meta(&mut builder, i_copy_body, perm1_data, m);
        emit_packed_array_write_inbounds_from_meta(&mut builder, i_copy_body, perm_data, copied, m);
        let next_i_copy = builder.ins().iadd_imm(i_copy_body, 1);
        builder.ins().jump(
            copy_header,
            &[
                r_copy_body,
                max_copy_body,
                checksum_copy_body,
                perm_count_copy_body,
                next_i_copy,
            ],
        );
        builder.seal_block(copy_body);

        builder.switch_to_block(flip_outer);
        let r_flip = builder.block_params(flip_outer)[0];
        let max_flip = builder.block_params(flip_outer)[1];
        let checksum_flip = builder.block_params(flip_outer)[2];
        let perm_count_flip = builder.block_params(flip_outer)[3];
        let flips_flip = builder.block_params(flip_outer)[4];
        let zero_i64 = builder.ins().iconst(I64, 0);
        let k_f64 = emit_packed_array_read_inbounds_from_meta(&mut builder, zero_i64, perm_data, m);
        let k = builder.ins().fcvt_to_sint(I64, k_f64);
        let keep_flipping = builder.ins().icmp_imm(IntCC::NotEqual, k, 0);
        builder.ins().brif(
            keep_flipping,
            reverse_header,
            &[
                r_flip,
                max_flip,
                checksum_flip,
                perm_count_flip,
                flips_flip,
                k,
            ],
            score,
            &[r_flip, max_flip, checksum_flip, perm_count_flip, flips_flip],
        );

        builder.switch_to_block(reverse_header);
        let r_rev = builder.block_params(reverse_header)[0];
        let max_rev = builder.block_params(reverse_header)[1];
        let checksum_rev = builder.block_params(reverse_header)[2];
        let perm_count_rev = builder.block_params(reverse_header)[3];
        let flips_rev = builder.block_params(reverse_header)[4];
        let k_rev = builder.block_params(reverse_header)[5];
        let i_rev = zero_i64;
        let reverse_loop = builder.create_block();
        builder.append_block_param(reverse_loop, I64);
        builder.append_block_param(reverse_loop, I64);
        builder.append_block_param(reverse_loop, I64);
        builder.append_block_param(reverse_loop, I64);
        builder.append_block_param(reverse_loop, I64);
        builder.append_block_param(reverse_loop, I64);
        builder.append_block_param(reverse_loop, I64);
        builder.ins().jump(
            reverse_loop,
            &[
                r_rev,
                max_rev,
                checksum_rev,
                perm_count_rev,
                flips_rev,
                k_rev,
                i_rev,
            ],
        );
        builder.seal_block(reverse_header);

        builder.switch_to_block(reverse_loop);
        let r_loop = builder.block_params(reverse_loop)[0];
        let max_loop = builder.block_params(reverse_loop)[1];
        let checksum_loop = builder.block_params(reverse_loop)[2];
        let perm_count_loop = builder.block_params(reverse_loop)[3];
        let flips_loop = builder.block_params(reverse_loop)[4];
        let k_loop = builder.block_params(reverse_loop)[5];
        let i_loop = builder.block_params(reverse_loop)[6];
        let k_plus = builder.ins().iadd_imm(k_loop, 1);
        let bound = builder.ins().sshr_imm(k_plus, 1);
        let keep_reversing = builder.ins().icmp(IntCC::SignedLessThan, i_loop, bound);
        builder.ins().brif(
            keep_reversing,
            reverse_body,
            &[
                r_loop,
                max_loop,
                checksum_loop,
                perm_count_loop,
                flips_loop,
                k_loop,
                i_loop,
            ],
            reverse_after,
            &[r_loop, max_loop, checksum_loop, perm_count_loop, flips_loop],
        );

        builder.switch_to_block(reverse_after);
        let r_after_rev = builder.block_params(reverse_after)[0];
        let max_after_rev = builder.block_params(reverse_after)[1];
        let checksum_after_rev = builder.block_params(reverse_after)[2];
        let perm_count_after_rev = builder.block_params(reverse_after)[3];
        let flips_after_rev = builder.block_params(reverse_after)[4];
        let next_flips_after_rev = builder.ins().iadd_imm(flips_after_rev, 1);
        builder.ins().jump(
            flip_outer,
            &[
                r_after_rev,
                max_after_rev,
                checksum_after_rev,
                perm_count_after_rev,
                next_flips_after_rev,
            ],
        );
        builder.seal_block(reverse_after);

        builder.switch_to_block(reverse_body);
        let r_rev_body = builder.block_params(reverse_body)[0];
        let max_rev_body = builder.block_params(reverse_body)[1];
        let checksum_rev_body = builder.block_params(reverse_body)[2];
        let perm_count_rev_body = builder.block_params(reverse_body)[3];
        let flips_rev_body = builder.block_params(reverse_body)[4];
        let k_rev_body = builder.block_params(reverse_body)[5];
        let i_rev_body = builder.block_params(reverse_body)[6];
        let right_index = builder.ins().isub(k_rev_body, i_rev_body);
        let left =
            emit_packed_array_read_inbounds_from_meta(&mut builder, i_rev_body, perm_data, m);
        let right =
            emit_packed_array_read_inbounds_from_meta(&mut builder, right_index, perm_data, m);
        emit_packed_array_write_inbounds_from_meta(&mut builder, i_rev_body, perm_data, right, m);
        emit_packed_array_write_inbounds_from_meta(&mut builder, right_index, perm_data, left, m);
        let next_i = builder.ins().iadd_imm(i_rev_body, 1);
        builder.ins().jump(
            reverse_loop,
            &[
                r_rev_body,
                max_rev_body,
                checksum_rev_body,
                perm_count_rev_body,
                flips_rev_body,
                k_rev_body,
                next_i,
            ],
        );
        builder.seal_block(reverse_body);

        builder.switch_to_block(score);
        let r_score = builder.block_params(score)[0];
        let max_score = builder.block_params(score)[1];
        let checksum_score = builder.block_params(score)[2];
        let perm_count_score = builder.block_params(score)[3];
        let flips = builder.block_params(score)[4];
        let flips_gt_max = builder
            .ins()
            .icmp(IntCC::SignedGreaterThan, flips, max_score);
        let next_max = builder.ins().select(flips_gt_max, flips, max_score);
        let parity = builder.ins().band(perm_count_score, one_i64);
        let even = builder.ins().icmp_imm(IntCC::Equal, parity, 0);
        let neg_flips = builder.ins().ineg(flips);
        let signed_flips = builder.ins().select(even, flips, neg_flips);
        let next_checksum = builder.ins().iadd(checksum_score, signed_flips);
        let next_perm_count = builder.ins().iadd_imm(perm_count_score, 1);
        builder.ins().jump(
            advance_header,
            &[r_score, next_max, next_checksum, next_perm_count],
        );

        builder.switch_to_block(advance_header);
        let r_adv = builder.block_params(advance_header)[0];
        let max_adv = builder.block_params(advance_header)[1];
        let checksum_adv = builder.block_params(advance_header)[2];
        let perm_count_adv = builder.block_params(advance_header)[3];
        let at_return = builder.ins().icmp(IntCC::Equal, r_adv, n);
        let perm0 =
            emit_packed_array_read_inbounds_from_meta(&mut builder, zero_i64, perm1_data, m);
        builder.ins().brif(
            at_return,
            return_done,
            &[r_adv, max_adv, checksum_adv, perm_count_adv],
            shift_header,
            &[r_adv, max_adv, checksum_adv, perm_count_adv, perm0],
        );

        builder.switch_to_block(shift_header);
        let r_shift = builder.block_params(shift_header)[0];
        let max_shift = builder.block_params(shift_header)[1];
        let checksum_shift = builder.block_params(shift_header)[2];
        let perm_count_shift = builder.block_params(shift_header)[3];
        let perm0_shift = builder.block_params(shift_header)[4];
        let shift_loop = builder.create_block();
        builder.append_block_param(shift_loop, I64);
        builder.append_block_param(shift_loop, I64);
        builder.append_block_param(shift_loop, I64);
        builder.append_block_param(shift_loop, I64);
        builder.append_block_param(shift_loop, F64);
        builder.append_block_param(shift_loop, I64);
        builder.ins().jump(
            shift_loop,
            &[
                r_shift,
                max_shift,
                checksum_shift,
                perm_count_shift,
                perm0_shift,
                zero_i64,
            ],
        );
        builder.seal_block(shift_header);

        builder.switch_to_block(shift_loop);
        let r_shift_loop = builder.block_params(shift_loop)[0];
        let max_shift_loop = builder.block_params(shift_loop)[1];
        let checksum_shift_loop = builder.block_params(shift_loop)[2];
        let perm_count_shift_loop = builder.block_params(shift_loop)[3];
        let perm0_shift_loop = builder.block_params(shift_loop)[4];
        let i_shift_loop = builder.block_params(shift_loop)[5];
        let keep_shifting = builder
            .ins()
            .icmp(IntCC::SignedLessThan, i_shift_loop, r_shift_loop);
        builder.ins().brif(
            keep_shifting,
            shift_body,
            &[
                r_shift_loop,
                max_shift_loop,
                checksum_shift_loop,
                perm_count_shift_loop,
                perm0_shift_loop,
            ],
            after_shift,
            &[
                r_shift_loop,
                max_shift_loop,
                checksum_shift_loop,
                perm_count_shift_loop,
                perm0_shift_loop,
            ],
        );

        builder.switch_to_block(shift_body);
        let r_shift_body = builder.block_params(shift_body)[0];
        let max_shift_body = builder.block_params(shift_body)[1];
        let checksum_shift_body = builder.block_params(shift_body)[2];
        let perm_count_shift_body = builder.block_params(shift_body)[3];
        let perm0_shift_body = builder.block_params(shift_body)[4];
        let next_i_shift = builder.ins().iadd_imm(i_shift_loop, 1);
        let shifted =
            emit_packed_array_read_inbounds_from_meta(&mut builder, next_i_shift, perm1_data, m);
        emit_packed_array_write_inbounds_from_meta(
            &mut builder,
            i_shift_loop,
            perm1_data,
            shifted,
            m,
        );
        builder.ins().jump(
            shift_loop,
            &[
                r_shift_body,
                max_shift_body,
                checksum_shift_body,
                perm_count_shift_body,
                perm0_shift_body,
                next_i_shift,
            ],
        );
        builder.seal_block(shift_body);

        builder.switch_to_block(after_shift);
        let r_after = builder.block_params(after_shift)[0];
        let max_after = builder.block_params(after_shift)[1];
        let checksum_after = builder.block_params(after_shift)[2];
        let perm_count_after = builder.block_params(after_shift)[3];
        let perm0_after = builder.block_params(after_shift)[4];
        emit_packed_array_write_inbounds_from_meta(
            &mut builder,
            r_after,
            perm1_data,
            perm0_after,
            m,
        );
        let count_value =
            emit_packed_array_read_inbounds_from_meta(&mut builder, r_after, count_data, m);
        let one_f64 = builder.ins().f64const(1.0);
        let decremented = builder.ins().fsub(count_value, one_f64);
        emit_packed_array_write_inbounds_from_meta(
            &mut builder,
            r_after,
            count_data,
            decremented,
            m,
        );
        let zero_f64 = builder.ins().f64const(0.0);
        let should_break = builder
            .ins()
            .fcmp(FloatCC::GreaterThan, decremented, zero_f64);
        let next_r_after = builder.ins().iadd_imm(r_after, 1);
        builder.ins().brif(
            should_break,
            count_header,
            &[r_after, max_after, checksum_after, perm_count_after],
            advance_header,
            &[next_r_after, max_after, checksum_after, perm_count_after],
        );

        builder.switch_to_block(return_done);
        let r_return = builder.block_params(return_done)[0];
        let max_return = builder.block_params(return_done)[1];
        let checksum_return = builder.block_params(return_done)[2];
        let perm_count_return = builder.block_params(return_done)[3];
        let r_return_f64 = builder.ins().fcvt_from_sint(F64, r_return);
        let max_return_f64 = builder.ins().fcvt_from_sint(F64, max_return);
        let checksum_return_f64 = builder.ins().fcvt_from_sint(F64, checksum_return);
        let perm_count_return_f64 = builder.ins().fcvt_from_sint(F64, perm_count_return);
        let previous_perm_count = builder.ins().iadd_imm(perm_count_return, -1);
        let previous_perm_count_f64 = builder.ins().fcvt_from_sint(F64, previous_perm_count);
        builder.ins().store(m, r_return_f64, locals, 4 * 8);
        builder.ins().store(m, max_return_f64, locals, 5 * 8);
        builder.ins().store(m, checksum_return_f64, locals, 6 * 8);
        builder.ins().store(m, perm_count_return_f64, locals, 7 * 8);
        builder
            .ins()
            .store(m, previous_perm_count_f64, locals, 25 * 8);
        builder
            .ins()
            .store(m, perm_count_return_f64, locals, 26 * 8);
        let return_pc = builder.ins().iconst(I64, 600);
        builder.ins().return_(&[return_pc]);

        builder.seal_block(return_done);
        builder.seal_block(count_header);
        builder.seal_block(copy_header);
        builder.seal_block(flip_outer);
        builder.seal_block(reverse_loop);
        builder.seal_block(score);
        builder.seal_block(advance_header);
        builder.seal_block(shift_loop);
        builder.seal_block(after_shift);
        builder.finalize();
    }
    if std::env::var_os("CRUFT_LEJIT_FANNKUCH_WHOLE_BODY_QUALITY_TRACE").is_some() {
        let clif = format!("{}", ctx.func.display());
        let block_count = clif.matches("block").count();
        let brif_count = clif.matches("brif").count();
        let jump_count = clif.matches("jump").count();
        let load_count = clif.matches("load.").count() + clif.matches("load ").count();
        let store_count = clif.matches("store.").count() + clif.matches("store ").count();
        let fcvt_count = clif.matches("fcvt").count();
        let call_count = clif.matches("call ").count();
        let line_count = clif.lines().count();
        eprintln!(
            "[lejit-fannkuch-whole-body-quality] line_count={line_count} block_count={block_count} brif_count={brif_count} jump_count={jump_count} load_count={load_count} store_count={store_count} fcvt_count={fcvt_count} call_count={call_count} first_missing=generated-body-branch-and-memory-traffic-classification next=P-LEJIT-FANNKUCH-WHOLE-BODY-GENERATED-BRANCH-MEMORY-SCHEDULE-2026-09-04"
        );
        if std::env::var_os("CRUFT_LEJIT_FANNKUCH_WHOLE_BODY_DUMP_CLIF").is_some() {
            eprintln!(
                "=== FANNKUCH WHOLE BODY CLIF ===\n{clif}\n=== END FANNKUCH WHOLE BODY CLIF ==="
            );
        }
    }

    module
        .define_function(func_id, &mut ctx)
        .map_err(|e| format!("define_function: {e}"))?;
    module
        .finalize_definitions()
        .map_err(|e| format!("finalize_definitions: {e}"))?;
    let raw = module.get_finalized_function(func_id);
    let f: extern "C" fn(i64, i64) -> i64 = unsafe { std::mem::transmute(raw) };
    Box::leak(Box::new(module));
    Ok(f)
}

pub fn build_fannkuch_coalesced_tail_fused_loop_probe_module(
) -> Result<extern "C" fn(i64, i64) -> i64, String> {
    build_fannkuch_whole_body_probe_module()
}

pub fn build_fannkuch_site721_terminal_tail_probe_module(
) -> Result<extern "C" fn(i64, i64, i64) -> i64, String> {
    use cranelift_codegen::ir::{
        types::{F64, I64},
        AbiParam, Function, InstBuilder, MemFlags, Signature, UserFuncName,
    };
    use cranelift_codegen::isa::CallConv;
    use cranelift_codegen::settings::{self, Configurable};
    use cranelift_codegen::Context;
    use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
    use cranelift_jit::{JITBuilder, JITModule};
    use cranelift_module::{Linkage, Module};

    let mut flag_builder = settings::builder();
    flag_builder
        .set("use_colocated_libcalls", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    flag_builder
        .set("is_pic", "false")
        .map_err(|e| format!("flag: {e:?}"))?;
    let isa_builder = cranelift_native::builder().map_err(|e| format!("isa: {e}"))?;
    let isa = isa_builder
        .finish(settings::Flags::new(flag_builder))
        .map_err(|e| format!("isa: {e:?}"))?;
    let jit_builder = JITBuilder::with_isa(isa, cranelift_module::default_libcall_names());
    let mut module = JITModule::new(jit_builder);

    let mut sig = Signature::new(CallConv::SystemV);
    for _ in 0..3 {
        sig.params.push(AbiParam::new(I64));
    }
    sig.returns.push(AbiParam::new(I64));

    let func_id = module
        .declare_function(
            "fannkuch_site721_terminal_tail_probe",
            Linkage::Export,
            &sig,
        )
        .map_err(|e| format!("declare_function: {e}"))?;

    let mut ctx = Context::new();
    ctx.func = Function::with_name_signature(UserFuncName::user(0, 0), sig);

    let mut fb_ctx = FunctionBuilderContext::new();
    {
        let mut builder = FunctionBuilder::new(&mut ctx.func, &mut fb_ctx);
        let entry = builder.create_block();
        builder.append_block_params_for_function_params(entry);
        builder.switch_to_block(entry);
        builder.seal_block(entry);
        let params: Vec<_> = builder.block_params(entry).to_vec();
        let receiver_data_table = params[0];
        let index = params[1];
        let value = params[2];
        let m = MemFlags::trusted();

        let slot2_offset = builder.ins().iconst(I64, 2 * 8);
        let slot2_ptr_addr = builder.ins().iadd(receiver_data_table, slot2_offset);
        let receiver = builder.ins().load(I64, m, slot2_ptr_addr, 0);
        let element_offset = builder.ins().ishl_imm(index, 3);
        let element_ptr = builder.ins().iadd(receiver, element_offset);
        let value_f64 = builder.ins().fcvt_from_sint(F64, value);
        builder.ins().store(m, value_f64, element_ptr, 0);
        let resume_pc = builder.ins().iconst(I64, 737);
        builder.ins().return_(&[resume_pc]);
        builder.finalize();
    }

    module
        .define_function(func_id, &mut ctx)
        .map_err(|e| format!("define_function: {e}"))?;
    module
        .finalize_definitions()
        .map_err(|e| format!("finalize_definitions: {e}"))?;
    let raw = module.get_finalized_function(func_id);
    let f: extern "C" fn(i64, i64, i64) -> i64 = unsafe { std::mem::transmute(raw) };
    Box::leak(Box::new(module));
    Ok(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_array_write_probe_updates_dense_slot() {
        let write =
            build_packed_array_write_probe_module().expect("packed write probe should compile");
        let mut dense = vec![1.0_f64, 2.0, 3.0, 4.0];

        write(dense.as_mut_ptr() as i64, 2, 99.0);

        assert_eq!(dense, vec![1.0, 2.0, 99.0, 4.0]);
    }

    #[test]
    fn fannkuch_active_row_writeback_pc_probe_moves_value_and_returns_next_pc() {
        let active_row = build_fannkuch_active_row_writeback_pc_probe_module()
            .expect("active-row writeback pc probe should compile");
        let read_dense = [10.0_f64, 20.0, 30.0];
        let mut write_dense = vec![1.0_f64, 2.0, 3.0, 4.0];
        let mut locals = vec![0.0_f64, 0.0, 0.0, 0.0, 0.0];

        let next_pc = active_row(
            read_dense.as_ptr() as i64,
            write_dense.as_mut_ptr() as i64,
            locals.as_mut_ptr() as i64,
            1,
            3,
            4,
            256,
        );

        assert_eq!(next_pc, 256);
        assert_eq!(write_dense, vec![1.0, 2.0, 3.0, 20.0]);
        assert_eq!(locals, vec![0.0, 0.0, 0.0, 0.0, 20.0]);
    }

    #[test]
    fn fannkuch_site314_probe_binds_slot15_and_backedge_pc() {
        let site314 =
            build_fannkuch_site314_active_row_probe_module().expect("site314 probe should compile");
        let read_dense = [11.0_f64, 22.0, 33.0, 44.0];
        let mut write_dense = vec![0.0_f64, 0.0, 0.0, 0.0];
        let mut locals = vec![0.0_f64; 19];

        let next_pc = site314(
            read_dense.as_ptr() as i64,
            write_dense.as_mut_ptr() as i64,
            locals.as_mut_ptr() as i64,
            2,
            1,
        );

        assert_eq!(next_pc, 256);
        assert_eq!(write_dense, vec![0.0, 33.0, 0.0, 0.0]);
        assert_eq!(locals[15], 33.0);
        assert_eq!(locals[16], 0.0, "site314 temp slot 16 is not owned yet");
        assert_eq!(locals[17], 0.0, "site314 temp slot 17 is not owned yet");
    }

    #[test]
    fn fannkuch_site314_receiver_temp_probe_uses_slots_2_and_1() {
        let site314 = build_fannkuch_site314_receiver_temp_probe_module()
            .expect("site314 receiver/temp probe should compile");
        let read_dense = [11.0_f64, 22.0, 33.0, 44.0];
        let mut write_dense = vec![0.0_f64, 0.0, 0.0, 0.0];
        let mut receiver_data_table = vec![0_i64; 4];
        receiver_data_table[1] = write_dense.as_mut_ptr() as i64;
        receiver_data_table[2] = read_dense.as_ptr() as i64;
        let mut locals = vec![0.0_f64; 19];

        let next_pc = site314(
            receiver_data_table.as_ptr() as i64,
            locals.as_mut_ptr() as i64,
            2,
        );

        assert_eq!(next_pc, 256);
        assert_eq!(write_dense, vec![0.0, 0.0, 33.0, 0.0]);
        assert_eq!(locals[15], 3.0, "site314 induction slot gets post value");
        assert_eq!(locals[16], 2.0, "site314 temp slot 16 gets pre value");
        assert_eq!(locals[17], 3.0, "site314 temp slot 17 gets post value");
    }

    #[test]
    fn fannkuch_site314_wide_loop_probe_copies_to_bound_and_exits() {
        let site314 = build_fannkuch_site314_wide_loop_probe_module()
            .expect("site314 wide-loop probe should compile");
        let read_dense = [11.0_f64, 22.0, 33.0, 44.0, 55.0];
        let mut write_dense = vec![0.0_f64, 0.0, 0.0, 0.0, 0.0];
        let mut receiver_data_table = vec![0_i64; 4];
        receiver_data_table[1] = write_dense.as_mut_ptr() as i64;
        receiver_data_table[2] = read_dense.as_ptr() as i64;
        let mut locals = vec![0.0_f64; 19];

        let next_pc = site314(
            receiver_data_table.as_ptr() as i64,
            locals.as_mut_ptr() as i64,
            1,
            4,
        );

        assert_eq!(next_pc, 319);
        assert_eq!(write_dense, vec![0.0, 22.0, 33.0, 44.0, 0.0]);
        assert_eq!(locals[15], 4.0, "site314 induction slot reaches bound");
        assert_eq!(locals[16], 3.0, "site314 temp slot 16 gets last pre value");
        assert_eq!(
            locals[17], 4.0,
            "site314 temp slot 17 gets terminal post value"
        );
    }

    #[test]
    fn fannkuch_site721_receiver_temp_probe_uses_slot_2_with_shifted_read() {
        let site721 = build_fannkuch_site721_receiver_temp_probe_module()
            .expect("site721 receiver/temp probe should compile");
        let mut receiver = vec![10.0_f64, 20.0, 30.0, 40.0, 50.0];
        let mut receiver_data_table = vec![0_i64; 4];
        receiver_data_table[2] = receiver.as_mut_ptr() as i64;
        let mut locals = vec![0.0_f64; 32];
        locals[4] = 5.0;

        let next_pc = site721(
            receiver_data_table.as_ptr() as i64,
            locals.as_mut_ptr() as i64,
            2,
        );

        assert_eq!(next_pc, 666);
        assert_eq!(receiver, vec![10.0, 20.0, 40.0, 40.0, 50.0]);
        assert_eq!(locals[28], 3.0, "site721 induction slot gets post value");
        assert_eq!(locals[29], 2.0, "site721 temp slot 29 gets pre value");
        assert_eq!(locals[30], 3.0, "site721 temp slot 30 gets post value");

        let terminal_next_pc = site721(
            receiver_data_table.as_ptr() as i64,
            locals.as_mut_ptr() as i64,
            4,
        );

        assert_eq!(terminal_next_pc, 726);
    }

    #[test]
    fn fannkuch_site721_wide_loop_probe_shifts_to_bound_and_exits() {
        let site721 = build_fannkuch_site721_wide_loop_probe_module()
            .expect("site721 wide-loop probe should compile");
        let mut receiver = vec![10.0_f64, 20.0, 30.0, 40.0, 50.0, 60.0];
        let mut receiver_data_table = vec![0_i64; 4];
        receiver_data_table[2] = receiver.as_mut_ptr() as i64;
        let mut locals = vec![0.0_f64; 32];

        let next_pc = site721(
            receiver_data_table.as_ptr() as i64,
            locals.as_mut_ptr() as i64,
            1,
            4,
        );

        assert_eq!(next_pc, 726);
        assert_eq!(receiver, vec![10.0, 30.0, 40.0, 50.0, 50.0, 60.0]);
        assert_eq!(locals[28], 4.0, "site721 induction slot reaches bound");
        assert_eq!(locals[29], 3.0, "site721 temp slot 29 gets last pre value");
        assert_eq!(
            locals[30], 4.0,
            "site721 temp slot 30 gets terminal post value"
        );
    }

    #[test]
    fn fannkuch_post319_whole_region_reverses_until_perm_zero() {
        let post319 = build_fannkuch_post319_whole_region_probe_module()
            .expect("post319 whole-region probe should compile");
        let mut perm = vec![2.0_f64, 1.0, 0.0, 3.0];
        let mut receiver_data_table = vec![0_i64; 4];
        receiver_data_table[1] = perm.as_mut_ptr() as i64;
        let mut locals = vec![0.0_f64; 25];

        let next_pc = post319(
            receiver_data_table.as_ptr() as i64,
            locals.as_mut_ptr() as i64,
        );

        assert_eq!(next_pc, 517);
        assert_eq!(perm, vec![0.0, 1.0, 2.0, 3.0]);
        assert_eq!(locals[11], 1.0, "flips local records one reversal");
        assert_eq!(locals[12], 0.0, "k local records terminal perm[0]");
        assert_eq!(locals[18], 0.0, "k2 local is terminal zero");
        assert_eq!(locals[19], 0.0, "inner i local is terminal zero");
        assert_eq!(locals[24], 1.0, "flips++ post temp mirrors flips");
    }

    #[test]
    fn fannkuch_permutation_advance_rotates_count_and_breaks() {
        let advance = build_fannkuch_permutation_advance_probe_module()
            .expect("permutation advance probe should compile");
        let mut perm1 = vec![0.0_f64, 1.0, 2.0, 3.0];
        let mut count = vec![0.0_f64, 2.0, 3.0, 4.0];
        let mut receiver_data_table = vec![0_i64; 4];
        receiver_data_table[2] = perm1.as_mut_ptr() as i64;
        receiver_data_table[3] = count.as_mut_ptr() as i64;
        let mut locals = vec![0.0_f64; 29];
        locals[0] = 4.0;
        locals[4] = 1.0;

        let next_pc = advance(
            receiver_data_table.as_ptr() as i64,
            locals.as_mut_ptr() as i64,
        );

        assert_eq!(next_pc, 841);
        assert_eq!(perm1, vec![1.0, 0.0, 2.0, 3.0]);
        assert_eq!(count, vec![0.0, 1.0, 3.0, 4.0]);
        assert_eq!(locals[4], 1.0, "r remains at break slot");
        assert_eq!(locals[27], 0.0, "perm0 temp records rotated value");
        assert_eq!(locals[28], 1.0, "i temp reaches r");
    }

    #[test]
    fn fannkuch_score_advance_updates_score_and_rotates() {
        let advance =
            build_fannkuch_score_advance_probe_module().expect("score advance should compile");
        let mut perm1 = vec![0.0_f64, 1.0, 2.0, 3.0];
        let mut count = vec![0.0_f64, 2.0, 3.0, 4.0];
        let mut receiver_data_table = vec![0_i64; 4];
        receiver_data_table[2] = perm1.as_mut_ptr() as i64;
        receiver_data_table[3] = count.as_mut_ptr() as i64;
        let mut locals = vec![0.0_f64; 29];
        locals[0] = 4.0;
        locals[4] = 1.0;
        locals[5] = 3.0;
        locals[6] = 10.0;
        locals[7] = 2.0;
        locals[11] = 5.0;

        let next_pc = advance(
            receiver_data_table.as_ptr() as i64,
            locals.as_mut_ptr() as i64,
        );

        assert_eq!(next_pc, 841);
        assert_eq!(perm1, vec![1.0, 0.0, 2.0, 3.0]);
        assert_eq!(count, vec![0.0, 1.0, 3.0, 4.0]);
        assert_eq!(locals[4], 1.0);
        assert_eq!(locals[5], 5.0, "maxFlips updates");
        assert_eq!(locals[6], 15.0, "even permCount adds flips");
        assert_eq!(locals[7], 3.0, "permCount increments");
        assert_eq!(locals[25], 2.0, "permCount pre temp");
        assert_eq!(locals[26], 3.0, "permCount post temp");
    }

    #[test]
    fn fannkuch_coalesced_tail_composes_post319_and_score_advance() {
        let post319 = build_fannkuch_post319_whole_region_probe_module()
            .expect("post319 whole-region probe should compile");
        let score =
            build_fannkuch_score_advance_probe_module().expect("score advance should compile");
        let reset = build_fannkuch_reset_tail_probe_module().expect("reset tail should compile");
        let mut perm = vec![0.0_f64, 1.0, 2.0, 3.0, 4.0];
        let mut perm1 = vec![0.0_f64, 1.0, 2.0, 3.0, 4.0];
        let mut count = vec![0.0_f64, 2.0, 3.0, 4.0, 5.0];
        let mut receiver_data_table = vec![0_i64; 4];
        receiver_data_table[1] = perm.as_mut_ptr() as i64;
        receiver_data_table[2] = perm1.as_mut_ptr() as i64;
        receiver_data_table[3] = count.as_mut_ptr() as i64;
        let mut locals = vec![0.0_f64; 29];
        locals[0] = 5.0;
        locals[4] = 1.0;
        locals[5] = 0.0;
        locals[6] = 0.0;
        locals[7] = 0.0;

        let mut iterations = 0usize;
        loop {
            iterations += 1;
            assert!(
                iterations <= 240,
                "n=5 tail must finish within factorial-sized bound"
            );
            let after_post319 = post319(
                receiver_data_table.as_ptr() as i64,
                locals.as_mut_ptr() as i64,
            );
            assert_eq!(after_post319, 517);
            let after_score = score(
                receiver_data_table.as_ptr() as i64,
                locals.as_mut_ptr() as i64,
            );
            if after_score == 600 {
                break;
            }
            assert_eq!(after_score, 841);
            let after_reset = reset(
                receiver_data_table.as_ptr() as i64,
                locals.as_mut_ptr() as i64,
            );
            assert_eq!(after_reset, 319);
        }

        assert_eq!(locals[6], 11.0, "checksum");
        assert_eq!(locals[5], 7.0, "maxFlips");
        assert_eq!(locals[4], 5.0, "r reaches n for return");
    }

    #[test]
    fn fannkuch_reset_tail_reinitializes_count_and_perm() {
        let reset = build_fannkuch_reset_tail_probe_module().expect("reset tail should compile");
        let mut perm = vec![9.0_f64, 9.0, 9.0, 9.0, 9.0];
        let mut perm1 = vec![0.0_f64, 1.0, 2.0, 3.0, 4.0];
        let mut count = vec![0.0_f64; 5];
        let mut receiver_data_table = vec![0_i64; 4];
        receiver_data_table[1] = perm.as_mut_ptr() as i64;
        receiver_data_table[2] = perm1.as_mut_ptr() as i64;
        receiver_data_table[3] = count.as_mut_ptr() as i64;
        let mut locals = vec![0.0_f64; 29];
        locals[0] = 5.0;
        locals[4] = 4.0;

        let next_pc = reset(
            receiver_data_table.as_ptr() as i64,
            locals.as_mut_ptr() as i64,
        );

        assert_eq!(next_pc, 319);
        assert_eq!(locals[4], 1.0, "r resets to tail entry");
        assert_eq!(count, vec![0.0_f64, 2.0, 3.0, 4.0, 0.0]);
        assert_eq!(perm, perm1);
    }

    #[test]
    fn fannkuch_whole_body_computes_known_n5_result() {
        let whole = build_fannkuch_whole_body_probe_module().expect("whole body should compile");
        let mut perm = vec![0.0_f64; 5];
        let mut perm1 = vec![0.0_f64, 1.0, 2.0, 3.0, 4.0];
        let mut count = vec![0.0_f64; 5];
        let mut receiver_data_table = vec![0_i64; 4];
        receiver_data_table[1] = perm.as_mut_ptr() as i64;
        receiver_data_table[2] = perm1.as_mut_ptr() as i64;
        receiver_data_table[3] = count.as_mut_ptr() as i64;
        let mut locals = vec![0.0_f64; 29];
        locals[0] = 5.0;
        locals[4] = 5.0;

        let next_pc = whole(
            receiver_data_table.as_ptr() as i64,
            locals.as_mut_ptr() as i64,
        );

        assert_eq!(next_pc, 600);
        assert_eq!(locals[6], 11.0, "checksum");
        assert_eq!(locals[5], 7.0, "maxFlips");
        assert_eq!(locals[4], 5.0, "r reaches n for return");
    }

    #[test]
    fn fannkuch_site721_terminal_tail_probe_writes_final_element_and_resumes() {
        let site721 = build_fannkuch_site721_terminal_tail_probe_module()
            .expect("site721 terminal-tail probe should compile");
        let mut receiver = vec![10.0_f64, 20.0, 30.0, 40.0];
        let mut receiver_data_table = vec![0_i64; 4];
        receiver_data_table[2] = receiver.as_mut_ptr() as i64;

        let next_pc = site721(receiver_data_table.as_ptr() as i64, 2, 99);

        assert_eq!(next_pc, 737);
        assert_eq!(receiver, vec![10.0, 20.0, 99.0, 40.0]);
    }
}
