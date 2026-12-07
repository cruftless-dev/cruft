use super::{
    direct_eval_cell_share_plan, es_trim, es_trim_start, is_es_whitespace_or_lineterm,
    CapturedBinding, Frame, Runtime, RuntimeError, UpvalueCell, Value,
};
use crate::value::ObjectRef;
use std::rc::Rc;

fn eval_source_line_terminator_len(bytes: &[u8], i: usize) -> Option<usize> {
    match bytes.get(i).copied()? {
        b'\n' | b'\r' => Some(1),
        0xE2 if bytes.get(i + 1) == Some(&0x80)
            && matches!(bytes.get(i + 2), Some(0xA8 | 0xA9)) =>
        {
            Some(3)
        }
        _ => None,
    }
}

fn eval_source_advance_char(source: &str, i: usize) -> usize {
    source[i..]
        .chars()
        .next()
        .map(|c| i + c.len_utf8())
        .unwrap_or(i + 1)
}

pub(super) fn eval_fast_regexp_literal_source(source: &str) -> Option<(&str, &str)> {
    let s = source.trim();
    let bytes = s.as_bytes();
    if bytes.first().copied()? != b'/' {
        return None;
    }
    let mut in_class = false;
    let mut escaped = false;
    let mut i = 1usize;
    while i < bytes.len() {
        let b = bytes[i];
        if matches!(b, b'\n' | b'\r') {
            return None;
        }
        if b >= 0x80
            && (bytes[i..].starts_with(&[0xE2, 0x80, 0xA8])
                || bytes[i..].starts_with(&[0xE2, 0x80, 0xA9]))
        {
            return None;
        }
        if escaped {
            escaped = false;
            i += 1;
            continue;
        }
        match b {
            b'\\' => escaped = true,
            b'[' if !in_class => in_class = true,
            b']' if in_class => in_class = false,
            b'/' if !in_class => {
                let pattern = &s[1..i];
                let flags = &s[i + 1..];
                if flags
                    .bytes()
                    .all(|c| c.is_ascii_alphabetic() || c == b'$' || c == b'_')
                {
                    return Some((pattern, flags));
                }
                return None;
            }
            _ => {}
        }
        i += 1;
    }
    None
}

pub(super) fn eval_source_is_script_trivia_only(source: &str) -> bool {
    let bytes = source.as_bytes();
    let mut i = 0usize;
    let mut at_line_start = true;
    while i < bytes.len() {
        if let Some(len) = eval_source_line_terminator_len(bytes, i) {
            i += len;
            at_line_start = true;
            continue;
        }
        match bytes[i] {
            b' ' | b'\t' | 0x0B | 0x0C => {
                i += 1;
            }
            0xEF if bytes.get(i + 1) == Some(&0xBB) && bytes.get(i + 2) == Some(&0xBF) => {
                i += 3;
            }
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                i += 2;
                while i < bytes.len() {
                    if eval_source_line_terminator_len(bytes, i).is_some() {
                        break;
                    }
                    i = eval_source_advance_char(source, i);
                }
            }
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                i += 2;
                let mut closed = false;
                while i < bytes.len() {
                    if bytes[i] == b'*' && bytes.get(i + 1) == Some(&b'/') {
                        i += 2;
                        closed = true;
                        break;
                    }
                    i = eval_source_advance_char(source, i);
                }
                if !closed {
                    return false;
                }
            }
            b'<' if bytes.get(i + 1) == Some(&b'!')
                && bytes.get(i + 2) == Some(&b'-')
                && bytes.get(i + 3) == Some(&b'-') =>
            {
                i += 4;
                while i < bytes.len() {
                    if eval_source_line_terminator_len(bytes, i).is_some() {
                        break;
                    }
                    i = eval_source_advance_char(source, i);
                }
            }
            b'-' if at_line_start
                && bytes.get(i + 1) == Some(&b'-')
                && bytes.get(i + 2) == Some(&b'>') =>
            {
                i += 3;
                while i < bytes.len() {
                    if eval_source_line_terminator_len(bytes, i).is_some() {
                        break;
                    }
                    i = eval_source_advance_char(source, i);
                }
            }
            _ => return false,
        }
        if i < bytes.len() && eval_source_line_terminator_len(bytes, i).is_none() {
            at_line_start = false;
        }
    }
    true
}

pub(super) fn is_engine_completion_temp(name: &str) -> bool {
    name.starts_with("__cruft_fin_cv_")
}

thread_local! {

    static EVAL_ANALYSIS_PARSE_CACHE: std::cell::RefCell<
        Option<(String, std::rc::Rc<Option<rusty_js_ast::Module>>)>,
    > = const { std::cell::RefCell::new(None) };
    static EVAL_SOURCE_FACT_CACHE: std::cell::RefCell<
        Option<(String, bool, std::rc::Rc<EvalSourceFacts>)>,
    > = const { std::cell::RefCell::new(None) };
}

pub(crate) fn eval_parse_script_cached(source: &str) -> std::rc::Rc<Option<rusty_js_ast::Module>> {
    EVAL_ANALYSIS_PARSE_CACHE.with(|c| {
        if let Some((s, m)) = c.borrow().as_ref() {
            if s == source {
                return m.clone();
            }
        }
        let parsed = std::rc::Rc::new(rusty_js_parser::parse_script(source).ok());
        *c.borrow_mut() = Some((source.to_string(), parsed.clone()));
        parsed
    })
}

#[derive(Clone)]
pub(super) struct EvalSourceFacts {
    pub(super) parse_succeeded: bool,
    pub(super) source_is_strict: bool,
    pub(super) var_scoped_declarations: EvalVarScopedDeclarations,
    pub(super) top_level_lexical_names: Vec<String>,
    pub(super) top_level_const_lexical_names: Vec<String>,
    pub(super) direct_eval_static_form: Option<rusty_js_parser::DirectEvalStaticForm>,
    pub(super) expression_shaped: bool,
}

pub(super) struct EvalSourceLeadingRouting {
    pub(super) leading_brace: bool,
    pub(super) leading_declaration: bool,
}

pub(super) struct EvalExpressionWrapperSource {
    pub(super) stash_key: String,
    pub(super) expr_source: String,
}

pub(super) struct EvalStatementFallbackSource {
    pub(super) stmt_url: String,
    pub(super) completion_key: String,
}

pub(super) fn eval_expression_wrapper_source(
    eval_index: usize,
    source: &str,
) -> EvalExpressionWrapperSource {
    let stash_key = format!("__eval_out_{eval_index}");
    let expr_source = format!("{} = ({});", stash_key, source);
    EvalExpressionWrapperSource {
        stash_key,
        expr_source,
    }
}

pub(super) fn eval_statement_fallback_source(
    eval_index: usize,
    inherited_eval_url: Option<&str>,
) -> EvalStatementFallbackSource {
    let stmt_url = inherited_eval_url
        .map(|url| format!("{url}#indirect-eval:{eval_index}:stmt"))
        .unwrap_or_else(|| format!("file://<eval:{eval_index}:stmt>"));
    let completion_key = format!("__eval_cmpl_{eval_index}");
    EvalStatementFallbackSource {
        stmt_url,
        completion_key,
    }
}

pub(super) fn direct_eval_arguments_forbidden_static_form_error(
    eval_arguments_forbidden: bool,
    eval_static_form: Option<&rusty_js_parser::DirectEvalStaticForm>,
) -> Option<RuntimeError> {
    if eval_arguments_forbidden
        && matches!(
            eval_static_form,
            Some(rusty_js_parser::DirectEvalStaticForm::Arguments)
        )
    {
        return Some(RuntimeError::SyntaxError(
            "`arguments` is not allowed in a class field initializer".into(),
        ));
    }
    None
}

pub(super) fn direct_eval_strict_reserved_binding_error(
    strict_eval: bool,
    eval_var_names: &[String],
) -> Option<RuntimeError> {
    if !strict_eval {
        return None;
    }
    eval_var_names
        .iter()
        .find(|name| is_strict_mode_reserved_binding_name(name))
        .map(|name| {
            RuntimeError::SyntaxError(format!(
                "direct eval strict-mode declaration uses reserved binding '{}'",
                name
            ))
        })
}

pub(super) fn direct_eval_arguments_conflict_error(
    caller: &Frame<'_>,
    eval_var_names: &[String],
) -> Option<RuntimeError> {
    if caller_in_parameter_prologue(caller)
        && eval_var_names.iter().any(|name| name == "arguments")
        && caller_has_arguments_conflict_binding(caller)
    {
        return Some(RuntimeError::SyntaxError(
            "direct eval declaration conflicts with arguments binding".into(),
        ));
    }
    None
}

pub(super) fn direct_eval_parameter_name_conflict_error(
    caller: &Frame<'_>,
    eval_var_names: &[String],
) -> Option<RuntimeError> {
    if !caller_in_parameter_prologue(caller) {
        return None;
    }
    eval_var_names
        .iter()
        .find(|name| caller_has_parameter_binding(caller, name))
        .map(|name| {
            RuntimeError::SyntaxError(format!(
                "direct eval var declaration conflicts with parameter binding '{}'",
                name
            ))
        })
}

pub(super) fn direct_eval_lexical_conflict_error(
    caller: &Frame<'_>,
    strict_eval: bool,
    eval_var_names: &[String],
    eval_var_decls: &EvalVarScopedDeclarations,
) -> Option<RuntimeError> {
    if strict_eval || (caller.is_arrow && caller_in_parameter_prologue(caller)) {
        return None;
    }
    eval_var_names
        .iter()
        .find(|name| {
            caller_has_lexical_binding(caller, name)
                && !(caller.eval_var_env_is_global
                    && eval_var_decls
                        .block_function_vars
                        .iter()
                        .any(|n| n == *name)
                    && !eval_var_decls.vars.iter().any(|n| n == *name)
                    && !eval_var_decls.functions.iter().any(|f| f.name == **name))
        })
        .map(|name| {
            RuntimeError::SyntaxError(format!(
                "direct eval var declaration conflicts with lexical binding '{}'",
                name
            ))
        })
}

pub(super) fn direct_eval_static_form_context_error(
    caller: &Frame<'_>,
    eval_static_form: Option<&rusty_js_parser::DirectEvalStaticForm>,
    frame_allows_direct_eval_super: bool,
    frame_direct_eval_super_context_is_some: bool,
) -> Option<RuntimeError> {
    match eval_static_form {
        Some(rusty_js_parser::DirectEvalStaticForm::SuperProperty) => {
            if !frame_allows_direct_eval_super || !frame_direct_eval_super_context_is_some {
                return Some(RuntimeError::SyntaxError(
                    "`super` is not allowed in this direct eval context".into(),
                ));
            }
        }
        Some(rusty_js_parser::DirectEvalStaticForm::NewTarget) => {
            if (caller.is_arrow || caller.eval_var_env_is_global) && !caller.new_target_allowed {
                return Some(RuntimeError::SyntaxError(
                    "`new.target` is not allowed in this direct eval context".into(),
                ));
            }
        }
        Some(rusty_js_parser::DirectEvalStaticForm::Arguments) | None => {}
    }
    None
}

pub(super) fn collect_direct_eval_upvalue_overlays(
    caller: &Frame<'_>,
    eval_lexical_names: &std::collections::HashSet<String>,
    strict_eval: bool,
    eval_var_names: &[String],
) -> Vec<DirectEvalOverlay> {
    let caller_local_overlay_names: std::collections::HashSet<String> = caller
        .locals_names
        .iter()
        .filter_map(|desc| eval_overlay_binding_name(&desc.name))
        .collect();
    let mut overlay = Vec::new();
    for (slot, desc) in caller.upvalue_names.iter().enumerate() {
        if let Some(name) = eval_overlay_binding_name(&desc.name) {
            if caller_local_overlay_names.contains(&name) {
                continue;
            }
            if direct_eval_overlay_name_shadowed_by_eval_declaration(
                &name,
                eval_lexical_names,
                strict_eval,
                eval_var_names,
            ) {
                continue;
            }
            if matches!(
                caller.captured_bindings.get(slot),
                Some(CapturedBinding::GlobalObject { .. })
                    | Some(CapturedBinding::ScriptGlobalVar { .. })
            ) {
                continue;
            }
            if let Some(cell) = caller.upvalues.get(slot) {
                overlay.push(DirectEvalOverlay {
                    name,
                    value: cell.borrow().clone(),
                    target: DirectEvalOverlayTarget::Upvalue(cell.clone()),
                });
            }
        }
    }
    overlay
}

pub(super) struct DirectEvalLocalOverlayCellSharePlan {
    pub(super) overlays: Vec<DirectEvalOverlay>,
    pub(super) cell_shares: Vec<direct_eval_cell_share_plan::DirectEvalCellSharePlan>,
}

pub(super) fn collect_direct_eval_local_overlay_cell_share_plan(
    caller: &Frame<'_>,
    eval_lexical_names: &std::collections::HashSet<String>,
    strict_eval: bool,
    eval_var_names: &[String],
    eval_var_decls: &EvalVarScopedDeclarations,
    mut global_has_own_property: impl FnMut(&str) -> bool,
) -> DirectEvalLocalOverlayCellSharePlan {
    let mut overlays = Vec::new();
    let mut cell_shares = Vec::new();
    let caller_in_parameter_prologue = caller_in_parameter_prologue(caller);

    for (slot, desc) in caller.locals_names.iter().enumerate() {
        let Some(name) = eval_overlay_binding_name(&desc.name) else {
            continue;
        };
        if direct_eval_overlay_name_shadowed_by_eval_declaration(
            &name,
            eval_lexical_names,
            strict_eval,
            eval_var_names,
        ) {
            continue;
        }

        let binding_plan = direct_eval_cell_share_plan::classify_direct_eval_local_binding_plan(
            slot,
            name.clone(),
            matches!(desc.kind, rusty_js_ast::VariableKind::Const),
            matches!(
                caller.local_captured_bindings.get(slot),
                Some(Some(CapturedBinding::ImmutableSelfName { .. }))
            ),
            caller.eval_var_env_is_global,
            desc.depth,
            matches!(desc.kind, rusty_js_ast::VariableKind::Var),
            global_has_own_property(&name),
            eval_var_names.iter().any(|n| *n == name),
            caller_in_parameter_prologue,
            slot < caller.param_count,
            eval_var_decls
                .block_function_vars
                .iter()
                .any(|n| n == &name),
            eval_var_decls.vars.iter().any(|n| n == &name),
            eval_var_decls.functions.iter().any(|f| f.name == name),
        );
        match binding_plan {
            direct_eval_cell_share_plan::DirectEvalLocalBindingPlan::Share(plan) => {
                cell_shares.push(plan);
            }
            direct_eval_cell_share_plan::DirectEvalLocalBindingPlan::SkipGlobalOwned => {}
            direct_eval_cell_share_plan::DirectEvalLocalBindingPlan::Overlay => {
                overlays.push(DirectEvalOverlay {
                    name,
                    value: caller.read_local(slot),
                    target: DirectEvalOverlayTarget::Local(slot),
                });
            }
        }
    }

    DirectEvalLocalOverlayCellSharePlan {
        overlays,
        cell_shares,
    }
}

pub(super) fn eval_source_leading_routing(source: &str) -> EvalSourceLeadingRouting {
    let t = source.trim_start();
    EvalSourceLeadingRouting {
        leading_brace: t.starts_with('{'),
        leading_declaration: eval_source_leading_declaration(t),
    }
}

pub(super) fn eval_source_facts(source: &str, force_strict: bool) -> std::rc::Rc<EvalSourceFacts> {
    EVAL_SOURCE_FACT_CACHE.with(|c| {
        if let Some((s, strict, facts)) = c.borrow().as_ref() {
            if s == source && *strict == force_strict {
                return facts.clone();
            }
        }
        let facts = std::rc::Rc::new(build_eval_source_facts(source, force_strict));
        *c.borrow_mut() = Some((source.to_string(), force_strict, facts.clone()));
        facts
    })
}

pub(super) fn eval_expression_completion_carrier_admissible(
    eval_completion_facts: &EvalSourceFacts,
    strict_completion_facts: &EvalSourceFacts,
    with_active_with_count: usize,
    ambient_private_names_empty: bool,
) -> bool {
    eval_completion_facts.parse_succeeded
        && eval_completion_facts.expression_shaped
        && eval_completion_facts
            .var_scoped_declarations
            .vars
            .is_empty()
        && eval_completion_facts
            .var_scoped_declarations
            .functions
            .is_empty()
        && eval_completion_facts
            .var_scoped_declarations
            .block_function_vars
            .is_empty()
        && eval_completion_facts.top_level_lexical_names.is_empty()
        && eval_completion_facts
            .top_level_const_lexical_names
            .is_empty()
        && eval_completion_facts.direct_eval_static_form.is_none()
        && strict_completion_facts.direct_eval_static_form.is_none()
        && with_active_with_count == 0
        && ambient_private_names_empty
}

fn build_eval_source_facts(source: &str, force_strict: bool) -> EvalSourceFacts {
    let parsed = if force_strict {
        rusty_js_parser::parse_module_force_strict(source)
    } else {
        rusty_js_parser::parse_script(source)
    };
    let Ok(module) = parsed else {
        return EvalSourceFacts {
            parse_succeeded: false,
            source_is_strict: false,
            var_scoped_declarations: eval_var_scoped_declarations_fallback(source),
            top_level_lexical_names: Vec::new(),
            top_level_const_lexical_names: Vec::new(),
            direct_eval_static_form: None,
            expression_shaped: false,
        };
    };

    let stmts = module_statement_refs(&module);
    let source_is_strict = eval_module_source_is_strict(source, &module);
    let var_scoped_declarations = eval_var_scoped_declarations_from_module(&module);
    let top_level_lexical_names = eval_top_level_lexical_names_from_stmts(&stmts);
    let top_level_const_lexical_names = eval_top_level_const_lexical_names_from_stmts(&stmts);
    let direct_eval_static_form = rusty_js_parser::direct_eval_static_form_for_module(&module);
    let expression_shaped = eval_source_expression_shaped(source, &module);

    EvalSourceFacts {
        parse_succeeded: true,
        source_is_strict,
        var_scoped_declarations,
        top_level_lexical_names,
        top_level_const_lexical_names,
        direct_eval_static_form,
        expression_shaped,
    }
}

fn module_statement_refs(module: &rusty_js_ast::Module) -> Vec<&rusty_js_ast::Stmt> {
    let mut stmts = Vec::new();
    for item in &module.body {
        if let rusty_js_ast::ModuleItem::Statement(stmt) = item {
            stmts.push(stmt);
        }
    }
    stmts
}

fn eval_source_expression_shaped(source: &str, module: &rusty_js_ast::Module) -> bool {
    let leading = eval_source_leading_routing(source);
    if leading.leading_brace || leading.leading_declaration {
        return false;
    }
    matches!(
        module.body.as_slice(),
        [rusty_js_ast::ModuleItem::Statement(
            rusty_js_ast::Stmt::Expression { .. }
        )]
    )
}

fn eval_source_leading_declaration(t: &str) -> bool {
    fn kw(s: &str, k: &str) -> bool {
        s.strip_prefix(k)
            .is_some_and(|r| !r.starts_with(|c: char| c.is_alphanumeric() || c == '_' || c == '$'))
    }
    kw(t, "function")
        || kw(t, "class")
        || t.strip_prefix("async")
            .is_some_and(|r| r.starts_with(char::is_whitespace) && kw(r.trim_start(), "function"))
}

fn eval_module_source_is_strict(source: &str, module: &rusty_js_ast::Module) -> bool {
    for item in &module.body {
        let rusty_js_ast::ModuleItem::Statement(stmt) = item else {
            return false;
        };
        match stmt {
            rusty_js_ast::Stmt::Expression { expr, .. } => match expr {
                rusty_js_ast::Expr::StringLiteral { value, span } => {
                    let raw = source.get(span.start()..span.end()).unwrap_or("");
                    if value == "use strict" && (raw == "\"use strict\"" || raw == "'use strict'") {
                        return true;
                    }
                    continue;
                }
                _ => return false,
            },
            _ => return false,
        }
    }
    false
}

pub(super) fn eval_source_is_strict(source: &str) -> bool {
    eval_source_facts(source, false).source_is_strict
}

pub(super) fn simple_delete_identifier_eval_source(source: &str) -> Option<String> {
    let mut rest = source.trim();
    rest = rest.strip_prefix("delete")?.trim_start();
    if let Some(stripped) = rest.strip_suffix(';') {
        rest = stripped.trim_end();
    }
    let mut chars = rest.chars();
    let first = chars.next()?;
    if !(first == '_' || first == '$' || first.is_ascii_alphabetic()) {
        return None;
    }
    if !chars.all(|c| c == '_' || c == '$' || c.is_ascii_alphanumeric()) {
        return None;
    }
    Some(rest.to_string())
}

#[derive(Clone, Default)]
pub(super) struct EvalVarScopedDeclarations {
    pub(super) vars: Vec<String>,
    pub(super) block_function_vars: Vec<String>,
    pub(super) functions: Vec<EvalFunctionDeclaration>,
}

impl EvalVarScopedDeclarations {
    pub(super) fn names(&self) -> Vec<String> {
        let mut names = self.vars.clone();
        names.extend(self.block_function_vars.clone());
        for function in &self.functions {
            names.push(function.name.clone());
        }
        names
    }
}

#[derive(Clone)]
pub(super) struct EvalFunctionDeclaration {
    pub(super) name: String,
    pub(super) return_value: Value,
}

pub(super) fn eval_var_scoped_declarations(source: &str) -> EvalVarScopedDeclarations {
    eval_source_facts(source, false)
        .var_scoped_declarations
        .clone()
}

fn eval_var_scoped_declarations_from_module(
    module: &rusty_js_ast::Module,
) -> EvalVarScopedDeclarations {
    let mut decls = EvalVarScopedDeclarations::default();
    let mut top_level_stmts = Vec::new();
    for item in &module.body {
        if let rusty_js_ast::ModuleItem::Statement(stmt) = item {
            top_level_stmts.push(stmt.clone());
        }
    }
    let mut top_lex = Vec::new();
    block_level_lexical_names(&top_level_stmts, &mut top_lex);
    let top_blocked: std::collections::HashSet<String> = top_lex.into_iter().collect();
    for item in &module.body {
        match item {
            rusty_js_ast::ModuleItem::Statement(stmt) => {
                collect_stmt_var_scoped_declarations_b(stmt, &mut decls, &top_blocked, false);
            }
            rusty_js_ast::ModuleItem::Export(export) => match export {
                rusty_js_ast::ExportDeclaration::Declaration {
                    decl_stmt: Some(stmt),
                    ..
                } => collect_stmt_var_scoped_declarations_b(stmt, &mut decls, &top_blocked, false),
                _ => {}
            },
            _ => {}
        }
    }

    decls
}

pub(super) fn eval_top_level_lexical_names(source: &str) -> Vec<String> {
    eval_source_facts(source, false)
        .top_level_lexical_names
        .clone()
}

pub(super) fn eval_top_level_const_lexical_names(source: &str) -> Vec<String> {
    eval_source_facts(source, false)
        .top_level_const_lexical_names
        .clone()
}

fn eval_top_level_lexical_names_from_stmts(stmts: &[&rusty_js_ast::Stmt]) -> Vec<String> {
    let owned: Vec<rusty_js_ast::Stmt> = stmts.iter().map(|stmt| (*stmt).clone()).collect();
    let mut out = Vec::new();
    block_level_lexical_names(&owned, &mut out);
    out
}

fn eval_top_level_const_lexical_names_from_stmts(stmts: &[&rusty_js_ast::Stmt]) -> Vec<String> {
    let mut out = Vec::new();
    for stmt in stmts {
        collect_top_level_const_lexical_names(stmt, &mut out);
    }
    out
}

fn eval_var_scoped_declarations_fallback(source: &str) -> EvalVarScopedDeclarations {
    let mut decls = EvalVarScopedDeclarations::default();
    let bytes = source.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if keyword_at(source, i, "var") {
            if let Some((name, next)) = read_identifier_after_keyword(source, i + 3) {
                decls.vars.push(name);
                i = next;
                continue;
            }
        }
        if keyword_at(source, i, "function") {
            if let Some((name, next)) = read_identifier_after_keyword(source, i + 8) {
                let return_value = fallback_function_return_value(&source[next..]);
                decls
                    .functions
                    .push(EvalFunctionDeclaration { name, return_value });
                i = next;
                continue;
            }
        }
        i += 1;
    }
    decls
}

fn keyword_at(source: &str, offset: usize, keyword: &str) -> bool {
    let end = offset + keyword.len();
    if end > source.len() || !source.is_char_boundary(offset) || !source.is_char_boundary(end) {
        return false;
    }
    source[offset..].starts_with(keyword)
        && source[..offset]
            .chars()
            .next_back()
            .map(|c| !is_identifier_continue(c))
            .unwrap_or(true)
        && source[end..]
            .chars()
            .next()
            .map(|c| !is_identifier_continue(c))
            .unwrap_or(true)
}

fn read_identifier_after_keyword(source: &str, mut offset: usize) -> Option<(String, usize)> {
    while let Some(c) = source[offset..].chars().next() {
        if !is_es_whitespace_or_lineterm(c) {
            break;
        }
        offset += c.len_utf8();
    }
    let mut chars = source[offset..].char_indices();
    let (_, first) = chars.next()?;
    if !is_identifier_start(first) {
        return None;
    }
    let mut end = offset + first.len_utf8();
    for (idx, c) in chars {
        if !is_identifier_continue(c) {
            break;
        }
        end = offset + idx + c.len_utf8();
    }
    Some((source[offset..end].to_string(), end))
}

fn fallback_function_return_value(source_after_name: &str) -> Value {
    let Some(return_idx) = source_after_name.find("return") else {
        return Value::Undefined;
    };
    let rest = es_trim_start(&source_after_name[return_idx + 6..]);
    let literal = rest
        .split(|c| matches!(c, ';' | '}'))
        .next()
        .map(es_trim)
        .unwrap_or_default();
    match literal.as_str() {
        "undefined" => Value::Undefined,
        "null" => Value::Null,
        "true" => Value::Boolean(true),
        "false" => Value::Boolean(false),
        _ => literal
            .parse::<f64>()
            .map(Value::Number)
            .unwrap_or(Value::Undefined),
    }
}

pub(super) fn native_tostring_name_is_renderable_property_name(name: &str) -> bool {
    let ident = name
        .strip_prefix("get ")
        .or_else(|| name.strip_prefix("set "))
        .unwrap_or(name);
    if ident.starts_with('[') && ident.ends_with(']') && ident.len() > 2 {
        return true;
    }
    if !ident.is_empty() && ident.chars().all(|c| c.is_ascii_digit()) {
        return true;
    }
    let mut chars = ident.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    is_identifier_start(first) && chars.all(is_identifier_continue)
}

fn is_identifier_start(c: char) -> bool {
    c == '_' || c == '$' || c.is_ascii_alphabetic()
}

fn is_identifier_continue(c: char) -> bool {
    is_identifier_start(c) || c.is_ascii_digit()
}

fn block_level_lexical_names(stmts: &[rusty_js_ast::Stmt], out: &mut Vec<String>) {
    use rusty_js_ast::{Stmt, VariableKind};
    for s in stmts {
        match s {
            Stmt::Variable(v) if matches!(v.kind, VariableKind::Let | VariableKind::Const) => {
                for d in &v.declarators {
                    collect_binding_pattern_names(&d.target, out);
                }
            }
            Stmt::ClassDecl { name: Some(n), .. } => out.push(n.name.clone()),
            _ => {}
        }
    }
}

fn collect_top_level_const_lexical_names(stmt: &rusty_js_ast::Stmt, out: &mut Vec<String>) {
    use rusty_js_ast::{Stmt, VariableKind};
    match stmt {
        Stmt::Variable(var) if matches!(var.kind, VariableKind::Const) => {
            for decl in &var.declarators {
                collect_binding_pattern_names(&decl.target, out);
            }
        }
        Stmt::ClassDecl { name: Some(n), .. } => out.push(n.name.clone()),
        _ => {}
    }
}

fn collect_stmt_var_scoped_declarations_b(
    stmt: &rusty_js_ast::Stmt,
    out: &mut EvalVarScopedDeclarations,
    blocked: &std::collections::HashSet<String>,
    nested: bool,
) {
    use rusty_js_ast::{ForBinding, ForInit, Stmt, VariableKind};

    let for_head_lexicals = |init: Option<&ForInit>| -> Vec<String> {
        let mut names = Vec::new();
        if let Some(ForInit::Variable(var)) = init {
            if matches!(var.kind, VariableKind::Let | VariableKind::Const) {
                for decl in &var.declarators {
                    collect_binding_pattern_names(&decl.target, &mut names);
                }
            }
        }
        names
    };
    let for_binding_lexicals = |left: &ForBinding| -> Vec<String> {
        let mut names = Vec::new();
        if let ForBinding::Decl {
            kind: VariableKind::Let | VariableKind::Const,
            target,
            ..
        } = left
        {
            collect_binding_pattern_names(target, &mut names);
        }
        names
    };
    let extend = |blocked: &std::collections::HashSet<String>, add: Vec<String>| {
        if add.is_empty() {
            blocked.clone()
        } else {
            let mut b = blocked.clone();
            b.extend(add);
            b
        }
    };

    match stmt {
        Stmt::Variable(var) if var.kind == VariableKind::Var => {
            for decl in &var.declarators {
                collect_binding_pattern_names(&decl.target, &mut out.vars);
            }
        }
        Stmt::FunctionDecl {
            name,
            body,
            is_async,
            is_generator,
            ..
        } => {
            if let Some(binding) = name {
                if !blocked.contains(&binding.name) {
                    if nested {
                        if !is_async && !is_generator {
                            out.block_function_vars.push(binding.name.clone());
                        }
                    } else {
                        out.functions.push(EvalFunctionDeclaration {
                            name: binding.name.clone(),
                            return_value: eval_function_return_value(body),
                        });
                    }
                }
            }
        }
        Stmt::Block { body, .. } => {
            let mut lex = Vec::new();
            block_level_lexical_names(body, &mut lex);
            let inner = extend(blocked, lex);
            for stmt in body {
                collect_stmt_var_scoped_declarations_b(stmt, out, &inner, true);
            }
        }
        Stmt::If {
            consequent,
            alternate,
            ..
        } => {
            collect_stmt_var_scoped_declarations_b(consequent, out, blocked, true);
            if let Some(alternate) = alternate {
                collect_stmt_var_scoped_declarations_b(alternate, out, blocked, true);
            }
        }
        Stmt::For { init, body, .. } => {
            if let Some(ForInit::Variable(var)) = init.as_deref() {
                if var.kind == VariableKind::Var {
                    for decl in &var.declarators {
                        collect_binding_pattern_names(&decl.target, &mut out.vars);
                    }
                }
            }
            let inner = extend(blocked, for_head_lexicals(init.as_deref()));
            collect_stmt_var_scoped_declarations_b(body, out, &inner, true);
        }
        Stmt::ForIn { left, body, .. } | Stmt::ForOf { left, body, .. } => {
            if let ForBinding::Decl {
                kind: VariableKind::Var,
                target,
                ..
            } = left.as_ref()
            {
                collect_binding_pattern_names(target, &mut out.vars);
            }
            let inner = extend(blocked, for_binding_lexicals(left));
            collect_stmt_var_scoped_declarations_b(body, out, &inner, true);
        }
        Stmt::While { body, .. } | Stmt::DoWhile { body, .. } | Stmt::With { body, .. } => {
            collect_stmt_var_scoped_declarations_b(body, out, blocked, true);
        }
        Stmt::Switch { cases, .. } => {
            let mut lex = Vec::new();
            for case in cases {
                block_level_lexical_names(&case.consequent, &mut lex);
            }
            let inner = extend(blocked, lex);
            for case in cases {
                for stmt in &case.consequent {
                    collect_stmt_var_scoped_declarations_b(stmt, out, &inner, true);
                }
            }
        }
        Stmt::Try {
            block,
            handler,
            finalizer,
            ..
        } => {
            collect_stmt_var_scoped_declarations_b(block, out, blocked, true);
            if let Some(catch) = handler {
                let inner = match &catch.param {
                    Some(p) if !matches!(p, rusty_js_ast::BindingPattern::Identifier(_)) => {
                        let mut names = Vec::new();
                        collect_binding_pattern_names(p, &mut names);
                        extend(blocked, names)
                    }
                    _ => blocked.clone(),
                };
                collect_stmt_var_scoped_declarations_b(&catch.body, out, &inner, true);
            }
            if let Some(finalizer) = finalizer {
                collect_stmt_var_scoped_declarations_b(finalizer, out, blocked, true);
            }
        }
        Stmt::Labelled { body, .. } => {
            collect_stmt_var_scoped_declarations_b(body, out, blocked, true)
        }
        _ => {}
    }
}

fn eval_function_return_value(body: &[rusty_js_ast::Stmt]) -> Value {
    use rusty_js_ast::{Expr, Stmt};

    if let [Stmt::Return {
        argument: Some(expr),
        ..
    }] = body
    {
        match expr {
            Expr::NumberLiteral { value, .. } => Value::Number(*value),
            Expr::StringLiteral { value, .. } => {
                Value::String(Rc::new(crate::value::JsString::from(value.clone())))
            }
            Expr::BoolLiteral { value, .. } => Value::Boolean(*value),
            Expr::NullLiteral { .. } => Value::Null,
            _ => Value::Undefined,
        }
    } else {
        Value::Undefined
    }
}

fn collect_binding_pattern_names(pattern: &rusty_js_ast::BindingPattern, out: &mut Vec<String>) {
    for binding in pattern.collect_names() {
        out.push(binding.name.clone());
    }
}

pub(super) fn is_strict_mode_reserved_binding_name(name: &str) -> bool {
    matches!(
        name,
        "eval"
            | "arguments"
            | "yield"
            | "implements"
            | "interface"
            | "let"
            | "package"
            | "private"
            | "protected"
            | "public"
            | "static"
    )
}

pub(super) fn eval_overlay_binding_name(name: &str) -> Option<String> {
    if name.contains(".super.") || name.contains(".home>") {
        return Some(name.to_string());
    }
    let logical = if let Some(rest) = name.strip_prefix("<scoped@") {
        rest.split_once('>')
            .map(|(_, suffix)| suffix)
            .unwrap_or(name)
    } else {
        name
    };
    let mut chars = logical.chars();
    let first = chars.next()?;
    if !(first == '_' || first == '$' || first.is_ascii_alphabetic()) {
        return None;
    }
    if chars.all(|c| c == '_' || c == '$' || c.is_ascii_alphanumeric()) {
        Some(logical.to_string())
    } else {
        None
    }
}

pub(super) fn direct_eval_overlay_name_shadowed_by_eval_declaration(
    name: &str,
    eval_lexical_names: &std::collections::HashSet<String>,
    strict_eval: bool,
    eval_var_names: &[String],
) -> bool {
    eval_lexical_names.contains(name) || (strict_eval && eval_var_names.iter().any(|n| n == name))
}

pub(super) fn caller_has_arguments_conflict_binding(frame: &Frame<'_>) -> bool {
    frame.locals_names.iter().enumerate().any(|(slot, desc)| {
        Runtime::direct_eval_binding_name(&desc.name) == "arguments"
            && if frame.is_arrow {
                slot < frame.param_count
            } else {
                desc.depth == 0
            }
    })
}

pub(super) fn caller_has_lexical_binding(frame: &Frame<'_>, name: &str) -> bool {

    frame.locals_names.iter().enumerate().any(|(slot, desc)| {
        slot >= frame.param_count
            && Runtime::direct_eval_binding_name(&desc.name) == name
            && !frame
                .catch_param_names
                .iter()
                .any(|n| Runtime::direct_eval_binding_name(n) == name)
            && matches!(
                desc.kind,
                rusty_js_ast::VariableKind::Let | rusty_js_ast::VariableKind::Const
            )
    })
}

pub(super) fn caller_in_parameter_prologue(frame: &Frame<'_>) -> bool {
    frame.param_prologue_end > 0 && frame.pc <= frame.param_prologue_end
}

pub(super) fn caller_has_parameter_binding(frame: &Frame<'_>, name: &str) -> bool {
    frame
        .locals_names
        .iter()
        .take(frame.param_count)
        .any(|desc| Runtime::direct_eval_binding_name(&desc.name) == name)
}

pub(super) fn direct_eval_super_context(
    frame: &Frame<'_>,
) -> Option<rusty_js_bytecode::DirectEvalSuperContext> {
    let mut out = None;
    for desc in frame.upvalue_names {
        direct_eval_super_context_visit(&mut out, &desc.name);
    }
    for desc in frame.locals_names {
        direct_eval_super_context_visit(&mut out, &desc.name);
    }
    if let Some(ctx) = &mut out {
        ctx.in_constructor = frame.derived_initial_this.is_some();
    }
    out
}

pub(super) fn direct_eval_super_context_visit(
    out: &mut Option<rusty_js_bytecode::DirectEvalSuperContext>,
    name: &str,
) {

    let is_class_prototype_home = name.starts_with("<class$") && name.ends_with(".proto>");
    let ctx = if name.contains(".super.") || name.contains(".home>") || is_class_prototype_home {
        out.get_or_insert_with(rusty_js_bytecode::DirectEvalSuperContext::default)
    } else {
        return;
    };
    if name.contains(".super.ctor") {
        ctx.super_ctor_name = Some(name.to_string());
        ctx.super_home_name = None;
    } else if name.contains(".super.proto") {
        ctx.super_proto_name = Some(name.to_string());
        ctx.super_home_name = None;
    } else if (name.contains(".home>") || is_class_prototype_home)
        && ctx.super_ctor_name.is_none()
        && ctx.super_proto_name.is_none()
    {
        ctx.super_home_name = Some(name.to_string());
    }
}

pub(super) fn augment_direct_eval_super_private_home_overlay(
    super_context: &mut Option<rusty_js_bytecode::DirectEvalSuperContext>,
    overlay: &mut Vec<DirectEvalOverlay>,
    private_home: Option<ObjectRef>,
) {
    for entry in overlay.iter() {
        direct_eval_super_context_visit(super_context, &entry.name);
    }
    let Some(home) = private_home else {
        return;
    };
    const DIRECT_EVAL_HOME_NAME: &str = "<direct.eval.home>";
    if super_context.is_none() {
        *super_context = Some(rusty_js_bytecode::DirectEvalSuperContext {
            super_home_name: Some(DIRECT_EVAL_HOME_NAME.to_string()),
            ..Default::default()
        });
    }
    if !overlay
        .iter()
        .any(|entry| entry.name == DIRECT_EVAL_HOME_NAME)
    {
        overlay.push(DirectEvalOverlay {
            name: DIRECT_EVAL_HOME_NAME.to_string(),
            value: Value::Object(home),
            target: DirectEvalOverlayTarget::Temporary,
        });
    }
}

pub(super) struct DirectEvalOverlay {
    pub(super) name: String,
    pub(super) value: Value,
    pub(super) target: DirectEvalOverlayTarget,
}

pub(super) struct DirectEvalGlobalShadow {
    pub(super) name: String,
    pub(super) saved_global: Option<Value>,
}

pub(super) enum DirectEvalOverlayTarget {
    Upvalue(UpvalueCell),
    Local(usize),
    Temporary,
}
