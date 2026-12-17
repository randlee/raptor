"""REQ-RAP-0013: pointer-file parsing, typed diagnostics and record-text hashing."""

import hashlib
import os

import pytest
from pointer_support import HASH, MTIME_NS, entry, toml_entries, write_pointers
from scripts.diagnostics import format_text
from scripts.pointers import (
    PointerFile,
    normalise_record_text,
    parse_repository,
    record_hash,
    record_section,
    rules,
    source_mtime,
)

RECORD = "REQ-FIA-0001"
REPO = "urn:raptor:repo:fixture-a"


def parse(root, entries, record=RECORD):
    return PointerFile(root, write_pointers(root, record, entries), rules()).parse()


def only(parsed):
    assert len(parsed.issues) == 1, parsed.issues
    return parsed.issues[0]


def test_one_file_with_two_entries_covers_both_kinds_and_expects(tmp_path):
    write_pointers(tmp_path, RECORD, [
        entry(RECORD),
        entry(RECORD, kind="test", expect="at_least_one", path_glob="tests/*.rs"),
    ])
    pointers, issues = parse_repository(tmp_path, REPO, "c" * 40)
    assert issues == []
    assert [(row["kind"], row["expect"]) for row in pointers] == [
        ("implementation", "exactly_one"), ("test", "at_least_one"),
    ]
    assert [row["_entry"] for row in pointers] == [1, 2]
    assert {row["source_file"] for row in pointers} == {f".raptor/implements/{RECORD}.toml"}
    assert len({row["id"] for row in pointers}) == 2


@pytest.mark.parametrize(
    ("overrides", "field", "rule"),
    [
        (dict(expect=1), "expect", "BAD_VALUE"),
        (dict(query=["not", "a", "string"]), "query", "BAD_VALUE"),
        (dict(language="  "), "language", "BAD_VALUE"),
        (dict(expect="exactly_two"), "expect", "BAD_VALUE"),
        (dict(kind="docs"), "kind", "BAD_VALUE"),
        (dict(verified_record_hash="A" * 64), "verified_record_hash", "BAD_VALUE"),
        (dict(capture="@item"), "capture", "BAD_VALUE"),
        (dict(capture="missing"), "capture", "BAD_VALUE"),
        (dict(record="REQ-FIA-0002"), "record", "BAD_VALUE"),
        (dict(record="not-an-id"), "record", "BAD_VALUE"),
        (dict(path_glob="/etc/passwd"), "path_glob", "BAD_VALUE"),
        (dict(path_glob="C:\\src"), "path_glob", "BAD_VALUE"),
        (dict(path_glob="src/../../outside"), "path_glob", "BAD_VALUE"),
        (dict(repo_id="urn:x"), "repo_id", "UNKNOWN_LABEL"),
        (dict(extra="x"), "extra", "UNKNOWN_LABEL"),
    ],
)
def test_invalid_entry_reports_typed_diagnostic(tmp_path, overrides, field, rule):
    parsed = parse(tmp_path, [entry(RECORD), {**entry(RECORD, kind="test"), **overrides}])
    issue = only(parsed)
    assert (issue["rule"], issue["entry"], issue["field"], issue["label"]) == (rule, 2, field, field)
    assert issue["file"] == f".raptor/implements/{RECORD}.toml"
    assert issue["section"] == "pointers[2]"
    assert parsed.lines[issue["line"] - 1].lstrip().startswith(field)
    assert issue["column"] >= 1 and issue["fix"] and issue["remedy"]
    assert f"error[{rule}]" in format_text(issue)
    assert [number for number, _ in parsed.entries] == [1]


@pytest.mark.parametrize("field", ["record", "query", "capture", "verified_record_hash"])
def test_missing_field_is_reported_at_its_entry(tmp_path, field):
    incomplete = entry(RECORD)
    del incomplete[field]
    issue = only(parse(tmp_path, [incomplete]))
    assert (issue["rule"], issue["entry"], issue["field"]) == ("MISSING_FIELD", 1, field)
    assert issue["line"] == 1


def test_path_resolving_outside_the_repository_is_rejected(tmp_path):
    outside = tmp_path / "outside"
    outside.mkdir()
    root = tmp_path / "repo"
    root.mkdir()
    try:
        (root / "link").symlink_to(outside, target_is_directory=True)
    except OSError:
        pytest.skip("symlinks unavailable on this filesystem")
    issue = only(parse(root, [entry(RECORD, path_glob="link")]))
    assert issue["field"] == "path_glob" and "outside" in issue["message"]


@pytest.mark.parametrize("text", ["", "pointers = []\n", "not toml = = 1\n"])
def test_empty_or_malformed_file_is_a_diagnostic(tmp_path, text):
    issue = only(parse(tmp_path, text))
    assert issue["rule"] in ("MISSING_FIELD", "BAD_VALUE")


def test_empty_entry_reports_every_missing_field(tmp_path):
    parsed = parse(tmp_path, "[[pointers]]\n")
    assert {(issue["rule"], issue["entry"]) for issue in parsed.issues} == {("MISSING_FIELD", 1)}
    assert len(parsed.issues) == 8


def test_entries_keep_file_position_and_fixed_mtime_provenance(tmp_path):
    write_pointers(tmp_path, RECORD, [entry(RECORD), entry(RECORD, kind="test")])
    pointers, _ = parse_repository(tmp_path, REPO, "c" * 40)
    assert [row["_line"] for row in pointers] == [2, 12]
    assert pointers[0]["source_mtime"] == "2026-01-01T00:00:00.123456789Z"
    assert pointers[0]["record_hash"] == HASH


def test_source_mtime_preserves_nanoseconds(tmp_path):
    path = tmp_path / "file"
    path.write_text("x")
    os.utime(path, ns=(MTIME_NS, MTIME_NS))
    assert source_mtime(path) == "2026-01-01T00:00:00.123456789Z"


SECTION = (
    "## REQ-FIA-0001: Title\n\n**Status:** Active\n\n### Requirement Statement\n\n"
    "  The system is reliable.\n\n\n- persist records\n"
)
DOCUMENT = f"# Requirements\n\n**Owner:** Team\n\n{SECTION}\n## REQ-FIA-0002: Next\n\nOther.\n"


def test_record_section_runs_from_heading_to_next_same_level_heading():
    assert record_section(DOCUMENT, "REQ-FIA-0001") == SECTION
    assert record_section(DOCUMENT, "REQ-FIA-0009") is None


def test_crlf_and_trailing_space_variants_hash_identically():
    variant = "\n\n" + SECTION.replace("\n", " \t\r\n").replace("Title", "Title  ") + "\r\n\r\n"
    assert normalise_record_text(variant) == normalise_record_text(SECTION)
    assert record_hash(variant) == record_hash(SECTION)
    assert record_hash(SECTION.replace("\n", "\r")) == record_hash(SECTION)
    assert record_hash(SECTION) == hashlib.sha256(
        (SECTION.rstrip("\n") + "\n").encode()
    ).hexdigest()


def test_changed_sentence_or_indentation_hashes_differently():
    assert record_hash(SECTION.replace("reliable", "fast")) != record_hash(SECTION)
    assert record_hash(SECTION.replace("  The", "The")) != record_hash(SECTION)
    assert record_hash(SECTION.replace("\n\n\n", "\n\n")) != record_hash(SECTION)


def test_toml_fixture_helper_round_trips():
    assert toml_entries([entry(RECORD)]).startswith("[[pointers]]\nrecord = ")
