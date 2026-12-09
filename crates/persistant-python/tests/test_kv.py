# SPDX-License-Identifier: MIT OR Apache-2.0
import json
import tempfile
import threading
import unittest
from pathlib import Path

from persistant import PersistAntError, open_kv

MEMORY = {"needs": ["kv.get", "kv.put", "kv.delete"], "durability": "volatile"}


class KvTest(unittest.TestCase):
    def refused(self, kind, work):
        with self.assertRaises(PersistAntError) as caught:
            work()
        self.assertEqual(caught.exception.kind, kind)
        return caught.exception

    def test_put_get_and_delete(self):
        kv = open_kv("memory", **MEMORY)
        self.assertIsNone(kv.get("k"))
        kv.put("k", bytes([0, 255, 1]))
        self.assertEqual(kv.get("k"), bytes([0, 255, 1]))
        kv.delete("k")
        self.assertIsNone(kv.get("k"))

    def test_sqlite_keeps_a_value_across_two_opens(self):
        # The pool still holds the file on Windows, so the cleanup is best effort.
        with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as directory:
            options = {"needs": ["kv.get", "kv.put"], "durability": "process", "path": Path(directory) / "kv.db"}
            open_kv("sqlite", **options).put("k", b"v")
            self.assertEqual(open_kv("sqlite", **options).get("k"), b"v")

    def test_a_need_that_is_not_met_refuses_the_open(self):
        e = self.refused("unmet", lambda: open_kv("memory", **{**MEMORY, "durability": "process"}))
        self.assertEqual(e.providers[0]["durability"], "volatile")
        e = self.refused("unmet", lambda: open_kv("memory", **{**MEMORY, "needs": ["kv.no_such_thing"]}))
        self.assertEqual(e.providers[0]["missing"], [{"id": "kv.no_such_thing", "state": "unverified"}])

    def test_errors_cross_as_kinds(self):
        self.refused("unknownBackend", lambda: open_kv("nope", **MEMORY))
        self.refused("wrongEndpoint", lambda: open_kv("memory", **MEMORY, path="x"))
        self.refused("invalidArgument", lambda: open_kv("memory", **{**MEMORY, "durability": "forever"}))
        kv = open_kv("memory", **MEMORY)
        self.refused("invalidArgument", lambda: kv.put("k", b"v", -1))

    def test_needs_and_durability_have_no_default(self):
        with self.assertRaises(TypeError):
            open_kv("memory", durability="volatile")
        with self.assertRaises(TypeError):
            open_kv("memory", needs=[])

    def test_a_64_bit_integer_survives_the_round_trip(self):
        stored = b'{"token":18446744073709551615,"low":-9223372036854775808}'
        kv = open_kv("memory", **MEMORY)
        kv.put("r", stored)
        self.assertEqual(json.loads(kv.get("r")), {"token": 2**64 - 1, "low": -(2**63)})

    def test_threads_share_a_store(self):
        kv = open_kv("memory", **MEMORY)
        threads = [threading.Thread(target=kv.put, args=(str(i), b"v")) for i in range(16)]
        for t in threads:
            t.start()
        for t in threads:
            t.join()
        self.assertEqual([kv.get(str(i)) for i in range(16)], [b"v"] * 16)


if __name__ == "__main__":
    unittest.main()
