//! Hot-path source markers (REQ-RAP-0020): a single-line comment
//! `HOT PATH <NFR-ID>: change only to improve its benchmark` on the line
//! immediately above each hot-path capture (above attached Rust doc comments
//! and attributes). Read-only: sources and pointers are never rewritten.

use raptor_schema::IdDigits;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

use crate::{
    code_tree::CodeTree,
    engine::{language_for_extension, parse},
    output::CliError,
};

const PREFIX: &str = "HOT PATH";
const SUFFIX: &str = ": change only to improve its benchmark";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Reason {
    InvalidMarker,
    MarkerWithoutPointer,
    PointerWithoutMarker,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct SourceSpan {
    pub start_byte: usize,
    pub end_byte: usize,
    /// 1-based line of `start_byte`.
    pub line: usize,
}

#[derive(Debug, Serialize)]
pub struct MarkerDiagnostic {
    pub code: &'static str,
    pub reason: Reason,
    pub repo_id: String,
    pub record_id: Option<String>,
    pub pointer_id: Option<String>,
    pub file: String,
    pub span: SourceSpan,
    pub message: String,
    pub remedy: String,
}

/// One hot-path capture that must carry a marker.
pub struct HotMatch {
    pub repo_id: String,
    pub record_id: String,
    pub pointer_id: String,
    pub language: String,
    pub file: String,
    pub start_byte: usize,
    pub end_byte: usize,
}

/// A comment that is, or tries to be, a marker.
struct Marker {
    file: String,
    row: usize,
    span: SourceSpan,
    /// `Ok(id)` for a valid marker; `Err(recovered id)` for malformed syntax.
    parsed: Result<String, Option<String>>,
}

/// Which markers count: all (unfiltered) or only those naming NFR ids
/// selected for that repository.
pub enum Scope {
    All,
    Selected(BTreeMap<String, BTreeSet<String>>),
}

impl Scope {
    fn admits(&self, repo_id: &str, id: Option<&str>) -> bool {
        match self {
            Self::All => true,
            Self::Selected(map) => {
                id.is_some_and(|id| map.get(repo_id).is_some_and(|ids| ids.contains(id)))
            }
        }
    }
}

/// Check markers in each `(repo_id, tree, digits)` against the hot matches, reading
/// ids with that repository's digit count.
pub fn check(
    trees: &[(String, CodeTree, IdDigits)],
    hot: &[HotMatch],
    scope: &Scope,
) -> Result<Vec<MarkerDiagnostic>, CliError> {
    let mut diagnostics = Vec::new();
    for (repo_id, tree, digits) in trees {
        let mut markers = Vec::new();
        let mut expected = Vec::new();
        for file in tree.files()? {
            let Some(language) = file
                .rsplit_once('.')
                .and_then(|(_, extension)| language_for_extension(extension))
            else {
                continue;
            };
            let source = tree.read(&file)?;
            let Ok(parsed) = parse(language, &source) else {
                continue;
            };
            collect_markers(
                language,
                &file,
                &source,
                parsed.root_node(),
                *digits,
                &mut markers,
            );
            for item in hot
                .iter()
                .filter(|item| &item.repo_id == repo_id && item.file == file)
            {
                let row = marker_row(&item.language, &source, &parsed, item);
                expected.push((item, row));
            }
        }
        let valid: BTreeSet<(&str, usize, &str)> = markers
            .iter()
            .filter_map(|marker| match &marker.parsed {
                Ok(id) => Some((marker.file.as_str(), marker.row, id.as_str())),
                Err(_) => None,
            })
            .collect();
        let wanted: BTreeSet<(&str, usize, &str)> = expected
            .iter()
            .filter_map(|(item, row)| {
                row.map(|row| (item.file.as_str(), row, item.record_id.as_str()))
            })
            .collect();
        for (item, row) in &expected {
            let found =
                row.is_some_and(|row| valid.contains(&(item.file.as_str(), row, &item.record_id)));
            if !found {
                diagnostics.push(MarkerDiagnostic {
                    code: "HOT_PATH_MARKER_MISMATCH",
                    reason: Reason::PointerWithoutMarker,
                    repo_id: repo_id.clone(),
                    record_id: Some(item.record_id.clone()),
                    pointer_id: Some(item.pointer_id.clone()),
                    file: item.file.clone(),
                    span: span_at(&tree.read(&item.file)?, item.start_byte, item.end_byte),
                    message: format!(
                        "hot-path capture of pointer {} has no marker naming {}",
                        item.pointer_id, item.record_id
                    ),
                    remedy: format!(
                        "Add the comment `{PREFIX} {}{SUFFIX}` on the line immediately above \
                         the node (above attached doc comments and attributes).",
                        item.record_id
                    ),
                });
            }
        }
        for marker in &markers {
            match &marker.parsed {
                Ok(id) => {
                    if !scope.admits(repo_id, Some(id))
                        || wanted.contains(&(marker.file.as_str(), marker.row, id.as_str()))
                    {
                        continue;
                    }
                    diagnostics.push(MarkerDiagnostic {
                        code: "HOT_PATH_MARKER_MISMATCH",
                        reason: Reason::MarkerWithoutPointer,
                        repo_id: repo_id.clone(),
                        record_id: Some(id.clone()),
                        pointer_id: None,
                        file: marker.file.clone(),
                        span: marker.span.clone(),
                        message: format!(
                            "marker names {id} but no hot_path pointer for {id} captures the \
                             node below it"
                        ),
                        remedy: format!(
                            "Remove the marker, move it above the pinned node, or correct its \
                             NFR id; or add a hot_path = true pointer for {id}."
                        ),
                    });
                }
                Err(recovered) => {
                    if !scope.admits(repo_id, recovered.as_deref()) {
                        continue;
                    }
                    diagnostics.push(MarkerDiagnostic {
                        code: "HOT_PATH_MARKER_MISMATCH",
                        reason: Reason::InvalidMarker,
                        repo_id: repo_id.clone(),
                        record_id: recovered.clone(),
                        pointer_id: None,
                        file: marker.file.clone(),
                        span: marker.span.clone(),
                        message: "malformed hot-path marker".to_owned(),
                        remedy: format!(
                            "Write the marker exactly as `{PREFIX} <NFR-ID>{SUFFIX}` in a \
                             single-line comment."
                        ),
                    });
                }
            }
        }
    }
    diagnostics.sort_by(|a, b| {
        (&a.repo_id, &a.file, &a.span, a.reason).cmp(&(&b.repo_id, &b.file, &b.span, b.reason))
    });
    Ok(diagnostics)
}

fn span_at(source: &[u8], start: usize, end: usize) -> SourceSpan {
    SourceSpan {
        start_byte: start,
        end_byte: end,
        line: source[..start.min(source.len())]
            .iter()
            .filter(|byte| **byte == b'\n')
            .count()
            + 1,
    }
}

fn collect_markers(
    language: &str,
    file: &str,
    source: &[u8],
    node: Node<'_>,
    digits: IdDigits,
    markers: &mut Vec<Marker>,
) {
    let mut cursor = node.walk();
    let mut stack = vec![node];
    while let Some(current) = stack.pop() {
        if let Some(payload) = comment_payload(language, current, source)
            && let Some(parsed) = parse_marker(payload, digits)
        {
            markers.push(Marker {
                file: file.to_owned(),
                row: current.start_position().row,
                span: span_at(source, current.start_byte(), current.end_byte()),
                parsed,
            });
        }
        stack.extend(current.children(&mut cursor));
    }
}

/// The text of an ordinary single-line comment, without its delimiter.
fn comment_payload<'a>(language: &str, node: Node<'_>, source: &'a [u8]) -> Option<&'a str> {
    let text = std::str::from_utf8(&source[node.start_byte()..node.end_byte()]).ok()?;
    match (language, node.kind()) {
        ("rust", "line_comment") if !text.starts_with("///") && !text.starts_with("//!") => {
            text.strip_prefix("//")
        }
        ("python", "comment") => text.strip_prefix('#'),
        _ => None,
    }
}

/// None: not a marker attempt. Some(Ok(id)): valid. Some(Err(id)): malformed.
fn parse_marker(payload: &str, digits: IdDigits) -> Option<Result<String, Option<String>>> {
    let payload = payload.trim();
    if !payload.to_ascii_uppercase().starts_with(PREFIX) {
        return None;
    }
    let valid = payload
        .strip_prefix(PREFIX)
        .and_then(|rest| rest.strip_prefix(' '))
        .and_then(|rest| rest.strip_suffix(SUFFIX))
        .filter(|id| is_nfr_id(id, digits));
    Some(match valid {
        Some(id) => Ok(id.to_owned()),
        None => Err(payload
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
            .find(|word| is_nfr_id(word, digits))
            .map(str::to_owned)),
    })
}

/// `NFR-<PRODUCT>-<digits>`, with the repository's digit count.
fn is_nfr_id(text: &str, digits: IdDigits) -> bool {
    let mut parts = text.split('-');
    let (Some("NFR"), Some(product), Some(number), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    !product.is_empty()
        && product
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
        && number.len() == usize::from(digits.get())
        && number.bytes().all(|byte| byte.is_ascii_digit())
}

/// The 0-based row the marker must occupy, or None when the node is on row 0.
fn marker_row(
    language: &str,
    source: &[u8],
    tree: &tree_sitter::Tree,
    item: &HotMatch,
) -> Option<usize> {
    let mut node = tree
        .root_node()
        .descendant_for_byte_range(item.start_byte, item.end_byte)?;
    while let Some(parent) = node.parent() {
        if parent.start_byte() == item.start_byte && parent.end_byte() == item.end_byte {
            node = parent;
        } else {
            break;
        }
    }
    let mut top_row = node.start_position().row;
    if language == "rust" {
        let mut current = node;
        while let Some(previous) = current.prev_sibling() {
            let attached = match previous.kind() {
                "attribute_item" => true,
                "line_comment" | "block_comment" => {
                    let text = &source[previous.start_byte()..previous.end_byte()];
                    text.starts_with(b"///") || text.starts_with(b"/**")
                }
                _ => false,
            };
            let end = previous.end_position();
            let last_row = if end.column == 0 && end.row > 0 {
                end.row - 1
            } else {
                end.row
            };
            if !attached || last_row + 1 < top_row {
                break;
            }
            top_row = previous.start_position().row;
            current = previous;
        }
    }
    top_row.checked_sub(1)
}

#[cfg(test)]
mod tests {
    use super::parse_marker;
    use raptor_schema::IdDigits;

    const SUFFIX: &str = ": change only to improve its benchmark";

    #[test]
    fn marker_syntax_is_exact_and_recovers_ids() {
        let four = IdDigits::Four;
        let ok = " HOT PATH NFR-FIX-0001: change only to improve its benchmark";
        assert_eq!(parse_marker(ok, four), Some(Ok("NFR-FIX-0001".to_owned())));
        assert_eq!(
            parse_marker("HOT PATH NFR-FIX-0001 change it", four),
            Some(Err(Some("NFR-FIX-0001".to_owned())))
        );
        assert_eq!(parse_marker("hot path: whatever", four), Some(Err(None)));
        assert_eq!(parse_marker("ordinary comment", four), None);
    }

    #[test]
    fn marker_id_width_follows_the_repository_setting() {
        let three = format!("HOT PATH NFR-FIX-001{SUFFIX}");
        let four = format!("HOT PATH NFR-FIX-0001{SUFFIX}");
        assert_eq!(
            parse_marker(&three, IdDigits::Three),
            Some(Ok("NFR-FIX-001".to_owned()))
        );
        assert_eq!(parse_marker(&three, IdDigits::Four), Some(Err(None)));
        assert_eq!(
            parse_marker(&four, IdDigits::Four),
            Some(Ok("NFR-FIX-0001".to_owned()))
        );
        assert_eq!(parse_marker(&four, IdDigits::Three), Some(Err(None)));
    }
}
