[English](README.md) | [简体中文](README_zh.md)

# gada

[![](https://img.shields.io/crates/v/gada?style=flat-square)](https://crates.io/crates/gada)
[![](https://img.shields.io/docsrs/gada?style=flat-square)](https://docs.rs/gada/)
[![License](https://img.shields.io/badge/License-Apache%202-green.svg)](https://github.com/hanuman-rs/jsrt/blob/main/LICENSE)

A unified JavaScript runtime abstraction for Rust — one API, pluggable V8 / QuickJS / JavaScriptCore backends.

## Status

`gada` is published on [crates.io](https://crates.io/crates/gada), but APIs are still evolving: names, signatures and semantics of public types may change without backward-compatibility guarantees. Pin a specific version and be prepared to adjust your code when upgrading.

## Installation

```toml
[dependencies]
gada = "0.1"
```

By default `gada` uses **V8** as its JavaScript engine. To use **QuickJS** instead, disable the default features:

```toml
[dependencies]
gada = { version = "0.1", default-features = false, features = ["quickjs"] }
```

## Building

```sh
cargo build
```

Notes:

- **Windows**: building V8 (the default backend) requires **administrator privileges** — the V8 build process needs them to set up its toolchain and artifacts. If the build fails with permission errors, run your terminal as administrator.
- **QuickJS backend**: `cargo build --no-default-features --features quickjs`. QuickJS does not require any special privileges.
- **Platform support**: the V8 backend is unavailable on macOS / iOS / Android and on Windows GNU targets; the QuickJS backend is unavailable on macOS / iOS.

## Running

`gada` is a library, not an executable. Add it to a project (or the [jsrt workspace examples](https://github.com/hanuman-rs/jsrt)) and run:

```sh
cargo run --example hello                                   # V8 (default)
cargo run --example hello --no-default-features --features quickjs   # QuickJS
```

## Quick start

```rust
// Initialize the engine and create a Worker (backend chosen by feature flag)
gada::init!();
let mut worker = gada::worker!();

// Evaluate JavaScript
let result: gada::js_value::JsValue = worker.eval("1 + 2");

// Snapshots: save state, mutate, then roll back
worker.save();
worker.eval("var x = 40 + 2");
worker.restore(); // x is gone again
```

## What's inside / Progress

- [x] `worker` — unified `Worker` facade with **V8** and **QuickJS** backends
- [x] `js_value` — QuickJS-style 16-byte tagged value model (immediates inline, heap values refcounted)
- [x] `stage` — the `Stage` contract handed to `Worker::eval`; plain strings are the default stage 0
- [x] `gada-preprocessor` (separate crate) — multi-stage JavaScript preprocessor (scope analysis, chunk splitting, re-emission; stages 1–3)
- [x] `global_this` — tracked `globalThis` state, snapshots and `replay_graph` restore (preserves shared references and cycles)
- [ ] JavaScriptCore backend — planned
- [ ] Stable API — planned

## License

Licensed under the [Apache License 2.0](../LICENSE).
