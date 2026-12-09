# SPDX-License-Identifier: MIT OR Apache-2.0
"""Records read and written against a checked-in schema file. A Python int holds any 64-bit field."""

import json

from ._error import PersistAntError

# The formats a JSON Schema gives 64-bit and wider integers, with their ranges.
_WIDE = {
    "uint64": (0, 2**64 - 1),
    "uint": (0, 2**64 - 1),
    "int64": (-(2**63), 2**63 - 1),
    "int": (-(2**63), 2**63 - 1),
    "uint128": (0, 2**128 - 1),
    "int128": (-(2**127), 2**127 - 1),
}


def _holds_wide(node):
    if isinstance(node, list):
        return any(_holds_wide(n) for n in node)
    if not isinstance(node, dict):
        return False
    return node.get("format") in _WIDE or "$ref" in node or any(_holds_wide(n) for n in node.values())


def _check(value, node, root, kind):
    """Refuse with `kind` any marked field of `value` that is not an integer in its range."""
    if not isinstance(node, dict) or value is None:
        return
    if "$ref" in node:
        ref = node["$ref"]
        target = root if ref == "#" else root.get("$defs", {}).get(ref.removeprefix("#/$defs/"))
        if target is None:
            raise PersistAntError("unsupported", f"unresolved `$ref`: {ref}")
        return _check(value, target, root, kind)
    if node.get("format") in _WIDE:
        low, high = _WIDE[node["format"]]
        # `bool` is a subclass of `int`.
        if type(value) is not int or not low <= value <= high:
            raise PersistAntError(kind, f"not a {node['format']}: {value!r}")
        return
    union = node.get("anyOf") or node.get("oneOf")
    if union and len(union) == 2 and {"type": "null"} in union:  # Option<T>
        return _check(value, next(b for b in union if b != {"type": "null"}), root, kind)
    if any(_holds_wide(node.get(k)) for k in ("anyOf", "oneOf", "allOf", "patternProperties")):
        raise PersistAntError("unsupported", "a 64-bit field inside a union or a pattern map is not supported")
    if isinstance(value, list):
        prefix = node.get("prefixItems", [])
        for i, item in enumerate(value):
            _check(item, prefix[i] if i < len(prefix) else node.get("items"), root, kind)
    elif isinstance(value, dict):
        properties = node.get("properties", {})
        for key, item in value.items():
            _check(item, properties.get(key, node.get("additionalProperties")), root, kind)


def decode_record(data: bytes, schema: dict, upgrades: dict | None = None):
    """The data of a stored record, read against its schema file (parsed).

    An older record goes through `upgrades[from]`, which returns current data. This checks the
    envelope and the 64-bit fields; it does not validate the rest of the data.
    """
    kind, current = schema["x-persistant"]["kind"], schema["x-persistant"]["schema"]
    try:
        envelope = json.loads(data)
    except ValueError as e:
        raise PersistAntError("corrupt", str(e)) from None
    if not isinstance(envelope, dict) or not isinstance(envelope.get("kind"), str):
        raise PersistAntError("corrupt", "no `kind`")
    if envelope["kind"] != kind:
        raise PersistAntError("kindMismatch", f"expected `{kind}`, found `{envelope['kind']}`")
    found = envelope.get("schema")
    if type(found) is not int or found < 0:
        raise PersistAntError("corrupt", "no `schema`")
    upgrade = (upgrades or {}).get(found)
    if found > current or (found < current and upgrade is None):
        raise PersistAntError("schemaUnsupported", f"`{kind}` schema {found} cannot be read as {current}")
    record = envelope.get("data")
    if found < current:
        record = upgrade(record)
    _check(record, schema, schema, "corrupt")
    return record


def encode_record(record, schema: dict) -> bytes:
    """`record` as the stored envelope its schema file names. Each 64-bit field must be an int in range."""
    kind, version = schema["x-persistant"]["kind"], schema["x-persistant"]["schema"]
    _check(record, schema, schema, "invalidArgument")
    envelope = {"kind": kind, "schema": version, "data": record}
    return json.dumps(envelope, separators=(",", ":"), ensure_ascii=False, allow_nan=False).encode()
