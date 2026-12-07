[English](README.md) | [简体中文](README_zh.md)

# gada

[![](https://img.shields.io/crates/v/gada?style=flat-square)](https://crates.io/crates/gada)
[![](https://img.shields.io/docsrs/gada?style=flat-square)](https://docs.rs/gada/)
[![License](https://img.shields.io/badge/License-Apache%202-green.svg)](https://github.com/hanuman-rs/jsrt/blob/main/LICENSE)

Rust 的统一 JavaScript 运行时抽象 —— 一套 API，可插拔的 V8 / QuickJS / JavaScriptCore 后端。

## 当前状态

`gada` 已发布到 [crates.io](https://crates.io/crates/gada)，但 API 仍在演进中：公开类型、方法的名字、签名与语义随时可能变化，不保证向后兼容。建议锁定具体版本，升级时做好调整代码的准备。

## 安装

```toml
[dependencies]
gada = "0.1"
```

默认使用 **V8** 作为 JavaScript 引擎。如需改用 **QuickJS**，请关闭默认 feature：

```toml
[dependencies]
gada = { version = "0.1", default-features = false, features = ["quickjs"] }
```

## 编译

```sh
cargo build
```

注意事项：

- **Windows**：编译 V8（默认后端）需要**管理员权限** —— V8 的构建过程需要管理员权限来搭建工具链和生成产物。如果编译报权限错误，请以管理员身份运行终端。
- **QuickJS 后端**：`cargo build --no-default-features --features quickjs`。QuickJS 不需要任何特殊权限。
- **平台支持**：V8 后端在 macOS / iOS / Android 及 Windows GNU 目标上不可用；QuickJS 后端在 macOS / iOS 上不可用。

## 运行

`gada` 是一个库，不是可执行程序。把它加入项目（或 [jsrt 工作区示例](https://github.com/hanuman-rs/jsrt)）后运行：

```sh
cargo run --example hello                                   # V8（默认）
cargo run --example hello --no-default-features --features quickjs   # QuickJS
```

## 快速上手

```rust
// 初始化引擎并创建 Worker（由 feature 决定后端）
gada::init!();
let mut worker = gada::worker!();

// 执行 JavaScript
let result: gada::js_value::JsValue = worker.eval("1 + 2");

// 快照：保存状态、修改、再回滚
worker.save();
worker.eval("var x = 40 + 2");
worker.restore(); // x 被回滚，不存在了
```

## 内容与进度

- [x] `worker` —— 统一的 `Worker` 门面，提供 **V8** 和 **QuickJS** 两个后端
- [x] `js_value` —— QuickJS 风格的 16 字节 tagged 值模型（立即数内联，堆值引用计数）
- [x] `stage` —— 交给 `Worker::eval` 的 `Stage` 契约；字符串即默认的 stage 0
- [x] `gada-preprocessor`（独立 crate）—— 多阶段 JavaScript 预处理器（作用域分析、代码切分与重组；stage 1–3）
- [x] `global_this` —— `globalThis` 状态追踪、快照与 `replay_graph` 恢复（保留共享引用与循环引用）
- [ ] JavaScriptCore 后端 —— 计划中
- [ ] 稳定 API —— 计划中

## 开源许可证

基于 [Apache License 2.0](../LICENSE) 开源。
