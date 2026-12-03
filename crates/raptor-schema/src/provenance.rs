//! Per-repository provenance tables: implementation pointers (REQ-RAP-0014),
//! record ownership inventory (REQ-RAP-0006) and source stamps (REQ-RAP-0017).
//!
//! Pointer rows deliberately carry no foreign key to the record tables: a
//! pointer owned by another repository survives removal of its target and is
//! diagnosed as `DANGLING_REFERENCE` by validation instead.

/// Exact column order of `implementation_pointers` (REQ-RAP-0014).
pub const POINTER_COLUMNS: [&str; 13] = [
    "id",
    "record_id",
    "repo_id",
    "path_glob",
    "language",
    "query",
    "capture",
    "expect",
    "kind",
    "repo_commit",
    "record_hash",
    "source_file",
    "source_mtime",
];

/// Allowed `expect` values.
pub const POINTER_EXPECT: [&str; 2] = ["exactly_one", "at_least_one"];
/// Allowed `kind` values.
pub const POINTER_KIND: [&str; 2] = ["implementation", "test"];

pub(crate) fn ddl() -> String {
    let columns = POINTER_COLUMNS
        .iter()
        .map(|name| match *name {
            "id" => "id TEXT NOT NULL PRIMARY KEY".to_owned(),
            "expect" => format!(
                "expect TEXT NOT NULL CHECK (expect IN ({}))",
                quoted(&POINTER_EXPECT)
            ),
            "kind" => format!(
                "kind TEXT NOT NULL CHECK (kind IN ({}))",
                quoted(&POINTER_KIND)
            ),
            "record_hash" => "record_hash TEXT NOT NULL CHECK (length(record_hash) = 64 \
                              AND record_hash NOT GLOB '*[^0-9a-f]*')"
                .to_owned(),
            other => format!("{other} TEXT NOT NULL CHECK ({other} <> '')"),
        })
        .collect::<Vec<_>>()
        .join(", ");
    [
        format!("CREATE TABLE implementation_pointers ({columns});"),
        "CREATE TABLE record_inventory (record_id TEXT NOT NULL PRIMARY KEY, \
         repo_id TEXT NOT NULL CHECK (repo_id <> ''));"
            .to_owned(),
        "CREATE TABLE source_stamps (repo_id TEXT NOT NULL PRIMARY KEY, \
         repo_commit TEXT NOT NULL, sources TEXT NOT NULL CHECK (json_valid(sources)));"
            .to_owned(),
    ]
    .join("\n")
}

fn quoted(values: &[&str]) -> String {
    values
        .iter()
        .map(|value| format!("'{value}'"))
        .collect::<Vec<_>>()
        .join(", ")
}
