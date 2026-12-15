// SPDX-License-Identifier: MIT OR Apache-2.0
import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { setFlagsFromString } from "node:v8";
import { runInNewContext } from "node:vm";
import { openRel, PersistAntError } from "../index.mjs";

const dirs = [];
after(() => {
  for (const d of dirs) {
    try {
      rmSync(d, { recursive: true, force: true });
    } catch {
      // Windows keeps the file open until the handle is collected.
    }
  }
});

const needs = ["rel.values", "rel.transaction"];

const sqlite = async () => {
  const dir = mkdtempSync(join(tmpdir(), "persistant-node-"));
  dirs.push(dir);
  const rel = await openRel("sqlite", { needs, durability: "process", path: join(dir, "rel.db") });
  await rel.execute("CREATE TABLE t (id INTEGER PRIMARY KEY, v)");
  return rel;
};

const refused = (kind) => (e) => e instanceof PersistAntError && e.kind === kind;
const ids = async (q) => (await q.query("SELECT id FROM t ORDER BY id")).map((r) => r[0]);

test("each value kind round-trips", async () => {
  const rel = await sqlite();
  assert.equal(rel.dialect, "sqlite");
  const values = [
    null,
    -(2n ** 63n),
    2n ** 63n - 1n,
    2n ** 53n + 1n, // through a float this becomes 2^53
    0n,
    1.5,
    Infinity,
    "",
    "héllo \u{1F980}",
    "a\0b",
    Buffer.alloc(0),
    Buffer.from([0, 255, 1]),
  ];
  for (const [i, v] of values.entries()) {
    assert.equal(await rel.execute("INSERT INTO t (id, v) VALUES ($1, $2)", [BigInt(i), v]), 1n);
  }
  const found = await rel.query("SELECT v FROM t ORDER BY id");
  assert.deepStrictEqual(found.map((r) => r[0]), values);
});

test("a whole float stays a float and an integer column is a bigint", async () => {
  const rel = await sqlite();
  const [row] = await rel.query("SELECT typeof($1), typeof($2), 1", [1, 1n]);
  assert.deepStrictEqual(row, ["real", "integer", 1n]);
});

test("what has no kind is refused", async () => {
  const rel = await sqlite();
  const bad = [undefined, {}, [1n], new Date(), new Uint8Array(1), "\uD800", 2n ** 63n, -(2n ** 63n) - 1n];
  for (const v of bad) {
    await assert.rejects(rel.query("SELECT $1", [v]), refused("invalidArgument"), String(v));
  }
  await assert.rejects(rel.query("SELECT $1", new Array(1)), refused("invalidArgument"));
  await assert.rejects(rel.begin("snapshot"), refused("invalidArgument"));
});

test("an unmet need refuses the open, and needs must name the kind", async () => {
  const path = join(tmpdir(), "persistant-node-never.db");
  await assert.rejects(
    openRel("sqlite", { needs: ["rel.array"], durability: "process", path }),
    refused("unmet"),
  );
  const dir = mkdtempSync(join(tmpdir(), "persistant-node-"));
  dirs.push(dir);
  await assert.rejects(
    openRel("sqlite", { needs: ["kv.get"], durability: "process", path: join(dir, "k.db") }),
    refused("invalidArgument"),
  );
});

test("a constraint violation is its own kind", async () => {
  const rel = await sqlite();
  await rel.execute("INSERT INTO t (id) VALUES (1)");
  await assert.rejects(rel.execute("INSERT INTO t (id) VALUES (1)"), refused("uniqueViolation"));
});

test("commit keeps, rollback and a throw do not", async () => {
  const rel = await sqlite();
  const kept = await rel.begin("serializable");
  await kept.execute("INSERT INTO t (id) VALUES (1)");
  await kept.commit();
  await assert.rejects(kept.query("SELECT 1"), refused("transactionDone"));
  await assert.rejects(kept.commit(), refused("transactionDone"));

  const undone = await rel.begin("serializable");
  await undone.execute("INSERT INTO t (id) VALUES (2)");
  await undone.rollback();

  await assert.rejects(
    rel.transaction("serializable", async (tx) => {
      await tx.execute("INSERT INTO t (id) VALUES (3)");
      throw new Error("no");
    }),
    /^Error: no$/,
  );
  const seen = await rel.transaction("serializable", async (tx) => {
    await tx.execute("INSERT INTO t (id) VALUES (4)");
    return ids(tx);
  });
  assert.deepStrictEqual(seen, [1n, 4n]);
  assert.deepStrictEqual(await ids(rel), [1n, 4n]);
});

test("a transaction nobody holds is rolled back", async () => {
  setFlagsFromString("--expose-gc");
  const gc = runInNewContext("gc");
  const rel = await sqlite();
  await (async () => {
    const tx = await rel.begin("serializable");
    await tx.execute("INSERT INTO t (id) VALUES (1)");
  })();
  // The row is uncommitted, so it is not seen; the write below needs the lock the rollback frees.
  for (let i = 0; i < 20; i++) {
    gc();
    await new Promise((r) => setTimeout(r, 50));
  }
  await rel.execute("INSERT INTO t (id) VALUES (2)");
  assert.deepStrictEqual(await ids(rel), [2n]);
});
