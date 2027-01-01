#!/usr/bin/env python3
"""Deliberately import one repository's records and pointers into a shared database.

Applies only the importing repository's record and pointer inventory delta
in one transaction, stamps its source digests and commit, writes the
JSON index from the committed database, and prints the import report.
"""

import argparse
import hashlib
import json
import sqlite3
import subprocess
import sys
import tomllib
from pathlib import Path

if __package__:
    from .diagnostics import format_text
    from .import_corpus import build_index, inventory
    from .pointers import (
        CONTRACT,
        parse_repository,
        pointer_files,
        record_hash,
        record_identifier,
        record_section,
        rules,
    )
    from .schema_json import schemas
    from .sqlite_records import dump, ensure_schema, upsert
else:
    from diagnostics import format_text
    from import_corpus import build_index, inventory
    from pointers import (
        CONTRACT,
        parse_repository,
        pointer_files,
        record_hash,
        record_identifier,
        record_section,
        rules,
    )
    from schema_json import schemas
    from sqlite_records import dump, ensure_schema, upsert

POINTER_COLUMNS = tuple(CONTRACT["columns"])
POINTER_KEY = POINTER_COLUMNS[0]


class InputError(Exception):
    """Typed input failure that prevents any import (unreadable checkout or config)."""

    def __init__(self, code, message):
        super().__init__(message)
        self.code, self.message = code, message


def record_tables():
    return tuple(schemas())


def repository_id(root):
    path = root / ".raptor/identity.json"
    try:
        return json.loads(path.read_text())["repository_id"]
    except (OSError, ValueError, KeyError) as error:
        raise InputError("IDENTITY_UNREADABLE", f"{path}: {error}") from error


def head_commit(root):
    result = subprocess.run(
        ["git", "-C", str(root), "rev-parse", "HEAD"],
        capture_output=True, text=True, stdin=subprocess.DEVNULL,
    )
    if result.returncode:
        raise InputError("COMMIT_UNREADABLE", result.stderr.strip() or "no HEAD commit")
    return result.stdout.strip()


def source_stamp(root):
    """Sorted {path, sha256} of the sources.toml record selection plus pointer files."""
    selection = tomllib.loads((root / ".raptor/sources.toml").read_text())
    paths = set(inventory(root, selection)) | set(pointer_files(root))
    return sorted(
        (
            dict(
                path=path.relative_to(root).as_posix(),
                sha256=hashlib.sha256(path.read_bytes()).hexdigest(),
            )
            for path in paths
        ),
        key=lambda item: item["path"],
    )


def record_hashes(root, records):
    """Normalised record-text SHA-256 for every imported record, from its source section."""
    key = record_identifier()
    wanted = {row[key] for table in record_tables() for row in records.get(table, [])}
    selection = tomllib.loads((root / ".raptor/sources.toml").read_text())
    hashes, seen_in = {}, {}
    for path in inventory(root, selection):
        text = path.read_text(encoding="utf-8")
        for record_id in wanted - set(hashes):
            section = record_section(text, record_id)
            if section is not None:
                hashes[record_id] = record_hash(section)
            elif record_id in text:
                seen_in.setdefault(record_id, path.relative_to(root).as_posix())
    for record_id in sorted(wanted - set(hashes)):
        where = seen_in.get(record_id, "no selected source file")
        raise InputError(
            "RECORD_TEXT_UNRESOLVED",
            f"{record_id} in {where}: no Markdown heading starts the record section, "
            "so its normalised record hash cannot be computed",
        )
    return hashes


def snapshot(connection):
    """Every row a consumer may read, in deterministic order; the JSON index payload."""
    connection.row_factory = sqlite3.Row
    pointers = [
        {column: bool(row[column]) if column == "hot_path" else row[column]
         for column in POINTER_COLUMNS}
        for row in connection.execute("SELECT * FROM implementation_pointers ORDER BY id")
    ]
    matches = [
        dict(row)
        for row in connection.execute(
            'SELECT * FROM implementation_matches ORDER BY pointer_id, "commit", file, start_byte'
        )
    ]
    generations = [
        dict(row)
        for row in connection.execute(
            'SELECT * FROM match_generations ORDER BY pointer_id, "commit"'
        )
    ]
    owners = [
        dict(row)
        for row in connection.execute("SELECT * FROM record_inventory ORDER BY record_id")
    ]
    stamps = [
        dict(repo_id=row["repo_id"], repo_commit=row["repo_commit"],
             sources=json.loads(row["sources"]))
        for row in connection.execute("SELECT * FROM source_stamps ORDER BY repo_id")
    ]
    connection.row_factory = None
    return dict(
        implementation_pointers=pointers, implementation_matches=matches,
        match_generations=generations, record_inventory=owners, source_stamps=stamps,
    )


def write_index(database, output):
    with sqlite3.connect(database) as connection:
        payload = dict(dump(database), **snapshot(connection))
    output.write_text(json.dumps(payload, indent=2, sort_keys=True) + "\n")


def pointer_issue(policy, row, rule, message, fix):
    return dict(
        file=row["source_file"], line=row["_line"], column=1, rule=rule,
        id=row["record_id"], record=row["record_id"], section=f"pointers[{row['_entry']}]",
        label="record", value=row["record_id"], allowed=None, message=message,
        remedy=policy[rule]["remedy"], source=f'record = "{row["record_id"]}"', fix=fix,
        edit=None, entry=row["_entry"], field="record",
    )


def apply(connection, repo_id, commit, records, hashes, pointer_rows, stamp):
    """Apply one repository's delta inside the caller's transaction; return report parts."""
    policy, issues, key = rules(), [], record_identifier()
    current = {row[key] for table in record_tables() for row in records.get(table, [])}
    owners = dict(connection.execute("SELECT record_id, repo_id FROM record_inventory"))
    for record_id in sorted(current):
        if owners.get(record_id, repo_id) != repo_id:
            issues.append(dict(
                rule="DUPLICATE_ID", record=record_id, file=None, line=None, column=None,
                message=f"{record_id} is already owned by {owners[record_id]}.",
                remedy=policy["DUPLICATE_ID"]["remedy"],
                fix=f"rename {record_id} in {repo_id} or remove it from {owners[record_id]}",
            ))
    removed = sorted(
        record_id for record_id, owner in owners.items()
        if owner == repo_id and record_id not in current
    )
    for record_id in removed:
        for table in record_tables():
            connection.execute(f"DELETE FROM {table} WHERE {key} = ?", (record_id,))
        connection.execute("DELETE FROM record_inventory WHERE record_id = ?", (record_id,))
    upsert(connection, records)
    connection.executemany(
        "INSERT INTO record_inventory (record_id, repo_id, record_hash) VALUES (?, ?, ?) "
        "ON CONFLICT(record_id) DO UPDATE SET record_hash = excluded.record_hash "
        "WHERE repo_id = excluded.repo_id",
        [(record_id, repo_id, hashes[record_id]) for record_id in sorted(current)],
    )

    previous = {
        row[0]: row[1:]
        for row in connection.execute(
            "SELECT id, record_id, record_hash FROM implementation_pointers WHERE repo_id = ?",
            (repo_id,),
        )
    }
    known = {
        row[0]
        for table in record_tables()
        for row in connection.execute(f"SELECT {key} FROM {table}")
    }
    # Imported record rows whose kind is the performance requirement (NFR); the
    # schema contract names that kind's id prefix.
    nfr_rows = {
        record_id for record_id in known
        if record_id.startswith(CONTRACT["hot_path_target_prefix"])
    }
    wanted = {row[POINTER_KEY] for row in pointer_rows}
    removed_pointers = [
        dict(pointer_id=pointer, record_id=previous[pointer][0], repo_id=repo_id)
        for pointer in sorted(set(previous) - wanted)
    ]
    connection.executemany(
        "DELETE FROM implementation_pointers WHERE id = ?",
        [(item["pointer_id"],) for item in removed_pointers],
    )
    for row in pointer_rows:
        changed = previous.get(row[POINTER_KEY]) != (row["record_id"], row["record_hash"])
        if changed and row["record_id"] not in known:
            issues.append(pointer_issue(
                policy, row, "DANGLING_REFERENCE",
                f"{row['source_file']} entry {row['_entry']} field record targets "
                f"{row['record_id']}, which is not an imported record.",
                f"import {row['record_id']} first or correct record in entry {row['_entry']}",
            ))
            continue
        if row["hot_path"] and row["record_id"] not in nfr_rows:
            issue = pointer_issue(
                policy, row, "BAD_VALUE",
                f"{row['source_file']} entry {row['_entry']} field hot_path is true but record "
                f"{row['record_id']} is not an NFR.",
                f"target the governing NFR or remove hot_path from entry {row['_entry']}",
            )
            issue.update(label="hot_path", field="hot_path", value="true")
            issues.append(issue)
            continue
        if changed:
            for table in ("implementation_matches", "match_generations"):
                connection.execute(f"DELETE FROM {table} WHERE pointer_id = ?", (row[POINTER_KEY],))
        values = [row[column] for column in POINTER_COLUMNS]
        updates = ", ".join(f"{column} = excluded.{column}" for column in POINTER_COLUMNS[1:])
        connection.execute(
            f"INSERT INTO implementation_pointers ({', '.join(POINTER_COLUMNS)}) "
            f"VALUES ({', '.join('?' for _ in POINTER_COLUMNS)}) "
            f"ON CONFLICT(id) DO UPDATE SET {updates}",
            values,
        )
    orphaned = [
        dict(pointer_id=row[0], repo_id=row[1], record_id=row[2])
        for row in connection.execute(
            "SELECT id, repo_id, record_id FROM implementation_pointers "
            f"WHERE record_id IN ({', '.join('?' for _ in removed)}) ORDER BY id",
            removed,
        )
    ] if removed else []
    connection.execute(
        "INSERT INTO source_stamps (repo_id, repo_commit, sources) VALUES (?, ?, ?) "
        "ON CONFLICT(repo_id) DO UPDATE SET repo_commit = excluded.repo_commit, "
        "sources = excluded.sources",
        (repo_id, commit, json.dumps(stamp)),
    )
    return dict(
        removed_records=[dict(record_id=item, repo_id=repo_id) for item in removed],
        removed_pointers=removed_pointers,
        newly_orphaned_pointers=orphaned,
    ), issues


def import_repository(root, database, index=None):
    """Return (report, exit code). Nothing is committed when any diagnostic is raised."""
    root = root.resolve()
    repo_id, commit = repository_id(root), head_commit(root)
    built = build_index(root)
    records = {table: built.get(table, []) for table in record_tables()}
    pointer_rows, issues = parse_repository(root, repo_id, commit)
    issues = built["diagnostics"]["issues"] + issues
    report = dict(
        repo_id=repo_id, repo_commit=commit, committed=False,
        records=sum(len(rows) for rows in records.values()), pointers=len(pointer_rows),
        removed_records=[], removed_pointers=[], newly_orphaned_pointers=[],
    )
    if not issues:
        connection = sqlite3.connect(database, isolation_level=None)
        try:
            connection.execute("PRAGMA foreign_keys = ON")
            ensure_schema(connection)
            connection.execute("BEGIN IMMEDIATE")
            try:
                parts, issues = apply(
                    connection, repo_id, commit, records, record_hashes(root, records),
                    pointer_rows, source_stamp(root),
                )
                if issues:
                    connection.execute("ROLLBACK")
                else:
                    connection.execute("COMMIT")
                    report.update(parts, committed=True)
            except sqlite3.DatabaseError:
                connection.execute("ROLLBACK")
                raise
        finally:
            connection.close()
    if report["committed"] and index:
        write_index(database, index)
    report["issues"] = issues
    return report, int(bool(issues))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--project-root", type=Path, default=Path.cwd())
    parser.add_argument("--db", type=Path, required=True)
    parser.add_argument("--index", type=Path)
    args = parser.parse_args()
    try:
        report, code = import_repository(args.project_root, args.db, args.index)
    except InputError as error:
        print(json.dumps(dict(error=dict(code=error.code, message=error.message))))
        return 2
    for issue in report["issues"]:
        if issue.get("file"):
            print(format_text(issue) + "\n", file=sys.stderr)
    print(json.dumps(report))
    return code


if __name__ == "__main__":
    raise SystemExit(main())
