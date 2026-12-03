//! Run one pointer's query over a set of files and keep only its named capture.

use raptor_core::query::{QueryEngine, QueryError};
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
        match engine.captures(&pointer.language, &pointer.query, &source) {
            Ok(captures) => spans.extend(
                captures
                    .into_iter()
                    .filter(|capture| capture.name == pointer.capture)
                    .map(|capture| (file.clone(), capture.start_byte, capture.end_byte)),
            ),
            Err(QueryError::Source(_)) => {}
            Err(error) => return Err(ScanError::Query(error)),
        }
    }
    Ok(spans)
}
