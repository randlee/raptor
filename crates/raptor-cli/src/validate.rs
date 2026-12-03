//! `raptor implements validate` (REQ-RAP-0016): one primary result per
//! selected pointer, read-only over the DB, pointer files and code.

use serde::Serialize;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use crate::{
    code_tree::{CodeTree, expand},
    engine::TreeSitter,
    freshness::repository_id,
    output::CliError,
    pointer_store::{self, Pointer, Target},
    scan::{ScanError, Span, named_spans},
};
use raptor_core::query::QueryEngine;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Outcome {
    Ok,
    NoMatch,
    Moved,
    Ambiguous,
    RecordChanged,
    InvalidQuery,
    DanglingReference,
}

#[derive(Serialize)]
pub struct Match {
    file: String,
    start_byte: usize,
    end_byte: usize,
}

#[derive(Serialize)]
pub struct Validation {
    pub pointer_id: String,
    pub record_id: String,
    pub repo_id: String,
    pub result: Outcome,
    pub current_record_hash: Option<String>,
    pub expect: String,
    pub scoped_count: Option<usize>,
    pub matches: Vec<Match>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub candidates: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggested_path_glob: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diagnostic: Option<String>,
    pub remedy: Option<String>,
}

#[derive(Serialize)]
pub struct Report {
    pub results: Vec<Validation>,
}

pub fn run(
    db: &Path,
    roots: &[PathBuf],
    repo: Option<&str>,
    record: Option<&str>,
) -> Result<Report, CliError> {
    let connection = pointer_store::open(db, false)?;
    let selected = pointer_store::select(&connection, db, repo, record)?;
    let mut checkouts = BTreeMap::new();
    for root in roots {
        checkouts.insert(repository_id(root)?, root.clone());
    }
    let mut trees: BTreeMap<String, (CodeTree, Vec<String>)> = BTreeMap::new();
    for (pointer, _) in &selected {
        if trees.contains_key(&pointer.repo_id) {
            continue;
        }
        let root = checkouts.get(&pointer.repo_id).ok_or_else(|| CliError {
            code: "MISSING_CHECKOUT",
            message: format!("no --repo-root supplied for {}", pointer.repo_id),
            action: "Pass --repo-root <path> for every selected repository; nothing was changed."
                .to_owned(),
        })?;
        let tree = CodeTree::working(root)?;
        let files = tree.files()?;
        trees.insert(pointer.repo_id.clone(), (tree, files));
    }
    let engine = TreeSitter;
    let mut results = Vec::new();
    for (pointer, target) in selected {
        let (tree, files) = &trees[&pointer.repo_id];
        results.push(validate(&engine, tree, files, pointer, target)?);
    }
    Ok(Report { results })
}

fn base(pointer: &Pointer, result: Outcome, current: Option<String>) -> Validation {
    Validation {
        pointer_id: pointer.id.clone(),
        record_id: pointer.record_id.clone(),
        repo_id: pointer.repo_id.clone(),
        result,
        current_record_hash: current,
        expect: pointer.expect.clone(),
        scoped_count: None,
        matches: Vec::new(),
        candidates: None,
        suggested_path_glob: None,
        diagnostic: None,
        remedy: None,
    }
}

fn validate(
    engine: &TreeSitter,
    tree: &CodeTree,
    files: &[String],
    pointer: Pointer,
    target: Target,
) -> Result<Validation, CliError> {
    let current = match target {
        Target::Absent => {
            let mut result = base(&pointer, Outcome::DanglingReference, None);
            result.remedy = Some(format!(
                "{} no longer exists; remove or retarget this pointer file entry.",
                pointer.record_id
            ));
            return Ok(result);
        }
        Target::Present(hash) => hash,
    };
    if let Err(error) = engine.compile(&pointer.language, &pointer.query) {
        let mut result = base(&pointer, Outcome::InvalidQuery, current);
        result.diagnostic = Some(error.to_string());
        result.remedy = Some("Correct query or language in the pointer file.".to_owned());
        return Ok(result);
    }
    if current.as_deref() != Some(pointer.record_hash.as_str()) {
        let mut result = base(&pointer, Outcome::RecordChanged, current);
        result.remedy = Some(
            "Re-verify the code against the record, then paste current_record_hash into \
             verified_record_hash."
                .to_owned(),
        );
        return Ok(result);
    }
    let extensions = engine.extensions(&pointer.language).unwrap_or(&[]);
    let scoped_files = expand(&pointer.path_glob, files, extensions);
    let spans = scan(engine, tree, &scoped_files, &pointer)?;
    let count = spans.len();
    let outcome = match (count, pointer.expect.as_str()) {
        (0, _) => None,
        (1, _) | (_, "at_least_one") => Some(Outcome::Ok),
        _ => Some(Outcome::Ambiguous),
    };
    let mut result = base(&pointer, outcome.unwrap_or(Outcome::NoMatch), current);
    result.scoped_count = Some(count);
    result.matches = spans
        .into_iter()
        .map(|(file, start_byte, end_byte)| Match {
            file,
            start_byte,
            end_byte,
        })
        .collect();
    match outcome {
        Some(Outcome::Ambiguous) => {
            result.remedy = Some("Narrow path_glob or the query to one capture.".to_owned());
        }
        Some(_) => {}
        None => {
            let elsewhere: Vec<String> = expand(".", files, extensions)
                .into_iter()
                .filter(|file| !scoped_files.contains(file))
                .collect();
            let mut candidates: Vec<String> = scan(engine, tree, &elsewhere, &pointer)?
                .into_iter()
                .map(|(file, _, _)| file)
                .collect();
            candidates.dedup();
            if candidates.is_empty() {
                result.remedy =
                    Some("No capture anywhere in the repository; fix the query.".to_owned());
            } else {
                result.result = Outcome::Moved;
                result.suggested_path_glob = Some(suggest(&candidates));
                result.candidates = Some(candidates);
                result.remedy = Some(
                    "Update path_glob by hand (see suggested_path_glob); validation never \
                     applies it."
                        .to_owned(),
                );
            }
        }
    }
    Ok(result)
}

fn scan(
    engine: &TreeSitter,
    tree: &CodeTree,
    files: &[String],
    pointer: &Pointer,
) -> Result<std::collections::BTreeSet<Span>, CliError> {
    named_spans(engine, tree, files, pointer).map_err(|error| match error {
        ScanError::Input(error) => error,
        ScanError::Query(error) => CliError {
            code: "QUERY_FAILED",
            message: error.to_string(),
            action: "Report this engine failure; nothing was changed.".to_owned(),
        },
    })
}

/// One candidate: its path. Several: their deepest common directory.
fn suggest(candidates: &[String]) -> String {
    if let [only] = candidates {
        return only.clone();
    }
    let split: Vec<Vec<&str>> = candidates
        .iter()
        .map(|path| path.split('/').collect())
        .collect();
    let mut common = Vec::new();
    for (index, part) in split[0].iter().enumerate() {
        if split
            .iter()
            .all(|path| path.len() > index + 1 && path[index] == *part)
        {
            common.push(*part);
        } else {
            break;
        }
    }
    if common.is_empty() {
        ".".to_owned()
    } else {
        common.join("/")
    }
}
