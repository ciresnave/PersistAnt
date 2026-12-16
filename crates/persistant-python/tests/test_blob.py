# SPDX-License-Identifier: MIT OR Apache-2.0
import tempfile
import unittest
from pathlib import Path

from persistant import PersistAntError, open_blob

NEEDS = [
    "blob.read",
    "blob.write",
    "blob.delete",
    "blob.stat",
    "blob.list",
    "blob.create_exclusive",
    "blob.replace_atomic",
    "blob.append",
    "blob.read_range",
    "blob.write_stream",
    "blob.write_stream.atomic",
]


class BlobTest(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        self.addCleanup(directory.cleanup)
        self.blob = open_blob("fs", needs=NEEDS, durability="process", path=Path(directory.name) / "files")

    def refused(self, kind, work):
        with self.assertRaises(PersistAntError) as caught:
            work()
        self.assertEqual(caught.exception.kind, kind)

    def test_write_read_stat_and_delete(self):
        self.assertIsNone(self.blob.read("a"))
        self.assertIsNone(self.blob.stat("a"))
        self.blob.write("a", bytes([0, 255, 1]))
        self.assertEqual(self.blob.read("a"), bytes([0, 255, 1]))
        entry = self.blob.stat("a")
        self.assertEqual((entry["key"], entry["len"]), ("a", 3))
        self.blob.delete("a")
        self.assertIsNone(self.blob.read("a"))

    def test_read_range(self):
        self.blob.write("r", b"0123456789")
        self.assertEqual(self.blob.read_range("r", 3, 4), b"3456")
        self.assertEqual(self.blob.read_range("r", 8, 100), b"89")  # past the end: what exists
        self.assertEqual(self.blob.read_range("r", 50, 5), b"")
        self.assertEqual(self.blob.read_range("r", 2, 0), b"")
        self.assertIsNone(self.blob.read_range("absent", 0, 5))
        with self.assertRaises(OverflowError):  # a negative offset is refused, not wrapped
            self.blob.read_range("r", -1, 2)

    def test_a_streamed_write_publishes_only_when_finished(self):
        self.blob.write("s", b"old")
        with self.blob.write_stream("s") as w:
            w.write(b"new ")
            w.write(b"value")
            self.assertEqual(self.blob.read("s"), b"old")  # nothing visible before the finish
        self.assertEqual(self.blob.read("s"), b"new value")
        with self.blob.write_stream("fresh", atomic=True) as w:
            w.write(b"")
            w.write(b"x")
        self.assertEqual(self.blob.read("fresh"), b"x")

    def test_an_exception_or_a_drop_publishes_nothing(self):
        self.blob.write("s", b"old")
        with self.assertRaises(RuntimeError):
            with self.blob.write_stream("s") as w:
                w.write(b"half")
                raise RuntimeError("boom")
        self.assertEqual(self.blob.read("s"), b"old")
        w = self.blob.write_stream("s")
        w.write(b"half")
        w.abort()
        self.assertEqual(self.blob.read("s"), b"old")
        w = self.blob.write_stream("s")
        w.write(b"half")
        del w  # dropped: abandoned
        self.assertEqual(self.blob.read("s"), b"old")
        self.assertEqual([e["key"] for e in self.blob.list("")["entries"]], ["s"])  # no staging file listed
        self.assertIsNone(self.blob.read("never"))

    def test_a_finished_writer_refuses_more(self):
        w = self.blob.write_stream("s")
        w.write(b"a")
        w.finish()
        self.refused("invalidArgument", lambda: w.write(b"b"))
        self.refused("invalidArgument", w.finish)
        self.refused("invalidArgument", w.abort)
        self.assertEqual(self.blob.read("s"), b"a")

    def test_read_range_if_is_refused_where_there_is_no_version_token(self):
        # No registry backend has `blob.read_range.consistent` (the matrix says `no` for fs and memory), so the
        # positive and `changed` paths are covered by persistant-blob's own conformance test, not here.
        self.blob.write("r", b"0123456789")
        tag = self.blob.stat("r")["tag"]
        self.refused("unsupported", lambda: self.blob.read_range_if("r", 0, 3, tag or "none"))

    def test_an_exclusive_create_happens_once(self):
        self.assertIs(self.blob.create_exclusive("k", b"first"), True)
        self.assertIs(self.blob.create_exclusive("k", b"second"), False)
        self.assertEqual(self.blob.read("k"), b"first")

    def test_replace_and_append(self):
        self.blob.append("log", b"a")
        self.blob.append("log", b"b")
        self.assertEqual(self.blob.read("log"), b"ab")
        self.blob.replace_atomic("log", b"c")
        self.assertEqual(self.blob.read("log"), b"c")

    def test_a_listing_pages_in_key_order(self):
        for key in ["p/2", "p/1", "p/3", "q/1"]:
            self.blob.write(key, b"x")
        first = self.blob.list("p/", limit=2)
        self.assertEqual([e["key"] for e in first["entries"]], ["p/1", "p/2"])
        self.assertIsNotNone(first["next"])
        rest = self.blob.list("p/", after=first["next"], limit=2)
        self.assertEqual([e["key"] for e in rest["entries"]], ["p/3"])
        self.assertIsNone(rest["next"])

    def test_refusals_cross_as_kinds(self):
        self.refused("unmet", lambda: open_blob("memory", needs=["blob.read"], durability="process"))
        self.refused("invalidArgument", lambda: open_blob("memory", needs=["kv.get"], durability="volatile"))
        self.refused("backend", lambda: self.blob.write("kvx/a", b"x"))


if __name__ == "__main__":
    unittest.main()
