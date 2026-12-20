//! XML canonicalization (C14N 1.1 via leptris) and comparison.

mod c14n;
mod compare;

pub use c14n::canonicalize;
pub(crate) use compare::compare_documents;
pub use compare::{compare_with, compare_with_options, XmlComparison};
