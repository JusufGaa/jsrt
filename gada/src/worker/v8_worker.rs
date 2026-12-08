use std::collections::HashMap;
use std::convert::TryInto;

use v8::{
    Array, Context, GetPropertyNamesArgs, Global, KeyCollectionMode, Local, OwnedIsolate, PinScope,
    UnboundScript, Value as V8Value,
};

use crate::js_value::{JsAtom, JsObject, JsValue};

use super::base_worker::BaseWorker;
use super::{LoadedOperation, Worker, WorkerInternal};

/// Initializes the V8 platform and engine for this process; safe to call
/// more than once per process (V8 ignores repeated initialization).
pub fn initialize() {
    let platform = v8::new_default_platform(0, false).make_shared();
    v8::V8::initialize_platform(platform.clone());
    v8::V8::initialize();
}

pub struct V8Worker {
    base: BaseWorker,
    code: Vec<LoadedOperation<Global<UnboundScript>>>,
    isolate: OwnedIsolate,
    context: Global<Context>,
}

struct V8ScriptOrigin {
    resource_line_offset: i32,
    resource_column_offset: i32,
    resource_is_shared_cross_origin: bool,
    script_id: i32,
    resource_is_opaque: bool,
    is_wasm: bool,
    is_module: bool,
}

impl Default for V8ScriptOrigin {
    fn default() -> Self {
        Self {
            resource_line_offset: 0,
            resource_column_offset: 0,
            resource_is_shared_cross_origin: false,
            script_id: -1,
            resource_is_opaque: true,
            is_wasm: false,
            is_module: false,
        }
    }
}

impl std::ops::Deref for V8Worker {
    type Target = BaseWorker;

    fn deref(&self) -> &Self::Target {
        &self.base
    }
}

impl std::ops::DerefMut for V8Worker {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.base
    }
}

impl V8Worker {
    pub fn new() -> Self {
        let mut isolate = v8::Isolate::new(Default::default());
        let context = Self::new_context(&mut isolate);
        Self {
            base: BaseWorker::new(),
            code: Vec::new(),
            isolate,
            context,
        }
    }

    pub fn take_error(&mut self) -> Option<String> {
        self.last_error.take()
    }

    fn new_context(isolate: &mut OwnedIsolate) -> Global<Context> {
        v8::scope!(let scope, isolate);
        let ctx = v8::Context::new(scope, Default::default());
        Global::new(scope, ctx)
    }

    fn with_scope<R>(
        &mut self,
        f: impl FnOnce(&mut PinScope<'_, '_>, Local<'_, Context>) -> R,
    ) -> R {
        v8::scope_with_context!(let scope, &mut self.isolate, &self.context);
        let ctx = Local::new(scope, &self.context);
        f(scope, ctx)
    }

    fn eval_with_origin(
        &mut self,
        code: &str,
        origin: impl Into<Option<V8ScriptOrigin>>,
    ) -> Option<JsValue> {
        let file_name = self.file_name.as_deref().unwrap_or("repl").to_owned();
        let origin = origin.into();

        let (result, error) = self.with_scope(|scope, _| {
            // TryCatch swallows exceptions; the error is stored on the worker.
            v8::tc_scope!(let tc, scope);

            let result = (|| {
                let resource_name = v8::String::new(&tc, &file_name)?;
                let source = v8::String::new(&tc, code)?;
                let script_origin = origin.map(|o| {
                    v8::ScriptOrigin::new(
                        &tc,
                        resource_name.into(),
                        o.resource_line_offset,
                        o.resource_column_offset,
                        o.resource_is_shared_cross_origin,
                        o.script_id,
                        None,
                        o.resource_is_opaque,
                        o.is_wasm,
                        o.is_module,
                        None,
                    )
                });
                let script = v8::Script::compile(&tc, source, script_origin.as_ref())?;
                let value = script.run(&tc)?;
                Some(v8_value_to_value(&tc, value.into()))
            })();

            (result, format_tc_exception(&tc))
        });

        self.last_error = error;
        result
    }
}

impl Worker for V8Worker {}

impl WorkerInternal for V8Worker {
    type Code = Global<UnboundScript>;

    fn clean(&mut self) {
        self.context = Self::new_context(&mut self.isolate);
    }

    fn prepare_code(&mut self, source: &str) -> Option<Self::Code> {
        let (script, error) = self.with_scope(|scope, _| {
            v8::tc_scope!(let tc, scope);
            let script = v8::String::new(&tc, source)
                .and_then(|source| v8::Script::compile(&tc, source, None))
                .map(|script| script.get_unbound_script(&tc))
                .map(|unbound| Global::new(&tc, unbound));
            (script, format_tc_exception(&tc))
        });
        self.last_error = error.or_else(|| self.last_error.take());
        script
    }

    fn code_mut(&mut self) -> &mut Vec<LoadedOperation<Self::Code>> {
        &mut self.code
    }

    fn eval_loaded(&mut self, chunk: &Self::Code) -> Option<JsValue> {
        let (value, error) = self.with_scope(|scope, _| {
            v8::tc_scope!(let tc, scope);
            let script = Local::new(&tc, chunk);
            let bound = script.bind_to_current_context(&tc);
            let value = bound
                .run(&tc)
                .map(|result| v8_value_to_value(&tc, result.into()));
            (value, format_tc_exception(&tc))
        });
        self.last_error = error;
        value
    }

    fn eval_source(&mut self, code: &str, filename: Option<&str>) -> Option<JsValue> {
        let Some(filename) = filename else {
            return self.eval_with_origin(code, None);
        };
        let previous = self.file_name.replace(filename.to_owned());
        let result = self.eval_with_origin(code, V8ScriptOrigin::default());
        self.file_name = previous;
        result
    }

    fn write_prelude(&mut self, name: impl AsRef<str>, value: JsValue) {
        debug_assert!(
            !value.is_object() && !value.is_symbol(),
            "write_prelude only accepts literal values \
             (undefined / null / boolean / number / string / bigint); \
             use replay_prelude for non-literal source"
        );

        // NaN / ±Infinity cannot be set losslessly as a V8 number.
        if value.is_number() && !value.as_number().unwrap_or(0.0).is_finite() {
            self.replay_prelude(name, value.to_source());
            return;
        }

        self.with_scope(|scope, ctx| {
            let key = v8::String::new(scope, name.as_ref()).unwrap();
            let native = js_value_to_v8(scope, value);
            ctx.global(scope).set(scope, key.into(), native).unwrap();
        });
        self.update_global_this(name, value);
    }

    fn read_global(&mut self, name: impl AsRef<str>) -> JsValue {
        self.with_scope(|scope, ctx| {
            let global = ctx.global(scope);
            let key = v8::String::new(scope, name.as_ref()).unwrap();
            let value = global.get(scope, key.into()).unwrap();
            v8_value_to_value(scope, value)
        })
    }

    fn global_bindings(&mut self) -> Vec<(String, JsValue)> {
        let global_value = self
            .with_scope(|scope, ctx| v8_value_to_value(scope, ctx.global(scope).into()));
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

/// Format the exception caught by a [`v8::TryCatch`] into a message.
fn format_tc_exception(
    tc: &v8::PinnedRef<'_, v8::TryCatch<'_, '_, v8::HandleScope<'_>>>,
) -> Option<String> {
    let exception = tc.exception()?;
    let message = exception
        .to_string(tc)
        .map(|s| s.to_rust_string_lossy(tc))
        .unwrap_or_else(|| "Uncaught exception".to_owned());
    let stack = tc
        .stack_trace()
        .and_then(|s| s.to_string(tc))
        .map(|s| s.to_rust_string_lossy(tc))
        .filter(|s| !s.is_empty());
    Some(match stack {
        Some(stack) => format!("{message}\n{stack}"),
        None => message,
    })
}

/// Convert a V8 value into a [`JsValue`], preserving object identity so
/// shared and cyclic references map to the same [`JsValue`].
fn v8_value_to_value(scope: &PinScope<'_, '_>, value: Local<'_, V8Value>) -> JsValue {
    let mut cache = HashMap::new();
    v8_value_to_value_impl(scope, value, &mut cache)
}

/// Convert a settable literal [`JsValue`] into a native V8 value.
fn js_value_to_v8<'s>(scope: &mut PinScope<'s, '_>, value: JsValue) -> Local<'s, V8Value> {
    if value.is_null() {
        return v8::null(scope).into();
    }
    if value.is_undefined() {
        return v8::undefined(scope).into();
    }
    if value.is_boolean() {
        return v8::Boolean::new(scope, value.as_bool().unwrap_or(false)).into();
    }
    if value.is_number() {
        return v8::Number::new(scope, value.as_number().unwrap_or(0.0)).into();
    }
    if value.is_string() {
        return v8::String::new(scope, value.as_string().unwrap_or(""))
            .unwrap()
            .into();
    }
    if value.is_bigint() {
        let big = value.as_bigint().unwrap();
        let (sign, digits) = big.to_u64_digits();
        return v8::BigInt::new_from_words(scope, sign == num_bigint::Sign::Minus, &digits)
            .unwrap()
            .into();
    }
    v8::undefined(scope).into()
}

/// Convert an immediate (non-object) V8 value into a [`JsValue`].
fn v8_value_to_primitive_value(
    scope: &PinScope<'_, '_>,
    value: Local<'_, V8Value>,
) -> JsValue {
    if value.is_undefined() {
        return JsValue::UNDEFINED;
    }
    if value.is_null() {
        return JsValue::NULL;
    }
    if value.is_boolean() {
        return JsValue::from_bool(value.boolean_value(scope));
    }
    if value.is_number() {
        let n = value.number_value(scope).unwrap_or(0.0);
        // Normalize integral numbers to the Int tag, like QuickJS does.
        if n.is_finite() && n.fract() == 0.0 && n >= i32::MIN as f64 && n <= i32::MAX as f64 {
            return JsValue::from_i32(n as i32);
        }
        return JsValue::from_f64(n);
    }
    if value.is_big_int() {
        let bi = value.to_big_int(scope).unwrap();
        let s = bi.to_string(scope).unwrap();
        let parsed: num_bigint::BigInt = s.to_rust_string_lossy(scope).parse().unwrap_or_default();
        return JsValue::from_bigint(parsed);
    }
    if value.is_string() {
        let s = value.to_string(scope).unwrap();
        return JsValue::from_string(s.to_rust_string_lossy(scope));
    }

    JsValue::UNDEFINED
}

fn v8_value_to_value_impl(
    scope: &PinScope<'_, '_>,
    value: Local<'_, V8Value>,
    cache: &mut HashMap<usize, JsValue>,
) -> JsValue {
    if !value.is_object() {
        return v8_value_to_primitive_value(scope, value);
    }

    let obj = value.to_object(scope).unwrap();
    let identity = obj.get_identity_hash().get() as usize;
    if let Some(&shared) = cache.get(&identity) {
        return shared;
    }

    if value.is_array() {
        let arr: Local<'_, Array> = value.try_into().unwrap();
        let len = arr.length() as usize;
        let shared = JsValue::from_array(Vec::new());
        cache.insert(identity, shared);
        let mut elements = Vec::with_capacity(len);
        for i in 0..len {
            let elem = arr.get_index(scope, i as u32).unwrap();
            elements.push(v8_value_to_value_impl(scope, elem, cache));
        }
        unsafe {
            *shared.as_object_mut().unwrap().elements_mut() = elements;
        }
        return shared;
    }

    let shared = JsValue::from_object(JsObject::new());
    cache.insert(identity, shared);
    let mut props = HashMap::<JsAtom, JsValue>::new();
    let own_keys = obj
        .get_own_property_names(
            scope,
            GetPropertyNamesArgs {
                mode: KeyCollectionMode::OwnOnly,
                ..Default::default()
            },
        )
        .unwrap();
    for i in 0..own_keys.length() {
        let key = own_keys.get_index(scope, i as u32).unwrap();
        if let Some(key_str) = key.to_string(scope) {
            let key_rust = key_str.to_rust_string_lossy(scope);
            let val = obj.get(scope, key).unwrap();
            props.insert(
                JsAtom::from_str(&key_rust),
                v8_value_to_value_impl(scope, val, cache),
            );
        }
    }
    unsafe {
        shared.as_object_mut().unwrap().set_props(props);
    }
    shared
}
