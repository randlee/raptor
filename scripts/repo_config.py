"""Repository settings read from `.raptor/raptor.toml`."""

import tomllib
from pathlib import Path

import raptor_schema

DEFAULT_ID_DIGITS = 4


class ConfigError(ValueError):
    """`.raptor/raptor.toml` holds an invalid setting."""


def record_id_digits(root):
    """Digits in a record id's number (3 or 4); four when the file or key is absent."""
    path = Path(root) / ".raptor/raptor.toml"
    if not path.is_file():
        return DEFAULT_ID_DIGITS
    settings = tomllib.loads(path.read_text())
    if "record_id_digits" not in settings:
        return DEFAULT_ID_DIGITS
    try:
        return raptor_schema.record_id_digits(settings["record_id_digits"])
    except raptor_schema.SchemaError as error:
        raise ConfigError(f"{path}: record_id_digits: {error}") from None
