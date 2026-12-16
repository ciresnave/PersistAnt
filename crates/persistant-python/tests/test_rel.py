# SPDX-License-Identifier: MIT OR Apache-2.0
"""The relational binding. SQLite always runs; the server classes run when their URL is set, and CI's
server jobs set PERSISTANT_REQUIRE_* so that a missing URL fails there instead of skipping."""

import gc
import math
import os
import tempfile
import time
import unittest
from pathlib import Path

from persistant import PersistAntError, open_rel

NEEDS = ["rel.values", "rel.transaction"]

for url_name, require in (
    ("PERSISTANT_TEST_DATABASE_URL", "PERSISTANT_REQUIRE_DATABASE"),
    ("PERSISTANT_TEST_MYSQL_URL", "PERSISTANT_REQUIRE_MYSQL"),
):
    if os.environ.get(require) and not os.environ.get(url_name):
        raise RuntimeError(f"{url_name} is not set")


class Refusals(unittest.TestCase):
    def refused(self, kind, work):
        with self.assertRaises(PersistAntError) as caught:
            work()
        self.assertEqual(caught.exception.kind, kind)
        return caught.exception


class SqliteTest(Refusals):
    def setUp(self):
        directory = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        self.addCleanup(directory.cleanup)
        self.path = Path(directory.name)
        self.rel = open_rel("sqlite", needs=NEEDS, durability="process", path=self.path / "rel.db")
        self.rel.execute("CREATE TABLE t (id INTEGER PRIMARY KEY, v)")

    def ids(self, q):
        return [row[0] for row in q.query("SELECT id FROM t ORDER BY id")]

    def test_each_value_kind_round_trips(self):
        self.assertEqual(self.rel.dialect, "sqlite")
        values = [
            None,
            -(2**63),
            2**63 - 1,
            2**53 + 1,  # through a float this becomes 2**53
            0,
            1.5,
            math.inf,
            "",
            "héllo \U0001f980",
            "a\0b",
            b"",
            bytes([0, 255, 1]),
        ]
        for i, v in enumerate(values):
            self.assertEqual(self.rel.execute("INSERT INTO t (id, v) VALUES ($1, $2)", [i, v]), 1)
        found = [row[0] for row in self.rel.query("SELECT v FROM t ORDER BY id")]
        self.assertEqual(found, values)
        self.assertEqual([type(v) for v in found], [type(v) for v in values])

    def test_a_bool_is_not_an_int_and_a_whole_float_stays_a_float(self):
        (row,) = self.rel.query("SELECT typeof($1), typeof($2), typeof($3), 1", (1.0, 1, True))
        self.assertEqual(row, ("real", "integer", "integer", 1))

    def test_what_has_no_kind_is_refused(self):
        bad = [{}, [1], object(), bytearray(b"x"), "\ud800", 2**63, -(2**63) - 1]
        for v in bad:
            with self.subTest(v=repr(v)):
                self.refused("invalidArgument", lambda: self.rel.query("SELECT $1", [v]))
        for not_a_list in ("x", {1}, None):
            with self.subTest(v=repr(not_a_list)):
                self.refused("invalidArgument", lambda: self.rel.query("SELECT $1", not_a_list))
        self.refused("invalidArgument", lambda: self.rel.begin("snapshot"))

    def test_an_unmet_need_refuses_the_open_and_needs_name_the_kind(self):
        self.refused(
            "unmet",
            lambda: open_rel("sqlite", needs=["rel.array"], durability="process", path=self.path / "n.db"),
        )
        self.refused(
            "invalidArgument",
            lambda: open_rel("sqlite", needs=["kv.get"], durability="process", path=self.path / "k.db"),
        )

    def test_a_constraint_violation_is_its_own_kind(self):
        self.rel.execute("INSERT INTO t (id) VALUES (1)")
        self.refused("uniqueViolation", lambda: self.rel.execute("INSERT INTO t (id) VALUES (1)"))

    def test_commit_keeps_and_rollback_and_a_raise_do_not(self):
        kept = self.rel.begin("serializable")
        kept.execute("INSERT INTO t (id) VALUES (1)")
        kept.commit()
        self.refused("transactionDone", lambda: kept.query("SELECT 1"))
        self.refused("transactionDone", kept.commit)

        undone = self.rel.begin("serializable")
        undone.execute("INSERT INTO t (id) VALUES (2)")
        undone.rollback()

        with self.assertRaisesRegex(RuntimeError, "^no$"):
            with self.rel.transaction("serializable") as tx:
                tx.execute("INSERT INTO t (id) VALUES (3)")
                raise RuntimeError("no")
        with self.rel.transaction("serializable") as tx:
            tx.execute("INSERT INTO t (id) VALUES (4)")
            self.assertEqual(self.ids(tx), [1, 4])
        self.assertEqual(self.ids(self.rel), [1, 4])

    def test_a_transaction_nobody_holds_is_rolled_back(self):
        def abandon():
            self.rel.begin("serializable").execute("INSERT INTO t (id) VALUES (1)")

        abandon()
        gc.collect()
        time.sleep(0.5)  # the owning task rolls back on its own time
        # The write below needs the lock that the rollback frees.
        self.rel.execute("INSERT INTO t (id) VALUES (2)")
        self.assertEqual(self.ids(self.rel), [2])


class ServerTests:
    """Shared by the server classes: `marks` writes placeholders and `values_columns` the table."""

    def setUp(self):
        self.rel = open_rel(self.backend, needs=NEEDS, durability=self.durability, url=os.environ[self.url_name])

    def table(self, name, columns):
        self.rel.execute(f"DROP TABLE IF EXISTS {name}")
        self.rel.execute(f"CREATE TABLE {name} ({columns})")

    def test_each_value_kind_round_trips(self):
        self.assertEqual(self.rel.dialect, self.backend)
        self.table("py_values", self.values_columns)
        rows = [
            (True, -(2**63), 1.5, "", b""),
            (False, 2**53 + 1, -0.25, "héllo \U0001f980", bytes([0, 255, 1])),
            (None, None, None, None, None),
        ]
        insert = f"INSERT INTO py_values VALUES ({self.marks(6)})"
        for i, row in enumerate(rows):
            self.assertEqual(self.rel.execute(insert, [i, *row]), 1)
        found = self.rel.query("SELECT b, i, f, t, y FROM py_values ORDER BY id")
        self.assertEqual(found, rows)
        self.assertEqual([list(map(type, r)) for r in found], [list(map(type, r)) for r in rows])

    def test_a_transaction_commits_and_rolls_back_on_a_raise(self):
        self.table("py_tx", "id bigint PRIMARY KEY")
        tx = self.rel.begin("repeatable_read")
        tx.execute("INSERT INTO py_tx VALUES (1)")
        self.assertEqual(self.rel.query("SELECT id FROM py_tx"), [])
        tx.commit()
        self.refused("transactionDone", tx.commit)
        with self.assertRaisesRegex(RuntimeError, "^no$"):
            with self.rel.transaction("read_committed") as t:
                t.execute("INSERT INTO py_tx VALUES (2)")
                raise RuntimeError("no")
        self.assertEqual(self.rel.query("SELECT id FROM py_tx"), [(1,)])

    def duplicate(self):
        self.table("py_errors", "id bigint PRIMARY KEY")
        self.rel.execute("INSERT INTO py_errors VALUES (1)")
        return self.refused("uniqueViolation", lambda: self.rel.execute("INSERT INTO py_errors VALUES (1)"))


@unittest.skipUnless(os.environ.get("PERSISTANT_TEST_DATABASE_URL"), "no PERSISTANT_TEST_DATABASE_URL")
class PostgresTest(ServerTests, Refusals):
    backend = "postgres"
    durability = "process"
    url_name = "PERSISTANT_TEST_DATABASE_URL"
    values_columns = "id bigint PRIMARY KEY, b boolean, i bigint, f float8, t text, y bytea"

    def marks(self, n):
        return ", ".join(f"${i}" for i in range(1, n + 1))

    def test_a_server_error_carries_what_the_server_said(self):
        e = self.duplicate()
        self.assertEqual(e.constraint, "py_errors_pkey")
        self.assertEqual(e.server["sqlstate"], "23505")
        self.assertEqual(e.server["table"], "py_errors")


@unittest.skipUnless(os.environ.get("PERSISTANT_TEST_MYSQL_URL"), "no PERSISTANT_TEST_MYSQL_URL")
class MysqlTest(ServerTests, Refusals):
    backend = "mariadb" if os.environ.get("PERSISTANT_TEST_MYSQL_FLAVOR") == "mariadb" else "mysql"
    # MySQL and MariaDB both declare `process` (MariaDB: verified by a killed client).
    durability = "process"
    url_name = "PERSISTANT_TEST_MYSQL_URL"
    values_columns = "id bigint PRIMARY KEY, b boolean, i bigint, f double, t varchar(64), y blob"

    def marks(self, n):
        return ", ".join("?" * n)

    def test_a_server_error_carries_what_the_server_said(self):
        e = self.duplicate()
        self.assertEqual(e.server["sqlstate"], "23000")
        self.assertIn("Duplicate entry", e.server["message"])
        # An error the driver does not classify is `backend`.
        e = self.refused("backend", lambda: self.rel.query("SELECT id FROM py_no_such_table"))
        self.assertIn("py_no_such_table", str(e))
