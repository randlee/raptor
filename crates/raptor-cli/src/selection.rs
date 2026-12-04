//! The REQ-RAP-0014 source set: records selected by `.raptor/sources.toml`
//! plus pointer files under `.raptor/implements/`. Mirrors the import
//! scripts' `inventory` so both sides stamp and recompute the same paths.

use serde::Deserialize;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

use crate::output::CliError;

#[derive(Deserialize)]
struct Sources {
    #[serde(default)]
    sources: Vec<Source>,
}

#[derive(Deserialize)]
struct Source {
    root: String,
    #[serde(default = "default_include")]
    include: Vec<String>,
    #[serde(default)]
    exclude: Vec<String>,
}

fn default_include() -> Vec<String> {
    vec!["**/*.md".to_owned()]
}

/// Repository-relative POSIX paths of the selected sources, sorted.
pub fn selected_paths(root: &Path) -> Result<BTreeSet<String>, CliError> {
    let config = root.join(".raptor/sources.toml");
    let text = fs::read_to_string(&config)
        .map_err(|error| CliError::input("SOURCES_UNREADABLE", &config, error))?;
    let sources: Sources = toml::from_str(&text)
        .map_err(|error| CliError::input("SOURCES_INVALID", &config, error))?;
    let mut paths = BTreeSet::new();
    for source in &sources.sources {
        let base = root.join(&source.root);
        let mut files = Vec::new();
        walk(&base, &mut files)
            .map_err(|error| CliError::input("SOURCES_UNREADABLE", &base, error))?;
        for file in files {
            let relative = posix(file.strip_prefix(&base).unwrap_or(&file));
            if matches_any(&relative, &source.include) && !matches_any(&relative, &source.exclude) {
                paths.insert(posix(file.strip_prefix(root).unwrap_or(&file)));
            }
        }
    }
    let implements = root.join(".raptor/implements");
    if implements.is_dir() {
        let entries = fs::read_dir(&implements)
            .map_err(|error| CliError::input("SOURCES_UNREADABLE", &implements, error))?;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() && path.extension().is_some_and(|ext| ext == "toml") {
                paths.insert(posix(path.strip_prefix(root).unwrap_or(&path)));
            }
        }
    }
    Ok(paths)
}

fn walk(directory: &Path, files: &mut Vec<PathBuf>) -> std::io::Result<()> {
    if !directory.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(directory)? {
        let path = entry?.path();
        if path.is_dir() {
            walk(&path, files)?;
        } else if path.extension().is_some_and(|ext| ext == "md") {
            files.push(path);
        }
    }
    Ok(())
}

fn posix(path: &Path) -> String {
    path.components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn matches_any(relative: &str, patterns: &[String]) -> bool {
    patterns.iter().any(|pattern| {
        fnmatch(relative.as_bytes(), pattern.as_bytes())
            || pattern
                .strip_prefix("**/")
                .is_some_and(|rest| fnmatch(relative.as_bytes(), rest.as_bytes()))
    })
}

/// Python `fnmatch.fnmatchcase`: `*` spans `/`, `?` one byte, `[...]`/`[!...]` sets.
pub(crate) fn fnmatch(text: &[u8], pattern: &[u8]) -> bool {
    match pattern.split_first() {
        None => text.is_empty(),
        Some((b'*', rest)) => (0..=text.len()).any(|skip| fnmatch(&text[skip..], rest)),
        Some((b'?', rest)) => !text.is_empty() && fnmatch(&text[1..], rest),
        Some((b'[', rest)) => match set(rest) {
            Some((negated, members, after)) => text.split_first().is_some_and(|(byte, tail)| {
                in_set(members, *byte) != negated && fnmatch(tail, after)
            }),
            None => text.first() == Some(&b'[') && fnmatch(&text[1..], rest),
        },
        Some((literal, rest)) => text.first() == Some(literal) && fnmatch(&text[1..], rest),
    }
}

fn set(pattern: &[u8]) -> Option<(bool, &[u8], &[u8])> {
    let negated = pattern.first() == Some(&b'!');
    let start = usize::from(negated);
    let close = pattern
        .iter()
        .enumerate()
        .skip(start + 1)
        .find(|(_, byte)| **byte == b']')
        .map(|(index, _)| index)?;
    Some((negated, &pattern[start..close], &pattern[close + 1..]))
}

fn in_set(members: &[u8], byte: u8) -> bool {
    let mut index = 0;
    while index < members.len() {
        if index + 2 < members.len() && members[index + 1] == b'-' {
            if (members[index]..=members[index + 2]).contains(&byte) {
                return true;
            }
            index += 3;
        } else {
            if members[index] == byte {
                return true;
            }
            index += 1;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::fnmatch;

    #[test]
    fn fnmatch_mirrors_python_semantics() {
        assert!(fnmatch(b"adr/a.md", b"adr/*.md"));
        assert!(fnmatch(b"a/b/c.md", b"*.md"));
        assert!(fnmatch(b"requirements.md", b"requirements.md"));
        assert!(!fnmatch(b"Requirements.md", b"requirements.md"));
        assert!(fnmatch(b"x1.md", b"x[0-9].md"));
        assert!(!fnmatch(b"x1.md", b"x[!0-9].md"));
        assert!(fnmatch(b"a.md", b"?.md"));
    }
}
