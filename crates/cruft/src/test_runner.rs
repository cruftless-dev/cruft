
use rusty_js_runtime::Runtime;

const TEST_RUNNER_JS: &str = include_str!("test_runner.js");

pub fn install(rt: &mut Runtime) {

    let invalid_arg_type =
        crate::register::make_callable(rt, "__cruft_node_invalid_arg_type", |rt, args| {
            let name = args
                .first()
                .map(|v| {
                    rusty_js_runtime::abstract_ops::to_string(v)
                        .as_str()
                        .to_string()
                })
                .unwrap_or_default();
            let expected: Vec<String> = match args.get(1) {
                Some(rusty_js_runtime::Value::Object(list))
                    if matches!(
                        rt.object_get(*list, "length"),
                        rusty_js_runtime::Value::Number(_)
                    ) =>
                {
                    (0..rt.array_length(*list))
                        .map(|i| {
                            rusty_js_runtime::abstract_ops::to_string(
                                &rt.object_get(*list, &i.to_string()),
                            )
                            .as_str()
                            .to_string()
                        })
                        .collect()
                }
                Some(v) => vec![rusty_js_runtime::abstract_ops::to_string(v)
                    .as_str()
                    .to_string()],
                None => vec![],
            };
            let message =
                crate::node_stubs::node_invalid_arg_type_message(rt, &name, &expected, args.get(2));
            match rusty_js_runtime::intrinsics::make_error_instance(rt, "TypeError", &message) {
                Some(id) => {
                    rt.object_set(
                        id,
                        "code".into(),
                        rusty_js_runtime::Value::String(std::rc::Rc::new(
                            rusty_js_runtime::value::JsString::from("ERR_INVALID_ARG_TYPE"),
                        )),
                    );
                    Ok(rusty_js_runtime::Value::Object(id))
                }
                None => Err(rusty_js_runtime::RuntimeError::TypeError(message)),
            }
        });
    rt.define_global_property(
        "__cruft_node_invalid_arg_type",
        rusty_js_runtime::Value::Object(invalid_arg_type),
    );

    let out_of_range =
        crate::register::make_callable(rt, "__cruft_node_out_of_range", |rt, args| {
            let text = |v: Option<&rusty_js_runtime::Value>| {
                v.map(|v| {
                    rusty_js_runtime::abstract_ops::to_string(v)
                        .as_str()
                        .to_string()
                })
                .unwrap_or_default()
            };
            let name = text(args.first());
            let range = text(args.get(1));
            let value = args
                .get(2)
                .cloned()
                .unwrap_or(rusty_js_runtime::Value::Undefined);
            let message = format!(
                "The value of \"{name}\" is out of range. It must be {range}. Received {}",
                rusty_js_runtime::node_received::out_of_range_received(rt, &value)
            );
            match rusty_js_runtime::intrinsics::make_error_instance(rt, "RangeError", &message) {
                Some(id) => {
                    rt.object_set(
                        id,
                        "code".into(),
                        rusty_js_runtime::Value::String(std::rc::Rc::new(
                            rusty_js_runtime::value::JsString::from("ERR_OUT_OF_RANGE"),
                        )),
                    );
                    Ok(rusty_js_runtime::Value::Object(id))
                }
                None => Err(rusty_js_runtime::RuntimeError::RangeError(message)),
            }
        });
    rt.define_global_property(
        "__cruft_node_out_of_range",
        rusty_js_runtime::Value::Object(out_of_range),
    );
    if let Err(e) = rt.run_script(TEST_RUNNER_JS, "cruft:internal/test_runner.js") {
        eprintln!("[cruft] node:test install failed: {e:?}");
    }
}
