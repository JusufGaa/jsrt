//! Multi-stage JavaScript source preprocessor: scope mapping
//! ([`stage1`]), function / purity / globals analysis ([`stage2`]) and
//! code chunking ([`stage3`]).
//!
//! Every stage implements [`gada::Stage`], so its output can be handed
//! straight to a [`gada::Worker`]. The trait itself lives in `gada`:
//! plain strings are the default stage 0, and this crate is optional.

pub mod stage1;
pub mod stage2;
pub mod stage3;
pub mod utils;
