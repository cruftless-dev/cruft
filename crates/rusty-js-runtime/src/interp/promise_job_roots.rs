use super::Runtime;
use crate::value::{ObjectRef, Value};
use rusty_js_gc::ObjectId;

impl Runtime {

    #[inline]
    pub(crate) fn note_inflight_error(&mut self, id: ObjectRef) {

        if self.inflight_error_roots.len() >= 4096 {
            self.inflight_error_roots.clear();
        }
        self.inflight_error_roots.push(id);
    }
}

#[derive(Default)]
pub(crate) struct PromiseJobActiveRoots {
    roots: Vec<Vec<ObjectId>>,
}

impl PromiseJobActiveRoots {
    pub(crate) fn is_empty(&self) -> bool {
        self.roots.is_empty()
    }

    pub(crate) fn len(&self) -> usize {
        self.roots.len()
    }

    pub(crate) fn push(&mut self, roots: Vec<ObjectId>) {
        self.roots.push(roots);
    }

    pub(crate) fn pop(&mut self) -> Option<Vec<ObjectId>> {
        self.roots.pop()
    }

    pub(crate) fn collect_roots(&self, roots: &mut Vec<ObjectId>) {
        for job_roots in &self.roots {
            roots.extend(job_roots.iter().copied());
        }
    }
}

#[derive(Default)]
pub(crate) struct PromiseCapabilityTransientRoots {
    roots: Vec<Value>,
}

impl PromiseCapabilityTransientRoots {
    pub(crate) fn len(&self) -> usize {
        self.roots.len()
    }

    pub(crate) fn push(&mut self, value: Value) {
        self.roots.push(value);
    }

    pub(crate) fn truncate(&mut self, len: usize) {
        self.roots.truncate(len);
    }

    pub(crate) fn collect_roots(&self, roots: &mut Vec<ObjectId>) {
        for value in &self.roots {
            Runtime::push_value_root(value, roots);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Runtime, RuntimeError};

    fn run_js_runtime(src: &str) -> Result<Runtime, RuntimeError> {
        let module = rusty_js_bytecode::compile_module(src)
            .map_err(|e| RuntimeError::CompileError(e.message))?;
        let mut rt = Runtime::new();
        rt.install_intrinsics();
        rt.run_module(&module)?;
        Ok(rt)
    }

    fn run_js_runtime_on_large_stack(src: &'static str) {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(move || {
                run_js_runtime(src).expect("script must complete without runtime error");
            })
            .expect("spawn large-stack runtime runner")
            .join()
            .expect("large-stack runtime runner must not panic");
    }

    #[test]
    fn promise_executor_async_function_keeps_function_prototype() {
        run_js_runtime_on_large_stack(
            r#"
            let bindType = "unset";
            new Promise((resolve) => {
                const fn = async () => 1;
                bindType = typeof fn.bind;
                resolve();
            });
            if (bindType !== "function") {
                throw new Error(`async fn bind type was ${bindType}`);
            }
            "#,
        );
    }
}
