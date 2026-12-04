//! REQ-RAP-0015 matches and REQ-RAP-0016 validate over fixed fixture
//! repositories: fixed bytes, fixed commit dates, explicit mtimes, no sleeps.

use rusqlite::{Connection, params_from_iter};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, SystemTime},
};

const REPO: &str = "urn:raptor:repo:fixture-code";
const OTHER: &str = "urn:raptor:repo:fixture-other";
const CURRENT: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const ALPHA: &str = r#"(function_item name: (identifier) @name (#eq? @name "alpha")) @item"#;

fn query_named(name: &str) -> String {
    format!(r#"(function_item name: (identifier) @name (#eq? @name "{name}")) @item"#)
}

struct Fixture {
    dir: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

impl Fixture {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("raptor-impl-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let fixture = Self { dir };
        let db = Connection::open(fixture.db()).unwrap();
        db.execute_batch(&raptor_schema::sql_ddl()).unwrap();
        let records: Value = serde_json::from_str(
            &fs::read_to_string(
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/records.json"),
            )
            .unwrap(),
        )
        .unwrap();
        db.execute_batch("BEGIN").unwrap();
        for table in ["requirements", "decisions"] {
            for row in records[table].as_array().unwrap() {
                insert(&db, table, row);
                db.execute(
                    "INSERT INTO record_inventory VALUES (?1, ?2, ?3)",
                    (row["id"].as_str().unwrap(), REPO, CURRENT),
                )
                .unwrap();
            }
        }
        db.execute_batch("COMMIT").unwrap();
        fixture
    }

    fn db(&self) -> PathBuf {
        self.dir.join("raptor.sqlite")
    }

    fn repo(&self, name: &str, repo_id: &str, files: &[(&str, &str)]) -> PathBuf {
        let root = self.dir.join(name);
        fs::create_dir_all(root.join(".raptor/implements")).unwrap();
        fs::write(
            root.join(".raptor/identity.json"),
            json!({"identity_version": "1.0.0", "repository_id": repo_id, "documents": {}})
                .to_string(),
        )
        .unwrap();
        fs::write(
            root.join(".raptor/implements/REQ-FIX-0001.toml"),
            "[[pointers]]\nrecord = \"REQ-FIX-0001\"\n",
        )
        .unwrap();
        write_files(&root, files);
        git(&root, &["init", "-q"]);
        commit(&root, "2026-02-01T00:00:00Z");
        root
    }

    fn pointer(&self, id: &str, repo: &str, record: &str, glob: &str, query: &str, expect: &str) {
        self.pointer_with(id, repo, record, glob, query, expect, CURRENT);
    }

    #[allow(clippy::too_many_arguments)]
    fn pointer_with(
        &self,
        id: &str,
        repo: &str,
        record: &str,
        glob: &str,
        query: &str,
        expect: &str,
        hash: &str,
    ) {
        Connection::open(self.db())
            .unwrap()
            .execute(
                "INSERT INTO implementation_pointers VALUES (?1, ?2, ?3, ?4, 'rust', ?5, 'item', \
                 ?6, 'implementation', 'c0', ?7, '.raptor/implements/x.toml', \
                 '2026-01-01T00:00:00.000000000Z', 0)",
                (id, record, repo, glob, query, expect, hash),
            )
            .unwrap();
    }

    fn validate(&self, roots: &[&Path], filters: &[&str]) -> (i32, Value) {
        let db = self.db();
        let mut args = vec!["implements", "validate", "--db", db.to_str().unwrap()];
        for root in roots {
            args.extend(["--repo-root", root.to_str().unwrap()]);
        }
        args.extend(filters);
        raptor(&args)
    }

    fn matches(&self, root: &Path, commit: &str, filters: &[&str]) -> (i32, Value) {
        let db = self.db();
        let mut args = vec![
            "implements",
            "matches",
            "--db",
            db.to_str().unwrap(),
            "--repo-root",
            root.to_str().unwrap(),
            "--commit",
            commit,
        ];
        args.extend(filters);
        raptor(&args)
    }

    fn match_rows(&self) -> Vec<(String, String, String, i64, i64, String)> {
        let db = Connection::open(self.db()).unwrap();
        let mut statement = db
            .prepare(
                "SELECT pointer_id, \"commit\", file, start_byte, end_byte, node_hash \
                 FROM implementation_matches ORDER BY pointer_id, \"commit\", file, start_byte",
            )
            .unwrap();
        statement
            .query_map([], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                ))
            })
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }
}

fn insert(db: &Connection, table: &str, row: &Value) {
    let object = row.as_object().unwrap();
    let names: Vec<_> = object.keys().cloned().collect();
    let values = names.iter().map(|name| match &object[name] {
        Value::Null => None,
        Value::String(value) => Some(value.clone()),
        value => Some(value.to_string()),
    });
    db.execute(
        &format!(
            "INSERT INTO {table} ({}) VALUES ({})",
            names.join(", "),
            vec!["?"; names.len()].join(", ")
        ),
        params_from_iter(values),
    )
    .unwrap();
}

fn write_files(root: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_767_225_600))
            .unwrap();
    }
}

fn raptor(args: &[&str]) -> (i32, Value) {
    let output = Command::new(env!("CARGO_BIN_EXE_raptor"))
        .args(args)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    (
        output.status.code().unwrap(),
        serde_json::from_str(&stdout).unwrap_or_else(|_| json!({"raw": stdout})),
    )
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
        .env("GIT_AUTHOR_DATE", "2026-02-01T00:00:00Z")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

fn commit(root: &Path, date: &str) -> String {
    git(root, &["add", "-A"]);
    let status = Command::new("git")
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
    assert!(status.success());
    git(root, &["rev-parse", "HEAD"])
}

const LIB: &str = "fn alpha() {}\n\nfn beta() {}\n";
const MOVED: &str = "fn gamma() {}\n";
const SOLO: &str = "fn solo() {}\n";

fn code_repo(fixture: &Fixture) -> PathBuf {
    fixture.repo(
        "code",
        REPO,
        &[
            ("src/lib.rs", LIB),
            ("src/other/mod.rs", MOVED),
            ("solo/solo.rs", SOLO),
            ("src/notes.md", "fn alpha() {}\n"),
            ("src/binary.rs", "\u{0}\u{1}"),
        ],
    )
}

fn by_id(report: &Value) -> std::collections::BTreeMap<String, Value> {
    report["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            (
                item["pointer_id"].as_str().unwrap().to_owned(),
                item.clone(),
            )
        })
        .collect()
}

#[test]
fn validate_reports_each_of_the_seven_results() {
    let fixture = Fixture::new("seven");
    let root = code_repo(&fixture);
    let any = "(function_item) @item";
    fixture.pointer(
        "ptr1-ok",
        REPO,
        "REQ-FIX-0001",
        "src/lib.rs",
        ALPHA,
        "exactly_one",
    );
    fixture.pointer(
        "ptr2-ok-many",
        REPO,
        "REQ-FIX-0001",
        "src",
        any,
        "at_least_one",
    );
    fixture.pointer(
        "ptr3-ambiguous",
        REPO,
        "REQ-FIX-0001",
        "src/*.rs",
        any,
        "exactly_one",
    );
    fixture.pointer(
        "ptr4-moved",
        REPO,
        "NFR-FIX-0001",
        "src/lib.rs",
        &query_named("gamma"),
        "exactly_one",
    );
    fixture.pointer(
        "ptr5-no-match",
        REPO,
        "ADR-FIX-0001",
        "src",
        &query_named("delta"),
        "at_least_one",
    );
    fixture.pointer_with(
        "ptr6-changed",
        REPO,
        "ADR-FIX-0002",
        "src",
        any,
        "at_least_one",
        &"2".repeat(64),
    );
    fixture.pointer(
        "ptr7-invalid",
        REPO,
        "ADR-FIX-0002",
        "src",
        "(function_item",
        "exactly_one",
    );
    fixture.pointer(
        "ptr8-dangling",
        REPO,
        "REQ-FIX-0099",
        "src",
        any,
        "exactly_one",
    );
    let (code, report) = fixture.validate(&[&root], &[]);
    assert_eq!(code, 1, "{report}");
    let results = by_id(&report);
    let outcome = |id: &str| results[id]["result"].as_str().unwrap().to_owned();
    assert_eq!(outcome("ptr1-ok"), "OK");
    assert_eq!(
        results["ptr1-ok"]["matches"],
        json!([{"file": "src/lib.rs", "start_byte": 0, "end_byte": 13}])
    );
    assert_eq!(outcome("ptr2-ok-many"), "OK");
    assert_eq!(results["ptr2-ok-many"]["scoped_count"], 3);
    assert_eq!(outcome("ptr3-ambiguous"), "AMBIGUOUS");
    assert_eq!(results["ptr3-ambiguous"]["scoped_count"], 2);
    assert_eq!(outcome("ptr4-moved"), "MOVED");
    assert_eq!(
        results["ptr4-moved"]["candidates"],
        json!(["src/other/mod.rs"])
    );
    assert_eq!(
        results["ptr4-moved"]["suggested_path_glob"],
        "src/other/mod.rs"
    );
    assert_eq!(outcome("ptr5-no-match"), "NO_MATCH");
    assert_eq!(outcome("ptr6-changed"), "RECORD_CHANGED");
    assert_eq!(results["ptr6-changed"]["current_record_hash"], CURRENT);
    assert_eq!(outcome("ptr7-invalid"), "INVALID_QUERY");
    assert!(
        results["ptr7-invalid"]["diagnostic"]
            .as_str()
            .unwrap()
            .contains("invalid query")
    );
    assert_eq!(outcome("ptr8-dangling"), "DANGLING_REFERENCE");
    assert_eq!(results["ptr8-dangling"]["current_record_hash"], Value::Null);
    assert_eq!(results["ptr1-ok"]["current_record_hash"], CURRENT);
}

#[test]
fn all_ok_selection_exits_zero_and_repeated_or_helper_captures_count_once() {
    let fixture = Fixture::new("ok");
    let root = code_repo(&fixture);
    let twice = "(function_item) @item\n(function_item name: (identifier) @helper) @item";
    fixture.pointer(
        "p-twice",
        REPO,
        "REQ-FIX-0001",
        "solo",
        twice,
        "exactly_one",
    );
    fixture.pointer(
        "p-alpha",
        REPO,
        "REQ-FIX-0001",
        "src/lib.rs",
        ALPHA,
        "exactly_one",
    );
    let (code, report) = fixture.validate(&[&root], &[]);
    assert_eq!(code, 0, "{report}");
    let results = by_id(&report);
    assert_eq!(results["p-twice"]["scoped_count"], 1);
    assert_eq!(
        results["p-twice"]["matches"],
        json!([{"file": "solo/solo.rs", "start_byte": 0, "end_byte": 12}])
    );
}

#[test]
fn precedence_picks_one_primary_result_under_concurrent_failures() {
    let fixture = Fixture::new("precedence");
    let root = code_repo(&fixture);
    let stale = "3".repeat(64);
    fixture.pointer_with(
        "a-dangling-invalid",
        REPO,
        "REQ-FIX-0099",
        "nowhere",
        "(oops",
        "exactly_one",
        &stale,
    );
    fixture.pointer_with(
        "b-invalid-changed",
        REPO,
        "REQ-FIX-0001",
        "nowhere",
        "(oops",
        "exactly_one",
        &stale,
    );
    fixture.pointer_with(
        "c-changed-nomatch",
        REPO,
        "REQ-FIX-0001",
        "nowhere",
        &query_named("delta"),
        "exactly_one",
        &stale,
    );
    fixture.pointer_with(
        "d-changed-ambiguous",
        REPO,
        "REQ-FIX-0001",
        "src",
        "(function_item) @item",
        "exactly_one",
        &stale,
    );
    fixture.pointer(
        "e-ambiguous-not-moved",
        REPO,
        "REQ-FIX-0001",
        "src",
        "(function_item) @item",
        "exactly_one",
    );
    let (code, report) = fixture.validate(&[&root], &[]);
    assert_eq!(code, 1);
    let results = by_id(&report);
    for (id, expected) in [
        ("a-dangling-invalid", "DANGLING_REFERENCE"),
        ("b-invalid-changed", "INVALID_QUERY"),
        ("c-changed-nomatch", "RECORD_CHANGED"),
        ("d-changed-ambiguous", "RECORD_CHANGED"),
        ("e-ambiguous-not-moved", "AMBIGUOUS"),
    ] {
        assert_eq!(results[id]["result"], expected, "{id}");
    }
}

#[test]
fn filters_select_by_repo_record_and_their_intersection() {
    let fixture = Fixture::new("filters");
    let root = code_repo(&fixture);
    let other = fixture.repo("other", OTHER, &[("src/lib.rs", LIB)]);
    fixture.pointer(
        "a1",
        REPO,
        "REQ-FIX-0001",
        "src/lib.rs",
        ALPHA,
        "exactly_one",
    );
    fixture.pointer(
        "a2",
        REPO,
        "ADR-FIX-0001",
        "src/lib.rs",
        ALPHA,
        "exactly_one",
    );
    fixture.pointer(
        "b1",
        OTHER,
        "REQ-FIX-0001",
        "src/lib.rs",
        ALPHA,
        "exactly_one",
    );
    let ids = |filters: &[&str]| {
        let (_, report) = fixture.validate(&[&root, &other], filters);
        by_id(&report).into_keys().collect::<Vec<_>>()
    };
    assert_eq!(ids(&[]), ["a1", "a2", "b1"]);
    assert_eq!(ids(&["--repo", REPO]), ["a1", "a2"]);
    assert_eq!(ids(&["--record", "REQ-FIX-0001"]), ["a1", "b1"]);
    assert_eq!(ids(&["--repo", OTHER, "--record", "REQ-FIX-0001"]), ["b1"]);
    let (code, report) = fixture.validate(&[&root], &["--record", "NFR-FIX-0001"]);
    assert_eq!(
        (code, report),
        (0, json!({"results": [], "marker_diagnostics": []}))
    );
}

#[test]
fn missing_checkout_or_database_is_a_typed_error_not_ok() {
    let fixture = Fixture::new("missing");
    let root = code_repo(&fixture);
    fixture.pointer(
        "a1",
        REPO,
        "REQ-FIX-0001",
        "src/lib.rs",
        ALPHA,
        "exactly_one",
    );
    let (code, report) = fixture.validate(&[], &[]);
    assert_eq!(
        (code, &report["error"]["code"]),
        (2, &json!("MISSING_CHECKOUT"))
    );
    let (code, report) = raptor(&[
        "implements",
        "validate",
        "--db",
        fixture.dir.join("absent.sqlite").to_str().unwrap(),
        "--repo-root",
        root.to_str().unwrap(),
    ]);
    assert_eq!(
        (code, &report["error"]["code"]),
        (2, &json!("SNAPSHOT_UNREADABLE"))
    );
    assert!(!fixture.dir.join("absent.sqlite").exists());
}

#[test]
fn validate_never_writes_pointer_files_or_the_database() {
    let fixture = Fixture::new("readonly");
    let root = code_repo(&fixture);
    fixture.pointer_with(
        "p",
        REPO,
        "REQ-FIX-0001",
        "src/lib.rs",
        &query_named("gamma"),
        "exactly_one",
        &"4".repeat(64),
    );
    let pointer_file = root.join(".raptor/implements/REQ-FIX-0001.toml");
    let before = (
        fs::read(&pointer_file).unwrap(),
        fs::read(fixture.db()).unwrap(),
    );
    for _ in 0..2 {
        assert_eq!(fixture.validate(&[&root], &[]).0, 1);
    }
    assert_eq!(
        before,
        (
            fs::read(&pointer_file).unwrap(),
            fs::read(fixture.db()).unwrap()
        )
    );
}

#[test]
fn matches_regenerate_exact_spans_per_commit_and_replace_only_that_snapshot() {
    let fixture = Fixture::new("matches");
    let root = fixture.repo("code", REPO, &[("src/lib.rs", "fn alpha() {}\n")]);
    let first = git(&root, &["rev-parse", "HEAD"]);
    fixture.pointer(
        "p-alpha",
        REPO,
        "REQ-FIX-0001",
        "src/lib.rs",
        ALPHA,
        "exactly_one",
    );
    fixture.pointer(
        "p-any",
        REPO,
        "ADR-FIX-0001",
        "src",
        "(function_item name: (identifier) @helper) @item",
        "at_least_one",
    );
    let (code, report) = fixture.matches(&root, "HEAD", &[]);
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["commit"], first);
    let hash = |text: &str| format!("{:x}", Sha256::digest(text.as_bytes()));
    let alpha_first = (
        "p-alpha".to_owned(),
        first.clone(),
        "src/lib.rs".to_owned(),
        0,
        13,
        hash("fn alpha() {}"),
    );
    let any_first = (
        "p-any".to_owned(),
        first.clone(),
        "src/lib.rs".to_owned(),
        0,
        13,
        hash("fn alpha() {}"),
    );
    assert_eq!(
        fixture.match_rows(),
        [alpha_first.clone(), any_first.clone()]
    );

    write_files(
        &root,
        &[("src/lib.rs", "// moved\nfn beta() {}\n\nfn alpha() {}\n")],
    );
    let second = commit(&root, "2026-02-02T00:00:00Z");
    Connection::open(fixture.db())
        .unwrap()
        .execute(
            "INSERT INTO implementation_matches VALUES ('p-alpha', ?1, 'src/lib.rs', 1, 2, ?2)",
            (&second, "5".repeat(64)),
        )
        .unwrap();
    let (code, _) = fixture.matches(&root, &second, &["--record", "REQ-FIX-0001"]);
    assert_eq!(code, 0);
    let alpha_second = (
        "p-alpha".to_owned(),
        second.clone(),
        "src/lib.rs".to_owned(),
        23,
        36,
        hash("fn alpha() {}"),
    );
    assert_eq!(fixture.match_rows(), [alpha_first, alpha_second, any_first]);
    let hashes: Vec<String> = Connection::open(fixture.db())
        .unwrap()
        .prepare("SELECT record_hash FROM implementation_pointers ORDER BY id")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(hashes, [CURRENT, CURRENT]);
    let (code, again) = fixture.matches(&root, &first, &[]);
    assert_eq!((code, &again["commit"]), (0, &json!(first)));
    assert_eq!(fixture.match_rows().len(), 3);
}

#[test]
fn match_table_rejects_rows_violating_the_derived_contract() {
    let fixture = Fixture::new("reject");
    fixture.pointer("p", REPO, "REQ-FIX-0001", "src", ALPHA, "exactly_one");
    let db = Connection::open(fixture.db()).unwrap();
    db.execute_batch("PRAGMA foreign_keys = ON").unwrap();
    let insert = |pointer: &str, start: i64, end: i64, hash: &str| {
        db.execute(
            "INSERT INTO implementation_matches VALUES (?1, 'c', 'f', ?2, ?3, ?4)",
            (pointer, start, end, hash),
        )
    };
    assert!(insert("missing-pointer", 0, 1, &"a".repeat(64)).is_err());
    assert!(insert("p", 2, 1, &"a".repeat(64)).is_err());
    assert!(insert("p", 0, 1, "not-a-hash").is_err());
}

#[test]
fn invalid_query_in_matches_reports_error_and_writes_no_rows() {
    let fixture = Fixture::new("bad-query");
    let root = fixture.repo("code", REPO, &[("src/lib.rs", "fn alpha() {}\n")]);
    fixture.pointer(
        "p",
        REPO,
        "REQ-FIX-0001",
        "src",
        "(function_item",
        "exactly_one",
    );
    let (code, report) = fixture.matches(&root, "HEAD", &[]);
    assert_eq!(code, 1);
    assert!(
        report["pointers"][0]["error"]
            .as_str()
            .unwrap()
            .contains("invalid query")
    );
    assert!(fixture.match_rows().is_empty());
}

#[test]
fn validate_ignores_git_ignored_files_like_matches_does() {
    let fixture = Fixture::new("ignored");
    let source = "def target():\n    pass\n";
    let root = fixture.repo(
        "code",
        REPO,
        &[
            (".gitignore", ".venv/\ntarget/\n"),
            ("app/main.py", source),
            (".venv/lib/site.py", source),
            ("target/gen.py", source),
            ("app/untracked_helper.txt", "not python\n"),
        ],
    );
    write_files(&root, &[("app/new_untracked.py", "x = 1\n")]);
    let query = r#"(function_definition name: (identifier) @name (#eq? @name "target")) @item"#;
    Connection::open(fixture.db())
        .unwrap()
        .execute(
            "INSERT INTO implementation_pointers VALUES ('py', 'REQ-FIX-0001', ?1, '.', \
             'python', ?2, 'item', 'exactly_one', 'implementation', 'c0', ?3, \
             '.raptor/implements/x.toml', '2026-01-01T00:00:00.000000000Z', 0)",
            (REPO, query, CURRENT),
        )
        .unwrap();
    let (code, report) = fixture.validate(&[&root], &[]);
    assert_eq!(code, 0, "{report}");
    assert_eq!(
        report["results"][0]["matches"],
        json!([{"file": "app/main.py", "start_byte": 0, "end_byte": 22}])
    );
    let (code, _) = fixture.matches(&root, "HEAD", &[]);
    assert_eq!(code, 0);
    let files: Vec<String> = fixture.match_rows().into_iter().map(|row| row.2).collect();
    assert_eq!(files, ["app/main.py"]);
}
