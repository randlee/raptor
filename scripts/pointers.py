"""Parse committed implementation-pointer files and hash normalised record text."""

import hashlib
import json
import re
import tomllib
from datetime import datetime, timezone
from pathlib import Path, PurePosixPath

import raptor_schema

if __package__:
    from .repo_config import record_id_digits
    from .schema_json import schemas
else:
    from repo_config import record_id_digits
    from schema_json import schemas

POINTER_DIR = Path(".raptor/implements")
FIELDS = (
    "record",
    "path_glob",
    "language",
    "query",
    "capture",
    "expect",
    "kind",
    "verified_record_hash",
)
OPTIONAL = ("hot_path",)
CONTRACT = json.loads(raptor_schema.pointer_contract())
CHOICES = {field: CONTRACT[field] for field in ("expect", "kind")}
HASH = re.compile(r"[0-9a-f]{64}")
HEADING = re.compile(r"^(#{1,6})[ \t]+(\S+)")


def rules():
    return next(iter(schemas().values()))["x-raptor-rules"]


def record_identifier():
    """The record identifier column name, read from the emitted schema."""
    schema = next(iter(schemas().values()))
    role = schema["x-raptor-protocol"]["heading_roles"]["identifier"]
    [name] = [field["name"] for field in schema["x-raptor-fields"] if field["role"] == role]
    return name


def identifier_scalar():
    """The Rust scalar validating record identifiers, read from the emitted schema."""
    schema = next(iter(schemas().values()))
    return schema["properties"][record_identifier()]["$ref"].rsplit("/", 1)[-1]


def normalise_record_text(text):
    """Record normalisation: LF endings, no trailing blanks, one final LF."""
    lines = text.replace("\r\n", "\n").replace("\r", "\n").split("\n")
    lines = [line.rstrip(" \t") for line in lines]
    while lines and not lines[0]:
        lines.pop(0)
    while lines and not lines[-1]:
        lines.pop()
    return "\n".join(lines) + "\n"


def record_section(text, record_id):
    """The record's section from its id heading to the next heading at that level, or None."""
    lines = text.replace("\r\n", "\n").replace("\r", "\n").split("\n")
    for start, line in enumerate(lines):
        found = HEADING.match(line)
        if found and found.group(2).rstrip(":") == record_id:
            level = len(found.group(1))
            end = next(
                (
                    index
                    for index in range(start + 1, len(lines))
                    if (other := HEADING.match(lines[index])) and len(other.group(1)) <= level
                ),
                len(lines),
            )
            return "\n".join(lines[start:end])
    return None


def record_hash(text):
    return hashlib.sha256(normalise_record_text(text).encode("utf-8")).hexdigest()


def source_mtime(path):
    """UTC ISO 8601 modification time keeping full nanosecond precision."""
    nanoseconds = path.stat().st_mtime_ns
    seconds, fraction = divmod(nanoseconds, 1_000_000_000)
    stamp = datetime.fromtimestamp(seconds, timezone.utc).strftime("%Y-%m-%dT%H:%M:%S")
    return f"{stamp}.{fraction:09d}Z"


def pointer_id(repo_id, entry):
    key = [repo_id] + [entry[name] for name in FIELDS[:-1]]
    return "ptr-" + hashlib.sha256(json.dumps(key).encode()).hexdigest()[:16]


class PointerFile:
    """One pointer file's entries and diagnostics, with entry-position provenance."""

    def __init__(self, root, path, policy):
        self.root, self.path, self.policy = root, path, policy
        self.id_digits = record_id_digits(root)
        self.file = path.relative_to(root).as_posix()
        self.lines = path.read_text(encoding="utf-8").splitlines()
        self.issues, self.entries = [], []
        self.headers = [
            number
            for number, line in enumerate(self.lines, 1)
            if line.strip() == "[[pointers]]"
        ]

    def line_of(self, entry, field):
        start = self.headers[entry - 1] if entry and entry <= len(self.headers) else 1
        end = self.headers[entry] if entry and entry < len(self.headers) else len(self.lines) + 1
        pattern = re.compile(rf"^\s*{re.escape(field)}\s*=") if field else None
        for number in range(start, end):
            if pattern and pattern.match(self.lines[number - 1]):
                return number
        return start

    def issue(self, rule, entry, field, value, message, fix=None, allowed=None, line=None):
        line = line or self.line_of(entry, field)
        source = self.lines[line - 1] if 0 < line <= len(self.lines) else ""
        column = len(source) - len(source.lstrip()) + 1
        record = self.path.stem
        self.issues.append(
            dict(
                file=self.file,
                line=line,
                column=column,
                rule=rule,
                id=record,
                record=record,
                section=f"pointers[{entry}]" if entry else None,
                label=field,
                value=value,
                allowed=allowed,
                message=message,
                remedy=self.policy[rule]["remedy"],
                source=source,
                fix=fix or f"{self.policy[rule]['remedy'].rstrip('.')} (line {line})",
                edit=None,
                entry=entry,
                field=field,
            )
        )

    def parse(self):
        try:
            document = tomllib.loads("\n".join(self.lines))
        except tomllib.TOMLDecodeError as error:
            found = re.search(r"line (\d+)", str(error))
            self.issue(
                "BAD_VALUE", None, None, None, f"Invalid TOML: {error}",
                fix="correct the TOML syntax", line=int(found.group(1)) if found else 1,
            )
            return self
        for key in document:
            if key != "pointers":
                self.issue(
                    "UNKNOWN_LABEL", None, key, key,
                    f"Found top-level key {key!r}; expected only [[pointers]].",
                    fix=f"delete {key!r}; only [[pointers]] entries are allowed",
                )
        entries = document.get("pointers")
        if not isinstance(entries, list) or not entries:
            self.issue(
                "MISSING_FIELD", None, "pointers", None,
                "Expected a nonempty [[pointers]] array of tables.",
                fix="add at least one [[pointers]] entry",
            )
            return self
        for number, entry in enumerate(entries, 1):
            self.check_entry(number, entry)
        return self

    def check_entry(self, number, entry):
        if not isinstance(entry, dict):
            self.issue("BAD_VALUE", number, None, None, "Expected a [[pointers]] table.")
            return
        before = len(self.issues)
        for key in entry:
            if key not in FIELDS and key not in OPTIONAL:
                self.issue(
                    "UNKNOWN_LABEL", number, key, str(entry[key]),
                    f"Found unknown field {key!r}; repo_id comes from .raptor/identity.json.",
                    fix=f"delete field {key!r} from entry {number}", allowed=list(FIELDS + OPTIONAL),
                )
        for field in FIELDS:
            if field not in entry:
                self.issue(
                    "MISSING_FIELD", number, field, None,
                    f"Entry {number} is missing required field {field!r}.",
                    fix=f"add `{field} = \"...\"` to entry {number}",
                )
                continue
            value = entry[field]
            if not isinstance(value, str):
                self.issue(
                    "BAD_VALUE", number, field, repr(value),
                    f"Field {field!r} must be a string; found {type(value).__name__}.",
                    fix=f"quote the value of {field!r} as a TOML string",
                )
            elif not value.strip():
                self.issue("BAD_VALUE", number, field, value, f"Field {field!r} is blank.")
            else:
                self.check_value(number, field, value, entry)
        if "hot_path" in entry and not isinstance(entry["hot_path"], bool):
            self.issue(
                "BAD_VALUE", number, "hot_path", repr(entry["hot_path"]),
                f"Field 'hot_path' must be a boolean; found {type(entry['hot_path']).__name__}.",
                fix=f"set hot_path = true or hot_path = false in entry {number}",
            )
        if len(self.issues) == before:
            self.entries.append((number, entry))

    def check_value(self, number, field, value, entry):
        bad = lambda message, fix=None, allowed=None: self.issue(  # noqa: E731
            "BAD_VALUE", number, field, value, message, fix, allowed
        )
        if field == "record":
            try:
                raptor_schema.validate_scalar(identifier_scalar(), value, self.id_digits)
            except raptor_schema.SchemaError as error:
                bad(f"{error.category}: {error.message}")
                return
            if value != self.path.stem:
                bad(
                    f"record {value!r} does not match the file name {self.path.name!r}.",
                    fix=f"set record to {self.path.stem!r} or move the entry to {value}.toml",
                )
        elif field in CHOICES and value not in CHOICES[field]:
            bad(f"Found {value!r}; expected one of {CHOICES[field]}.", allowed=CHOICES[field])
        elif field == "verified_record_hash" and not HASH.fullmatch(value):
            bad("verified_record_hash must be 64 lowercase hexadecimal SHA-256 digits.")
        elif field == "capture":
            if value.startswith("@"):
                bad("capture names the query capture without a leading @.",
                    fix=f"set capture to {value[1:]!r}")
            elif isinstance(entry.get("query"), str) and not re.search(
                rf"@{re.escape(value)}(?![\w.-])", entry["query"]
            ):
                bad(f"The query does not name capture @{value}.")
        elif field == "path_glob":
            message = unsafe_path(self.root, value)
            if message:
                bad(message, fix="use a repository-relative path inside this repository")


def unsafe_path(root, value):
    posix = PurePosixPath(value.replace("\\", "/"))
    if posix.is_absolute() or re.match(r"^[A-Za-z]:", value) or value.startswith("\\"):
        return f"path_glob {value!r} is absolute; expected a repository-relative path."
    if ".." in posix.parts:
        return f"path_glob {value!r} contains a .. component."
    if not re.search(r"[*?\[]", value):
        target = root / value
        if target.exists() and not target.resolve().is_relative_to(root.resolve()):
            return f"path_glob {value!r} resolves outside the repository."
    return None


def pointer_files(root):
    directory = root / POINTER_DIR
    if not directory.is_dir():
        return []
    # Case-sensitive suffix on every OS, matching the Rust freshness selection.
    return sorted(path for path in directory.iterdir() if path.suffix == ".toml" and path.is_file())


def parse_repository(root, repo_id, repo_commit):
    """Every valid entry as an implementation_pointers row, plus diagnostics."""
    policy, rows, issues, seen = rules(), [], [], {}
    for path in pointer_files(root):
        parsed = PointerFile(root, path, policy).parse()
        issues.extend(parsed.issues)
        for number, entry in parsed.entries:
            identity = pointer_id(repo_id, entry)
            if identity in seen:
                parsed.issue(
                    "DUPLICATE_ID", number, None, identity,
                    f"Entry {number} duplicates {seen[identity]}.",
                    fix=f"delete entry {number}",
                )
                issues.append(parsed.issues[-1])
                continue
            seen[identity] = f"{parsed.file} entry {number}"
            rows.append(
                dict(
                    id=identity,
                    record_id=entry["record"],
                    repo_id=repo_id,
                    path_glob=entry["path_glob"],
                    language=entry["language"],
                    query=entry["query"],
                    capture=entry["capture"],
                    expect=entry["expect"],
                    kind=entry["kind"],
                    repo_commit=repo_commit,
                    record_hash=entry["verified_record_hash"],
                    source_file=parsed.file,
                    source_mtime=source_mtime(path),
                    hot_path=int(entry.get("hot_path", False)),
                    _entry=number,
                    _line=parsed.line_of(number, "record"),
                )
            )
    return rows, issues
