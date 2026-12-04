# Raptor Requirements

**ID Range:** REQ-RAP-0001 through REQ-RAP-0020  
**Status:** Draft  
**Created:** 2026-09-22  
**Last Updated:** 2026-12-03  
**Owner:** Rand Lee  
**Version:** 0.2.0  

---

## Overview

Raptor is a Dolt database that records requirements, architecture, plans,
tests, observability and reporting for AI agent access. It is version
controlled so every piece of traceability information across an organization
has history. Plans link to REQ, ADR, NFR, design and test items by id or URL,
which is how agents are given proper context. The database is searchable and
queryable by product, repository and module.

The product has not started. The Python scripts under `scripts/` are import
scripts only. They read existing Markdown corpora, one of several source
repositories to be mined, and produce a SQLite file holding every item and
header field those corpora have today. That file is the
fixture the product is tested against. The scripts are not the product and
must not grow into one.

---

## REQ-RAP-0001: Version-controlled traceability store

**Status:** Draft  

### Requirement Statement

**MUST statements:**

- Raptor MUST store requirements, non-functional requirements, architecture
  decisions, plans, design documents, test plans, observability and reporting
  records in a Dolt database.
- Every change to a record MUST be versioned.

### Rationale

Every piece of traceability information across an organization has history.

### Success Criteria

**Acceptance Criteria:**

- [ ] A record's earlier values are retrievable after it changes.

## REQ-RAP-0002: Items are the unit of record

**Status:** Draft  

### Requirement Statement

**MUST statements:**

- Each REQ, NFR, ADR, design document and test plan MUST be one row.
- Status, Created, Last Updated and Version MUST be columns on that row,
  edited per item.

### Rationale

In Markdown these fields could only be set once per file.

### Success Criteria

**Acceptance Criteria:**

- [ ] Two items from one source file carry different Status values after
  import.

## REQ-RAP-0003: Raptor links

**Status:** Draft  

### Requirement Statement

**MUST statements:**

- Plans and other documents MUST be able to reference items by id or by URL.
- Raptor MUST resolve those links.

### Rationale

An agent can pull the referenced items into its context.

### Success Criteria

**Acceptance Criteria:**

- [ ] Given an item's id or URL, Raptor returns that item.

## REQ-RAP-0004: Queryable by product, repository and module

**Status:** Draft  

### Requirement Statement

**MUST statements:**

- Every item MUST be searchable.
- Every item MUST be filterable by product, repository and module.

### Rationale

Agents are given context scoped to the product, repository or module they
work in.

### Success Criteria

**Acceptance Criteria:**

- [ ] Given a consuming repository's `.raptor/` mapping, a query scoped to
  that repository, product or module returns only the items the mapping
  names.

## REQ-RAP-0005: Agent access

**Status:** Draft  

### Requirement Statement

**MUST statements:**

- Agents MUST read and write Raptor through the `raptor` command-line tool
  in `crates/raptor-cli`.

### Rationale

Giving agents proper context is the purpose of the product.

### Success Criteria

**Acceptance Criteria:**

- [ ] An agent reads and writes an item using no tool other than `raptor`.

## REQ-RAP-0006: Import from existing Markdown

**Status:** Approved  

### Requirement Statement

**MUST statements:**

- Raptor MUST import configured Markdown corpora into SQLite.
- The SQLite output MUST retain every source record in full.
- Re-importing a repository MUST remove its previously imported records absent from its current record inventory.
- Re-importing a repository MUST preserve records owned by other repositories.
- Each import report MUST list the records removed by that import.
- Source documents MUST be corrected in their own repository rather than
  worked around in the import scripts.

### Rationale

Rand's per-repository inventory ruling, relayed by arch-ai on 2 Dec, replaces one-time corpus import: compare the importing repository's stored inventory with its current source selection. Apply that repository's delta rather than deleting the whole database, so imports do not erase another repository's work.

The SQLite database is the test fixture for the product. There are several
source repositories; none is named in this repository.

### Success Criteria

**Acceptance Criteria:**

- [ ] The SQLite database holds every item and header field the corpus has.
- [ ] The scripts contain no rule specific to one repository.
- [ ] Persist a per-repository inventory of imported record identities and ownership alongside the schema-defined rows. On re-import, insert new records, update changed records and delete only the importing repository's previously imported records that are absent from its current configured inventory. Leave other repositories' records and provenance unchanged. The import report lists each committed deletion by record id and owning repo_id; an empty deletion set is an explicit empty list. This is a deliberate import, not automatic regeneration on stale.
- [ ] With two fixed repositories, import A and B, remove one unreferenced record from A and re-import A. Verify A's removed record is absent and listed in its report, its retained record remains, and B's rows are identical. Repeat with B's pointer targeting the removed A record: A still commits the deletion, the report lists the new orphan, B's pointer bytes/fields do not change, and validating B returns DANGLING_REFERENCE for that pointer. Repeat without changes to get no deletions. Apply inventory changes atomically. If removing A's record leaves a pointer owned by B without a target, A's import proceeds; B's pointer row is unchanged and A's import report lists that newly orphaned pointer by pointer id, owning repo_id and missing record_id. Another repository's pointer cannot block A from deleting its own record. B's implements validate reports the retained pointer as DANGLING_REFERENCE. Use fixed source fixtures and os.utime values with no sleeps or wall-clock dependence.

## REQ-RAP-0007: Per-repository `.raptor/` folder

**Status:** Draft  

### Requirement Statement

**MUST statements:**

- Each repository MUST store all of its Raptor-specific data in a `.raptor/`
  folder at the repository root, as TOML and other files.

### Rationale

Its primary purpose is consumption of Raptor data: mapping the repository's
code and documents to Raptor database classes and id ranges. Its secondary
purpose is ingress: configuration for importing and syncing information, such
as Markdown files, between the repository and the Raptor database.

### Success Criteria

**Acceptance Criteria:**

- [ ] No Raptor-specific file exists in a repository outside `.raptor/`.

## REQ-RAP-0008: Ingress settings

**Status:** Draft  

### Requirement Statement

**MUST statements:**

- The ingress files in a repository's `.raptor/` folder MUST declare which
  folders contain documents Raptor should ingest.
- The ingress files MUST declare a pointer to the current Raptor database:
  in production a URL that works on every computer; for test a full path,
  or better, an environment variable that names the database location.

### Rationale

Documents not under Raptor control are ignored.

### Success Criteria

**Acceptance Criteria:**

- [ ] A document outside the declared folders is not ingested.
- [ ] The database pointer resolves on a second computer without editing.

## REQ-RAP-0009: Date and time are stored and exchanged in UTC

**Status:** Draft  

### Requirement Statement

**MUST statements:**

- Every date or time Raptor stores (SQLite, Dolt) or passes in JSON MUST be
  UTC, in ISO 8601 form.
- Human-facing output (HTML, non-JSON reports) MUST show local time.
- A value with no time component, such as `2026-09-22` from a Markdown
  header, MUST be stored as that ISO 8601 date and MUST NOT be given a time
  or zone.

### Rationale

One clock in storage and on the wire; the reader's clock only where a
person reads.

### Success Criteria

**Acceptance Criteria:**

- [ ] `generated` in an extract index parses as ISO 8601 UTC.
- [ ] A `**Created:** 2026-09-22` header is stored as `2026-09-22` exactly.

## REQ-RAP-0010: Record query for judge-jev

**Status:** Draft  

### Requirement Statement

**MUST statements:**

- Raptor MUST return one or more REQ, NFR or ADR records by id, in the
  order requested, with statements and acceptance criteria as structured
  JSON.
- Raptor MUST list records filtered by type and status.
- Raptor MUST answer in one envelope, `{success, data, error}`, with typed
  error codes for an unknown id, a malformed id, a missing database and a
  database that is not Raptor's.
- Raptor MUST open the record database read-only for queries.

**MUST NOT statements:**

- Raptor MUST NOT return partial data when any requested id is unknown.

### Rationale

judge-jev reads records only through Raptor (judge-jev REQ-JEV-0001). This
contract is what judge-jev depends on; the Raptor team notifies judge-jev
maintenance before changing it.

### Success Criteria

**Acceptance Criteria:**

- [ ] `get` with two known ids returns both records in argument order.
- [ ] `get` with one unknown id returns `UNKNOWN_ID` naming it and no data.
- [ ] A query leaves the database file byte-identical.

## REQ-RAP-0011: Statement modal mismatch is reported

**Status:** Draft  

### Requirement Statement

**MUST statements:**

- Import MUST report `MODAL_MISMATCH`, naming the file and line, when a
  statement's own normative keyword differs from the modal of the label it
  is listed under.

**MUST NOT statements:**

- Import MUST NOT change a statement's modal to match its keyword.

### Rationale

Raptor takes a statement's modal from its label. judge-jev judges whether a
MUST is violated, so a MUST NOT stored as MUST gives a wrong verdict. The
source document is corrected, not the importer.

### Success Criteria

**Acceptance Criteria:**

- [ ] A `MUST NOT` line under `MUST statements:` produces one
  `MODAL_MISMATCH` naming its file and line.

## REQ-RAP-0012: Import diagnostics are compiler grade

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- Each import diagnostic MUST give the file, line and column of the
  offending text, or of the place the missing text belongs.
- Each import diagnostic MUST name its rule, the record id and the field.
- Each import diagnostic MUST quote the offending source line.
- Each import diagnostic MUST state what was found and what the schema
  expects, distinguishing a missing section from an empty one.
- Each import diagnostic MUST give a fix that, applied as written, clears
  it.
- Import MUST report every diagnostic in a run, not stop at the first.
- Import MUST emit diagnostics both as JSON and as human-readable text in
  `file:line:column: error[RULE]` form.

**MUST NOT statements:**

- A fix MUST NOT supply placeholder content for a missing or empty field;
  the diagnostic stays until the content is written.

### Rationale

Importing is how a document becomes schema compliant. Thousands of
records across repositories must be brought into the schema, and each
diagnostic is the instruction for one edit. Today an empty `### Rationale`
section is reported as "Found ''; expected Rationale." at the record
heading, not at the section.

### Success Criteria

**Acceptance Criteria:**

- [ ] An empty `### Rationale` section is reported at the section's line
  as empty, not missing.
- [ ] An absent `### Rationale` section is reported at the line where it
  belongs, with the heading to add.
- [ ] Applying every machine edit to the atm-bd-orchestration requirement
  documents leaves each empty-section diagnostic in place.
- [ ] A document with three defects reports all three in one run.


## REQ-RAP-0013: Committed implementation-pointer files

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- Raptor MUST accept pointer files containing multiple implementation pointers for one record.
- Raptor MUST report a typed diagnostic for an invalid pointer entry.

### Rationale

Proposed hot-path amendment from #110/#111, aligned with Rand’s approved close-hook design (2026-12-03 16:22): hot_path is optional pointer metadata, excluded from pointer identity, and changing it alone preserves derived matches. Raptor supplies local pin data for the read-only touch check; atm_bd owns close-flow enforcement. This amendment requires approval.

Pointer configuration belongs to Raptor, not each consumer. An array of tables in one file per record is the smallest change to the existing per-record layout that supports many pointers; there is no competing structural force requiring an ADR. A committed verified_record_hash survives DB regeneration and avoids Git-history walks or silently moving the verification baseline. The required field was introduced by jj-lead and approved by arch-ai (2 Dec).

### Success Criteria

**Acceptance Criteria:**

- [ ] Use one .raptor/implements/<RECORD-ID>.toml file per record in each importing repository. It contains a nonempty [[pointers]] array of tables; every entry record equals the filename stem. This permits multiple implementation and test entries per record, and the same record may have independently maintained pointer files in several repositories. A repository owns and commits its files; no file is shared across repository checkouts.
- [ ] Each entry requires string fields record, path_glob, language, query, capture, expect, kind and verified_record_hash, plus optional boolean hot_path. Missing hot_path defaults to false; reject every other unknown field. All required strings are nonblank. record is a syntactically valid canonical record id; initial target existence is checked at import under REQ-RAP-0014; REQ-RAP-0016 diagnoses retained pointers whose target was later removed. expect is exactly_one or at_least_one; kind is implementation or test. capture is the named query capture without a leading @; the query names it with @. verified_record_hash is a lowercase 64-hex SHA-256 value. No repo_id or repo field is accepted: repo_id comes from .raptor/identity.json, as described in [docs/configuration.md](configuration.md). Retain source-file and entry-position provenance for diagnostics.
- [ ] path_glob is a repository-relative file, directory or glob. A directory selects its source files recursively; a glob uses case-sensitive POSIX path matching. Expansion is in lexical path order. Reject absolute paths, .. components and resolved files escaping the importing repository. language names the tree-sitter grammar; query is passed unchanged to sitr with each selected UTF-8 source file. Count only the capture named by capture; other query captures are not implementation matches.
- [ ] Normalised record text is the full imported Markdown record section, from its record-id heading to the next heading at that level or EOF, excluding file-level metadata. Convert CRLF and CR to LF, remove trailing spaces and tabs from each line, remove leading/trailing blank lines, and append exactly one LF; preserve other characters, indentation and internal blank lines. Hash the UTF-8 bytes with SHA-256. verified_record_hash is written by the repo team after verification, not calculated silently at import. The committed baseline is preserved on import and regeneration.
- [ ] Deterministic tests use fixed fixture repositories with one file containing two pointer entries, a second repository pointing to the same record, both kind values and expect values, plus wrong types, unknown fields, missing fields, a record/filename mismatch and unsafe paths. Assert typed diagnostics with file, entry, field and the existing REQ-RAP-0012 location/fix contract. Set mtimes with os.utime to fixed values; no sleeps or wall clock. Equivalent CRLF/trailing-space record fixtures hash identically; a changed sentence hashes differently.


## REQ-RAP-0014: Import implementation pointers into the schema-defined database

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- Raptor MUST import each valid pointer entry into implementation_pointers.
- Re-importing a repository MUST remove its pointer rows absent from its current pointer inventory.
- Re-importing a repository MUST preserve pointer rows owned by other repositories.
- Each import report MUST list the pointer rows removed by that import.
- Raptor MUST diagnose a pointer whose record is absent from the imported record database.

### Rationale

Proposed hot-path amendment from #110/#111, aligned with Rand’s approved close-hook design (2026-12-03 16:22): hot_path is optional pointer metadata, excluded from pointer identity, and changing it alone preserves derived matches. Raptor supplies local pin data for the read-only touch check; atm_bd owns close-flow enforcement. This amendment requires approval.

Current raptor-schema emits req and dec tables, not an artifacts table. Pointers extend that schema and refer to its records. Repository provenance separates independently maintained pointers even when they target the same record. Records and pointers remain source-owned data imported by Raptor; consumers do not parse docs/ or .raptor/.

### Success Criteria

**Acceptance Criteria:**

- [ ] Extend raptor-schema's generated SQLite schema alongside the existing req and dec tables. implementation_pointers has exactly these columns: id (primary key), record_id, repo_id, path_glob, language, query, capture, expect, kind, repo_commit, record_hash, source_file, source_mtime and hot_path (boolean, default false). For a new or changed pointer entry at import, record_id must exist in req(id) or dec(id); otherwise report DANGLING_REFERENCE. Do not invent an artifacts table or replace the canonical tables. An unchanged pointer owned by another repository is retained if its target is later removed; target deletion is not blocked, cascaded into that pointer or rolled back. Validation diagnoses that retained orphan under REQ-RAP-0016.
- [ ] Copy record to record_id; take repo_id from the importing repository's identity.json URN; copy the other entry fields directly. Copy verified_record_hash to record_hash, preserving the team's baseline. Copy hot_path as a boolean, defaulting to false when absent. Exclude hot_path from pointer_id; toggling only this flag preserves the id and all existing implementation_matches rows. repo_commit is the importing repository commit. source_file is the repository-relative pointer-file path; source_mtime preserves the source timestamp in UTC ISO 8601 form without losing filesystem precision. id uniquely identifies the pointer row, and multiple rows may share record_id and repo_id.
- [ ] Maintain an imported-pointer inventory per repo_id. On deliberate re-import of A, insert new rows, update changed rows and delete only A's previously imported pointer rows absent from the current pointer inventory. Preserve retained pointer identities and leave all B rows and provenance untouched, including when B points to the same record. List each committed pointer-row deletion by pointer id, record_id and repo_id in the import report; no removals is an explicit empty list. Invalidate matches for removed or changed pointers, except a hot_path-only toggle: it changes neither pointer_id nor stored match rows. Apply the import atomically with the record inventory in REQ-RAP-0006; no whole-database deletion is part of a per-repository import. Record deletion proceeds even when another repository's pointer targets it. Keep that pointer row unchanged and list it as a newly orphaned pointer in the importing repository's report, including pointer id, owner and missing target; later validation of the pointer owner reports DANGLING_REFERENCE.
- [ ] The Raptor-produced JSON index exposes an implementation_pointers array with the same row fields and reference semantics. SQLite and index consumers observe the same pointer set. At import, stamp both outputs with a per-repository sources list of {path, sha256} and the repository commit. Each path is repository-relative and each digest is SHA-256 of the raw file bytes. The list covers the current sources.toml record selection and pointer files, sorted by path; added or removed selected paths change the list. The read-only freshness check in REQ-RAP-0017 consumes this stamp. The local snapshot exposes hot_path pointers with record_id, path_glob and their recorded implementation_matches node_hash/file/pointer provenance from REQ-RAP-0015 so the close-hook consumer can select candidate pins without source parsing or network calls; a missing generated baseline is not an empty pin set. The identity and source-selection configuration follow [docs/configuration.md](configuration.md). A missing target record produces DANGLING_REFERENCE at import, naming the pointer entry, record id and source field, rather than silently discarding it. Existing req/dec record import behavior is preserved.
- [ ] Deterministic fixture tests import two repositories, repeat one import, remove one entry and attempt an unknown REQ and ADR target. Check all columns, isolation by repo_id, target membership for newly imported entries and equivalent DB/index rows. Include A removing a record still targeted by B: A's import succeeds and reports the newly orphaned B pointer, B's row remains identical, and validating B diagnoses that pointer as DANGLING_REFERENCE. Toggle only hot_path and assert that pointer_id and pre-existing match rows remain identical apart from the pointer flag. Set all source mtimes through os.utime; compare ordered results, not database page layout or wall time.


## REQ-RAP-0015: Regenerate matches from named query captures

**Status:** Approved  

### Requirement Statement

**MUST statements:**

- Raptor MUST regenerate implementation_matches by executing the pointer queries at the requested commit.
**MUST NOT statements:**

- Raptor MUST NOT accept match rows as source input.

### Rationale

Match rows are only produced by running the queries. They are derived evidence, not maintained pointers. They support locating all implementation spans for a record and detecting overlap between records. Teams edit pointer files when code moves across files or crates; tools regenerate match rows and never treat hand edits as authoritative.

### Success Criteria

**Acceptance Criteria:**

- [ ] The generated implementation_matches table has pointer_id referencing implementation_pointers(id), commit, file, start_byte, end_byte and node_hash. commit identifies the code snapshot queried; file is repository-relative. start_byte is inclusive and end_byte exclusive in UTF-8 source bytes. node_hash is SHA-256 of the exact captured bytes, without record-text normalisation. No manually supplied match rows are accepted as source input.
- [ ] Run each pointer query with its language against path_glob at the requested repository commit. Produce rows only for capture, ordered by pointer id, file and byte span; identical capture spans for one pointer are emitted once. Helper captures other than the named capture are excluded. Regeneration replaces that pointer's derived matches for the requested commit and preserves the pointer's committed record_hash baseline. A different commit is never represented as a match at the requested commit.
- [ ] Deterministic tests use a fixed fixture Git repository with two known commits and fixed source files. Run a query with a helper capture and a named implementation capture, verify exact byte spans and node hashes, move the node within a file at the second commit and regenerate. Check current spans, commit identity, removal of obsolete spans for the regenerated snapshot, retained matches for other pointers and rejection of a manually supplied match row. Set mtimes explicitly using os.utime; do not sleep or fetch moving branches.


## REQ-RAP-0016: Validate implementation queries through raptor-cli

**Status:** Approved  

### Requirement Statement

**MUST statements:**

- The raptor-cli subcommand raptor implements validate MUST report a validation result for each selected pointer.
- raptor implements validate MUST exit nonzero when any selected pointer is not OK.
- raptor implements validate MUST leave pointer files unchanged.

### Rationale

The integration branch already contains a Rust CLI, so this is a real raptor-cli subcommand rather than a speculative shell name. Validation diagnoses stale queries while teams keep authority over pointer edits and verification baselines.

### Success Criteria

**Acceptance Criteria:**

- [ ] Add implements validate to the existing Rust raptor-cli binary. Optional --repo <id> filters by repo_id URN and --record <id> by record_id; together they intersect. Without filters, select every imported pointer. Report pointer id, record id, repo id, result and current normalised record hash; use null for the current hash when the target record is absent. Print structured JSON using the existing CLI output/error conventions; an empty valid selection returns an empty result set, not invented pointer results.
- [ ] Results are DANGLING_REFERENCE when an imported pointer's target record no longer exists; OK when the named capture meets expect; NO_MATCH when no named capture occurs in path_glob or anywhere else in that repository; MOVED when the scoped query has zero named captures but the same query captures elsewhere in the repository; AMBIGUOUS when exactly_one has more than one distinct scoped capture; RECORD_CHANGED when the current record hash differs from record_hash; INVALID_QUERY when the query does not parse for language. at_least_one accepts any positive scoped count. For MOVED, include candidate paths and a suggested path_glob; never apply it.
- [ ] Use this precedence for one primary result per pointer: DANGLING_REFERENCE, then INVALID_QUERY, then RECORD_CHANGED, then scoped count results (OK or AMBIGUOUS), then MOVED or NO_MATCH for a zero scoped count. Show the current record hash, including for RECORD_CHANGED, so the team can re-verify and paste it into verified_record_hash. Validation never changes that field. Preserve invalid-query diagnostics and match provenance; no result claims verification of the code against the record's meaning.
- [ ] An all-OK selection exits zero; any non-OK result exits nonzero. Missing checkout or unreadable input is a typed CLI error with nonzero exit, not OK. The tool is intended for CI and pre-commit; moving a file without updating path_glob therefore fails validation and reports a manual remedy.
- [ ] Deterministic tests use fixed fixture repositories for each of the seven results, both expect values, each filter and their intersection, an empty selection, repeated captures and concurrent applicable failure conditions to test precedence. Compare pointer-file bytes before/after. Include a retained B pointer whose A-owned target was removed: validation emits DANGLING_REFERENCE with current_record_hash null, preserves B's row and source pointer, and exits nonzero. Fix source mtimes with os.utime and commits with fixture data; no sleeps, live network or wall-clock assumptions.


## REQ-RAP-0017: Detect stale derived pointer databases

**Status:** Approved  

### Requirement Statement

**MUST statements:**

- Raptor MUST determine database staleness from source digests and the records repository commit.
- A regenerated Raptor database MUST be rebuilt from its source inputs.
- raptor implements freshness MUST report a typed freshness result for the records repository.

**MUST NOT statements:**

- Raptor MUST NOT regenerate a database automatically.

### Rationale

A clone or checkout can change every mtime without changing source content, so timestamp-based freshness would give false stale results. Source digests plus the records repository commit give a clock-free check. Q14 is CLOSED by Rand's decision, relayed by arch-ai on 2 Dec at 19:02 PT: REPORT stale, never regenerate automatically. The freshness check reports state without changing the database; runtime staleness is not authority to delete or rebuild it. Explicit imports synchronize only their owning repository inventories. An explicitly requested regeneration remains a separate operation.

### Success Criteria

**Acceptance Criteria:**

- [ ] Use exactly the REQ-RAP-0014 source set: the records selected by .raptor/sources.toml plus the pointer files under .raptor/implements/. Recompute its path/SHA-256 list in path order and compare it with the stamped sources=[{path,sha256}] in the selected index or DB, together with the records repository working-tree HEAD. Do not add identity/configuration files or queried code inputs to that set. Follow [docs/configuration.md](configuration.md) to obtain the selection. The compared commit is not the code revision supplied for an implementation review. Mtimes, clocks and generation age do not affect freshness.
- [ ] Expose a read-only raptor-cli subcommand: raptor implements freshness --records-root <path> with exactly one of --index <path> or --db <path>. The records root identifies the repository whose source selection and working-tree HEAD are checked. Return a JSON freshness result with repo_id, state (fresh or stale), differing_paths, recorded_commit and current_commit. Added, removed, unreadable or digest-changed selected paths are stale; a commit mismatch is stale even when differing_paths is empty. Fresh exits zero; stale exits nonzero. Invalid snapshot format or an unreadable snapshot is a typed input diagnostic, not a fresh result.
- [ ] The check only reads the selected Raptor snapshot and current source bytes/HEAD. It never writes a pointer, changes verified_record_hash, edits the DB in place or regenerates it. An implementation consumer can map its stale result to its own typed refusal. The runtime follows the same REPORT policy: report stale with a regeneration instruction, never delete or rebuild automatically. SQLite and JSON inputs with the same stamp yield the same freshness state and differences.
- [ ] The SQLite database is derived: a separately requested manual regeneration rebuilds it from source inputs; records, pointer rows and match rows are never hand-edited in place. Deliberate per-repository imports apply only the inventory delta under REQ-RAP-0006 and REQ-RAP-0014, preserving other repositories rather than deleting all rows. The freshness check does not perform this operation. Staleness is per importing records repository; an unchanged repository is not stale merely because another was imported. Pointer source_mtime remains provenance, not a freshness criterion.
- [ ] Deterministic tests use fixed source/index/DB fixtures and fixed commits. Assert changed mtimes with unchanged bytes are fresh; changed bytes with preserved mtimes are stale; selected-path additions/removals and HEAD changes are stale. Set mtimes using os.utime, never sleep or use wall time. Test a records HEAD distinct from the code-review revision, both snapshot formats, malformed input and repeated read-only checks. Verify DB and source files byte-identical before/after and no regeneration call. Test the decided REPORT behavior: stale yields a typed stale result and no database deletion, rebuild, source write or implicit regeneration call. A separate explicit import may apply only its repository inventory delta.

### Implementation Notes

Q14 CLOSED — REPORT stale, never regenerate automatically (Rand via arch-ai, 2 Dec 19:02 PT). The digest-plus-commit stamp is accepted; mtimes are provenance only.


## REQ-RAP-0018: Designate hot-path implementation pointers

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- Raptor MUST retain the hot-path designation when importing a pointer.
- Raptor MUST reject a hot-path designation whose target is not an NFR.

### Rationale

Rand’s approved close-hook design (2026-12-03 16:22) uses local pinned hot functions linked to their performance NFR. An optional boolean is the minimal extension of the existing pointer format; a role enum would duplicate kind and introduce unnecessary states. jj-lead approved this field, NFR target and identity rule after PR #109. No ADR is needed for this small metadata extension.

### Success Criteria

**Acceptance Criteria:**

- [ ] Extend the REQ-RAP-0013 pointer TOML field set with exactly one optional boolean, hot_path. Missing and false both mean not hot; true designates a hot path. All existing required fields and other unknown-field checks remain. Mirror the designation into implementation_pointers and the produced index as hot_path (SQLite boolean representation, JSON boolean), including false when omitted. Do not change pointer identity when the flag changes, and do not overload kind: implementation and test retain their existing meanings.
- [ ] For hot_path=true, the existing record field names the NFR governing that node. The NFR author states a numeric performance bound and the mechanisms that deliver it. Raptor checks the imported record kind and identifier, not whether prose contains adequate mechanisms or whether code meets them. An unknown target follows the existing import DANGLING_REFERENCE rule; a known target that is not an NFR, or a non-boolean hot_path value, produces a typed BAD_VALUE diagnostic naming source file, entry and field. Existing retained-orphan behavior is unchanged.
- [ ] Deterministic fixture tests import absent/false/true flags, reject string and numeric flag values, and reject a hot flag targeting a REQ or ADR. Compare equivalent index/DB values and toggle only the flag to prove pointer id and query semantics remain unchanged. Verify that the local pin inventory exposes each hot pointer’s record id, file glob and recorded node hashes through its existing matches, without a network lookup. Use fixed source fixtures with explicit os.utime values; no sleeps, wall-clock dependence or live model. The fixture NFR carries a fixed bound and mechanism so the example does not imply that a bare marker substitutes for an NFR.


## REQ-RAP-0019: Return touched hot-path pins for the close hook

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- The hot-path touch check MUST return each touched hot-path pointer as data.
- The hot-path touch check MUST exit zero for every completed comparison.
- The hot-path touch check MUST leave its input snapshot unchanged.
- The hot-path touch check MUST refuse a stale input snapshot.
- The maximum launch-to-exit elapsed time of three sequential hot-path touch checks per sc-runtime close-hook benchmark case MUST be at most 2.5 seconds.

### Rationale

Rand approved the dev/fix task.close design at 16:22 on 2026-12-03, recorded in the shared sc-ai hot-path-close-hook-design.md. Raptor supplies local touched-pin data; atm_bd owns close-flow refusal, planning-label coverage and benchmark-line format checks. The check compares recorded pin hashes with code at the fixed SHA, parsing only changed files matching hot-pointer globs. It does not query both code revisions or generate a new baseline implicitly. The approved design supersedes the earlier touch-notification policy. Hash multiplicity detects additions/removals without treating line movement alone as a byte change.

### Success Criteria

**Acceptance Criteria:**

- [ ] Expose raptor implements touch --records-root <path> --repo-root <path> --base <commit> --head <fixed-sha> with exactly one of --index <path> or --db <path>, and optional --record <id> using the matches record filter. Resolve both revisions to exact commits. Select this repository’s currently imported hot_path=true pointers and their recorded implementation_matches hashes/provenance under REQ-RAP-0015. Before any success, run the REQ-RAP-0017 freshness check against the records root and selected snapshot. A stale result returns typed SNAPSHOT_STALE/nonzero with differing paths and recorded/current commits plus an explicit import/regenerate instruction. The records commit is distinct from the code fixed SHA; never require records HEAD to equal --head or switch checkouts. No stale snapshot is accepted through a fast path.
- [ ] With a fresh local snapshot, no selected hot pins returns touched_pins=[] without parsing code. Otherwise obtain changed paths using git diff --name-only <base>..<fixed-sha>, including removed paths and both sides of moves (disable rename collapsing). Intersect changed paths with selected pointer globs using the existing matches path semantics. No intersection returns touched_pins=[] without parsing code. Read no network source. On an intersection, parse only matching files at the fixed SHA through the matches tree-sitter engine, capture filter and node_hash construction. Use the current imported pointer definitions; do not load historical definitions or query base code. A deleted file has an empty head capture set.
- [ ] For each selected pointer and matching changed repo-relative file, compare the multiset of recorded node_hash values with the fixed-SHA capture hashes, preserving multiplicity. A changed hash, added capture or removed capture is a touch; a span shift with identical captured bytes in the same file alone is not. A move is a removal in the old file and an addition in the new file. Match equal hashes first. A valid recorded empty set is distinct from missing match-generation provenance; missing/invalid baseline data returns a typed input error/nonzero, never a clean empty result. Recorded hashes are the baseline; the check never refreshes them from Git or the fixed SHA.
- [ ] Return one JSON object with resolved base/head and touched_pins, sorted by record_id, file and pointer_id. Each entry identifies the NFR record_id, repo-relative file and pin (pointer_id), with repo_id and unmatched recorded/fixed-SHA spans and hashes as evidence. A completed comparison with no touches has touched_pins=[]. These entries are data, never warning entries or a HOT_PATH_TOUCHED refusal. Every completed comparison exits 0, regardless of touched-pin count. Malformed inputs, unreadable snapshots/code, missing baseline provenance or query failure return a typed error/nonzero, not partial success.
- [ ] Read-only applies to the JSON index, DB, recorded match baseline, pointers and source files; no writes, implicit import or regeneration. The check does not enforce labels, close refusal or benchmark-result lines. Those are atm_bd’s close-flow responsibilities under the approved design, outside Raptor’s output/exit contract. Marker/pointer integrity still fails validate under REQ-RAP-0020.
- [ ] Before rollout, run the sc-runtime close-hook benchmark on rand-m5 and rand-m4 where Raptor is available. Measure wall-clock elapsed seconds from touch-process launch to receipt of its complete JSON/exit status using a monotonic timer, including process startup. Use three sequential invocations per case; the maximum elapsed time must be <= 2.5 s. Also measure the entire dev/fix close hook, whose cap is 2.5 s. Include snapshot read/freshness, local pin lookup, changed-file diff/filter, matching-file parsing and serialization. Record machine, sc-runtime revision, index/baseline revision, exact command, changed-file/pin counts, elapsed time and full-hook elapsed time. Cover no pins, no matching changed file and matching changed files; touch-check plus the remaining hook steps must fit within 2.5 s in each measured case. jj-lead owns this rollout measurement; it is a performance benchmark, separate from deterministic functional tests.
- [ ] Deterministic tests drive fixed snapshots, source bytes and commits: no pins, no matching changed file, changed/added/deleted captures, duplicate hashes, span-only shifts, moves and non-hot pointers. Assert exact touched_pins and exit 0 for both touched and empty completed comparisons. Instrument the query boundary to prove only matching changed head files are parsed and no base query occurs. Test stale snapshots (including fast paths), records HEAD distinct from fixed SHA, missing baseline provenance, malformed input and query failure. Assert typed errors/nonzero and no partial clean result. Compare all input bytes before/after and assert no network or regeneration call. Use fixed mtimes through os.utime and controlled inputs, never sleeps, clocks, scheduling or load assumptions.


## REQ-RAP-0020: Keep source hot-path markers aligned with pointers

**Status:** Proposed

### Requirement Statement

**MUST statements:**

- Each hot-path match MUST have a source marker naming its NFR.
- raptor implements validate MUST report each marker mismatch as a typed diagnostic.
- raptor implements validate MUST exit nonzero when a marker mismatch is present.

### Rationale

Source comments identify pinned nodes before agents edit optimized code. Under Rand’s approved close-hook design (2026-12-03 16:22), marker/pointer mismatches still fail validate; touch data feeds atm_bd’s separate close flow. The marker is a locator/notice, not evidence of a benchmark or compliance with the NFR mechanisms. Jev mechanism judging belongs to judge-jev and is intentionally outside this Raptor change.

### Success Criteria

**Acceptance Criteria:**

- [ ] A source marker is a valid single-line comment in the pointer language whose payload is HOT PATH <NFR-ID>: change only to improve its benchmark. Place it on the physical line immediately above the line containing the capture start, including when the capture starts mid-line. Rust doc comments and attributes syntactically attached to that node may intervene; in that case the marker is immediately above the attached doc-comment/attribute prefix. Do not skip unrelated code/comments or blank lines. The marker NFR id equals the hot pointer's record_id. Marker-looking text in string literals is not a comment.
- [ ] Extend implements validate with a marker_diagnostics array while retaining ordinary query results. An unfiltered run scans comment tokens across the supported-language code inventory of every supplied --repo-root (the same tracked/untracked, ignore-respecting inventory as validate), not only pointer paths; it checks all markers, including ones with no pointer. When --repo or --record is supplied, first intersect those pointer filters and consider only markers whose NFR id occurs in the selected pointer set for that repository. Ignore markers naming unselected NFRs. A filtered run exits zero when all selected query results are OK and its scoped marker_diagnostics is empty; unselected markers cannot make it fail. The full unfiltered run checks everything. A hot match lacking its matching marker is POINTER_WITHOUT_MARKER; a marker with no corresponding hot_path=true pointer at that node is MARKER_WITHOUT_POINTER; malformed marker syntax is INVALID_MARKER. Non-hot pointers require no marker.
- [ ] Each marker diagnostic has code HOT_PATH_MARKER_MISMATCH, reason, repo_id, record_id, file and source span. Include pointer_id when a pointer exists; otherwise use null. For INVALID_MARKER, record_id is nullable when no valid NFR id can be recovered; retain a recoverable valid id. Filter a malformed marker by its recovered NFR id; if no valid id can be recovered, diagnose it in the unfiltered run only. In an unfiltered run, a syntactically valid but wrong NFR id at a hot node yields exactly two diagnostics: MARKER_WITHOUT_POINTER for the marker and POINTER_WITHOUT_MARKER for the expected pointer. No INVALID_MARKER is added for a valid but wrong id. With filters, ignore the wrong marker if its id is unselected and report only the selected pointer's missing-marker diagnostic. Name the expected/mismatched NFR and a remedy. Sort diagnostics by repository, file, span and reason. Any scoped marker diagnostic causes nonzero validate exit, even when ordinary query results are OK; zero requires both ordinary query success and an empty scoped marker_diagnostics array. Never rewrite source or pointer files. The touch check returns data and exits zero for completed comparisons; atm_bd owns any close-flow refusal.
- [ ] Deterministic fixtures cover a correctly marked node, a missing marker, a stray marker outside pointer paths, a false hot flag with a marker, a valid but wrong NFR id, invalid syntax with and without a recoverable NFR id, and a marker-like string literal. Assert the exact ordered two-diagnostic output for an unfiltered wrong-id case, with its distinct marker/node spans and no third diagnostic. Test --repo and --record separately and together: unselected NFR markers are ignored and selected failures have nonzero exit, while the full unfiltered run reports all mismatches. Verify INVALID_MARKER record_id=null for an unrecoverable id. Test plain above-line placement, attached Rust doc comments/attributes, a mid-line capture start and an unrelated intervening comment. Assert exact diagnostics, exit codes and byte-identical DB/source/pointer inputs. Use fixed files/commits and os.utime values; no timing, sleep, load or live-model assumptions.
