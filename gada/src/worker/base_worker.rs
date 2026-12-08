//! Shared worker base: state and methods common to every engine backend.
//!
//! Engine workers hold a `base: BaseWorker` field and reach its data and
//! methods through `Deref` / `DerefMut`, emulating inheritance.

use std::path::{Path, PathBuf};

use crate::global_this::{GlobalThis, SnapshotStack};
use crate::js_value::JsValue;

/// State and methods shared by all worker backends.
///
/// Public in name only so it can be the [`Deref`](std::ops::Deref)
/// target of the public worker types; the module stays crate-private,
/// so the type cannot be constructed or named downstream.
///
/// Fields and methods move here as they are deduplicated across the
/// V8 and QuickJS workers.
pub struct BaseWorker {
    pub(crate) global_this: GlobalThis,
    pub(crate) file_name: Option<String>,
    pub(crate) last_error: Option<String>,
    pub(crate) snapshots: SnapshotStack,
}

impl BaseWorker {
    pub(crate) fn new() -> Self {
        Self {
            global_this: GlobalThis::new(),
            file_name: None,
            last_error: None,
            snapshots: SnapshotStack::new(),
        }
    }

    /// Resolve a module path relative to the current script's directory.
    pub(crate) fn resolve_module_path(&self, module_name: &Path) -> PathBuf {
        if module_name.is_absolute() {
            return module_name.to_path_buf();
        }
        self.file_name
            .as_ref()
            .and_then(|f| Path::new(f).parent())
            .map_or_else(PathBuf::new, |p| p.join(module_name))
    }

    /// Update one binding in the tracked `globalThis` state.
    pub(crate) fn update_global_this(&mut self, name: impl AsRef<str>, value: JsValue) {
        self.global_this.insert(name.as_ref().to_string(), value);
    }

    /// Remove one binding from the tracked `globalThis` state.
    pub(crate) fn delete_global_this(&mut self, name: impl AsRef<str>) {
        self.global_this.delete(name.as_ref());
    }

    /// Wipe the tracked `globalThis` state.
    pub(crate) fn clear_global_this(&mut self) {
        self.global_this = GlobalThis::new();
    }

    /// Iterate over the tracked `globalThis` bindings.
    pub(crate) fn iter_global_this(&self) -> impl Iterator<Item = (&String, &JsValue)> {
        self.global_this.iter()
    }
}
