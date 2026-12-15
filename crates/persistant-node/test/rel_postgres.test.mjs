// SPDX-License-Identifier: MIT OR Apache-2.0
// The relational binding on PostgreSQL. CI's relational job sets PERSISTANT_REQUIRE_DATABASE, so a
// missing URL fails there instead of skipping.
import assert from "node:assert/strict";
import { test } from "node:test";
import { openRel, PersistAntError } from "../index.mjs";

const url = process.env.PERSISTANT_TEST_DATABASE_URL;
if (!url && process.env.PERSISTANT_REQUIRE_DATABASE) throw new Error("PERSISTANT_TEST_DATABASE_URL is not set");
const options = { skip: !url && "no PERSISTANT_TEST_DATABASE_URL", timeout: 60_000 };

const open = () =>
  openRel("postgres", { needs: ["rel.values", "rel.transaction"], durability: "process", url });

const refused = (kind) => (e) => e instanceof PersistAntError && e.kind === kind;

// Each test has a table of its own: the database is shared.
async function table(rel, name, columns) {
  await rel.execute(`DROP TABLE IF EXISTS ${name}`);
  await rel.execute(`CREATE TABLE ${name} (${columns})`);
}

test("each value kind round-trips through a typed column", options, async () => {
  const rel = await open();
  assert.equal(rel.dialect, "postgres");
  await table(rel, "node_values", "id bigint PRIMARY KEY, b boolean, i bigint, f float8, t text, y bytea");
  const rows = [
    [true, -(2n ** 63n), 1.5, "", Buffer.alloc(0)],
    [false, 2n ** 53n + 1n, Infinity, "héllo \u{1F980}", Buffer.from([0, 255, 1])],
    [null, null, null, null, null],
  ];
  for (const [id, row] of rows.entries()) {
    const n = await rel.execute("INSERT INTO node_values VALUES ($1, $2, $3, $4, $5, $6)", [BigInt(id), ...row]);
    assert.equal(n, 1n);
  }
  assert.deepStrictEqual(await rel.query("SELECT b, i, f, t, y FROM node_values ORDER BY id"), rows);
});

test("a server error carries what the server said", options, async () => {
  const rel = await open();
  await table(rel, "node_errors", "id bigint PRIMARY KEY");
  await rel.execute("INSERT INTO node_errors VALUES (1)");
  await assert.rejects(rel.execute("INSERT INTO node_errors VALUES (1)"), (e) => {
    assert.equal(e.kind, "uniqueViolation");
    assert.equal(e.constraint, "node_errors_pkey");
    assert.equal(e.server.sqlstate, "23505");
    assert.equal(e.server.table, "node_errors");
    return true;
  });
  // PostgreSQL text holds no NUL: the server's refusal crosses, nothing is cut short.
  await assert.rejects(rel.query("SELECT $1::text", ["a\0b"]), (e) => e instanceof PersistAntError);
});

test("a transaction commits, and rolls back on a throw", options, async () => {
  const rel = await open();
  await table(rel, "node_tx", "id bigint PRIMARY KEY");
  const tx = await rel.begin("serializable");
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
