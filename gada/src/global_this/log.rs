//! 快照栈：每张快照保存足以重建 `globalThis` 的 JS 代码与状态镜像。
//!
//! 引擎的 `clean()` 会重建整个 context，旧 `JsValue` 句柄随即失效，
//! 所以重建必须走「序列化成 JS 源码 → eval」这条路。既然重建成本
//! 无论如何都跑不掉，就不需要增量操作日志和逆操作回溯——直接把
//! 重建代码本身当作快照存下来，跳转时 eval 一次即可。

use crate::global_this::GlobalThis;

/// 一张自包含的快照。
///
/// `code` 在干净 context 中 eval 后即可重建拍摄时刻的 `globalThis`
///（`graph_replay` 保证共享引用与环不丢失）；`state` 是与之一致的
/// Rust 侧追踪镜像。
pub(crate) struct Snapshot {
    code: String,
    state: GlobalThis,
}

impl Snapshot {
    pub(crate) fn new(code: String, state: GlobalThis) -> Self {
        Self { code, state }
    }

    pub(crate) fn code(&self) -> &str {
        &self.code
    }

    pub(crate) fn state(&self) -> &GlobalThis {
        &self.state
    }
}

/// 追加式的快照栈；`snapshot_go` 会截断到目标位置。
pub(crate) struct SnapshotStack {
    snapshots: Vec<Snapshot>,
}

impl SnapshotStack {
    pub(crate) fn new() -> Self {
        Self {
            snapshots: Vec::new(),
        }
    }

    /// 解析 `isize` 索引：正数从头数，负数从尾数（Python 风格）。
    /// 越界返回 `None`，调用方据此保持 worker 不变。
    pub(crate) fn resolve_index(&self, index: isize) -> Option<usize> {
        let len = self.snapshots.len() as isize;
        let resolved = if index < 0 { len + index } else { index };
        if resolved < 0 || resolved >= len {
            None
        } else {
            Some(resolved as usize)
        }
    }

    pub(crate) fn get(&self, index: usize) -> Option<&Snapshot> {
        self.snapshots.get(index)
    }

    pub(crate) fn push(&mut self, snapshot: Snapshot) {
        self.snapshots.push(snapshot);
    }

    /// 丢弃 `len` 之后的快照，保留 `[0, len)`。
    pub(crate) fn truncate(&mut self, len: usize) {
        self.snapshots.truncate(len);
    }
}
