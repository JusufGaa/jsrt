use std::collections::HashMap;
use std::path::Path;

use crate::global_this::{graph_replay, GlobalThis, Snapshot};
use crate::js_value::JsValue;
use crate::stage::StageOperation;
use crate::Stage;

pub(crate) mod base_worker;

#[cfg(all(
    feature = "v8",
    not(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "android",
        all(target_os = "windows", target_env = "gnu"),
        feature = "quickjs"
    ))
))]
pub mod v8_worker;

#[cfg(all(feature = "quickjs", not(any(target_os = "macos", target_os = "ios"))))]
pub mod quickjs_worker;

/// A stage operation after `load` has prepared its code chunk.
pub(crate) enum LoadedOperation<C> {
    RunCode(C),
    UpdateGlobal(Vec<String>),
    UpdateGlobalAll,
    ReplayGlobalAll,
}

/// Engine-specific hooks behind the public [`Worker`] facade.
pub(crate) trait WorkerInternal:
    std::ops::Deref<Target = base_worker::BaseWorker> + std::ops::DerefMut
{
    /// A prepared code chunk, e.g. compiled V8 script or raw QuickJS source.
    type Code;

    fn clean(&mut self);
    fn prepare_code(&mut self, source: &str) -> Option<Self::Code>;
    fn code_mut(&mut self) -> &mut Vec<LoadedOperation<Self::Code>>;
    fn eval_loaded(&mut self, chunk: &Self::Code) -> Option<JsValue>;
    fn eval_source(&mut self, code: &str, filename: Option<&str>) -> Option<JsValue>;
    #[allow(dead_code)]
    fn write_prelude(&mut self, name: impl AsRef<str>, value: JsValue);
    fn read_global(&mut self, name: impl AsRef<str>) -> JsValue;
    fn global_bindings(&mut self) -> Vec<(String, JsValue)>;

    fn load(&mut self, code: impl Stage) {
        for operation in code.get_operations() {
            let loaded = match operation {
                StageOperation::RunCode(source) => self
                    .prepare_code(source)
                    .map(LoadedOperation::RunCode),
                StageOperation::UpdateGlobal(names) => Some(LoadedOperation::UpdateGlobal(names)),
                StageOperation::UpdateGlobalAll => Some(LoadedOperation::UpdateGlobalAll),
                StageOperation::ReplayGlobalAll => Some(LoadedOperation::ReplayGlobalAll),
            };
            if let Some(loaded) = loaded {
                self.code_mut().push(loaded);
            }
        }
    }

    fn run(&mut self) -> JsValue {
        let operations = std::mem::take(self.code_mut());
        let mut last = JsValue::NULL;
        for operation in operations {
            match operation {
                LoadedOperation::RunCode(chunk) => match self.eval_loaded(&chunk) {
                    Some(value) => last = value,
                    // A runtime error stops the remaining operations.
                    None => break,
                },
                LoadedOperation::UpdateGlobal(names) => self.update_global_names(&names),
                LoadedOperation::UpdateGlobalAll => self.update_global_all(),
                LoadedOperation::ReplayGlobalAll => self.replay_global_all(),
            }
        }
        last
    }

    fn replay_prelude(&mut self, name: impl AsRef<str>, source: impl AsRef<str>) {
        let key = serde_json::to_string(name.as_ref()).unwrap();
        let code = format!("globalThis[{}] = ({});", key, source.as_ref());
        if let Some(value) = self.eval_source(&code, None) {
            if !value.is_undefined() {
                self.update_global_this(name, value);
            }
        }
    }

    fn update_global_names(&mut self, names: &[String]) {
        for name in names {
            let value = self.read_global(name.as_str());
            self.update_global_this(name.as_str(), value);
        }
    }

    fn update_global_all(&mut self) {
        for (name, value) in self.global_bindings() {
            self.update_global_this(name, value);
        }
    }

    fn replay_global_all(&mut self) {
        let entries: Vec<(String, JsValue)> = self
            .iter_global_this()
            .map(|(name, value)| (name.clone(), *value))
            .collect();
        for (name, value) in entries {
            self.replay_prelude(name, value.to_source());
        }
    }

    /// Jump to the snapshot at `index` and truncate the stack there.
    /// Positive `index` counts from the front, negative counts back from
    /// the end. Out-of-range leaves the worker untouched and returns the
    /// current state.
    fn snapshot_go(&mut self, index: isize) -> GlobalThis {
        let Some(end) = self.snapshots.resolve_index(index) else {
            return self.current_state();
        };
        let Some(snapshot) = self.snapshots.get(end) else {
            return self.current_state();
        };
        // Clone out before `clean()` needs `&mut self`.
        let code = snapshot.code().to_owned();
        let state = snapshot.state().clone();

        self.clean();
        if !code.is_empty() {
            self.eval_source(&code, None);
        }
        self.snapshots.truncate(end + 1);
        self.global_this = state
            .iter()
            .map(|(name, value)| (name.clone(), value.dup_value()))
            .collect();
        state
    }

    /// A detached copy of the currently tracked `globalThis`.
    fn current_state(&self) -> GlobalThis {
        self.iter_global_this()
            .map(|(name, value)| (name.clone(), value.dup_value()))
            .collect()
    }
}

/// Public worker facade: saving state, importing modules, restoring
/// snapshots and evaluating code.
pub trait Worker: WorkerInternal {
    fn save(&mut self) {
        let current: HashMap<String, JsValue> = self.global_bindings().into_iter().collect();
        self.global_this = current.into_iter().collect();
        let entries: Vec<(String, JsValue)> = self
            .global_this
            .iter()
            .map(|(name, value)| (name.clone(), *value))
            .collect();
        let state = self.global_this.clone();
        self.snapshots.push(Snapshot::new(graph_replay(&entries), state));
    }

    fn import(&mut self, module_name: impl AsRef<Path>) -> JsValue {
        let path = self.resolve_module_path(module_name.as_ref());
        let Ok(code) = std::fs::read_to_string(&path) else {
            return JsValue::NULL;
        };
        self.eval_source(&code, Some(path.to_string_lossy().as_ref()))
            .unwrap_or(JsValue::NULL)
    }

    /// Restore the latest snapshot. `snapshot_go(-1)` already rebuilds the
    /// engine state from the snapshot's replay code, so no reinjection is
    /// needed here.
    fn restore(&mut self) {
        self.snapshot_go(-1);
    }

    /// Evaluate a stage, surfacing `__return` from the completion value.
    fn eval(&mut self, code: impl Stage) -> JsValue {
        self.load(code);
        let completion = self.run();
        completion
            .as_object()
            .and_then(|object| {
                object
                    .props()
                    .iter()
                    .find(|(key, _)| key.as_str() == Some("__return"))
            })
            .map_or(completion, |(_, value)| *value)
    }
}
