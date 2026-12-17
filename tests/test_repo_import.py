"""REQ-RAP-0006/0014/0017: per-repository record and pointer import with inventory deltas."""

import hashlib
import json

from pointer_support import (
    HASH,
    commit,
    entry,
    file_bytes,
    import_repo,
    make_repo,
    rows,
    write_pointers,
)

COLUMNS = [
    "id", "record_id", "repo_id", "path_glob", "language", "query", "capture", "expect",
    "kind", "repo_commit", "record_hash", "source_file", "source_mtime", "hot_path",
]


def two_repos(tmp_path):
    a, a_id = make_repo(tmp_path, "A")
    b, b_id = make_repo(tmp_path, "B")
    write_pointers(a, "REQ-FIA-0001", [
        entry("REQ-FIA-0001"),
        entry("REQ-FIA-0001", kind="test", expect="at_least_one", path_glob="src/*.rs"),
    ])
    write_pointers(a, "ADR-FIA-0001", [entry("ADR-FIA-0001")])
    write_pointers(b, "REQ-FIA-0001", [entry("REQ-FIA-0001", path_glob="src/lib.rs")])
    write_pointers(b, "REQ-FIA-0002", [entry("REQ-FIA-0002", kind="test")])
    return (a, a_id, commit(a, "2026-01-02T00:00:00Z")), (b, b_id, commit(b, "2026-01-03T00:00:00Z"))


def owned(database, repo_id):
    return rows(database, "implementation_pointers", "WHERE repo_id = ?", (repo_id,))


def test_import_two_repositories_fills_every_pointer_column(tmp_path):
    (a, a_id, a_commit), (b, b_id, b_commit) = two_repos(tmp_path)
    database, index = tmp_path / "raptor.sqlite", tmp_path / "index.json"
    import_repo(a, database, index)
    _, report = import_repo(b, database, index)
    assert report["committed"] and report["removed_records"] == []
    assert report["removed_pointers"] == [] and report["newly_orphaned_pointers"] == []
    pointers = rows(database, "implementation_pointers")
    assert [list(row) for row in pointers] == [COLUMNS] * len(pointers)
    assert len(owned(database, a_id)) == 3 and len(owned(database, b_id)) == 2
    [b_first] = [row for row in owned(database, b_id) if row["record_id"] == "REQ-FIA-0001"]
    assert {key: b_first[key] for key in COLUMNS[1:]} == dict(
        record_id="REQ-FIA-0001", repo_id=b_id, path_glob="src/lib.rs", language="rust",
        query="(function_item name: (identifier) @name) @item", capture="item",
        expect="exactly_one", kind="implementation", repo_commit=b_commit, record_hash=HASH,
        source_file=".raptor/implements/REQ-FIA-0001.toml",
        source_mtime="2026-01-01T00:00:00.123456789Z", hot_path=0,
    )
    assert {row["repo_commit"] for row in owned(database, a_id)} == {a_commit}
    shared = [row for row in pointers if row["record_id"] == "REQ-FIA-0001"]
    assert {row["repo_id"] for row in shared} == {a_id, b_id}
    payload = json.loads(index.read_text())
    assert payload["implementation_pointers"] == sorted(pointers, key=lambda row: row["id"])
    assert {row["record_id"]: row["repo_id"] for row in rows(database, "record_inventory")} == {
        item["record_id"]: item["repo_id"] for item in payload["record_inventory"]
    }


def test_sources_stamp_lists_selected_records_and_pointer_files_in_path_order(tmp_path):
    (a, a_id, a_commit), _ = two_repos(tmp_path)
    database, index = tmp_path / "raptor.sqlite", tmp_path / "index.json"
    import_repo(a, database, index)
    [stamp] = rows(database, "source_stamps")
    sources = json.loads(stamp["sources"])
    expected = sorted(
        [p for p in a.rglob("*.md") if "docs" in p.parts]
        + list((a / ".raptor/implements").glob("*.toml"))
    )
    assert [item["path"] for item in sources] == sorted(
        path.relative_to(a).as_posix() for path in expected
    )
    for item in sources:
        assert item["sha256"] == hashlib.sha256((a / item["path"]).read_bytes()).hexdigest()
    assert stamp["repo_id"] == a_id and stamp["repo_commit"] == a_commit
    assert json.loads(index.read_text())["source_stamps"] == [
        dict(repo_id=a_id, repo_commit=a_commit, sources=sources)
    ]
    second = (a / "docs/requirements/REQ-FIA-0002.md").read_text()
    (a / "docs/requirements/REQ-FIA-0003.md").write_text(second.replace("0002", "0003"))
    (a / "src/ignored.md").write_text("outside the selection\n")
    commit(a, "2026-01-05T00:00:00Z")
    import_repo(a, database)
    [after] = rows(database, "source_stamps")
    paths = [item["path"] for item in json.loads(after["sources"])]
    assert "docs/requirements/REQ-FIA-0003.md" in paths and "src/ignored.md" not in paths


def test_repeated_import_reports_explicit_empty_lists_and_keeps_rows(tmp_path):
    (a, _, _), (b, _, _) = two_repos(tmp_path)
    database = tmp_path / "raptor.sqlite"
    import_repo(a, database)
    import_repo(b, database)
    before = rows(database, "implementation_pointers")
    _, report = import_repo(a, database)
    assert report["removed_records"] == [] and report["removed_pointers"] == []
    assert report["newly_orphaned_pointers"] == []
    assert rows(database, "implementation_pointers") == before


def test_removed_entry_is_deleted_only_for_its_repository(tmp_path):
    (a, a_id, _), (b, b_id, _) = two_repos(tmp_path)
    database = tmp_path / "raptor.sqlite"
    import_repo(a, database)
    import_repo(b, database)
    b_before = owned(database, b_id)
    [kept] = [row for row in owned(database, a_id) if row["kind"] == "implementation"
              and row["record_id"] == "REQ-FIA-0001"]
    [dropped] = [row for row in owned(database, a_id) if row["kind"] == "test"]
    write_pointers(a, "REQ-FIA-0001", [entry("REQ-FIA-0001")])
    commit(a, "2026-01-04T00:00:00Z")
    _, report = import_repo(a, database)
    assert report["removed_pointers"] == [
        dict(pointer_id=dropped["id"], record_id="REQ-FIA-0001", repo_id=a_id)
    ]
    ids = {row["id"] for row in owned(database, a_id)}
    assert kept["id"] in ids and dropped["id"] not in ids
    assert owned(database, b_id) == b_before


def test_removed_record_is_deleted_and_reported_while_other_repository_is_identical(tmp_path):
    a, a_id = make_repo(tmp_path, "A")
    b, b_id = make_repo(tmp_path, "B")
    database = tmp_path / "raptor.sqlite"
    import_repo(a, database)
    import_repo(b, database)
    b_records = rows(database, "requirements", "WHERE id LIKE '%-FIB-%'")
    (a / "docs/requirements/REQ-FIA-0002.md").unlink()
    commit(a, "2026-01-04T00:00:00Z")
    _, report = import_repo(a, database)
    assert report["removed_records"] == [dict(record_id="REQ-FIA-0002", repo_id=a_id)]
    ids = {row["id"] for row in rows(database, "requirements")}
    assert "REQ-FIA-0002" not in ids and "REQ-FIA-0001" in ids
    assert rows(database, "requirements", "WHERE id LIKE '%-FIB-%'") == b_records
    assert {row["repo_id"] for row in rows(database, "record_inventory")} == {a_id, b_id}
    _, again = import_repo(a, database)
    assert again["removed_records"] == []


def test_record_removal_proceeds_and_reports_other_repository_orphan(tmp_path):
    (a, a_id, _), (b, b_id, _) = two_repos(tmp_path)
    write_pointers(b, "REQ-FIA-0002", [entry("REQ-FIA-0002", kind="test")])
    database = tmp_path / "raptor.sqlite"
    import_repo(a, database)
    import_repo(b, database)
    pointer_file = b / ".raptor/implements/REQ-FIA-0002.toml"
    file_before = pointer_file.read_bytes()
    [orphan] = rows(database, "implementation_pointers", "WHERE record_id = 'REQ-FIA-0002'")
    (a / "docs/requirements/REQ-FIA-0002.md").unlink()
    commit(a, "2026-01-04T00:00:00Z")
    code, report = import_repo(a, database)
    assert code == 0 and report["committed"]
    assert report["removed_records"] == [dict(record_id="REQ-FIA-0002", repo_id=a_id)]
    assert report["newly_orphaned_pointers"] == [
        dict(pointer_id=orphan["id"], repo_id=b_id, record_id="REQ-FIA-0002")
    ]
    assert rows(database, "implementation_pointers", "WHERE id = ?", (orphan["id"],)) == [orphan]
    assert pointer_file.read_bytes() == file_before
    # Re-importing B leaves its unchanged orphan in place for validation to diagnose.
    _, b_report = import_repo(b, database)
    assert b_report["removed_pointers"] == []
    assert rows(database, "implementation_pointers", "WHERE id = ?", (orphan["id"],))[0][
        "record_id"
    ] == "REQ-FIA-0002"


def test_unknown_req_and_adr_targets_are_dangling_and_nothing_commits(tmp_path):
    (a, _, _), (b, _, _) = two_repos(tmp_path)
    database = tmp_path / "raptor.sqlite"
    import_repo(a, database)
    snapshot = file_bytes(database)
    write_pointers(b, "REQ-FIB-0009", [entry("REQ-FIB-0009")])
    write_pointers(b, "ADR-FIB-0009", [entry("ADR-FIB-0009", kind="test")])
    commit(b, "2026-01-04T00:00:00Z")
    code, report = import_repo(b, database, check=False)
    assert code == 1 and not report["committed"]
    dangling = [issue for issue in report["issues"] if issue["rule"] == "DANGLING_REFERENCE"]
    assert [(issue["file"], issue["entry"], issue["field"], issue["record"]) for issue in dangling] == [
        (".raptor/implements/ADR-FIB-0009.toml", 1, "record", "ADR-FIB-0009"),
        (".raptor/implements/REQ-FIB-0009.toml", 1, "record", "REQ-FIB-0009"),
    ]
    assert all(issue["line"] == 2 and issue["fix"] for issue in dangling)
    assert file_bytes(database) == snapshot


def test_invalid_pointer_entry_blocks_the_whole_import(tmp_path):
    (a, _, _), _ = two_repos(tmp_path)
    database = tmp_path / "raptor.sqlite"
    write_pointers(a, "REQ-FIA-0002", [entry("REQ-FIA-0002", repo_id="urn:x")])
    commit(a, "2026-01-04T00:00:00Z")
    code, report = import_repo(a, database, check=False)
    assert code == 1 and not report["committed"]
    assert [issue["rule"] for issue in report["issues"]] == ["UNKNOWN_LABEL"]
    assert not database.exists() or rows(database, "implementation_pointers") == []


def test_record_owned_by_another_repository_is_rejected_atomically(tmp_path):
    a, _ = make_repo(tmp_path, "A")
    clone, _ = make_repo(tmp_path / "other", "A")
    (clone / ".raptor/identity.json").write_text(
        json.dumps(dict(identity_version="1.0.0", repository_id="urn:raptor:repo:clone"))
    )
    commit(clone, "2026-01-04T00:00:00Z")
    database = tmp_path / "raptor.sqlite"
    import_repo(a, database)
    snapshot = file_bytes(database)
    code, report = import_repo(clone, database, check=False)
    assert code == 1 and {issue["rule"] for issue in report["issues"]} == {"DUPLICATE_ID"}
    assert file_bytes(database) == snapshot


def test_missing_checkout_is_a_typed_error(tmp_path):
    (tmp_path / "empty/.raptor").mkdir(parents=True)
    code, report = import_repo(tmp_path / "empty", tmp_path / "db.sqlite", check=False)
    assert code == 2 and report["error"]["code"] == "IDENTITY_UNREADABLE"


def test_record_without_resolvable_heading_is_a_typed_input_error(tmp_path, monkeypatch):
    import pytest
    from scripts import repo_import

    root, _ = make_repo(tmp_path, "A")
    records = repo_import.build_index(root)
    real = repo_import.record_section
    monkeypatch.setattr(
        repo_import, "record_section",
        lambda text, record_id: None if record_id == "REQ-FIA-0002" else real(text, record_id),
    )
    with pytest.raises(repo_import.InputError) as raised:
        repo_import.record_hashes(root, records)
    assert raised.value.code == "RECORD_TEXT_UNRESOLVED"
    assert "REQ-FIA-0002" in raised.value.message
    assert "docs/requirements/REQ-FIA-0002.md" in raised.value.message
