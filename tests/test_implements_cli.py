"""End-to-end: Python import feeding the Rust CLI (REQ-RAP-0014/0015/0016/0017)."""

import json
import shutil
import sqlite3

from corpus_support import ROOT
from pointer_support import (
    commit,
    entry,
    git,
    import_repo,
    load_run,
    make_repo,
    raptor,
    rows,
    write_pointers,
)
from scripts.pointers import record_hash, record_section
from scripts.repo_import import source_stamp

ALPHA = '(function_item name: (identifier) @name (#eq? @name "target")) @item'


def test_rust_freshness_and_python_import_select_identical_source_sets(tmp_path):
    root = tmp_path / "selection-repo"
    shutil.copytree(ROOT / "tests/fixtures/selection-repo", root)
    git(root, "init", "-q")
    commit(root)
    expected = json.loads((ROOT / "tests/fixtures/selection-repo.expected.json").read_text())
    assert [item["path"] for item in source_stamp(root)] == expected
    index = tmp_path / "index.json"
    index.write_text(json.dumps(dict(source_stamps=[])))
    code, result = raptor("implements", "freshness", "--records-root", root, "--index", index)
    assert code == 1 and result["differing_paths"] == expected
    upper = {"docs/UPPER.MD", "notes/n2.MD", ".raptor/implements/REQ-SEL-0003.TOML"}
    assert all((root / path).is_file() for path in upper)
    assert not upper & set(expected)


def test_python_stamp_is_fresh_for_rust_until_a_selected_byte_changes(tmp_path):
    root, _ = make_repo(tmp_path, "A")
    database, index = tmp_path / "raptor.sqlite", tmp_path / "index.json"
    import_repo(root, database, index)
    for flag, snapshot in (("--db", database), ("--index", index)):
        code, result = raptor("implements", "freshness", "--records-root", root, flag, snapshot)
        assert (code, result["state"]) == (0, "fresh")
    path = root / "docs/requirements/REQ-FIA-0002.md"
    path.write_text(path.read_text() + "\nExtra.\n")
    code, result = raptor("implements", "freshness", "--records-root", root, "--db", database)
    assert (code, result["differing_paths"]) == (1, ["docs/requirements/REQ-FIA-0002.md"])


def current_hash(root, record):
    text = next(root.rglob(f"{record}.md")).read_text()
    return record_hash(record_section(text, record))


def test_imported_inventory_carries_current_normalised_record_hash(tmp_path):
    root, _ = make_repo(tmp_path, "A")
    database = tmp_path / "raptor.sqlite"
    import_repo(root, database)
    stored = {row["record_id"]: row["record_hash"] for row in rows(database, "record_inventory")}
    assert stored["REQ-FIA-0001"] == current_hash(root, "REQ-FIA-0001")
    assert len(stored) == 5


def test_validating_b_reports_dangling_reference_after_a_removes_the_target(tmp_path):
    a, _ = make_repo(tmp_path, "A")
    b, b_id = make_repo(tmp_path, "B")
    write_pointers(b, "REQ-FIA-0002", [
        entry("REQ-FIA-0002", path_glob="src/lib.rs", query=ALPHA,
              verified_record_hash=current_hash(a, "REQ-FIA-0002")),
    ])
    commit(b, "2026-01-03T00:00:00Z")
    database = tmp_path / "raptor.sqlite"
    import_repo(a, database)
    import_repo(b, database)
    code, report = raptor("implements", "validate", "--db", database, "--repo-root", b)
    assert code == 0 and [item["result"] for item in report["results"]] == ["OK"]
    pointer_file = b / ".raptor/implements/REQ-FIA-0002.toml"
    file_before = pointer_file.read_bytes()
    [row_before] = rows(database, "implementation_pointers", "WHERE repo_id = ?", (b_id,))
    (a / "docs/requirements/REQ-FIA-0002.md").unlink()
    commit(a, "2026-01-04T00:00:00Z")
    _, a_report = import_repo(a, database)
    assert [item["pointer_id"] for item in a_report["newly_orphaned_pointers"]] == [row_before["id"]]
    code, report = raptor("implements", "validate", "--db", database, "--repo-root", b,
                          "--repo", b_id)
    assert code == 1
    [result] = report["results"]
    assert result["result"] == "DANGLING_REFERENCE" and result["current_record_hash"] is None
    assert rows(database, "implementation_pointers", "WHERE repo_id = ?", (b_id,)) == [row_before]
    assert pointer_file.read_bytes() == file_before


def test_record_text_change_is_record_changed_with_current_hash(tmp_path):
    a, a_id = make_repo(tmp_path, "A")
    write_pointers(a, "REQ-FIA-0001", [
        entry("REQ-FIA-0001", path_glob="src", query=ALPHA,
              verified_record_hash=current_hash(a, "REQ-FIA-0001")),
    ])
    commit(a, "2026-01-02T00:00:00Z")
    database = tmp_path / "raptor.sqlite"
    import_repo(a, database)
    path = a / "docs/requirements/REQ-FIA-0001.md"
    path.write_text(path.read_text().replace("persist records", "persist every record"))
    commit(a, "2026-01-03T00:00:00Z")
    import_repo(a, database)
    code, report = raptor("implements", "validate", "--db", database, "--repo-root", a)
    [result] = report["results"]
    assert code == 1 and result["result"] == "RECORD_CHANGED"
    assert result["current_record_hash"] == current_hash(a, "REQ-FIA-0001")
    assert rows(database, "implementation_pointers")[0]["record_hash"] != result[
        "current_record_hash"
    ]


def test_match_rows_are_never_accepted_as_source_input(tmp_path):
    a, _ = make_repo(tmp_path, "A")
    database = tmp_path / "raptor.sqlite"
    write_pointers(a, "REQ-FIA-0001", "[[pointers]]\n" + "\n".join(
        f'{key} = {json.dumps(value)}' for key, value in entry("REQ-FIA-0001").items()
    ) + '\n\n[[matches]]\npointer_id = "x"\nfile = "src/lib.rs"\n')
    commit(a, "2026-01-02T00:00:00Z")
    code, report = import_repo(a, database, check=False)
    assert code == 1 and [issue["rule"] for issue in report["issues"]] == ["UNKNOWN_LABEL"]
    payload = json.loads((ROOT / "tests/fixtures/records.json").read_text())
    payload["implementation_matches"] = [dict(pointer_id="x", commit="c", file="f",
                                              start_byte=0, end_byte=1, node_hash="a" * 64)]
    source = tmp_path / "index.json"
    source.write_text(json.dumps(payload))
    load_run(str(source), str(tmp_path / "loaded.sqlite"))
    with sqlite3.connect(tmp_path / "loaded.sqlite") as connection:
        assert connection.execute("SELECT count(*) FROM implementation_matches").fetchone() == (0,)


def test_matches_regenerated_from_imported_pointers(tmp_path):
    a, _ = make_repo(tmp_path, "A")
    write_pointers(a, "REQ-FIA-0001", [entry("REQ-FIA-0001", path_glob="src", query=ALPHA)])
    head = commit(a, "2026-01-02T00:00:00Z")
    database = tmp_path / "raptor.sqlite"
    import_repo(a, database)
    code, report = raptor("implements", "matches", "--db", database, "--repo-root", a,
                          "--commit", head)
    assert code == 0 and report["commit"] == head
    [match] = rows(database, "implementation_matches")
    assert (match["file"], match["start_byte"], match["end_byte"]) == ("src/lib.rs", 0, 14)
