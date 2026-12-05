use super::{Runtime, RuntimeError};
use crate::value::{InternalKind, ObjectRef, PropertyDescriptor, Value};

impl Runtime {
    pub(crate) fn annex_b_active_caller_for(&self, function: ObjectRef) -> Value {
        let Some(pos) = self
            .call_chain
            .iter()
            .rposition(|site| site.function == function)
        else {
            return Value::Null;
        };
        let Some(caller) = self.call_chain[..pos].iter().rev().next() else {
            return Value::Null;
        };
        if caller.proto.strict
            || (super::runtime_env::restricted_legacy_caller_enabled()
                && (caller.proto.is_async || caller.proto.is_generator))
        {
            Value::Null
        } else {
            Value::Object(caller.function)
        }
    }

    pub(crate) fn annex_b_active_arguments_for(&mut self, function: ObjectRef) -> Value {
        let Some(pos) = self
            .call_chain
            .iter()
            .rposition(|site| site.function == function)
        else {
            return Value::Null;
        };
        if let Some(arguments) = self.call_chain[pos].arguments_object {
            return Value::Object(arguments);
        }
        let Some(values) = self.call_chain[pos].legacy_arguments_values.clone() else {
            return Value::Null;
        };

        let mut arguments = crate::value::Object::new_ordinary();
        arguments.set_own_internal("length".into(), Value::Number(values.len() as f64));
        for (index, value) in values.into_iter().enumerate() {
            arguments.set_own(index.to_string(), value);
        }
        arguments.proto = self.realms[self.current_realm]
            .object_prototype
            .or(self.object_prototype);
        let arguments = self.alloc_object(arguments);
        self.call_chain[pos].arguments_object = Some(arguments);
        self.call_chain[pos].legacy_arguments_values = None;
        Value::Object(arguments)
    }

    pub(crate) fn install_annex_b_sloppy_function_accessors(&mut self, function: ObjectRef) {
        let caller_getter = {
            let f = crate::intrinsics::make_native("get caller", |rt, _args| {
                let Value::Object(function) = rt.current_this() else {
                    return Ok(Value::Null);
                };
                Ok(rt.annex_b_active_caller_for(function))
            });
            Value::Object(self.alloc_object(f))
        };
        let arguments_getter = {
            let f = crate::intrinsics::make_native("get arguments", |rt, _args| {
                let Value::Object(function) = rt.current_this() else {
                    return Ok(Value::Null);
                };
                Ok(rt.annex_b_active_arguments_for(function))
            });
            Value::Object(self.alloc_object(f))
        };
        for (name, getter) in [("caller", caller_getter), ("arguments", arguments_getter)] {
            self.obj_mut(function).dict_mut().insert(
                name.into(),
                PropertyDescriptor {
                    value: Value::Undefined,
                    writable: false,
                    enumerable: false,
                    configurable: true,
                    getter: Some(getter),
                    setter: None,
                },
            );
        }
    }

    pub(crate) fn is_annex_b_legacy_function_proto(
        proto: &rusty_js_bytecode::compiler::FunctionProto,
        is_arrow: bool,
    ) -> bool {
        !proto.strict
            && !is_arrow
            && !proto.is_generator
            && !proto.is_async
            && !proto.is_method
            && !proto.display_name.starts_with("get ")
            && !proto.display_name.starts_with("set ")
    }

    pub(crate) fn annex_b_function_proto_accessor(
        &mut self,
        function: ObjectRef,
        name: &str,
    ) -> Result<Value, RuntimeError> {
        let is_legacy = match &self.obj(function).internal_kind {
            InternalKind::Closure(c) => {
                Self::is_annex_b_legacy_function_proto(c.proto.as_ref(), c.is_arrow)
            }
            _ => false,
        };
        if !is_legacy {
            return Err(RuntimeError::TypeError(
                "'caller', 'callee', and 'arguments' properties may not be accessed on strict mode functions or the arguments objects for calls to them".into(),
            ));
        }
        match name {
            "caller" => Ok(self.annex_b_active_caller_for(function)),
            "arguments" => Ok(self.annex_b_active_arguments_for(function)),
            _ => Ok(Value::Undefined),
        }
    }
}
