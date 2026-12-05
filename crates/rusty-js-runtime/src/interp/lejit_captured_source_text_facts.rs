use super::lejit_osr_types::{
    CapturedAggregateChildrenFlagsFact, CapturedAsNodeArrayFact, CapturedBaseDeclarationFact,
    CapturedContextFlagOutsideFact, CapturedCreateIdentifierFact, CapturedCreateNodeArrayFact,
    CapturedCreateTokenFact, CapturedCurrentNodeFact, CapturedFactoryNodeArrayFact,
    CapturedFunctionTypeStartFact, CapturedIdentifierTokenPredicateFact,
    CapturedJsDocTokenAsciiFact, CapturedListTerminatorFact, CapturedParseExpectedSuccessFact,
    CapturedParseIdentifierFact, CapturedParseIdentifierNameFact, CapturedParseListElementFact,
    CapturedParseNonArrayTypeFact, CapturedParsePostfixTypeOrHigherFact,
    CapturedParseTokenNodeFact, CapturedScanIdentifierAsciiFact, CapturedSpeculationHelperFact,
    CapturedSpeculationTransactionFact, CapturedTypeOperatorOrHigherFact,
    CapturedTypeReferenceNodeFact, CapturedUnionIntersectionWrapperFact,
    CapturedUnionOrIntersectionTypeFact,
};
use super::Runtime;
use crate::value::{UpvalueCell, Value};
use rusty_js_bytecode::compiler::FunctionProto;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct CapturedScanIdentifierAsciiStaticFacts {
    code_point_unchecked: usize,
    pos: usize,
    end: usize,
    token_start: usize,
    token_value: usize,
    get_identifier_token: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct CapturedJsDocTokenAsciiStaticFacts {
    code_point_unchecked: usize,
    pos: usize,
    end: usize,
    full_start_pos: usize,
    token_start: usize,
    token_flags: usize,
    token: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct CapturedSpeculationTransactionStaticFacts {
    pos: usize,
    full_start_pos: usize,
    token_start: usize,
    token: usize,
    token_value: usize,
    token_flags: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct CapturedContextFlagOutsideStaticFacts {
    context_flags: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct CapturedCreateNodeArrayStaticFacts {
    factory_create_node_array: usize,
    set_text_range_pos_end: usize,
    scanner: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct CapturedAsNodeArrayStaticFacts {
    create_node_array: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct CapturedFactoryNodeArrayStaticFacts {
    empty_array: usize,
    is_node_array: usize,
    aggregate_children_flags: usize,
    debug: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct CapturedAggregateChildrenFlagsStaticFacts {
    propagate_child_flags: usize,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct CapturedBaseDeclarationStaticFacts {
    create_base_node: usize,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct CapturedTypeReferenceNodeStaticFacts {
    create_base_node: usize,
    as_name: usize,
    parenthesizer_rules: usize,
    create_node_array: usize,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct CapturedParseNonArrayTypeStaticFacts {
    token: usize,
    try_parse: usize,
    parse_keyword_and_no_dot: usize,
    parse_type_reference: usize,
    parse_literal_type_node: usize,
    parse_token_node: usize,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct CapturedParsePostfixTypeOrHigherStaticFacts {
    get_node_pos: usize,
    parse_non_array_type: usize,
    scanner: usize,
    token: usize,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct CapturedCreateTokenStaticFacts {
    create_base_token: usize,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct CapturedCreateIdentifierStaticFacts {
    string_to_token: usize,
    escape_leading_underscores: usize,
    create_base_identifier: usize,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct CapturedParseIdentifierNameStaticFacts {
    token: usize,
    token_is_identifier_or_keyword: usize,
    create_identifier: usize,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct CapturedParseIdentifierStaticFacts {
    is_identifier: usize,
    create_identifier: usize,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct CapturedUnionOrIntersectionTypeStaticFacts {
    get_node_pos: usize,
    parse_optional: usize,
    parse_function_or_constructor_type_to_error: usize,
    token: usize,
    create_node_array: usize,
    finish_node: usize,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct CapturedTypeOperatorOrHigherStaticFacts {
    token: usize,
    parse_type_operator: usize,
    parse_infer_type: usize,
    allow_conditional_types_and: usize,
    parse_postfix_type_or_higher: usize,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct CapturedListTerminatorStaticFacts {
    token: usize,
    is_variable_declarator_list_terminator: usize,
    look_ahead: usize,
    next_token_is_slash: usize,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct CapturedParseListElementStaticFacts {
    current_node: usize,
    consume_node: usize,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct CapturedCurrentNodeStaticFacts {
    syntax_cursor: usize,
    scanner: usize,
    parse_error_before_next_finished_node: usize,
    context_flags: usize,
    is_reusable_parsing_context: usize,
    node_is_missing: usize,
    intersects_incremental_change: usize,
    contains_parse_error: usize,
    can_reuse_node: usize,
    can_have_jsdoc: usize,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct CapturedFunctionTypeStartStaticFacts {
    token: usize,
    look_ahead: usize,
    is_unambiguously_start_of_function_type: usize,
    next_token_is_new_keyword: usize,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct CapturedLookAheadStaticFacts {
    speculation_helper: usize,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct CapturedSpeculationHelperStaticFacts {
    current_token: usize,
    parse_diagnostics: usize,
    parse_error_before_next_finished_node: usize,
    context_flags: usize,
    scanner: usize,
    debug: usize,
}

fn captured_source_text_fact_gate(closure: &crate::value::ClosureInternals) -> Option<&str> {

    if closure.upvalues.is_empty() {
        return None;
    }
    source_text_fact_gate(closure)
}

fn source_text_fact_gate(closure: &crate::value::ClosureInternals) -> Option<&str> {
    if std::env::var_os("CRUFT_LEJIT_ALLOW_SOURCE_TEXT_FACTS").is_none() {
        return None;
    }
    closure
        .proto
        .source_text
        .as_ref()
        .map(|source| source.as_str())
}

fn captured_source_text_fact_gate_for_proven_parser_shell(
    closure: &crate::value::ClosureInternals,
) -> Option<&str> {
    if closure.upvalues.is_empty() {
        return None;
    }
    closure
        .proto
        .source_text
        .as_ref()
        .map(|source| source.as_str())
}

pub(super) fn captured_jsdoc_token_ascii_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedJsDocTokenAsciiStaticFacts> {
    let source = proto.source_text.as_deref()?;
    if !source.contains("function scanJsDocToken()")
        || !source.contains("fullStartPos = tokenStart = pos")
        || !source.contains("tokenFlags = 0")
        || !source.contains("switch (ch)")
        || !source.contains("return token = 5")
        || !source.contains("return token = 60")
        || !source.contains("return token = getIdentifierToken()")
    {
        return None;
    }
    if proto.params != 0 || proto.bytecode.len() > 4096 {
        return None;
    }
    let named_slot = |name: &str| proto.upvalues.iter().position(|desc| desc.name == name);
    Some(CapturedJsDocTokenAsciiStaticFacts {
        code_point_unchecked: named_slot("codePointUnchecked")?,
        pos: named_slot("pos")?,
        end: named_slot("end")?,
        full_start_pos: named_slot("fullStartPos")?,
        token_start: named_slot("tokenStart")?,
        token_flags: named_slot("tokenFlags")?,
        token: named_slot("token")?,
    })
}

pub(super) fn captured_jsdoc_token_ascii_fact_for_closure(
    rt: &Runtime,
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedJsDocTokenAsciiFact> {
    captured_source_text_fact_gate(closure)?;
    let static_facts = captured_jsdoc_token_ascii_static_facts_for_proto(&closure.proto)?;
    let code_point_unchecked = closure
        .upvalues
        .get(static_facts.code_point_unchecked)
        .cloned()?;
    let text = captured_string_cell_from_closure_value(rt, &code_point_unchecked.borrow(), 3)?;
    Some(CapturedJsDocTokenAsciiFact {
        text,
        pos: closure.upvalues.get(static_facts.pos).cloned()?,
        end: closure.upvalues.get(static_facts.end).cloned()?,
        full_start_pos: closure.upvalues.get(static_facts.full_start_pos).cloned()?,
        token_start: closure.upvalues.get(static_facts.token_start).cloned()?,
        token_flags: closure.upvalues.get(static_facts.token_flags).cloned()?,
        token: closure.upvalues.get(static_facts.token).cloned()?,
    })
}

pub(super) fn captured_scan_identifier_ascii_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedScanIdentifierAsciiStaticFacts> {
    let source = proto.source_text.as_deref()?;
    if !source.contains("function scanIdentifier(startCharacter, languageVersion2)")
        || !source.contains("let ch = startCharacter")
        || !source.contains("isIdentifierStart(ch, languageVersion2)")
        || !source.contains("pos += charSize(ch)")
        || !source.contains("isIdentifierPart(ch = codePointUnchecked(pos), languageVersion2)")
        || !source.contains("tokenValue = text.substring(tokenStart, pos)")
        || !source.contains("if (ch === 92")
        || !source.contains("tokenValue += scanIdentifierParts()")
        || !source.contains("return getIdentifierToken()")
    {
        return None;
    }
    if proto.params != 2 || proto.bytecode.len() > 1024 {
        return None;
    }
    let named_slot = |name: &str| proto.upvalues.iter().position(|desc| desc.name == name);
    Some(CapturedScanIdentifierAsciiStaticFacts {
        code_point_unchecked: named_slot("codePointUnchecked")?,
        pos: named_slot("pos")?,
        end: named_slot("end")?,
        token_start: named_slot("tokenStart")?,
        token_value: named_slot("tokenValue")?,
        get_identifier_token: named_slot("getIdentifierToken")?,
    })
}

pub(super) fn captured_scan_identifier_ascii_fact_for_closure(
    rt: &Runtime,
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedScanIdentifierAsciiFact> {

    captured_source_text_fact_gate(closure)?;
    let static_facts = captured_scan_identifier_ascii_static_facts_for_proto(&closure.proto)?;
    let code_point_unchecked = closure
        .upvalues
        .get(static_facts.code_point_unchecked)
        .cloned()?;
    let text = captured_string_cell_from_closure_value(rt, &code_point_unchecked.borrow(), 3)?;
    let get_identifier_token = closure
        .upvalues
        .get(static_facts.get_identifier_token)?
        .borrow()
        .clone();
    let Value::Object(get_identifier_token_id) = &get_identifier_token else {
        return None;
    };
    if !matches!(
        rt.obj(*get_identifier_token_id).internal_kind,
        crate::value::InternalKind::Closure(_)
    ) {
        return None;
    }
    Some(CapturedScanIdentifierAsciiFact {
        text,
        pos: closure.upvalues.get(static_facts.pos).cloned()?,
        end: closure.upvalues.get(static_facts.end).cloned()?,
        token_start: closure.upvalues.get(static_facts.token_start).cloned()?,
        token_value: closure.upvalues.get(static_facts.token_value).cloned()?,
        get_identifier_token,
    })
}

pub(super) fn captured_speculation_transaction_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedSpeculationTransactionStaticFacts> {
    let source = proto.source_text.as_deref()?;
    if !source.contains("function speculationHelper(callback, isLookahead)")
        || !source.contains("const savePos = pos")
        || !source.contains("const saveStartPos = fullStartPos")
        || !source.contains("const saveTokenPos = tokenStart")
        || !source.contains("const saveToken = token")
        || !source.contains("const saveTokenValue = tokenValue")
        || !source.contains("const saveTokenFlags = tokenFlags")
        || !source.contains("const result = callback()")
        || !source.contains("if (!result || isLookahead)")
        || !source.contains("tokenFlags = saveTokenFlags")
    {
        return None;
    }
    if proto.params != 2 || proto.bytecode.len() > 512 {
        return None;
    }
    let named_slot = |name: &str| proto.upvalues.iter().position(|desc| desc.name == name);
    Some(CapturedSpeculationTransactionStaticFacts {
        pos: named_slot("pos")?,
        full_start_pos: named_slot("fullStartPos")?,
        token_start: named_slot("tokenStart")?,
        token: named_slot("token")?,
        token_value: named_slot("tokenValue")?,
        token_flags: named_slot("tokenFlags")?,
    })
}

pub(super) fn captured_speculation_transaction_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedSpeculationTransactionFact> {
    captured_source_text_fact_gate(closure)?;
    let static_facts = captured_speculation_transaction_static_facts_for_proto(&closure.proto)?;
    let named_cell = |slot: usize| -> Option<UpvalueCell> { closure.upvalues.get(slot).cloned() };
    Some(CapturedSpeculationTransactionFact {
        pos: named_cell(static_facts.pos)?,
        full_start_pos: named_cell(static_facts.full_start_pos)?,
        token_start: named_cell(static_facts.token_start)?,
        token: named_cell(static_facts.token)?,
        token_value: named_cell(static_facts.token_value)?,
        token_flags: named_cell(static_facts.token_flags)?,
    })
}

pub(super) fn captured_context_flag_outside_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedContextFlagOutsideFact> {
    captured_source_text_fact_gate(closure)?;
    let static_facts = captured_context_flag_outside_static_facts_for_proto(&closure.proto)?;
    Some(CapturedContextFlagOutsideFact {
        context_flags: closure.upvalues.get(static_facts.context_flags).cloned()?,
    })
}

pub(super) fn captured_context_flag_outside_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedContextFlagOutsideStaticFacts> {
    let source = proto.source_text.as_deref()?;
    if !source.contains("function doOutsideOfContext(context, func)")
        || !source.contains("const contextFlagsToClear = context & contextFlags")
        || !source.contains("if (contextFlagsToClear)")
        || !source.contains("setContextFlag(")
        || !source.contains("false")
        || !source.contains("const result = func()")
        || !source.contains("true")
        || !source.contains("return result")
        || !source.contains("return func()")
    {
        return None;
    }
    if proto.params != 2 || proto.bytecode.len() > 512 {
        return None;
    }
    let context_flags = proto
        .upvalues
        .iter()
        .position(|desc| desc.name == "contextFlags")?;
    Some(CapturedContextFlagOutsideStaticFacts { context_flags })
}

pub(super) fn captured_create_node_array_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedCreateNodeArrayFact> {
    captured_source_text_fact_gate(closure)?;
    let static_facts = captured_create_node_array_static_facts_for_proto(&closure.proto)?;
    let named_value =
        |slot: usize| -> Option<Value> { Some(closure.upvalues.get(slot)?.borrow().clone()) };
    Some(CapturedCreateNodeArrayFact {
        factory_create_node_array: named_value(static_facts.factory_create_node_array)?,
        set_text_range_pos_end: named_value(static_facts.set_text_range_pos_end)?,
        scanner: named_value(static_facts.scanner)?,
    })
}

pub(super) fn captured_create_node_array_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedCreateNodeArrayStaticFacts> {
    let source = proto.source_text.as_deref()?;
    if !source.contains("function createNodeArray(elements, pos, end, hasTrailingComma)")
        || !source.contains("const array = factoryCreateNodeArray(elements, hasTrailingComma)")
        || !source.contains("setTextRangePosEnd(array, pos, end ?? scanner.getTokenFullStart())")
        || !source.contains("return array")
    {
        return None;
    }
    if proto.params != 4 || proto.bytecode.len() > 256 {
        return None;
    }
    let named_slot = |name: &str| proto.upvalues.iter().position(|desc| desc.name == name);
    Some(CapturedCreateNodeArrayStaticFacts {
        factory_create_node_array: named_slot("factoryCreateNodeArray")?,
        set_text_range_pos_end: named_slot("setTextRangePosEnd")?,
        scanner: named_slot("scanner")?,
    })
}

pub(super) fn captured_as_node_array_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedAsNodeArrayFact> {
    captured_source_text_fact_gate(closure)?;
    let static_facts = captured_as_node_array_static_facts_for_proto(&closure.proto)?;
    Some(CapturedAsNodeArrayFact {
        create_node_array: closure
            .upvalues
            .get(static_facts.create_node_array)?
            .borrow()
            .clone(),
    })
}

pub(super) fn captured_as_node_array_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedAsNodeArrayStaticFacts> {
    let source = proto.source_text.as_deref()?;
    if !source.contains("function asNodeArray(array)")
        || !source.contains("return array ? createNodeArray(array) : void 0")
    {
        return None;
    }
    if proto.params != 1 || proto.bytecode.len() > 96 {
        return None;
    }
    let create_node_array = proto
        .upvalues
        .iter()
        .position(|desc| desc.name == "createNodeArray")?;
    Some(CapturedAsNodeArrayStaticFacts { create_node_array })
}

pub(super) fn captured_factory_node_array_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedFactoryNodeArrayFact> {
    captured_source_text_fact_gate(closure)?;
    let static_facts = captured_factory_node_array_static_facts_for_proto(&closure.proto)?;
    let value =
        |slot: usize| -> Option<Value> { Some(closure.upvalues.get(slot)?.borrow().clone()) };
    Some(CapturedFactoryNodeArrayFact {
        empty_array: value(static_facts.empty_array)?,
        is_node_array: value(static_facts.is_node_array)?,
        aggregate_children_flags: value(static_facts.aggregate_children_flags)?,
        debug: value(static_facts.debug)?,
    })
}

pub(super) fn captured_factory_node_array_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedFactoryNodeArrayStaticFacts> {
    let source = proto.source_text.as_deref()?;
    if !source.contains("function createNodeArray(elements, hasTrailingComma)")
        || !source.contains("elements === void 0 || elements === emptyArray")
        || !source.contains("isNodeArray(elements)")
        || !source.contains("elements.slice()")
        || !source.contains("array.pos = -1")
        || !source.contains("array.end = -1")
        || !source.contains("array.hasTrailingComma = !!hasTrailingComma")
        || !source.contains("array.transformFlags = 0")
        || !source.contains("aggregateChildrenFlags(array)")
        || !source.contains("Debug.attachNodeArrayDebugInfo(array)")
        || !source.contains("return array")
    {
        return None;
    }
    if proto.params != 2 || proto.bytecode.len() > 768 {
        return None;
    }
    let slot = |name| proto.upvalues.iter().position(|desc| desc.name == name);
    Some(CapturedFactoryNodeArrayStaticFacts {
        empty_array: slot("emptyArray")?,
        is_node_array: slot("isNodeArray")?,
        aggregate_children_flags: slot("aggregateChildrenFlags")?,
        debug: slot("Debug")?,
    })
}

pub(super) fn captured_aggregate_children_flags_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedAggregateChildrenFlagsFact> {
    captured_source_text_fact_gate(closure)?;
    let static_facts = captured_aggregate_children_flags_static_facts_for_proto(&closure.proto)?;
    Some(CapturedAggregateChildrenFlagsFact {
        propagate_child_flags: closure
            .upvalues
            .get(static_facts.propagate_child_flags)?
            .borrow()
            .clone(),
    })
}

pub(super) fn captured_aggregate_children_flags_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedAggregateChildrenFlagsStaticFacts> {
    let source = proto.source_text.as_deref()?;
    if !source.contains("function aggregateChildrenFlags(children)")
        || !source.contains("let subtreeFlags = 0")
        || !source.contains("for (const child of children)")
        || !source.contains("subtreeFlags |= propagateChildFlags(child)")
        || !source.contains("children.transformFlags = subtreeFlags")
    {
        return None;
    }
    if proto.params != 1 || proto.bytecode.len() > 192 {
        return None;
    }
    let propagate_child_flags = proto
        .upvalues
        .iter()
        .position(|desc| desc.name == "propagateChildFlags")?;
    Some(CapturedAggregateChildrenFlagsStaticFacts {
        propagate_child_flags,
    })
}

pub(super) fn captured_base_declaration_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedBaseDeclarationFact> {
    captured_source_text_fact_gate(closure)?;
    let facts = captured_base_declaration_static_facts_for_proto(&closure.proto)?;
    Some(CapturedBaseDeclarationFact {
        create_base_node: closure
            .upvalues
            .get(facts.create_base_node)?
            .borrow()
            .clone(),
    })
}
pub(super) fn captured_base_declaration_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedBaseDeclarationStaticFacts> {
    let source = proto.source_text.as_deref()?;
    if !source.contains("function createBaseDeclaration(kind)")
        || !source.contains("const node = createBaseNode(kind)")
        || !source.contains("node.symbol = void 0")
        || !source.contains("node.localSymbol = void 0")
        || !source.contains("return node")
    {
        return None;
    }
    if proto.params != 1 || proto.bytecode.len() > 128 {
        return None;
    }
    let create_base_node = proto
        .upvalues
        .iter()
        .position(|desc| desc.name == "createBaseNode")?;
    Some(CapturedBaseDeclarationStaticFacts { create_base_node })
}

pub(super) fn captured_type_reference_node_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedTypeReferenceNodeFact> {
    captured_source_text_fact_gate(closure)?;
    let facts = captured_type_reference_node_static_facts_for_proto(&closure.proto)?;
    let value = |slot: usize| Some(closure.upvalues.get(slot)?.borrow().clone());
    Some(CapturedTypeReferenceNodeFact {
        create_base_node: value(facts.create_base_node)?,
        as_name: value(facts.as_name)?,
        parenthesizer_rules: value(facts.parenthesizer_rules)?,
        create_node_array: value(facts.create_node_array)?,
    })
}
pub(super) fn captured_type_reference_node_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedTypeReferenceNodeStaticFacts> {
    let source = proto.source_text.as_deref()?;
    if !source.contains("function createTypeReferenceNode(typeName, typeArguments)")
        || !source.contains("const node = createBaseNode(184")
        || !source.contains("node.typeName = asName(typeName)")
        || !source.contains("node.typeArguments = typeArguments && parenthesizerRules().parenthesizeTypeArguments(createNodeArray(typeArguments))")
        || !source.contains("node.transformFlags = 1")
        || !source.contains("return node")
    {
        return None;
    }
    if proto.params != 2 || proto.bytecode.len() > 256 {
        return None;
    }
    let slot = |name| proto.upvalues.iter().position(|desc| desc.name == name);
    Some(CapturedTypeReferenceNodeStaticFacts {
        create_base_node: slot("createBaseNode")?,
        as_name: slot("asName")?,
        parenthesizer_rules: slot("parenthesizerRules")?,
        create_node_array: slot("createNodeArray")?,
    })
}

pub(super) fn captured_parse_non_array_type_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedParseNonArrayTypeFact> {
    captured_source_text_fact_gate_for_proven_parser_shell(closure)?;
    let facts = captured_parse_non_array_type_static_facts_for_proto(&closure.proto)?;
    let value = |slot: usize| Some(closure.upvalues.get(slot)?.borrow().clone());
    Some(CapturedParseNonArrayTypeFact {
        token: value(facts.token)?,
        try_parse: value(facts.try_parse)?,
        parse_keyword_and_no_dot: value(facts.parse_keyword_and_no_dot)?,
        parse_type_reference: value(facts.parse_type_reference)?,
        parse_literal_type_node: value(facts.parse_literal_type_node)?,
        parse_token_node: value(facts.parse_token_node)?,
    })
}
pub(super) fn captured_parse_non_array_type_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedParseNonArrayTypeStaticFacts> {
    let source = proto.source_text.as_deref()?;
    if !source.contains("switch (token())")
        || !source.contains("return tryParse(parseKeywordAndNoDot) || parseTypeReference()")
        || !source.contains("return parseJSDocUnknownOrNullableType()")
        || !source.contains("return parseLiteralTypeNode()")
        || !source.contains("return parseTokenNode()")
        || !source.contains("return parseTypeReference()")
    {
        return None;
    }

    const CURRENT_TOKEN_FACTS: &[&str] = &[
        "case 138 /* StringKeyword */:",
        "case 135 /* NumberKeyword */:",
        "case 22 /* OpenBracketToken */:",
        "case 106 /* VoidKeyword */:",
        "case 96 /* NullKeyword */:",
    ];
    if !CURRENT_TOKEN_FACTS.iter().all(|fact| source.contains(fact)) {
        return None;
    }
    if proto.params != 0 || proto.bytecode.len() > 2048 {
        return None;
    }
    let slot = |name| proto.upvalues.iter().position(|desc| desc.name == name);
    Some(CapturedParseNonArrayTypeStaticFacts {
        token: slot("token")?,
        try_parse: slot("tryParse")?,
        parse_keyword_and_no_dot: slot("parseKeywordAndNoDot")?,
        parse_type_reference: slot("parseTypeReference")?,
        parse_literal_type_node: slot("parseLiteralTypeNode")?,
        parse_token_node: slot("parseTokenNode")?,
    })
}

pub(super) fn captured_parse_postfix_type_or_higher_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedParsePostfixTypeOrHigherFact> {
    captured_source_text_fact_gate(closure)?;
    let facts = captured_parse_postfix_type_or_higher_static_facts_for_proto(&closure.proto)?;
    let value = |slot: usize| Some(closure.upvalues.get(slot)?.borrow().clone());
    Some(CapturedParsePostfixTypeOrHigherFact {
        get_node_pos: value(facts.get_node_pos)?,
        parse_non_array_type: value(facts.parse_non_array_type)?,
        scanner: value(facts.scanner)?,
        token: value(facts.token)?,
    })
}
pub(super) fn captured_parse_postfix_type_or_higher_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedParsePostfixTypeOrHigherStaticFacts> {
    let source = proto.source_text.as_deref()?;
    if !source.contains("function parsePostfixTypeOrHigher()")
        || !source.contains("const pos = getNodePos()")
        || !source.contains("let type = parseNonArrayType()")
        || !source.contains("while (!scanner.hasPrecedingLineBreak())")
        || !source.contains("case 54")
        || !source.contains("case 58")
        || !source.contains("case 23")
        || !source.contains("return type")
    {
        return None;
    }
    if proto.params != 0 || proto.bytecode.len() > 768 {
        return None;
    }
    let slot = |name| proto.upvalues.iter().position(|desc| desc.name == name);
    Some(CapturedParsePostfixTypeOrHigherStaticFacts {
        get_node_pos: slot("getNodePos")?,
        parse_non_array_type: slot("parseNonArrayType")?,
        scanner: slot("scanner")?,
        token: slot("token")?,
    })
}

pub(super) fn captured_create_token_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedCreateTokenFact> {
    captured_source_text_fact_gate(closure)?;
    let facts = captured_create_token_static_facts_for_proto(&closure.proto)?;
    Some(CapturedCreateTokenFact {
        create_base_token: closure
            .upvalues
            .get(facts.create_base_token)?
            .borrow()
            .clone(),
    })
}
pub(super) fn captured_create_token_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedCreateTokenStaticFacts> {
    let source = proto.source_text.as_deref()?;
    if !source.contains("function createToken(token)")
        || !source.contains("Debug.assert(token >= 0")
        || !source.contains("Debug.assert(token <= 15")
        || !source.contains("Debug.assert(token <= 9")
        || !source.contains("Debug.assert(token !== 80")
        || !source.contains("const node = createBaseToken(token)")
        || !source.contains("let transformFlags = 0")
        || !source.contains("case 134")
        || !source.contains("case 108")
        || !source.contains("node.flowNode = void 0")
        || !source.contains("if (transformFlags)")
        || !source.contains("node.transformFlags |= transformFlags")
        || !source.contains("return node")
    {
        return None;
    }
    if proto.params != 1 || proto.bytecode.len() > 768 {
        return None;
    }
    let create_base_token = proto
        .upvalues
        .iter()
        .position(|desc| desc.name == "createBaseToken")?;
    Some(CapturedCreateTokenStaticFacts { create_base_token })
}

pub(super) fn captured_create_identifier_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedCreateIdentifierFact> {
    captured_source_text_fact_gate(closure)?;
    let facts = captured_create_identifier_static_facts_for_proto(&closure.proto)?;
    let value = |slot: usize| Some(closure.upvalues.get(slot)?.borrow().clone());
    Some(CapturedCreateIdentifierFact {
        string_to_token: value(facts.string_to_token)?,
        escape_leading_underscores: value(facts.escape_leading_underscores)?,
        create_base_identifier: value(facts.create_base_identifier)?,
    })
}
pub(super) fn captured_create_identifier_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedCreateIdentifierStaticFacts> {
    let source = proto.source_text.as_deref()?;
    if !source
        .contains("function createIdentifier(text, originalKeywordKind, hasExtendedUnicodeEscape)")
        || !source.contains("originalKeywordKind = stringToToken(text)")
        || !source.contains("if (originalKeywordKind === 80")
        || !source.contains("const node = createBaseIdentifier(escapeLeadingUnderscores(text))")
        || !source.contains("node.flags |= 256")
        || !source.contains("node.escapedText === \"await\"")
        || !source.contains("node.transformFlags |= 67108864")
        || !source.contains("node.transformFlags |= 1024")
        || !source.contains("return node")
    {
        return None;
    }
    if proto.params != 3 || proto.bytecode.len() > 384 {
        return None;
    }
    let slot = |name| proto.upvalues.iter().position(|desc| desc.name == name);
    Some(CapturedCreateIdentifierStaticFacts {
        string_to_token: slot("stringToToken")?,
        escape_leading_underscores: slot("escapeLeadingUnderscores")?,
        create_base_identifier: slot("createBaseIdentifier")?,
    })
}

pub(super) fn captured_parse_identifier_name_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedParseIdentifierNameFact> {
    captured_source_text_fact_gate(closure)?;
    let facts = captured_parse_identifier_name_static_facts_for_proto(&closure.proto)?;
    let value = |slot: usize| Some(closure.upvalues.get(slot)?.borrow().clone());
    Some(CapturedParseIdentifierNameFact {
        token: value(facts.token)?,
        token_is_identifier_or_keyword: value(facts.token_is_identifier_or_keyword)?,
        create_identifier: value(facts.create_identifier)?,
    })
}
pub(super) fn captured_parse_identifier_name_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedParseIdentifierNameStaticFacts> {
    let source = proto.source_text.as_deref()?;
    if !source.contains("function parseIdentifierName(diagnosticMessage)")
        || !source.contains(
            "return createIdentifier(tokenIsIdentifierOrKeyword(token()), diagnosticMessage)",
        )
    {
        return None;
    }
    if proto.params != 1 || proto.bytecode.len() > 128 {
        return None;
    }
    let slot = |name| proto.upvalues.iter().position(|desc| desc.name == name);
    Some(CapturedParseIdentifierNameStaticFacts {
        token: slot("token")?,
        token_is_identifier_or_keyword: slot("tokenIsIdentifierOrKeyword")?,
        create_identifier: slot("createIdentifier")?,
    })
}

pub(super) fn captured_parse_identifier_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedParseIdentifierFact> {
    captured_source_text_fact_gate(closure)?;
    let facts = captured_parse_identifier_static_facts_for_proto(&closure.proto)?;
    let value = |slot: usize| Some(closure.upvalues.get(slot)?.borrow().clone());
    Some(CapturedParseIdentifierFact {
        is_identifier: value(facts.is_identifier)?,
        create_identifier: value(facts.create_identifier)?,
    })
}
pub(super) fn captured_parse_identifier_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedParseIdentifierStaticFacts> {
    let source = proto.source_text.as_deref()?;
    if !source.contains(
        "function parseIdentifier(diagnosticMessage, privateIdentifierDiagnosticMessage)",
    ) || !source.contains(
        "return createIdentifier(isIdentifier2(), diagnosticMessage, privateIdentifierDiagnosticMessage)",
    ) {
        return None;
    }
    if proto.params != 2 || proto.bytecode.len() > 128 {
        return None;
    }
    let slot = |name| proto.upvalues.iter().position(|desc| desc.name == name);
    Some(CapturedParseIdentifierStaticFacts {
        is_identifier: slot("isIdentifier2")?,
        create_identifier: slot("createIdentifier")?,
    })
}

pub(super) fn captured_union_or_intersection_type_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedUnionOrIntersectionTypeFact> {
    captured_source_text_fact_gate(closure)?;
    let facts = captured_union_or_intersection_type_static_facts_for_proto(&closure.proto)?;
    let value = |slot: usize| Some(closure.upvalues.get(slot)?.borrow().clone());
    Some(CapturedUnionOrIntersectionTypeFact {
        get_node_pos: value(facts.get_node_pos)?,
        parse_optional: value(facts.parse_optional)?,
        parse_function_or_constructor_type_to_error: value(
            facts.parse_function_or_constructor_type_to_error,
        )?,
        token: value(facts.token)?,
        create_node_array: value(facts.create_node_array)?,
        finish_node: value(facts.finish_node)?,
    })
}
pub(super) fn captured_union_or_intersection_type_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedUnionOrIntersectionTypeStaticFacts> {
    let source = proto.source_text.as_deref()?;
    if !source.contains(
        "function parseUnionOrIntersectionType(operator, parseConstituentType, createTypeNode)",
    ) || !source.contains("const pos = getNodePos()")
        || !source.contains("const isUnionType = operator === 52")
        || !source.contains("const hasLeadingOperator = parseOptional(operator)")
        || !source.contains("parseFunctionOrConstructorTypeToError(isUnionType)")
        || !source.contains("parseConstituentType()")
        || !source.contains("if (token() === operator || hasLeadingOperator)")
        || !source.contains("const types = [type]")
        || !source.contains("while (parseOptional(operator))")
        || !source.contains("types.push(")
        || !source.contains("finishNode(createTypeNode(createNodeArray(types, pos)), pos)")
        || !source.contains("return type")
    {
        return None;
    }
    if proto.params != 3 || proto.bytecode.len() > 512 {
        return None;
    }
    let slot = |name| proto.upvalues.iter().position(|desc| desc.name == name);
    Some(CapturedUnionOrIntersectionTypeStaticFacts {
        get_node_pos: slot("getNodePos")?,
        parse_optional: slot("parseOptional")?,
        parse_function_or_constructor_type_to_error: slot("parseFunctionOrConstructorTypeToError")?,
        token: slot("token")?,
        create_node_array: slot("createNodeArray")?,
        finish_node: slot("finishNode")?,
    })
}
pub(super) fn captured_union_intersection_wrapper_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedUnionIntersectionWrapperFact> {
    captured_source_text_fact_gate(closure)?;
    let (operator, constituent_name, factory_method) =
        captured_union_intersection_wrapper_static_facts_for_proto(&closure.proto)?;
    let named_cell = |name: &str| -> Option<UpvalueCell> {
        let slot = closure
            .proto
            .upvalues
            .iter()
            .position(|desc| desc.name == name)?;
        closure.upvalues.get(slot).cloned()
    };
    Some(CapturedUnionIntersectionWrapperFact {
        operator,
        factory_method,
        parse_union_or_intersection_type: named_cell("parseUnionOrIntersectionType")?
            .borrow()
            .clone(),
        parse_constituent_type: named_cell(constituent_name)?.borrow().clone(),
        factory: named_cell("factory2")?.borrow().clone(),
    })
}

pub(super) fn captured_union_intersection_wrapper_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<(u32, &'static str, &'static str)> {
    let source = proto.source_text.as_deref()?;
    let facts = if source.contains("function parseIntersectionTypeOrHigher()")
        && source.contains(
            "return parseUnionOrIntersectionType(51 /* AmpersandToken */, parseTypeOperatorOrHigher, factory2.createIntersectionTypeNode)",
        ) {
        (51, "parseTypeOperatorOrHigher", "createIntersectionTypeNode")
    } else if source.contains("function parseUnionTypeOrHigher()")
        && source.contains(
            "return parseUnionOrIntersectionType(52 /* BarToken */, parseIntersectionTypeOrHigher, factory2.createUnionTypeNode)",
        ) {
        (52, "parseIntersectionTypeOrHigher", "createUnionTypeNode")
    } else {
        return None;
    };
    if proto.params != 0 || proto.bytecode.len() > 128 {
        return None;
    }
    ["parseUnionOrIntersectionType", facts.1, "factory2"]
        .into_iter()
        .all(|name| proto.upvalues.iter().any(|desc| desc.name == name))
        .then_some(facts)
}

pub(super) fn captured_type_operator_or_higher_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedTypeOperatorOrHigherFact> {
    captured_source_text_fact_gate(closure)?;
    let facts = captured_type_operator_or_higher_static_facts_for_proto(&closure.proto)?;
    let value = |slot: usize| Some(closure.upvalues.get(slot)?.borrow().clone());
    Some(CapturedTypeOperatorOrHigherFact {
        token: value(facts.token)?,
        parse_type_operator: value(facts.parse_type_operator)?,
        parse_infer_type: value(facts.parse_infer_type)?,
        allow_conditional_types_and: value(facts.allow_conditional_types_and)?,
        parse_postfix_type_or_higher: value(facts.parse_postfix_type_or_higher)?,
    })
}

pub(super) fn captured_type_operator_or_higher_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedTypeOperatorOrHigherStaticFacts> {
    let source = proto.source_text.as_deref()?;
    if !source.contains("function parseTypeOperatorOrHigher()")
        || !source.contains("const operator = token()")
        || !source.contains("case 143")
        || !source.contains("case 158")
        || !source.contains("case 148")
        || !source.contains("return parseTypeOperator(operator)")
        || !source.contains("case 140")
        || !source.contains("return parseInferType()")
        || !source.contains("return allowConditionalTypesAnd(parsePostfixTypeOrHigher)")
    {
        return None;
    }
    if proto.params != 0 || proto.bytecode.len() > 256 {
        return None;
    }
    let slot = |name| proto.upvalues.iter().position(|desc| desc.name == name);
    Some(CapturedTypeOperatorOrHigherStaticFacts {
        token: slot("token")?,
        parse_type_operator: slot("parseTypeOperator")?,
        parse_infer_type: slot("parseInferType")?,
        allow_conditional_types_and: slot("allowConditionalTypesAnd")?,
        parse_postfix_type_or_higher: slot("parsePostfixTypeOrHigher")?,
    })
}

pub(super) fn captured_list_terminator_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedListTerminatorFact> {
    captured_source_text_fact_gate(closure)?;
    let facts = captured_list_terminator_static_facts_for_proto(&closure.proto)?;
    let value = |slot: usize| Some(closure.upvalues.get(slot)?.borrow().clone());
    Some(CapturedListTerminatorFact {
        token: value(facts.token)?,
        is_variable_declarator_list_terminator: value(
            facts.is_variable_declarator_list_terminator,
        )?,
        look_ahead: value(facts.look_ahead)?,
        next_token_is_slash: value(facts.next_token_is_slash)?,
    })
}

pub(super) fn captured_list_terminator_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedListTerminatorStaticFacts> {
    let source = proto.source_text.as_deref()?;
    if !source.contains("function isListTerminator(kind)")
        || !source.contains("if (token() === 1")
        || !source.contains("case 1")
        || !source.contains("case 2")
        || !source.contains("case 4")
        || !source.contains("return token() === 20")
        || !source.contains("case 3")
        || !source.contains("token() === 84")
        || !source.contains("token() === 90")
        || !source.contains("case 8")
        || !source.contains("return isVariableDeclaratorListTerminator()")
        || !source.contains("case 14")
        || !source.contains("lookAhead(nextTokenIsSlash)")
        || !source.contains("default:")
        || !source.contains("return false")
    {
        return None;
    }
    if proto.params != 1 || proto.bytecode.len() > 768 {
        return None;
    }
    let slot = |name| proto.upvalues.iter().position(|desc| desc.name == name);
    Some(CapturedListTerminatorStaticFacts {
        token: slot("token")?,
        is_variable_declarator_list_terminator: slot("isVariableDeclaratorListTerminator")?,
        look_ahead: slot("lookAhead")?,
        next_token_is_slash: slot("nextTokenIsSlash")?,
    })
}

pub(super) fn captured_parse_list_element_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedParseListElementFact> {
    captured_source_text_fact_gate(closure)?;
    let facts = captured_parse_list_element_static_facts_for_proto(&closure.proto)?;
    let value = |slot: usize| Some(closure.upvalues.get(slot)?.borrow().clone());
    Some(CapturedParseListElementFact {
        current_node: value(facts.current_node)?,
        consume_node: value(facts.consume_node)?,
    })
}

pub(super) fn captured_parse_list_element_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedParseListElementStaticFacts> {
    let source = proto.source_text.as_deref()?;
    if !source.contains("function parseListElement(parsingContext2, parseElement)")
        || !source.contains("const node = currentNode(parsingContext2)")
        || !source.contains("if (node)")
        || !source.contains("return consumeNode(node)")
        || !source.contains("return parseElement()")
    {
        return None;
    }
    if proto.params != 2 || proto.bytecode.len() > 192 {
        return None;
    }
    let slot = |name| proto.upvalues.iter().position(|desc| desc.name == name);
    Some(CapturedParseListElementStaticFacts {
        current_node: slot("currentNode")?,
        consume_node: slot("consumeNode")?,
    })
}

pub(super) fn captured_current_node_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedCurrentNodeFact> {
    captured_source_text_fact_gate(closure)?;
    let facts = captured_current_node_static_facts_for_proto(&closure.proto)?;
    let value = |slot: usize| Some(closure.upvalues.get(slot)?.borrow().clone());
    Some(CapturedCurrentNodeFact {
        syntax_cursor: value(facts.syntax_cursor)?,
        scanner: value(facts.scanner)?,
        parse_error_before_next_finished_node: closure
            .upvalues
            .get(facts.parse_error_before_next_finished_node)?
            .clone(),
        context_flags: closure.upvalues.get(facts.context_flags)?.clone(),
        is_reusable_parsing_context: value(facts.is_reusable_parsing_context)?,
        node_is_missing: value(facts.node_is_missing)?,
        intersects_incremental_change: value(facts.intersects_incremental_change)?,
        contains_parse_error: value(facts.contains_parse_error)?,
        can_reuse_node: value(facts.can_reuse_node)?,
        can_have_jsdoc: value(facts.can_have_jsdoc)?,
    })
}

pub(super) fn captured_current_node_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedCurrentNodeStaticFacts> {
    let source = proto.source_text.as_deref()?;
    if !source.contains("function currentNode(parsingContext2, pos)")
        || !source.contains(
            "if (!syntaxCursor || !isReusableParsingContext(parsingContext2) || parseErrorBeforeNextFinishedNode)",
        )
        || !source.contains(
            "const node = syntaxCursor.currentNode(pos ?? scanner.getTokenFullStart())",
        )
        || !source.contains(
            "if (nodeIsMissing(node) || intersectsIncrementalChange(node) || containsParseError(node))",
        )
        || !source.contains("const nodeContextFlags = node.flags & 101441536")
        || !source.contains("if (!canReuseNode(node, parsingContext2))")
        || !source.contains("node.jsDoc.jsDocCache = void 0")
        || !source.contains("return node")
    {
        return None;
    }
    if proto.params != 2 || proto.bytecode.len() > 512 {
        return None;
    }
    let slot = |name| proto.upvalues.iter().position(|desc| desc.name == name);
    Some(CapturedCurrentNodeStaticFacts {
        syntax_cursor: slot("syntaxCursor")?,
        scanner: slot("scanner")?,
        parse_error_before_next_finished_node: slot("parseErrorBeforeNextFinishedNode")?,
        context_flags: slot("contextFlags")?,
        is_reusable_parsing_context: slot("isReusableParsingContext")?,
        node_is_missing: slot("nodeIsMissing")?,
        intersects_incremental_change: slot("intersectsIncrementalChange")?,
        contains_parse_error: slot("containsParseError")?,
        can_reuse_node: slot("canReuseNode")?,
        can_have_jsdoc: slot("canHaveJSDoc")?,
    })
}

pub(super) fn captured_current_node_syntax_cursor_absent(rt: &Runtime, value: &Value) -> bool {
    let Value::Object(id) = value else {
        return false;
    };
    let obj = rt.obj(*id);
    let crate::value::InternalKind::Closure(c) = &obj.internal_kind else {
        return false;
    };
    let Some(fact) = captured_current_node_fact_for_closure(c.as_ref()) else {
        return false;
    };
    matches!(
        fact.syntax_cursor,
        Value::Undefined | Value::Null | Value::Boolean(false)
    )
}

pub(super) fn captured_conflict_marker_trivia_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<()> {
    source_text_fact_gate(closure)?;
    captured_conflict_marker_trivia_static_facts_for_proto(&closure.proto).then_some(())
}

pub(super) fn captured_conflict_marker_trivia_static_facts_for_proto(
    proto: &FunctionProto,
) -> bool {
    let Some(source) = proto.source_text.as_deref() else {
        return false;
    };
    if !source.contains("function isConflictMarkerTrivia(text, pos)")
        || !source.contains("Debug.assert(pos >= 0)")
        || !source.contains("pos === 0 || isLineBreak(text.charCodeAt(pos - 1))")
        || !source.contains("const ch = text.charCodeAt(pos)")
        || !source.contains("pos + mergeConflictMarkerLength < text.length")
        || !source.contains("for (let i = 0; i < mergeConflictMarkerLength; i++)")
        || !source.contains("text.charCodeAt(pos + i) !== ch")
        || !source.contains("return ch === 61")
        || !source.contains("text.charCodeAt(pos + mergeConflictMarkerLength) === 32")
        || !source.contains("return false")
        || proto.params != 2
        || proto.bytecode.len() > 256
    {
        return false;
    }
    true
}

pub(super) fn captured_function_type_start_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedFunctionTypeStartFact> {
    captured_source_text_fact_gate(closure)?;
    let facts = captured_function_type_start_static_facts_for_proto(&closure.proto)?;
    let value = |slot: usize| Some(closure.upvalues.get(slot)?.borrow().clone());
    Some(CapturedFunctionTypeStartFact {
        token: value(facts.token)?,
        look_ahead: value(facts.look_ahead)?,
        is_unambiguously_start_of_function_type: value(
            facts.is_unambiguously_start_of_function_type,
        )?,
        next_token_is_new_keyword: value(facts.next_token_is_new_keyword)?,
    })
}

pub(super) fn captured_function_type_start_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedFunctionTypeStartStaticFacts> {
    let source = proto.source_text.as_deref()?;
    if !source.contains("function isStartOfFunctionTypeOrConstructorType()")
        || !source.contains("if (token() === 30")
        || !source.contains(
            "if (token() === 21 /* OpenParenToken */ && lookAhead(isUnambiguouslyStartOfFunctionType))",
        )
        || !source.contains(
            "return token() === 105 /* NewKeyword */ || token() === 128 /* AbstractKeyword */ && lookAhead(nextTokenIsNewKeyword)",
        )
    {
        return None;
    }
    if proto.params != 0 || proto.bytecode.len() > 192 {
        return None;
    }
    let slot = |name| proto.upvalues.iter().position(|desc| desc.name == name);
    Some(CapturedFunctionTypeStartStaticFacts {
        token: slot("token")?,
        look_ahead: slot("lookAhead")?,
        is_unambiguously_start_of_function_type: slot("isUnambiguouslyStartOfFunctionType")?,
        next_token_is_new_keyword: slot("nextTokenIsNewKeyword")?,
    })
}

pub(super) fn captured_look_ahead_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<Value> {
    captured_source_text_fact_gate(closure)?;
    let facts = captured_look_ahead_static_facts_for_proto(&closure.proto)?;
    Some(
        closure
            .upvalues
            .get(facts.speculation_helper)?
            .borrow()
            .clone(),
    )
}

pub(super) fn captured_look_ahead_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedLookAheadStaticFacts> {
    let source = proto.source_text.as_deref()?;
    if !source.contains("function lookAhead(callback)")
        || !source.contains("return speculationHelper(callback, 1")
    {
        return None;
    }
    if proto.params != 1 || proto.bytecode.len() > 48 {
        return None;
    }
    Some(CapturedLookAheadStaticFacts {
        speculation_helper: proto
            .upvalues
            .iter()
            .position(|desc| desc.name == "speculationHelper")?,
    })
}

pub(super) fn captured_speculation_helper_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedSpeculationHelperFact> {
    captured_source_text_fact_gate(closure)?;
    let facts = captured_speculation_helper_static_facts_for_proto(&closure.proto)?;
    let named_cell = |slot| closure.upvalues.get(slot).cloned();
    Some(CapturedSpeculationHelperFact {
        current_token: named_cell(facts.current_token)?,
        parse_diagnostics: named_cell(facts.parse_diagnostics)?.borrow().clone(),
        parse_error_before_next_finished_node: named_cell(
            facts.parse_error_before_next_finished_node,
        )?,
        context_flags: named_cell(facts.context_flags)?,
        scanner: named_cell(facts.scanner)?.borrow().clone(),
        debug: named_cell(facts.debug)?.borrow().clone(),
    })
}

pub(super) fn captured_speculation_helper_static_facts_for_proto(
    proto: &FunctionProto,
) -> Option<CapturedSpeculationHelperStaticFacts> {
    let source = proto.source_text.as_deref()?;
    if !source.contains("function speculationHelper(callback, speculationKind)")
        || !source.contains("const saveToken = currentToken")
        || !source.contains("const saveParseDiagnosticsLength = parseDiagnostics.length")
        || !source.contains(
            "const saveParseErrorBeforeNextFinishedNode = parseErrorBeforeNextFinishedNode",
        )
        || !source.contains("const saveContextFlags = contextFlags")
        || !source.contains("speculationKind !== 0")
        || !source.contains("scanner.lookAhead(callback)")
        || !source.contains("scanner.tryScan(callback)")
        || !source.contains("Debug.assert(saveContextFlags === contextFlags)")
        || !source.contains("parseDiagnostics.length = saveParseDiagnosticsLength")
    {
        return None;
    }
    if proto.params != 2 || proto.bytecode.len() > 320 {
        return None;
    }
    let slot = |name| proto.upvalues.iter().position(|desc| desc.name == name);
    Some(CapturedSpeculationHelperStaticFacts {
        current_token: slot("currentToken")?,
        parse_diagnostics: slot("parseDiagnostics")?,
        parse_error_before_next_finished_node: slot("parseErrorBeforeNextFinishedNode")?,
        context_flags: slot("contextFlags")?,
        scanner: slot("scanner")?,
        debug: slot("Debug")?,
    })
}

pub(super) fn captured_parse_token_node_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedParseTokenNodeFact> {
    captured_source_text_fact_gate(closure)?;
    if !captured_parse_token_node_static_facts_for_proto(&closure.proto) {
        return None;
    }
    let named_cell = |name: &str| -> Option<UpvalueCell> {
        let slot = closure
            .proto
            .upvalues
            .iter()
            .position(|desc| desc.name == name)?;
        closure.upvalues.get(slot).cloned()
    };
    Some(CapturedParseTokenNodeFact {
        get_node_pos: named_cell("getNodePos")?.borrow().clone(),
        token: named_cell("token")?.borrow().clone(),
        next_token: named_cell("nextToken")?.borrow().clone(),
        factory_create_token: named_cell("factoryCreateToken")?.borrow().clone(),
        finish_node: named_cell("finishNode")?.borrow().clone(),
    })
}

pub(super) fn captured_parse_token_node_static_facts_for_proto(proto: &FunctionProto) -> bool {
    let Some(source) = proto.source_text.as_deref() else {
        return false;
    };
    if !source.contains("function parseTokenNode()")
        || !source.contains("const pos = getNodePos()")
        || !source.contains("const kind = token()")
        || !source.contains("nextToken()")
        || !source.contains("return finishNode(factoryCreateToken(kind), pos)")
        || proto.params != 0
        || proto.bytecode.len() > 160
    {
        return false;
    }
    [
        "getNodePos",
        "token",
        "nextToken",
        "factoryCreateToken",
        "finishNode",
    ]
    .into_iter()
    .all(|name| proto.upvalues.iter().any(|desc| desc.name == name))
}

pub(super) fn captured_parse_expected_success_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedParseExpectedSuccessFact> {
    captured_source_text_fact_gate(closure)?;
    if !captured_parse_expected_success_static_facts_for_proto(&closure.proto) {
        return None;
    }
    let named_cell = |name: &str| -> Option<UpvalueCell> {
        let slot = closure
            .proto
            .upvalues
            .iter()
            .position(|desc| desc.name == name)?;
        closure.upvalues.get(slot).cloned()
    };
    Some(CapturedParseExpectedSuccessFact {
        token: named_cell("token")?.borrow().clone(),
        next_token: named_cell("nextToken")?.borrow().clone(),
    })
}

pub(super) fn captured_parse_expected_success_static_facts_for_proto(
    proto: &FunctionProto,
) -> bool {
    let Some(source) = proto.source_text.as_deref() else {
        return false;
    };
    if !source.contains("function parseExpected(kind, diagnosticMessage, shouldAdvance = true)")
        || !source.contains("if (token() === kind)")
        || !source.contains("if (shouldAdvance)")
        || !source.contains("nextToken()")
        || !source.contains("parseErrorAtCurrentToken")
        || !source.contains("tokenToString(kind)")
        || !source.contains("return false")
        || proto.params != 3
        || proto.bytecode.len() > 256
    {
        return false;
    }
    ["token", "nextToken"]
        .into_iter()
        .all(|name| proto.upvalues.iter().any(|desc| desc.name == name))
}

pub(super) fn captured_identifier_token_predicate_fact_for_closure(
    closure: &crate::value::ClosureInternals,
) -> Option<CapturedIdentifierTokenPredicateFact> {
    captured_source_text_fact_gate(closure)?;
    if !captured_identifier_token_predicate_static_facts_for_proto(&closure.proto) {
        return None;
    }
    let named_cell = |name: &str| -> Option<UpvalueCell> {
        let slot = closure
            .proto
            .upvalues
            .iter()
            .position(|desc| desc.name == name)?;
        closure.upvalues.get(slot).cloned()
    };
    Some(CapturedIdentifierTokenPredicateFact {
        token: named_cell("token")?.borrow().clone(),
        in_yield_context: named_cell("inYieldContext")?.borrow().clone(),
        in_await_context: named_cell("inAwaitContext")?.borrow().clone(),
    })
}

pub(super) fn captured_identifier_token_predicate_static_facts_for_proto(
    proto: &FunctionProto,
) -> bool {
    let Some(source) = proto.source_text.as_deref() else {
        return false;
    };
    if !source.contains("function isIdentifier2()")
        || !source.contains("if (token() === 80")
        || !source.contains("if (token() === 127")
        || !source.contains("inYieldContext()")
        || !source.contains("if (token() === 135")
        || !source.contains("inAwaitContext()")
        || !source.contains("return token() > 118")
        || proto.params != 0
        || proto.bytecode.len() > 384
    {
        return false;
    }
    ["token", "inYieldContext", "inAwaitContext"]
        .into_iter()
        .all(|name| proto.upvalues.iter().any(|desc| desc.name == name))
}

pub(super) fn captured_string_cell_from_closure_value(
    rt: &Runtime,
    value: &Value,
    depth: usize,
) -> Option<UpvalueCell> {
    if depth == 0 {
        return None;
    }
    let Value::Object(id) = value else {
        return None;
    };
    let object = rt.obj(*id);
    let crate::value::InternalKind::Closure(closure) = &object.internal_kind else {
        return None;
    };
    let named = closure
        .proto
        .upvalues
        .iter()
        .position(|desc| desc.name == "text")
        .and_then(|slot| closure.upvalues.get(slot).cloned());
    if named.is_some() {
        return named;
    }
    if let Some(cell) = closure.upvalues.iter().find_map(|cell| {
        if matches!(&*cell.borrow(), Value::String(_)) {
            Some(cell.clone())
        } else {
            None
        }
    }) {
        return Some(cell);
    }
    closure
        .upvalues
        .iter()
        .find_map(|cell| captured_string_cell_from_closure_value(rt, &cell.borrow(), depth - 1))
}

pub(super) fn is_typescript_single_line_whitespace_code_unit(ch: u16) -> bool {
    matches!(
        ch,
        32 | 9 | 11 | 12 | 160 | 133 | 5760 | 8239 | 8287 | 12288 | 65279
    ) || (8192..=8203).contains(&ch)
}

pub(super) fn is_ascii_identifier_start_code_unit(ch: u16) -> bool {
    ch == 36 || ch == 95 || (65..=90).contains(&ch) || (97..=122).contains(&ch)
}

pub(super) fn is_ascii_identifier_part_code_unit(ch: u16) -> bool {
    is_ascii_identifier_start_code_unit(ch) || (48..=57).contains(&ch)
}

#[cfg(test)]
mod tests {
    use super::{
        captured_aggregate_children_flags_static_facts_for_proto,
        captured_as_node_array_static_facts_for_proto,
        captured_base_declaration_static_facts_for_proto,
        captured_context_flag_outside_static_facts_for_proto,
        captured_create_identifier_static_facts_for_proto,
        captured_create_node_array_static_facts_for_proto,
        captured_create_token_static_facts_for_proto, captured_current_node_static_facts_for_proto,
        captured_factory_node_array_static_facts_for_proto,
        captured_function_type_start_static_facts_for_proto,
        captured_jsdoc_token_ascii_static_facts_for_proto,
        captured_list_terminator_static_facts_for_proto,
        captured_look_ahead_static_facts_for_proto,
        captured_parse_identifier_name_static_facts_for_proto,
        captured_parse_identifier_static_facts_for_proto,
        captured_parse_list_element_static_facts_for_proto,
        captured_parse_non_array_type_static_facts_for_proto,
        captured_parse_postfix_type_or_higher_static_facts_for_proto,
        captured_scan_identifier_ascii_static_facts_for_proto,
        captured_speculation_helper_static_facts_for_proto,
        captured_speculation_transaction_static_facts_for_proto,
        captured_type_operator_or_higher_static_facts_for_proto,
        captured_type_reference_node_static_facts_for_proto,
        captured_union_or_intersection_type_static_facts_for_proto,
    };
    use rusty_js_bytecode::compiler::{FunctionProto, UpvalueDescriptor, UpvalueSource};
    use rusty_js_bytecode::ConstantsPool;

    fn speculation_transaction_proto(source_text: Option<String>) -> FunctionProto {
        FunctionProto {
            bytecode: Vec::new(),
            constants: ConstantsPool::new(),
            params: 2,
            display_name: "speculationHelper".to_string(),
            function_length: 2,
            has_simple_parameters: true,
            locals: Vec::new(),
            catch_param_names: Vec::new(),
            upvalues: [
                "tokenFlags",
                "tokenValue",
                "pos",
                "token",
                "fullStartPos",
                "tokenStart",
            ]
            .into_iter()
            .enumerate()
            .map(|(slot, name)| UpvalueDescriptor {
                source: UpvalueSource::Local(slot as u16),
                name: name.to_string(),
                is_fn_self_name: false,
            })
            .collect(),
            upvalue_binding_origins: None,
            declaration_binding_origin: None,
            rest_param_slot: None,
            arguments_slot: None,
            self_name_slot: None,
            self_name_is_immutable: false,
            param_prologue_end: 0,
            is_generator: false,
            is_async: false,
            is_method: false,
            arguments_forbidden: false,
            is_class_constructor: false,
            source_url: String::new(),
            source_text: source_text.map(std::rc::Rc::new),
            diagnostic_source_text: None,
            line_starts: Vec::new().into(),
            source_map: Vec::new(),
            call_method_sites: Vec::new(),
            construct_tags: Vec::new(),
            strict: false,
        }
    }

    #[test]
    fn speculation_transaction_static_facts_publish_named_slots_only_for_full_shape() {
        let source = [
            "function speculationHelper(callback, isLookahead)",
            "const savePos = pos",
            "const saveStartPos = fullStartPos",
            "const saveTokenPos = tokenStart",
            "const saveToken = token",
            "const saveTokenValue = tokenValue",
            "const saveTokenFlags = tokenFlags",
            "const result = callback()",
            "if (!result || isLookahead)",
            "tokenFlags = saveTokenFlags",
        ]
        .join("; ");
        let proto = speculation_transaction_proto(Some(source));
        let facts = captured_speculation_transaction_static_facts_for_proto(&proto)
            .expect("complete immutable shape should publish slots");
        assert_eq!(facts.pos, 2);
        assert_eq!(facts.full_start_pos, 4);
        assert_eq!(facts.token_start, 5);
        assert_eq!(facts.token, 3);
        assert_eq!(facts.token_value, 1);
        assert_eq!(facts.token_flags, 0);

        let incomplete = speculation_transaction_proto(Some(
            "function speculationHelper(callback, isLookahead)".to_string(),
        ));
        assert!(captured_speculation_transaction_static_facts_for_proto(&incomplete).is_none());
    }

    #[test]
    fn context_flag_outside_static_facts_publish_named_slot_only_for_full_shape() {
        let source = [
            "function doOutsideOfContext(context, func)",
            "const contextFlagsToClear = context & contextFlags",
            "if (contextFlagsToClear)",
            "setContextFlag(contextFlagsToClear, false)",
            "const result = func()",
            "setContextFlag(contextFlagsToClear, true)",
            "return result",
            "return func()",
        ]
        .join("; ");
        let mut proto = speculation_transaction_proto(Some(source));
        proto.display_name = "doOutsideOfContext".to_string();
        proto.upvalues = ["other", "contextFlags"]
            .into_iter()
            .enumerate()
            .map(|(slot, name)| UpvalueDescriptor {
                source: UpvalueSource::Local(slot as u16),
                name: name.to_string(),
                is_fn_self_name: false,
            })
            .collect();
        let facts = captured_context_flag_outside_static_facts_for_proto(&proto)
            .expect("complete immutable shape should publish slot");
        assert_eq!(facts.context_flags, 1);

        let mut incomplete = proto;
        incomplete.source_text = Some(std::rc::Rc::new(
            "function doOutsideOfContext(context, func)".to_string(),
        ));
        assert!(captured_context_flag_outside_static_facts_for_proto(&incomplete).is_none());
    }

    #[test]
    fn create_node_array_static_facts_publish_named_slots_only_for_full_shape() {
        let source = [
            "function createNodeArray(elements, pos, end, hasTrailingComma)",
            "const array = factoryCreateNodeArray(elements, hasTrailingComma)",
            "setTextRangePosEnd(array, pos, end ?? scanner.getTokenFullStart())",
            "return array",
        ]
        .join("; ");
        let mut proto = speculation_transaction_proto(Some(source));
        proto.params = 4;
        proto.display_name = "createNodeArray".to_string();
        proto.upvalues = [
            "scanner",
            "other",
            "setTextRangePosEnd",
            "factoryCreateNodeArray",
        ]
        .into_iter()
        .enumerate()
        .map(|(slot, name)| UpvalueDescriptor {
            source: UpvalueSource::Local(slot as u16),
            name: name.to_string(),
            is_fn_self_name: false,
        })
        .collect();
        let facts = captured_create_node_array_static_facts_for_proto(&proto)
            .expect("complete immutable shape should publish slots");
        assert_eq!(facts.factory_create_node_array, 3);
        assert_eq!(facts.set_text_range_pos_end, 2);
        assert_eq!(facts.scanner, 0);

        let mut incomplete = proto;
        incomplete.source_text = Some(std::rc::Rc::new(
            "function createNodeArray(elements, pos, end, hasTrailingComma)".to_string(),
        ));
        assert!(captured_create_node_array_static_facts_for_proto(&incomplete).is_none());
    }

    #[test]
    fn as_node_array_static_facts_publish_named_slot_only_for_full_shape() {
        let source = [
            "function asNodeArray(array)",
            "return array ? createNodeArray(array) : void 0",
        ]
        .join("; ");
        let mut proto = speculation_transaction_proto(Some(source));
        proto.params = 1;
        proto.display_name = "asNodeArray".to_string();
        proto.upvalues = ["other", "createNodeArray"]
            .into_iter()
            .enumerate()
            .map(|(slot, name)| UpvalueDescriptor {
                source: UpvalueSource::Local(slot as u16),
                name: name.to_string(),
                is_fn_self_name: false,
            })
            .collect();
        let facts = captured_as_node_array_static_facts_for_proto(&proto)
            .expect("complete immutable shape should publish slot");
        assert_eq!(facts.create_node_array, 1);

        let mut incomplete = proto;
        incomplete.source_text = Some(std::rc::Rc::new("function asNodeArray(array)".to_string()));
        assert!(captured_as_node_array_static_facts_for_proto(&incomplete).is_none());
    }

    #[test]
    fn factory_node_array_static_facts_publish_named_slots_only_for_full_shape() {
        let source = [
            "function createNodeArray(elements, hasTrailingComma)",
            "elements === void 0 || elements === emptyArray",
            "isNodeArray(elements)",
            "elements.slice()",
            "array.pos = -1",
            "array.end = -1",
            "array.hasTrailingComma = !!hasTrailingComma",
            "array.transformFlags = 0",
            "aggregateChildrenFlags(array)",
            "Debug.attachNodeArrayDebugInfo(array)",
            "return array",
        ]
        .join("; ");
        let mut proto = speculation_transaction_proto(Some(source));
        proto.upvalues = [
            "Debug",
            "emptyArray",
            "aggregateChildrenFlags",
            "isNodeArray",
        ]
        .into_iter()
        .enumerate()
        .map(|(slot, name)| UpvalueDescriptor {
            source: UpvalueSource::Local(slot as u16),
            name: name.to_string(),
            is_fn_self_name: false,
        })
        .collect();
        let facts = captured_factory_node_array_static_facts_for_proto(&proto)
            .expect("complete immutable shape should publish slots");
        assert_eq!(
            (
                facts.empty_array,
                facts.is_node_array,
                facts.aggregate_children_flags,
                facts.debug
            ),
            (1, 3, 2, 0)
        );
        let mut incomplete = proto;
        incomplete.source_text = Some(std::rc::Rc::new(
            "function createNodeArray(elements, hasTrailingComma)".to_string(),
        ));
        assert!(captured_factory_node_array_static_facts_for_proto(&incomplete).is_none());
    }

    #[test]
    fn aggregate_children_flags_static_facts_publish_named_slot_only_for_full_shape() {
        let source = [
            "function aggregateChildrenFlags(children)",
            "let subtreeFlags = 0",
            "for (const child of children)",
            "subtreeFlags |= propagateChildFlags(child)",
            "children.transformFlags = subtreeFlags",
        ]
        .join("; ");
        let mut proto = speculation_transaction_proto(Some(source));
        proto.params = 1;
        proto.upvalues = ["other", "propagateChildFlags"]
            .into_iter()
            .enumerate()
            .map(|(slot, name)| UpvalueDescriptor {
                source: UpvalueSource::Local(slot as u16),
                name: name.to_string(),
                is_fn_self_name: false,
            })
            .collect();
        let facts = captured_aggregate_children_flags_static_facts_for_proto(&proto)
            .expect("complete shape");
        assert_eq!(facts.propagate_child_flags, 1);
        let mut incomplete = proto;
        incomplete.source_text = Some(std::rc::Rc::new(
            "function aggregateChildrenFlags(children)".to_string(),
        ));
        assert!(captured_aggregate_children_flags_static_facts_for_proto(&incomplete).is_none());
    }

    #[test]
    fn base_declaration_static_facts_publish_named_slot_only_for_full_shape() {
        let source = [
            "function createBaseDeclaration(kind)",
            "const node = createBaseNode(kind)",
            "node.symbol = void 0",
            "node.localSymbol = void 0",
            "return node",
        ]
        .join("; ");
        let mut proto = speculation_transaction_proto(Some(source));
        proto.params = 1;
        proto.upvalues = ["other", "createBaseNode"]
            .into_iter()
            .enumerate()
            .map(|(slot, name)| UpvalueDescriptor {
                source: UpvalueSource::Local(slot as u16),
                name: name.to_string(),
                is_fn_self_name: false,
            })
            .collect();
        let facts =
            captured_base_declaration_static_facts_for_proto(&proto).expect("complete shape");
        assert_eq!(facts.create_base_node, 1);
        let mut incomplete = proto;
        incomplete.source_text = Some(std::rc::Rc::new(
            "function createBaseDeclaration(kind)".to_string(),
        ));
        assert!(captured_base_declaration_static_facts_for_proto(&incomplete).is_none());
    }

    #[test]
    fn type_reference_node_static_facts_publish_named_slots_only_for_full_shape() {
        let source = ["function createTypeReferenceNode(typeName, typeArguments)", "const node = createBaseNode(184", "node.typeName = asName(typeName)", "node.typeArguments = typeArguments && parenthesizerRules().parenthesizeTypeArguments(createNodeArray(typeArguments))", "node.transformFlags = 1", "return node"].join("; ");
        let mut proto = speculation_transaction_proto(Some(source));
        proto.upvalues = [
            "createNodeArray",
            "asName",
            "createBaseNode",
            "parenthesizerRules",
        ]
        .into_iter()
        .enumerate()
        .map(|(slot, name)| UpvalueDescriptor {
            source: UpvalueSource::Local(slot as u16),
            name: name.to_string(),
            is_fn_self_name: false,
        })
        .collect();
        let facts =
            captured_type_reference_node_static_facts_for_proto(&proto).expect("complete shape");
        assert_eq!(
            (
                facts.create_base_node,
                facts.as_name,
                facts.parenthesizer_rules,
                facts.create_node_array
            ),
            (2, 1, 3, 0)
        );
        let mut incomplete = proto;
        incomplete.source_text = Some(std::rc::Rc::new(
            "function createTypeReferenceNode(typeName, typeArguments)".to_string(),
        ));
        assert!(captured_type_reference_node_static_facts_for_proto(&incomplete).is_none());
    }

    #[test]
    fn parse_non_array_type_static_facts_require_pinned_token_partition() {
        let source = [
            "switch (token())",
            "return tryParse(parseKeywordAndNoDot) || parseTypeReference()",
            "return parseJSDocUnknownOrNullableType()",
            "return parseLiteralTypeNode()",
            "return parseTokenNode()",
            "return parseTypeReference()",
            "case 138 /* StringKeyword */:",
            "case 135 /* NumberKeyword */:",
            "case 22 /* OpenBracketToken */:",
            "case 106 /* VoidKeyword */:",
            "case 96 /* NullKeyword */:",
        ]
        .join("; ");
        let mut proto = speculation_transaction_proto(Some(source));
        proto.params = 0;
        proto.upvalues = [
            "parseTokenNode",
            "token",
            "parseTypeReference",
            "tryParse",
            "parseLiteralTypeNode",
            "parseKeywordAndNoDot",
        ]
        .into_iter()
        .enumerate()
        .map(|(slot, name)| UpvalueDescriptor {
            source: UpvalueSource::Local(slot as u16),
            name: name.to_string(),
            is_fn_self_name: false,
        })
        .collect();
        let facts =
            captured_parse_non_array_type_static_facts_for_proto(&proto).expect("pinned shape");
        assert_eq!(
            (
                facts.token,
                facts.try_parse,
                facts.parse_keyword_and_no_dot,
                facts.parse_type_reference,
                facts.parse_literal_type_node,
                facts.parse_token_node
            ),
            (1, 3, 5, 2, 4, 0)
        );
        let mut unpinned = proto;
        unpinned.source_text = Some(std::rc::Rc::new("switch (token())".to_string()));
        assert!(captured_parse_non_array_type_static_facts_for_proto(&unpinned).is_none());
    }

    #[test]
    fn parse_postfix_type_static_facts_publish_named_slots_only_for_full_shape() {
        let source = [
            "function parsePostfixTypeOrHigher()",
            "const pos = getNodePos()",
            "let type = parseNonArrayType()",
            "while (!scanner.hasPrecedingLineBreak())",
            "case 54",
            "case 58",
            "case 23",
            "return type",
        ]
        .join("; ");
        let mut proto = speculation_transaction_proto(Some(source));
        proto.params = 0;
        proto.upvalues = ["token", "scanner", "parseNonArrayType", "getNodePos"]
            .into_iter()
            .enumerate()
            .map(|(slot, name)| UpvalueDescriptor {
                source: UpvalueSource::Local(slot as u16),
                name: name.to_string(),
                is_fn_self_name: false,
            })
            .collect();
        let facts = captured_parse_postfix_type_or_higher_static_facts_for_proto(&proto)
            .expect("complete shape");
        assert_eq!(
            (
                facts.get_node_pos,
                facts.parse_non_array_type,
                facts.scanner,
                facts.token
            ),
            (3, 2, 1, 0)
        );
        let mut incomplete = proto;
        incomplete.source_text = Some(std::rc::Rc::new(
            "function parsePostfixTypeOrHigher()".to_string(),
        ));
        assert!(
            captured_parse_postfix_type_or_higher_static_facts_for_proto(&incomplete).is_none()
        );
    }

    #[test]
    fn create_token_static_facts_publish_named_slot_only_for_full_shape() {
        let source = [
            "function createToken(token)",
            "Debug.assert(token >= 0",
            "Debug.assert(token <= 15",
            "Debug.assert(token <= 9",
            "Debug.assert(token !== 80",
            "const node = createBaseToken(token)",
            "let transformFlags = 0",
            "case 134",
            "case 108",
            "node.flowNode = void 0",
            "if (transformFlags)",
            "node.transformFlags |= transformFlags",
            "return node",
        ]
        .join("; ");
        let mut proto = speculation_transaction_proto(Some(source));
        proto.params = 1;
        proto.upvalues = ["other", "createBaseToken"]
            .into_iter()
            .enumerate()
            .map(|(slot, name)| UpvalueDescriptor {
                source: UpvalueSource::Local(slot as u16),
                name: name.to_string(),
                is_fn_self_name: false,
            })
            .collect();
        assert_eq!(
            captured_create_token_static_facts_for_proto(&proto)
                .expect("complete shape")
                .create_base_token,
            1
        );
        let mut incomplete = proto;
        incomplete.source_text = Some(std::rc::Rc::new("function createToken(token)".to_string()));
        assert!(captured_create_token_static_facts_for_proto(&incomplete).is_none());
    }

    #[test]
    fn create_identifier_static_facts_publish_named_slots_only_for_full_shape() {
        let source = [
            "function createIdentifier(text, originalKeywordKind, hasExtendedUnicodeEscape)",
            "originalKeywordKind = stringToToken(text)",
            "if (originalKeywordKind === 80",
            "const node = createBaseIdentifier(escapeLeadingUnderscores(text))",
            "node.flags |= 256",
            "node.escapedText === \"await\"",
            "node.transformFlags |= 67108864",
            "node.transformFlags |= 1024",
            "return node",
        ]
        .join("; ");
        let mut proto = speculation_transaction_proto(Some(source));
        proto.params = 3;
        proto.upvalues = [
            "createBaseIdentifier",
            "stringToToken",
            "escapeLeadingUnderscores",
        ]
        .into_iter()
        .enumerate()
        .map(|(slot, name)| UpvalueDescriptor {
            source: UpvalueSource::Local(slot as u16),
            name: name.to_string(),
            is_fn_self_name: false,
        })
        .collect();
        let facts =
            captured_create_identifier_static_facts_for_proto(&proto).expect("complete shape");
        assert_eq!(
            (
                facts.string_to_token,
                facts.escape_leading_underscores,
                facts.create_base_identifier
            ),
            (1, 2, 0)
        );
        let mut incomplete = proto;
        incomplete.source_text = Some(std::rc::Rc::new(
            "function createIdentifier(text, originalKeywordKind, hasExtendedUnicodeEscape)"
                .to_string(),
        ));
        assert!(captured_create_identifier_static_facts_for_proto(&incomplete).is_none());
    }

    #[test]
    fn parse_identifier_static_facts_publish_named_slots_only_for_full_shape() {
        let source = [
            "function parseIdentifier(diagnosticMessage, privateIdentifierDiagnosticMessage)",
            "return createIdentifier(isIdentifier2(), diagnosticMessage, privateIdentifierDiagnosticMessage)",
        ]
        .join("; ");
        let mut proto = speculation_transaction_proto(Some(source));
        proto.display_name = "parseIdentifier".to_string();
        proto.upvalues = ["createIdentifier", "other", "isIdentifier2"]
            .into_iter()
            .enumerate()
            .map(|(slot, name)| UpvalueDescriptor {
                source: UpvalueSource::Local(slot as u16),
                name: name.to_string(),
                is_fn_self_name: false,
            })
            .collect();

        let facts = captured_parse_identifier_static_facts_for_proto(&proto)
            .expect("complete immutable shape should publish slots");
        assert_eq!((facts.is_identifier, facts.create_identifier), (2, 0));

        let mut incomplete = proto;
        incomplete.source_text = Some(std::rc::Rc::new(
            "function parseIdentifier(diagnosticMessage, privateIdentifierDiagnosticMessage)"
                .to_string(),
        ));
        assert!(captured_parse_identifier_static_facts_for_proto(&incomplete).is_none());
    }

    #[test]
    fn union_or_intersection_type_static_facts_publish_named_slots_only_for_full_shape() {
        let source = [
            "function parseUnionOrIntersectionType(operator, parseConstituentType, createTypeNode)",
            "const pos = getNodePos()",
            "const isUnionType = operator === 52",
            "const hasLeadingOperator = parseOptional(operator)",
            "parseFunctionOrConstructorTypeToError(isUnionType)",
            "parseConstituentType()",
            "if (token() === operator || hasLeadingOperator)",
            "const types = [type]",
            "while (parseOptional(operator))",
            "types.push(type)",
            "finishNode(createTypeNode(createNodeArray(types, pos)), pos)",
            "return type",
        ]
        .join("; ");
        let mut proto = speculation_transaction_proto(Some(source));
        proto.params = 3;
        proto.display_name = "parseUnionOrIntersectionType".to_string();
        proto.upvalues = [
            "finishNode",
            "token",
            "parseOptional",
            "createNodeArray",
            "getNodePos",
            "parseFunctionOrConstructorTypeToError",
        ]
        .into_iter()
        .enumerate()
        .map(|(slot, name)| UpvalueDescriptor {
            source: UpvalueSource::Local(slot as u16),
            name: name.to_string(),
            is_fn_self_name: false,
        })
        .collect();

        let facts = captured_union_or_intersection_type_static_facts_for_proto(&proto)
            .expect("complete immutable shape should publish slots");
        assert_eq!(
            (
                facts.get_node_pos,
                facts.parse_optional,
                facts.parse_function_or_constructor_type_to_error,
                facts.token,
                facts.create_node_array,
                facts.finish_node,
            ),
            (4, 2, 5, 1, 3, 0)
        );

        let mut incomplete = proto;
        incomplete.source_text = Some(std::rc::Rc::new(
            "function parseUnionOrIntersectionType(operator, parseConstituentType, createTypeNode)"
                .to_string(),
        ));
        assert!(captured_union_or_intersection_type_static_facts_for_proto(&incomplete).is_none());
    }

    #[test]
    fn jsdoc_token_ascii_static_facts_publish_named_slots_only_for_full_shape() {
        let source = [
            "function scanJsDocToken()",
            "fullStartPos = tokenStart = pos",
            "tokenFlags = 0",
            "switch (ch)",
            "return token = 5",
            "return token = 60",
            "return token = getIdentifierToken()",
        ]
        .join("; ");
        let mut proto = speculation_transaction_proto(Some(source));
        proto.params = 0;
        proto.display_name = "scanJsDocToken".to_string();
        proto.upvalues = [
            "end",
            "tokenFlags",
            "tokenStart",
            "pos",
            "token",
            "codePointUnchecked",
            "fullStartPos",
        ]
        .into_iter()
        .enumerate()
        .map(|(slot, name)| UpvalueDescriptor {
            source: UpvalueSource::Local(slot as u16),
            name: name.to_string(),
            is_fn_self_name: false,
        })
        .collect();

        let facts = captured_jsdoc_token_ascii_static_facts_for_proto(&proto)
            .expect("complete immutable shape should publish slots");
        assert_eq!(
            (
                facts.code_point_unchecked,
                facts.pos,
                facts.end,
                facts.full_start_pos,
                facts.token_start,
                facts.token_flags,
                facts.token,
            ),
            (5, 3, 0, 6, 2, 1, 4)
        );

        let mut incomplete = proto;
        incomplete.source_text = Some(std::rc::Rc::new("function scanJsDocToken()".to_string()));
        assert!(captured_jsdoc_token_ascii_static_facts_for_proto(&incomplete).is_none());
    }

    #[test]
    fn scan_identifier_ascii_static_facts_publish_named_slots_only_for_full_shape() {
        let source = [
            "function scanIdentifier(startCharacter, languageVersion2)",
            "let ch = startCharacter",
            "isIdentifierStart(ch, languageVersion2)",
            "pos += charSize(ch)",
            "isIdentifierPart(ch = codePointUnchecked(pos), languageVersion2)",
            "tokenValue = text.substring(tokenStart, pos)",
            "if (ch === 92",
            "tokenValue += scanIdentifierParts()",
            "return getIdentifierToken()",
        ]
        .join("; ");
        let mut proto = speculation_transaction_proto(Some(source));
        proto.display_name = "scanIdentifier".to_string();
        proto.upvalues = [
            "tokenValue",
            "end",
            "getIdentifierToken",
            "pos",
            "codePointUnchecked",
            "tokenStart",
        ]
        .into_iter()
        .enumerate()
        .map(|(slot, name)| UpvalueDescriptor {
            source: UpvalueSource::Local(slot as u16),
            name: name.to_string(),
            is_fn_self_name: false,
        })
        .collect();

        let facts = captured_scan_identifier_ascii_static_facts_for_proto(&proto)
            .expect("complete immutable shape should publish slots");
        assert_eq!(
            (
                facts.code_point_unchecked,
                facts.pos,
                facts.end,
                facts.token_start,
                facts.token_value,
                facts.get_identifier_token,
            ),
            (4, 3, 1, 5, 0, 2)
        );

        let mut incomplete = proto;
        incomplete.source_text = Some(std::rc::Rc::new(
            "function scanIdentifier(startCharacter, languageVersion2)".to_string(),
        ));
        assert!(captured_scan_identifier_ascii_static_facts_for_proto(&incomplete).is_none());
    }

    #[test]
    fn parse_identifier_name_static_facts_publish_named_slots_only_for_full_shape() {
        let source = [
            "function parseIdentifierName(diagnosticMessage)",
            "return createIdentifier(tokenIsIdentifierOrKeyword(token()), diagnosticMessage)",
        ]
        .join("; ");
        let mut proto = speculation_transaction_proto(Some(source));
        proto.params = 1;
        proto.display_name = "parseIdentifierName".to_string();
        proto.upvalues = ["createIdentifier", "token", "tokenIsIdentifierOrKeyword"]
            .into_iter()
            .enumerate()
            .map(|(slot, name)| UpvalueDescriptor {
                source: UpvalueSource::Local(slot as u16),
                name: name.to_string(),
                is_fn_self_name: false,
            })
            .collect();

        let facts = captured_parse_identifier_name_static_facts_for_proto(&proto)
            .expect("complete immutable shape should publish slots");
        assert_eq!(
            (
                facts.token,
                facts.token_is_identifier_or_keyword,
                facts.create_identifier,
            ),
            (1, 2, 0)
        );

        let mut incomplete = proto;
        incomplete.source_text = Some(std::rc::Rc::new(
            "function parseIdentifierName(diagnosticMessage)".to_string(),
        ));
        assert!(captured_parse_identifier_name_static_facts_for_proto(&incomplete).is_none());
    }

    #[test]
    fn type_operator_or_higher_static_facts_publish_named_slots_only_for_full_shape() {
        let source = [
            "function parseTypeOperatorOrHigher()",
            "const operator = token()",
            "case 143",
            "case 158",
            "case 148",
            "return parseTypeOperator(operator)",
            "case 140",
            "return parseInferType()",
            "return allowConditionalTypesAnd(parsePostfixTypeOrHigher)",
        ]
        .join("; ");
        let mut proto = speculation_transaction_proto(Some(source));
        proto.params = 0;
        proto.upvalues = [
            "parsePostfixTypeOrHigher",
            "token",
            "allowConditionalTypesAnd",
            "parseInferType",
            "parseTypeOperator",
        ]
        .into_iter()
        .enumerate()
        .map(|(slot, name)| UpvalueDescriptor {
            source: UpvalueSource::Local(slot as u16),
            name: name.to_string(),
            is_fn_self_name: false,
        })
        .collect();
        let facts = captured_type_operator_or_higher_static_facts_for_proto(&proto)
            .expect("complete shape");
        assert_eq!(
            (
                facts.token,
                facts.parse_type_operator,
                facts.parse_infer_type,
                facts.allow_conditional_types_and,
                facts.parse_postfix_type_or_higher
            ),
            (1, 4, 3, 2, 0)
        );
        let mut incomplete = proto;
        incomplete.source_text = Some(std::rc::Rc::new(
            "function parseTypeOperatorOrHigher()".to_string(),
        ));
        assert!(captured_type_operator_or_higher_static_facts_for_proto(&incomplete).is_none());
    }

    #[test]
    fn list_terminator_static_facts_publish_named_slots_only_for_full_shape() {
        let source = [
            "function isListTerminator(kind)",
            "if (token() === 1",
            "case 1",
            "case 2",
            "case 4",
            "return token() === 20",
            "case 3",
            "token() === 84",
            "token() === 90",
            "case 8",
            "return isVariableDeclaratorListTerminator()",
            "case 14",
            "lookAhead(nextTokenIsSlash)",
            "default:",
            "return false",
        ]
        .join("; ");
        let mut proto = speculation_transaction_proto(Some(source));
        proto.params = 1;
        proto.upvalues = [
            "lookAhead",
            "token",
            "nextTokenIsSlash",
            "isVariableDeclaratorListTerminator",
        ]
        .into_iter()
        .enumerate()
        .map(|(slot, name)| UpvalueDescriptor {
            source: UpvalueSource::Local(slot as u16),
            name: name.to_string(),
            is_fn_self_name: false,
        })
        .collect();
        let facts =
            captured_list_terminator_static_facts_for_proto(&proto).expect("complete shape");
        assert_eq!(
            (
                facts.token,
                facts.is_variable_declarator_list_terminator,
                facts.look_ahead,
                facts.next_token_is_slash
            ),
            (1, 3, 0, 2)
        );
        let mut incomplete = proto;
        incomplete.source_text = Some(std::rc::Rc::new(
            "function isListTerminator(kind)".to_string(),
        ));
        assert!(captured_list_terminator_static_facts_for_proto(&incomplete).is_none());
    }

    #[test]
    fn parse_list_element_static_facts_publish_named_slots_only_for_full_shape() {
        let source = [
            "function parseListElement(parsingContext2, parseElement)",
            "const node = currentNode(parsingContext2)",
            "if (node)",
            "return consumeNode(node)",
            "return parseElement()",
        ]
        .join("; ");
        let mut proto = speculation_transaction_proto(Some(source));
        proto.upvalues = ["consumeNode", "other", "currentNode"]
            .into_iter()
            .enumerate()
            .map(|(slot, name)| UpvalueDescriptor {
                source: UpvalueSource::Local(slot as u16),
                name: name.to_string(),
                is_fn_self_name: false,
            })
            .collect();
        let facts =
            captured_parse_list_element_static_facts_for_proto(&proto).expect("complete shape");
        assert_eq!((facts.current_node, facts.consume_node), (2, 0));
        let mut incomplete = proto;
        incomplete.source_text = Some(std::rc::Rc::new(
            "function parseListElement(parsingContext2, parseElement)".to_string(),
        ));
        assert!(captured_parse_list_element_static_facts_for_proto(&incomplete).is_none());
    }

    #[test]
    fn current_node_static_facts_publish_named_slots_only_for_full_shape() {
        let source = ["function currentNode(parsingContext2, pos)", "if (!syntaxCursor || !isReusableParsingContext(parsingContext2) || parseErrorBeforeNextFinishedNode)", "const node = syntaxCursor.currentNode(pos ?? scanner.getTokenFullStart())", "if (nodeIsMissing(node) || intersectsIncrementalChange(node) || containsParseError(node))", "const nodeContextFlags = node.flags & 101441536", "if (!canReuseNode(node, parsingContext2))", "node.jsDoc.jsDocCache = void 0", "return node"].join("; ");
        let mut proto = speculation_transaction_proto(Some(source));
        proto.upvalues = [
            "canHaveJSDoc",
            "canReuseNode",
            "containsParseError",
            "intersectsIncrementalChange",
            "nodeIsMissing",
            "isReusableParsingContext",
            "contextFlags",
            "parseErrorBeforeNextFinishedNode",
            "scanner",
            "syntaxCursor",
        ]
        .into_iter()
        .enumerate()
        .map(|(slot, name)| UpvalueDescriptor {
            source: UpvalueSource::Local(slot as u16),
            name: name.to_string(),
            is_fn_self_name: false,
        })
        .collect();
        let facts = captured_current_node_static_facts_for_proto(&proto).expect("complete shape");
        assert_eq!(
            (
                facts.syntax_cursor,
                facts.scanner,
                facts.parse_error_before_next_finished_node,
                facts.context_flags,
                facts.is_reusable_parsing_context,
                facts.node_is_missing,
                facts.intersects_incremental_change,
                facts.contains_parse_error,
                facts.can_reuse_node,
                facts.can_have_jsdoc
            ),
            (9, 8, 7, 6, 5, 4, 3, 2, 1, 0)
        );
        let mut incomplete = proto;
        incomplete.source_text = Some(std::rc::Rc::new(
            "function currentNode(parsingContext2, pos)".to_string(),
        ));
        assert!(captured_current_node_static_facts_for_proto(&incomplete).is_none());
    }

    #[test]
    fn function_type_start_static_facts_publish_named_slots_only_for_full_shape() {
        let source = ["function isStartOfFunctionTypeOrConstructorType()", "if (token() === 30", "if (token() === 21 /* OpenParenToken */ && lookAhead(isUnambiguouslyStartOfFunctionType))", "return token() === 105 /* NewKeyword */ || token() === 128 /* AbstractKeyword */ && lookAhead(nextTokenIsNewKeyword)"].join("; ");
        let mut proto = speculation_transaction_proto(Some(source));
        proto.params = 0;
        proto.upvalues = [
            "nextTokenIsNewKeyword",
            "isUnambiguouslyStartOfFunctionType",
            "lookAhead",
            "token",
        ]
        .into_iter()
        .enumerate()
        .map(|(slot, name)| UpvalueDescriptor {
            source: UpvalueSource::Local(slot as u16),
            name: name.to_string(),
            is_fn_self_name: false,
        })
        .collect();
        let facts =
            captured_function_type_start_static_facts_for_proto(&proto).expect("complete shape");
        assert_eq!(
            (
                facts.token,
                facts.look_ahead,
                facts.is_unambiguously_start_of_function_type,
                facts.next_token_is_new_keyword
            ),
            (3, 2, 1, 0)
        );
        let mut incomplete = proto;
        incomplete.source_text = Some(std::rc::Rc::new(
            "function isStartOfFunctionTypeOrConstructorType()".to_string(),
        ));
        assert!(captured_function_type_start_static_facts_for_proto(&incomplete).is_none());
    }

    #[test]
    fn look_ahead_static_facts_publish_named_slot_only_for_full_shape() {
        let source = [
            "function lookAhead(callback)",
            "return speculationHelper(callback, 1",
        ]
        .join("; ");
        let mut proto = speculation_transaction_proto(Some(source));
        proto.params = 1;
        proto.upvalues = ["other", "speculationHelper"]
            .into_iter()
            .enumerate()
            .map(|(slot, name)| UpvalueDescriptor {
                source: UpvalueSource::Local(slot as u16),
                name: name.to_string(),
                is_fn_self_name: false,
            })
            .collect();
        assert_eq!(
            captured_look_ahead_static_facts_for_proto(&proto)
                .expect("complete shape")
                .speculation_helper,
            1
        );
        let mut incomplete = proto;
        incomplete.source_text = Some(std::rc::Rc::new("function lookAhead(callback)".to_string()));
        assert!(captured_look_ahead_static_facts_for_proto(&incomplete).is_none());
    }

    #[test]
    fn speculation_helper_static_facts_publish_named_slots_only_for_full_shape() {
        let source = [
            "function speculationHelper(callback, speculationKind)",
            "const saveToken = currentToken",
            "const saveParseDiagnosticsLength = parseDiagnostics.length",
            "const saveParseErrorBeforeNextFinishedNode = parseErrorBeforeNextFinishedNode",
            "const saveContextFlags = contextFlags",
            "speculationKind !== 0",
            "scanner.lookAhead(callback)",
            "scanner.tryScan(callback)",
            "Debug.assert(saveContextFlags === contextFlags)",
            "parseDiagnostics.length = saveParseDiagnosticsLength",
        ]
        .join("; ");
        let mut proto = speculation_transaction_proto(Some(source));
        proto.upvalues = [
            "currentToken",
            "parseDiagnostics",
            "parseErrorBeforeNextFinishedNode",
            "contextFlags",
            "scanner",
            "Debug",
        ]
        .into_iter()
        .enumerate()
        .map(|(slot, name)| UpvalueDescriptor {
            source: UpvalueSource::Local(slot as u16),
            name: name.to_string(),
            is_fn_self_name: false,
        })
        .collect();
        let facts =
            captured_speculation_helper_static_facts_for_proto(&proto).expect("complete shape");
        assert_eq!(
            (
                facts.current_token,
                facts.parse_diagnostics,
                facts.parse_error_before_next_finished_node,
                facts.context_flags,
                facts.scanner,
                facts.debug
            ),
            (0, 1, 2, 3, 4, 5)
        );
        proto.upvalues.pop();
        assert!(captured_speculation_helper_static_facts_for_proto(&proto).is_none());
    }
}
