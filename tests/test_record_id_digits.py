"""`record_id_digits` in .raptor/raptor.toml: four by default, three on request."""

import json
import re
import sqlite3
from pathlib import Path

import pytest
import raptor_schema
from corpus_support import ROOT, extract, load_run, project, run
from scripts.raptor_query import main as query_main
from scripts.repo_config import ConfigError, record_id_digits

FOUR = re.compile(r"\b((?:REQ|NFR|ADR)-[A-Z]+-)0(\d{3})\b")


def three_digit_project(tmp_path: Path, setting: str | None) -> Path:
    """The fixture project with every id rewritten to three digits."""
    fixture = FOUR.sub(r"\1\2", (ROOT / "tests/fixtures/records.json").read_text())
    records = tmp_path / "records3.json"
    records.write_text(fixture)
    root = tmp_path / "project"
    config = root / ".raptor"
    config.mkdir(parents=True)
    (config / "raptor.toml").write_text(
        'repository_id = "urn:test"\n' + (f"record_id_digits = {setting}\n" if setting else "")
    )
    (config / "sources.toml").write_text(
        '[[sources]]\nroot = "docs"\ninclude = ["**/*.md"]\nexclude = []\n'
    )
    run("render.py", str(records), "--output-dir", str(root / "docs"))
    return root


def test_default_repository_keeps_four_digits(tmp_path):
    root, index = project(tmp_path), tmp_path / "index.json"
    extract(root, index)
    payload = json.loads(index.read_text())
    assert payload["diagnostics"]["issues"] == []
    assert "record_id_digits" not in payload["metadata"]
    assert raptor_schema.record_id_digits(4) == 4
    with pytest.raises(raptor_schema.SchemaError):
        raptor_schema.validate_scalar("Id", "ADR-FIX-061")


def test_default_repository_rejects_three_digit_records(tmp_path):
    root, index = three_digit_project(tmp_path, None), tmp_path / "index.json"
    assert extract(root, index, check=False).returncode == 1
    payload = json.loads(index.read_text())
    assert payload["requirements"] == [] and payload["decisions"] == []
    assert {issue["rule"] for issue in payload["diagnostics"]["issues"]} == {"BAD_VALUE"}


def test_three_digit_repository_imports_loads_and_queries(tmp_path, capsys):
    root, index = three_digit_project(tmp_path, "3"), tmp_path / "index.json"
    extract(root, index)
    payload = json.loads(index.read_text())
    assert payload["diagnostics"]["issues"] == []
    assert payload["metadata"]["record_id_digits"] == 3
    assert {row["id"] for row in payload["requirements"]} == {"REQ-FIX-001", "NFR-FIX-001"}
    database = tmp_path / "records.sqlite"
    load_run(str(index), str(database))
    with sqlite3.connect(database) as connection:
        assert connection.execute("SELECT COUNT(*) FROM requirements").fetchone() == (2,)
    assert query_main(["get", "REQ-FIX-001", "--db", str(database), "--repo-root", str(root)]) == 0
    assert json.loads(capsys.readouterr().out)["data"][0]["id"] == "REQ-FIX-001"
    assert query_main(["get", "REQ-FIX-0001", "--db", str(database), "--repo-root", str(root)]) == 1
    assert json.loads(capsys.readouterr().out)["error"]["code"] == "INVALID_ID"
    assert query_main(["get", "REQ-FIX-001", "--db", str(database)]) == 1
    assert json.loads(capsys.readouterr().out)["error"]["code"] == "INVALID_ID"


def test_three_digit_repository_rejects_four_digit_records(tmp_path):
    root, index = project(tmp_path), tmp_path / "index.json"
    (root / ".raptor/raptor.toml").write_text('repository_id = "urn:test"\nrecord_id_digits = 3\n')
    assert extract(root, index, check=False).returncode == 1
    payload = json.loads(index.read_text())
    assert payload["requirements"] == [] and payload["decisions"] == []


@pytest.mark.parametrize("value", ["5", "0", '"3"', "true", "3.5"])
def test_invalid_setting_is_a_typed_error_naming_allowed_values(tmp_path, value):
    root = three_digit_project(tmp_path, value)
    result = extract(root, tmp_path / "index.json", check=False)
    assert result.returncode != 0
    assert "record_id_digits of 3 or 4" in result.stderr


def test_query_reports_invalid_config(tmp_path, capsys):
    root = three_digit_project(tmp_path, "7")
    database = tmp_path / "empty.sqlite"
    sqlite3.connect(database).close()
    code = query_main(["get", "REQ-FIX-001", "--db", str(database), "--repo-root", str(root)])
    assert code == 1
    error = json.loads(capsys.readouterr().out)["error"]
    assert error["code"] == "INVALID_CONFIG" and "record_id_digits of 3 or 4" in error["message"]


def test_unreadable_config_is_a_typed_error_not_the_default(tmp_path):
    (tmp_path / ".raptor/raptor.toml").mkdir(parents=True)
    with pytest.raises(ConfigError, match="raptor.toml: unreadable"):
        record_id_digits(tmp_path)
