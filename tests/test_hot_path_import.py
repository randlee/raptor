"""REQ-RAP-0018: the optional hot_path pointer flag, imported without changing pointer identity."""

import hashlib
import json
import sqlite3

from pointer_support import (
    commit, entry, git, import_repo, make_repo, raptor, rows, write_pointers,
)

NFR = "NFR-FIA-0001"


def hot(**overrides):
    return entry(NFR, **overrides)


def test_absent_false_and_true_flags_import_as_booleans(tmp_path):
    root, _ = make_repo(tmp_path, "A")
    write_pointers(root, NFR, [
        hot(),
        hot(path_glob="src/*.rs", hot_path=False),
        hot(path_glob="src/lib.rs", hot_path=True),
    ])
    commit(root, "2026-01-02T00:00:00Z")
    database, index = tmp_path / "raptor.sqlite", tmp_path / "index.json"
    import_repo(root, database, index)
    flags = {row["path_glob"]: row["hot_path"] for row in rows(database, "implementation_pointers")}
    assert flags == {"src": 0, "src/*.rs": 0, "src/lib.rs": 1}
    indexed = json.loads(index.read_text())
    assert {row["path_glob"]: row["hot_path"] for row in indexed["implementation_pointers"]} == {
        "src": False, "src/*.rs": False, "src/lib.rs": True,
    }
    assert indexed["implementation_matches"] == [] and indexed["match_generations"] == []


def test_non_boolean_flags_are_bad_values(tmp_path):
    root, _ = make_repo(tmp_path, "A")
    write_pointers(root, NFR, [hot(hot_path="true"), hot(path_glob="src/*.rs", hot_path=1)])
    commit(root, "2026-01-02T00:00:00Z")
    code, report = import_repo(root, tmp_path / "raptor.sqlite", check=False)
    assert code != 0 and not report.get("committed")
    issues = [
        (issue["rule"], issue["entry"], issue["field"])
        for issue in report["issues"] if issue.get("field") == "hot_path"
    ]
    assert issues == [("BAD_VALUE", 1, "hot_path"), ("BAD_VALUE", 2, "hot_path")]


def test_hot_flag_targeting_req_or_adr_is_rejected(tmp_path):
    root, _ = make_repo(tmp_path, "A")
    write_pointers(root, "REQ-FIA-0001", [entry("REQ-FIA-0001", hot_path=True)])
    write_pointers(root, "ADR-FIA-0001", [entry("ADR-FIA-0001", hot_path=True)])
    commit(root, "2026-01-02T00:00:00Z")
    code, report = import_repo(root, tmp_path / "raptor.sqlite", check=False)
    assert code != 0 and not report.get("committed")
    bad = sorted(
        (issue["record"], issue["field"])
        for issue in report["issues"] if issue["rule"] == "BAD_VALUE"
    )
    assert bad == [("ADR-FIA-0001", "hot_path"), ("REQ-FIA-0001", "hot_path")]


def test_toggling_only_the_flag_keeps_pointer_id_and_match_rows(tmp_path):
    root, _ = make_repo(tmp_path, "A")
    write_pointers(root, NFR, [hot()])
    commit(root, "2026-01-02T00:00:00Z")
    database, index = tmp_path / "raptor.sqlite", tmp_path / "index.json"
    import_repo(root, database, index)
    [before] = rows(database, "implementation_pointers")
    with sqlite3.connect(database) as connection:
        connection.execute(
            'INSERT INTO implementation_matches VALUES (?, "c1", "src/lib.rs", 0, 3, ?)',
            (before["id"], "b" * 64),
        )
        connection.execute('INSERT INTO match_generations VALUES (?, "c1")', (before["id"],))
    import_repo(root, database, index)
    indexed_before = json.loads(index.read_text())
    matches = rows(database, "implementation_matches")
    write_pointers(root, NFR, [hot(hot_path=True)])
    commit(root, "2026-01-03T00:00:00Z")
    import_repo(root, database, index)
    [after] = rows(database, "implementation_pointers")
    assert after["id"] == before["id"] and after["hot_path"] == 1
    assert {k: v for k, v in after.items() if k not in ("hot_path", "repo_commit")} == {
        k: v for k, v in before.items() if k not in ("hot_path", "repo_commit")
    }
    assert rows(database, "implementation_matches") == matches
    assert len(rows(database, "match_generations")) == 1
    indexed_after = json.loads(index.read_text())
    [old], [new] = indexed_before["implementation_pointers"], indexed_after["implementation_pointers"]
    assert (old["id"], old["hot_path"], new["id"], new["hot_path"]) == (
        before["id"], False, before["id"], True,
    )
    assert {k: v for k, v in new.items() if k not in ("hot_path", "repo_commit")} == {
        k: v for k, v in old.items() if k not in ("hot_path", "repo_commit")
    }
    for table in ("implementation_matches", "match_generations"):
        assert indexed_after[table] == indexed_before[table] != []


TARGET = "(function_item name: (identifier) @name (#eq? @name \"target\")) @item"


def pinned_repo(tmp_path):
    """Import, generate matches, re-import: the documented baseline order."""
    root, repo_id = make_repo(tmp_path, "A")
    write_pointers(root, NFR, [hot(path_glob="src/lib.rs", query=TARGET, hot_path=True)])
    base = commit(root, "2026-01-02T00:00:00Z")
    database, index = tmp_path / "raptor.sqlite", tmp_path / "index.json"
    import_repo(root, database, index)
    code, report = raptor(
        "implements", "matches", "--db", database, "--repo-root", root, "--commit", "HEAD"
    )
    assert code == 0, report
    import_repo(root, database, index)
    return root, repo_id, base, database, index


def test_index_exposes_hot_pins_with_record_glob_and_node_hashes(tmp_path):
    _, repo_id, base, database, index = pinned_repo(tmp_path)
    payload = json.loads(index.read_text())
    [pointer] = [row for row in payload["implementation_pointers"] if row["hot_path"]]
    assert (pointer["record_id"], pointer["path_glob"], pointer["repo_id"]) == (
        NFR, "src/lib.rs", repo_id,
    )
    expected = hashlib.sha256(b"fn target() {}").hexdigest()
    assert payload["implementation_matches"] == [dict(
        pointer_id=pointer["id"], commit=base, file="src/lib.rs",
        start_byte=0, end_byte=14, node_hash=expected,
    )]
    assert payload["match_generations"] == [dict(pointer_id=pointer["id"], commit=base)]
    assert payload["implementation_matches"] == rows(database, "implementation_matches")


def test_touch_reads_the_reimported_index(tmp_path):
    root, repo_id, base, database, index = pinned_repo(tmp_path)
    branch = git(root, "rev-parse", "--abbrev-ref", "HEAD")
    git(root, "checkout", "-q", "-b", "change")
    (root / "src/lib.rs").write_text("fn target() { 1 }\n")
    head = commit(root, "2026-01-03T00:00:00Z")
    # Records HEAD stays at the imported commit; the fixed SHA is elsewhere.
    git(root, "checkout", "-q", branch)
    before = {path: path.read_bytes() for path in (database, index)}
    results = [
        raptor("implements", "touch", "--records-root", root, "--repo-root", root,
               "--base", base, "--head", head, flag, snapshot)
        for flag, snapshot in (("--index", index), ("--db", database))
    ]
    assert results[0] == results[1]
    code, report = results[0]
    assert code == 0, report
    [pin] = report["touched_pins"]
    assert (pin["record_id"], pin["file"], pin["repo_id"]) == (NFR, "src/lib.rs", repo_id)
    assert pin["recorded"][0]["node_hash"] == hashlib.sha256(b"fn target() {}").hexdigest()
    assert pin["head"][0]["node_hash"] == hashlib.sha256(b"fn target() { 1 }").hexdigest()
    assert {path: path.read_bytes() for path in before} == before
