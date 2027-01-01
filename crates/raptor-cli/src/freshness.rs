//! `raptor implements freshness` (REQ-RAP-0017): a read-only comparison of a
//! snapshot's source stamp with the records repository's current source
//! digests and working-tree HEAD. It never writes, deletes or regenerates.

use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use crate::{output::CliError, selection::selected_paths};

/// Which snapshot format holds the stamp.
pub enum Snapshot {
    Index(PathBuf),
    Db(PathBuf),
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Fresh,
    Stale,
}

#[derive(Serialize)]
pub struct Freshness {
    pub repo_id: String,
    pub state: State,
    pub differing_paths: Vec<String>,
    pub recorded_commit: Option<String>,
    pub current_commit: String,
    pub remedy: Option<String>,
}

#[derive(Deserialize)]
struct SourceDigest {
    path: String,
    sha256: String,
}

struct Stamp {
    commit: String,
    sources: Vec<SourceDigest>,
}

pub fn check(records_root: &Path, snapshot: &Snapshot) -> Result<Freshness, CliError> {
    let repo_id = repository_id(records_root)?;
    let stamp = match snapshot {
        Snapshot::Index(path) => index_stamp(path, &repo_id)?,
        Snapshot::Db(path) => db_stamp(path, &repo_id)?,
    };
    let current_commit = head(records_root)?;
    let recorded: BTreeMap<String, String> = stamp
        .iter()
        .flat_map(|stamp| &stamp.sources)
        .map(|digest| (digest.path.clone(), digest.sha256.clone()))
        .collect();
    let mut current = BTreeMap::new();
    for path in selected_paths(records_root)? {
        let digest = fs::read(records_root.join(&path))
            .ok()
            .map(|bytes| format!("{:x}", Sha256::digest(bytes)));
        current.insert(path, digest);
    }
    let mut differing: Vec<String> = current
        .iter()
        .filter(|(path, digest)| digest.is_none() || recorded.get(*path) != digest.as_ref())
        .map(|(path, _)| path.clone())
        .chain(
            recorded
                .keys()
                .filter(|path| !current.contains_key(*path))
                .cloned(),
        )
        .collect();
    differing.sort();
    let recorded_commit = stamp.map(|stamp| stamp.commit);
    let fresh = differing.is_empty() && recorded_commit.as_deref() == Some(current_commit.as_str());
    Ok(Freshness {
        repo_id,
        state: if fresh { State::Fresh } else { State::Stale },
        differing_paths: differing,
        recorded_commit,
        current_commit,
        remedy: (!fresh).then(|| {
            "Snapshot is stale; re-run the deliberate repository import to regenerate it. \
             Nothing was changed."
                .to_owned()
        }),
    })
}

pub(crate) fn repository_id(root: &Path) -> Result<String, CliError> {
    let path = root.join(".raptor/identity.json");
    let text = fs::read_to_string(&path)
        .map_err(|error| CliError::input("IDENTITY_UNREADABLE", &path, error))?;
    let value: serde_json::Value = serde_json::from_str(&text)
        .map_err(|error| CliError::input("IDENTITY_INVALID", &path, error))?;
    value["repository_id"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| CliError::input("IDENTITY_INVALID", &path, "missing repository_id"))
}

fn head(root: &Path) -> Result<String, CliError> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["rev-parse", "HEAD"])
        .stdin(Stdio::null())
        .output()
        .map_err(|error| CliError::input("COMMIT_UNREADABLE", root, error))?;
    if !output.status.success() {
        return Err(CliError::input(
            "COMMIT_UNREADABLE",
            root,
            String::from_utf8_lossy(&output.stderr).trim(),
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn index_stamp(path: &Path, repo_id: &str) -> Result<Option<Stamp>, CliError> {
    let text = fs::read_to_string(path)
        .map_err(|error| CliError::input("SNAPSHOT_UNREADABLE", path, error))?;
    let value: serde_json::Value = serde_json::from_str(&text)
        .map_err(|error| CliError::input("SNAPSHOT_INVALID", path, error))?;
    let stamps = value["source_stamps"]
        .as_array()
        .ok_or_else(|| CliError::input("SNAPSHOT_INVALID", path, "missing source_stamps array"))?;
    stamps
        .iter()
        .find(|stamp| stamp["repo_id"] == repo_id)
        .map(|stamp| {
            let commit = stamp["repo_commit"]
                .as_str()
                .ok_or_else(|| CliError::input("SNAPSHOT_INVALID", path, "missing repo_commit"))?;
            let sources = serde_json::from_value(stamp["sources"].clone())
                .map_err(|error| CliError::input("SNAPSHOT_INVALID", path, error))?;
            Ok(Stamp {
                commit: commit.to_owned(),
                sources,
            })
        })
        .transpose()
}

fn db_stamp(path: &Path, repo_id: &str) -> Result<Option<Stamp>, CliError> {
    if !path.is_file() {
        return Err(CliError::input(
            "SNAPSHOT_UNREADABLE",
            path,
            "no such database file",
        ));
    }
    let invalid = |error: rusqlite::Error| CliError::input("SNAPSHOT_INVALID", path, error);
    let connection = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(invalid)?;
    let row: Option<(String, String)> = connection
        .query_row(
            "SELECT repo_commit, sources FROM source_stamps WHERE repo_id = ?1",
            [repo_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(invalid)?;
    row.map(|(commit, sources)| {
        let sources = serde_json::from_str(&sources)
            .map_err(|error| CliError::input("SNAPSHOT_INVALID", path, error))?;
        Ok(Stamp { commit, sources })
    })
    .transpose()
}
