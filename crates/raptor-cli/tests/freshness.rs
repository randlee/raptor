//! REQ-RAP-0017 freshness: fixed fixture repositories, fixed commit dates,
//! explicit mtimes; no sleeps, clocks or network.

use rusqlite::Connection;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{Duration, SystemTime},
};

const REPO: &str = "urn:raptor:repo:fixture-a";

struct Fixture {
    dir: PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("raptor-fresh-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let root = dir.join("records");
        fs::create_dir_all(root.join(".raptor/implements")).unwrap();
        fs::create_dir_all(root.join("docs/adr")).unwrap();
        write(
            &root,
            ".raptor/identity.json",
            &format!(r#"{{"identity_version":"1.0.0","repository_id":"{REPO}","documents":{{}}}}"#),
        );
        write(
            &root,
            ".raptor/sources.toml",
            "[[sources]]\nroot = \"docs\"\ninclude = [\"requirements.md\", \"adr/*.md\"]\nexclude = []\n",
        );
        write(
            &root,
            "docs/requirements.md",
            "# Requirements\n\n## REQ-FIX-0001: One\n",
        );
        write(&root, "docs/adr/adr-one.md", "# ADR-FIX-0001: Decision\n");
        write(&root, "docs/notes.txt", "not selected\n");
        write(
            &root,
            ".raptor/implements/REQ-FIX-0001.toml",
            "[[pointers]]\nrecord = \"REQ-FIX-0001\"\n",
        );
        git(&root, &["init", "-q"]);
        commit(&root, "2026-01-01T00:00:00Z");
        Self { dir }
    }

    fn root(&self) -> PathBuf {
        self.dir.join("records")
    }

    /// The stamp the deliberate import writes: sorted {path, sha256} plus HEAD.
    fn stamp(&self) -> Value {
        let root = self.root();
        let mut sources: Vec<Value> = [
            ".raptor/implements/REQ-FIX-0001.toml",
            "docs/adr/adr-one.md",
            "docs/requirements.md",
        ]
        .iter()
        .filter(|path| root.join(path).exists())
        .map(|path| json!({"path": path, "sha256": digest(&root.join(path))}))
        .collect();
        sources.sort_by_key(|item| item["path"].as_str().unwrap().to_owned());
        json!({"repo_id": REPO, "repo_commit": head(&root), "sources": sources})
    }

    fn index(&self, stamps: Vec<Value>) -> PathBuf {
        let path = self.dir.join("index.json");
        fs::write(&path, json!({"source_stamps": stamps}).to_string()).unwrap();
        path
    }

    fn db(&self, stamps: Vec<Value>) -> PathBuf {
        let path = self.dir.join("raptor.sqlite");
        let _ = fs::remove_file(&path);
        let db = Connection::open(&path).unwrap();
        db.execute_batch(&raptor_schema::sql_ddl()).unwrap();
        for stamp in stamps {
            db.execute(
                "INSERT INTO source_stamps (repo_id, repo_commit, sources) VALUES (?1, ?2, ?3)",
                (
                    stamp["repo_id"].as_str().unwrap(),
                    stamp["repo_commit"].as_str().unwrap(),
                    stamp["sources"].to_string(),
                ),
            )
            .unwrap();
        }
        path
    }

    fn check(&self, flag: &str, snapshot: &Path) -> (i32, Value) {
        let output = raptor(&[
            "implements",
            "freshness",
            "--records-root",
            self.root().to_str().unwrap(),
            flag,
            snapshot.to_str().unwrap(),
        ]);
        (
            output.status.code().unwrap(),
            serde_json::from_slice(&output.stdout).unwrap(),
        )
    }

    fn both(&self) -> [(i32, Value); 2] {
        let stamp = self.stamp();
        let index = self.index(vec![stamp.clone()]);
        let db = self.db(vec![stamp]);
        [self.check("--index", &index), self.check("--db", &db)]
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn raptor(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_raptor"))
        .args(args)
        .output()
        .unwrap()
}

fn write(root: &Path, path: &str, text: &str) {
    fs::write(root.join(path), text).unwrap();
}

fn digest(path: &Path) -> String {
    format!("{:x}", Sha256::digest(fs::read(path).unwrap()))
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
        ])
        .args(["-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"])
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

fn commit(root: &Path, date: &str) {
    git(root, &["add", "-A"]);
    Command::new("git")
        .arg("-C")
        .arg(root)
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
        ])
        .args([
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            date,
        ])
        .env("GIT_AUTHOR_DATE", date)
        .env("GIT_COMMITTER_DATE", date)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .status()
        .unwrap();
}

fn head(root: &Path) -> String {
    git(root, &["rev-parse", "HEAD"])
}

fn set_mtime(path: &Path, seconds: u64) {
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds))
        .unwrap();
}

fn assert_stale(result: &(i32, Value), paths: &[&str]) {
    assert_eq!(result.0, 1, "{}", result.1);
    assert_eq!(result.1["state"], "stale");
    assert_eq!(result.1["differing_paths"], json!(paths));
}

#[test]
fn fresh_snapshot_in_both_formats_exits_zero_with_same_result() {
    let fixture = Fixture::new("fresh");
    let [index, db] = fixture.both();
    assert_eq!(index.0, 0, "{}", index.1);
    assert_eq!(index.1["state"], "fresh");
    assert_eq!(index.1["repo_id"], REPO);
    assert_eq!(index.1["differing_paths"], json!([]));
    assert_eq!(index.1["recorded_commit"], index.1["current_commit"]);
    assert_eq!(index, db);
}

#[test]
fn changed_mtimes_with_unchanged_bytes_stay_fresh() {
    let fixture = Fixture::new("mtime");
    let stamp = fixture.stamp();
    let index = fixture.index(vec![stamp.clone()]);
    let db = fixture.db(vec![stamp]);
    set_mtime(&fixture.root().join("docs/requirements.md"), 4_000_000_000);
    set_mtime(
        &fixture.root().join(".raptor/implements/REQ-FIX-0001.toml"),
        1,
    );
    assert_eq!(fixture.check("--index", &index).1["state"], "fresh");
    assert_eq!(fixture.check("--db", &db).1["state"], "fresh");
}

#[test]
fn changed_bytes_with_preserved_mtime_are_stale() {
    let fixture = Fixture::new("bytes");
    let stamp = fixture.stamp();
    let index = fixture.index(vec![stamp.clone()]);
    let db = fixture.db(vec![stamp]);
    let file = fixture.root().join("docs/requirements.md");
    set_mtime(&file, 1_700_000_000);
    fs::write(&file, "# Requirements\n\n## REQ-FIX-0001: Changed\n").unwrap();
    set_mtime(&file, 1_700_000_000);
    let expected = ["docs/requirements.md"];
    assert_stale(&fixture.check("--index", &index), &expected);
    assert_stale(&fixture.check("--db", &db), &expected);
}

#[test]
fn selected_path_addition_and_removal_are_stale_but_unselected_files_are_not() {
    let fixture = Fixture::new("paths");
    let stamp = fixture.stamp();
    let index = fixture.index(vec![stamp.clone()]);
    let db = fixture.db(vec![stamp]);
    write(
        &fixture.root(),
        "docs/notes.txt",
        "changed but not selected\n",
    );
    write(
        &fixture.root(),
        ".raptor/raptor.toml",
        "repository_id = \"x\"\n",
    );
    assert_eq!(fixture.check("--db", &db).1["state"], "fresh");
    write(
        &fixture.root(),
        "docs/adr/adr-two.md",
        "# ADR-FIX-0002: Two\n",
    );
    fs::remove_file(fixture.root().join(".raptor/implements/REQ-FIX-0001.toml")).unwrap();
    let expected = [
        ".raptor/implements/REQ-FIX-0001.toml",
        "docs/adr/adr-two.md",
    ];
    assert_stale(&fixture.check("--index", &index), &expected);
    assert_stale(&fixture.check("--db", &db), &expected);
}

#[test]
fn records_head_change_is_stale_even_without_differing_paths() {
    let fixture = Fixture::new("head");
    let stamp = fixture.stamp();
    let index = fixture.index(vec![stamp.clone()]);
    let recorded = head(&fixture.root());
    commit(&fixture.root(), "2026-01-02T00:00:00Z");
    let (code, result) = fixture.check("--index", &index);
    assert_eq!(code, 1);
    assert_eq!(result["state"], "stale");
    assert_eq!(result["differing_paths"], json!([]));
    assert_eq!(result["recorded_commit"], recorded);
    assert_eq!(result["current_commit"], head(&fixture.root()));
}

#[test]
fn records_head_distinct_from_code_review_revision_decides_freshness() {
    let fixture = Fixture::new("review");
    let code = fixture.dir.join("code");
    fs::create_dir_all(&code).unwrap();
    fs::write(code.join("lib.rs"), "fn a() {}\n").unwrap();
    git(&code, &["init", "-q"]);
    commit(&code, "2026-03-01T00:00:00Z");
    let index = fixture.index(vec![fixture.stamp()]);
    fs::write(code.join("lib.rs"), "fn b() {}\n").unwrap();
    commit(&code, "2026-03-02T00:00:00Z");
    let (code_status, result) = fixture.check("--index", &index);
    assert_eq!(code_status, 0);
    assert_ne!(result["current_commit"], head(&code));
    assert_eq!(result["current_commit"], head(&fixture.root()));
}

#[test]
fn another_repository_stamp_does_not_make_this_one_stale() {
    let fixture = Fixture::new("isolation");
    let other = json!({"repo_id": "urn:raptor:repo:fixture-b", "repo_commit": "0".repeat(40),
        "sources": [{"path": "docs/b.md", "sha256": "1".repeat(64)}]});
    let index = fixture.index(vec![other.clone(), fixture.stamp()]);
    let db = fixture.db(vec![other, fixture.stamp()]);
    assert_eq!(fixture.check("--index", &index).0, 0);
    assert_eq!(fixture.check("--db", &db).0, 0);
}

#[test]
fn never_imported_repository_is_stale_with_null_recorded_commit() {
    let fixture = Fixture::new("missing-stamp");
    let index = fixture.index(vec![]);
    let (code, result) = fixture.check("--index", &index);
    assert_eq!(code, 1);
    assert_eq!(result["recorded_commit"], Value::Null);
    assert_eq!(result["differing_paths"].as_array().unwrap().len(), 3);
}

#[test]
fn malformed_or_unreadable_snapshots_are_typed_input_errors() {
    let fixture = Fixture::new("malformed");
    let bad_json = fixture.dir.join("bad.json");
    fs::write(&bad_json, "{not json").unwrap();
    let no_stamps = fixture.dir.join("no-stamps.json");
    fs::write(&no_stamps, "{}").unwrap();
    let not_db = fixture.dir.join("not.sqlite");
    fs::write(&not_db, "plain text, not sqlite").unwrap();
    let missing = fixture.dir.join("missing.sqlite");
    for (flag, path, code) in [
        ("--index", &bad_json, "SNAPSHOT_INVALID"),
        ("--index", &no_stamps, "SNAPSHOT_INVALID"),
        ("--db", &not_db, "SNAPSHOT_INVALID"),
        ("--db", &missing, "SNAPSHOT_UNREADABLE"),
        ("--index", &missing, "SNAPSHOT_UNREADABLE"),
    ] {
        let (status, result) = fixture.check(flag, path);
        assert_eq!(status, 2, "{flag} {}", path.display());
        assert_eq!(result["error"]["code"], code);
    }
    assert!(!missing.exists(), "a missing database must not be created");
}

#[test]
fn exactly_one_snapshot_flag_is_required() {
    let fixture = Fixture::new("flags");
    let root = fixture.root();
    let root = root.to_str().unwrap();
    let neither = raptor(&["implements", "freshness", "--records-root", root]);
    let both = raptor(&[
        "implements",
        "freshness",
        "--records-root",
        root,
        "--index",
        "a",
        "--db",
        "b",
    ]);
    assert!(!neither.status.success() && !both.status.success());
}

#[test]
fn repeated_stale_checks_are_read_only_and_never_regenerate() {
    let fixture = Fixture::new("readonly");
    let stamp = fixture.stamp();
    let db = fixture.db(vec![stamp.clone()]);
    let index = fixture.index(vec![stamp]);
    write(
        &fixture.root(),
        "docs/requirements.md",
        "# Requirements\n\n## REQ-FIX-0001: Edited\n",
    );
    let watched = [
        db.clone(),
        index.clone(),
        fixture.root().join("docs/requirements.md"),
        fixture.root().join(".raptor/implements/REQ-FIX-0001.toml"),
    ];
    let before: Vec<_> = watched.iter().map(|path| fs::read(path).unwrap()).collect();
    let entries_before = fs::read_dir(&fixture.dir).unwrap().count();
    for _ in 0..3 {
        assert_stale(&fixture.check("--db", &db), &["docs/requirements.md"]);
        let (_, result) = fixture.check("--index", &index);
        assert!(
            result["remedy"]
                .as_str()
                .unwrap()
                .contains("Nothing was changed")
        );
    }
    let after: Vec<_> = watched.iter().map(|path| fs::read(path).unwrap()).collect();
    assert_eq!(before, after);
    assert_eq!(fs::read_dir(&fixture.dir).unwrap().count(), entries_before);
}
