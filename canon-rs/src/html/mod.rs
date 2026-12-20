//! HTML canonical form and comparison (the Ruby `canon` gem's
//! `Html` / `Html4` / `Html5` formats).
//!
//! The canonical form mirrors `Canon::Formatters::HtmlFormatterBase`:
//! parse through the leptris HTML engine, sort element attributes by
//! name, normalize text-node whitespace (collapse runs, keep one space
//! between block elements, drop the rest, except inside the
//! whitespace-sensitive elements pre/code/textarea/script/style),
//! serialize, then fold block-element spacing.

mod compare;
mod formatter;

pub use compare::{compare_with, compare_with_options};
pub use formatter::canonical_form;
