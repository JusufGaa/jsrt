use std::collections::HashMap;

use num_bigint::BigInt;
use rquickjs::context::EvalOptions;
use rquickjs::{CatchResultExt, CaughtError, Context, Ctx, Runtime, Type, Value};

use crate::js_value::{JsAtom, JsObject, JsValue};

use super::base_worker::BaseWorker;
use super::{LoadedOperation, Worker, WorkerInternal};

/// QuickJS (rquickjs) implementation of [`Worker`].
pub struct QuickJsWorker {
    base: BaseWorker,
    code: Vec<LoadedOperation<String>>,
    runtime: Runtime,
    context: Context,
}

impl std::ops::Deref for QuickJsWorker {
    type Target = BaseWorker;

    fn deref(&self) -> &Self::Target {
        &self.base
    }
}

impl std::ops::DerefMut for QuickJsWorker {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.base
    }
}

impl QuickJsWorker {
    pub fn new() -> Self {
        let runtime = Runtime::new().expect("failed to create QuickJS runtime");
        let context = Context::full(&runtime).expect("failed to create QuickJS context");
        Self {
            base: BaseWorker::new(),
            code: Vec::new(),
            runtime,
            context,
        }
    }

    pub fn take_error(&mut self) -> Option<String> {
        self.last_error.take()
    }

    fn eval_code(&mut self, code: &str, filename: Option<&str>) -> Option<JsValue> {
        let filename = filename
            .map(str::to_owned)
            .or_else(|| self.file_name.clone())
            .unwrap_or_else(|| "repl".to_owned());

        let mut options = EvalOptions::default();
        options.filename = Some(filename);
        options.strict = false;

        let (result, error) = self.context.with(|ctx| {
            match ctx
                .eval_with_options::<Value, _>(code, options)
                .catch(&ctx)
            {
                Ok(value) => (Some(rq_value_to_value(&ctx, value)), None),
                Err(err) => (None, Some(format_caught_error(&ctx, err))),
            }
        });

        self.last_error = error;
        result
    }
}

impl Default for QuickJsWorker {
    fn default() -> Self {
        Self::new()
    }
}

impl Worker for QuickJsWorker {}

impl WorkerInternal for QuickJsWorker {
    type Code = String;

    fn clean(&mut self) {
        self.context = Context::full(&self.runtime).expect("failed to create QuickJS context");
    }

    fn prepare_code(&mut self, source: &str) -> Option<Self::Code> {
        Some(source.to_owned())
    }

    fn code_mut(&mut self) -> &mut Vec<LoadedOperation<Self::Code>> {
        &mut self.code
    }

    fn eval_loaded(&mut self, chunk: &Self::Code) -> Option<JsValue> {
        self.eval_code(chunk, None)
    }

    fn eval_source(&mut self, code: &str, filename: Option<&str>) -> Option<JsValue> {
        self.eval_code(code, filename)
    }

    fn write_prelude(&mut self, name: impl AsRef<str>, value: JsValue) {
        debug_assert!(
            !value.is_object() && !value.is_symbol(),
            "write_prelude only accepts literal values \
             (undefined / null / boolean / number / string / bigint); \
             use replay_prelude for non-literal source"
        );

        // NaN / ±Infinity and bigint (rquickjs only offers 64-bit
        // constructors) are replayed from their source form instead.
        if (value.is_number() && !value.as_number().unwrap_or(0.0).is_finite())
            || value.is_bigint()
        {
            self.replay_prelude(name, value.to_source());
            return;
        }

        self.context.with(|ctx| {
            let native = js_value_to_rquickjs(&ctx, value);
            ctx.globals().set(name.as_ref(), native).unwrap();
        });
        self.update_global_this(name, value);
    }

    fn read_global(&mut self, name: impl AsRef<str>) -> JsValue {
        self.context.with(|ctx| {
            let global = ctx.globals();
            let value: Value = global.get(name.as_ref()).unwrap();
            rq_value_to_value(&ctx, value)
        })
    }

    fn global_bindings(&mut self) -> Vec<(String, JsValue)> {
        let global_value = self.context.with(|ctx| {
            let global = ctx.globals();
            rq_value_to_value(&ctx, global.as_value().clone())
        });
        global_value
            .as_object()
            .map(|obj| {
                obj.props()
                    .iter()
                    .filter_map(|(key, value)| {
                        key.as_str().map(|name| (name.to_owned(), value.dup_value()))
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// Raw QuickJS pointer of a value, used for cycle detection by identity.
fn value_identity(value: &Value) -> usize {
    unsafe { value.as_raw().u.ptr as usize }
}

/// Convert a directly settable literal [`JsValue`] into a native QuickJS value.
fn js_value_to_rquickjs<'js>(ctx: &Ctx<'js>, value: JsValue) -> Value<'js> {
    if value.is_null() {
        return Value::new_null(ctx.clone());
    }
    if value.is_undefined() {
        return Value::new_undefined(ctx.clone());
    }
    if value.is_boolean() {
        return Value::new_bool(ctx.clone(), value.as_bool().unwrap_or(false));
    }
    if let Some(i) = value.as_i32() {
        return Value::new_int(ctx.clone(), i);
    }
    if let Some(n) = value.as_f64() {
        return Value::new_float(ctx.clone(), n);
    }
    if value.is_string() {
        return rquickjs::String::from_str(ctx.clone(), value.as_string().unwrap_or(""))
            .map(|s| s.into_value())
            .unwrap_or_else(|_| Value::new_undefined(ctx.clone()));
    }
    Value::new_undefined(ctx.clone())
}

/// Convert a rquickjs value into a [`JsValue`], preserving object identity
/// so shared and cyclic references map to the same [`JsValue`].
fn rq_value_to_value(ctx: &Ctx, value: Value) -> JsValue {
    let mut cache = HashMap::new();
    rq_value_to_value_impl(ctx, value, &mut cache)
}

fn rq_value_to_value_impl(ctx: &Ctx, value: Value, cache: &mut HashMap<usize, JsValue>) -> JsValue {
    match value.type_of() {
        Type::Undefined | Type::Uninitialized => JsValue::UNDEFINED,
        Type::Null => JsValue::NULL,
        Type::Bool => JsValue::from_bool(value.get::<bool>().unwrap_or(false)),
        Type::Int => JsValue::from_i32(value.get::<i32>().unwrap_or(0)),
        Type::Float => {
            let n = value.get::<f64>().unwrap_or(0.0);
            if n.is_finite() && n.fract() == 0.0 && n >= i32::MIN as f64 && n <= i32::MAX as f64 {
                JsValue::from_i32(n as i32)
            } else {
                JsValue::from_f64(n)
            }
        }
        Type::String => JsValue::from_string(value.get::<String>().unwrap_or_default()),
        // Truncated to 64-bit: this wrapper only preserves what fits in i64.
        Type::BigInt => {
            let n: Option<i64> = value.into_big_int().and_then(|b| b.to_i64().ok());
            JsValue::from_bigint(n.map(BigInt::from).unwrap_or_default())
        }
        Type::Array => {
            let identity = value_identity(&value);
            if let Some(&shared) = cache.get(&identity) {
                return shared;
            }

            let shared = JsValue::from_array(Vec::new());
            cache.insert(identity, shared);
            let mut items = Vec::new();
            if let Some(arr) = value.as_array() {
                for i in 0..arr.len() {
                    match arr.get::<Value>(i) {
                        Ok(item) => items.push(rq_value_to_value_impl(ctx, item, cache)),
                        Err(_) => items.push(JsValue::NULL),
                    }
                }
            }
            unsafe {
                *shared.as_object_mut().unwrap().elements_mut() = items;
            }
            shared
        }
        // Everything else (plain objects, functions, promises, ...) is
        // flattened into an object of its own enumerable string properties.
        _ => {
            let identity = value_identity(&value);
            if let Some(&shared) = cache.get(&identity) {
                return shared;
            }

            let shared = JsValue::from_object(JsObject::new());
            cache.insert(identity, shared);
            let mut props = HashMap::<JsAtom, JsValue>::new();
            if let Some(obj) = value.as_object() {
                for key in obj.keys::<String>().flatten() {
                    if let Ok(item) = obj.get::<_, Value>(&key) {
                        props.insert(
                            JsAtom::from_str(&key),
                            rq_value_to_value_impl(ctx, item, cache),
                        );
                    }
                }
            }
            unsafe {
                shared.as_object_mut().unwrap().set_props(props);
            }
            shared
        }
    }
}

/// Format a caught error (including thrown JS exceptions) into a message.
fn format_caught_error(ctx: &Ctx, err: CaughtError) -> String {
    match err {
        CaughtError::Exception(e) => {
            let message = e.message().unwrap_or_default();
            let stack = e.stack().unwrap_or_default();
            if stack.is_empty() {
                message
            } else {
                format!("{message}\n{stack}")
            }
        }
        CaughtError::Value(v) => rq_value_to_value(ctx, v).to_string(),
        CaughtError::Error(e) => e.to_string(),
    }
}
