//! Shared deterministic scene fixtures for the Phase 0 micro-benchmarks.
//!
//! Every file in `benches/` compiles as its own crate, so each bench that
//! needs scene geometry includes this file with
//! `#[path = "common.rs"] mod common;`. One canonical generator keeps the
//! geometry identical across binaries without relying on prose promises.

#![allow(
    dead_code,
    reason = "each bench binary uses only a subset of the shared fixtures"
)]

/// A deterministic scene point for `index`, spread over an 1800x1200 scene.
///
/// The fixed modular sequence benches the same geometry on every run with no
/// RNG and no extra dependency.
#[must_use]
pub(crate) fn scene_point(index: usize) -> (f64, f64) {
    let seed = u32::try_from(index).expect("bench scales fit in a u32");

    (
        f64::from((seed.wrapping_mul(1_543).wrapping_add(37)) % 1800),
        f64::from((seed.wrapping_mul(2_971).wrapping_add(101)) % 1200),
    )
}

/// A deterministic source/target point pair for `index`, spread over a
/// 900x600 scene.
///
/// Separate multipliers keep the two endpoints distinct while staying
/// reproducible across runs.
#[must_use]
pub(crate) fn endpoint_pair(index: usize) -> ((f64, f64), (f64, f64)) {
    let seed = u32::try_from(index).expect("bench scales fit in a u32");

    (
        (
            f64::from((seed.wrapping_mul(1_543).wrapping_add(37)) % 900),
            f64::from((seed.wrapping_mul(2_971).wrapping_add(101)) % 600),
        ),
        (
            f64::from((seed.wrapping_mul(3_917).wrapping_add(251)) % 900),
            f64::from((seed.wrapping_mul(5_279).wrapping_add(379)) % 600),
        ),
    )
}
