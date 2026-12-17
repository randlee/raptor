//! Tree-sitter implementation of the pointer [`QueryEngine`]. Queries use
//! sitr's syntax (tree-sitter S-expression queries) and are passed unchanged.

use raptor_core::query::{Capture, QueryEngine, QueryError};
use tree_sitter::{Language, Parser, Query, QueryCursor, StreamingIterator};

pub struct TreeSitter;

fn grammar(language: &str) -> Option<(Language, &'static [&'static str])> {
    match language {
        "rust" => Some((tree_sitter_rust::LANGUAGE.into(), &["rs"])),
        "python" => Some((tree_sitter_python::LANGUAGE.into(), &["py", "pyi"])),
        _ => None,
    }
}

impl TreeSitter {
    /// Compile the query alone, so INVALID_QUERY does not depend on any file.
    pub fn compile(&self, language: &str, query: &str) -> Result<(), QueryError> {
        let (grammar, _) =
            grammar(language).ok_or_else(|| QueryError::UnknownLanguage(language.to_owned()))?;
        Query::new(&grammar, query)
            .map(|_| ())
            .map_err(|error| QueryError::InvalidQuery(error.to_string()))
    }
}

impl QueryEngine for TreeSitter {
    fn extensions(&self, language: &str) -> Option<&'static [&'static str]> {
        grammar(language).map(|(_, extensions)| extensions)
    }

    fn captures(
        &self,
        language: &str,
        query: &str,
        source: &[u8],
    ) -> Result<Vec<Capture>, QueryError> {
        let (grammar, _) =
            grammar(language).ok_or_else(|| QueryError::UnknownLanguage(language.to_owned()))?;
        let query = Query::new(&grammar, query)
            .map_err(|error| QueryError::InvalidQuery(error.to_string()))?;
        let text =
            std::str::from_utf8(source).map_err(|error| QueryError::Source(error.to_string()))?;
        let mut parser = Parser::new();
        parser
            .set_language(&grammar)
            .map_err(|error| QueryError::Source(error.to_string()))?;
        let tree = parser
            .parse(text, None)
            .ok_or_else(|| QueryError::Source("tree-sitter parse failed".to_owned()))?;
        let names = query.capture_names();
        let mut cursor = QueryCursor::new();
        let mut matches = cursor.matches(&query, tree.root_node(), source);
        let mut captures = Vec::new();
        while let Some(found) = matches.next() {
            for capture in found.captures() {
                captures.push(Capture {
                    name: names[capture.index as usize].to_owned(),
                    start_byte: capture.node.start_byte(),
                    end_byte: capture.node.end_byte(),
                });
            }
        }
        Ok(captures)
    }
}

/// The supported language whose grammar handles files with `extension`.
pub fn language_for_extension(extension: &str) -> Option<&'static str> {
    ["rust", "python"].into_iter().find(|language| {
        grammar(language).is_some_and(|(_, extensions)| extensions.contains(&extension))
    })
}

/// Parse UTF-8 `source` with the named grammar.
pub fn parse(language: &str, source: &[u8]) -> Result<tree_sitter::Tree, QueryError> {
    let (grammar, _) =
        grammar(language).ok_or_else(|| QueryError::UnknownLanguage(language.to_owned()))?;
    let text =
        std::str::from_utf8(source).map_err(|error| QueryError::Source(error.to_string()))?;
    let mut parser = Parser::new();
    parser
        .set_language(&grammar)
        .map_err(|error| QueryError::Source(error.to_string()))?;
    parser
        .parse(text, None)
        .ok_or_else(|| QueryError::Source("tree-sitter parse failed".to_owned()))
}
