use super::frame::RootSource;
use crate::value::{ObjectRef, Value};

pub(super) enum CallRootStorage {
    Two([Value; 2]),
    Three([Value; 3]),
    Four([Value; 4]),
    Many(Vec<Value>),
}

impl CallRootStorage {
    pub(super) fn new(callee: &Value, this: &Value, args: &[Value]) -> Self {
        match args.len() {
            0 => Self::Two([callee.clone(), this.clone()]),
            1 => Self::Three([callee.clone(), this.clone(), args[0].clone()]),
            2 => Self::Four([
                callee.clone(),
                this.clone(),
                args[0].clone(),
                args[1].clone(),
            ]),
            _ => {
                let mut roots = Vec::with_capacity(args.len() + 2);
                roots.push(callee.clone());
                roots.push(this.clone());
                roots.extend(args.iter().cloned());
                Self::Many(roots)
            }
        }
    }

    pub(super) fn as_slice(&self) -> &[Value] {
        match self {
            Self::Two(values) => values,
            Self::Three(values) => values,
            Self::Four(values) => values,
            Self::Many(values) => values.as_slice(),
        }
    }
}

pub(super) struct CallBoundaryRoots<'a> {
    pub(super) callee: ObjectRef,
    pub(super) this_value: &'a Value,
    pub(super) args: &'a [Value],
    pub(super) new_target: Option<&'a Value>,
}

impl RootSource for CallBoundaryRoots<'_> {
    fn collect_roots(&self, roots: &mut Vec<rusty_js_gc::ObjectId>) {
        roots.push(self.callee);
        if let Value::Object(id) = self.this_value {
            roots.push(*id);
        }
        for value in self.args {
            if let Value::Object(id) = value {
                roots.push(*id);
            }
        }
        if let Some(Value::Object(id)) = self.new_target {
            roots.push(*id);
        }
    }
}
