use cranelift_codegen::ir::types::{F64, I64};
use cranelift_codegen::ir::{AbiParam, InstBuilder};
use cranelift_codegen::settings::{self, Configurable};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{Linkage, Module};

extern "C" fn indirect_this0_probe(payload: i64) -> f64 {
    payload as f64 + 0.5
}

#[test]
fn cranelift_indirect_this0_numeric_call_abi_witness() {
    let mut flag_builder = settings::builder();
    flag_builder
        .set("opt_level", "speed")
        .expect("set opt level");
    let isa_builder = cranelift_native::builder().expect("native isa builder");
    let isa = isa_builder
        .finish(settings::Flags::new(flag_builder))
        .expect("finish isa");
    let jit_builder = JITBuilder::with_isa(isa, cranelift_module::default_libcall_names());
    let mut module = JITModule::new(jit_builder);
    let mut ctx = module.make_context();
    ctx.func.signature.params.push(AbiParam::new(I64));
    ctx.func.signature.params.push(AbiParam::new(I64));
    ctx.func.signature.returns.push(AbiParam::new(F64));

    let mut builder_ctx = FunctionBuilderContext::new();
    {
        let mut builder = FunctionBuilder::new(&mut ctx.func, &mut builder_ctx);
        let block = builder.create_block();
        builder.append_block_params_for_function_params(block);
        builder.switch_to_block(block);
        builder.seal_block(block);

        let fn_ptr = builder.block_params(block)[0];
        let receiver_payload = builder.block_params(block)[1];
        let mut sig =
            cranelift_codegen::ir::Signature::new(cranelift_codegen::isa::CallConv::SystemV);
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(F64));
        let sig_ref = builder.import_signature(sig);
        let call = builder
            .ins()
            .call_indirect(sig_ref, fn_ptr, &[receiver_payload]);
        let result = builder.inst_results(call)[0];
        builder.ins().return_(&[result]);
        builder.finalize();
    }

    let id = module
        .declare_function(
            "indirect_this0_numeric_call_abi_witness",
            Linkage::Export,
            &ctx.func.signature,
        )
        .expect("declare witness");
    module
        .define_function(id, &mut ctx)
        .expect("define witness");
    module.clear_context(&mut ctx);
    module.finalize_definitions().expect("finalize witness");
    let code_ptr = module.get_finalized_function(id);
    let f = unsafe { std::mem::transmute::<*const u8, extern "C" fn(i64, i64) -> f64>(code_ptr) };

    let result = f(indirect_this0_probe as *const () as usize as i64, 41);
    assert_eq!(result, 41.5);
}
