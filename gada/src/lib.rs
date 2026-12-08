//! WARNING: The API is not yet stable — use with caution
//!
//! This crate is in an early stage of development. The names, signatures
//! and semantics of all public types, traits, methods and macros may
//! change at any time without backward compatibility guarantees. Pin a
//! specific version in production and be prepared to adjust your code
//! when upgrading.
//!
//! # A Tour of gada
//!
//! `gada` is a runtime library that embeds a JavaScript engine (V8 by
//! default, QuickJS optionally). It is organized around a few core
//! concepts:
//!
//! ## 1. Initialization and creating a Worker
//!
//! Use the [`init!`](crate::init) macro to initialize the engine, then
//! the [`worker!`](crate::worker) macro to create the [`Worker`]
//! implementation matching that engine:
//!
//! ```ignore
//! gada::init!();
//! let mut worker = gada::worker!();
//! ```
//!
//! Both macros pick the backend automatically based on the target
//! platform and the `quickjs` feature.
//!
//! ## 2. Evaluating code ([`Stage`])
//!
//! [`Worker::eval`] accepts anything that implements [`Stage`]. Strings
//! implement [`Stage`] automatically via a blanket impl — that is the
//! default stage 0, so no preprocessor crate is required:
//!
//! ```ignore
//! let result: gada::js_value::JsValue = worker.eval("1 + 2");
//! ```
//!
//! The optional `gada-preprocessor` crate implements [`Stage`] for its
//! analyses (`stage1` / `stage2` / `stage3`), splitting a script into
//! several chunks; each chunk is compiled independently and executed in
//! order.
//!
//! ## 3. JavaScript value representation ([`js_value`] module)
//!
//! [`JsValue`](crate::js_value::JsValue) is a QuickJS-style 16-byte
//! tagged union: immediates (int / bool / null / undefined / float64)
//! are stored inline, while heap values (strings, bigints, objects)
//! are stored behind refcounted pointers. It is the unified vehicle
//! for passing data between the worker and the script.
//!
//! ## 4. State snapshots and restore
//!
//! The Worker keeps a stack of `globalThis` snapshots. Each snapshot holds
//! a self-contained JS replay script produced by `graph_replay`, so shared
//! references and cycles survive the rebuild:
//!
//! * [`Worker::save`] — serialize the current script state into a snapshot
//!   and push it onto the stack;
//! * [`Worker::restore`] — roll back to the latest snapshot: a fresh context
//!   is built and the snapshot's replay script is evaluated once;
//! * `snapshot_go`, below the `Worker` facade, supports jumping to any
//!   point in history by index (including negative indices).
//!
//! ## 5. Other modules
//!
//! * [`stage`] — the [`Stage`] trait: raw strings are stage 0;
//! * [`global_this`] — tracked `globalThis` state and snapshot operations;
//! * [`macros`] — the `init!` / `worker!` platform-selection macros;
//! * [`utils`] — internal string formatting helpers.
//!
//! # Typical flow
//!
//! ```ignore
//! gada::init!();
//! let mut worker = gada::worker!();
//!
//! worker.save();                       // record the current state
//! worker.eval("var x = 40 + 2");       // mutate the script state
//! worker.restore();                    // roll back; x is gone
//! ```

pub mod global_this;
pub mod macros;
pub mod worker;
pub use worker::Worker;
pub mod stage;
pub use stage::{Stage, StageOperation};
pub mod js_value;
pub mod utils;
