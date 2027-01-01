//! Run one pointer's query over a set of files and keep only its named capture.

use raptor_core::query::{QueryEngine, QueryError};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

use crate::{code_tree::CodeTree, output::CliError, pointer_store::Pointer};

/// One distinct named-capture span: file, inclusive start, exclusive end.
pub type Span = (String, usize, usize);

pub enum ScanError {
    Query(QueryError),
    Input(CliError),
}

/// Distinct named-capture spans ordered by file and byte span. Files that are
/// not UTF-8 are skipped: only UTF-8 source files are queried.
pub fn named_spans(
    engine: &dyn QueryEngine,
    tree: &CodeTree,
    files: &[String],
    pointer: &Pointer,
) -> Result<BTreeSet<Span>, ScanError> {
    let mut spans = BTreeSet::new();
    for file in files {
        let source = tree.read(file).map_err(ScanError::Input)?;
        let found = match source_spans(engine, pointer, &source) {
            Ok(found) => found,
            // Lenient for match regeneration: only UTF-8 sources are queried.
            Err(QueryError::Source(_)) => continue,
            Err(error) => return Err(ScanError::Query(error)),
        };
        spans.extend(
            found
                .into_iter()
                .map(|(start, end)| (file.clone(), start, end)),
        );
    }
    Ok(spans)
}

/// Distinct named-capture byte spans in one source. Strict: a source that is
/// not UTF-8 or does not parse is `QueryError::Source`; callers decide.
pub fn source_spans(
    engine: &dyn QueryEngine,
    pointer: &Pointer,
    source: &[u8],
) -> Result<BTreeSet<(usize, usize)>, QueryError> {
    match engine.captures(&pointer.language, &pointer.query, source) {
        Ok(captures) => Ok(captures
            .into_iter()
            .filter(|capture| capture.name == pointer.capture)
            .map(|capture| (capture.start_byte, capture.end_byte))
            .collect()),
        Err(error) => Err(error),
    }
}

/// REQ-RAP-0015 node_hash: SHA-256 of the exact captured bytes, lowercase hex.
pub fn node_hash(captured: &[u8]) -> String {
    format!("{:x}", Sha256::digest(captured))
}
