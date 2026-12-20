//! XML canonicalization (C14N 1.1 via moxml-rs) and comparison.

mod c14n;
mod compare;

pub use c14n::canonicalize;
pub use compare::{compare_with, compare_with_options};
