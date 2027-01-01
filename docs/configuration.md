# Repository configuration

Every repository keeps its Raptor data in `.raptor/` (REQ-RAP-0007). The files
fall into two groups.

| Group | Purpose | Files today |
|---|---|---|
| Local mapping | Map this repository's code and documents to Raptor database classes and id ranges. Read by the product. | `identity.json` (repository id, document map). Id-range mapping is not yet declared here; today it is read from each document's `**ID Range:**` header. |
| Ingress | Settings used to import and sync Markdown between the repository and the Raptor database (REQ-RAP-0008). Read by the import scripts. | `raptor.toml` (manifest), `sources.toml` (which folders and files to ingest; everything else is ignored), `routing.toml` (which artifact types each source may produce). The database pointer is not yet declared here: production will use a URL, test a path or an environment variable naming the location. Today the import scripts take the output path as a command-line argument. |

Adding a file to either group is a product decision recorded in
`docs/requirements.md`, not something the import scripts invent.

Repository configuration lives in `.raptor/`. When it is present,
`scripts/extract.py` reads it unless repository-root or domain arguments are
provided. Configuration makes the permitted scan inventory explicit; it is not
generated runtime state.

| File | Purpose |
|---|---|
| `raptor.toml` | Names the scan, routing, and identity files. |
| `sources.toml` | Declares source roots and their include/exclude globs. |
| `routing.toml` | Declares allowed artifact types for each source. |
| `identity.json` | Stores the repository identifier and optional document map. |

`raptor.toml` requires `schema_version` and `repository_id`. The extractor
accepts and ignores both values. Its `[files]` table names `scan`, `routing`,
and `identity` artifacts relative to `.raptor/`.

`raptor.toml` also accepts `record_id_digits`, the number of digits in a record
id's number: `4` (the default, `ADR-0061`) or `3` (`ADR-061`). Omit it to keep
four digits. Any other value, including a string or a boolean, is an error that
names the allowed values (`record_id_digits of 3 or 4`). The setting applies to
this repository only and to every id it reads: record headings and references,
pointer files (`record = "..."`), and the hot-path markers
`raptor implements validate` checks (`HOT PATH NFR-<PRODUCT>-<digits>`). A
repository set to `3` rejects four-digit ids, and the reverse. The Python
scripts and `raptor implements validate` read the setting from the repository
root. `extract.py` records a non-default value as `metadata.record_id_digits` in
its index so `load_sqlite.py` applies the same width; `raptor_query.py get`
takes `--repo-root <repo>` to validate the ids you pass (without it, four
digits).

`sources.toml` accepts `schema_version` and contains `[[sources]]` entries with a unique `name`, a
repository-relative `root`, non-empty `include` globs, and optional `exclude`
globs. The extractor reads only Markdown files selected by an include glob and
not selected by an exclude glob. Repeated glob matches are de-duplicated; paths
under `.git/` and `.raptor/` are never read.

Exclude patterns are relative to the source root; a matched directory excludes everything beneath it.

A record's domain is the directory domain of its source root, not the source name.

`routing.toml` accepts `schema_version` and contains one `[[routes]]` entry for
every source. Each route sets `source` to that source name and provides an
`artifact_types` allowlist. The optional `[routes.profile]` table is accepted
and ignored.

| Route artifact type | Extractor behavior |
|---|---|
| `requirement` | Emits `REQ` records. |
| `non_functional_requirement` | Emits `NFR` records. |
| `architecture_decision` | Emits `ADR` records. |
| `test_plan` | Enables existing test-plan discovery. |
| `design_document` | Is accepted and currently emits no records. |

Any other artifact type is an error naming the routing file and value.

`identity.json` contains `identity_version`, `repository_id`, and a
`documents` map from stable document identifiers to repository-relative paths.
It establishes identity only; extraction does not create or update it.

The configuration has no locks, transactions, profile versions, or runtime
directories. Output paths remain explicit command-line arguments.

## Implementation pointers and import

`.raptor/implements/<RECORD-ID>.toml` holds one record's committed
implementation pointers as a nonempty `[[pointers]]` array (REQ-RAP-0013).
`scripts/repo_import.py --project-root <repo> --db <path> [--index <path>]`
imports one repository's records and pointers, applying only that
repository's inventory delta in one transaction, and stamps the database and
index with the repository's source digests and HEAD. `repo_id` comes from
`identity.json`. `raptor implements freshness --records-root <repo>
(--index <path> | --db <path>)` reports, read-only, whether that stamp still
matches the repository.
`raptor implements validate --db <path> --repo-root <checkout>... [--repo <id>]
[--record <id>]` checks every selected pointer against working-tree code and
never writes. `raptor implements matches --db <path> --repo-root <checkout>
--commit <rev> [--record <id>]` regenerates the derived
`implementation_matches` rows for that commit. Queries use tree-sitter query
syntax (as sitr does); supported languages are `rust` and `python`.
