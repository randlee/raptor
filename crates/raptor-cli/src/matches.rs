//! `raptor implements matches` (REQ-RAP-0015): regenerate derived
//! implementation_matches by running pointer queries at a requested commit.
//! Rows come only from query execution; pointer rows are never changed.

use rusqlite::params;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::path::Path;

use crate::{
    code_tree::{CodeTree, expand},
    engine::TreeSitter,
    freshness::repository_id,
    output::CliError,
    pointer_store,
    scan::{ScanError, named_spans},
};
use raptor_core::query::QueryEngine;

#[derive(Serialize)]
pub struct PointerMatches {
    pointer_id: String,
    matches: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[derive(Serialize)]
pub struct Report {
    pub repo_id: String,
    pub commit: String,
    pub pointers: Vec<PointerMatches>,
}

impl Report {
    pub fn failed(&self) -> bool {
        self.pointers.iter().any(|pointer| pointer.error.is_some())
    }
}

pub fn regenerate(
    db: &Path,
    root: &Path,
    revision: &str,
    record: Option<&str>,
) -> Result<Report, CliError> {
    let repo_id = repository_id(root)?;
    let tree = CodeTree::at_commit(root, revision)?;
    let CodeTree::Commit { sha, .. } = &tree else {
        unreachable!("at_commit returns a commit tree")
    };
    let sha = sha.clone();
    let files = tree.files()?;
    let mut connection = pointer_store::open(db, true)?;
    let selected = pointer_store::select(&connection, db, Some(&repo_id), record)?;
    let engine = TreeSitter;
    let invalid = |error: rusqlite::Error| CliError::input("SNAPSHOT_INVALID", db, error);
    let transaction = connection.transaction().map_err(invalid)?;
    let mut pointers = Vec::new();
    for (pointer, _) in selected {
        transaction
            .execute(
                "DELETE FROM implementation_matches WHERE pointer_id = ?1 AND \"commit\" = ?2",
                params![pointer.id, sha],
            )
            .map_err(invalid)?;
        transaction
            .execute(
                "DELETE FROM match_generations WHERE pointer_id = ?1 AND \"commit\" = ?2",
                params![pointer.id, sha],
            )
            .map_err(invalid)?;
        let extensions = engine.extensions(&pointer.language).unwrap_or(&[]);
        let scoped = expand(&pointer.path_glob, &files, extensions);
        let spans = match named_spans(&engine, &tree, &scoped, &pointer) {
            Ok(spans) => spans,
            Err(ScanError::Query(error)) => {
                pointers.push(PointerMatches {
                    pointer_id: pointer.id,
                    matches: 0,
                    error: Some(error.to_string()),
                });
                continue;
            }
            Err(ScanError::Input(error)) => return Err(error),
        };
        for (file, start, end) in &spans {
            let bytes = tree.read(file)?;
            let node_hash = format!("{:x}", Sha256::digest(&bytes[*start..*end]));
            transaction
                .execute(
                    "INSERT INTO implementation_matches \
                     (pointer_id, \"commit\", file, start_byte, end_byte, node_hash) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![pointer.id, sha, file, *start as i64, *end as i64, node_hash],
                )
                .map_err(invalid)?;
        }
        transaction
            .execute(
                "INSERT OR REPLACE INTO match_generations (pointer_id, \"commit\") \
                 VALUES (?1, ?2)",
                params![pointer.id, sha],
            )
            .map_err(invalid)?;
        pointers.push(PointerMatches {
            pointer_id: pointer.id,
            matches: spans.len(),
            error: None,
        });
    }
    transaction.commit().map_err(invalid)?;
    Ok(Report {
        repo_id,
        commit: sha,
        pointers,
    })
}
