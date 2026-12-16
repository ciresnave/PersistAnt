# SPDX-License-Identifier: MIT OR Apache-2.0
"""PersistAnt's key-value, blob and relational kinds for Python (docs/DESIGN-BINDINGS.md). Calls block."""

import json
from contextlib import contextmanager, suppress

from . import _persistant as _native
from ._record import decode_record, encode_record
from ._error import PersistAntError

__all__ = [
    "Blob",
    "Kv",
    "PersistAntError",
    "Rel",
    "Tx",
    "decode_record",
    "encode_record",
    "open_blob",
    "open_kv",
    "open_rel",
]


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


class BlobWriter:
    """A streamed write in progress, from `Blob.write_stream`. Only `finish` (or leaving a `with` block without
    an exception) publishes; `abort`, an exception, or dropping the writer leaves the key as it was. One call at
    a time: a second concurrent call is refused with `invalidArgument`."""

    def __init__(self, native):
        self._native = native

    def write(self, chunk: bytes) -> None:
        with _library_errors():
            self._native.write(chunk)

    def finish(self) -> None:
        with _library_errors():
            self._native.finish()

    def abort(self) -> None:
        with _library_errors():
            self._native.abort()

    def __enter__(self) -> "BlobWriter":
        return self

    def __exit__(self, exc_type, exc, tb) -> bool:
        with _library_errors():
            return self._native.__exit__(exc_type, exc, tb)


class Blob:
    """An open blob store: whole values, ranged reads and streamed writes. Made by `open_blob`."""

    def __init__(self, native):
        self._native = native

    def read(self, key: str) -> bytes | None:
        with _library_errors():
            return self._native.read(key)

    def read_range(self, key: str, offset: int, length: int) -> bytes | None:
        """The bytes `[offset, offset + length)` of `key`, or `None` if it is absent. A range past the end
        returns the bytes that exist. Name `blob.read_range` in `needs`, so a backend that cannot is refused at the open;
        a negative number is refused."""
        with _library_errors():
            return self._native.read_range(key, offset, length)

    def read_range_if(self, key: str, offset: int, length: int, tag: str) -> bytes | None:
        """As `read_range`, but only if the stored value still has `tag` (the `tag` of `stat`); a value replaced
        since raises a `PersistAntError` of kind `changed`. A backend with no version token raises `unsupported`
        (none of the registry's backends has one today). Name `blob.read_range.consistent` in `needs`."""
        with _library_errors():
            return self._native.read_range_if(key, offset, length, tag)

    def write(self, key: str, value: bytes) -> None:
        with _library_errors():
            self._native.write(key, value)

    def write_stream(self, key: str, atomic: bool = False) -> "BlobWriter":
        """Begin writing `key` in chunks. Use it as `with blob.write_stream(key) as w: w.write(chunk)`: leaving
        the block normally publishes the value, leaving it by an exception publishes nothing. Name `blob.write_stream` (and
        `blob.write_stream.atomic` for `atomic`) in `needs`, so that a backend without it is refused at the open."""
        with _library_errors():
            return BlobWriter(self._native.write_stream(key, atomic))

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


class Tx:
    """A transaction, made by `Rel.begin`. One nobody holds is rolled back, at no set time."""

    def __init__(self, native):
        self._native = native

    def execute(self, sql: str, params=()) -> int:
        with _library_errors():
            return self._native.execute(sql, params)

    def query(self, sql: str, params=()) -> list[tuple]:
        with _library_errors():
            return self._native.query(sql, params)

    def erase_on_commit(self) -> None:
        with _library_errors():
            self._native.erase_on_commit()

    def commit(self) -> None:
        with _library_errors():
            self._native.commit()

    def rollback(self) -> None:
        with _library_errors():
            self._native.rollback()


class Rel:
    """An open relational database. Made by `open_rel`. Statements are passed on as written, in the
    dialect named by `dialect`; `params` is a list or tuple of None, bool, int, float, str or bytes."""

    def __init__(self, native):
        self._native = native
        self.dialect: str = native.dialect

    def execute(self, sql: str, params=()) -> int:
        """The number of rows affected."""
        with _library_errors():
            return self._native.execute(sql, params)

    def execute_erased(self, sql: str, params=()) -> int:
        with _library_errors():
            return self._native.execute_erased(sql, params)

    def query(self, sql: str, params=()) -> list[tuple]:
        """One tuple per row, in select order."""
        with _library_errors():
            return self._native.query(sql, params)

    def begin(self, isolation: str) -> Tx:
        """`isolation` is `read_committed`, `repeatable_read` or `serializable`; there is no default."""
        with _library_errors():
            return Tx(self._native.begin(isolation))

    @contextmanager
    def transaction(self, isolation: str):
        """Commits when the block ends and rolls back when it raises."""
        tx = self.begin(isolation)
        try:
            yield tx
        except BaseException:
            # The block's error is the one to report, not a failure to roll back after it.
            with suppress(PersistAntError):
                tx.rollback()
            raise
        tx.commit()


def open_rel(backend: str, *, needs: list[str], durability: str, path=None, url=None, url_env=None) -> Rel:
    """As `open_kv`, for the relational kind. `needs` must name at least one `rel.*` capability."""
    with _library_errors():
        return Rel(_native.open_rel(backend, needs, durability, None if path is None else str(path), url, url_env))


def open_blob(backend: str, *, needs: list[str], durability: str, path=None, url=None, url_env=None) -> Blob:
    """As `open_kv`, for the blob kind. `needs` must name at least one `blob.*` capability."""
    with _library_errors():
        return Blob(_native.open_blob(backend, needs, durability, None if path is None else str(path), url, url_env))


def open_kv(backend: str, *, needs: list[str], durability: str, path=None, url=None, url_env=None) -> Kv:
    """Open `backend`, refusing it when `needs` or `durability` is not met. Neither has a default."""
    with _library_errors():
        return Kv(_native.open_kv(backend, needs, durability, None if path is None else str(path), url, url_env))
