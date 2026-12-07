use crate::interp::Runtime;
use crate::value::{InternalKind, Object, Value};

use super::RuntimeError;

impl Runtime {

    pub fn install_boundary_wrapper(
        &mut self,
        target: Value,
        policy_id: u32,
        validator: Value,
    ) -> Value {
        self.install_boundary_wrapper_in(target, policy_id, validator, None)
    }

    pub fn install_boundary_wrapper_trust_return_opt_out(
        &mut self,
        target: Value,
        policy_id: u32,
        validator: Value,
    ) -> Value {
        self.install_boundary_wrapper_with_mode(
            target,
            policy_id,
            validator,
            crate::value::BoundaryContinueMode::TrustWithOptOutRecorded,
            None,
        )
    }

    pub fn install_boundary_wrapper_in(
        &mut self,
        target: Value,
        policy_id: u32,
        validator: Value,
        installer_compartment: Option<crate::value::ObjectRef>,
    ) -> Value {
        self.install_boundary_wrapper_with_mode(
            target,
            policy_id,
            validator,
            Self::boundary_continue_mode_for_policy(policy_id),
            installer_compartment,
        )
    }

    pub fn install_boundary_wrapper_sanitize_in(
        &mut self,
        target: Value,
        policy_id: u32,
        validator: Value,
        installer_compartment: Option<crate::value::ObjectRef>,
        sanitize_arg_defaults: Vec<Option<Value>>,
        sanitize_return_default: Option<Value>,
    ) -> Value {
        self.install_boundary_wrapper_with_mode_and_defaults(
            target,
            policy_id,
            validator,
            crate::value::BoundaryContinueMode::Sanitize,
            installer_compartment,
            sanitize_arg_defaults,
            sanitize_return_default,
        )
    }

    fn install_boundary_wrapper_with_mode(
        &mut self,
        target: Value,
        policy_id: u32,
        validator: Value,
        continue_mode: crate::value::BoundaryContinueMode,
        installer_compartment: Option<crate::value::ObjectRef>,
    ) -> Value {
        self.install_boundary_wrapper_with_mode_and_defaults(
            target,
            policy_id,
            validator,
            continue_mode,
            installer_compartment,
            Vec::new(),
            None,
        )
    }

    fn install_boundary_wrapper_with_mode_and_defaults(
        &mut self,
        target: Value,
        policy_id: u32,
        validator: Value,
        continue_mode: crate::value::BoundaryContinueMode,
        installer_compartment: Option<crate::value::ObjectRef>,
        sanitize_arg_defaults: Vec<Option<Value>>,
        sanitize_return_default: Option<Value>,
    ) -> Value {
        let mut o = Object::new_ordinary();
        o.internal_kind =
            InternalKind::BoundaryWrapper(Box::new(crate::value::BoundaryWrapperInternals {
                target,
                policy_id,
                continue_mode,
                validator,
                sanitize_arg_defaults,
                sanitize_return_default,
                installer_compartment,
            }));
        Value::Object(self.alloc_object(o))
    }

    fn boundary_continue_mode_for_policy(policy_id: u32) -> crate::value::BoundaryContinueMode {
        match policy_id {
            0 => crate::value::BoundaryContinueMode::PropagateAsUnknown,
            2 => crate::value::BoundaryContinueMode::Sanitize,
            _ => crate::value::BoundaryContinueMode::Halt,
        }
    }

    pub fn boundary_unknown_envelope(&mut self, policy_id: u32, received: Value) -> Value {
        self.boundary_debug_violation_count += 1;
        self.boundary_debug_last_violation = Some(format!(
            "CruftBoundaryViolation: boundary validation failed at T3; mode=PROPAGATE-AS-UNKNOWN; policy_id={policy_id}"
        ));

        let mut o = Object::new_ordinary();
        o.set_own_internal("__cruft_boundary_unknown__".into(), Value::Boolean(true));
        o.set_own_internal("policy_id".into(), Value::Number(policy_id as f64));
        o.set_own_internal(
            "mode".into(),
            Value::String(std::rc::Rc::new(crate::value::JsString::from(
                "PROPAGATE-AS-UNKNOWN",
            ))),
        );
        o.set_own_internal("received".into(), received);
        Value::Object(self.alloc_object(o))
    }

    fn record_boundary_skip_return_opt_out(&mut self, policy_id: u32) {
        self.boundary_skip_return_opt_out_count += 1;
        self.boundary_skip_return_last_opt_out = Some(format!(
            "CruftBoundaryOptOut: skip return validation at T3; mode=TRUST-WITH-OPT-OUT-RECORDED; policy_id={policy_id}"
        ));
    }

    pub fn compartment_policy_of(
        &self,
        compartment: crate::value::ObjectRef,
    ) -> crate::value::CompartmentPolicy {
        use crate::value::CompartmentPolicy;
        let v = self.object_get(compartment, "__compartment_policy");
        match v {
            Value::Number(n) => match n as i64 {
                0 => CompartmentPolicy::Debug,
                1 => CompartmentPolicy::Secure,

                x if (100..200).contains(&x) => CompartmentPolicy::Override((x - 100) as u32),
                x if (200..300).contains(&x) => CompartmentPolicy::Weaken((x - 200) as u32),
                _ => CompartmentPolicy::Secure,
            },
            _ => CompartmentPolicy::Secure,
        }
    }

    pub fn compartment_policy_from_encoded(n: f64) -> crate::value::CompartmentPolicy {
        use crate::value::CompartmentPolicy;
        match n as i64 {
            0 => CompartmentPolicy::Debug,
            1 => CompartmentPolicy::Secure,
            x if (100..200).contains(&x) => CompartmentPolicy::Override((x - 100) as u32),
            x if (200..300).contains(&x) => CompartmentPolicy::Weaken((x - 200) as u32),
            _ => CompartmentPolicy::Secure,
        }
    }

    pub fn resolve_compartment_level(&self, compartment: crate::value::ObjectRef) -> u8 {
        if let Value::Number(n) =
            self.object_get(compartment, "__compartment_effective_policy_level")
        {
            if n.is_finite() && n >= 0.0 {
                return n as u8;
            }
        }

        let mut chain: Vec<crate::value::ObjectRef> = Vec::new();
        let mut cur = Some(compartment);
        let mut guard = 0;
        while let Some(c) = cur {
            chain.push(c);
            guard += 1;
            if guard > 64 {
                break;
            }
            match self.object_get(c, "__compartment_parent") {
                Value::Object(p) => cur = Some(p),
                _ => cur = None,
            }
        }

        let mut level: u8 = 1;
        for c in chain.iter().rev() {
            level = self.compartment_policy_of(*c).resolve_over(level);
        }
        level
    }

    pub fn unified_cross_boundary_call(
        &mut self,
        callee: Value,
        args: Vec<Value>,
        _caller_compartment: Option<crate::value::ObjectRef>,
        callee_compartment: Option<crate::value::ObjectRef>,
    ) -> Result<Value, RuntimeError> {
        let wrapper_internals = match &callee {
            Value::Object(id) => match &self.obj(*id).internal_kind {
                InternalKind::BoundaryWrapper(bw) => Some((bw.installer_compartment, bw.policy_id)),
                _ => None,
            },
            _ => None,
        };
        if wrapper_internals.is_none() {
            return Err(RuntimeError::TypeError(
                "CruftCapabilityError: cross-boundary call to an unwrapped value escapes the \
                 Compartment capability boundary (CS-D-001 Pass 4 unified gate)"
                    .into(),
            ));
        }
        let (installer, _policy_id) = wrapper_internals.unwrap();

        let resolved = callee_compartment
            .or(installer)
            .map(|c| self.resolve_compartment_level(c))
            .unwrap_or(1);

        let (
            target,
            validator,
            policy_id,
            continue_mode,
            sanitize_arg_defaults,
            sanitize_return_default,
        ) = match &callee {
            Value::Object(id) => match &self.obj(*id).internal_kind {
                InternalKind::BoundaryWrapper(bw) => (
                    bw.target.clone(),
                    bw.validator.clone(),
                    bw.policy_id,
                    bw.continue_mode,
                    bw.sanitize_arg_defaults.clone(),
                    bw.sanitize_return_default.clone(),
                ),
                _ => unreachable!("capability check above guarantees BoundaryWrapper"),
            },
            _ => unreachable!("capability check above guarantees BoundaryWrapper"),
        };
        let mut validator_args = args.clone();
        validator_args.push(Value::Number(resolved as f64));
        if matches!(
            continue_mode,
            crate::value::BoundaryContinueMode::TrustWithOptOutRecorded
        ) {
            self.record_boundary_skip_return_opt_out(policy_id);
            return self.call_function(target, Value::Undefined, args);
        }
        let verdict = self.call_function(validator.clone(), Value::Undefined, validator_args)?;
        if crate::abstract_ops::to_boolean(&verdict) {
            let result = self.call_function(target, Value::Undefined, args)?;
            self.sanitize_boundary_return_if_needed(
                policy_id,
                continue_mode,
                validator,
                result,
                resolved as f64,
                sanitize_return_default,
            )
        } else {
            match continue_mode {
                crate::value::BoundaryContinueMode::Halt => Err(RuntimeError::TypeError(
                    "CruftBoundaryError: boundary validation failed at T3 (CS-D-001 Pass 4 unified gate)"
                        .into(),
                )),
                crate::value::BoundaryContinueMode::PropagateAsUnknown => {
                    let received = args.first().cloned().unwrap_or(Value::Undefined);
                    Ok(self.boundary_unknown_envelope(policy_id, received))
                }
                crate::value::BoundaryContinueMode::Sanitize => {
                    let sanitized =
                        self.sanitize_boundary_args(policy_id, &args, &sanitize_arg_defaults)?;
                    let result = self.call_function(target, Value::Undefined, sanitized)?;
                    self.sanitize_boundary_return_if_needed(
                        policy_id,
                        continue_mode,
                        validator,
                        result,
                        resolved as f64,
                        sanitize_return_default,
                    )
                }
                crate::value::BoundaryContinueMode::TrustWithOptOutRecorded => unreachable!(
                    "trust-with-opt-out is dispatched before validator invocation"
                ),
            }
        }
    }

    pub fn invoke_boundary_wrapper(
        &mut self,
        wrapper: Value,
        args: Vec<Value>,
    ) -> Result<Value, RuntimeError> {
        let (
            target,
            validator,
            policy_id,
            continue_mode,
            sanitize_arg_defaults,
            sanitize_return_default,
        ) = match &wrapper {
            Value::Object(id) => match &self.obj(*id).internal_kind {
                InternalKind::BoundaryWrapper(bw) => (
                    bw.target.clone(),
                    bw.validator.clone(),
                    bw.policy_id,
                    bw.continue_mode,
                    bw.sanitize_arg_defaults.clone(),
                    bw.sanitize_return_default.clone(),
                ),
                _ => {
                    return Err(RuntimeError::TypeError(
                        "invoke_boundary_wrapper: receiver is not a BoundaryWrapper".into(),
                    ))
                }
            },
            _ => {
                return Err(RuntimeError::TypeError(
                    "invoke_boundary_wrapper: receiver is not a BoundaryWrapper".into(),
                ))
            }
        };
        if matches!(
            continue_mode,
            crate::value::BoundaryContinueMode::TrustWithOptOutRecorded
        ) {
            self.record_boundary_skip_return_opt_out(policy_id);
            return self.call_function(target, Value::Undefined, args);
        }
        let mut validator_args = args.clone();
        validator_args.push(Value::Number(if policy_id == 0 { 0.0 } else { 1.0 }));
        let verdict = self.call_function(validator.clone(), Value::Undefined, validator_args)?;
        if crate::abstract_ops::to_boolean(&verdict) {
            let result = self.call_function(target, Value::Undefined, args)?;
            self.sanitize_boundary_return_if_needed(
                policy_id,
                continue_mode,
                validator,
                result,
                if policy_id == 0 { 0.0 } else { 1.0 },
                sanitize_return_default,
            )
        } else {
            match continue_mode {
                crate::value::BoundaryContinueMode::Halt => Err(RuntimeError::TypeError(
                    "CruftBoundaryError: boundary validation failed at T3".into(),
                )),
                crate::value::BoundaryContinueMode::PropagateAsUnknown => {
                    let received = args.first().cloned().unwrap_or(Value::Undefined);
                    Ok(self.boundary_unknown_envelope(policy_id, received))
                }
                crate::value::BoundaryContinueMode::Sanitize => {
                    let sanitized =
                        self.sanitize_boundary_args(policy_id, &args, &sanitize_arg_defaults)?;
                    let result = self.call_function(target, Value::Undefined, sanitized)?;
                    self.sanitize_boundary_return_if_needed(
                        policy_id,
                        continue_mode,
                        validator,
                        result,
                        if policy_id == 0 { 0.0 } else { 1.0 },
                        sanitize_return_default,
                    )
                }
                crate::value::BoundaryContinueMode::TrustWithOptOutRecorded => {
                    unreachable!("trust-with-opt-out is dispatched before validator invocation")
                }
            }
        }
    }

    fn sanitize_boundary_args(
        &mut self,
        policy_id: u32,
        args: &[Value],
        defaults: &[Option<Value>],
    ) -> Result<Vec<Value>, RuntimeError> {
        let mut sanitized = args.to_vec();
        let mut changed = false;
        for (index, value) in sanitized.iter_mut().enumerate() {
            if !matches!(value, Value::Undefined) {
                continue;
            }
            let Some(Some(default)) = defaults.get(index) else {
                return Err(RuntimeError::TypeError(format!(
                    "CruftBoundaryError: sanitizer default missing at T3 for argument {index}; policy_id={policy_id}"
                )));
            };
            *value = default.clone();
            changed = true;
        }
        if !changed {
            return Err(RuntimeError::TypeError(format!(
                "CruftBoundaryError: boundary validation failed at T3; mode=SANITIZE but no sanitizable argument was identified; policy_id={policy_id}"
            )));
        }
        self.boundary_debug_violation_count += 1;
        self.boundary_debug_last_violation = Some(format!(
            "CruftBoundaryViolation: boundary validation failed at T3; mode=SANITIZE; policy_id={policy_id}"
        ));
        Ok(sanitized)
    }

    fn sanitize_boundary_return_if_needed(
        &mut self,
        policy_id: u32,
        continue_mode: crate::value::BoundaryContinueMode,
        validator: Value,
        result: Value,
        policy_level: f64,
        default: Option<Value>,
    ) -> Result<Value, RuntimeError> {
        if !matches!(continue_mode, crate::value::BoundaryContinueMode::Sanitize) {
            return Ok(result);
        }
        let verdict = self.call_function(
            validator,
            Value::Undefined,
            vec![result.clone(), Value::Number(policy_level)],
        )?;
        if crate::abstract_ops::to_boolean(&verdict) {
            return Ok(result);
        }
        if !matches!(result, Value::Undefined) {
            return Err(RuntimeError::TypeError(format!(
                "CruftBoundaryError: boundary validation failed at T3; mode=SANITIZE but return value is not sanitizable; policy_id={policy_id}"
            )));
        }
        let Some(default) = default else {
            return Err(RuntimeError::TypeError(format!(
                "CruftBoundaryError: sanitizer default missing at T3 for return value; policy_id={policy_id}"
            )));
        };
        self.boundary_debug_violation_count += 1;
        self.boundary_debug_last_violation = Some(format!(
            "CruftBoundaryViolation: boundary validation failed at T3; mode=SANITIZE; return; policy_id={policy_id}"
        ));
        Ok(default)
    }

    pub fn compartment_cross_boundary_call(
        &mut self,
        value: Value,
        args: Vec<Value>,
    ) -> Result<Value, RuntimeError> {
        let is_wrapper = matches!(
            &value,
            Value::Object(id)
                if matches!(self.obj(*id).internal_kind, InternalKind::BoundaryWrapper(_))
        );
        if is_wrapper {
            self.invoke_boundary_wrapper(value, args)
        } else {
            Err(RuntimeError::TypeError(
                "CruftBoundaryError: cross-boundary call to an unwrapped value violates the \
                 Compartment soundness invariant (CS-D-001)"
                    .into(),
            ))
        }
    }

    #[cfg(test)]
    pub(super) fn d6_test_native_function(&mut self, name: &'static str, verdict: Value) -> Value {
        let native: crate::value::NativeFn =
            std::rc::Rc::new(move |_rt, _args| Ok(verdict.clone()));
        let mut properties = indexmap::IndexMap::new();
        crate::value::install_function_meta_props(&mut properties, name, 0.0);
        let fn_obj = Object {
            proto: None,
            extensible: true,
            properties,
            internal_kind: InternalKind::Function(Box::new(crate::value::FunctionInternals {
                name: name.to_string(),
                length: 0,
                native,
                call_effect: crate::value::NativeCallEffectDescriptor::Opaque,
                is_constructor: false,
                creation_realm: 0,
                roots: Vec::new(),
            })),
            ..Default::default()
        };
        Value::Object(self.alloc_object(fn_obj))
    }
}
