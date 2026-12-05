
use crate::net::copy_emitter_methods_own;
use crate::register::{new_object, register_method};
use rusty_js_runtime::{Runtime, Value};

fn http_agent_prototype(rt: &mut Runtime) -> Option<rusty_js_runtime::ObjectRef> {
    let http = match rt.global_get_binding("http") {
        Value::Object(h) => h,
        _ => return None,
    };
    let agent = match rt.object_get(http, "Agent") {
        Value::Object(a) => a,
        _ => return None,
    };
    match rt.object_get(agent, "prototype") {
        Value::Object(p) => Some(p),
        _ => None,
    }
}

fn https_agent_get_name(rt: &mut Runtime, opts: Option<&Value>) -> String {
    let opts = match opts {
        Some(Value::Object(o)) => *o,
        _ => {

            return format!("localhost::{}", ":".repeat(20));
        }
    };
    let host = match rt.object_get(opts, "host") {
        Value::String(s) if !s.as_str().is_empty() => s.as_str().to_string(),
        _ => "localhost".to_string(),
    };
    let port = match rt.object_get(opts, "port") {
        Value::Number(n) => format!("{}", n as u64),
        Value::String(s) => s.as_str().to_string(),
        _ => String::new(),
    };
    let local = match rt.object_get(opts, "localAddress") {
        Value::String(s) => s.as_str().to_string(),
        _ => String::new(),
    };
    let mut name = format!("{host}:{port}:{local}");
    if let Value::Number(f) = rt.object_get(opts, "family") {
        let fam = f as i64;
        if fam == 4 || fam == 6 {
            name.push_str(&format!(":{fam}"));
        }
    }

    let str_field = |rt: &Runtime, key: &str| -> String {
        match rt.object_get(opts, key) {
            Value::String(s) if !s.as_str().is_empty() => s.as_str().to_string(),
            _ => String::new(),
        }
    };
    let crl_field = match rt.object_get(opts, "crl") {
        Value::String(s) => s.as_str().to_string(),
        Value::Object(values) => {
            let len = rt.array_length(values);
            (0..len)
                .map(|index| match rt.object_get(values, &index.to_string()) {
                    Value::String(s) => s.as_str().to_string(),
                    Value::Object(buffer) => {
                        let length = rt.array_length(buffer);
                        (0..length)
                            .filter_map(|i| match rt.object_get(buffer, &i.to_string()) {
                                Value::Number(byte) => Some(byte as u8),
                                _ => None,
                            })
                            .map(char::from)
                            .collect()
                    }
                    _ => String::new(),
                })
                .collect::<Vec<_>>()
                .join(",")
        }
        _ => String::new(),
    };
    let mut push = |v: String| {
        name.push(':');
        name.push_str(&v);
    };
    push(str_field(rt, "ca"));
    push(str_field(rt, "cert"));
    push(str_field(rt, "clientCertEngine"));
    push(str_field(rt, "ciphers"));
    push(str_field(rt, "key"));
    push(str_field(rt, "pfx"));

    push(match rt.object_get(opts, "rejectUnauthorized") {
        Value::Boolean(b) => b.to_string(),
        Value::Number(n) => format!("{n}"),
        _ => String::new(),
    });

    push(match rt.object_get(opts, "servername") {
        Value::String(s) if !s.as_str().is_empty() && s.as_str() != host => s.as_str().to_string(),
        _ => String::new(),
    });
    push(str_field(rt, "minVersion"));
    push(str_field(rt, "maxVersion"));
    push(str_field(rt, "secureProtocol"));
    push(crl_field);
    push(match rt.object_get(opts, "honorCipherOrder") {
        Value::Boolean(b) => b.to_string(),
        _ => String::new(),
    });
    push(str_field(rt, "ecdhCurve"));
    push(str_field(rt, "dhparam"));
    push(match rt.object_get(opts, "secureOptions") {
        Value::Number(n) => format!("{}", n as i64),
        _ => String::new(),
    });
    push(str_field(rt, "sessionIdContext"));
    push(match rt.object_get(opts, "sigalgs") {
        Value::String(s) if !s.as_str().is_empty() => format!("\"{}\"", s.as_str()),
        _ => String::new(),
    });
    push(str_field(rt, "privateKeyIdentifier"));
    push(str_field(rt, "privateKeyEngine"));
    name
}

fn install_https_agent_create_connection(rt: &mut Runtime, agent: rusty_js_runtime::ObjectRef) {
    register_method(rt, agent, "createConnection", |rt, args| {
        let agent = rt.current_this();

        let copy = |rt: &mut Runtime,
                    from: rusty_js_runtime::ObjectRef|
         -> Result<rusty_js_runtime::ObjectRef, rusty_js_runtime::RuntimeError> {
            let options = crate::register::new_object(rt);
            let object_keys = match rt.global_get("Object") {
                Value::Object(ctor) => rt.object_get(ctor, "keys"),
                _ => Value::Undefined,
            };
            let keys = if rt.is_callable(&object_keys) {
                rt.call_function(object_keys, Value::Undefined, vec![Value::Object(from)])?
            } else {
                Value::Undefined
            };
            if let Value::Object(keys) = keys {
                for index in 0..rt.array_length(keys) {
                    if let Value::String(key) = rt.object_get(keys, &index.to_string()) {
                        let value = rt.spec_get(&Value::Object(from), key.as_str())?;
                        rt.object_set(options, key.as_str().into(), value);
                    }
                }
            }
            Ok(options)
        };
        let options = match (args.first(), args.get(1), args.get(2)) {
            (Some(Value::Object(o)), _, _) if !rt.is_callable(&Value::Object(*o)) => *o,
            (_, Some(Value::Object(o)), _) if !rt.is_callable(&Value::Object(*o)) => copy(rt, *o)?,
            (_, _, Some(Value::Object(o))) if !rt.is_callable(&Value::Object(*o)) => copy(rt, *o)?,
            _ => crate::register::new_object(rt),
        };
        if let Some(Value::Number(port)) = args.first() {
            rt.object_set(options, "port".into(), Value::Number(*port));
        }
        if let Some(Value::String(host)) = args.get(1) {
            rt.object_set(options, "host".into(), Value::String(host.clone()));
        }
        let agent_key = rt.object_get(options, "_agentKey");
        if let (Value::Object(agent), false) =
            (agent.clone(), matches!(agent_key, Value::Undefined))
        {
            let get_session = rt.object_get(agent, "_getSession");
            if rt.is_callable(&get_session)
                && matches!(rt.object_get(options, "session"), Value::Undefined)
            {
                let session =
                    rt.call_function(get_session, Value::Object(agent), vec![agent_key.clone()])?;
                if !matches!(session, Value::Undefined | Value::Null) {
                    rt.object_set(options, "session".into(), session);
                }
            }
        }
        rt.materialize_lazy_host_module("tls");
        let connect = match rt.global_get("tls") {
            Value::Object(tls) => rt.object_get(tls, "connect"),
            _ => Value::Undefined,
        };
        if !rt.is_callable(&connect) {
            return Err(rusty_js_runtime::RuntimeError::TypeError(
                "tls.connect is not available".into(),
            ));
        }
        rt.call_function(connect, Value::Undefined, vec![Value::Object(options)])
    });

    let hook = rt.object_get(agent, "createConnection");
    rt.set_engine_sentinel(
        agent,
        crate::http::AGENT_DEFAULT_CREATE_CONNECTION_SLOT,
        hook,
    );
}

pub fn install(rt: &mut Runtime) {
    let tls_server_ready = match rt.global_get("tls") {
        Value::Object(tls) => matches!(rt.object_get(tls, "Server"), Value::Object(_)),
        _ => false,
    };
    if !tls_server_ready {
        crate::tls::install(rt);
    }
    let https = new_object(rt);
    let https_server_proto = {
        let pr = crate::register::new_object(rt);
        register_method(rt, https, "Server", move |rt, args| {
            crate::tls::do_create_https_server_with_proto(rt, args, Some(pr))
        });
        let c = match rt.object_get(https, "Server") {
            Value::Object(c) => c,
            _ => unreachable!("register_method must install https.Server"),
        };
        rt.object_set(pr, "constructor".into(), Value::Object(c));
        rt.object_set(c, "prototype".into(), Value::Object(pr));
        pr
    };

    register_method(rt, https, "request", |rt, args| {
        crate::http::client_request(rt, true, args)
    });
    register_method(rt, https, "get", |rt, args| {
        let req = crate::http::client_request(rt, true, args)?;
        if let Value::Object(id) = &req {

            let id = *id;
            rt.enqueue_microtask_rooted("https.get.end", vec![id], move |rt| {
                let end = rt.object_get(id, "end");
                if rt.is_callable(&end) {
                    rt.call_function(end, Value::Object(id), Vec::new())?;
                }
                Ok(())
            });
        }
        Ok(req)
    });
    register_method(rt, https, "createServer", move |rt, args| {
        crate::tls::do_create_https_server_with_proto(rt, args, Some(https_server_proto))
    });

    register_method(rt, https, "Agent", move |rt, args| {

        let called_without_new = rt.current_new_target.is_none();
        let id = if called_without_new {
            rt.alloc_object(rusty_js_runtime::Object::new_ordinary())
        } else {
            match rt.current_this() {
                Value::Object(this) => this,
                _ => rt.alloc_object(rusty_js_runtime::Object::new_ordinary()),
            }
        };
        if called_without_new {
            if let Value::Object(agent_ctor) = rt.object_get(https, "Agent") {
                if let Value::Object(agent_proto) = rt.object_get(agent_ctor, "prototype") {
                    rt.set_object_prototype_internal(id, Some(agent_proto));
                }
            }
        }
        if let Some(Value::Object(options)) = args.first() {
            if let Value::Number(value) = rt.object_get(*options, "maxTotalSockets") {
                if value.is_finite() && value < 1.0 {
                    return Err(rusty_js_runtime::RuntimeError::RangeError(format!(
                        "The value of \"maxTotalSockets\" is out of range. It must be >= 1. Received {}",
                        value
                    )));
                }
            }
            if let Value::String(value) = rt.object_get(*options, "scheduling") {
                if !matches!(value.as_str(), "fifo" | "lifo") {
                    return Err(rusty_js_runtime::RuntimeError::TypeError(format!(
                        "The argument 'scheduling' must be one of: 'fifo', 'lifo'. Received '{}'",
                        value.as_str()
                    )));
                }
            }
        }
        crate::http::http_agent_reflect_options(rt, id, args.first());
        copy_emitter_methods_own(rt, id);
        install_https_agent_create_connection(rt, id);
        rt.object_set(
            id,
            "protocol".into(),
            Value::String(std::rc::Rc::new(rusty_js_runtime::value::JsString::from(
                "https:",
            ))),
        );
        rt.object_set(id, "defaultPort".into(), Value::Number(443.0));
        let options = crate::register::new_object(rt);
        if let Some(Value::Object(source)) = args.first() {
            for key in rt.ordinary_own_enumerable_string_keys(*source) {
                rt.object_set(options, key.clone(), rt.object_get(*source, &key));
            }
        }
        rt.object_set(options, "defaultPort".into(), Value::Number(443.0));
        rt.object_set(
            options,
            "protocol".into(),
            Value::String(std::rc::Rc::new(rusty_js_runtime::value::JsString::from(
                "https:",
            ))),
        );
        rt.object_set(options, "noDelay".into(), Value::Boolean(true));
        rt.object_set(options, "path".into(), Value::Null);
        rt.object_set(id, "options".into(), Value::Object(options));
        let max_cached_sessions = match args.first() {
            Some(Value::Object(options)) => match rt.object_get(*options, "maxCachedSessions") {
                Value::Number(value) if value.is_finite() && value >= 0.0 => value.floor(),
                _ => 100.0,
            },
            _ => 100.0,
        };
        rt.object_set(
            id,
            "maxCachedSessions".into(),
            Value::Number(max_cached_sessions),
        );

        register_method(rt, id, "getName", |rt, args| {
            Ok(Value::String(std::rc::Rc::new(
                rusty_js_runtime::value::JsString::from(https_agent_get_name(rt, args.first())),
            )))
        });
        Ok(Value::Object(id))
    });

    if let Value::Object(agent) = rt.object_get(https, "Agent") {
        let parent = http_agent_prototype(rt).or_else(|| crate::net::ee_proto(rt));
        crate::register::make_subclassable(rt, agent, parent);
    }

    {

        let o = crate::register::new_object(rt);
        if let Value::Object(agent_ctor) = rt.object_get(https, "Agent") {
            if let Value::Object(agent_proto) = rt.object_get(agent_ctor, "prototype") {
                rt.set_object_prototype_internal(o, Some(agent_proto));
            }
        }

        crate::http::http_agent_reflect_options(rt, o, None);
        copy_emitter_methods_own(rt, o);
        rt.object_set(o, "keepAlive".into(), Value::Boolean(true));
        rt.object_set(o, "defaultPort".into(), Value::Number(443.0));
        rt.object_set(o, "maxCachedSessions".into(), Value::Number(100.0));
        rt.object_set(
            o,
            "protocol".into(),
            Value::String(std::rc::Rc::new(rusty_js_runtime::value::JsString::from(
                "https:",
            ))),
        );
        rt.object_set(https, "globalAgent".into(), Value::Object(o));
    }
    rt.define_global_property("https", Value::Object(https));
}
