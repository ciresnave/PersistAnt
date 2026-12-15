// SPDX-License-Identifier: MIT OR Apache-2.0
// The relational binding on MySQL and MariaDB (PERSISTANT_TEST_MYSQL_FLAVOR=mariadb names the second).
// CI's two jobs set PERSISTANT_REQUIRE_MYSQL, so a missing URL fails there instead of skipping.
import assert from "node:assert/strict";
import { test } from "node:test";
import { openRel, PersistAntError } from "../index.mjs";

const url = process.env.PERSISTANT_TEST_MYSQL_URL;
if (!url && process.env.PERSISTANT_REQUIRE_MYSQL) throw new Error("PERSISTANT_TEST_MYSQL_URL is not set");
const flavor = process.env.PERSISTANT_TEST_MYSQL_FLAVOR === "mariadb" ? "mariadb" : "mysql";
const options = { skip: !url && "no PERSISTANT_TEST_MYSQL_URL", timeout: 60_000 };

// `volatile`: MariaDB declares its durability unknown, so a stronger need does not open it.
const open = () => openRel(flavor, { needs: ["rel.values", "rel.transaction"], durability: "volatile", url });

const refused = (kind) => (e) => e instanceof PersistAntError && e.kind === kind;

// Each test has a table of its own: the database is shared.
async function table(rel, name, columns) {
  await rel.execute(`DROP TABLE IF EXISTS ${name}`);
  await rel.execute(`CREATE TABLE ${name} (${columns})`);
}

test("each value kind round-trips through a typed column", options, async () => {
  const rel = await open();
  assert.equal(rel.dialect, flavor);
  await table(rel, "node_values", "id bigint PRIMARY KEY, b boolean, i bigint, f double, t varchar(64), y blob");
  const rows = [
    [true, -(2n ** 63n), 1.5, "", Buffer.alloc(0)],
    [false, 2n ** 53n + 1n, -0.25, "héllo \u{1F980}", Buffer.from([0, 255, 1])],
    [null, null, null, null, null],
  ];
  for (const [id, row] of rows.entries()) {
    const n = await rel.execute("INSERT INTO node_values VALUES (?, ?, ?, ?, ?, ?)", [BigInt(id), ...row]);
    assert.equal(n, 1n);
  }
  // `boolean` is TINYINT(1): the driver reads 0 and 1 as booleans and a larger byte as that integer.
  assert.deepStrictEqual(await rel.query("SELECT b, i, f, t, y FROM node_values ORDER BY id"), rows);
  await rel.execute("UPDATE node_values SET b = ? WHERE id = ?", [2n, 0n]);
  assert.deepStrictEqual(await rel.query("SELECT b FROM node_values WHERE id = 0"), [[2n]]);
});

// This driver fills `sqlstate` and `message` on a constraint error; one it does not classify is `backend`.
test("a server error carries what the server said", options, async () => {
  const rel = await open();
  await table(rel, "node_errors", "id bigint PRIMARY KEY");
  await rel.execute("INSERT INTO node_errors VALUES (1)");
  await assert.rejects(
    rel.execute("INSERT INTO node_errors VALUES (1)"),
    (e) => refused("uniqueViolation")(e) && e.server.sqlstate === "23000" && /Duplicate entry/.test(e.server.message),
  );
  await assert.rejects(
    rel.query("SELECT id FROM node_no_such_table"),
    (e) => refused("backend")(e) && /node_no_such_table/.test(e.message),
  );
});

test("a transaction commits, and rolls back on a throw", options, async () => {
  const rel = await open();
  await table(rel, "node_tx", "id bigint PRIMARY KEY");
  const tx = await rel.begin("repeatableRead");
  await tx.execute("INSERT INTO node_tx VALUES (1)");
  assert.deepStrictEqual(await rel.query("SELECT id FROM node_tx"), []);
  await tx.commit();
  await assert.rejects(tx.commit(), refused("transactionDone"));
  await assert.rejects(
    rel.transaction("readCommitted", async (t) => {
      await t.execute("INSERT INTO node_tx VALUES (2)");
      throw new Error("no");
    }),
    /^Error: no$/,
  );
  assert.deepStrictEqual(await rel.query("SELECT id FROM node_tx"), [[1n]]);
});
