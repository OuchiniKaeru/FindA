mod engine;
mod query;

pub use crate::models::{MatchKind, ValidatedQuery};
pub use engine::SearchEngine;
pub use query::validate;
