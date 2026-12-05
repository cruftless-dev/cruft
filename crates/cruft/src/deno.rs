
use rusty_js_runtime::interp::Runtime;
use rusty_js_runtime::value::JsString;
use rusty_js_runtime::Value;
use std::rc::Rc;

const DENO_PRELUDE: &str = include_str!("deno_prelude.js");

pub fn enabled() -> bool {
    !matches!(
        std::env::var("CRUFT_DENO_COMPAT").as_deref(),
        Ok("0") | Ok("false")
    )
}

pub fn install(rt: &mut Runtime) {

    if !enabled() {
        return;
    }
    let mode = std::env::var("CRUFT_CAPS_MODE").unwrap_or_else(|_| "compat".to_string());
    rt.define_global_property(
        "__cruft_caps_mode",
        Value::String(Rc::new(JsString::from(mode))),
    );

    if let Err(e) = rt.evaluate_module(DENO_PRELUDE, "cruft:internal/deno.js") {
        eprintln!("[cruft] Deno compat prelude failed: {e:?}");
    }
}
