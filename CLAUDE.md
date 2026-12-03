# Repository Working Rules

## Mandatory worktree policy

- **Always use `/sc-git-worktree` to create every task, feature, fix, documentation, planning, or release worktree.** Do not create worktrees or task branches manually when the skill is available.
- **Always keep the primary Raptor repository checkout on `develop`.** Never switch the primary checkout to a task branch.
- Perform all task edits, commits, tests, pushes, and PR preparation in the dedicated `/sc-git-worktree` worktree created from `develop`.
- Before starting work, verify that the primary checkout is on `develop` and that the task worktree has the intended branch and base.
- If the primary checkout contains task work or is on another branch, preserve the work first, relocate it to a dedicated `/sc-git-worktree`, then restore the primary checkout to `develop`. Never discard user work to enforce this policy.
- Use the `/sc-git-worktree` update, scan, cleanup, or abort workflows for worktree lifecycle operations.

## Where records live (owner direction, 2 Dec 2026)

- **Today:** each repository keeps its records (REQ, NFR, ADR) as Markdown under `docs/<crate>/`. Raptor imports them into a SQLite database, and queries run against that database. That database is derived data: when records change it is deleted and regenerated, never edited in place. Today that is a manual step (`scripts/extract.py` then `scripts/load_sqlite.py`). A repository's `.raptor/` folder holds only Raptor configuration (identity, sources, routing, aliases), never records.
- **Long term:** records will not be in the repository. They live in Dolt and are checked out into a local SQLite database with the same schema as today's import database.
- **For consumers** (judge-jev, plan-anchor, atm-bd and others): read records through Raptor's SQLite database, not by parsing `docs/` directly. That way the move to Dolt doesn't change any consumer.
- **Raptor is the only reader of source files.** The Markdown import exists only because the full Dolt solution isn't finished, and so judge-jev, plan-anchor and other tools don't each parse Markdown. The same goes for implementation pointers: Raptor imports the sitr queries from `.raptor/` into its SQLite database, and consumers get them only from Raptor.
- **Staleness:** Raptor compares source file timestamps with the database's last generation. It either reports the database as stale or deletes and regenerates it.
- **Implementation pointers** (the sitr queries that locate the code implementing a record) are Raptor data keyed by record ID. For now they live in `.raptor/`, and later possibly in the database. Their use goes beyond one checker: finding all code for a record across repositories, and seeing where requirements overlap.
