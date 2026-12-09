# SPDX-License-Identifier: MIT OR Apache-2.0
"""PersistAnt's key-value kind for Python (docs/DESIGN-BINDINGS.md). Calls block."""

import json
from contextlib import contextmanager

from . import _persistant as _native
from ._record import decode_record, encode_record
from ._error import PersistAntError

__all__ = ["Kv", "PersistAntError", "decode_record", "encode_record", "open_kv"]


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


def open_kv(backend: str, *, needs: list[str], durability: str, path=None, url=None, url_env=None) -> Kv:
    """Open `backend`, refusing it when `needs` or `durability` is not met. Neither has a default."""
    with _library_errors():
        return Kv(_native.open_kv(backend, needs, durability, None if path is None else str(path), url, url_env))
