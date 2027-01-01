"""Repository settings read from `.raptor/raptor.toml`."""

import tomllib
from pathlib import Path

import raptor_schema

DEFAULT_ID_DIGITS = 4


class ConfigError(ValueError):
    """`.raptor/raptor.toml` is unreadable or holds an invalid setting."""


def record_id_digits(root):
    """Digits in a record id's number (3 or 4); four when the file or key is absent."""
    path = Path(root) / ".raptor/raptor.toml"
    try:
        text = path.read_text()
    except FileNotFoundError:
        return DEFAULT_ID_DIGITS
    except OSError as error:
        raise ConfigError(f"{path}: unreadable: {error}") from None
    settings = tomllib.loads(text)
    if "record_id_digits" not in settings:
        return DEFAULT_ID_DIGITS
    try:
        return raptor_schema.record_id_digits(settings["record_id_digits"])
    except raptor_schema.SchemaError as error:
        raise ConfigError(f"{path}: record_id_digits: {error}") from None
