
fn hx_str(s: &str) -> Value {
    Value::String(Rc::new(crate::value::JsString::from(s)))
}

unsafe fn hx_global_method(rt: &mut Runtime, global: &str, method: &str) -> (Value, Value) {

    let g = match rt.global_get(global) {
        Value::Undefined => rt.global_get_binding(global),
        v => v,
    };
    let f = match &g {
        Value::Object(id) => rt.object_get(*id, method),
        _ => Value::Undefined,
    };
    (g, f)
}

unsafe fn hx_call(
    env: &mut NapiEnv,
    global: &str,
    method: &str,
    args: Vec<Value>,
) -> Result<Value, napi_status> {
    if let Some(st) = env.teardown_status() {
        return Err(st);
    }
    let rt = &mut *env.rt;
    let (this, f) = hx_global_method(rt, global, method);
    match rt.call_function(f, this, args) {
        Ok(v) => Ok(v),
        Err(e) => Err(napi_coerce_threw(env, e)),
    }
}

unsafe fn hx_cstr(s: *const c_char, len: usize) -> String {
    if s.is_null() {
        return String::new();
    }
    if len == usize::MAX {
        CStr::from_ptr(s).to_string_lossy().into_owned()
    } else {
        String::from_utf8_lossy(std::slice::from_raw_parts(s as *const u8, len)).into_owned()
    }
}

unsafe fn hx_latin1(s: *const c_char, len: usize) -> String {
    if s.is_null() {
        return String::new();
    }
    let n = if len == usize::MAX { CStr::from_ptr(s).to_bytes().len() } else { len };
    std::slice::from_raw_parts(s as *const u8, n).iter().map(|&b| b as char).collect()
}

#[no_mangle]
pub unsafe extern "C" fn node_api_post_finalizer(
    env: napi_env,
    finalize_cb: Option<napi_finalize>,
    finalize_data: *mut c_void,
    finalize_hint: *mut c_void,
) -> napi_status {
    napi_record_status(env, node_api_post_finalizer__st(env, finalize_cb, finalize_data, finalize_hint))
}

unsafe fn node_api_post_finalizer__st(
    env: napi_env,
    finalize_cb: Option<napi_finalize>,
    finalize_data: *mut c_void,
    finalize_hint: *mut c_void,
) -> napi_status {
    let Some(cb) = finalize_cb else { return napi_invalid_arg };
    let env_ref = env_mut!(env);
    let rt = &mut *env_ref.rt;
    let env_s = SendPtr(env);
    let data_s = SendPtr(finalize_data);
    let hint_s = SendPtr(finalize_hint);
    let cb_s = SendFn(cb);
    rt.enqueue_host_completion(Box::new(move |_rt| {
        let (e, d, h, c) = (env_s, data_s, hint_s, cb_s);
        (c.0)(e.0, d.0, h.0);
    }));
    napi_ok
}

#[no_mangle]
pub unsafe extern "C" fn node_api_symbol_for(
    env: napi_env,
    utf8description: *const c_char,
    length: usize,
    result: *mut napi_value,
) -> napi_status {
    napi_record_status(env, node_api_symbol_for__st(env, utf8description, length, result))
}

unsafe fn node_api_symbol_for__st(
    env: napi_env,
    utf8description: *const c_char,
    length: usize,
    result: *mut napi_value,
) -> napi_status {
    check_arg!(result);
    if utf8description.is_null() && length != 0 {
        return napi_invalid_arg;
    }
    let env = owner_env_mut!(env, "node_api_symbol_for");
    let desc = hx_cstr(utf8description, length);
    match hx_call(env, "Symbol", "for", vec![hx_str(&desc)]) {
        Ok(v) => {
            *result = env.push_handle(v);
            napi_ok
        }
        Err(s) => s,
    }
}

#[no_mangle]
pub unsafe extern "C" fn node_api_create_property_key_utf8(
    env: napi_env,
    s: *const c_char,
    length: usize,
    result: *mut napi_value,
) -> napi_status {
    napi_record_status(env, node_api_create_property_key_utf8__st(env, s, length, result))
}

unsafe fn node_api_create_property_key_utf8__st(
    env: napi_env,
    s: *const c_char,
    length: usize,
    result: *mut napi_value,
) -> napi_status {
    check_arg!(result);
    let env = env_mut!(env);
    *result = env.push_handle(hx_str(&hx_cstr(s, length)));
    napi_ok
}

#[no_mangle]
pub unsafe extern "C" fn node_api_create_property_key_latin1(
    env: napi_env,
    s: *const c_char,
    length: usize,
    result: *mut napi_value,
) -> napi_status {
    napi_record_status(env, node_api_create_property_key_latin1__st(env, s, length, result))
}

unsafe fn node_api_create_property_key_latin1__st(
    env: napi_env,
    s: *const c_char,
    length: usize,
    result: *mut napi_value,
) -> napi_status {
    check_arg!(result);
    let env = env_mut!(env);
    *result = env.push_handle(hx_str(&hx_latin1(s, length)));
    napi_ok
}

#[no_mangle]
pub unsafe extern "C" fn node_api_create_property_key_utf16(
    env: napi_env,
    s: *const u16,
    length: usize,
    result: *mut napi_value,
) -> napi_status {
    napi_record_status(env, node_api_create_property_key_utf16__st(env, s, length, result))
}

unsafe fn node_api_create_property_key_utf16__st(
    env: napi_env,
    s: *const u16,
    length: usize,
    result: *mut napi_value,
) -> napi_status {
    napi_create_string_utf16__impl(env, s, length, result)
}

#[no_mangle]
pub unsafe extern "C" fn node_api_create_external_string_latin1(
    env: napi_env,
    s: *mut c_char,
    length: usize,
    finalize_callback: Option<napi_finalize>,
    finalize_hint: *mut c_void,
    result: *mut napi_value,
    copied: *mut bool,
) -> napi_status {
    if result.is_null() || s.is_null() {
        return napi_record_status(env, napi_invalid_arg);
    }
    let env_ref = env_mut!(env);
    *result = env_ref.push_handle(hx_str(&hx_latin1(s, length)));
    hx_external_string_release(env, s as *mut c_void, finalize_callback, finalize_hint, copied);
    napi_record_status(env, napi_ok)
}

#[no_mangle]
pub unsafe extern "C" fn node_api_create_external_string_utf16(
    env: napi_env,
    s: *mut u16,
    length: usize,
    finalize_callback: Option<napi_finalize>,
    finalize_hint: *mut c_void,
    result: *mut napi_value,
    copied: *mut bool,
) -> napi_status {
    if result.is_null() || s.is_null() {
        return napi_record_status(env, napi_invalid_arg);
    }
    let st = napi_create_string_utf16__impl(env, s, length, result);
    if st == napi_ok {
        hx_external_string_release(env, s as *mut c_void, finalize_callback, finalize_hint, copied);
    }
    napi_record_status(env, st)
}

unsafe fn hx_external_string_release(
    env: napi_env,
    data: *mut c_void,
    finalize_callback: Option<napi_finalize>,
    finalize_hint: *mut c_void,
    copied: *mut bool,
) {
    if !copied.is_null() {
        *copied = false;
    }
    if finalize_callback.is_some() {
        node_api_post_finalizer(env, finalize_callback, data, finalize_hint);
    }
}

#[no_mangle]
pub unsafe extern "C" fn node_api_create_syntax_error(
    env: napi_env,
    code: napi_value,
    msg: napi_value,
    result: *mut napi_value,
) -> napi_status {
    napi_record_status(env, node_api_create_syntax_error__st(env, code, msg, result))
}

unsafe fn node_api_create_syntax_error__st(
    env: napi_env,
    code: napi_value,
    msg: napi_value,
    result: *mut napi_value,
) -> napi_status {
    check_arg!(result);
    *result = make_error_obj(env, msg, code, "SyntaxError");
    napi_ok
}

#[no_mangle]
pub unsafe extern "C" fn node_api_throw_syntax_error(
    env: napi_env,
    code: *const c_char,
    msg: *const c_char,
) -> napi_status {
    napi_record_status(env, node_api_throw_syntax_error__st(env, code, msg))
}

unsafe fn node_api_throw_syntax_error__st(
    env: napi_env,
    code: *const c_char,
    msg: *const c_char,
) -> napi_status {
    let env = env_mut!(env);
    napi_throw_error_ctor__impl(env, code, msg, "SyntaxError")
}

#[no_mangle]
pub unsafe extern "C" fn node_api_set_prototype(
    env: napi_env,
    object: napi_value,
    value: napi_value,
) -> napi_status {
    napi_record_status(env, node_api_set_prototype__st(env, object, value))
}

unsafe fn node_api_set_prototype__st(
    env: napi_env,
    object: napi_value,
    value: napi_value,
) -> napi_status {
    let env = owner_env_mut!(env, "node_api_set_prototype");
    let (Some(o), Some(p)) = (env.get_handle(object).cloned(), env.get_handle(value).cloned()) else {
        return napi_invalid_arg;
    };
    if !matches!(o, Value::Object(_)) {
        return napi_object_expected;
    }
    match hx_call(env, "Object", "setPrototypeOf", vec![o, p]) {
        Ok(_) => napi_ok,
        Err(s) => s,
    }
}

#[no_mangle]
pub unsafe extern "C" fn node_api_create_object_with_properties(
    env: napi_env,
    prototype_or_null: napi_value,
    property_names: *const napi_value,
    property_values: *const napi_value,
    property_count: usize,
    result: *mut napi_value,
) -> napi_status {
    napi_record_status(env, node_api_create_object_with_properties__st(env, prototype_or_null, property_names, property_values, property_count, result))
}

unsafe fn node_api_create_object_with_properties__st(
    env: napi_env,
    prototype_or_null: napi_value,
    property_names: *const napi_value,
    property_values: *const napi_value,
    property_count: usize,
    result: *mut napi_value,
) -> napi_status {
    check_arg!(result);
    let env = owner_env_mut!(env, "node_api_create_object_with_properties");
    let proto = if prototype_or_null.is_null() {
        rt_object_prototype(&mut *env.rt)
    } else {
        match env.get_handle(prototype_or_null) {
            Some(v) => v.clone(),
            None => return napi_invalid_arg,
        }
    };
    let obj = match hx_call(env, "Object", "create", vec![proto]) {
        Ok(v) => v,
        Err(s) => return s,
    };
    let Value::Object(id) = obj else { return napi_generic_failure };
    for i in 0..property_count {
        let (Some(k), Some(v)) = (
            env.get_handle(*property_names.add(i)).cloned(),
            env.get_handle(*property_values.add(i)).cloned(),
        ) else {
            return napi_invalid_arg;
        };
        if let Err(s) = hx_call(env, "Reflect", "set", vec![Value::Object(id), k, v]) {
            return s;
        }
    }
    *result = env.push_handle(Value::Object(id));
    napi_ok
}

unsafe fn rt_object_prototype(rt: &mut Runtime) -> Value {
    match rt.global_get("Object") {
        Value::Object(c) => rt.object_get(c, "prototype"),
        _ => Value::Null,
    }
}

const HX_KEY_OWN_ONLY: i32 = 1;
const HX_KEY_WRITABLE: i32 = 1;
const HX_KEY_ENUMERABLE: i32 = 1 << 1;
const HX_KEY_CONFIGURABLE: i32 = 1 << 2;
const HX_KEY_SKIP_STRINGS: i32 = 1 << 3;
const HX_KEY_SKIP_SYMBOLS: i32 = 1 << 4;
const HX_KEY_NUMBERS_TO_STRINGS: i32 = 1;

#[no_mangle]
pub unsafe extern "C" fn napi_get_all_property_names(
    env: napi_env,
    object: napi_value,
    key_mode: i32,
    key_filter: i32,
    key_conversion: i32,
    result: *mut napi_value,
) -> napi_status {
    napi_record_status(env, napi_get_all_property_names__st(env, object, key_mode, key_filter, key_conversion, result))
}

unsafe fn napi_get_all_property_names__st(
    env: napi_env,
    object: napi_value,
    key_mode: i32,
    key_filter: i32,
    key_conversion: i32,
    result: *mut napi_value,
) -> napi_status {
    check_arg!(result);
    check_arg!(object);
    let env = owner_env_mut!(env, "napi_get_all_property_names");
    let Some(mut cur) = env.get_handle(object).cloned() else { return napi_invalid_arg };
    if !matches!(cur, Value::Object(_)) {
        return napi_object_expected;
    }
    let mut out: Vec<Value> = Vec::new();
    loop {
        let keys = match hx_call(env, "Reflect", "ownKeys", vec![cur.clone()]) {
            Ok(Value::Object(a)) => a,
            Ok(_) => return napi_generic_failure,
            Err(s) => return s,
        };
        let rt = &mut *env.rt;
        let n = match rt.object_get(keys, "length") {
            Value::Number(n) => n as usize,
            _ => 0,
        };
        for i in 0..n {
            let k = (*env.rt).object_get(keys, &i.to_string());
            let is_sym = matches!(k, Value::Symbol(_));
            if (is_sym && key_filter & HX_KEY_SKIP_SYMBOLS != 0)
                || (!is_sym && key_filter & HX_KEY_SKIP_STRINGS != 0)
            {
                continue;
            }
            let desc = match hx_call(env, "Reflect", "getOwnPropertyDescriptor", vec![cur.clone(), k.clone()]) {
                Ok(Value::Object(d)) => d,
                Ok(_) => continue,
                Err(s) => return s,
            };
            let rt = &mut *env.rt;
            let flag = |rt: &mut Runtime, name: &str| matches!(rt.object_get(desc, name), Value::Boolean(true));
            if key_filter & HX_KEY_ENUMERABLE != 0 && !flag(rt, "enumerable") {
                continue;
            }
            if key_filter & HX_KEY_CONFIGURABLE != 0 && !flag(rt, "configurable") {
                continue;
            }
            if key_filter & HX_KEY_WRITABLE != 0 && !flag(rt, "writable") {
                continue;
            }
            let k = match &k {
                Value::String(s) if key_conversion != HX_KEY_NUMBERS_TO_STRINGS => {
                    let st = s.as_str().to_string();
                    match st.parse::<u32>() {
                        Ok(idx) if idx.to_string() == st && idx != u32::MAX => Value::Number(idx as f64),
                        _ => k.clone(),
                    }
                }
                _ => k.clone(),
            };
            out.push(k);
        }
        if key_mode == HX_KEY_OWN_ONLY {
            break;
        }
        match hx_call(env, "Object", "getPrototypeOf", vec![cur.clone()]) {
            Ok(p @ Value::Object(_)) => cur = p,
            Ok(_) => break,
            Err(s) => return s,
        }
    }
    let rt = &mut *env.rt;
    let arr = rt.alloc_object(Object::new_array());
    for (i, k) in out.iter().enumerate() {
        rt.object_set(arr, i.to_string(), k.clone());
    }
    rt.object_set(arr, "length".into(), Value::Number(out.len() as f64));
    *result = env.push_handle(Value::Object(arr));
    napi_ok
}

#[no_mangle]
pub unsafe extern "C" fn napi_create_external_arraybuffer(
    env: napi_env,
    external_data: *mut c_void,
    byte_length: usize,
    finalize_cb: Option<napi_finalize>,
    finalize_hint: *mut c_void,
    result: *mut napi_value,
) -> napi_status {
    napi_record_status(env, napi_create_external_arraybuffer__st(env, external_data, byte_length, finalize_cb, finalize_hint, result))
}

unsafe fn napi_create_external_arraybuffer__st(
    env: napi_env,
    external_data: *mut c_void,
    byte_length: usize,
    finalize_cb: Option<napi_finalize>,
    finalize_hint: *mut c_void,
    result: *mut napi_value,
) -> napi_status {
    check_arg!(result);
    let mut data: *mut c_void = std::ptr::null_mut();
    let st = napi_create_arraybuffer__impl(env, byte_length, &mut data, result);
    if st != napi_ok {
        return st;
    }
    if !external_data.is_null() && byte_length > 0 && !data.is_null() {
        std::ptr::copy_nonoverlapping(external_data as *const u8, data as *mut u8, byte_length);
    }
    if external_data.is_null() {

        if let (Some(e), Some(Value::Object(id))) = (env.as_mut(), (*env).get_handle(*result).cloned()) {
            let _ = (&mut *e.rt).detach_array_buffer(id);
        }
    }
    if let Some(cb) = finalize_cb {

        if let (Some(e), Some(Value::Object(id))) = (env.as_mut(), (*env).get_handle(*result).cloned()) {
            napi_attach_finalizer(e, id, external_data, cb as *mut c_void, finalize_hint);

            if let Some(rec) = (&mut *e.rt).array_buffers.get_mut(&id) {
                rec.untransferable = true;
            }
        }
    }
    napi_ok
}

#[no_mangle]
pub unsafe extern "C" fn napi_is_detached_arraybuffer(
    env: napi_env,
    value: napi_value,
    result: *mut bool,
) -> napi_status {
    napi_record_status(env, napi_is_detached_arraybuffer__st(env, value, result))
}

unsafe fn napi_is_detached_arraybuffer__st(
    env: napi_env,
    value: napi_value,
    result: *mut bool,
) -> napi_status {
    check_arg!(result);
    let env = owner_env_mut!(env, "napi_is_detached_arraybuffer");
    *result = match env.get_handle(value) {
        Some(Value::Object(id)) => (*env.rt).array_buffers.get(id).is_some_and(|b| b.detached),
        _ => false,
    };
    napi_ok
}

#[no_mangle]
pub unsafe extern "C" fn napi_get_dataview_info(
    env: napi_env,
    dataview: napi_value,
    byte_length: *mut usize,
    data: *mut *mut c_void,
    arraybuffer: *mut napi_value,
    byte_offset: *mut usize,
) -> napi_status {
    napi_record_status(env, napi_get_dataview_info__st(env, dataview, byte_length, data, arraybuffer, byte_offset))
}

unsafe fn napi_get_dataview_info__st(
    env: napi_env,
    dataview: napi_value,
    byte_length: *mut usize,
    data: *mut *mut c_void,
    arraybuffer: *mut napi_value,
    byte_offset: *mut usize,
) -> napi_status {
    let env = owner_env_mut!(env, "napi_get_dataview_info");
    let id = match env.get_handle(dataview) {
        Some(Value::Object(id)) => *id,
        _ => return napi_invalid_arg,
    };
    let rt = &mut *env.rt;
    let Some(view) = rt.typed_array_views.get(&id).filter(|v| &*v.element_kind == "DataView") else {
        return napi_invalid_arg;
    };
    let (buf_id, off, fixed) = (view.buffer, view.byte_offset, view.fixed_length);
    let (len, ptr) = match rt.array_buffers.get_mut(&buf_id) {
        Some(b) => {
            let total = b.byte_length;
            let len = fixed.unwrap_or(total.saturating_sub(off));
            let ptr = if b.detached || off > b.data.len() || b.shared.is_some() {
                match &b.shared {
                    Some(s) if !b.detached => s.lock().map(|mut v| v.as_mut_ptr().add(off) as *mut c_void).unwrap_or(std::ptr::null_mut()),
                    _ => std::ptr::null_mut(),
                }
            } else {
                b.data.as_mut_ptr().add(off) as *mut c_void
            };
            (len, ptr)
        }
        None => (0, std::ptr::null_mut()),
    };
    if !byte_length.is_null() {
        *byte_length = len;
    }
    if !data.is_null() {
        *data = ptr;
    }
    if !byte_offset.is_null() {
        *byte_offset = off;
    }
    if !arraybuffer.is_null() {
        *arraybuffer = env.push_handle(Value::Object(buf_id));
    }
    napi_ok
}

#[no_mangle]
pub unsafe extern "C" fn node_api_is_sharedarraybuffer(
    env: napi_env,
    value: napi_value,
    result: *mut bool,
) -> napi_status {
    napi_record_status(env, node_api_is_sharedarraybuffer__st(env, value, result))
}

unsafe fn node_api_is_sharedarraybuffer__st(
    env: napi_env,
    value: napi_value,
    result: *mut bool,
) -> napi_status {
    check_arg!(result);
    let env = owner_env_mut!(env, "node_api_is_sharedarraybuffer");
    *result = match env.get_handle(value) {
        Some(Value::Object(id)) => (*env.rt).array_buffers.get(id).is_some_and(|b| b.shared.is_some()),
        _ => false,
    };
    napi_ok
}

#[no_mangle]
pub unsafe extern "C" fn node_api_create_sharedarraybuffer(
    env: napi_env,
    byte_length: usize,
    data: *mut *mut c_void,
    result: *mut napi_value,
) -> napi_status {
    napi_record_status(env, node_api_create_sharedarraybuffer__st(env, byte_length, data, result))
}

unsafe fn node_api_create_sharedarraybuffer__st(
    env: napi_env,
    byte_length: usize,
    data: *mut *mut c_void,
    result: *mut napi_value,
) -> napi_status {
    check_arg!(result);
    let env = owner_env_mut!(env, "node_api_create_sharedarraybuffer");
    let rt = &mut *env.rt;
    let ctor = rt.global_get("SharedArrayBuffer");
    let v = match rt.construct(ctor, vec![Value::Number(byte_length as f64)]) {
        Ok(v) => v,
        Err(crate::RuntimeError::Thrown(e)) => {
            env.pending_exception = Some(e);
            return napi_pending_exception;
        }
        Err(_) => return napi_generic_failure,
    };
    let Value::Object(id) = v else { return napi_generic_failure };
    if !data.is_null() {
        *data = match rt.array_buffers.get(&id).and_then(|b| b.shared.clone()) {
            Some(s) => s.lock().map(|mut b| b.as_mut_ptr() as *mut c_void).unwrap_or(std::ptr::null_mut()),
            None => std::ptr::null_mut(),
        };
    }
    *result = env.push_handle(v);
    napi_ok
}

#[no_mangle]
pub unsafe extern "C" fn node_api_create_external_sharedarraybuffer(
    env: napi_env,
    external_data: *mut c_void,
    byte_length: usize,
    finalize_cb: Option<napi_finalize>,
    finalize_hint: *mut c_void,
    result: *mut napi_value,
) -> napi_status {
    napi_record_status(env, node_api_create_external_sharedarraybuffer__st(env, external_data, byte_length, finalize_cb, finalize_hint, result))
}

unsafe fn node_api_create_external_sharedarraybuffer__st(
    env: napi_env,
    external_data: *mut c_void,
    byte_length: usize,
    finalize_cb: Option<napi_finalize>,
    finalize_hint: *mut c_void,
    result: *mut napi_value,
) -> napi_status {
    let mut data: *mut c_void = std::ptr::null_mut();
    let st = node_api_create_sharedarraybuffer(env, byte_length, &mut data, result);
    if st != napi_ok {
        return st;
    }
    if !external_data.is_null() && byte_length > 0 && !data.is_null() {
        std::ptr::copy_nonoverlapping(external_data as *const u8, data as *mut u8, byte_length);
    }
    if let Some(cb) = finalize_cb {

        if let (Some(e), Some(Value::Object(id))) = (env.as_mut(), (*env).get_handle(*result).cloned()) {
            napi_attach_finalizer(e, id, external_data, cb as *mut c_void, finalize_hint);

            if let Some(rec) = (&mut *e.rt).array_buffers.get_mut(&id) {
                rec.untransferable = true;
            }
        }
    }
    napi_ok
}

#[no_mangle]
pub unsafe extern "C" fn node_api_create_buffer_from_arraybuffer(
    env: napi_env,
    arraybuffer: napi_value,
    byte_offset: usize,
    byte_length: usize,
    result: *mut napi_value,
) -> napi_status {
    napi_record_status(env, node_api_create_buffer_from_arraybuffer__st(env, arraybuffer, byte_offset, byte_length, result))
}

unsafe fn node_api_create_buffer_from_arraybuffer__st(
    env: napi_env,
    arraybuffer: napi_value,
    byte_offset: usize,
    byte_length: usize,
    result: *mut napi_value,
) -> napi_status {
    check_arg!(result);
    let env = owner_env_mut!(env, "node_api_create_buffer_from_arraybuffer");
    let Some(ab) = env.get_handle(arraybuffer).cloned() else { return napi_invalid_arg };
    let total = match &ab {
        Value::Object(id) => match (*env.rt).array_buffers.get(id) {
            Some(b) => b.byte_length,
            None => return napi_arraybuffer_expected_status(),
        },
        _ => return napi_arraybuffer_expected_status(),
    };
    if byte_offset.checked_add(byte_length).is_none_or(|end| end > total) {
        return hx_throw_range(env, "The byte offset + length is out of range");
    }
    match hx_call(
        env,
        "Buffer",
        "from",
        vec![ab, Value::Number(byte_offset as f64), Value::Number(byte_length as f64)],
    ) {
        Ok(v) => {
            *result = env.push_handle(v);
            napi_ok
        }
        Err(s) => s,
    }
}

fn napi_arraybuffer_expected_status() -> napi_status {
    19
}

unsafe fn hx_throw_range(env: &mut NapiEnv, msg: &str) -> napi_status {
    let rt = &mut *env.rt;
    let ctor = rt.global_get("RangeError");
    let e = rt.construct(ctor, vec![hx_str(msg)]).unwrap_or_else(|_| hx_str(msg));
    env.pending_exception = Some(e);
    napi_pending_exception
}

#[no_mangle]
pub unsafe extern "C" fn node_api_get_module_file_name(
    env: napi_env,
    result: *mut *const c_char,
) -> napi_status {
    napi_record_status(env, node_api_get_module_file_name__st(env, result))
}

unsafe fn node_api_get_module_file_name__st(
    env: napi_env,
    result: *mut *const c_char,
) -> napi_status {
    check_arg!(result);
    let env = env_mut!(env);
    *result = env.module_file_name.as_ptr();
    napi_ok
}

pub type napi_async_cleanup_hook =
    unsafe extern "C" fn(handle: *mut c_void, data: *mut c_void);

pub struct NapiAsyncCleanupHandle {
    hook: napi_async_cleanup_hook,
    arg: *mut c_void,
    removed: bool,
}

#[no_mangle]
pub unsafe extern "C" fn napi_add_async_cleanup_hook(
    env: napi_env,
    hook: Option<napi_async_cleanup_hook>,
    arg: *mut c_void,
    remove_handle: *mut *mut NapiAsyncCleanupHandle,
) -> napi_status {
    let Some(hook) = hook else { return napi_invalid_arg };
    let env = env_mut!(env);
    let handle = Box::into_raw(Box::new(NapiAsyncCleanupHandle { hook, arg, removed: false }));
    if !remove_handle.is_null() {
        *remove_handle = handle;
    }

    let _ = (env, handle);
    napi_ok
}

#[no_mangle]
pub unsafe extern "C" fn napi_remove_async_cleanup_hook(
    remove_handle: *mut NapiAsyncCleanupHandle,
) -> napi_status {
    if remove_handle.is_null() {
        return napi_invalid_arg;
    }
    (*remove_handle).removed = true;
    napi_ok
}

#[cfg(unix)]
#[no_mangle]
pub unsafe extern "C" fn uv_thread_create(
    tid: *mut libc_pthread_t,
    entry: Option<unsafe extern "C" fn(arg: *mut c_void)>,
    arg: *mut c_void,
) -> i32 {
    let Some(entry) = entry else { return -22 };
    let e = SendFn(entry);
    let a = SendPtr(arg);
    let h = std::thread::Builder::new().spawn(move || {
        let (e, a) = (e, a);
        (e.0)(a.0);
    });
    match h {
        Ok(h) => {
            use std::os::unix::thread::JoinHandleExt;
            let pt = h.into_pthread_t();
            if !tid.is_null() {
                *tid = pt as libc_pthread_t;
            }
            0
        }
        Err(_) => -11,
    }
}

#[cfg(unix)]
#[allow(non_camel_case_types)]
pub type libc_pthread_t = std::os::raw::c_ulong;

#[cfg(unix)]
extern "C" {
    fn pthread_join(thread: libc_pthread_t, retval: *mut *mut c_void) -> i32;
}

#[cfg(unix)]
#[no_mangle]
pub unsafe extern "C" fn uv_thread_join(tid: *mut libc_pthread_t) -> i32 {
    if tid.is_null() {
        return -22;
    }
    -pthread_join(*tid, std::ptr::null_mut())
}

#[no_mangle]
pub extern "C" fn uv_sleep(msec: u32) {
    std::thread::sleep(std::time::Duration::from_millis(msec as u64));
}

#[no_mangle]
pub extern "C" fn uv_hrtime() -> u64 {
    use std::sync::OnceLock;
    static T0: OnceLock<std::time::Instant> = OnceLock::new();
    T0.get_or_init(std::time::Instant::now).elapsed().as_nanos() as u64
}

struct UvQueueTarget {
    inbox: std::sync::Arc<std::sync::Mutex<std::collections::VecDeque<crate::interp::HostCompletionJob>>>,
    keepalive: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    wake: crate::agent_scheduler::AgentWakeHandle,
}

static UV_QUEUE_TARGET: std::sync::Mutex<Option<UvQueueTarget>> = std::sync::Mutex::new(None);

pub(crate) fn uv_record_queue_target(rt: &Runtime) {
    if let Ok(mut t) = UV_QUEUE_TARGET.lock() {
        if t.is_none() {
            *t = Some(UvQueueTarget {
                inbox: rt.host_completion_inbox_handle(),
                keepalive: rt.napi_state.keepalive_handle(),
                wake: rt.agent_wake_handle(),
            });
        }
    }
}

pub type uv_work_cb = unsafe extern "C" fn(req: *mut c_void);
pub type uv_after_work_cb = unsafe extern "C" fn(req: *mut c_void, status: i32);

#[no_mangle]
pub unsafe extern "C" fn uv_queue_work(
    _loop_: *mut c_void,
    req: *mut c_void,
    work_cb: Option<uv_work_cb>,
    after_work_cb: Option<uv_after_work_cb>,
) -> i32 {
    let Some(work_cb) = work_cb else { return -22 };
    let (inbox, keepalive, wake) = match UV_QUEUE_TARGET.lock().ok().and_then(|t| {
        t.as_ref().map(|t| (t.inbox.clone(), t.keepalive.clone(), t.wake.clone()))
    }) {
        Some(x) => x,
        None => return -22,
    };
    keepalive.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let req_s = SendPtr(req);
    let work = SendFn(work_cb);
    let after = after_work_cb.map(SendFn);
    let spawned = std::thread::Builder::new().spawn(move || {
        let (req_s, work, after) = (req_s, work, after);
        {
            let _slot = uv_pool_acquire();
            (work.0)(req_s.0);
        }
        let ka = keepalive.clone();
        let job: crate::interp::HostCompletionJob = Box::new(move |_rt| {
            let (req_s, after) = (req_s, after);
            if let Some(after) = after {
                (after.0)(req_s.0, 0);
            }
            ka.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        });
        Runtime::enqueue_host_completion_to(&inbox, job);
        let (lock, cv) = &*wake;
        if let Ok(mut g) = lock.lock() {
            *g = g.wrapping_add(1);
            cv.notify_all();
        }
    });
    if spawned.is_err() {
        return -11;
    }
    0
}

static UV_POOL: (std::sync::Mutex<usize>, std::sync::Condvar) =
    (std::sync::Mutex::new(0), std::sync::Condvar::new());

fn uv_pool_size() -> usize {
    static SIZE: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *SIZE.get_or_init(|| {
        std::env::var("UV_THREADPOOL_SIZE")
            .ok()
            .and_then(|v| v.trim().parse::<usize>().ok())
            .filter(|n| *n > 0)
            .map(|n| n.min(1024))
            .unwrap_or(4)
    })
}

pub(crate) struct UvPoolSlot;

pub(crate) fn uv_pool_acquire() -> UvPoolSlot {
    let (lock, cv) = &UV_POOL;
    let mut busy = lock.lock().unwrap_or_else(|e| e.into_inner());
    while *busy >= uv_pool_size() {
        busy = cv.wait(busy).unwrap_or_else(|e| e.into_inner());
    }
    *busy += 1;
    UvPoolSlot
}

impl Drop for UvPoolSlot {
    fn drop(&mut self) {
        let (lock, cv) = &UV_POOL;
        let mut busy = lock.lock().unwrap_or_else(|e| e.into_inner());
        *busy = busy.saturating_sub(1);
        cv.notify_one();
    }
}
