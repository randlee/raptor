//! Code inputs a pointer query runs over: a working tree (validation) or a
//! named Git commit (match regeneration). Paths are repository-relative POSIX.

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use crate::output::CliError;

pub enum CodeTree {
    Working(PathBuf),
    Commit { root: PathBuf, sha: String },
}

fn git(root: &Path, args: &[&str]) -> Result<Vec<u8>, CliError> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| CliError::input("CHECKOUT_UNREADABLE", root, error))?;
    if !output.status.success() {
        return Err(CliError::input(
            "CHECKOUT_UNREADABLE",
            root,
            String::from_utf8_lossy(&output.stderr).trim(),
        ));
    }
    Ok(output.stdout)
}

impl CodeTree {
    /// Resolve `revision` to a full commit id in the checkout at `root`.
    pub fn at_commit(root: &Path, revision: &str) -> Result<Self, CliError> {
        let spec = format!("{revision}^{{commit}}");
        let sha = git(root, &["rev-parse", "--verify", "--quiet", &spec])?;
        Ok(Self::Commit {
            root: root.to_owned(),
            sha: String::from_utf8_lossy(&sha).trim().to_owned(),
        })
    }

    pub fn working(root: &Path) -> Result<Self, CliError> {
        if !root.is_dir() {
            return Err(CliError::input(
                "CHECKOUT_UNREADABLE",
                root,
                "no such checkout",
            ));
        }
        Ok(Self::Working(root.to_owned()))
    }

    /// Every file, sorted lexically.
    pub fn files(&self) -> Result<Vec<String>, CliError> {
        let mut files = match self {
            Self::Working(root) => {
                let mut found = Vec::new();
                walk(root, root, &mut found)
                    .map_err(|error| CliError::input("CHECKOUT_UNREADABLE", root, error))?;
                found
            }
            Self::Commit { root, sha } => {
                let listing = git(root, &["ls-tree", "-r", "-z", "--name-only", sha])?;
                listing
                    .split(|byte| *byte == 0)
                    .filter(|name| !name.is_empty())
                    .map(|name| String::from_utf8_lossy(name).into_owned())
                    .collect()
            }
        };
        files.sort();
        Ok(files)
    }

    pub fn read(&self, path: &str) -> Result<Vec<u8>, CliError> {
        match self {
            Self::Working(root) => fs::read(root.join(path))
                .map_err(|error| CliError::input("CHECKOUT_UNREADABLE", &root.join(path), error)),
            Self::Commit { root, sha } => {
                git(root, &["cat-file", "blob", &format!("{sha}:{path}")])
            }
        }
    }
}

fn walk(root: &Path, directory: &Path, files: &mut Vec<String>) -> std::io::Result<()> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            if entry.file_name() != ".git" {
                walk(root, &path, files)?;
            }
        } else if entry.file_type()?.is_file() {
            let relative = path.strip_prefix(root).unwrap_or(&path);
            files.push(
                relative
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/"),
            );
        }
    }
    Ok(())
}

/// Expand `path_glob` over `files` (REQ-RAP-0013): a file selects itself; a
/// directory selects its language source files recursively; a glob uses
/// case-sensitive POSIX matching (`*` stays within a segment, `**` spans
/// segments) restricted to language source files. Result is lexical.
pub fn expand(path_glob: &str, files: &[String], extensions: &[&str]) -> Vec<String> {
    let is_source = |file: &String| {
        file.rsplit_once('.')
            .is_some_and(|(_, extension)| extensions.contains(&extension))
    };
    let trimmed = path_glob.trim_end_matches('/');
    if !path_glob.contains(['*', '?', '[']) {
        if files.iter().any(|file| file == trimmed) {
            return vec![trimmed.to_owned()];
        }
        let prefix = format!("{trimmed}/");
        return files
            .iter()
            .filter(|file| (trimmed == "." || file.starts_with(&prefix)) && is_source(file))
            .cloned()
            .collect();
    }
    let pattern: Vec<&str> = trimmed.split('/').collect();
    files
        .iter()
        .filter(|file| is_source(file) && segments(&file.split('/').collect::<Vec<_>>(), &pattern))
        .cloned()
        .collect()
}

fn segments(path: &[&str], pattern: &[&str]) -> bool {
    match pattern.split_first() {
        None => path.is_empty(),
        Some((&"**", rest)) => (0..=path.len()).any(|skip| segments(&path[skip..], rest)),
        Some((first, rest)) => path.split_first().is_some_and(|(head, tail)| {
            crate::selection::fnmatch(head.as_bytes(), first.as_bytes()) && segments(tail, rest)
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::expand;

    #[test]
    fn expansion_covers_file_directory_and_posix_glob() {
        let files: Vec<String> = [
            "README.md",
            "src/a.rs",
            "src/deep/b.rs",
            "src/deep/c.py",
            "Src/d.rs",
        ]
        .map(str::to_owned)
        .to_vec();
        let rust = ["rs"];
        assert_eq!(expand("README.md", &files, &rust), ["README.md"]);
        assert_eq!(expand("src", &files, &rust), ["src/a.rs", "src/deep/b.rs"]);
        assert_eq!(expand("src/*.rs", &files, &rust), ["src/a.rs"]);
        assert_eq!(
            expand("src/**/*.rs", &files, &rust),
            ["src/a.rs", "src/deep/b.rs"]
        );
        assert_eq!(expand("s?c/*.rs", &files, &rust), ["src/a.rs"]);
        assert!(expand("missing", &files, &rust).is_empty());
    }
}
