# Raptor Requirements

**ID Range:** REQ-RAP-0001 through REQ-RAP-0017  
**Status:** Draft  
**Created:** 2026-09-22  
**Last Updated:** 2026-12-02  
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

**Status:** Draft  

### Requirement Statement

**MUST statements:**

- Each existing Markdown corpus MUST be imported once by standalone scripts.
- The output MUST be a SQLite database containing every item and header
  field the corpora have.
- Source documents MUST be corrected in their own repository rather than
  worked around in the import scripts.

### Rationale

The SQLite database is the test fixture for the product. There are several
source repositories; none is named in this repository.

### Success Criteria

**Acceptance Criteria:**

- [ ] The SQLite database holds every item and header field the corpus has.
- [ ] The scripts contain no rule specific to one repository.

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

Pointer configuration belongs to Raptor, not each consumer. An array of tables in one file per record is the smallest change to the existing per-record layout that supports many pointers; there is no competing structural force requiring an ADR. A committed verified_record_hash survives DB regeneration and avoids Git-history walks or silently moving the verification baseline.

### Success Criteria

**Acceptance Criteria:**

- [ ] Use one .raptor/implements/<RECORD-ID>.toml file per record in each importing repository. It contains a nonempty [[pointers]] array of tables; every entry record equals the filename stem. This permits multiple implementation and test entries per record, and the same record may have independently maintained pointer files in several repositories. A repository owns and commits its files; no file is shared across repository checkouts.
- [ ] Each entry requires string fields record, path_glob, language, query, capture, expect, kind and verified_record_hash, with no unknown fields. All strings are nonblank. record is an existing canonical record id. expect is exactly_one or at_least_one; kind is implementation or test. capture is the named query capture without a leading @; the query names it with @. verified_record_hash is a lowercase 64-hex SHA-256 value. No repo_id or repo field is accepted: repo_id comes from .raptor/identity.json. Retain source-file and entry-position provenance for diagnostics.
- [ ] path_glob is a repository-relative file, directory or glob. A directory selects its source files recursively; a glob uses case-sensitive POSIX path matching. Expansion is in lexical path order. Reject absolute paths, .. components and resolved files escaping the importing repository. language names the tree-sitter grammar; query is passed unchanged to sitr with each selected UTF-8 source file. Count only the capture named by capture; other query captures are not implementation matches.
- [ ] Normalised record text is the full imported Markdown record section, from its record-id heading to the next heading at that level or EOF, excluding file-level metadata. Convert CRLF and CR to LF, remove trailing spaces and tabs from each line, remove leading/trailing blank lines, and append exactly one LF; preserve other characters, indentation and internal blank lines. Hash the UTF-8 bytes with SHA-256. verified_record_hash is written by the repo team after verification, not calculated silently at import. This required committed baseline was introduced by jj-lead and approved by arch-ai (2 Dec).
- [ ] Deterministic tests use fixed fixture repositories with one file containing two pointer entries, a second repository pointing to the same record, both kind values and expect values, plus wrong types, unknown fields, missing fields, a record/filename mismatch and unsafe paths. Assert typed diagnostics with file, entry, field and the existing REQ-RAP-0012 location/fix contract. Set mtimes with os.utime to fixed values; no sleeps or wall clock. Equivalent CRLF/trailing-space record fixtures hash identically; a changed sentence hashes differently.


## REQ-RAP-0014: Import implementation pointers into the schema-defined database

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- Raptor MUST import each valid pointer entry into implementation_pointers.
- Re-importing a repository MUST replace only that repository's pointer rows.
- Raptor MUST diagnose a pointer whose record is absent from the imported record database.

### Rationale

Current raptor-schema emits req and dec tables, not an artifacts table. Pointers extend that schema and refer to its records. Repository provenance separates independently maintained pointers even when they target the same record. Records and pointers remain source-owned data imported by Raptor; consumers do not parse docs/ or .raptor/.

### Success Criteria

**Acceptance Criteria:**

- [ ] Extend raptor-schema's generated SQLite schema alongside the existing req and dec tables. implementation_pointers has exactly these columns: id (primary key), record_id, repo_id, path_glob, language, query, capture, expect, kind, repo_commit, record_hash, source_file and source_mtime. record_id has enforced reference membership in existing req(id) or dec(id), according to record kind; do not invent an artifacts table or replace the existing canonical tables. The physical referential-integrity mechanism is an implementation detail; a dangling reference cannot be persisted.
- [ ] Copy record to record_id; take repo_id from the importing repository's identity.json URN; copy the other entry fields directly. Copy verified_record_hash to record_hash, preserving the team's baseline. repo_commit is the importing repository commit. source_file is the repository-relative pointer-file path; source_mtime preserves the source timestamp in UTC ISO 8601 form without losing filesystem precision. id uniquely identifies the pointer row, and multiple rows may share record_id and repo_id.
- [ ] Re-import repository A with changed and removed entries while repository B points to the same record. Only A's pointer set is replaced; B's rows and provenance remain unchanged. Associated matches for replaced pointers are invalidated, never left dangling. This is semantic replacement in the regenerated derived database, not permission to hand-edit a DB in place.
- [ ] The Raptor-produced JSON index exposes an implementation_pointers array with the same row fields and reference semantics. SQLite and index consumers observe the same pointer set. At import, stamp both outputs with a per-repository sources list of {path, sha256} and the repository commit. Each path is repository-relative and each digest is SHA-256 of the raw file bytes. The list covers the current sources.toml record selection and pointer files, sorted by path; added or removed selected paths change the list. The consumer uses this snapshot for the clock-free INDEX.STALE check, independently of Raptor's still-open Q14 runtime policy. A missing target record produces an existing structured dangling-reference diagnostic naming the pointer entry, record id and source field, rather than silently discarding it. Existing req/dec record import behavior is preserved.
- [ ] Deterministic fixture tests import two repositories, repeat one import, remove one entry and attempt an unknown REQ and ADR target. Check all columns, isolation by repo_id, referential integrity and equivalent DB/index rows. Set all source mtimes through os.utime; compare ordered results, not database page layout or wall time.


## REQ-RAP-0015: Regenerate matches from named query captures

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- Raptor MUST regenerate implementation_matches by executing the pointer queries at the requested commit.
- Raptor MUST reject direct edits to implementation_matches.

### Rationale

Match rows are derived evidence, not maintained pointers. They support locating all implementation spans for a record and detecting overlap between records. Teams edit pointer files when code moves across files or crates; tools regenerate match rows and never treat hand edits as authoritative.

### Success Criteria

**Acceptance Criteria:**

- [ ] The generated implementation_matches table has pointer_id referencing implementation_pointers(id), commit, file, start_byte, end_byte and node_hash. commit identifies the code snapshot queried; file is repository-relative. start_byte is inclusive and end_byte exclusive in UTF-8 source bytes. node_hash is SHA-256 of the exact captured bytes, without record-text normalisation. No manually supplied match rows are accepted as source input.
- [ ] Run each pointer query with its language against path_glob at the requested repository commit. Produce rows only for capture, ordered by pointer id, file and byte span; identical capture spans for one pointer are emitted once. Query helpers or name captures are excluded. Regeneration replaces that pointer's derived matches for the requested commit and preserves the pointer's committed record_hash baseline. A different commit is never represented as a match at the requested commit.
- [ ] Deterministic tests use a fixed fixture Git repository with two known commits and fixed source files. Run a query with a helper capture and a named implementation capture, verify exact byte spans and node hashes, move the node within a file at the second commit and regenerate. Check current spans, commit identity, removal of obsolete spans for the regenerated snapshot, retained matches for other pointers and rejection of a manually supplied match row. Set mtimes explicitly using os.utime; do not sleep or fetch moving branches.


## REQ-RAP-0016: Validate implementation queries through raptor-cli

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- The raptor-cli subcommand raptor implements validate MUST report a validation result for each selected pointer.
- raptor implements validate MUST exit nonzero when any selected pointer is not OK.
- raptor implements validate MUST leave pointer files unchanged.

### Rationale

The integration branch already contains a Rust CLI, so this is a real raptor-cli subcommand rather than a speculative shell name. Validation diagnoses stale queries while teams keep authority over pointer edits and verification baselines.

### Success Criteria

**Acceptance Criteria:**

- [ ] Add implements validate to the existing Rust raptor-cli binary. Optional --repo <id> filters by repo_id URN and --record <id> by record_id; together they intersect. Without filters, select every imported pointer. Report pointer id, record id, repo id, result and current normalised record hash. Print structured JSON using the existing CLI output/error conventions; an empty valid selection returns an empty result set, not invented pointer results.
- [ ] Results are OK when the named capture meets expect; NO_MATCH when no named capture occurs in path_glob or anywhere else in that repository; MOVED when the scoped query has zero named captures but the same query captures elsewhere in the repository; AMBIGUOUS when exactly_one has more than one distinct scoped capture; RECORD_CHANGED when the current record hash differs from record_hash; INVALID_QUERY when the query does not parse for language. at_least_one accepts any positive scoped count. For MOVED, include candidate paths and a suggested path_glob; never apply it.
- [ ] Use this precedence for one primary result per pointer: INVALID_QUERY, then RECORD_CHANGED, then scoped count results (OK or AMBIGUOUS), then MOVED or NO_MATCH for a zero scoped count. Show the current record hash, including for RECORD_CHANGED, so the team can re-verify and paste it into verified_record_hash. Validation never changes that field. Preserve invalid-query diagnostics and match provenance; no result claims verification of the code against the record's meaning.
- [ ] An all-OK selection exits zero; any non-OK result exits nonzero. Missing checkout or unreadable input is a typed CLI error with nonzero exit, not OK. The tool is intended for CI and pre-commit; moving a file without updating path_glob therefore fails validation and reports a manual remedy.
- [ ] Deterministic tests use fixed fixture repositories for each of the six results, both expect values, each filter and their intersection, an empty selection, repeated captures and concurrent applicable failure conditions to test precedence. Compare pointer-file bytes before/after. Fix source mtimes with os.utime and commits with fixture data; no sleeps, live network or wall-clock assumptions.


## REQ-RAP-0017: Detect stale derived pointer databases

**Status:** Proposed  

### Requirement Statement

**MUST statements:**

- Raptor MUST determine database staleness from source timestamps and repository commits.
- A regenerated Raptor database MUST be rebuilt from its source inputs.

### Rationale

A DB snapshot can be obsolete even when every pointer still parses. Comparing the recorded source inventory and per-repository commits makes freshness observable. Q14 remains explicitly OPEN: Rand decides whether the runtime reports staleness or automatically deletes and regenerates the DB. Neither policy is selected by these requirements.

### Success Criteria

**Acceptance Criteria:**

- [ ] Store a per-repository source manifest and generation provenance with the derived DB/index. The manifest records the selected record sources, pointer files and discovery/identity configuration, their source mtimes and the repository commit. Materialised match snapshots also track their queried code inputs. A changed mtime in either direction, added or removed selected input, or changed repository commit makes that repository's snapshot stale. Compare exact recorded input identities and mtimes; generation wall-clock time is not evidence that unchanged inputs changed.
- [ ] Generation provenance follows REQ-RAP-0009 UTC rules. Detection works for a repository with zero pointers as well as one with several pointers and matches. Each pointer retains its imported repo_commit and source_mtime; the source manifest covers inputs not represented by pointer rows. Staleness is per repository, so an unchanged repository is not labelled stale just because another was re-imported.
- [ ] The SQLite database is derived: regeneration deletes/replaces the derived database and rebuilds it; records, pointer rows and match rows are never manually edited in place. Raptor is the reader of record sources and pointer configuration; consumers read the Raptor database or its produced index. Do not change committed verified_record_hash values during regeneration.
- [ ] Deterministic tests create fixed source/DB fixtures, set mtimes with os.utime to known values before and after the stored value, and vary one input at a time: unchanged, edited timestamp, added, removed, changed commit and unchanged second repository. Verify stale/fresh detection and regeneration from fixed sources without sleeps or reading current wall time. Test detection only; the Q14 runtime policy is not decided here.

### Implementation Notes

Q14: report a stale DB or automatically regenerate it? OPEN — Rand decides. No default behavior is authorised by this record.
