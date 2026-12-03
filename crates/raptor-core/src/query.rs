//! Seam for executing implementation-pointer queries (REQ-RAP-0015/0016).
//!
//! Match regeneration and `raptor implements validate` are written against
//! this trait; raptor-cli supplies the tree-sitter engine.

use std::fmt;

/// One capture produced by running a query over one UTF-8 source file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Capture {
    /// Capture name without the leading `@`.
    pub name: String,
    /// Inclusive start offset in the source bytes.
    pub start_byte: usize,
    /// Exclusive end offset in the source bytes.
    pub end_byte: usize,
}

/// Typed failure of a query execution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueryError {
    /// The engine has no grammar for the named language.
    UnknownLanguage(String),
    /// The query does not compile for the language (maps to INVALID_QUERY).
    InvalidQuery(String),
    /// The source could not be parsed as UTF-8 or by the grammar.
    Source(String),
}

impl fmt::Display for QueryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownLanguage(name) => write!(formatter, "unknown language {name:?}"),
            Self::InvalidQuery(message) => write!(formatter, "invalid query: {message}"),
            Self::Source(message) => write!(formatter, "unreadable source: {message}"),
        }
    }
}

impl std::error::Error for QueryError {}

/// Executes a query, passed unchanged, against one source file.
pub trait QueryEngine {
    /// File extensions (without `.`) of the language's source files, or `None`
    /// when the engine has no grammar for it.
    fn extensions(&self, language: &str) -> Option<&'static [&'static str]>;

    /// Every capture of every match, in engine order; callers filter by name.
    fn captures(
        &self,
        language: &str,
        query: &str,
        source: &[u8],
    ) -> Result<Vec<Capture>, QueryError>;
}
