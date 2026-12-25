#![no_std]

//! Oracle Escrow contract.
//!
//! The contract source lives in `contracts/oracle-escrow/src/lib.rs`; this
//! crate-level module re-exports it so the workspace root can be used as the
//! contract entry point.

pub use oracle_escrow::*;

#[cfg(test)]
mod test;

/// Regression fixtures captured from real testnet state by
/// `tools/fork/make-fork-fixture.mjs`.
///
/// These are wired in here (rather than left orphaned under `fixtures/`) so the
/// fork snapshots are actually compiled and exercised by the test suite.
///
/// - `testnet_fork_v020`: guards against drift in the v0.2.0 testnet state
///   (escrow/oracle storage layout and balances as of the v0.2.0 deployment).
/// - `testnet_fork_v030`: guards against drift in the v0.3.0 testnet state,
///   and against unintended compatibility breaks between v0.2.0 and v0.3.0.
#[cfg(test)]
pub mod testnet_fork_v020 {
    include!("../fixtures/testnet_fork_v020.rs");
}

#[cfg(test)]
pub mod testnet_fork_v030 {
    include!("../fixtures/testnet_fork_v030.rs");
}
