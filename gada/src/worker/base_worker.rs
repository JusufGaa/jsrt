//! Shared worker base: state and methods common to every engine backend.
//!
//! Engine workers hold a `base: BaseWorker` field and reach its data and
//! methods through `Deref` / `DerefMut`, emulating inheritance.

use crate::global_this::{GlobalThis, NodeOperation};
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
    /// Tracked current state of `globalThis`.
    pub(crate) global_this: GlobalThis,
    /// Operations recorded since the last `save`; they are flushed
    /// into the next page when the worker saves.
    pending: Vec<NodeOperation>,
}

impl BaseWorker {
    pub(crate) fn new() -> Self {
        Self {
            global_this: GlobalThis::new(),
            pending: Vec::new(),
        }
    }

    /// Update one binding in the tracked `globalThis` state: if the
    /// binding already exists this is an `Update`, otherwise an
    /// `Insert`. Either way the operation is recorded in `pending` for
    /// the next save.
    pub(crate) fn update_global_this(&mut self, name: impl AsRef<str>, value: JsValue) {
        let name = name.as_ref().to_string();
        let operation = if self.global_this.has(&name) {
            NodeOperation::Update(name.clone(), value)
        } else {
            NodeOperation::Insert(name.clone(), value)
        };
        self.pending.push(operation);
        self.global_this.insert(name, value);
    }

    /// Remove one binding from the tracked `globalThis` state; the
    /// `Delete` operation is recorded in `pending` for the next save.
    pub(crate) fn delete_global_this(&mut self, name: impl AsRef<str>) {
        let name = name.as_ref().to_string();
        self.pending.push(NodeOperation::Delete(name.clone()));
        self.global_this.delete(&name);
    }

    /// Remove all bindings from the tracked `globalThis` state; the
    /// `pending` list is reset to exactly one `Clean` operation —
    /// everything recorded before is moot once the state is wiped.
    pub(crate) fn clear_global_this(&mut self) {
        self.pending = vec![NodeOperation::Clean];
        self.global_this = GlobalThis::new();
    }

    /// Iterate over the tracked `globalThis` bindings.
    pub(crate) fn iter_global_this(&self) -> impl Iterator<Item = (&String, &JsValue)> {
        self.global_this.iter()
    }
}
