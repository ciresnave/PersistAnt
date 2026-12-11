# SPDX-License-Identifier: MIT OR Apache-2.0
"""PersistAnt's key-value and blob kinds for Python (docs/DESIGN-BINDINGS.md). Calls block."""

import json
from contextlib import contextmanager

from . import _persistant as _native
from ._record import decode_record, encode_record
from ._error import PersistAntError

__all__ = ["Blob", "Kv", "PersistAntError", "decode_record", "encode_record", "open_blob", "open_kv"]


@contextmanager
def _library_errors():
    try:
        yield
    except _native.NativeError as e:
        raise PersistAntError(**json.loads(str(e))) from None


class Kv:
    """An open key-value store. Made by `open_kv`."""

    def __init__(self, native):
        self._native = native

    def get(self, key: str) -> bytes | None:
        with _library_errors():
            return self._native.get(key)

    def put(self, key: str, value: bytes, ttl_ms: int | None = None) -> None:
        with _library_errors():
            self._native.put(key, value, ttl_ms)

    def delete(self, key: str) -> None:
        with _library_errors():
            self._native.delete(key)


class Blob:
    """An open blob store, whole values only. Made by `open_blob`."""

    def __init__(self, native):
        self._native = native

    def read(self, key: str) -> bytes | None:
        with _library_errors():
            return self._native.read(key)

    def write(self, key: str, value: bytes) -> None:
        with _library_errors():
            self._native.write(key, value)

    def delete(self, key: str) -> None:
        with _library_errors():
            self._native.delete(key)

    def create_exclusive(self, key: str, value: bytes) -> bool:
        """`True` if this call created the key; `False` if it was there and nothing changed."""
        with _library_errors():
            return self._native.create_exclusive(key, value)

    def replace_atomic(self, key: str, value: bytes) -> None:
        with _library_errors():
            self._native.replace_atomic(key, value)

    def append(self, key: str, value: bytes) -> None:
        with _library_errors():
            self._native.append(key, value)

    def stat(self, key: str) -> dict | None:
        """A dict with `key`, `len` and `tag`, or `None` if the key is absent."""
        with _library_errors():
            entry = self._native.stat(key)
        return None if entry is None else json.loads(entry)

    def list(self, prefix: str, *, after: str | None = None, limit: int = 1000) -> dict:
        """Keys starting with `prefix`, in bytewise order: a dict with `entries` and `next`."""
        with _library_errors():
            return json.loads(self._native.list(prefix, after, limit))


def open_blob(backend: str, *, needs: list[str], durability: str, path=None, url=None, url_env=None) -> Blob:
    """As `open_kv`, for the blob kind. `needs` must name at least one `blob.*` capability."""
    with _library_errors():
        return Blob(_native.open_blob(backend, needs, durability, None if path is None else str(path), url, url_env))


def open_kv(backend: str, *, needs: list[str], durability: str, path=None, url=None, url_env=None) -> Kv:
    """Open `backend`, refusing it when `needs` or `durability` is not met. Neither has a default."""
    with _library_errors():
        return Kv(_native.open_kv(backend, needs, durability, None if path is None else str(path), url, url_env))
