[English](README.md) | [简体中文](README_zh.md)

[![](https://img.shields.io/crates/v/gada?style=flat-square)](https://crates.io/crates/gada)
[![](https://img.shields.io/docsrs/gada?style=flat-square)](https://docs.rs/gada/)
[![License](https://img.shields.io/badge/License-Apache%202-green.svg)](https://github.com/hanuman-rs/jsrt/blob/main/LICENSE)

The workspace home of **gada** — a unified JavaScript runtime abstraction for Rust: one API, pluggable V8 / QuickJS / JavaScriptCore backends. It is used by the [hanuman](https://github.com/hanuman-rs/hanuman) project.

## Purpose

Embedding a JavaScript engine in Rust usually means locking into one engine's API. `gada` removes that coupling:

- **One API, many engines** — write code against a single `Worker` abstraction and run it on V8, QuickJS, or (planned) JavaScriptCore, selected by a Cargo feature flag.
- **Workspace layout**
  - [`gada/`](gada/) — the main library: runtime workers, a JS value model (`js_value`), and a multi-stage JavaScript preprocessor (`preprocessor`) that scopes, splits and re-emits code chunks.
  - [`gada-macros/`](gada-macros/) — procedural macros for the ecosystem.
  - [`examples/`](examples/) — runnable examples (see [examples/README.md](examples/README.md)).

```sh
cargo run -p examples --example hello --no-default-features --features quickjs
```

## Status

`gada` is published on [crates.io](https://crates.io/crates/gada), but APIs are still evolving.

## Roadmap

A roadmap is being prepared and will target **2027**. It will be published here once finalized — stay tuned.

## License

Licensed under the [Apache License 2.0](LICENSE).
