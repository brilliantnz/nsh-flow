//! nsh-flow: a flow/graph canvas library for NSH apps.
//!
//! One Rust implementation, two entries:
//! - TSX: `import { ... } from "nsh-flow"`
//! - Rust: `use nsh_flow::{...}`

use nsh_core::prelude::*;

/// The library's UI set: what TSX imports from `nsh-flow`.
#[native_module("nsh-flow")]
fn native(_registry: &mut Registry) {}
