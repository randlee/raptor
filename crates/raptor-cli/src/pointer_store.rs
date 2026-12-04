//! Read imported pointer rows and their target records' state from a Raptor DB.

use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde::Serialize;
use std::{collections::BTreeMap, path::Path};

use crate::output::CliError;

#[derive(Clone, Debug, Serialize)]
pub struct Pointer {
    pub id: String,
    pub record_id: String,
    pub repo_id: String,
    pub path_glob: String,
    pub language: String,
    pub query: String,
    pub capture: String,
    pub expect: String,
    pub kind: String,
    pub record_hash: String,
    pub hot_path: bool,
}

/// The pointer's target as currently imported.
pub enum Target {
    Absent,
    Present(Option<String>),
}

pub fn open(path: &Path, writable: bool) -> Result<Connection, CliError> {
    if !path.is_file() {
        return Err(CliError::input(
            "SNAPSHOT_UNREADABLE",
            path,
            "no such database file",
        ));
    }
    let flags = if writable {
        OpenFlags::SQLITE_OPEN_READ_WRITE
    } else {
        OpenFlags::SQLITE_OPEN_READ_ONLY
    };
    let connection = Connection::open_with_flags(path, flags | OpenFlags::SQLITE_OPEN_NO_MUTEX)
        .map_err(|error| CliError::input("SNAPSHOT_INVALID", path, error))?;
    connection
        .execute_batch("PRAGMA foreign_keys = ON")
        .map_err(|error| CliError::input("SNAPSHOT_INVALID", path, error))?;
    Ok(connection)
}

/// Pointers selected by the optional filters (intersected), ordered by id.
pub fn select(
    connection: &Connection,
    path: &Path,
    repo: Option<&str>,
    record: Option<&str>,
) -> Result<Vec<(Pointer, Target)>, CliError> {
    let invalid = |error: rusqlite::Error| CliError::input("SNAPSHOT_INVALID", path, error);
    let mut statement = connection
        .prepare(
            "SELECT id, record_id, repo_id, path_glob, language, query, capture, expect, kind, \
             record_hash, hot_path FROM implementation_pointers \
             WHERE (?1 IS NULL OR repo_id = ?1) AND (?2 IS NULL OR record_id = ?2) ORDER BY id",
        )
        .map_err(invalid)?;
    let pointers = statement
        .query_map((repo, record), |row| {
            Ok(Pointer {
                id: row.get(0)?,
                record_id: row.get(1)?,
                repo_id: row.get(2)?,
                path_glob: row.get(3)?,
                language: row.get(4)?,
                query: row.get(5)?,
                capture: row.get(6)?,
                expect: row.get(7)?,
                kind: row.get(8)?,
                record_hash: row.get(9)?,
                hot_path: row.get(10)?,
            })
        })
        .map_err(invalid)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(invalid)?;
    let mut targets = BTreeMap::new();
    for pointer in &pointers {
        if targets.contains_key(&pointer.record_id) {
            continue;
        }
        let exists: bool = connection
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM requirements WHERE id = ?1 \
                 UNION ALL SELECT 1 FROM decisions WHERE id = ?1)",
                [&pointer.record_id],
                |row| row.get(0),
            )
            .map_err(invalid)?;
        let hash: Option<String> = connection
            .query_row(
                "SELECT record_hash FROM record_inventory WHERE record_id = ?1",
                [&pointer.record_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(invalid)?;
        targets.insert(pointer.record_id.clone(), (exists, hash));
    }
    Ok(pointers
        .into_iter()
        .map(|pointer| {
            let (exists, hash) = targets[&pointer.record_id].clone();
            let target = if exists {
                Target::Present(hash)
            } else {
                Target::Absent
            };
            (pointer, target)
        })
        .collect())
}
