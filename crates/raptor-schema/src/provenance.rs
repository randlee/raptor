//! Per-repository provenance tables: implementation pointers (REQ-RAP-0014),
//! record ownership inventory (REQ-RAP-0006) and source stamps (REQ-RAP-0017).
//!
//! Pointer rows deliberately carry no foreign key to the record tables: a
//! pointer owned by another repository survives removal of its target and is
//! diagnosed as `DANGLING_REFERENCE` by validation instead.

/// Exact column order of `implementation_pointers` (REQ-RAP-0014).
pub const POINTER_COLUMNS: [&str; 14] = [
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
    "hot_path",
];

/// Exact column order of the derived `implementation_matches` (REQ-RAP-0015).
pub const MATCH_COLUMNS: [&str; 6] = [
    "pointer_id",
    "commit",
    "file",
    "start_byte",
    "end_byte",
    "node_hash",
];

const MATCH_COLUMNS_DDL: [&str; 6] = [
    "pointer_id TEXT NOT NULL REFERENCES implementation_pointers(id) ON DELETE CASCADE",
    "\"commit\" TEXT NOT NULL CHECK (\"commit\" <> '')",
    "file TEXT NOT NULL CHECK (file <> '')",
    "start_byte INTEGER NOT NULL CHECK (start_byte >= 0)",
    "end_byte INTEGER NOT NULL CHECK (end_byte >= start_byte)",
    "node_hash TEXT NOT NULL CHECK (length(node_hash) = 64 AND node_hash NOT GLOB '*[^0-9a-f]*')",
];

// `match_generations` records each (pointer, commit) whose matches were
// generated, so a generated empty match set is distinct from no baseline.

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
            "hot_path" => {
                "hot_path INTEGER NOT NULL DEFAULT 0 CHECK (hot_path IN (0, 1))".to_owned()
            }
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
         repo_id TEXT NOT NULL CHECK (repo_id <> ''), \
         record_hash TEXT NOT NULL CHECK (length(record_hash) = 64));"
            .to_owned(),
        format!(
            "CREATE TABLE implementation_matches ({}, \
             PRIMARY KEY (pointer_id, \"commit\", file, start_byte, end_byte));",
            MATCH_COLUMNS_DDL.join(", ")
        ),
        "CREATE TABLE match_generations (pointer_id TEXT NOT NULL \
         REFERENCES implementation_pointers(id) ON DELETE CASCADE, \
         \"commit\" TEXT NOT NULL CHECK (\"commit\" <> ''), \
         PRIMARY KEY (pointer_id, \"commit\"));"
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
