use super::RuntimeError;
use rusty_js_bytecode::CompiledModule;
use std::rc::Rc;

pub(crate) const EVAL_EXPR_RETURN_TEMPLATE_LABEL: &str = "eval-template:expr-return:cached";

pub(crate) fn eval_expression_wrapper_template_label(eval_index: usize) -> String {
    format!("eval-template:{eval_index}:expr")
}

pub(crate) fn eval_statement_fallback_template_label(eval_index: usize) -> String {
    format!("eval-template:{eval_index}:stmt")
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct EvalCompiledTemplateKey {
    source: String,
    force_strict: bool,
    source_is_strict: bool,
    is_direct: bool,
    var_deletable: bool,
    script_global_env_alias: bool,
    eval_outer_local_names: Vec<String>,
}

impl EvalCompiledTemplateKey {
    pub(crate) fn new(
        source: String,
        force_strict: bool,
        source_is_strict: bool,
        is_direct: bool,
        var_deletable: bool,
        script_global_env_alias: bool,
        eval_outer_local_names: Vec<String>,
    ) -> Self {
        Self {
            source,
            force_strict,
            source_is_strict,
            is_direct,
            var_deletable,
            script_global_env_alias,
            eval_outer_local_names,
        }
    }
}

#[derive(Clone)]
struct EvalCompiledTemplateEntry {
    key: EvalCompiledTemplateKey,
    module: Rc<CompiledModule>,
}

#[derive(Default)]
pub(crate) struct ModuleEvalRuntimeMembrane {
    eval_compiled_template_cache: Option<EvalCompiledTemplateEntry>,
}

impl ModuleEvalRuntimeMembrane {
    pub(crate) fn cached_eval_template(
        &self,
        key: &EvalCompiledTemplateKey,
    ) -> Option<Rc<CompiledModule>> {
        let entry = self.eval_compiled_template_cache.as_ref()?;
        if entry.key == *key {
            Some(entry.module.clone())
        } else {
            None
        }
    }

    pub(crate) fn store_eval_template(
        &mut self,
        key: EvalCompiledTemplateKey,
        module: Rc<CompiledModule>,
    ) {
        self.eval_compiled_template_cache = Some(EvalCompiledTemplateEntry { key, module });
    }
}

pub(crate) fn compile_eval_expression_return_template(
    source: &str,
    url: &str,
    super_context: Option<rusty_js_bytecode::DirectEvalSuperContext>,
    force_strict: bool,
    eval_outer_local_names: &[String],
    var_deletable: bool,
    script_global_env_alias: bool,
) -> Result<Rc<CompiledModule>, RuntimeError> {
    rusty_js_bytecode::compiler::set_template_source_salt(Some(
        EVAL_EXPR_RETURN_TEMPLATE_LABEL.to_string(),
    ));
    rusty_js_bytecode::compiler::set_eval_expression_completion_return(true);
    let compiled = rusty_js_bytecode::compile_script_goal_with_url_and_super_context_force_strict(
        source,
        url,
        super_context,
        force_strict,
        eval_outer_local_names,
        var_deletable,
        script_global_env_alias,
        0,
    )
    .map_err(|e| RuntimeError::SyntaxError(format!("compile: {}", e.message)));
    rusty_js_bytecode::compiler::set_template_source_salt(None);
    rusty_js_bytecode::compiler::set_eval_expression_completion_return(false);
    compiled.map(Rc::new)
}
