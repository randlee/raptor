"""REQ-RAP-0018: the optional hot_path pointer flag, imported without changing pointer identity."""

import json
import sqlite3

from pointer_support import commit, entry, import_repo, make_repo, rows, write_pointers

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
    database = tmp_path / "raptor.sqlite"
    import_repo(root, database)
    [before] = rows(database, "implementation_pointers")
    with sqlite3.connect(database) as connection:
        connection.execute(
            'INSERT INTO implementation_matches VALUES (?, "c1", "src/lib.rs", 0, 3, ?)',
            (before["id"], "b" * 64),
        )
        connection.execute('INSERT INTO match_generations VALUES (?, "c1")', (before["id"],))
    matches = rows(database, "implementation_matches")
    write_pointers(root, NFR, [hot(hot_path=True)])
    commit(root, "2026-01-03T00:00:00Z")
    import_repo(root, database)
    [after] = rows(database, "implementation_pointers")
    assert after["id"] == before["id"] and after["hot_path"] == 1
    assert {k: v for k, v in after.items() if k not in ("hot_path", "repo_commit")} == {
        k: v for k, v in before.items() if k not in ("hot_path", "repo_commit")
    }
    assert rows(database, "implementation_matches") == matches
    assert len(rows(database, "match_generations")) == 1
