use super::{Runtime, RuntimeError};
use crate::value::{ObjectRef, Value};

impl Runtime {
    pub(crate) fn iterator_close_object(
        &mut self,
        iterator: ObjectRef,
    ) -> Result<(), RuntimeError> {

        let ret = self.read_property(iterator, "return")?;
        if matches!(ret, Value::Undefined | Value::Null) {
            return Ok(());
        }
        if !self.is_callable(&ret) {
            return Ok(());
        }
        let result = self.call_function(ret, Value::Object(iterator), Vec::new())?;
        if !matches!(result, Value::Object(_)) {
            return Err(RuntimeError::TypeError(
                "IteratorClose return method returned non-object".into(),
            ));
        }
        Ok(())
    }
}
