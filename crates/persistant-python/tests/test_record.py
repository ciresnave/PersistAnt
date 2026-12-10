# SPDX-License-Identifier: MIT OR Apache-2.0
"""The schema file and the stored records are the ones tests/record_schema.rs reads."""

import json
import unittest
from pathlib import Path

from persistant import PersistAntError, decode_record, encode_record

FIXTURES = Path(__file__).resolve().parents[3] / "tests" / "fixtures" / "records"


def fixture(name):
    return (FIXTURES / name).read_bytes()


SCHEMA = json.loads(fixture("agent.schema.json"))


def upgrade_1(data):
    data = dict(data)
    data["fence"] = data.pop("token")
    data["balance"] = 0
    return data


class RecordTest(unittest.TestCase):
    def refused(self, kind, work):
        with self.assertRaises(PersistAntError) as caught:
            work()
        self.assertEqual(caught.exception.kind, kind)

    def test_wide_fields_keep_their_value(self):
        record = decode_record(fixture("agent.v2.json"), SCHEMA)
        self.assertEqual(record["fence"], 2**53 + 1)
        self.assertEqual(record["history"], [7, 2**64 - 1])
        self.assertEqual(record["peers"], [{"id": 1, "weight": 2}])
        self.assertIsNone(record["last_seen"])

    def test_an_old_record_upgrades_to_the_same_data(self):
        self.assertEqual(
            decode_record(fixture("agent.v1.json"), SCHEMA, {1: upgrade_1}),
            decode_record(fixture("agent.v2.json"), SCHEMA),
        )

    def test_what_is_written_is_read_back(self):
        record = decode_record(fixture("agent.v2.json"), SCHEMA)
        data = encode_record(record, SCHEMA)
        self.assertIn(b'"fence":9007199254740993,', data)
        self.assertEqual(decode_record(data, SCHEMA), record)

    def test_a_record_that_does_not_fit_is_refused(self):
        def envelope(kind, version, data={}):
            return json.dumps({"kind": kind, "schema": version, "data": data}).encode()

        self.refused("corrupt", lambda: decode_record(b"{", SCHEMA))
        self.refused("kindMismatch", lambda: decode_record(envelope("other", 2), SCHEMA))
        self.refused("schemaUnsupported", lambda: decode_record(envelope("agent", 3), SCHEMA))
        self.refused("schemaUnsupported", lambda: decode_record(fixture("agent.v1.json"), SCHEMA))
        self.refused("corrupt", lambda: decode_record(envelope("agent", 2, {"fence": 1.5}), SCHEMA))
        self.refused("corrupt", lambda: decode_record(envelope("agent", 2, {"fence": True}), SCHEMA))
        record = decode_record(fixture("agent.v2.json"), SCHEMA)
        self.refused("invalidArgument", lambda: encode_record({**record, "fence": -1}, SCHEMA))
        self.refused("invalidArgument", lambda: encode_record({**record, "fence": 2**64}, SCHEMA))

    def test_a_type_that_holds_itself_is_followed(self):
        tree = {
            "x-persistant": {"kind": "t", "schema": 1},
            "properties": {
                "n": {"type": "integer", "format": "uint64"},
                "next": {"anyOf": [{"$ref": "#"}, {"type": "null"}]},
            },
        }
        data = b'{"kind":"t","schema":1,"data":{"n":1,"next":{"n":-2,"next":null}}}'
        self.refused("corrupt", lambda: decode_record(data, tree))

    def test_a_wide_field_inside_a_union_is_refused_not_guessed(self):
        union = {
            "x-persistant": {"kind": "u", "schema": 1},
            "oneOf": [{"properties": {"a": {"type": "integer", "format": "uint64"}}}, {"type": "string"}],
        }
        self.refused("unsupported", lambda: decode_record(b'{"kind":"u","schema":1,"data":{"a":1}}', union))


if __name__ == "__main__":
    unittest.main()
