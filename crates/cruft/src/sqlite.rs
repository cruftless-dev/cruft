
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use rusty_js_runtime::value::{InternalKind, JsString, ObjectRef, PropertyDescriptor, PropertyKey};
use rusty_js_runtime::{Object, Runtime, RuntimeError, Value};

use crate::register::{
    make_callable, make_callable_rooted, make_callable_with_length, new_object, register_method,
};
use rusty_js_runtime::promise::{new_promise, resolve_promise};
use rusty_sqlite::{Bindings, ConnectionLimits, Database, Outcome, Value as SqlValue};

thread_local! {

    static DBS: RefCell<Vec<Option<Database>>> = const { RefCell::new(Vec::new()) };

    static RO: RefCell<Vec<bool>> = const { RefCell::new(Vec::new()) };

    static DEFENSIVE: RefCell<Vec<bool>> = const { RefCell::new(Vec::new()) };

    static DB_LOCATIONS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };

    static DB_LIMITS: RefCell<Vec<Option<ConnectionLimits>>> = const { RefCell::new(Vec::new()) };

    static NODE_MODE: RefCell<Vec<bool>> = const { RefCell::new(Vec::new()) };
}

fn is_node_connection(id: usize) -> bool {
    NODE_MODE.with(|v| v.borrow().get(id).copied().unwrap_or(false))
}

fn mark_node_connection(id: usize) {
    NODE_MODE.with(|v| {
        let mut v = v.borrow_mut();
        while v.len() <= id {
            v.push(false);
        }
        v[id] = true;
    });
}

fn node_sqlite_error(rt: &mut Runtime, message: &str, errcode: i64) -> RuntimeError {
    let errstr = match errcode & 0xff {
        19 => "constraint failed",
        25 => "column index out of range",
        5 => "database is locked",
        8 => "attempt to write a readonly database",
        14 => "unable to open database file",
        _ => "SQL logic error",
    };
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", message) {
        Some(id) => {
            rt.object_set(id, "code".into(), js_string("ERR_SQLITE_ERROR"));
            rt.object_set(id, "errcode".into(), Value::Number(errcode as f64));
            rt.object_set(id, "errstr".into(), js_string(errstr));
            RuntimeError::Thrown(Value::Object(id))
        }
        None => RuntimeError::TypeError(message.to_string()),
    }
}

const DB_ID_SLOT: &str = "__cruft_sqlite_db";
const SQL_SLOT: &str = "__cruft_sqlite_sql";
const SAFE_SLOT: &str = "__cruft_sqlite_safe";
const CLASS_SLOT: &str = "__cruft_sqlite_as_class";

const NODE_ROW_MODE_SLOT: &str = "__cruft_sqlite_node_row_mode";

const RETURN_ARRAYS_SLOT: &str = "__cruft_sqlite_return_arrays";

const DB_GENERATION_SLOT: &str = "__cruft_sqlite_generation";
const STMT_GENERATION_SLOT: &str = "__cruft_sqlite_statement_generation";

const STMT_FINALIZED_SLOT: &str = "__cruft_sqlite_statement_finalized";
const ALLOW_UNKNOWN_NAMED_SLOT: &str = "__cruft_sqlite_allow_unknown_named";
const ALLOW_BARE_NAMED_SLOT: &str = "__cruft_sqlite_allow_bare_named";

const ITERATION_SLOT: &str = "__cruft_sqlite_iteration";
const TXN_CB_SLOT: &str = "__cruft_sqlite_txn_cb";
const TXN_DBOBJ_SLOT: &str = "__cruft_sqlite_txn_dbobj";

const STMT_SLOT: &str = "__cruft_sqlite_stmt";

const AUTHORIZER_SLOT: &str = "__cruft_sqlite_authorizer";
const STMT_DBOBJ_SLOT: &str = "__cruft_sqlite_statement_dbobj";

const TAGSTORE_DB_SLOT: &str = "__cruft_sqlite_tagstore_db";
const TAGSTORE_CACHE_SLOT: &str = "__cruft_sqlite_tagstore_cache";
const TAGSTORE_CAPACITY_SLOT: &str = "__cruft_sqlite_tagstore_capacity";
const TAGSTORE_SIZE_SLOT: &str = "__cruft_sqlite_tagstore_size";
const LIMITS_DBOBJ_SLOT: &str = "__cruft_sqlite_limits_dbobj";

const NODE_SQLITE_LIMIT_NAMES: [&str; 11] = [
    "length",
    "sqlLength",
    "column",
    "exprDepth",
    "compoundSelect",
    "vdbeOp",
    "functionArg",
    "attach",
    "likePatternLength",
    "variableNumber",
    "triggerDepth",
];

fn rt_err(e: String) -> RuntimeError {

    RuntimeError::TypeError(e)
}

fn invalidate_statement_iterator(rt: &mut Runtime, statement: ObjectRef) -> u64 {
    let next = match rt.object_get(statement, ITERATION_SLOT) {
        Value::Number(n) if n.is_finite() && n >= 0.0 => n as u64 + 1,
        _ => 1,
    };
    rt.set_engine_sentinel(statement, ITERATION_SLOT, Value::Number(next as f64));
    next
}

fn node_statement_iterator(rt: &mut Runtime, statement: ObjectRef, rows: Vec<Value>) -> Value {
    let generation = invalidate_statement_iterator(rt, statement);
    let values = rt.alloc_object(Object::new_array());
    for (index, value) in rows.into_iter().enumerate() {
        rt.object_set(values, index.to_string(), value);
    }
    let length = match rt.object_get(values, "length") {
        Value::Number(n) => n,
        _ => 0.0,
    };
    if length == 0.0 {
        rt.object_set(values, "length".into(), Value::Number(0.0));
    }

    let iterator = new_object(rt);
    if let Value::Object(iterator_ctor) = rt.global_get("Iterator") {
        if let Value::Object(iterator_proto) = rt.object_get(iterator_ctor, "prototype") {
            rt.obj_mut(iterator).proto = Some(iterator_proto);
        }
    }
    rt.obj_mut(iterator)
        .set_own_internal("__cruft_sqlite_rows".into(), Value::Object(values));
    rt.obj_mut(iterator)
        .set_own_internal("__cruft_sqlite_statement".into(), Value::Object(statement));
    rt.obj_mut(iterator).set_own_internal(
        "__cruft_sqlite_generation".into(),
        Value::Number(generation as f64),
    );
    rt.obj_mut(iterator)
        .set_own_internal("__cruft_sqlite_index".into(), Value::Number(0.0));
    rt.obj_mut(iterator)
        .set_own_internal("__cruft_sqlite_closed".into(), Value::Boolean(false));
    register_method(
        rt,
        iterator,
        "@@iterator",
        |rt, _args| Ok(rt.current_this()),
    );
    register_method(rt, iterator, "next", |rt, _args| {
        let iterator = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let statement = match rt.object_get(iterator, "__cruft_sqlite_statement") {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let expected = match rt.object_get(iterator, "__cruft_sqlite_generation") {
            Value::Number(n) => n as u64,
            _ => 0,
        };
        let current = match rt.object_get(statement, ITERATION_SLOT) {
            Value::Number(n) => n as u64,
            _ => 0,
        };
        if expected != current {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "Error",
                "ERR_INVALID_STATE",
                "The iterator was invalidated by another statement operation",
            ));
        }
        let index = match rt.object_get(iterator, "__cruft_sqlite_index") {
            Value::Number(n) => n as usize,
            _ => 0,
        };
        let rows = match rt.object_get(iterator, "__cruft_sqlite_rows") {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let len = match rt.object_get(rows, "length") {
            Value::Number(n) => n as usize,
            _ => 0,
        };
        let result = new_object(rt);
        rt.obj_mut(result).proto = None;
        let closed = matches!(
            rt.object_get(iterator, "__cruft_sqlite_closed"),
            Value::Boolean(true)
        );
        if closed || index >= len {
            rt.object_set(
                result,
                "value".into(),
                if closed {
                    Value::Null
                } else {
                    Value::Undefined
                },
            );
            rt.object_set(result, "done".into(), Value::Boolean(true));
        } else {
            rt.object_set(
                result,
                "value".into(),
                rt.object_get(rows, &index.to_string()),
            );
            rt.object_set(result, "done".into(), Value::Boolean(false));
            rt.obj_mut(iterator).set_own_internal(
                "__cruft_sqlite_index".into(),
                Value::Number((index + 1) as f64),
            );
        }
        Ok(Value::Object(result))
    });

    register_method(rt, iterator, "return", |rt, _args| {
        let iterator = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        rt.obj_mut(iterator)
            .set_own_internal("__cruft_sqlite_closed".into(), Value::Boolean(true));
        let result = new_object(rt);
        rt.obj_mut(result).proto = None;
        rt.object_set(result, "value".into(), Value::Undefined);
        rt.object_set(result, "done".into(), Value::Boolean(true));
        Ok(Value::Object(result))
    });
    Value::Object(iterator)
}

fn node_not_open_error(rt: &mut Runtime) -> RuntimeError {
    crate::node_stubs::node_code_error(rt, "Error", "ERR_INVALID_STATE", "database is not open")
}

fn node_require_open(rt: &mut Runtime, object: ObjectRef, id: usize) -> Result<(), RuntimeError> {
    if !is_node_connection(id) {
        return Ok(());
    }
    if matches!(rt.object_get(object, "isOpen"), Value::Boolean(true)) {
        Ok(())
    } else {
        Err(node_not_open_error(rt))
    }
}

fn enrich_err_for(rt: &mut Runtime, id: usize, e: RuntimeError) -> RuntimeError {
    if !is_node_connection(id) {
        return enrich_err(rt, e);
    }
    let RuntimeError::TypeError(msg) = &e else {
        return e;
    };

    if msg == "database is closed" {
        return node_not_open_error(rt);
    }
    let (errcode, message) = match msg.split_once('\x1f') {
        Some((tag, real)) => (
            match tag {
                "PRIMARYKEY" => 1555,
                "UNIQUE" => 2067,
                "NOTNULL" => 1299,
                "CHECK" => 275,
                "FOREIGNKEY" => 787,
                _ => 19,
            },
            real.to_string(),
        ),
        None => (
            match msg.as_str() {
                "column index out of range" => 25,
                "database is locked" => 5,
                "attempt to write a readonly database" => 8,
                _ => 1,
            },
            msg.clone(),
        ),
    };
    node_sqlite_error(rt, &message, errcode)
}

fn enrich_err(rt: &mut Runtime, e: RuntimeError) -> RuntimeError {
    let RuntimeError::TypeError(msg) = &e else {
        return e;
    };
    let Some((tag, real)) = msg.split_once('\x1f') else {
        return e;
    };
    let errno: i64 = match tag {
        "PRIMARYKEY" => 1555,
        "UNIQUE" => 2067,
        "NOTNULL" => 1299,
        "CHECK" => 275,
        "FOREIGNKEY" => 787,
        _ => 19,
    };
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", real) {
        Some(id) => {
            rt.object_set(
                id,
                "code".into(),
                js_string(format!("SQLITE_CONSTRAINT_{tag}")),
            );
            rt.object_set(id, "errno".into(), Value::Number(errno as f64));
            RuntimeError::Thrown(Value::Object(id))
        }
        None => RuntimeError::TypeError(real.to_string()),
    }
}

fn js_string(s: impl Into<String>) -> Value {
    Value::String(Rc::new(JsString::from(s.into())))
}

fn array_like(rt: &mut Runtime, id: ObjectRef) -> Option<usize> {
    match rt.object_get(id, "length") {
        Value::Number(n) if n >= 0.0 => Some(n as usize),
        _ => None,
    }
}

fn js_to_sql(
    rt: &mut Runtime,
    v: &Value,
    node_compat: bool,
    parameter: usize,
) -> Result<SqlValue, RuntimeError> {
    match v {
        Value::Null => Ok(SqlValue::Null),

        Value::Undefined => Ok(SqlValue::Null),
        Value::Boolean(b) => Ok(SqlValue::Int(*b as i64)),
        Value::Number(n) => {
            if n.is_finite() && n.fract() == 0.0 && n.abs() < 9.007_199_254_740_992e15 {
                Ok(SqlValue::Int(*n as i64))
            } else {
                Ok(SqlValue::Real(*n))
            }
        }
        Value::String(s) => Ok(SqlValue::Text(s.as_str().to_string())),

        Value::BigInt(b) if node_compat => {
            let text = b.to_string();
            match text.parse::<i64>() {
                Ok(value) => Ok(SqlValue::Int(value)),
                Err(_) => Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_VALUE",
                    "BigInt value is too large to bind.",
                )),
            }
        }
        Value::BigInt(b) => Ok(SqlValue::Int(b.to_u64_wrapping() as i64)),
        Value::Object(id) => {

            let is_binary_view = rt.obj(*id).viewed_buffer.is_some() || rt.obj(*id).is_buffer;
            if is_binary_view {
                Ok(SqlValue::Blob(
                    rt.typed_array_view_bytes(*id).unwrap_or_default(),
                ))
            } else {
                let is_array = matches!(rt.obj(*id).internal_kind, InternalKind::Array);
                match array_like(rt, *id) {

                    Some(len) if !node_compat => {
                        let mut bytes = Vec::with_capacity(len);
                        for i in 0..len {
                            match rt.object_get(*id, &i.to_string()) {
                                Value::Number(n) => bytes.push(n as u8),
                                _ => bytes.push(0),
                            }
                        }
                        Ok(SqlValue::Blob(bytes))
                    }
                    Some(_) if node_compat => Err(crate::node_stubs::node_code_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        &format!("Provided value cannot be bound to SQLite parameter {parameter}."),
                    )),
                    Some(_) => Ok(SqlValue::Null),
                    None if node_compat => Err(crate::node_stubs::node_code_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        &format!("Provided value cannot be bound to SQLite parameter {parameter}."),
                    )),
                    None => Ok(SqlValue::Null),
                }
            }
        }
        _ if node_compat => Err(crate::node_stubs::node_code_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            &format!("Provided value cannot be bound to SQLite parameter {parameter}."),
        )),
        _ => Ok(SqlValue::Null),
    }
}

fn sql_to_js(rt: &mut Runtime, v: &SqlValue, safe: bool) -> Value {
    match v {
        SqlValue::Null => Value::Null,
        SqlValue::Int(i) => {
            if safe {
                Value::BigInt(Rc::new(rusty_js_runtime::bigint::JsBigInt::from_i64(*i)))
            } else {
                Value::Number(*i as f64)
            }
        }
        SqlValue::Real(r) => Value::Number(*r),
        SqlValue::Text(s) => js_string(s.clone()),
        SqlValue::Blob(b) => Value::Object(rt.alloc_uint8_array_from_bytes(b)),
    }
}

fn check_node_integer_range(
    rt: &mut Runtime,
    outcome: &Outcome,
    read_bigints: bool,
) -> Result<(), RuntimeError> {
    if read_bigints {
        return Ok(());
    }
    const MAX_SAFE_INTEGER: i64 = 9_007_199_254_740_991;
    let out_of_range = |value: i64| value > MAX_SAFE_INTEGER || value < -MAX_SAFE_INTEGER;
    let invalid = match outcome {
        Outcome::Rows { rows, .. } => rows
            .iter()
            .flatten()
            .any(|value| matches!(value, SqlValue::Int(value) if out_of_range(*value))),
        Outcome::Mutation {
            changes,
            last_insert_rowid,
        } => out_of_range(*changes) || out_of_range(*last_insert_rowid),
    };
    if invalid {
        return Err(crate::node_stubs::node_code_error(
            rt,
            "RangeError",
            "ERR_OUT_OF_RANGE",
            "SQLite integer is outside the range of safe JavaScript integers. Enable readBigInts to read this value.",
        ));
    }
    Ok(())
}

fn bindings_from_args(
    rt: &mut Runtime,
    args: &[Value],
    node_compat: bool,
) -> Result<Bindings, RuntimeError> {
    let mut b = Bindings::new();
    b.missing_as_null = node_compat;

    if args.len() == 1 {
        if let Value::Object(id) = &args[0] {
            let is_binary_view = rt.obj(*id).viewed_buffer.is_some() || rt.obj(*id).is_buffer;
            let is_array = matches!(rt.obj(*id).internal_kind, InternalKind::Array);
            let is_map_or_set = matches!(rt.object_get(*id, "__map_data"), Value::Object(_))
                || matches!(rt.object_get(*id, "__set_data"), Value::Object(_));
            let is_named_record =
                matches!(rt.obj(*id).internal_kind, InternalKind::Ordinary) && !is_map_or_set;
            if node_compat && !(is_binary_view || is_array || is_named_record) {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "Provided value cannot be bound to SQLite parameter 1",
                ));
            }
            match array_like(rt, *id) {
                Some(_) if is_binary_view => {
                    let sv = js_to_sql(rt, &args[0], node_compat, 1)?;
                    b.positional.push(sv);
                    return Ok(b);
                }
                None if is_binary_view => {

                    let sv = js_to_sql(rt, &args[0], node_compat, 1)?;
                    b.positional.push(sv);
                    return Ok(b);
                }
                Some(len) if !node_compat || is_array => {
                    for i in 0..len {
                        let el = rt.object_get(*id, &i.to_string());
                        let sv = js_to_sql(rt, &el, node_compat, i + 1)?;
                        b.positional.push(sv);
                    }
                    return Ok(b);
                }
                _ => {
                    let keys = rt
                        .own_enumerable_string_keys_via(&args[0])
                        .ok()
                        .map(|v| collect_keys(rt, &v))
                        .unwrap_or_default();
                    for (index, k) in keys.into_iter().enumerate() {
                        let val = rt.object_get(*id, &k);
                        let name = k.trim_start_matches(['$', ':', '@']).to_string();
                        let sv = js_to_sql(rt, &val, node_compat, index + 1)?;
                        b.named.insert(name, sv);
                    }
                    return Ok(b);
                }
            }
        }
    }
    for (index, a) in args.iter().enumerate() {
        let sv = js_to_sql(rt, a, node_compat, index + 1)?;
        b.positional.push(sv);
    }
    Ok(b)
}

fn named_parameter_spellings(sql: &str) -> Vec<String> {
    let bytes = sql.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    let mut quote = 0u8;
    while i < bytes.len() {
        if quote != 0 {
            if bytes[i] == quote {
                quote = 0;
            }
            i += 1;
            continue;
        }
        if matches!(bytes[i], b'\'' | b'"') {
            quote = bytes[i];
            i += 1;
            continue;
        }
        if matches!(bytes[i], b'$' | b':' | b'@') {
            let start = i;
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            if i > start + 1 {
                let name = String::from_utf8_lossy(&bytes[start..i]).into_owned();
                if !out.contains(&name) {
                    out.push(name);
                }
                continue;
            }
        }
        i += 1;
    }
    out
}

fn validate_node_named_parameters(
    rt: &mut Runtime,
    statement: ObjectRef,
    args: &[Value],
) -> Result<(), RuntimeError> {
    let Value::String(sql) = rt.object_get(statement, SQL_SLOT) else {
        return Ok(());
    };
    let names = named_parameter_spellings(sql.as_str());
    let named_record = args.len() == 1
        && matches!(
            args.first(),
            Some(Value::Object(record))
                if matches!(rt.obj(*record).internal_kind, InternalKind::Ordinary)
        );

    if !names.is_empty() && !args.is_empty() && !named_record {
        return Err(node_sqlite_error(rt, "column index out of range", 25));
    }
    if names.is_empty() && args.len() as i64 > params_count(sql.as_str()) {
        return Err(node_sqlite_error(rt, "column index out of range", 25));
    }
    if names.is_empty() || !named_record {
        return Ok(());
    }
    let Value::Object(record) = &args[0] else {
        unreachable!()
    };
    let allow_unknown = matches!(
        rt.object_get(statement, ALLOW_UNKNOWN_NAMED_SLOT),
        Value::Boolean(true)
    );

    let allow_bare = !matches!(
        rt.object_get(statement, ALLOW_BARE_NAMED_SLOT),
        Value::Boolean(false)
    );
    let keys = rt
        .own_enumerable_string_keys_via(&args[0])
        .ok()
        .map(|keys| collect_keys(rt, &keys))
        .unwrap_or_default();
    for key in keys {
        let matched = if matches!(key.as_bytes().first(), Some(b'$' | b':' | b'@')) {
            names
                .iter()
                .filter(|name| *name == &key)
                .cloned()
                .collect::<Vec<_>>()
        } else if allow_bare {
            names
                .iter()
                .filter(|name| name[1..] == key)
                .cloned()
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        if matched.len() > 1 {
            return Err(crate::node_stubs::node_code_error(rt, "Error", "ERR_INVALID_STATE", &format!("Cannot create bare named parameter '{}' because of conflicting names '{}' and '{}'.", key, matched[0], matched[1])));
        }
        if matched.is_empty() && !allow_unknown {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "Error",
                "ERR_INVALID_STATE",
                &format!("Unknown named parameter '{key}'"),
            ));
        }
    }
    Ok(())
}

fn collect_keys(rt: &mut Runtime, arr: &Value) -> Vec<String> {
    let mut out = Vec::new();
    if let Value::Object(id) = arr {
        let len = rt.array_length(*id);
        for i in 0..len {
            if let Value::String(s) = rt.object_get(*id, &i.to_string()) {
                out.push(s.as_str().to_string());
            }
        }
    }
    out
}

fn db_id(rt: &mut Runtime, this: ObjectRef) -> Result<usize, RuntimeError> {
    match rt.object_get(this, DB_ID_SLOT) {
        Value::Number(n) => Ok(n as usize),
        _ => Err(rt_err("not a Database (missing handle)".into())),
    }
}

fn first_keyword(sql: &str) -> String {
    sql.trim_start()
        .split(|c: char| c.is_whitespace() || c == '(' || c == ';')
        .next()
        .unwrap_or("")
        .to_ascii_uppercase()
}

fn is_write_sql(sql: &str) -> bool {
    matches!(
        first_keyword(sql).as_str(),
        "INSERT" | "UPDATE" | "DELETE" | "CREATE" | "DROP" | "ALTER" | "REPLACE" | "TRUNCATE"
    )
}

fn readonly_guard(id: usize, sql: &str) -> Result<(), RuntimeError> {
    let ro = RO.with(|v| v.borrow().get(id).copied().unwrap_or(false));
    if ro && is_write_sql(sql) {
        return Err(rt_err("attempt to write a readonly database".into()));
    }
    Ok(())
}

thread_local! {

    static STMT_CACHE: RefCell<std::collections::HashMap<String, Rc<rusty_sqlite::Statement>>> =
        RefCell::new(std::collections::HashMap::new());
}

fn cached_statement(sql: &str) -> Result<Rc<rusty_sqlite::Statement>, RuntimeError> {
    if let Some(st) = STMT_CACHE.with(|c| c.borrow().get(sql).cloned()) {
        return Ok(st);
    }
    if std::env::var_os("CRUFT_SQL_PLAN").is_some() {
        eprintln!("[sql-plan] parse {sql}");
    }
    let st = Rc::new(rusty_sqlite::parse_statement(sql).map_err(rt_err)?);
    STMT_CACHE.with(|c| c.borrow_mut().insert(sql.to_string(), st.clone()));
    Ok(st)
}

struct StmtEntry {
    st: Rc<rusty_sqlite::Statement>,
    is_write: bool,
    db: usize,
}

thread_local! {
    static STMTS: RefCell<Vec<StmtEntry>> = const { RefCell::new(Vec::new()) };
}

fn register_stmt(st: Rc<rusty_sqlite::Statement>, is_write: bool, db: usize) -> usize {
    STMTS.with(|v| {
        let mut vs = v.borrow_mut();
        vs.push(StmtEntry { st, is_write, db });
        vs.len() - 1
    })
}

fn stmt_entry(handle: usize) -> Option<(Rc<rusty_sqlite::Statement>, bool, usize)> {
    STMTS.with(|v| {
        v.borrow()
            .get(handle)
            .map(|e| (e.st.clone(), e.is_write, e.db))
    })
}

fn run_on_db(
    rt: &mut Runtime,
    id: usize,
    sql: &str,
    b: &Bindings,
) -> Result<Outcome, RuntimeError> {
    let st = cached_statement(sql)?;
    run_stmt(rt, id, &st, is_write_sql(sql), b)
}

fn run_stmt(
    rt: &mut Runtime,
    id: usize,
    st: &Rc<rusty_sqlite::Statement>,
    is_write: bool,
    b: &Bindings,
) -> Result<Outcome, RuntimeError> {
    if is_write && RO.with(|v| v.borrow().get(id).copied().unwrap_or(false)) {
        return Err(rt_err("attempt to write a readonly database".into()));
    }

    if is_node_connection(id) && !DBS.with(|v| v.borrow().get(id).map_or(false, |s| s.is_some())) {
        return Err(crate::node_stubs::node_code_error(
            rt,
            "Error",
            "ERR_INVALID_STATE",
            "statement has been finalized",
        ));
    }
    DBS.with(|v| {
        let mut dbs = v.borrow_mut();
        let db = dbs
            .get_mut(id)
            .and_then(|s| s.as_mut())
            .ok_or_else(|| rt_err("database is closed".into()))?;
        db.run(st, b).map_err(rt_err)
    })
    .map_err(|e| enrich_err_for(rt, id, e))
}

enum NodeAuthorizerDecision {
    Allow,
    IgnoreMutation,
    IgnoreSelect,
    NullReads(Vec<String>),
}

fn node_sqlite_authorize(
    rt: &mut Runtime,
    db_object: ObjectRef,
    statement: &rusty_sqlite::Statement,
) -> Result<NodeAuthorizerDecision, RuntimeError> {
    let callback = rt.object_get(db_object, AUTHORIZER_SLOT);
    if !rt.is_callable(&callback) {
        return Ok(NodeAuthorizerDecision::Allow);
    }
    let mut null_reads = Vec::new();
    for action in statement.authorizer_actions() {
        let (code, arg1, arg2, schema, mutation) = match action {
            rusty_sqlite::AuthorizerAction::Select => {
                (21, Value::Null, Value::Null, Value::Null, None)
            }
            rusty_sqlite::AuthorizerAction::Read { table, column } => (
                20,
                js_string(table),
                js_string(column),
                js_string("main"),
                None,
            ),
            rusty_sqlite::AuthorizerAction::Insert { table } => (
                18,
                js_string(table),
                Value::Null,
                js_string("main"),
                Some(false),
            ),
            rusty_sqlite::AuthorizerAction::Update { table } => (
                23,
                js_string(table),
                Value::Null,
                js_string("main"),
                Some(false),
            ),
            rusty_sqlite::AuthorizerAction::Delete { table } => (
                9,
                js_string(table),
                Value::Null,
                js_string("main"),
                Some(false),
            ),
        };
        let result = rt.call_function(
            callback.clone(),
            Value::Undefined,
            vec![
                Value::Number(code as f64),
                arg1,
                arg2.clone(),
                schema,
                Value::Null,
            ],
        )?;
        let response = match result {
            Value::Number(value) if value.is_finite() && value.fract() == 0.0 => value as i32,
            _ => {
                return Err(RuntimeError::TypeError(
                    "Authorizer callback must return an integer authorization code".into(),
                ))
            }
        };
        match response {
            0 => {}
            1 => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "Error",
                    "ERR_SQLITE_ERROR",
                    "not authorized",
                ))
            }
            2 if code == 21 => return Ok(NodeAuthorizerDecision::IgnoreSelect),
            2 if code == 20 => {
                if let Value::String(column) = arg2 {
                    null_reads.push(column.to_string());
                }
            }
            2 if mutation.is_some() => return Ok(NodeAuthorizerDecision::IgnoreMutation),
            2 => {}
            _ => {
                return Err(RuntimeError::TypeError(
                    "Authorizer callback returned a invalid authorization code".into(),
                ))
            }
        }
    }
    if null_reads.is_empty() {
        Ok(NodeAuthorizerDecision::Allow)
    } else {
        Ok(NodeAuthorizerDecision::NullReads(null_reads))
    }
}

fn run_node_authorized_stmt(
    rt: &mut Runtime,
    db_object: ObjectRef,
    id: usize,
    statement: &Rc<rusty_sqlite::Statement>,
    is_write: bool,
    bindings: &Bindings,
) -> Result<Outcome, RuntimeError> {
    match node_sqlite_authorize(rt, db_object, statement)? {
        NodeAuthorizerDecision::IgnoreMutation => Ok(Outcome::Mutation {
            changes: 0,
            last_insert_rowid: 0,
        }),
        NodeAuthorizerDecision::IgnoreSelect => Ok(Outcome::Rows {
            columns: Vec::new(),
            rows: Vec::new(),
        }),
        NodeAuthorizerDecision::Allow => run_stmt(rt, id, statement, is_write, bindings),
        NodeAuthorizerDecision::NullReads(reads) => {
            match run_stmt(rt, id, statement, is_write, bindings)? {
                Outcome::Rows { columns, mut rows } => {
                    for (index, column) in columns.iter().enumerate() {
                        if reads.iter().any(|read| read.eq_ignore_ascii_case(column)) {
                            for row in &mut rows {
                                if let Some(value) = row.get_mut(index) {
                                    *value = SqlValue::Null;
                                }
                            }
                        }
                    }
                    Ok(Outcome::Rows { columns, rows })
                }
                outcome => Ok(outcome),
            }
        }
    }
}

fn exec_on_db(rt: &mut Runtime, id: usize, sql: &str) -> Result<(), RuntimeError> {
    let normalized = sql
        .split_whitespace()
        .collect::<String>()
        .to_ascii_lowercase();

    if DEFENSIVE.with(|v| v.borrow().get(id).copied().unwrap_or(false))
        && normalized.starts_with("pragmajournal_mode=off")
    {
        return Ok(());
    }
    readonly_guard(id, sql)?;
    DBS.with(|v| {
        let mut dbs = v.borrow_mut();
        let db = dbs
            .get_mut(id)
            .and_then(|s| s.as_mut())
            .ok_or_else(|| rt_err("database is closed".into()))?;
        db.exec_script(sql).map_err(rt_err).map(|_| ())
    })
    .map_err(|e| enrich_err_for(rt, id, e))
}

fn row_object(
    rt: &mut Runtime,
    columns: &[String],
    row: &[SqlValue],
    safe: bool,
    proto: Option<ObjectRef>,
    null_prototype: bool,
) -> Value {
    let obj = new_object(rt);
    if null_prototype {

        rt.obj_mut(obj).proto = None;
    }
    for (c, val) in columns.iter().zip(row) {
        let jv = sql_to_js(rt, val, safe);
        rt.object_set(obj, c.clone(), jv);
    }
    if let Some(p) = proto {

        let _ = rt.reflect_set_prototype_of_via(&Value::Object(obj), &Value::Object(p));
    }
    Value::Object(obj)
}

fn rows_as_objects(
    rt: &mut Runtime,
    columns: &[String],
    rows: &[Vec<SqlValue>],
    safe: bool,
    proto: Option<ObjectRef>,
    null_prototype: bool,
) -> Value {
    let arr = rt.alloc_object(Object::new_array());
    for (i, row) in rows.iter().enumerate() {
        let o = row_object(rt, columns, row, safe, proto, null_prototype);
        rt.object_set(arr, i.to_string(), o);
    }
    rt.object_set(arr, "length".into(), Value::Number(rows.len() as f64));
    Value::Object(arr)
}

fn rows_as_arrays(rt: &mut Runtime, rows: &[Vec<SqlValue>], safe: bool) -> Value {
    let arr = rt.alloc_object(Object::new_array());
    for (i, row) in rows.iter().enumerate() {
        let inner = rt.alloc_object(Object::new_array());
        for (j, val) in row.iter().enumerate() {
            let jv = sql_to_js(rt, val, safe);
            rt.object_set(inner, j.to_string(), jv);
        }
        rt.object_set(inner, "length".into(), Value::Number(row.len() as f64));
        rt.object_set(arr, i.to_string(), Value::Object(inner));
    }
    rt.object_set(arr, "length".into(), Value::Number(rows.len() as f64));
    Value::Object(arr)
}

fn row_as_array(rt: &mut Runtime, row: &[SqlValue], safe: bool) -> Value {
    let result = rt.alloc_object(Object::new_array());
    for (index, value) in row.iter().enumerate() {
        let value = sql_to_js(rt, value, safe);
        rt.object_set(result, index.to_string(), value);
    }
    rt.object_set(result, "length".into(), Value::Number(row.len() as f64));
    Value::Object(result)
}

fn string_array(rt: &mut Runtime, items: &[String]) -> Value {
    let arr = rt.alloc_object(Object::new_array());
    for (i, s) in items.iter().enumerate() {
        rt.object_set(arr, i.to_string(), js_string(s.clone()));
    }
    rt.object_set(arr, "length".into(), Value::Number(items.len() as f64));
    Value::Object(arr)
}

fn run_result(rt: &mut Runtime, changes: i64, last: i64) -> Value {
    run_result_with_safe(rt, changes, last, false)
}

fn run_result_with_safe(rt: &mut Runtime, changes: i64, last: i64, safe: bool) -> Value {
    let o = new_object(rt);
    let changes = sql_to_js(rt, &SqlValue::Int(changes), safe);
    let last = sql_to_js(rt, &SqlValue::Int(last), safe);
    rt.object_set(o, "changes".into(), changes);
    rt.object_set(o, "lastInsertRowid".into(), last);
    Value::Object(o)
}

fn params_count(sql: &str) -> i64 {
    let bytes = sql.as_bytes();
    let mut i = 0usize;
    let mut anon = 0i64;
    let mut maxn = 0i64;
    let mut named: BTreeSet<String> = BTreeSet::new();
    let mut in_str: u8 = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if in_str != 0 {
            if c == in_str {
                in_str = 0;
            }
            i += 1;
            continue;
        }
        match c {
            b'\'' | b'"' => in_str = c,
            b'?' => {
                let mut j = i + 1;
                let mut num = String::new();
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    num.push(bytes[j] as char);
                    j += 1;
                }
                if num.is_empty() {
                    anon += 1;
                } else {
                    let n: i64 = num.parse().unwrap_or(0);
                    if n > maxn {
                        maxn = n;
                    }
                    i = j;
                    continue;
                }
            }
            b':' | b'@' | b'$' => {
                let mut j = i + 1;
                let mut name = String::new();
                while j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
                    name.push(bytes[j] as char);
                    j += 1;
                }
                if !name.is_empty() {
                    named.insert(name);
                    i = j;
                    continue;
                }
            }
            _ => {}
        }
        i += 1;
    }
    std::cmp::max(anon + maxn, maxn) + named.len() as i64
}

fn column_names(rt: &mut Runtime, id: usize, sql: &str) -> Option<Vec<String>> {
    let kw = first_keyword(sql);
    if kw != "SELECT" && kw != "WITH" {
        return None;
    }
    let mut b = Bindings::new();
    for _ in 0..64 {
        b.positional.push(SqlValue::Null);
    }
    match run_on_db(rt, id, sql, &b) {
        Ok(Outcome::Rows { columns, .. }) => Some(columns),
        _ => None,
    }
}

fn node_statement_columns(
    rt: &mut Runtime,
    id: usize,
    statement: &rusty_sqlite::Statement,
) -> Result<Value, RuntimeError> {
    let metadata = DBS.with(|dbs| {
        dbs.borrow()
            .get(id)
            .and_then(|db| db.as_ref())
            .ok_or_else(|| rt_err("statement has been finalized".into()))
            .map(|db| db.column_metadata(statement))
    })?;
    let result = rt.alloc_object(Object::new_array());
    let length = metadata.len();
    for (index, column) in metadata.into_iter().enumerate() {
        let record = new_object(rt);
        rt.obj_mut(record).proto = None;
        rt.object_set(
            record,
            "column".into(),
            column.column.map(js_string).unwrap_or(Value::Null),
        );
        rt.object_set(
            record,
            "database".into(),
            column.database.map(js_string).unwrap_or(Value::Null),
        );
        rt.object_set(record, "name".into(), js_string(column.name));
        rt.object_set(
            record,
            "table".into(),
            column.table.map(js_string).unwrap_or(Value::Null),
        );
        rt.object_set(
            record,
            "type".into(),
            column.decl_type.map(js_string).unwrap_or(Value::Null),
        );
        rt.object_set(result, index.to_string(), Value::Object(record));
    }
    rt.object_set(result, "length".into(), Value::Number(length as f64));
    Ok(Value::Object(result))
}

fn make_statement(
    rt: &mut Runtime,
    id: usize,
    db_object: ObjectRef,
    sql: &str,
    safe_default: bool,
    node_row_mode: bool,
) -> Value {
    let st = new_object(rt);
    rt.set_engine_sentinel(st, DB_ID_SLOT, Value::Number(id as f64));
    rt.set_engine_sentinel(st, SQL_SLOT, js_string(sql));
    rt.set_engine_sentinel(st, SAFE_SLOT, Value::Boolean(safe_default));
    rt.set_engine_sentinel(st, NODE_ROW_MODE_SLOT, Value::Boolean(node_row_mode));
    rt.set_engine_sentinel(st, STMT_DBOBJ_SLOT, Value::Object(db_object));
    if node_row_mode {
        let generation = match rt.object_get(db_object, DB_GENERATION_SLOT) {
            Value::Number(value) => value,
            _ => 0.0,
        };
        rt.set_engine_sentinel(st, STMT_GENERATION_SLOT, Value::Number(generation));
    }
    rt.set_engine_sentinel(st, ALLOW_UNKNOWN_NAMED_SLOT, Value::Boolean(false));
    rt.set_engine_sentinel(st, ALLOW_BARE_NAMED_SLOT, Value::Boolean(true));
    rt.set_engine_sentinel(st, STMT_FINALIZED_SLOT, Value::Boolean(false));

    if let Ok(parsed) = cached_statement(sql) {
        let handle = register_stmt(parsed, is_write_sql(sql), id);
        rt.set_engine_sentinel(st, STMT_SLOT, Value::Number(handle as f64));
    }

    rt.object_set(
        st,
        "paramsCount".into(),
        Value::Number(params_count(sql) as f64),
    );
    let cols = column_names(rt, id, sql);
    let cols_val = match &cols {
        Some(c) => string_array(rt, c),
        None => Value::Null,
    };
    rt.object_set(st, "columnNames".into(), cols_val);

    fn ctx(
        rt: &mut Runtime,
    ) -> Result<
        (
            usize,
            Rc<rusty_sqlite::Statement>,
            bool,
            ObjectRef,
            ObjectRef,
        ),
        RuntimeError,
    > {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Err(rt_err("Statement method called without a statement".into())),
        };
        let db_object = match rt.object_get(this, STMT_DBOBJ_SLOT) {
            Value::Object(object) => object,
            _ => return Err(rt_err("statement missing database object".into())),
        };
        if matches!(
            rt.object_get(this, STMT_FINALIZED_SLOT),
            Value::Boolean(true)
        ) {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "Error",
                "ERR_INVALID_STATE",
                "statement has been finalized",
            ));
        }
        if matches!(
            rt.object_get(this, NODE_ROW_MODE_SLOT),
            Value::Boolean(true)
        ) {
            let statement_generation = match rt.object_get(this, STMT_GENERATION_SLOT) {
                Value::Number(value) => value,
                _ => 0.0,
            };
            let database_generation = match rt.object_get(db_object, DB_GENERATION_SLOT) {
                Value::Number(value) => value,
                _ => 0.0,
            };
            if statement_generation != database_generation {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "Error",
                    "ERR_INVALID_STATE",
                    "statement has been finalized",
                ));
            }
        }

        if let Value::Number(h) = rt.object_get(this, STMT_SLOT) {
            if let Some((st, is_write, id)) = stmt_entry(h as usize) {
                return Ok((id, st, is_write, this, db_object));
            }
        }

        let id = db_id(rt, this)?;
        let sql = match rt.object_get(this, SQL_SLOT) {
            Value::String(s) => s.as_str().to_string(),
            _ => return Err(rt_err("statement missing sql".into())),
        };
        let st = cached_statement(&sql)?;
        Ok((id, st, is_write_sql(&sql), this, db_object))
    }

    fn flags(rt: &mut Runtime, this: ObjectRef) -> (bool, Option<ObjectRef>, bool, bool) {
        let safe = matches!(rt.object_get(this, SAFE_SLOT), Value::Boolean(true));
        let proto = match rt.object_get(this, CLASS_SLOT) {
            Value::Object(cls) => match rt.object_get(cls, "prototype") {
                Value::Object(p) => Some(p),
                _ => None,
            },
            _ => None,
        };
        let node_row_mode = matches!(
            rt.object_get(this, NODE_ROW_MODE_SLOT),
            Value::Boolean(true)
        );
        let return_arrays = matches!(
            rt.object_get(this, RETURN_ARRAYS_SLOT),
            Value::Boolean(true)
        );
        (safe, proto, node_row_mode, return_arrays)
    }

    register_method(rt, st, "all", |rt, args| {
        let (id, st, is_write, this, db_object) = ctx(rt)?;
        let (safe, proto, node_row_mode, return_arrays) = flags(rt, this);
        if node_row_mode {
            invalidate_statement_iterator(rt, this);
        }
        if node_row_mode {
            validate_node_named_parameters(rt, this, args)?;
        }
        let b = bindings_from_args(rt, args, node_row_mode)?;
        let outcome = if node_row_mode {
            run_node_authorized_stmt(rt, db_object, id, &st, is_write, &b)
        } else {
            run_stmt(rt, id, &st, is_write, &b)
        }?;
        if node_row_mode {
            check_node_integer_range(rt, &outcome, safe)?;
        }
        match outcome {
            Outcome::Rows { columns, rows } if return_arrays => Ok(rows_as_arrays(rt, &rows, safe)),
            Outcome::Rows { columns, rows } => Ok(rows_as_objects(
                rt,
                &columns,
                &rows,
                safe,
                proto,
                node_row_mode,
            )),
            Outcome::Mutation { .. } if return_arrays => Ok(rows_as_arrays(rt, &[], safe)),
            Outcome::Mutation { .. } => {
                Ok(rows_as_objects(rt, &[], &[], safe, proto, node_row_mode))
            }
        }
    });
    register_method(rt, st, "get", |rt, args| {
        let (id, st, is_write, this, db_object) = ctx(rt)?;
        let (safe, proto, node_row_mode, return_arrays) = flags(rt, this);
        if node_row_mode {
            invalidate_statement_iterator(rt, this);
        }
        if node_row_mode {
            validate_node_named_parameters(rt, this, args)?;
        }
        let b = bindings_from_args(rt, args, node_row_mode)?;
        let outcome = if node_row_mode {
            run_node_authorized_stmt(rt, db_object, id, &st, is_write, &b)
        } else {
            run_stmt(rt, id, &st, is_write, &b)
        }?;
        if node_row_mode {
            check_node_integer_range(rt, &outcome, safe)?;
        }
        match outcome {
            Outcome::Rows { columns, rows } => Ok(rows
                .first()
                .map(|r| {
                    if return_arrays {
                        row_as_array(rt, r, safe)
                    } else {
                        row_object(rt, &columns, r, safe, proto, node_row_mode)
                    }
                })
                .unwrap_or(Value::Undefined)),
            Outcome::Mutation { .. } => Ok(Value::Undefined),
        }
    });
    register_method(rt, st, "values", |rt, args| {
        let (id, st, is_write, this, db_object) = ctx(rt)?;
        let (safe, _proto, node_row_mode, _return_arrays) = flags(rt, this);
        if node_row_mode {
            validate_node_named_parameters(rt, this, args)?;
        }
        let b = bindings_from_args(rt, args, node_row_mode)?;
        let outcome = if node_row_mode {
            run_node_authorized_stmt(rt, db_object, id, &st, is_write, &b)
        } else {
            run_stmt(rt, id, &st, is_write, &b)
        }?;
        if node_row_mode {
            check_node_integer_range(rt, &outcome, safe)?;
        }
        match outcome {
            Outcome::Rows { rows, .. } => Ok(rows_as_arrays(rt, &rows, safe)),
            Outcome::Mutation { .. } => Ok(rows_as_arrays(rt, &[], safe)),
        }
    });
    register_method(rt, st, "run", |rt, args| {
        let (id, st, is_write, this, db_object) = ctx(rt)?;
        let (safe, _proto, node_row_mode, _return_arrays) = flags(rt, this);
        if node_row_mode {
            invalidate_statement_iterator(rt, this);
        }
        if node_row_mode {
            validate_node_named_parameters(rt, this, args)?;
        }
        let b = bindings_from_args(rt, args, node_row_mode)?;
        let outcome = if node_row_mode {
            run_node_authorized_stmt(rt, db_object, id, &st, is_write, &b)
        } else {
            run_stmt(rt, id, &st, is_write, &b)
        }?;
        if node_row_mode && matches!(outcome, Outcome::Mutation { .. }) {
            check_node_integer_range(rt, &outcome, safe)?;
        }
        match outcome {
            Outcome::Mutation {
                changes,
                last_insert_rowid,
            } => Ok(run_result_with_safe(rt, changes, last_insert_rowid, safe)),

            Outcome::Rows { .. } if node_row_mode => {
                let (changes, last) = DBS.with(|dbs| {
                    dbs.borrow()
                        .get(id)
                        .and_then(|db| db.as_ref())
                        .map(|db| (db.changes(), db.last_insert_rowid()))
                        .unwrap_or((0, 0))
                });
                check_node_integer_range(
                    rt,
                    &Outcome::Mutation {
                        changes,
                        last_insert_rowid: last,
                    },
                    safe,
                )?;
                Ok(run_result_with_safe(rt, changes, last, safe))
            }
            Outcome::Rows { .. } => Ok(run_result_with_safe(rt, 0, 0, safe)),
        }
    });

    register_method(rt, st, "iterate", |rt, args| {
        let (id, st, is_write, this, db_object) = ctx(rt)?;
        let (safe, proto, node_row_mode, return_arrays) = flags(rt, this);
        if node_row_mode {
            validate_node_named_parameters(rt, this, args)?;
        }
        let b = bindings_from_args(rt, args, node_row_mode)?;
        let outcome = if node_row_mode {
            run_node_authorized_stmt(rt, db_object, id, &st, is_write, &b)
        } else {
            run_stmt(rt, id, &st, is_write, &b)
        }?;
        if node_row_mode {
            check_node_integer_range(rt, &outcome, safe)?;
        }
        match outcome {
            Outcome::Rows { columns, rows } if node_row_mode => {
                let values = if return_arrays {
                    match rows_as_arrays(rt, &rows, safe) {
                        Value::Object(array) => (0..rows.len())
                            .map(|index| rt.object_get(array, &index.to_string()))
                            .collect(),
                        _ => Vec::new(),
                    }
                } else {
                    match rows_as_objects(rt, &columns, &rows, safe, proto, true) {
                        Value::Object(array) => (0..rows.len())
                            .map(|index| rt.object_get(array, &index.to_string()))
                            .collect(),
                        _ => Vec::new(),
                    }
                };
                Ok(node_statement_iterator(rt, this, values))
            }
            Outcome::Rows { rows, .. } if return_arrays => Ok(rows_as_arrays(rt, &rows, safe)),
            Outcome::Rows { columns, rows } => {
                Ok(rows_as_objects(rt, &columns, &rows, safe, proto, false))
            }
            Outcome::Mutation { .. } if node_row_mode => {
                Ok(node_statement_iterator(rt, this, Vec::new()))
            }
            Outcome::Mutation { .. } if return_arrays => Ok(rows_as_arrays(rt, &[], safe)),
            Outcome::Mutation { .. } => Ok(rows_as_objects(rt, &[], &[], safe, proto, false)),
        }
    });

    register_method(rt, st, "safeIntegers", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Err(rt_err("safeIntegers called without a statement".into())),
        };
        let on = match args.first() {
            Some(Value::Boolean(b)) => *b,
            Some(Value::Undefined) | None => true,
            Some(v) => rusty_js_runtime::abstract_ops::to_boolean(v),
        };
        rt.set_engine_sentinel(this, SAFE_SLOT, Value::Boolean(on));
        Ok(Value::Object(this))
    });

    register_method(rt, st, "setReadBigInts", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Err(rt_err("setReadBigInts called without a statement".into())),
        };
        let on = match args.first() {
            Some(Value::Boolean(b)) => *b,
            _ => {
                let msg = "The \"readBigInts\" argument must be a boolean.";
                let err =
                    match rusty_js_runtime::intrinsics::make_error_instance(rt, "TypeError", msg) {
                        Some(id) => {
                            rt.object_set(id, "code".into(), js_string("ERR_INVALID_ARG_TYPE"));
                            Value::Object(id)
                        }
                        None => return Err(RuntimeError::TypeError(msg.to_string())),
                    };
                return Err(RuntimeError::Thrown(err));
            }
        };
        rt.set_engine_sentinel(this, SAFE_SLOT, Value::Boolean(on));
        Ok(Value::Undefined)
    });

    for (method, slot, arg_name) in [
        ("setReturnArrays", RETURN_ARRAYS_SLOT, "returnArrays"),
        (
            "setAllowBareNamedParameters",
            ALLOW_BARE_NAMED_SLOT,
            "allowBareNamedParameters",
        ),
    ] {
        register_method(rt, st, method, move |rt, args| {
            let _ = ctx(rt)?;
            let Value::Object(this) = rt.current_this() else {
                return Err(rt_err(format!("{method} called without a statement")));
            };
            let Some(Value::Boolean(enabled)) = args.first() else {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    &format!("The \"{arg_name}\" argument must be a boolean."),
                ));
            };
            let enabled = *enabled;
            rt.set_engine_sentinel(this, slot, Value::Boolean(enabled));
            Ok(Value::Undefined)
        });
    }

    let source_sql = make_callable(rt, "get sourceSQL", |rt, _args| {
        let Value::Object(this) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        Ok(rt.object_get(this, SQL_SLOT))
    });
    rt.obj_mut(st).dict_mut().insert(
        PropertyKey::String("sourceSQL".into()),
        PropertyDescriptor {
            value: Value::Undefined,
            writable: false,
            enumerable: false,
            configurable: true,
            getter: Some(Value::Object(source_sql)),
            setter: None,
        },
    );
    register_method(rt, st, "setAllowUnknownNamedParameters", |rt, args| {

        let _ = ctx(rt)?;
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => {
                return Err(rt_err(
                    "setAllowUnknownNamedParameters called without a statement".into(),
                ))
            }
        };
        let enabled = match args.first() {
            Some(Value::Boolean(value)) => *value,
            _ => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"enabled\" argument must be a boolean.",
                ))
            }
        };
        rt.set_engine_sentinel(this, ALLOW_UNKNOWN_NAMED_SLOT, Value::Boolean(enabled));
        Ok(Value::Undefined)
    });

    register_method(rt, st, "columns", |rt, _args| {
        let (id, statement, _is_write, _this, _db_object) = ctx(rt)?;
        node_statement_columns(rt, id, &statement)
    });

    register_method(rt, st, "as", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Err(rt_err("as() called without a statement".into())),
        };
        match args.first() {
            Some(Value::Object(cls)) => {
                rt.set_engine_sentinel(this, CLASS_SLOT, Value::Object(*cls));
            }
            _ => {
                rt.set_engine_sentinel(this, CLASS_SLOT, Value::Null);
            }
        }
        Ok(Value::Object(this))
    });

    register_method(rt, st, "close", |rt, _a| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Err(rt_err("Statement method called without a statement".into())),
        };
        invalidate_statement_iterator(rt, this);
        rt.set_engine_sentinel(this, STMT_FINALIZED_SLOT, Value::Boolean(true));
        Ok(Value::Undefined)
    });

    let close = rt.object_get(st, "close");
    rt.object_set(st, "finalize".into(), close);

    Value::Object(st)
}

fn tagstore_statement(
    rt: &mut Runtime,
    tagstore: ObjectRef,
    args: &[Value],
) -> Result<(ObjectRef, Vec<Value>), RuntimeError> {
    let db = match rt.object_get(tagstore, TAGSTORE_DB_SLOT) {
        Value::Object(db) => db,
        _ => return Err(rt_err("SQLTagStore missing database".into())),
    };
    if !matches!(rt.object_get(db, "isOpen"), Value::Boolean(true)) {
        return Err(crate::node_stubs::node_code_error(
            rt,
            "Error",
            "ERR_INVALID_STATE",
            "database is not open",
        ));
    }
    let strings = match args.first() {
        Some(Value::Object(strings)) => *strings,
        _ => {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                "The \"strings\" argument must be a template strings array.",
            ))
        }
    };
    let segment_count = rt.array_length(strings);
    if segment_count == 0 {
        return Err(rt_err("SQLTagStore received an empty template".into()));
    }
    let mut sql = String::new();
    for index in 0..segment_count {
        let segment = match rt.object_get(strings, &index.to_string()) {
            Value::String(value) => value.as_str().to_string(),
            _ => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"strings\" argument must be a template strings array.",
                ))
            }
        };
        sql.push_str(&segment);
        if index + 1 < segment_count {
            sql.push('?');
        }
    }
    let cache = match rt.object_get(tagstore, TAGSTORE_CACHE_SLOT) {
        Value::Object(cache) => cache,
        _ => return Err(rt_err("SQLTagStore missing statement cache".into())),
    };
    let cache_key = format!("sql:{sql}");
    if let Value::Object(statement) = rt.object_get(cache, &cache_key) {
        return Ok((statement, args[1..].to_vec()));
    }
    let size = match rt.object_get(tagstore, TAGSTORE_SIZE_SLOT) {
        Value::Number(size) if size.is_finite() && size >= 0.0 => size as usize,
        _ => 0,
    };
    let capacity = match rt.object_get(tagstore, TAGSTORE_CAPACITY_SLOT) {
        Value::Number(capacity) if capacity.is_finite() && capacity >= 0.0 => capacity as usize,
        _ => 0,
    };

    if size >= capacity && capacity > 0 {
        let fresh_cache = new_object(rt);
        rt.set_engine_sentinel(tagstore, TAGSTORE_CACHE_SLOT, Value::Object(fresh_cache));
        rt.object_set(tagstore, "size".into(), Value::Number(0.0));
        rt.set_engine_sentinel(tagstore, TAGSTORE_SIZE_SLOT, Value::Number(0.0));
    }
    let cache = match rt.object_get(tagstore, TAGSTORE_CACHE_SLOT) {
        Value::Object(cache) => cache,
        _ => return Err(rt_err("SQLTagStore missing statement cache".into())),
    };
    let id = db_id(rt, db)?;
    let safe = matches!(rt.object_get(db, SAFE_SLOT), Value::Boolean(true));
    let node_row_mode = matches!(rt.object_get(db, NODE_ROW_MODE_SLOT), Value::Boolean(true));
    let statement = match make_statement(rt, id, db, &sql, safe, node_row_mode) {
        Value::Object(statement) => statement,
        _ => return Err(rt_err("SQLTagStore could not create statement".into())),
    };
    rt.object_set(cache, cache_key, Value::Object(statement));
    let next_size = match rt.object_get(tagstore, TAGSTORE_SIZE_SLOT) {
        Value::Number(size) => size + 1.0,
        _ => 1.0,
    };
    rt.set_engine_sentinel(tagstore, TAGSTORE_SIZE_SLOT, Value::Number(next_size));
    rt.object_set(tagstore, "size".into(), Value::Number(next_size));
    Ok((statement, args[1..].to_vec()))
}

fn make_tagstore(rt: &mut Runtime, db: ObjectRef, capacity: usize) -> Value {
    let tagstore = new_object(rt);
    let cache = new_object(rt);
    rt.set_engine_sentinel(tagstore, TAGSTORE_DB_SLOT, Value::Object(db));
    rt.set_engine_sentinel(tagstore, TAGSTORE_CACHE_SLOT, Value::Object(cache));
    rt.set_engine_sentinel(
        tagstore,
        TAGSTORE_CAPACITY_SLOT,
        Value::Number(capacity as f64),
    );
    rt.set_engine_sentinel(tagstore, TAGSTORE_SIZE_SLOT, Value::Number(0.0));
    rt.object_set(tagstore, "db".into(), Value::Object(db));
    rt.object_set(tagstore, "capacity".into(), Value::Number(capacity as f64));
    rt.object_set(tagstore, "size".into(), Value::Number(0.0));
    for method in ["run", "get", "all", "iterate"] {
        register_method(rt, tagstore, method, |rt, args| {
            let tagstore = match rt.current_this() {
                Value::Object(tagstore) => tagstore,
                _ => return Err(rt_err("SQLTagStore method called without a store".into())),
            };
            let (statement, bindings) = tagstore_statement(rt, tagstore, args)?;
            let dispatch = rt.object_get(statement, method);
            rt.call_function(dispatch, Value::Object(statement), bindings)
        });
    }
    register_method(rt, tagstore, "clear", |rt, _args| {
        let tagstore = match rt.current_this() {
            Value::Object(tagstore) => tagstore,
            _ => return Err(rt_err("SQLTagStore.clear called without a store".into())),
        };
        let cache = new_object(rt);
        rt.set_engine_sentinel(tagstore, TAGSTORE_CACHE_SLOT, Value::Object(cache));
        rt.set_engine_sentinel(tagstore, TAGSTORE_SIZE_SLOT, Value::Number(0.0));
        rt.object_set(tagstore, "size".into(), Value::Number(0.0));
        Ok(Value::Undefined)
    });
    Value::Object(tagstore)
}

fn execute_txn(
    rt: &mut Runtime,
    id: usize,
    db_obj: ObjectRef,
    cb: Value,
    args: &[Value],
) -> Result<Value, RuntimeError> {
    exec_on_db(rt, id, "BEGIN")?;
    rt.object_set(db_obj, "inTransaction".into(), Value::Boolean(true));
    let result = rt.call_function(cb, Value::Undefined, args.to_vec());
    match result {
        Ok(v) => {
            let commit = exec_on_db(rt, id, "COMMIT");
            rt.object_set(db_obj, "inTransaction".into(), Value::Boolean(false));
            commit?;
            Ok(v)
        }
        Err(e) => {
            let _ = exec_on_db(rt, id, "ROLLBACK");
            rt.object_set(db_obj, "inTransaction".into(), Value::Boolean(false));
            Err(e)
        }
    }
}

fn txn_ctx(rt: &mut Runtime, this: ObjectRef) -> Result<(usize, ObjectRef, Value), RuntimeError> {
    let id = db_id(rt, this)?;
    let db_obj = match rt.object_get(this, TXN_DBOBJ_SLOT) {
        Value::Object(o) => o,
        _ => return Err(rt_err("transaction missing database handle".into())),
    };
    let cb = rt.object_get(this, TXN_CB_SLOT);
    Ok((id, db_obj, cb))
}

fn build_bun_db(rt: &mut Runtime, id: usize, node_row_mode: bool) -> Value {
    let db = new_object(rt);
    rt.set_engine_sentinel(db, DB_ID_SLOT, Value::Number(id as f64));
    rt.set_engine_sentinel(db, SAFE_SLOT, Value::Boolean(false));
    rt.set_engine_sentinel(db, NODE_ROW_MODE_SLOT, Value::Boolean(node_row_mode));
    rt.set_engine_sentinel(db, RETURN_ARRAYS_SLOT, Value::Boolean(false));
    rt.set_engine_sentinel(db, DB_GENERATION_SLOT, Value::Number(0.0));
    rt.object_set(db, "isOpen".into(), Value::Boolean(true));

    rt.object_set(db, "inTransaction".into(), Value::Boolean(false));

    fn db_safe(rt: &mut Runtime, this: ObjectRef) -> bool {
        matches!(rt.object_get(this, SAFE_SLOT), Value::Boolean(true))
    }

    register_method(rt, db, "query", |rt, args| {
        let this = self_obj(rt)?;
        let id = db_id(rt, this)?;
        let sql = arg_sql(args)?;
        let safe = db_safe(rt, this);
        let node_row_mode = matches!(
            rt.object_get(this, NODE_ROW_MODE_SLOT),
            Value::Boolean(true)
        );
        let statement = make_statement(rt, id, this, &sql, safe, node_row_mode);
        if matches!(
            rt.object_get(this, RETURN_ARRAYS_SLOT),
            Value::Boolean(true)
        ) {
            if let Value::Object(statement) = statement {
                rt.set_engine_sentinel(statement, RETURN_ARRAYS_SLOT, Value::Boolean(true));
                return Ok(Value::Object(statement));
            }
        }
        Ok(statement)
    });
    register_method(rt, db, "prepare", |rt, args| {
        let this = self_obj(rt)?;
        let id = db_id(rt, this)?;
        node_require_open(rt, this, id)?;
        let sql = arg_sql(args)?;
        let safe = db_safe(rt, this);
        let node_row_mode = matches!(
            rt.object_get(this, NODE_ROW_MODE_SLOT),
            Value::Boolean(true)
        );
        if node_row_mode {
            if let Some(Value::Object(options)) = args.get(1) {
                for option in [
                    "allowUnknownNamedParameters",
                    "readBigInts",
                    "returnArrays",
                    "allowBareNamedParameters",
                ] {
                    if !matches!(
                        rt.object_get(*options, option),
                        Value::Undefined | Value::Boolean(_)
                    ) {
                        return Err(crate::node_stubs::node_code_error(
                            rt,
                            "TypeError",
                            "ERR_INVALID_ARG_TYPE",
                            &format!("The \"options.{option}\" argument must be a boolean."),
                        ));
                    }
                }
            }
        }
        let statement = make_statement(rt, id, this, &sql, safe, node_row_mode);
        if node_row_mode {
            if let (Some(Value::Object(options)), Value::Object(statement)) =
                (args.get(1), statement.clone())
            {
                if let Value::Boolean(allow) =
                    rt.object_get(*options, "allowUnknownNamedParameters")
                {
                    rt.set_engine_sentinel(
                        statement,
                        ALLOW_UNKNOWN_NAMED_SLOT,
                        Value::Boolean(allow),
                    );
                }
                for (option, slot) in [
                    ("readBigInts", SAFE_SLOT),
                    ("returnArrays", RETURN_ARRAYS_SLOT),
                    ("allowBareNamedParameters", ALLOW_BARE_NAMED_SLOT),
                ] {
                    if let Value::Boolean(value) = rt.object_get(*options, option) {
                        rt.set_engine_sentinel(statement, slot, Value::Boolean(value));
                    }
                }

                if let Value::Boolean(value) = rt.object_get(*options, "returnArrays") {
                    return Ok(Value::Object({
                        rt.set_engine_sentinel(
                            statement,
                            RETURN_ARRAYS_SLOT,
                            Value::Boolean(value),
                        );
                        statement
                    }));
                }
            }
        }
        if matches!(
            rt.object_get(this, RETURN_ARRAYS_SLOT),
            Value::Boolean(true)
        ) {
            if let Value::Object(statement) = statement {
                rt.set_engine_sentinel(statement, RETURN_ARRAYS_SLOT, Value::Boolean(true));
                return Ok(Value::Object(statement));
            }
        }
        Ok(statement)
    });
    register_method(rt, db, "run", |rt, args| {
        let this_obj = self_obj(rt)?;
        let this = db_id(rt, this_obj)?;
        let safe = db_safe(rt, this_obj);
        let sql = arg_sql(args)?;
        let node_compat = matches!(
            rt.object_get(this_obj, NODE_ROW_MODE_SLOT),
            Value::Boolean(true)
        );
        let b = bindings_from_args(rt, &args[1..], node_compat)?;
        let outcome = if node_compat {
            let statement = cached_statement(&sql)?;
            run_node_authorized_stmt(rt, this_obj, this, &statement, is_write_sql(&sql), &b)?
        } else {
            run_on_db(rt, this, &sql, &b)?
        };
        match outcome {
            Outcome::Mutation {
                changes,
                last_insert_rowid,
            } => Ok(run_result_with_safe(rt, changes, last_insert_rowid, safe)),
            Outcome::Rows { .. } => Ok(run_result_with_safe(rt, 0, 0, safe)),
        }
    });
    register_method(rt, db, "exec", |rt, args| {
        let object = self_obj(rt)?;
        let this = db_id(rt, object)?;
        node_require_open(rt, object, this)?;
        let sql = arg_sql(args)?;
        if matches!(
            rt.object_get(object, NODE_ROW_MODE_SLOT),
            Value::Boolean(true)
        ) {
            if let Ok(statement) = cached_statement(&sql) {
                match node_sqlite_authorize(rt, object, &statement)? {
                    NodeAuthorizerDecision::IgnoreMutation
                    | NodeAuthorizerDecision::IgnoreSelect => return Ok(Value::Undefined),
                    NodeAuthorizerDecision::Allow | NodeAuthorizerDecision::NullReads(_) => {}
                }
            }
        }
        exec_on_db(rt, this, &sql)?;
        Ok(Value::Undefined)
    });
    if node_row_mode {
        register_method(rt, db, "setAuthorizer", |rt, args| {
            let this = self_obj(rt)?;
            match args.first().cloned().unwrap_or(Value::Undefined) {
                Value::Null => {
                    rt.set_engine_sentinel(this, AUTHORIZER_SLOT, Value::Undefined);
                    Ok(Value::Undefined)
                }
                callback if rt.is_callable(&callback) => {
                    rt.set_engine_sentinel(this, AUTHORIZER_SLOT, callback);
                    Ok(Value::Undefined)
                }
                _ => Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"callback\" argument must be a function or null.",
                )),
            }
        });

        register_method(rt, db, "location", |rt, args| {
            let this = self_obj(rt)?;
            if !matches!(rt.object_get(this, "isOpen"), Value::Boolean(true)) {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "Error",
                    "ERR_INVALID_STATE",
                    "database is not open",
                ));
            }
            let schema = match args.first() {
                None | Some(Value::Undefined) => "main".to_string(),
                Some(Value::String(name)) => name.as_str().to_string(),
                Some(_) => {
                    return Err(crate::node_stubs::node_code_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        "The \"dbName\" argument must be a string.",
                    ))
                }
            };
            if schema != "main" {
                return Ok(Value::Null);
            }
            let id = db_id(rt, this)?;
            let location = DB_LOCATIONS.with(|locations| locations.borrow().get(id).cloned());
            Ok(match location {
                Some(path) if !path.is_empty() && path != ":memory:" => {
                    let absolute = std::path::Path::new(&path);
                    let absolute = if absolute.is_absolute() {
                        absolute.to_path_buf()
                    } else {
                        std::env::current_dir()
                            .map(|dir| dir.join(absolute))
                            .unwrap_or_else(|_| absolute.to_path_buf())
                    };
                    js_string(absolute.to_string_lossy().into_owned())
                }
                _ => Value::Null,
            })
        });

        let is_transaction = make_callable(rt, "get isTransaction", |rt, _args| {
            let this = self_obj(rt)?;
            if !matches!(rt.object_get(this, "isOpen"), Value::Boolean(true)) {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "Error",
                    "ERR_INVALID_STATE",
                    "database is not open",
                ));
            }
            let id = db_id(rt, this)?;
            let open = DBS.with(|dbs| {
                dbs.borrow()
                    .get(id)
                    .and_then(|db| db.as_ref())
                    .map(|db| db.in_transaction())
            });
            Ok(Value::Boolean(open.unwrap_or(false)))
        });
        rt.obj_mut(db).dict_mut().insert(
            PropertyKey::String("isTransaction".into()),
            PropertyDescriptor {
                value: Value::Undefined,
                writable: false,
                enumerable: false,
                configurable: true,
                getter: Some(Value::Object(is_transaction)),
                setter: None,
            },
        );
        register_method(rt, db, "createTagStore", |rt, args| {
            let this = self_obj(rt)?;
            if !matches!(rt.object_get(this, "isOpen"), Value::Boolean(true)) {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "Error",
                    "ERR_INVALID_STATE",
                    "database is not open",
                ));
            }
            let capacity = match args.first() {
                None | Some(Value::Undefined) => 1000usize,
                Some(Value::Number(value))
                    if value.is_finite()
                        && value.fract() == 0.0
                        && *value >= 1.0
                        && *value <= usize::MAX as f64 =>
                {
                    *value as usize
                }
                _ => {
                    return Err(crate::node_stubs::node_code_error(
                        rt,
                        "RangeError",
                        "ERR_OUT_OF_RANGE",
                        "The \"maxSize\" argument must be a positive integer.",
                    ))
                }
            };
            Ok(make_tagstore(rt, this, capacity))
        });
        register_method(rt, db, "enableDefensive", |rt, args| {
            let id = self_id(rt)?;
            let enabled = match args.first() {
                Some(Value::Boolean(value)) => *value,
                _ => {
                    return Err(crate::node_stubs::node_code_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        "The \"active\" argument must be a boolean.",
                    ))
                }
            };
            DEFENSIVE.with(|modes| {
                if let Some(mode) = modes.borrow_mut().get_mut(id) {
                    *mode = enabled;
                }
            });
            Ok(Value::Undefined)
        });

        register_method(rt, db, "open", |rt, _args| {
            let object = self_obj(rt)?;
            let id = self_id(rt)?;
            if matches!(rt.object_get(object, "isOpen"), Value::Boolean(true)) {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "Error",
                    "ERR_INVALID_STATE",
                    "database is already open",
                ));
            }
            let location = DB_LOCATIONS
                .with(|locations| locations.borrow().get(id).cloned().unwrap_or_default());
            let mut reopened = if location.is_empty() || location == ":memory:" {
                Database::open_memory()
            } else {
                Database::open_file(&location).map_err(rt_err)?
            };
            let saved_limits =
                DB_LIMITS.with(|limits| limits.borrow().get(id).and_then(Clone::clone));
            if let Some(limits) = saved_limits.as_ref() {
                restore_node_sqlite_limits(&mut reopened, limits)?;
            }
            DBS.with(|dbs| {
                let mut dbs = dbs.borrow_mut();
                let Some(slot) = dbs.get_mut(id) else {
                    return Err(rt_err("database handle is missing".into()));
                };
                *slot = Some(reopened);
                Ok::<(), RuntimeError>(())
            })?;
            rt.object_set(object, "isOpen".into(), Value::Boolean(true));
            Ok(Value::Undefined)
        });

        register_method(rt, db, "loadExtension", |rt, _args| {
            let _ = self_obj(rt)?;
            let error = |rt: &mut Runtime, message: &str| {
                match rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", message) {
                    Some(error) => {
                        rt.object_set(error, "code".into(), js_string("ERR_LOAD_SQLITE_EXTENSION"));
                        RuntimeError::Thrown(Value::Object(error))
                    }
                    None => RuntimeError::TypeError(message.into()),
                }
            };
            if crate::permission::enabled() {
                return Err(error(
                    rt,
                    "Cannot load SQLite extensions when the permission model is enabled",
                ));
            }
            Err(error(
                rt,
                "SQLite extension loading is not available in Cruft",
            ))
        });
    }

    register_method(rt, db, "safeIntegers", |rt, args| {
        let this = self_obj(rt)?;
        let on = match args.first() {
            Some(Value::Boolean(b)) => *b,
            Some(Value::Undefined) | None => true,
            Some(v) => rusty_js_runtime::abstract_ops::to_boolean(v),
        };
        rt.set_engine_sentinel(this, SAFE_SLOT, Value::Boolean(on));
        Ok(Value::Object(this))
    });

    register_method(rt, db, "transaction", |rt, args| {
        let this = self_obj(rt)?;
        let id = db_id(rt, this)?;
        let cb = args.first().cloned().unwrap_or(Value::Undefined);
        let mut roots = vec![this];
        if let Value::Object(o) = &cb {
            roots.push(*o);
        }
        let cb_for_base = cb.clone();
        let wrapped = make_callable_rooted(rt, "transaction", roots, move |rt, call_args| {
            execute_txn(rt, id, this, cb_for_base.clone(), call_args)
        });
        rt.set_engine_sentinel(wrapped, DB_ID_SLOT, Value::Number(id as f64));
        rt.set_engine_sentinel(wrapped, TXN_DBOBJ_SLOT, Value::Object(this));
        rt.set_engine_sentinel(wrapped, TXN_CB_SLOT, cb);
        for variant in ["deferred", "immediate", "exclusive"] {
            register_method(rt, wrapped, variant, |rt, call_args| {
                let this = match rt.current_this() {
                    Value::Object(o) => o,
                    _ => {
                        return Err(rt_err(
                            "transaction variant called without a function".into(),
                        ))
                    }
                };
                let (id, db_obj, cb) = txn_ctx(rt, this)?;
                execute_txn(rt, id, db_obj, cb, call_args)
            });
        }
        Ok(Value::Object(wrapped))
    });

    register_method(rt, db, "serialize", |rt, args| {
        let this = self_obj(rt)?;
        let id = db_id(rt, this)?;
        let node_compat = matches!(
            rt.object_get(this, NODE_ROW_MODE_SLOT),
            Value::Boolean(true)
        );
        if node_compat {
            match args.first() {
                None | Some(Value::Undefined) | Some(Value::String(_)) => {}
                _ => {
                    return Err(crate::node_stubs::node_code_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        "The \"dbName\" argument must be a string.",
                    ))
                }
            }
        }
        let db_name = match args.first() {
            Some(Value::String(name)) => name.as_str().to_string(),
            _ => "main".to_string(),
        };
        let bytes = DBS
            .with(|v| {
                v.borrow()
                    .get(id)
                    .and_then(|s| s.as_ref())
                    .map(|d| d.serialize_schema_bytes(&db_name))
            })
            .ok_or_else(|| {
                if node_compat {
                    crate::node_stubs::node_code_error(
                        rt,
                        "Error",
                        "ERR_INVALID_STATE",
                        "database is not open",
                    )
                } else {
                    rt_err("database is closed".into())
                }
            })?
            .map_err(rt_err)?;
        Ok(Value::Object(rt.alloc_uint8_array_from_bytes(&bytes)))
    });

    if node_row_mode {
        register_method(rt, db, "deserialize", |rt, args| {
            let this = self_obj(rt)?;
            let id = db_id(rt, this)?;
            node_require_open(rt, this, id)?;
            let bytes = match args.first() {
                Some(Value::Object(value))
                    if rt.obj(*value).viewed_buffer.is_some() || rt.obj(*value).is_buffer =>
                {
                    rt.typed_array_view_bytes(*value).unwrap_or_default()
                }
                _ => {
                    return Err(crate::node_stubs::node_code_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        "The \"buffer\" argument must be a Uint8Array.",
                    ))
                }
            };
            if bytes.is_empty() {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_VALUE",
                    "The \"buffer\" argument must not be empty.",
                ));
            }
            let db_name = if let Some(options) = args.get(1) {
                let Value::Object(options) = options else {
                    return Err(crate::node_stubs::node_code_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        "The \"options\" argument must be an object.",
                    ));
                };
                if !matches!(
                    rt.object_get(*options, "dbName"),
                    Value::Undefined | Value::String(_)
                ) {
                    return Err(crate::node_stubs::node_code_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        "The \"options.dbName\" argument must be a string.",
                    ));
                }
                match rt.object_get(*options, "dbName") {
                    Value::String(name) => name.as_str().to_string(),
                    _ => "main".to_string(),
                }
            } else {
                "main".to_string()
            };
            let replacement = Database::deserialize_bytes(&bytes).map_err(rt_err)?;
            let open = DBS.with(|dbs| {
                let mut dbs = dbs.borrow_mut();
                match dbs.get_mut(id) {
                    Some(slot @ Some(_)) => {
                        if db_name == "main" || db_name == "temp" {
                            *slot = Some(replacement);
                            Ok(())
                        } else {
                            slot.as_mut()
                                .expect("matched Some database")
                                .deserialize_schema_bytes(&db_name, &bytes)
                        }
                    }
                    _ => Err("database is not open".to_string()),
                }
            });
            match open {
                Ok(()) => {}
                Err(message) if message == "database is not open" => {
                    return Err(crate::node_stubs::node_code_error(
                        rt,
                        "Error",
                        "ERR_INVALID_STATE",
                        "database is not open",
                    ))
                }
                Err(message) => return Err(rt_err(message)),
            }
            let next_generation = match rt.object_get(this, DB_GENERATION_SLOT) {
                Value::Number(value) => value + 1.0,
                _ => 1.0,
            };
            rt.set_engine_sentinel(this, DB_GENERATION_SLOT, Value::Number(next_generation));
            Ok(Value::Undefined)
        });
    }

    register_method(rt, db, "close", |rt, _a| {
        let object = self_obj(rt)?;
        let this = db_id(rt, object)?;
        node_require_open(rt, object, this)?;
        DBS.with(|v| {
            if let Some(slot) = v.borrow_mut().get_mut(this) {
                if let Some(db) = slot.as_ref() {
                    let _ = db.persist();
                    DB_LIMITS.with(|limits| {
                        let mut limits = limits.borrow_mut();
                        while limits.len() <= this {
                            limits.push(None);
                        }
                        limits[this] = Some(db.limits().clone());
                    });
                }
                *slot = None;
            }
        });
        rt.object_set(object, "isOpen".into(), Value::Boolean(false));
        Ok(Value::Undefined)
    });

    register_method(rt, db, "@@dispose", |rt, _a| {
        let this = self_obj(rt)?;
        let id = db_id(rt, this)?;
        if is_node_connection(id) && !matches!(rt.object_get(this, "isOpen"), Value::Boolean(true))
        {
            return Ok(Value::Undefined);
        }
        let close = rt.object_get(this, "close");
        rt.call_function(close, Value::Object(this), vec![])
    });
    let dispose = rt.object_get(db, "@@dispose");
    rt.obj_mut(db).set_own_internal("@@dispose".into(), dispose);

    Value::Object(db)
}

fn register_db(db: Database) -> usize {
    DBS.with(|v| {
        let mut dbs = v.borrow_mut();
        dbs.push(Some(db));
        let id = dbs.len() - 1;
        RO.with(|r| {
            let mut ro = r.borrow_mut();
            while ro.len() <= id {
                ro.push(false);
            }
        });
        DEFENSIVE.with(|d| {
            let mut defensive = d.borrow_mut();
            while defensive.len() <= id {
                defensive.push(false);
            }
        });
        id
    })
}

fn self_obj(rt: &mut Runtime) -> Result<ObjectRef, RuntimeError> {
    match rt.current_this() {
        Value::Object(id) => Ok(id),
        _ => Err(rt_err("Database method called without a database".into())),
    }
}

fn self_id(rt: &mut Runtime) -> Result<usize, RuntimeError> {
    match rt.current_this() {
        Value::Object(id) => db_id(rt, id),
        _ => Err(rt_err("Database method called without a database".into())),
    }
}

fn arg_sql(args: &[Value]) -> Result<String, RuntimeError> {
    match args.first() {
        Some(Value::String(s)) => Ok(s.as_str().to_string()),
        _ => Err(rt_err("expected a SQL string".into())),
    }
}

fn node_sqlite_location(rt: &mut Runtime, value: Option<&Value>) -> Result<String, RuntimeError> {
    let invalid_path = |rt: &mut Runtime| {
        crate::node_stubs::node_code_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            "The \"path\" argument must be a string, Uint8Array, or URL without null bytes.",
        )
    };
    let path = match value {
        Some(Value::String(path)) => path.as_str().to_string(),
        Some(Value::Object(path))
            if rt.obj(*path).is_buffer || rt.obj(*path).viewed_buffer.is_some() =>
        {
            String::from_utf8(rt.typed_array_view_bytes(*path).unwrap_or_default())
                .map_err(|_| invalid_path(rt))?
        }
        Some(Value::Object(url)) => {
            let href = ["__url_href__", "href"]
                .into_iter()
                .find_map(|slot| match rt.object_get(*url, slot) {
                    Value::String(value) => Some(value.as_str().to_string()),
                    _ => None,
                })
                .ok_or_else(|| invalid_path(rt))?;
            let Some(rest) = href.strip_prefix("file://") else {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_URL_SCHEME",
                    "The URL must be of scheme file:",
                ));
            };
            let (host, path) = match rest.find('/') {
                Some(index) => (&rest[..index], &rest[index..]),
                None => (rest, ""),
            };
            if !host.is_empty() && host != "localhost" {
                return Err(invalid_path(rt));
            }
            node_sqlite_percent_decode_path(path).ok_or_else(|| invalid_path(rt))?
        }
        _ => return Err(invalid_path(rt)),
    };
    if path.contains('\0') {
        return Err(invalid_path(rt));
    }
    Ok(path)
}

fn node_sqlite_percent_decode_path(path: &str) -> Option<String> {
    let bytes = path.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'%' {
            output.push(bytes[index]);
            index += 1;
            continue;
        }
        if index + 2 >= bytes.len()
            || !bytes[index + 1].is_ascii_hexdigit()
            || !bytes[index + 2].is_ascii_hexdigit()
        {
            return None;
        }
        let digit = |byte: u8| (byte as char).to_digit(16).unwrap() as u8;
        let decoded = digit(bytes[index + 1]) * 16 + digit(bytes[index + 2]);
        if decoded == b'/' || (cfg!(windows) && decoded == b'\\') {
            return None;
        }
        output.push(decoded);
        index += 3;
    }
    String::from_utf8(output).ok()
}

fn open_new(
    rt: &mut Runtime,
    args: &[Value],
    defensive_default: bool,
) -> Result<usize, RuntimeError> {
    let filename = if defensive_default {
        node_sqlite_location(rt, args.first())?
    } else {
        match args.first() {
            Some(Value::String(s)) => s.as_str().to_string(),
            _ => ":memory:".to_string(),
        }
    };
    let readonly = match args.get(1) {
        Some(Value::Object(o)) => matches!(rt.object_get(*o, "readOnly"), Value::Boolean(true)),
        _ => false,
    };
    let defensive = match args.get(1) {
        Some(Value::Object(o)) => match rt.object_get(*o, "defensive") {
            Value::Undefined => defensive_default,
            Value::Boolean(value) => value,
            _ => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"options.defensive\" argument must be a boolean.",
                ))
            }
        },
        _ => defensive_default,
    };
    let db = if filename.is_empty() || filename == ":memory:" {
        Database::open_memory()
    } else {
        Database::open_file(&filename).map_err(rt_err)?
    };
    Ok(DBS.with(|v| {
        let mut dbs = v.borrow_mut();
        dbs.push(Some(db));
        let id = dbs.len() - 1;
        RO.with(|r| {
            let mut ro = r.borrow_mut();
            while ro.len() <= id {
                ro.push(false);
            }
            ro[id] = readonly;
        });
        DEFENSIVE.with(|d| {
            let mut defensive_modes = d.borrow_mut();
            while defensive_modes.len() <= id {
                defensive_modes.push(defensive_default);
            }
            defensive_modes[id] = defensive;
        });
        DB_LOCATIONS.with(|locations| {
            let mut locations = locations.borrow_mut();
            while locations.len() <= id {
                locations.push(String::new());
            }
            locations[id] = filename;
        });
        DB_LIMITS.with(|limits| {
            let mut limits = limits.borrow_mut();
            while limits.len() <= id {
                limits.push(None);
            }
            limits[id] = None;
        });
        id
    }))
}

fn node_sqlite_limit_value(db: &Database, name: &str) -> usize {
    let limits = db.limits();
    match name {
        "length" => limits.length,
        "sqlLength" => limits.sql_length,
        "column" => limits.column,
        "exprDepth" => limits.expr_depth,
        "compoundSelect" => limits.compound_select,
        "vdbeOp" => limits.vdbe_op,
        "functionArg" => limits.function_arg,
        "attach" => limits.attach,
        "likePatternLength" => limits.like_pattern_length,
        "variableNumber" => limits.variable_number,
        "triggerDepth" => limits.trigger_depth,
        _ => 0,
    }
}

fn restore_node_sqlite_limits(
    db: &mut Database,
    limits: &ConnectionLimits,
) -> Result<(), RuntimeError> {
    for (name, value) in [
        ("length", limits.length),
        ("sqlLength", limits.sql_length),
        ("column", limits.column),
        ("exprDepth", limits.expr_depth),
        ("compoundSelect", limits.compound_select),
        ("vdbeOp", limits.vdbe_op),
        ("functionArg", limits.function_arg),
        ("attach", limits.attach),
        ("likePatternLength", limits.like_pattern_length),
        ("variableNumber", limits.variable_number),
        ("triggerDepth", limits.trigger_depth),
    ] {
        db.set_limit(name, value).map_err(rt_err)?;
    }
    Ok(())
}

fn node_sqlite_limits_object(rt: &mut Runtime, db_object: ObjectRef) -> Value {
    let limits = new_object(rt);
    rt.set_engine_sentinel(limits, LIMITS_DBOBJ_SLOT, Value::Object(db_object));
    for name in NODE_SQLITE_LIMIT_NAMES {
        let getter_name = name;
        let getter = make_callable(rt, &format!("get {name}"), move |rt, _| {
            let limits_object = self_obj(rt)?;
            let db_object = match rt.object_get(limits_object, LIMITS_DBOBJ_SLOT) {
                Value::Object(db) => db,
                _ => return Err(rt_err("limits missing database".into())),
            };
            if !matches!(rt.object_get(db_object, "isOpen"), Value::Boolean(true)) {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "Error",
                    "ERR_INVALID_STATE",
                    "database is not open",
                ));
            }
            let id = db_id(rt, db_object)?;
            let value = DBS.with(|dbs| {
                dbs.borrow()
                    .get(id)
                    .and_then(|db| db.as_ref())
                    .map(|db| node_sqlite_limit_value(db, getter_name))
                    .ok_or_else(|| rt_err("database is closed".into()))
            })?;
            Ok(Value::Number(value as f64))
        });
        let setter_name = name;
        let setter = make_callable(rt, &format!("set {name}"), move |rt, args| {
            let limits_object = self_obj(rt)?;
            let db_object = match rt.object_get(limits_object, LIMITS_DBOBJ_SLOT) {
                Value::Object(db) => db,
                _ => return Err(rt_err("limits missing database".into())),
            };
            if !matches!(rt.object_get(db_object, "isOpen"), Value::Boolean(true)) {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "Error",
                    "ERR_INVALID_STATE",
                    "database is not open",
                ));
            }
            let value = args.first().cloned().unwrap_or(Value::Undefined);
            let reset = matches!(value, Value::Number(number) if number == f64::INFINITY);
            let value = match value {
                Value::Number(number)
                    if number.is_finite() && number.fract() == 0.0 && number >= 0.0 =>
                {
                    number as usize
                }
                Value::Number(number) if number.is_finite() && number < 0.0 => {
                    return Err(crate::node_stubs::node_code_error(
                        rt,
                        "RangeError",
                        "ERR_OUT_OF_RANGE",
                        "Limit value must be non-negative",
                    ))
                }
                _ if reset => 0,
                _ => {
                    return Err(crate::node_stubs::node_code_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        "Limit value must be a non-negative integer or Infinity",
                    ))
                }
            };
            let id = db_id(rt, db_object)?;
            DBS.with(|dbs| {
                let mut dbs = dbs.borrow_mut();
                let db = dbs
                    .get_mut(id)
                    .and_then(|db| db.as_mut())
                    .ok_or_else(|| rt_err("database is closed".into()))?;
                if reset {
                    db.reset_limit(setter_name).map_err(rt_err)
                } else {
                    db.set_limit(setter_name, value).map_err(rt_err)
                }
            })?;
            Ok(Value::Undefined)
        });
        rt.obj_mut(limits).dict_mut().insert(
            PropertyKey::String(name.into()),
            PropertyDescriptor {
                value: Value::Undefined,
                writable: false,
                enumerable: true,
                configurable: true,
                getter: Some(Value::Object(getter)),
                setter: Some(Value::Object(setter)),
            },
        );
    }
    Value::Object(limits)
}

fn validate_node_database_sync_args(rt: &mut Runtime, args: &[Value]) -> Result<(), RuntimeError> {
    let invalid_type = |rt: &mut Runtime, message: &str| {
        crate::node_stubs::node_code_error(rt, "TypeError", "ERR_INVALID_ARG_TYPE", message)
    };
    let valid_path = match args.first() {
        Some(Value::String(path)) => !path.as_str().contains('\0'),
        Some(Value::Object(path)) if rt.obj(*path).is_buffer => rt
            .typed_array_view_bytes(*path)
            .is_some_and(|bytes| !bytes.contains(&0)),
        Some(Value::Object(path)) => ["__url_href__", "href"].into_iter().any(|slot| {
            matches!(rt.object_get(*path, slot), Value::String(ref href)
                if href.as_str().starts_with("file:") && !href.as_str().contains('\0'))
        }),
        _ => false,
    };
    if !valid_path {
        return Err(invalid_type(
            rt,
            "The \"path\" argument must be a string, Uint8Array, or URL without null bytes.",
        ));
    }
    let Some(options) = args.get(1) else {
        return Ok(());
    };
    let Value::Object(options) = options else {
        return Err(invalid_type(
            rt,
            "The \"options\" argument must be an object.",
        ));
    };
    let limits = rt.object_get(*options, "limits");
    if !matches!(limits, Value::Undefined | Value::Object(_)) {
        return Err(invalid_type(
            rt,
            "The \"options.limits\" argument must be an object.",
        ));
    }
    if let Value::Object(limits) = limits {
        for name in NODE_SQLITE_LIMIT_NAMES {
            match rt.object_get(limits, name) {
                Value::Undefined => {}
                Value::Number(value)
                    if value.is_finite() && value.fract() == 0.0 && value >= 0.0 => {}
                Value::Number(value) if value.is_finite() && value < 0.0 => {
                    return Err(crate::node_stubs::node_code_error(
                        rt,
                        "RangeError",
                        "ERR_OUT_OF_RANGE",
                        &format!("The \"options.limits.{name}\" argument must be non-negative."),
                    ))
                }
                _ => {
                    return Err(invalid_type(
                        rt,
                        &format!("The \"options.limits.{name}\" argument must be an integer."),
                    ))
                }
            }
        }
    }
    for (name, message) in [
        ("open", "The \"options.open\" argument must be a boolean."),
        (
            "readOnly",
            "The \"options.readOnly\" argument must be a boolean.",
        ),
        (
            "enableForeignKeyConstraints",
            "The \"options.enableForeignKeyConstraints\" argument must be a boolean.",
        ),
        (
            "enableDoubleQuotedStringLiterals",
            "The \"options.enableDoubleQuotedStringLiterals\" argument must be a boolean.",
        ),
        (
            "readBigInts",
            "The \"options.readBigInts\" argument must be a boolean.",
        ),
        (
            "returnArrays",
            "The \"options.returnArrays\" argument must be a boolean.",
        ),
        (
            "allowBareNamedParameters",
            "The \"options.allowBareNamedParameters\" argument must be a boolean.",
        ),
        (
            "allowUnknownNamedParameters",
            "The \"options.allowUnknownNamedParameters\" argument must be a boolean.",
        ),
    ] {
        let value = rt.object_get(*options, name);
        if !matches!(value, Value::Undefined | Value::Boolean(_)) {
            return Err(invalid_type(rt, message));
        }
    }
    let timeout = rt.object_get(*options, "timeout");
    let valid_timeout = match timeout {
        Value::Undefined => true,
        Value::Number(value) => value.is_finite() && value.fract() == 0.0,
        _ => false,
    };
    if !valid_timeout {
        return Err(invalid_type(
            rt,
            "The \"options.timeout\" argument must be an integer.",
        ));
    }
    Ok(())
}

fn build_cruft_db(rt: &mut Runtime, id: usize) -> Value {
    let db = new_object(rt);
    rt.set_engine_sentinel(db, DB_ID_SLOT, Value::Number(id as f64));

    register_method(rt, db, "query", |rt, args| {
        let this = self_id(rt)?;
        let sql = arg_sql(args)?;
        let b = bindings_from_args(rt, if args.len() > 1 { &args[1..] } else { &[] }, false)?;
        match run_on_db(rt, this, &sql, &b)? {
            Outcome::Rows { columns, rows } => {
                Ok(rows_as_objects(rt, &columns, &rows, false, None, false))
            }
            Outcome::Mutation { .. } => Ok(rows_as_objects(rt, &[], &[], false, None, false)),
        }
    });

    register_method(rt, db, "run", |rt, args| {
        let this = self_id(rt)?;
        let sql = arg_sql(args)?;
        let b = bindings_from_args(rt, if args.len() > 1 { &args[1..] } else { &[] }, false)?;
        match run_on_db(rt, this, &sql, &b)? {
            Outcome::Mutation {
                changes,
                last_insert_rowid,
            } => Ok(run_result(rt, changes, last_insert_rowid)),
            Outcome::Rows { columns, rows } => {
                Ok(rows_as_objects(rt, &columns, &rows, false, None, false))
            }
        }
    });
    register_method(rt, db, "close", |rt, _a| {
        let this = self_id(rt)?;
        DBS.with(|v| {
            if let Some(slot) = v.borrow_mut().get_mut(this) {
                if let Some(db) = slot.as_ref() {
                    let _ = db.persist();
                }
                *slot = None;
            }
        });
        Ok(Value::Undefined)
    });
    Value::Object(db)
}

pub fn install(rt: &mut Runtime) {

    let bun_ns = new_object(rt);
    let ctor = make_callable(rt, "Database", |rt, args| {
        let id = open_new(rt, args, false)?;
        Ok(build_bun_db(rt, id, false))
    });

    let deser = make_callable(rt, "deserialize", |rt, args| {
        let bytes = match args.first() {
            Some(v @ Value::Object(_)) => match js_to_sql(rt, v, false, 1)? {
                SqlValue::Blob(b) => b,
                _ => return Err(rt_err("deserialize expects a Uint8Array".into())),
            },
            _ => return Err(rt_err("deserialize expects a Uint8Array".into())),
        };
        let db = Database::deserialize_bytes(&bytes).map_err(rt_err)?;
        let id = register_db(db);
        Ok(build_bun_db(rt, id, false))
    });
    rt.object_set(ctor, "deserialize".into(), Value::Object(deser));
    rt.object_set(bun_ns, "Database".into(), Value::Object(ctor));
    rt.object_set(bun_ns, "default".into(), Value::Object(ctor));
    rt.define_global_property("__bun_sqlite", Value::Object(bun_ns));

    let node_ns = new_object(rt);

    let db_sync_proto = new_object(rt);
    let db_sync = make_callable_rooted(rt, "DatabaseSync", vec![db_sync_proto], move |rt, args| {
        if rt.current_new_target.is_none() {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_CONSTRUCT_CALL_REQUIRED",
                "Cannot call constructor without `new`",
            ));
        }
        validate_node_database_sync_args(rt, args)?;
        let id = open_new(rt, args, true)?;
        mark_node_connection(id);

        let foreign_keys = !matches!(
            args.get(1),
            Some(Value::Object(options))
                if matches!(rt.object_get(*options, "enableForeignKeyConstraints"), Value::Boolean(false))
        );
        if foreign_keys {
            DBS.with(|dbs| {
                if let Some(Some(db)) = dbs.borrow_mut().get_mut(id) {
                    let _ = db.exec_script("PRAGMA foreign_keys = ON");
                }
            });
        }
        if let Some(Value::Object(options)) = args.get(1) {
            if let Value::Object(limits) = rt.object_get(*options, "limits") {
                DBS.with(|dbs| {
                    let mut dbs = dbs.borrow_mut();
                    let db = dbs
                        .get_mut(id)
                        .and_then(|db| db.as_mut())
                        .ok_or_else(|| rt_err("database is closed".into()))?;
                    for name in NODE_SQLITE_LIMIT_NAMES {
                        if let Value::Number(value) = rt.object_get(limits, name) {
                            db.set_limit(name, value as usize).map_err(rt_err)?;
                        }
                    }
                    Ok::<(), RuntimeError>(())
                })?;
            }
        }
        let db = build_bun_db(rt, id, true);
        if let Value::Object(object) = db {
            let (read_bigints, return_arrays) = match args.get(1) {
                Some(Value::Object(options)) => (
                    matches!(rt.object_get(*options, "readBigInts"), Value::Boolean(true)),
                    matches!(
                        rt.object_get(*options, "returnArrays"),
                        Value::Boolean(true)
                    ),
                ),
                _ => (false, false),
            };
            rt.set_engine_sentinel(object, SAFE_SLOT, Value::Boolean(read_bigints));
            rt.set_engine_sentinel(object, RETURN_ARRAYS_SLOT, Value::Boolean(return_arrays));
            rt.set_object_prototype_internal(object, Some(db_sync_proto));
            let limits = node_sqlite_limits_object(rt, object);
            rt.object_set(object, "limits".into(), limits);
            if let Ok(Value::Symbol(symbol)) =
                rt.symbol_for_via(&[Value::String(Rc::new(JsString::from("sqlite-type")))])
            {
                rt.obj_mut(object).dict_mut().insert(
                    PropertyKey::Symbol(symbol),
                    PropertyDescriptor {
                        value: Value::String(Rc::new(JsString::from("node:sqlite"))),
                        writable: false,
                        enumerable: false,
                        configurable: true,
                        getter: None,
                        setter: None,
                    },
                );
            }
            let starts_open = !matches!(
                args.get(1),
                Some(Value::Object(options)) if matches!(rt.object_get(*options, "open"), Value::Boolean(false))
            );
            if !starts_open {
                let close = rt.object_get(object, "close");
                rt.call_function(close, Value::Object(object), vec![])?;
            }
            Ok(Value::Object(object))
        } else {
            Ok(db)
        }
    });
    rt.object_set(db_sync_proto, "constructor".into(), Value::Object(db_sync));
    rt.object_set(db_sync, "prototype".into(), Value::Object(db_sync_proto));
    rt.object_set(node_ns, "DatabaseSync".into(), Value::Object(db_sync));

    rt.object_set(node_ns, "Database".into(), Value::Object(db_sync));
    let constants = new_object(rt);
    rt.object_set(
        constants,
        "SQLITE_CHANGESET_OMIT".into(),
        Value::Number(0.0),
    );
    rt.object_set(
        constants,
        "SQLITE_CHANGESET_REPLACE".into(),
        Value::Number(1.0),
    );
    rt.object_set(
        constants,
        "SQLITE_CHANGESET_ABORT".into(),
        Value::Number(2.0),
    );
    rt.object_set(constants, "SQLITE_OK".into(), Value::Number(0.0));
    rt.object_set(constants, "SQLITE_DENY".into(), Value::Number(1.0));
    rt.object_set(constants, "SQLITE_IGNORE".into(), Value::Number(2.0));
    rt.object_set(constants, "SQLITE_DELETE".into(), Value::Number(9.0));
    rt.object_set(constants, "SQLITE_INSERT".into(), Value::Number(18.0));
    rt.object_set(constants, "SQLITE_READ".into(), Value::Number(20.0));
    rt.object_set(constants, "SQLITE_SELECT".into(), Value::Number(21.0));
    rt.object_set(constants, "SQLITE_UPDATE".into(), Value::Number(23.0));
    rt.object_set(node_ns, "constants".into(), Value::Object(constants));

    let backup = make_callable_with_length(rt, "backup", 2, |rt, args| {
        let source_object = match args.first() {
            Some(Value::Object(object))
                if matches!(
                    rt.object_get(*object, NODE_ROW_MODE_SLOT),
                    Value::Boolean(true)
                ) =>
            {
                *object
            }
            _ => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"sourceDb\" argument must be an object.",
                ))
            }
        };
        let destination = node_sqlite_location(rt, args.get(1))?;
        let options = match args.get(2) {
            None | Some(Value::Undefined) => None,
            Some(Value::Object(options)) => Some(*options),
            _ => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"options\" argument must be an object.",
                ))
            }
        };
        let (source_name, rate, progress) = if let Some(options) = options {
            let source = match rt.object_get(options, "source") {
                Value::Undefined => "main".to_string(),
                Value::String(name) => name.as_str().to_string(),
                _ => {
                    return Err(crate::node_stubs::node_code_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        "The \"options.source\" argument must be a string.",
                    ))
                }
            };
            match rt.object_get(options, "target") {
                Value::Undefined | Value::String(_) => {}
                _ => {
                    return Err(crate::node_stubs::node_code_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        "The \"options.target\" argument must be a string.",
                    ))
                }
            }
            let rate = match rt.object_get(options, "rate") {
                Value::Undefined => 100usize,
                Value::Number(value)
                    if value.is_finite() && value.fract() == 0.0 && value > 0.0 =>
                {
                    value as usize
                }
                _ => {
                    return Err(crate::node_stubs::node_code_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        "The \"options.rate\" argument must be an integer.",
                    ))
                }
            };
            let progress = match rt.object_get(options, "progress") {
                Value::Undefined => Value::Undefined,
                value if rt.is_callable(&value) => value,
                _ => {
                    return Err(crate::node_stubs::node_code_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        "The \"options.progress\" argument must be a function.",
                    ))
                }
            };
            (source, rate, progress)
        } else {
            ("main".to_string(), 100usize, Value::Undefined)
        };
        let source_id = db_id(rt, source_object)?;
        let image = DBS
            .with(|dbs| {
                dbs.borrow()
                    .get(source_id)
                    .and_then(|slot| slot.as_ref())
                    .ok_or_else(|| "database is not open".to_string())
                    .and_then(|db| db.serialize_schema_bytes(&source_name))
            })
            .map_err(|message| {
                if message == "database is not open" {
                    crate::node_stubs::node_code_error(
                        rt,
                        "Error",
                        "ERR_INVALID_STATE",
                        "database is not open",
                    )
                } else {
                    rt_err(message)
                }
            })?;
        let pages = image.len().div_ceil(4096).max(1);
        let mut remaining = pages;
        while remaining > rate {
            remaining -= rate;
            if rt.is_callable(&progress) {
                let update = new_object(rt);
                rt.object_set(update, "totalPages".into(), Value::Number(pages as f64));
                rt.object_set(
                    update,
                    "remainingPages".into(),
                    Value::Number(remaining as f64),
                );
                rt.call_function(
                    progress.clone(),
                    Value::Undefined,
                    vec![Value::Object(update)],
                )?;
            }
        }

        if std::fs::metadata(&destination).is_ok_and(|metadata| metadata.permissions().readonly()) {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "Error",
                "ERR_SQLITE_ERROR",
                "attempt to write a readonly database",
            ));
        }
        std::fs::write(&destination, &image).map_err(|_| {
            crate::node_stubs::node_code_error(
                rt,
                "Error",
                "ERR_SQLITE_ERROR",
                "unable to open database file",
            )
        })?;
        let promise = new_promise(rt);
        resolve_promise(rt, promise, Value::Number(pages as f64));
        Ok(Value::Object(promise))
    });
    rt.object_set(node_ns, "backup".into(), Value::Object(backup));

    let stmt_sync = make_callable(rt, "StatementSync", |rt, _a| {
        Err(crate::node_stubs::node_code_error(
            rt,
            "Error",
            "ERR_ILLEGAL_CONSTRUCTOR",
            "Illegal constructor",
        ))
    });
    rt.object_set(node_ns, "StatementSync".into(), Value::Object(stmt_sync));
    rt.define_global_property("__node_sqlite", Value::Object(node_ns));

    let cruft_ns = new_object(rt);
    let open = make_callable(rt, "open", |rt, args| {
        let id = open_new(rt, args, false)?;
        Ok(build_cruft_db(rt, id))
    });
    rt.object_set(cruft_ns, "open".into(), Value::Object(open));
    rt.define_global_property("__cruft_sqlite", Value::Object(cruft_ns));
}
