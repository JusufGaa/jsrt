[English](README.md) | [简体中文](README_zh.md)

[![](https://img.shields.io/crates/v/gada?style=flat-square)](https://crates.io/crates/gada)
[![](https://img.shields.io/docsrs/gada?style=flat-square)](https://docs.rs/gada/)
[![License](https://img.shields.io/badge/License-Apache%202-green.svg)](https://github.com/hanuman-rs/jsrt/blob/main/LICENSE)

**gada** 的工作区主页 —— 一个 Rust 的统一 JavaScript 运行时抽象：一套 API，可插拔的 V8 / QuickJS / JavaScriptCore 后端。用于 [hanuman](https://github.com/hanuman-rs/hanuman) 项目。

## 项目目的

在 Rust 中嵌入 JavaScript 引擎通常意味着被某一家引擎的 API 绑死。`gada` 解除了这种耦合：

- **一套 API，多种引擎** —— 只面向统一的 `Worker` 抽象编写代码，通过 Cargo feature 即可在 V8、QuickJS（以及规划中的 JavaScriptCore）之间切换。
- **工作区结构**
  - [`gada/`](gada/) —— 主库：运行时 worker、JS 值模型（`js_value`），以及多阶段 JavaScript 预处理器（`preprocessor`），负责作用域分析、代码切分与重组。
  - [`gada-macros/`](gada-macros/) — 生态配套的过程宏。
  - [`examples/`](examples/) — 可运行示例（见 [examples/README_zh.md](examples/README_zh.md)）。

```sh
cargo run -p examples --example hello --no-default-features --features quickjs
```

## 当前状态

`gada` 已发布到 [crates.io](https://crates.io/crates/gada)，API 仍在演进中。

## 路线图

路线图正在制定中，目标面向 **2027 年**。定稿后会发布在本页，敬请期待。

## 开源许可证

基于 [Apache License 2.0](LICENSE) 开源。
