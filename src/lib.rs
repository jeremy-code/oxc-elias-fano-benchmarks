//! `oxc-elias-fano-benchmarks`
//!
//! Benchmarks and memory profiling comparing `oxc`'s `main` (`Vec<Translation>`, commit `d791631d40`)
//! against `jeremy-code/oxc` branch `dev/elias-fano` (`NonAsciiIndex` / `EliasFano`, commit `8ebcf3752b7f`).

#![allow(clippy::all, dead_code)]

pub mod alloc_tracker;
pub mod ast_visitor;
pub mod fixtures;
pub mod impls;
pub mod workload;

// Re-export internal modules at crate root so verbatim `elias_fano.rs` and `non_ascii_index.rs`
// (`use crate::bit_vec::...` / `use crate::elias_fano::...`) compile unmodified.
pub(crate) use impls::elias_fano::bit_vec;
pub(crate) use impls::elias_fano::elias_fano;
