//! 操作日志：原子操作页（`OperationPage`）及其记录的具体节点操作
//! （`NodeOperation`），以及按顺序记录多页的日志（`OperationLog`）。

use std::collections::HashMap;

use crate::js_value::JsValue;

/// A single concrete operation on a `globalThis` binding.
#[derive(Clone)]
pub(crate) enum NodeOperation {
    Insert(String, JsValue),
    Delete(String),
    Update(String, JsValue),
    Clean,
}

/// One atomic operation in the log: a batch of [`NodeOperation`]s
/// recorded together — one page per `Worker::save`.
pub(crate) struct OperationPage {
    operations: Vec<NodeOperation>,
    /// For each `Delete` / `Update` recorded in this page: name -> steps
    /// back to the page that wrote the name's previous value. Used by
    /// `replay_back` to build the inverse operations.
    backward: HashMap<String, usize>,
    /// Names written by `Insert` / `Update` in this page, in order.
    written: Vec<String>,
}

impl OperationPage {
    pub(crate) fn new() -> Self {
        Self {
            operations: Vec::new(),
            backward: HashMap::new(),
            written: Vec::new(),
        }
    }

    /// Pre-allocate space for `writes` insert/update operations and
    /// `deletes` delete operations; `operations` is sized to their sum.
    pub(crate) fn with_capacity(writes: usize, deletes: usize) -> Self {
        Self {
            operations: Vec::with_capacity(writes + deletes),
            backward: HashMap::with_capacity(writes + deletes),
            written: Vec::with_capacity(writes),
        }
    }

    #[inline]
    fn push_operation(&mut self, operation: NodeOperation) {
        self.operations.push(operation);
    }

    /// The operations recorded in this page, in recording order.
    pub(crate) fn operations(&self) -> &[NodeOperation] {
        &self.operations
    }

    pub(crate) fn insert(&mut self, name: impl AsRef<str>, value: JsValue) {
        let name = name.as_ref().to_string();
        self.written.push(name.clone());
        self.push_operation(NodeOperation::Insert(name, value));
    }

    pub(crate) fn delete(&mut self, name: impl AsRef<str>, index: usize) {
        let name = name.as_ref().to_string();
        self.backward.insert(name.clone(), index);
        self.push_operation(NodeOperation::Delete(name));
    }

    pub(crate) fn update(&mut self, name: impl AsRef<str>, index: usize, value: JsValue) {
        let name = name.as_ref().to_string();
        self.written.push(name.clone());
        self.backward.insert(name.clone(), index);
        self.push_operation(NodeOperation::Update(name, value));
    }

    /// 该页内 `name` 最后一次 `Insert` / `Update` 写入的值，即当时
    /// 该名字的生效值。
    fn last_written_value(&self, name: &str) -> Option<&JsValue> {
        self.operations.iter().rev().find_map(|op| match op {
            NodeOperation::Insert(n, v) | NodeOperation::Update(n, v) if n == name => Some(v),
            _ => None,
        })
    }

}

/// The operations log: an append-only sequence of [`OperationPage`]s,
/// one page per `save`, truncated by `snapshot_go`.
pub(crate) struct OperationLog {
    pages: Vec<OperationPage>,
}

impl OperationLog {
    pub(crate) fn new() -> Self {
        Self {
            pages: Vec::new(),
        }
    }

    /// Number of pages currently in the log.
    pub(crate) fn len(&self) -> usize {
        self.pages.len()
    }

    /// The pages recorded so far, oldest first.
    pub(crate) fn pages(&self) -> &[OperationPage] {
        &self.pages
    }

    /// Drop the pages after the first `len`, keeping `[0, len)`.
    pub(crate) fn truncate(&mut self, len: usize) {
        self.pages.truncate(len);
    }

    /// Append a page (one atomic operation) built from the given
    /// operations to the end of the log.
    pub(crate) fn save(&mut self, ops: impl Iterator<Item = NodeOperation>) {
        let ops: Vec<NodeOperation> = ops.collect();
        let deleted = ops
            .iter()
            .filter(|op| matches!(op, NodeOperation::Delete(..)))
            .count();
        let written = ops.len() - deleted;
        let mut page = OperationPage::with_capacity(written, deleted);
        for op in ops {
            match op {
                NodeOperation::Insert(name, value) => page.insert(name, value),
                NodeOperation::Update(name, value) => {
                    let index = self.backward_written_index(&name);
                    if index == 0 {
                        eprintln!("gada: update: no prior write for {name:?}, falls back to insert");
                        page.insert(name, value);
                    } else {
                        page.update(name, index, value);
                    }
                }
                NodeOperation::Delete(name) => {
                    let index = self.backward_written_index(&name);
                    if index == 0 {
                        eprintln!("gada: delete: no prior write for {name:?}, ignored");
                    } else {
                        page.delete(name, index);
                    }
                }
                NodeOperation::Clean => panic!("save: unexpected Clean operation"),
            }
        }
        self.pages.push(page);
    }

    #[inline]
    fn backward_written_index(&self, name: &str) -> usize {
        for (steps, page) in self.pages.iter().rev().enumerate() {
            if page
                .operations
                .iter()
                .any(|op| matches!(op, NodeOperation::Delete(n) if n == name))
            {
                return 0;
            }
            if page.written.iter().any(|w| w == name) {
                return steps + 1;
            }
        }
        0
    }

    /// 回滚日志 `times` 页：返回回滚所需的具体操作。
    ///
    /// 分发策略：当总页数超过 100，且 `times` 会使日志回退到当前长度
    /// 的前三分之一甚至更早时，重放成本高于整体清理，返回 `Clean`
    /// 后跟 `replay_to` 的净效果（一组纯 `Insert`）；否则返回
    /// `replay_back` 的逆操作。
    ///
    /// 无论走哪条路径，都会实际弹出（截断）末尾 `times` 页；
    /// `replay_to` / `replay_back` 本身不修改日志。
    /// `times` 为 0 时返回空数组且不动日志。
    pub(crate) fn restore(&mut self, times: usize) -> Vec<NodeOperation> {
        if times == 0 {
            return Vec::new();
        }

        let len = self.pages.len();
        let split = len.saturating_sub(times);
        let ops = if len > 100 && split <= len / 3 {
            let mut ops = vec![NodeOperation::Clean];
            ops.extend(self.replay_to(split));
            ops
        } else {
            self.replay_back(times)
        };
        self.pages.truncate(split);
        ops
    }

    /// 重播到 `times` 的位置：返回前 `times` 页的净效果，纯 `Insert` 的
    /// vec —— 走一遍操作，`Insert` / `Update` 写入 hash，`Delete` 从
    /// hash 移除，最后把 hash 遍历成 `Insert` 数组。
    /// `times` 为 0 时立刻返回空数组。
    pub(crate) fn replay_to(&self, times: usize) -> Vec<NodeOperation> {
        if times == 0 {
            return Vec::new();
        }
        let mut values = HashMap::<String, JsValue>::new();
        for page in &self.pages[..times] {
            for op in &page.operations {
                match op {
                    NodeOperation::Insert(name, value)
                    | NodeOperation::Update(name, value) => {
                        values.insert(name.clone(), *value);
                    }
                    NodeOperation::Delete(name) => {
                        values.remove(name);
                    }
                    NodeOperation::Clean => {}
                }
            }
        }
        values
            .into_iter()
            .map(|(name, value)| NodeOperation::Insert(name, value))
            .collect()
    }

    /// 倒叙重播 `times` 页：返回最后 `times` 页的逆操作（页序与页内
    /// 操作均逆序）—— `Insert` 取逆为 `Delete`；`Delete` / `Update`
    /// 按记录的步数回溯到先前写入的页，取该名字当时的生效值，取逆为
    /// `Insert` / `Update` 旧值。`times` 为 0 时返回空数组；不小于
    /// 总页数（恰好能清空或更长）时，直接返回 `vec![Clean]`。
    fn replay_back(&self, times: usize) -> Vec<NodeOperation> {
        if times == 0 {
            return Vec::new();
        }
        let len = self.pages.len();
        if times >= len {
            return vec![NodeOperation::Clean];
        }
        let mut ops = Vec::new();
        for position in (len - times)..len {
            let page = &self.pages[position];
            for op in page.operations.iter().rev() {
                match op {
                    NodeOperation::Insert(name, _) => {
                        ops.push(NodeOperation::Delete(name.clone()));
                    }
                    NodeOperation::Delete(name) => {
                        let value = self.backward_value(page, position, name);
                        ops.push(NodeOperation::Insert(name.clone(), *value));
                    }
                    NodeOperation::Update(name, _) => {
                        let value = self.backward_value(page, position, name);
                        ops.push(NodeOperation::Update(name.clone(), *value));
                    }
                    NodeOperation::Clean => {}
                }
            }
        }
        ops
    }

    /// 取 `page`（位于第 `position` 页）中针对 `name` 的 `Delete` /
    /// `Update` 的逆操作所需的原值：按记录时保存的步数回溯到先前
    /// 写入的页，取该名字当时的生效值。
    fn backward_value(&self, page: &OperationPage, position: usize, name: &str) -> &JsValue {
        let index = page.backward[name];
        self.pages[position - index]
            .last_written_value(name)
            .expect("backward index must point to a page writing the name")
    }
}
