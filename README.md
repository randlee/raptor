# raptor
Requirements, architecture, plan, test, observability and reporting system for AI agent access.

## Where records live (owner direction, 2 Dec 2026)

- **Today:** each repository keeps its records (REQ, NFR, ADR) as Markdown under `docs/<crate>/`. Raptor imports them into a SQLite database, and queries run against that database. That database is derived data: when records change it is deleted and regenerated, never edited in place. Today that is a manual step (`scripts/extract.py` then `scripts/load_sqlite.py`). A repository's `.raptor/` folder holds only Raptor configuration (identity, sources, routing, aliases), never records.
- **Long term:** records will not be in the repository. They live in Dolt and are checked out into a local SQLite database with the same schema as today's import database.
- **For consumers** (judge-jev, plan-anchor, atm-bd and others): read records through Raptor's SQLite database, not by parsing `docs/` directly. That way the move to Dolt doesn't change any consumer.
- **Raptor is the only reader of source files.** The Markdown import exists only because the full Dolt solution isn't finished, and so judge-jev, plan-anchor and other tools don't each parse Markdown. The same goes for implementation pointers: Raptor imports the sitr queries from `.raptor/` into its SQLite database, and consumers get them only from Raptor.
- **Staleness:** Raptor compares source file timestamps with the database's last generation. It either reports the database as stale or deletes and regenerates it.
- **Implementation pointers** (the sitr queries that locate the code implementing a record) are Raptor data keyed by record ID. For now they live in `.raptor/`, and later possibly in the database. Their use goes beyond one checker: finding all code for a record across repositories, and seeing where requirements overlap.

## Documentation import

The Rust `raptor-schema` crate owns the record schema. Python splits and
qualifies Markdown using its exported metadata, loads SQLite, and renders
records through sc-compose templates. Install from the repository root with
the Rust toolchain available:

```sh
python -m venv .venv
. .venv/bin/activate
pip install . markdown sc-compose
```

Configure the input inventory under `.raptor/`, then run:

```sh
python scripts/extract.py --project-root . --output requirements-index.json
python scripts/load_sqlite.py requirements-index.json requirements.sqlite
python scripts/load_sqlite.py requirements.sqlite --dump
python scripts/render.py requirements-index.json --output-dir rendered
```

Extraction reports structured diagnostics and exits nonzero when issues are
present. SQLite is the import fixture; the Dolt-backed product is planned.
See [the project plan](docs/project-plan.md) for phase status.

## Authoring new records

[templates/README.md](templates/README.md) covers the per-kind templates that
write new REQ, NFR and ADR records.
