"""Fixed fixture repositories for pointer import tests: fixed bytes, commit dates and mtimes."""

import json
import os
import sqlite3
import subprocess
from pathlib import Path

from corpus_support import ROOT, load_run, run

MTIME_NS = 1_767_225_600_123_456_789
HASH = "a" * 64


def git(root, *args, date="2026-01-01T00:00:00Z"):
    env = dict(
        os.environ, GIT_AUTHOR_DATE=date, GIT_COMMITTER_DATE=date, GIT_CONFIG_NOSYSTEM="1"
    )
    return subprocess.run(
        ["git", "-C", str(root), "-c", "user.name=Fixture",
         "-c", "user.email=fixture@example.invalid", "-c", "commit.gpgsign=false",
         "-c", "core.autocrlf=false", *args],
        env=env, check=True, capture_output=True, text=True, stdin=subprocess.DEVNULL,
    ).stdout.strip()


def commit(root, date="2026-01-01T00:00:00Z"):
    git(root, "add", "-A")
    git(root, "commit", "-q", "--allow-empty", "-m", date, date=date)
    return git(root, "rev-parse", "HEAD")


def entry(record, **overrides):
    fields = dict(
        record=record, path_glob="src", language="rust",
        query="(function_item name: (identifier) @name) @item", capture="item",
        expect="exactly_one", kind="implementation", verified_record_hash=HASH,
    )
    fields.update(overrides)
    return fields


def toml_entries(entries):
    blocks = []
    for item in entries:
        lines = ["[[pointers]]"]
        lines += [f"{key} = {json.dumps(value)}" for key, value in item.items()]
        blocks.append("\n".join(lines))
    return "\n\n".join(blocks) + "\n"


def write_pointers(root, record, entries):
    path = root / ".raptor/implements" / f"{record}.toml"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(toml_entries(entries) if isinstance(entries, list) else entries)
    os.utime(path, ns=(MTIME_NS, MTIME_NS))
    return path


def make_repo(tmp_path, tag, extra=True):
    """Repository `tag` with records REQ/NFR/ADR-FI<tag>-0001, ADR-…-0002 and REQ-…-0002."""
    root = tmp_path / f"repo-{tag.lower()}"
    config = root / ".raptor"
    config.mkdir(parents=True)
    repo_id = f"urn:raptor:repo:fixture-{tag.lower()}"
    (config / "identity.json").write_text(
        json.dumps(dict(identity_version="1.0.0", repository_id=repo_id, documents={}))
    )
    (config / "raptor.toml").write_text(f'repository_id = "{repo_id}"\n')
    (config / "sources.toml").write_text(
        '[[sources]]\nroot = "docs"\ninclude = ["**/*.md"]\nexclude = []\n'
    )
    records = tmp_path / f"records-{tag}.json"
    records.write_text((ROOT / "tests/fixtures/records.json").read_text().replace("FIX", f"FI{tag}"))
    run("render.py", str(records), "--output-dir", str(root / "docs"))
    if extra:
        first = root / f"docs/requirements/REQ-FI{tag}-0001.md"
        (root / f"docs/requirements/REQ-FI{tag}-0002.md").write_text(
            first.read_text().replace(f"REQ-FI{tag}-0001", f"REQ-FI{tag}-0002")
        )
    (root / "src").mkdir()
    (root / "src/lib.rs").write_text("fn target() {}\n")
    for path in root.rglob("*"):
        if path.is_file():
            os.utime(path, ns=(MTIME_NS, MTIME_NS))
    git(root, "init", "-q")
    commit(root)
    return root, repo_id


def import_repo(root, database, index=None, check=True):
    args = ["--project-root", str(root), "--db", str(database)]
    if index:
        args += ["--index", str(index)]
    result = run("repo_import.py", *args, check=False)
    if check:
        assert result.returncode == 0, result.stdout + result.stderr
    return result.returncode, json.loads(result.stdout)


def rows(database, table, where="", params=()):
    with sqlite3.connect(database) as connection:
        connection.row_factory = sqlite3.Row
        return [
            dict(row)
            for row in connection.execute(f"SELECT * FROM {table} {where} ORDER BY 1", params)
        ]


def file_bytes(database):
    return Path(database).read_bytes()


def raptor_binary():
    """The built raptor CLI; CI builds it before pytest, so absence is a failure."""
    name = "raptor.exe" if os.name == "nt" else "raptor"
    path = Path(os.environ.get("RAPTOR_BIN", ROOT / "target" / "debug" / name))
    assert path.is_file(), f"build the CLI first: cargo build -p raptor-cli ({path})"
    return path


def raptor(*args):
    result = subprocess.run(
        [str(raptor_binary()), *map(str, args)],
        capture_output=True, text=True, timeout=60, stdin=subprocess.DEVNULL,
    )
    return result.returncode, json.loads(result.stdout)
