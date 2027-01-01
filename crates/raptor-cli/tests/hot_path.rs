//! REQ-RAP-0019 touch and REQ-RAP-0020 markers over fixed fixture
//! repositories: fixed bytes, fixed commit dates; no sleeps, clocks or network.

use rusqlite::Connection;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const RECORDS: &str = "urn:raptor:repo:fixture-records";
const CODE: &str = "urn:raptor:repo:fixture-code";
const NFR: &str = "NFR-FIX-0001";
const HASH: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const HOT_QUERY: &str = r#"(function_item name: (identifier) @name (#eq? @name "hot")) @item"#;
const MARKER: &str = "// HOT PATH NFR-FIX-0001: change only to improve its benchmark";

struct Fixture {
    dir: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

impl Fixture {
    /// A records repository with a stamped DB, and a code repository at c0.
    fn new(name: &str, code: &[(&str, &str)]) -> Self {
        let dir = std::env::temp_dir().join(format!("raptor-hot-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let fixture = Self { dir };
        let records = fixture.records();
        identity(&records, RECORDS);
        write(
            &records,
            &[
                (
                    ".raptor/sources.toml",
                    "[[sources]]\nroot = \"docs\"\ninclude = [\"requirements.md\"]\nexclude = []\n",
                ),
                (
                    "docs/requirements.md",
                    "# Requirements\n\n## NFR-FIX-0001: Fast\n\nHot loop under 1 ms by \
                     avoiding allocation.\n",
                ),
                (
                    ".raptor/implements/NFR-FIX-0001.toml",
                    "[[pointers]]\nrecord = \"NFR-FIX-0001\"\n",
                ),
            ],
        );
        git(&records, &["init", "-q"]);
        let records_head = commit(&records, "2026-01-01T00:00:00Z");
        let db = Connection::open(fixture.db()).unwrap();
        db.execute_batch(&raptor_schema::sql_ddl()).unwrap();
        db.execute(
            "INSERT INTO source_stamps (repo_id, repo_commit, sources) VALUES (?1, ?2, ?3)",
            (RECORDS, &records_head, fixture.sources().to_string()),
        )
        .unwrap();
        let root = fixture.code();
        identity(&root, CODE);
        write(&root, code);
        git(&root, &["init", "-q"]);
        commit(&root, "2026-02-01T00:00:00Z");
        fixture
    }

    fn records(&self) -> PathBuf {
        self.dir.join("records")
    }

    fn code(&self) -> PathBuf {
        self.dir.join("code")
    }

    fn db(&self) -> PathBuf {
        self.dir.join("raptor.sqlite")
    }

    fn sources(&self) -> Value {
        let root = self.records();
        json!(
            [
                ".raptor/implements/NFR-FIX-0001.toml",
                "docs/requirements.md"
            ]
            .iter()
            .map(|path| json!({
                "path": path,
                "sha256": format!("{:x}", Sha256::digest(fs::read(root.join(path)).unwrap()))
            }))
            .collect::<Vec<_>>()
        )
    }

    fn pointer(&self, id: &str, record: &str, glob: &str, query: &str, hot: bool) {
        self.pointer_in("rust", id, record, glob, query, hot);
    }

    fn pointer_in(
        &self,
        language: &str,
        id: &str,
        record: &str,
        glob: &str,
        query: &str,
        hot: bool,
    ) {
        Connection::open(self.db())
            .unwrap()
            .execute(
                "INSERT INTO implementation_pointers VALUES (?1, ?2, ?3, ?4, ?8, ?5, 'item', \
                 'at_least_one', 'implementation', 'c0', ?6, '.raptor/implements/x.toml', \
                 '2026-01-01T00:00:00.000000000Z', ?7)",
                (id, record, CODE, glob, query, HASH, hot, language),
            )
            .unwrap();
    }

    /// Every non-Git file under the fixture (DB, index, records, pointer and
    /// source files) with its bytes.
    fn inputs(&self) -> Vec<(PathBuf, Vec<u8>)> {
        fn walk(dir: &Path, found: &mut Vec<(PathBuf, Vec<u8>)>) {
            let mut entries: Vec<_> = fs::read_dir(dir)
                .unwrap()
                .map(|e| e.unwrap().path())
                .collect();
            entries.sort();
            for path in entries {
                if path.file_name().is_some_and(|name| name == ".git") {
                    continue;
                }
                if path.is_dir() {
                    walk(&path, found);
                } else {
                    let bytes = fs::read(&path).unwrap();
                    found.push((path, bytes));
                }
            }
        }
        let mut found = Vec::new();
        walk(&self.dir, &mut found);
        found
    }

    /// Record the baseline: generate matches at the code repository's HEAD.
    fn baseline(&self) {
        let (code, report) = raptor(&[
            "implements",
            "matches",
            "--db",
            self.db().to_str().unwrap(),
            "--repo-root",
            self.code().to_str().unwrap(),
            "--commit",
            "HEAD",
        ]);
        assert_eq!(code, 0, "{report}");
    }

    /// Write an index snapshot carrying the same rows as the DB.
    fn index(&self) -> PathBuf {
        let db = Connection::open(self.db()).unwrap();
        let rows = |sql: &str| -> Vec<Value> {
            let mut statement = db.prepare(sql).unwrap();
            let names: Vec<String> = statement
                .column_names()
                .into_iter()
                .map(str::to_owned)
                .collect();
            statement
                .query_map([], |row| {
                    let mut object = serde_json::Map::new();
                    for (index, name) in names.iter().enumerate() {
                        let value: rusqlite::types::Value = row.get(index)?;
                        object.insert(
                            name.clone(),
                            match value {
                                rusqlite::types::Value::Integer(n) if name == "hot_path" => {
                                    json!(n == 1)
                                }
                                rusqlite::types::Value::Integer(n) => json!(n),
                                rusqlite::types::Value::Text(text) => json!(text),
                                _ => Value::Null,
                            },
                        );
                    }
                    Ok(Value::Object(object))
                })
                .unwrap()
                .map(Result::unwrap)
                .collect()
        };
        let stamps: Vec<Value> = rows("SELECT repo_id, repo_commit, sources FROM source_stamps")
            .into_iter()
            .map(|mut stamp| {
                stamp["sources"] =
                    serde_json::from_str(stamp["sources"].as_str().unwrap()).unwrap();
                stamp
            })
            .collect();
        let index = json!({
            "implementation_pointers": rows("SELECT * FROM implementation_pointers"),
            "implementation_matches": rows("SELECT * FROM implementation_matches"),
            "match_generations": rows("SELECT * FROM match_generations"),
            "source_stamps": stamps,
        });
        let path = self.dir.join("index.json");
        fs::write(&path, index.to_string()).unwrap();
        path
    }

    fn touch_with(&self, flag: &str, snapshot: &Path, base: &str, head: &str) -> (i32, Value) {
        self.touch_args(flag, snapshot, base, head, &[])
    }

    fn touch_args(
        &self,
        flag: &str,
        snapshot: &Path,
        base: &str,
        head: &str,
        extra: &[&str],
    ) -> (i32, Value) {
        let before = self.inputs();
        let records = self.records();
        let code = self.code();
        let mut args = vec![
            "implements",
            "touch",
            "--records-root",
            records.to_str().unwrap(),
            "--repo-root",
            code.to_str().unwrap(),
            "--base",
            base,
            "--head",
            head,
            flag,
            snapshot.to_str().unwrap(),
        ];
        args.extend(extra);
        let result = raptor(&args);
        assert!(self.inputs() == before, "touch changed an input file");
        result
    }

    /// Touch over the DB and the index: both give the same answer and every
    /// input file is byte-identical afterwards.
    fn touch(&self, base: &str, head: &str) -> (i32, Value) {
        self.touch_extra(base, head, &[])
    }

    fn touch_extra(&self, base: &str, head: &str, extra: &[&str]) -> (i32, Value) {
        let from_db = self.touch_args("--db", &self.db(), base, head, extra);
        let index = self.index();
        let from_index = self.touch_args("--index", &index, base, head, extra);
        assert_eq!(from_db, from_index, "index and DB snapshots disagree");
        from_db
    }

    fn change(&self, files: &[(&str, &str)], date: &str) -> String {
        write(&self.code(), files);
        commit(&self.code(), date)
    }
}

fn identity(root: &Path, repo_id: &str) {
    write(
        root,
        &[(
            ".raptor/identity.json",
            &json!({"identity_version": "1.0.0", "repository_id": repo_id, "documents": {}})
                .to_string(),
        )],
    );
}

fn write(root: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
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

fn hash(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

const HOT_RS: &str = "fn hot() { 1 }\n\nfn cold() {}\n";

fn hot_fixture(name: &str) -> (Fixture, String) {
    let fixture = Fixture::new(
        name,
        &[
            ("src/hot.rs", HOT_RS),
            ("src/other.rs", "fn other() {}\n"),
            ("README.md", "x\n"),
        ],
    );
    fixture.pointer("ptr-hot", NFR, "src/hot.rs", HOT_QUERY, true);
    fixture.pointer("ptr-cold", NFR, "src", "(function_item) @item", false);
    fixture.baseline();
    let base = git(&fixture.code(), &["rev-parse", "HEAD"]);
    (fixture, base)
}

#[test]
fn no_hot_pins_returns_empty_without_parsing() {
    let fixture = Fixture::new("nopins", &[("src/hot.rs", HOT_RS)]);
    fixture.pointer("ptr-cold", NFR, "src", "(function_item) @item", false);
    fixture.baseline();
    let base = git(&fixture.code(), &["rev-parse", "HEAD"]);
    let head = fixture.change(
        &[("src/hot.rs", "fn hot() { 2 }\n")],
        "2026-02-02T00:00:00Z",
    );
    let (code, report) = fixture.touch(&base, &head);
    assert_eq!(
        (code, report),
        (
            0,
            json!({"repo_id": CODE, "base": base, "head": head, "touched_pins": [],
                   "baselines_not_at_base": []})
        )
    );
}

#[test]
fn changed_files_outside_pinned_globs_are_not_touches() {
    let (fixture, base) = hot_fixture("nomatch");
    let head = fixture.change(
        &[("src/other.rs", "fn other() { 9 }\n"), ("README.md", "y\n")],
        "2026-02-02T00:00:00Z",
    );
    let (code, report) = fixture.touch(&base, &head);
    assert_eq!((code, &report["touched_pins"]), (0, &json!([])));
}

#[test]
fn matching_file_with_untouched_node_and_span_shift_is_not_a_touch() {
    let (fixture, base) = hot_fixture("untouched");
    let head = fixture.change(
        &[("src/hot.rs", "\n\nfn hot() { 1 }\n\nfn cold() { 3 }\n")],
        "2026-02-02T00:00:00Z",
    );
    let (code, report) = fixture.touch(&base, &head);
    assert_eq!((code, &report["touched_pins"]), (0, &json!([])));
}

#[test]
fn touched_node_is_returned_as_data_with_exit_zero() {
    let (fixture, base) = hot_fixture("touched");
    let head = fixture.change(
        &[("src/hot.rs", "fn hot() { 2 }\n\nfn cold() {}\n")],
        "2026-02-02T00:00:00Z",
    );
    let (code, report) = fixture.touch(&base, &head);
    assert_eq!(code, 0, "touching is data, not an error");
    assert_eq!(
        report["touched_pins"],
        json!([{
            "record_id": NFR,
            "file": "src/hot.rs",
            "pointer_id": "ptr-hot",
            "repo_id": CODE,
            "baseline_commit": base,
            "recorded": [{"start_byte": 0, "end_byte": 14, "node_hash": hash("fn hot() { 1 }")}],
            "head": [{"start_byte": 0, "end_byte": 14, "node_hash": hash("fn hot() { 2 }")}],
        }])
    );
}

#[test]
fn moved_file_is_a_removal_and_an_addition() {
    let fixture = Fixture::new("moved", &[("src/hot.rs", HOT_RS)]);
    fixture.pointer("ptr-hot", NFR, "src", HOT_QUERY, true);
    fixture.baseline();
    let base = git(&fixture.code(), &["rev-parse", "HEAD"]);
    git(&fixture.code(), &["mv", "src/hot.rs", "src/fast.rs"]);
    let head = commit(&fixture.code(), "2026-02-02T00:00:00Z");
    let (code, report) = fixture.touch(&base, &head);
    assert_eq!(code, 0);
    let summary: Vec<(String, usize, usize)> = report["touched_pins"]
        .as_array()
        .unwrap()
        .iter()
        .map(|pin| {
            (
                pin["file"].as_str().unwrap().to_owned(),
                pin["recorded"].as_array().unwrap().len(),
                pin["head"].as_array().unwrap().len(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            ("src/fast.rs".to_owned(), 0, 1),
            ("src/hot.rs".to_owned(), 1, 0)
        ]
    );
}

#[test]
fn stale_snapshot_is_refused_with_snapshot_stale() {
    let (fixture, base) = hot_fixture("stale");
    let head = fixture.change(
        &[("src/hot.rs", "fn hot() { 2 }\n\nfn cold() {}\n")],
        "2026-02-02T00:00:00Z",
    );
    write(
        &fixture.records(),
        &[("docs/requirements.md", "# Requirements\n\nchanged\n")],
    );
    for (flag, snapshot) in [("--db", fixture.db()), ("--index", fixture.index())] {
        let (code, report) = fixture.touch_with(flag, &snapshot, &base, &head);
        assert_eq!(code, 2, "{report}");
        assert_eq!(report["error"]["code"], "SNAPSHOT_STALE");
        assert_eq!(
            report["error"]["details"]["differing_paths"],
            json!(["docs/requirements.md"])
        );
        assert!(report.get("touched_pins").is_none(), "no partial result");
    }
}

#[test]
fn hot_pointer_without_generated_baseline_is_a_typed_error() {
    let fixture = Fixture::new("nobaseline", &[("src/hot.rs", HOT_RS)]);
    fixture.pointer("ptr-hot", NFR, "src/hot.rs", HOT_QUERY, true);
    let base = git(&fixture.code(), &["rev-parse", "HEAD"]);
    let (code, report) = fixture.touch_with("--db", &fixture.db(), &base, &base);
    assert_eq!(
        (code, &report["error"]["code"]),
        (2, &json!("BASELINE_MISSING"))
    );
}

// ---- REQ-RAP-0020 markers ------------------------------------------------

fn marker_fixture(name: &str, files: &[(&str, &str)]) -> Fixture {
    let fixture = Fixture::new(name, files);
    // The NFR record and its inventory hash keep validate's results OK.
    let db = Connection::open(fixture.db()).unwrap();
    let records: Value = serde_json::from_str(
        &fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/records.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let row = records["requirements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == NFR)
        .unwrap()
        .as_object()
        .unwrap();
    let names: Vec<&String> = row.keys().collect();
    let values = names.iter().map(|name| match &row[*name] {
        Value::Null => None,
        Value::String(value) => Some(value.clone()),
        value => Some(value.to_string()),
    });
    db.execute(
        &format!(
            "INSERT INTO requirements ({}) VALUES ({})",
            names
                .iter()
                .map(|name| name.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            vec!["?"; names.len()].join(", ")
        ),
        rusqlite::params_from_iter(values),
    )
    .unwrap();
    db.execute(
        "INSERT INTO record_inventory VALUES (?1, ?2, ?3)",
        (NFR, RECORDS, HASH),
    )
    .unwrap();
    fixture
}

fn validate(fixture: &Fixture, filters: &[&str]) -> (i32, Value) {
    let db = fixture.db();
    let code = fixture.code();
    let mut args = vec![
        "implements",
        "validate",
        "--db",
        db.to_str().unwrap(),
        "--repo-root",
        code.to_str().unwrap(),
    ];
    args.extend(filters);
    raptor(&args)
}

fn reasons(report: &Value) -> Vec<(String, String, Value)> {
    report["marker_diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            assert_eq!(item["code"], "HOT_PATH_MARKER_MISMATCH");
            (
                item["reason"].as_str().unwrap().to_owned(),
                item["file"].as_str().unwrap().to_owned(),
                item["record_id"].clone(),
            )
        })
        .collect()
}

#[test]
fn correctly_marked_nodes_pass_including_attached_doc_and_attributes() {
    let source = format!(
        "{MARKER}\nfn hot() {{}}\n\n{MARKER}\n/// Docs.\n#[inline]\nfn hot2() {{}}\n\
         \nconst S: &str = \"HOT PATH NFR-FIX-0001: change only to improve its benchmark\";\n"
    );
    let fixture = marker_fixture("marked", &[("src/hot.rs", &source)]);
    let query = r#"(function_item name: (identifier) @name (#match? @name "^hot")) @item"#;
    fixture.pointer("ptr-hot", NFR, "src/hot.rs", query, true);
    let before = fs::read(fixture.code().join("src/hot.rs")).unwrap();
    let (code, report) = validate(&fixture, &[]);
    assert_eq!(
        (code, &report["marker_diagnostics"]),
        (0, &json!([])),
        "{report}"
    );
    assert_eq!(fs::read(fixture.code().join("src/hot.rs")).unwrap(), before);
}

#[test]
fn marker_digits_follow_the_checkout_record_id_digits_setting() {
    let hot = format!("{MARKER}\nfn hot() {{}}\n");
    let fixture = marker_fixture("digits", &[("src/hot.rs", &hot)]);
    fixture.pointer("ptr-hot", NFR, "src/hot.rs", HOT_QUERY, true);
    let (code, report) = validate(&fixture, &[]);
    assert_eq!(
        (code, &report["marker_diagnostics"]),
        (0, &json!([])),
        "{report}"
    );
    let config = fixture.code().join(".raptor/raptor.toml");
    fs::write(&config, "record_id_digits = 3\n").unwrap();
    let (code, report) = validate(&fixture, &[]);
    assert_eq!(code, 1, "{report}");
    assert_eq!(
        reasons(&report),
        [
            (
                "INVALID_MARKER".to_owned(),
                "src/hot.rs".to_owned(),
                Value::Null
            ),
            (
                "POINTER_WITHOUT_MARKER".to_owned(),
                "src/hot.rs".to_owned(),
                json!(NFR)
            ),
        ]
    );
    fs::write(&config, "record_id_digits = 5\n").unwrap();
    let (code, report) = validate(&fixture, &[]);
    assert_eq!(code, 2, "{report}");
    assert_eq!(report["error"]["code"], "CONFIG_INVALID", "{report}");
    assert!(
        report["error"]["message"]
            .as_str()
            .unwrap()
            .contains("record_id_digits of 3 or 4")
    );
}

#[test]
fn marker_mismatches_fail_validate_with_typed_diagnostics() {
    let hot = "// HOT PATH NFR-FIX-0002: change only to improve its benchmark\nfn hot() {}\n\
               \n// unrelated\n// HOT PATH NFR-FIX-0001: change only to improve its benchmark\n\
               \nfn hot_missing() {}\n";
    let stray = "// HOT PATH NFR-FIX-0001 change it\nfn a() {}\n// HOT PATH: oops\nfn b() {}\n\
                 // HOT PATH NFR-FIX-0003: change only to improve its benchmark\nfn c() {}\n";
    let fixture = marker_fixture(
        "mismatch",
        &[("src/hot.rs", hot), ("tools/stray.rs", stray)],
    );
    let query = r#"(function_item name: (identifier) @name (#match? @name "^hot")) @item"#;
    fixture.pointer("ptr-hot", NFR, "src/hot.rs", query, true);
    let (code, report) = validate(&fixture, &[]);
    assert_eq!(code, 1, "{report}");
    let id = |text: &str| json!(text);
    assert_eq!(
        reasons(&report),
        [
            // Valid but wrong id at a hot node: exactly two diagnostics.
            (
                "MARKER_WITHOUT_POINTER".into(),
                "src/hot.rs".into(),
                id("NFR-FIX-0002")
            ),
            (
                "POINTER_WITHOUT_MARKER".into(),
                "src/hot.rs".into(),
                id(NFR)
            ),
            // A marker separated from its node by a blank line is not attached.
            (
                "MARKER_WITHOUT_POINTER".into(),
                "src/hot.rs".into(),
                id(NFR)
            ),
            (
                "POINTER_WITHOUT_MARKER".into(),
                "src/hot.rs".into(),
                id(NFR)
            ),
            ("INVALID_MARKER".into(), "tools/stray.rs".into(), id(NFR)),
            (
                "INVALID_MARKER".into(),
                "tools/stray.rs".into(),
                Value::Null
            ),
            (
                "MARKER_WITHOUT_POINTER".into(),
                "tools/stray.rs".into(),
                id("NFR-FIX-0003")
            ),
        ]
    );
    let first = &report["marker_diagnostics"][0];
    assert_eq!(first["pointer_id"], Value::Null);
    assert_eq!(report["marker_diagnostics"][1]["pointer_id"], "ptr-hot");

    // Filtered by record: unselected NFR markers and id-less invalid markers are ignored.
    let (code, filtered) = validate(&fixture, &["--record", NFR]);
    assert_eq!(code, 1);
    assert_eq!(
        reasons(&filtered),
        [
            (
                "POINTER_WITHOUT_MARKER".into(),
                "src/hot.rs".into(),
                id(NFR)
            ),
            (
                "MARKER_WITHOUT_POINTER".into(),
                "src/hot.rs".into(),
                id(NFR)
            ),
            (
                "POINTER_WITHOUT_MARKER".into(),
                "src/hot.rs".into(),
                id(NFR)
            ),
            ("INVALID_MARKER".into(), "tools/stray.rs".into(), id(NFR)),
        ]
    );
}

#[test]
fn non_hot_pointer_requires_no_marker_but_its_marker_is_stray() {
    let source = format!("fn plain() {{}}\n{MARKER}\nfn hot() {{}}\n");
    let fixture = marker_fixture("nonhot", &[("src/hot.rs", &source)]);
    fixture.pointer(
        "ptr-plain",
        NFR,
        "src/hot.rs",
        "(function_item) @item",
        false,
    );
    let (code, report) = validate(&fixture, &[]);
    assert_eq!(code, 1);
    assert_eq!(
        reasons(&report),
        [(
            "MARKER_WITHOUT_POINTER".to_owned(),
            "src/hot.rs".to_owned(),
            json!(NFR)
        )]
    );
}

// ---- REQ-RAP-0019 additional touch coverage ------------------------------

/// Make the snapshot stale by committing a records change: HEAD moves too.
fn stale_records(fixture: &Fixture) -> (String, String) {
    let recorded = git(&fixture.records(), &["rev-parse", "HEAD"]);
    write(
        &fixture.records(),
        &[("docs/requirements.md", "# Requirements\n\nchanged\n")],
    );
    let current = commit(&fixture.records(), "2026-03-01T00:00:00Z");
    (recorded, current)
}

fn assert_stale(report: &Value, recorded: &str, current: &str) {
    let error = &report["error"];
    assert_eq!(error["code"], "SNAPSHOT_STALE", "{report}");
    assert_eq!(error["details"]["recorded_commit"], recorded);
    assert_eq!(error["details"]["current_commit"], current);
    assert_eq!(
        error["details"]["differing_paths"],
        json!(["docs/requirements.md"])
    );
    let action = error["action"].as_str().unwrap();
    assert!(
        action.contains("import") && action.contains("raptor implements matches"),
        "{action}"
    );
    assert!(report.get("touched_pins").is_none(), "no partial result");
}

#[test]
fn stale_snapshot_is_refused_on_the_no_pin_fast_path() {
    let fixture = Fixture::new("stalenopin", &[("src/hot.rs", HOT_RS)]);
    let base = git(&fixture.code(), &["rev-parse", "HEAD"]);
    let index = fixture.index();
    let (recorded, current) = stale_records(&fixture);
    for (flag, snapshot) in [("--db", fixture.db()), ("--index", index)] {
        let (code, report) = fixture.touch_with(flag, &snapshot, &base, &base);
        assert_eq!(code, 2);
        assert_stale(&report, &recorded, &current);
    }
}

#[test]
fn stale_snapshot_is_refused_on_the_no_intersection_fast_path() {
    let (fixture, base) = hot_fixture("stalenomatch");
    let head = fixture.change(&[("README.md", "y\n")], "2026-02-02T00:00:00Z");
    let index = fixture.index();
    let (recorded, current) = stale_records(&fixture);
    for (flag, snapshot) in [("--db", fixture.db()), ("--index", index)] {
        let (code, report) = fixture.touch_with(flag, &snapshot, &base, &head);
        assert_eq!(code, 2);
        assert_stale(&report, &recorded, &current);
    }
}

#[test]
fn malformed_inputs_are_typed_errors_without_partial_results() {
    let (fixture, base) = hot_fixture("malformed");
    let garbage = fixture.dir.join("garbage.json");
    fs::write(&garbage, "not json").unwrap();
    let (code, report) = fixture.touch_with("--index", &garbage, &base, &base);
    assert_eq!(
        (code, &report["error"]["code"]),
        (2, &json!("SNAPSHOT_INVALID"))
    );

    let mut index: Value = serde_json::from_slice(&fs::read(fixture.index()).unwrap()).unwrap();
    index["implementation_matches"] = json!("not rows");
    let bad = fixture.dir.join("bad-index.json");
    fs::write(&bad, index.to_string()).unwrap();
    let (code, report) = fixture.touch_with("--index", &bad, &base, &base);
    assert_eq!(
        (code, &report["error"]["code"]),
        (2, &json!("SNAPSHOT_INVALID"))
    );

    let (code, report) = fixture.touch_with("--db", &fixture.db(), "no-such-revision", &base);
    assert_eq!(
        (code, &report["error"]["code"]),
        (2, &json!("COMMIT_UNREADABLE"))
    );
    assert!(report.get("touched_pins").is_none());
}

#[test]
fn query_failure_is_a_typed_error_not_a_clean_result() {
    let fixture = Fixture::new("queryfail", &[("src/hot.rs", HOT_RS)]);
    fixture.pointer("ptr-bad", NFR, "src/hot.rs", "(function_item @item", true);
    let base = git(&fixture.code(), &["rev-parse", "HEAD"]);
    // A recorded (empty) generation, so the failure is the head query itself.
    Connection::open(fixture.db())
        .unwrap()
        .execute(
            "INSERT INTO match_generations VALUES ('ptr-bad', ?1)",
            [&base],
        )
        .unwrap();
    let head = fixture.change(
        &[("src/hot.rs", "fn hot() { 2 }\n")],
        "2026-02-02T00:00:00Z",
    );
    for (flag, snapshot) in [("--db", fixture.db()), ("--index", fixture.index())] {
        let (code, report) = fixture.touch_with(flag, &snapshot, &base, &head);
        assert_eq!(
            (code, &report["error"]["code"]),
            (2, &json!("QUERY_FAILED"))
        );
        assert!(report.get("touched_pins").is_none());
    }
}

#[test]
fn duplicates_added_captures_and_deleted_files_end_to_end() {
    let fixture = Fixture::new(
        "multiset",
        &[
            ("src/a.rs", "fn hot() {}\nfn hot() {}\n"),
            ("src/b.rs", "fn hot() {}\n"),
            ("src/gone.rs", "fn hot() {}\n"),
        ],
    );
    fixture.pointer("ptr-hot", NFR, "src", HOT_QUERY, true);
    fixture.baseline();
    let base = git(&fixture.code(), &["rev-parse", "HEAD"]);
    fs::remove_file(fixture.code().join("src/gone.rs")).unwrap();
    let head = fixture.change(
        &[
            // One of two identical captures removed.
            ("src/a.rs", "fn hot() {}\n"),
            // A second capture added beside an unchanged one.
            ("src/b.rs", "fn hot() {}\nfn hot() { 2 }\n"),
        ],
        "2026-02-02T00:00:00Z",
    );
    let (code, report) = fixture.touch(&base, &head);
    assert_eq!(code, 0);
    let same = hash("fn hot() {}");
    assert_eq!(
        report["touched_pins"]
            .as_array()
            .unwrap()
            .iter()
            .map(|pin| (
                pin["file"].clone(),
                pin["recorded"].clone(),
                pin["head"].clone()
            ))
            .collect::<Vec<_>>(),
        [
            (
                json!("src/a.rs"),
                json!([{"start_byte": 12, "end_byte": 23, "node_hash": same}]),
                json!([])
            ),
            (
                json!("src/b.rs"),
                json!([]),
                json!([{"start_byte": 12, "end_byte": 26, "node_hash": hash("fn hot() { 2 }")}])
            ),
            (
                json!("src/gone.rs"),
                json!([{"start_byte": 0, "end_byte": 11, "node_hash": same}]),
                json!([])
            ),
        ]
    );
}

#[test]
fn record_filter_selects_only_that_nfrs_pins() {
    let fixture = Fixture::new(
        "recordfilter",
        &[("src/hot.rs", HOT_RS), ("src/fast.rs", "fn hot() {}\n")],
    );
    fixture.pointer("ptr-one", NFR, "src/hot.rs", HOT_QUERY, true);
    fixture.pointer("ptr-two", "NFR-FIX-0002", "src/fast.rs", HOT_QUERY, true);
    fixture.baseline();
    let base = git(&fixture.code(), &["rev-parse", "HEAD"]);
    let head = fixture.change(
        &[
            ("src/hot.rs", "fn hot() { 2 }\n"),
            ("src/fast.rs", "fn hot() { 3 }\n"),
        ],
        "2026-02-02T00:00:00Z",
    );
    let ids = |report: &Value| -> Vec<String> {
        report["touched_pins"]
            .as_array()
            .unwrap()
            .iter()
            .map(|pin| pin["pointer_id"].as_str().unwrap().to_owned())
            .collect()
    };
    let (code, all) = fixture.touch(&base, &head);
    assert_eq!(
        (code, ids(&all)),
        (0, vec!["ptr-one".to_owned(), "ptr-two".to_owned()])
    );
    let (code, one) = fixture.touch_extra(&base, &head, &["--record", "NFR-FIX-0002"]);
    assert_eq!((code, ids(&one)), (0, vec!["ptr-two".to_owned()]));
}

#[test]
fn baseline_generation_not_at_base_is_flagged() {
    let (fixture, generated) = hot_fixture("notatbase");
    let base = fixture.change(&[("README.md", "y\n")], "2026-02-02T00:00:00Z");
    let head = fixture.change(&[("README.md", "z\n")], "2026-02-03T00:00:00Z");
    let (code, report) = fixture.touch(&base, &head);
    assert_eq!(code, 0);
    assert_eq!(
        report["baselines_not_at_base"],
        json!([{"pointer_id": "ptr-hot", "record_id": NFR, "baseline_commit": generated}])
    );
    let (_, at_base) = fixture.touch(&generated, &head);
    assert_eq!(at_base["baselines_not_at_base"], json!([]));
}

// ---- REQ-RAP-0020 additional marker coverage -----------------------------

fn validate_unchanged(fixture: &Fixture, filters: &[&str]) -> (i32, Value) {
    let before = fixture.inputs();
    let result = validate(fixture, filters);
    assert!(fixture.inputs() == before, "validate changed an input file");
    result
}

#[test]
fn filters_scope_markers_and_unselected_markers_only_fail_unfiltered() {
    let hot = format!("{MARKER}\nfn hot() {{}}\n");
    let stray = "// HOT PATH NFR-FIX-0003: change only to improve its benchmark\nfn c() {}\n";
    let fixture = marker_fixture("scoped", &[("src/hot.rs", &hot), ("tools/stray.rs", stray)]);
    fixture.pointer("ptr-hot", NFR, "src/hot.rs", HOT_QUERY, true);
    let (code, all) = validate_unchanged(&fixture, &[]);
    assert_eq!(code, 1);
    assert_eq!(
        reasons(&all),
        [(
            "MARKER_WITHOUT_POINTER".to_owned(),
            "tools/stray.rs".to_owned(),
            json!("NFR-FIX-0003")
        )]
    );
    for filters in [
        vec!["--repo", CODE],
        vec!["--record", NFR],
        vec!["--repo", CODE, "--record", NFR],
    ] {
        let (code, report) = validate_unchanged(&fixture, &filters);
        assert_eq!(
            (code, &report["marker_diagnostics"]),
            (0, &json!([])),
            "{filters:?}"
        );
    }
}

#[test]
fn repo_filter_alone_and_with_record_report_selected_failures() {
    let hot =
        "fn hot() {}\n// HOT PATH NFR-FIX-0003: change only to improve its benchmark\nfn c() {}\n";
    let fixture = marker_fixture("repofilter", &[("src/hot.rs", hot)]);
    fixture.pointer("ptr-hot", NFR, "src/hot.rs", HOT_QUERY, true);
    let missing = (
        "POINTER_WITHOUT_MARKER".to_owned(),
        "src/hot.rs".to_owned(),
        json!(NFR),
    );
    for filters in [vec!["--repo", CODE], vec!["--repo", CODE, "--record", NFR]] {
        let (code, report) = validate_unchanged(&fixture, &filters);
        assert_eq!(
            (code, reasons(&report)),
            (1, vec![missing.clone()]),
            "{filters:?}"
        );
    }
    let (code, report) = validate_unchanged(&fixture, &["--repo", "urn:raptor:repo:none"]);
    assert_eq!((code, &report["marker_diagnostics"]), (0, &json!([])));
}

#[test]
fn mid_line_capture_start_takes_the_marker_on_the_line_above() {
    let source = format!("{MARKER}\nconst A: u8 = 1; fn hot() {{}}\n");
    let fixture = marker_fixture("midline", &[("src/hot.rs", &source)]);
    fixture.pointer("ptr-hot", NFR, "src/hot.rs", HOT_QUERY, true);
    let (code, report) = validate_unchanged(&fixture, &[]);
    assert_eq!(
        (code, &report["marker_diagnostics"]),
        (0, &json!([])),
        "{report}"
    );
}

#[test]
fn unrelated_comment_between_marker_and_node_detaches_the_marker() {
    let source = format!("{MARKER}\n// unrelated\nfn hot() {{}}\n");
    let fixture = marker_fixture("unrelated", &[("src/hot.rs", &source)]);
    fixture.pointer("ptr-hot", NFR, "src/hot.rs", HOT_QUERY, true);
    let (code, report) = validate_unchanged(&fixture, &[]);
    assert_eq!(code, 1);
    assert_eq!(
        reasons(&report),
        [
            (
                "MARKER_WITHOUT_POINTER".to_owned(),
                "src/hot.rs".to_owned(),
                json!(NFR)
            ),
            (
                "POINTER_WITHOUT_MARKER".to_owned(),
                "src/hot.rs".to_owned(),
                json!(NFR)
            ),
        ]
    );
}

#[test]
fn wrong_id_yields_exactly_two_diagnostics_with_marker_and_node_spans() {
    let wrong = "// HOT PATH NFR-FIX-0002: change only to improve its benchmark";
    let source = format!("{wrong}\nfn hot() {{}}\n");
    let fixture = marker_fixture("wrongspans", &[("src/hot.rs", &source)]);
    fixture.pointer("ptr-hot", NFR, "src/hot.rs", HOT_QUERY, true);
    let (code, report) = validate_unchanged(&fixture, &[]);
    assert_eq!(code, 1);
    let node_start = wrong.len() + 1;
    let summary: Vec<Value> = report["marker_diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            json!([
                item["reason"],
                item["record_id"],
                item["pointer_id"],
                item["span"]
            ])
        })
        .collect();
    assert_eq!(
        summary,
        [
            json!(["MARKER_WITHOUT_POINTER", "NFR-FIX-0002", null,
                   {"start_byte": 0, "end_byte": wrong.len(), "line": 1}]),
            json!(["POINTER_WITHOUT_MARKER", NFR, "ptr-hot",
                   {"start_byte": node_start, "end_byte": node_start + 11, "line": 2}]),
        ]
    );
}

#[test]
fn python_markers_follow_the_same_rules() {
    let good =
        "# HOT PATH NFR-FIX-0001: change only to improve its benchmark\ndef hot():\n    pass\n";
    let missing = "def hot():\n    pass\n";
    let literal = "S = \"# HOT PATH NFR-FIX-0001: change only to improve its benchmark\"\n";
    let invalid = "# HOT PATH NFR-FIX-0001 change it\nx = 1\n";
    let fixture = marker_fixture(
        "python",
        &[
            ("app/good.py", good),
            ("app/missing.py", missing),
            ("app/literal.py", literal),
            ("tools/invalid.py", invalid),
        ],
    );
    let query = r#"(function_definition name: (identifier) @name (#eq? @name "hot")) @item"#;
    fixture.pointer_in("python", "ptr-py", NFR, "app", query, true);
    let (code, report) = validate_unchanged(&fixture, &[]);
    assert_eq!(code, 1, "{report}");
    assert_eq!(
        reasons(&report),
        [
            (
                "POINTER_WITHOUT_MARKER".to_owned(),
                "app/missing.py".to_owned(),
                json!(NFR)
            ),
            (
                "INVALID_MARKER".to_owned(),
                "tools/invalid.py".to_owned(),
                json!(NFR)
            ),
        ]
    );
}

#[test]
fn non_utf8_matching_head_file_is_code_unreadable_not_a_removal() {
    let (fixture, base) = hot_fixture("nonutf8");
    fs::write(
        fixture.code().join("src/hot.rs"),
        b"fn hot() { \xff\xfe }\n",
    )
    .unwrap();
    let head = commit(&fixture.code(), "2026-02-02T00:00:00Z");
    for (flag, snapshot) in [("--db", fixture.db()), ("--index", fixture.index())] {
        let (code, report) = fixture.touch_with(flag, &snapshot, &base, &head);
        assert_eq!(code, 2, "{report}");
        assert_eq!(report["error"]["code"], "CODE_UNREADABLE");
        assert_eq!(report["error"]["details"]["file"], "src/hot.rs");
        assert!(report.get("touched_pins").is_none(), "no partial result");
    }
}
