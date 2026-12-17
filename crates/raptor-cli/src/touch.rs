//! `raptor implements touch` (REQ-RAP-0019): report, read-only, which
//! hot-path pins a code change `<base>..<head>` touches. Touched pins are
//! data: every completed comparison succeeds. Recorded match hashes are the
//! baseline; only changed head files matching a hot pointer glob are parsed.

use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    process::{Command, Stdio},
};

use crate::{
    code_tree::{CodeTree, expand},
    engine::TreeSitter,
    freshness::{self, Snapshot, State, repository_id},
    output::CliError,
    pointer_store::{self, Pointer},
    scan::{node_hash, source_spans},
};
use raptor_core::query::{QueryEngine, QueryError};

/// One captured node: byte span and SHA-256 of its exact bytes.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Node {
    pub start_byte: usize,
    pub end_byte: usize,
    pub node_hash: String,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct TouchedPin {
    pub record_id: String,
    pub file: String,
    pub pointer_id: String,
    pub repo_id: String,
    /// The baseline commit whose recorded matches were compared.
    pub baseline_commit: String,
    /// Recorded captures with no equal-hash capture at head.
    pub recorded: Vec<Node>,
    /// Head captures with no equal-hash recorded capture.
    pub head: Vec<Node>,
}

#[derive(Serialize)]
pub struct Report {
    pub repo_id: String,
    pub base: String,
    pub head: String,
    pub touched_pins: Vec<TouchedPin>,
    /// Selected pins whose compared baseline generation is not at `base`.
    pub baselines_not_at_base: Vec<BaselineNote>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct BaselineNote {
    pub pointer_id: String,
    pub record_id: String,
    pub baseline_commit: String,
}

/// A hot pointer with its recorded baseline matches, grouped by file.
pub struct Pin {
    pub pointer: Pointer,
    pub baseline_commit: String,
    pub recorded: BTreeMap<String, Vec<Node>>,
}

#[derive(Deserialize)]
struct MatchRow {
    pointer_id: String,
    commit: String,
    file: String,
    start_byte: usize,
    end_byte: usize,
    node_hash: String,
}

#[derive(Deserialize)]
struct GenerationRow {
    pointer_id: String,
    commit: String,
}

#[derive(Deserialize)]
struct PointerRow {
    id: String,
    record_id: String,
    repo_id: String,
    path_glob: String,
    language: String,
    query: String,
    capture: String,
    expect: String,
    kind: String,
    record_hash: String,
    hot_path: bool,
}

pub fn run(
    records_root: &Path,
    repo_root: &Path,
    snapshot: &Snapshot,
    base: &str,
    head: &str,
    record: Option<&str>,
) -> Result<Report, CliError> {
    let fresh = freshness::check(records_root, snapshot)?;
    if fresh.state == State::Stale {
        return Err(CliError {
            code: "SNAPSHOT_STALE",
            message: format!(
                "the snapshot is stale for {}: {} differing path(s), recorded commit {}, \
                 current commit {}",
                fresh.repo_id,
                fresh.differing_paths.len(),
                fresh.recorded_commit.as_deref().unwrap_or("none"),
                fresh.current_commit
            ),
            action: "Regenerate the snapshot: run the repository import (scripts/repo_import.py), \
                     then `raptor implements matches`, then re-import to refresh the index; \
                     nothing was changed."
                .to_owned(),
            details: Some(serde_json::json!({
                "repo_id": fresh.repo_id,
                "differing_paths": fresh.differing_paths,
                "recorded_commit": fresh.recorded_commit,
                "current_commit": fresh.current_commit,
            })),
        });
    }
    let repo_id = repository_id(repo_root)?;
    let base = resolve(repo_root, base)?;
    let head = resolve(repo_root, head)?;
    let (pointers, matches, generations) = match snapshot {
        Snapshot::Db(path) => load_db(path, &repo_id, record)?,
        Snapshot::Index(path) => load_index(path, &repo_id, record)?,
    };
    let pins = baseline(pointers, matches, generations, &base)?;
    let baselines_not_at_base = pins
        .iter()
        .filter(|pin| pin.baseline_commit != base)
        .map(|pin| BaselineNote {
            pointer_id: pin.pointer.id.clone(),
            record_id: pin.pointer.record_id.clone(),
            baseline_commit: pin.baseline_commit.clone(),
        })
        .collect();
    let touched_pins = if pins.is_empty() {
        Vec::new()
    } else {
        let changed = changed_paths(repo_root, &base, &head)?;
        let tree = CodeTree::Commit {
            root: repo_root.to_owned(),
            sha: head.clone(),
        };
        let present: BTreeSet<String> = tree.files()?.into_iter().collect();
        compare(&TreeSitter, &pins, &changed, |file| {
            if present.contains(file) {
                tree.read(file).map(Some)
            } else {
                Ok(None)
            }
        })?
    };
    Ok(Report {
        repo_id,
        base,
        head,
        touched_pins,
        baselines_not_at_base,
    })
}

/// Compare each pin's recorded hashes with head captures in the changed files
/// its glob selects. `read` returns a head file's bytes, or None when the file
/// is absent at head (an empty capture set). Only those files are queried.
pub fn compare(
    engine: &dyn QueryEngine,
    pins: &[Pin],
    changed: &[String],
    read: impl Fn(&str) -> Result<Option<Vec<u8>>, CliError>,
) -> Result<Vec<TouchedPin>, CliError> {
    let mut touched = Vec::new();
    for pin in pins {
        let pointer = &pin.pointer;
        let extensions = engine.extensions(&pointer.language).unwrap_or(&[]);
        for file in expand(&pointer.path_glob, changed, extensions) {
            let head = match read(&file)? {
                None => Vec::new(),
                Some(bytes) => captures(engine, pointer, &file, &bytes)?,
            };
            let recorded = pin.recorded.get(&file).cloned().unwrap_or_default();
            let (recorded, head) = unmatched(recorded, head);
            if !recorded.is_empty() || !head.is_empty() {
                touched.push(TouchedPin {
                    record_id: pointer.record_id.clone(),
                    file,
                    pointer_id: pointer.id.clone(),
                    repo_id: pointer.repo_id.clone(),
                    baseline_commit: pin.baseline_commit.clone(),
                    recorded,
                    head,
                });
            }
        }
    }
    touched.sort_by(|a, b| {
        (&a.record_id, &a.file, &a.pointer_id).cmp(&(&b.record_id, &b.file, &b.pointer_id))
    });
    Ok(touched)
}

/// Remove equal hashes pairwise (multiset difference); return the leftovers.
fn unmatched(mut recorded: Vec<Node>, head: Vec<Node>) -> (Vec<Node>, Vec<Node>) {
    let mut extra = Vec::new();
    for node in head {
        match recorded
            .iter()
            .position(|old| old.node_hash == node.node_hash)
        {
            Some(index) => {
                recorded.remove(index);
            }
            None => extra.push(node),
        }
    }
    recorded.sort();
    extra.sort();
    (recorded, extra)
}

fn captures(
    engine: &dyn QueryEngine,
    pointer: &Pointer,
    file: &str,
    source: &[u8],
) -> Result<Vec<Node>, CliError> {
    let spans = source_spans(engine, pointer, source).map_err(|error| match error {
        QueryError::Source(_) => CliError {
            code: "CODE_UNREADABLE",
            message: format!(
                "{file} at the fixed SHA for pointer {}: {error}",
                pointer.id
            ),
            action: "The head file is not UTF-8 source the grammar can parse; fix the file \
                     or narrow path_glob. Nothing was changed."
                .to_owned(),
            details: Some(serde_json::json!({ "file": file, "pointer_id": pointer.id })),
        },
        error => CliError {
            code: "QUERY_FAILED",
            message: format!("pointer {}: {error}", pointer.id),
            action: "Correct the pointer query or language; nothing was changed.".to_owned(),
            details: None,
        },
    })?;
    Ok(spans
        .into_iter()
        .map(|(start, end)| Node {
            start_byte: start,
            end_byte: end,
            node_hash: node_hash(&source[start..end]),
        })
        .collect())
}

/// Choose each hot pointer's baseline generation: the one at `base` when
/// recorded, otherwise its only generation. None or several is an error.
fn baseline(
    pointers: Vec<Pointer>,
    matches: Vec<MatchRow>,
    generations: Vec<GenerationRow>,
    base: &str,
) -> Result<Vec<Pin>, CliError> {
    let mut by_pointer: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for row in &generations {
        by_pointer
            .entry(&row.pointer_id)
            .or_default()
            .insert(&row.commit);
    }
    let mut pins = Vec::new();
    for pointer in pointers {
        let commits = by_pointer.get(pointer.id.as_str());
        let commit = match commits {
            None => {
                return Err(CliError {
                    code: "BASELINE_MISSING",
                    message: format!(
                        "hot pointer {} ({}) has no generated matches baseline",
                        pointer.id, pointer.record_id
                    ),
                    action: "Run `raptor implements matches` at the verified commit to record \
                             the baseline; nothing was changed."
                        .to_owned(),
                    details: None,
                });
            }
            Some(commits) if commits.contains(base) => base.to_owned(),
            Some(commits) if commits.len() == 1 => (*commits.iter().next().unwrap()).to_owned(),
            Some(commits) => {
                return Err(CliError {
                    code: "BASELINE_AMBIGUOUS",
                    message: format!(
                        "hot pointer {} has matches at {} commits and none is the base commit",
                        pointer.id,
                        commits.len()
                    ),
                    action: "Keep one matches generation for the pointer, or pass the base \
                             commit that has one; nothing was changed."
                        .to_owned(),
                    details: Some(serde_json::json!({ "commits": commits })),
                });
            }
        };
        let mut recorded: BTreeMap<String, Vec<Node>> = BTreeMap::new();
        for row in matches
            .iter()
            .filter(|row| row.pointer_id == pointer.id && row.commit == commit)
        {
            recorded.entry(row.file.clone()).or_default().push(Node {
                start_byte: row.start_byte,
                end_byte: row.end_byte,
                node_hash: row.node_hash.clone(),
            });
        }
        pins.push(Pin {
            pointer,
            baseline_commit: commit,
            recorded,
        });
    }
    Ok(pins)
}

type Loaded = (Vec<Pointer>, Vec<MatchRow>, Vec<GenerationRow>);

fn load_db(path: &Path, repo_id: &str, record: Option<&str>) -> Result<Loaded, CliError> {
    let connection = pointer_store::open(path, false)?;
    let pointers: Vec<Pointer> = pointer_store::select(&connection, path, Some(repo_id), record)?
        .into_iter()
        .map(|(pointer, _)| pointer)
        .filter(|pointer| pointer.hot_path)
        .collect();
    let invalid = |error: rusqlite::Error| CliError::input("SNAPSHOT_INVALID", path, error);
    let mut statement = connection
        .prepare(
            "SELECT pointer_id, \"commit\", file, start_byte, end_byte, node_hash \
             FROM implementation_matches",
        )
        .map_err(invalid)?;
    let matches = statement
        .query_map([], |row| {
            Ok(MatchRow {
                pointer_id: row.get(0)?,
                commit: row.get(1)?,
                file: row.get(2)?,
                start_byte: row.get::<_, i64>(3)? as usize,
                end_byte: row.get::<_, i64>(4)? as usize,
                node_hash: row.get(5)?,
            })
        })
        .map_err(invalid)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(invalid)?;
    let mut statement = connection
        .prepare("SELECT pointer_id, \"commit\" FROM match_generations")
        .map_err(invalid)?;
    let generations = statement
        .query_map([], |row| {
            Ok(GenerationRow {
                pointer_id: row.get(0)?,
                commit: row.get(1)?,
            })
        })
        .map_err(invalid)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(invalid)?;
    Ok((pointers, matches, generations))
}

fn load_index(path: &Path, repo_id: &str, record: Option<&str>) -> Result<Loaded, CliError> {
    let text = fs::read_to_string(path)
        .map_err(|error| CliError::input("SNAPSHOT_UNREADABLE", path, error))?;
    let mut value: serde_json::Value = serde_json::from_str(&text)
        .map_err(|error| CliError::input("SNAPSHOT_INVALID", path, error))?;
    let mut take = |key: &str| -> Result<serde_json::Value, CliError> {
        value
            .get_mut(key)
            .map(serde_json::Value::take)
            .ok_or_else(|| CliError::input("SNAPSHOT_INVALID", path, format!("missing {key}")))
    };
    let invalid = |error: serde_json::Error| CliError::input("SNAPSHOT_INVALID", path, error);
    let pointers: Vec<PointerRow> =
        serde_json::from_value(take("implementation_pointers")?).map_err(invalid)?;
    let matches: Vec<MatchRow> =
        serde_json::from_value(take("implementation_matches")?).map_err(invalid)?;
    let generations: Vec<GenerationRow> =
        serde_json::from_value(take("match_generations")?).map_err(invalid)?;
    let mut pointers: Vec<Pointer> = pointers
        .into_iter()
        .filter(|row| {
            row.hot_path && row.repo_id == repo_id && record.is_none_or(|id| row.record_id == id)
        })
        .map(|row| Pointer {
            id: row.id,
            record_id: row.record_id,
            repo_id: row.repo_id,
            path_glob: row.path_glob,
            language: row.language,
            query: row.query,
            capture: row.capture,
            expect: row.expect,
            kind: row.kind,
            record_hash: row.record_hash,
            hot_path: row.hot_path,
        })
        .collect();
    pointers.sort_by(|a, b| a.id.cmp(&b.id));
    Ok((pointers, matches, generations))
}

fn git(root: &Path, args: &[&str]) -> Result<Vec<u8>, CliError> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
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
    Ok(output.stdout)
}

fn resolve(root: &Path, revision: &str) -> Result<String, CliError> {
    let spec = format!("{revision}^{{commit}}");
    let sha = git(root, &["rev-parse", "--verify", "--quiet", &spec])?;
    Ok(String::from_utf8_lossy(&sha).trim().to_owned())
}

/// Changed paths with removed paths and both sides of moves (no renames).
fn changed_paths(root: &Path, base: &str, head: &str) -> Result<Vec<String>, CliError> {
    let range = format!("{base}..{head}");
    let listing = git(
        root,
        &["diff", "--name-only", "--no-renames", "-z", &range, "--"],
    )?;
    let mut paths: Vec<String> = listing
        .split(|byte| *byte == 0)
        .filter(|name| !name.is_empty())
        .map(|name| String::from_utf8_lossy(name).into_owned())
        .collect();
    paths.sort();
    paths.dedup();
    Ok(paths)
}

#[cfg(test)]
mod tests {
    use super::*;
    use raptor_core::query::Capture;
    use std::cell::RefCell;

    /// Records each source it is asked to query, then delegates to tree-sitter.
    struct Recording(RefCell<Vec<Vec<u8>>>);

    impl QueryEngine for Recording {
        fn extensions(&self, language: &str) -> Option<&'static [&'static str]> {
            TreeSitter.extensions(language)
        }
        fn captures(
            &self,
            language: &str,
            query: &str,
            source: &[u8],
        ) -> Result<Vec<Capture>, QueryError> {
            self.0.borrow_mut().push(source.to_vec());
            TreeSitter.captures(language, query, source)
        }
    }

    fn pin(glob: &str, recorded: &[(&str, &str)]) -> Pin {
        let mut files: BTreeMap<String, Vec<Node>> = BTreeMap::new();
        for (file, text) in recorded {
            files.entry((*file).to_owned()).or_default().push(Node {
                start_byte: 0,
                end_byte: text.len(),
                node_hash: node_hash(text.as_bytes()),
            });
        }
        Pin {
            pointer: Pointer {
                id: "ptr-hot".to_owned(),
                record_id: "NFR-FIX-0001".to_owned(),
                repo_id: "urn:r".to_owned(),
                path_glob: glob.to_owned(),
                language: "rust".to_owned(),
                query: "(function_item name: (identifier) @n (#eq? @n \"hot\")) @item".to_owned(),
                capture: "item".to_owned(),
                expect: "at_least_one".to_owned(),
                kind: "implementation".to_owned(),
                record_hash: "a".repeat(64),
                hot_path: true,
            },
            baseline_commit: "c0".to_owned(),
            recorded: files,
        }
    }

    #[test]
    fn only_changed_head_files_matching_the_glob_are_queried() {
        let engine = Recording(RefCell::new(Vec::new()));
        let pins = [pin("src/hot.rs", &[("src/hot.rs", "fn hot() {}")])];
        let changed = [
            "README.md".to_owned(),
            "src/hot.rs".to_owned(),
            "src/x.rs".to_owned(),
        ];
        let touched = compare(&engine, &pins, &changed, |file| {
            assert_eq!(file, "src/hot.rs", "only the matching file is read");
            Ok(Some(b"\nfn hot() {}\n".to_vec()))
        })
        .unwrap();
        assert!(touched.is_empty(), "a span shift alone is not a touch");
        assert_eq!(*engine.0.borrow(), [b"\nfn hot() {}\n".to_vec()]);
    }

    #[test]
    fn multiset_comparison_detects_changed_added_removed_and_duplicates() {
        let engine = TreeSitter;
        let pins = [pin(
            "src/*.rs",
            &[
                ("src/a.rs", "fn hot() {}"),
                ("src/a.rs", "fn hot() {}"),
                ("src/gone.rs", "fn hot() {}"),
            ],
        )];
        let changed = [
            "src/a.rs".to_owned(),
            "src/gone.rs".to_owned(),
            "src/new.rs".to_owned(),
        ];
        let touched = compare(&engine, &pins, &changed, |file| {
            Ok(match file {
                // One duplicate removed: a touch even though the hash still exists.
                "src/a.rs" => Some(b"fn hot() {}\n".to_vec()),
                "src/new.rs" => Some(b"fn hot() { 1; }\n".to_vec()),
                _ => None,
            })
        })
        .unwrap();
        let summary: Vec<(&str, usize, usize)> = touched
            .iter()
            .map(|pin| (pin.file.as_str(), pin.recorded.len(), pin.head.len()))
            .collect();
        assert_eq!(
            summary,
            [
                ("src/a.rs", 1, 0),
                ("src/gone.rs", 1, 0),
                ("src/new.rs", 0, 1)
            ]
        );
    }

    #[test]
    fn missing_generation_is_an_error_not_an_empty_baseline() {
        let pointer = pin("src", &[]).pointer;
        let error = match baseline(vec![pointer.clone()], Vec::new(), Vec::new(), "b") {
            Err(error) => error,
            Ok(_) => panic!("missing baseline accepted"),
        };
        assert_eq!(error.code, "BASELINE_MISSING");
        let generations = vec![GenerationRow {
            pointer_id: pointer.id.clone(),
            commit: "c0".to_owned(),
        }];
        let pins = baseline(vec![pointer], Vec::new(), generations, "b").unwrap();
        assert!(
            pins[0].recorded.is_empty(),
            "a generated empty set is valid"
        );
    }
}
