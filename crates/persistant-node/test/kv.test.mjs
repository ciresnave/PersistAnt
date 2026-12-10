// SPDX-License-Identifier: MIT OR Apache-2.0
import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { openKv, parseJson, stringifyJson, PersistAntError } from "../index.mjs";

const memory = { needs: ["kv.get", "kv.put", "kv.delete"], durability: "volatile" };

test("put, get and delete", async () => {
  const kv = await openKv("memory", memory);
  assert.equal(await kv.get("k"), null);
  await kv.put("k", Buffer.from([0, 255, 1]));
  assert.deepEqual(await kv.get("k"), Buffer.from([0, 255, 1]));
  await kv.delete("k");
  assert.equal(await kv.get("k"), null);
});

test("sqlite keeps a value across two opens", async () => {
  const dir = mkdtempSync(join(tmpdir(), "persistant-node-"));
  const options = { needs: ["kv.get", "kv.put"], durability: "process", path: join(dir, "kv.db") };
  const first = await openKv("sqlite", options);
  await first.put("k", Buffer.from("v"));
  const second = await openKv("sqlite", options);
  assert.deepEqual(await second.get("k"), Buffer.from("v"));
  // Best effort: the pool still holds the file on Windows.
  try {
    rmSync(dir, { recursive: true, force: true });
  } catch {}
});

const refused = (kind) => (e) => e instanceof PersistAntError && e.kind === kind;

test("a need that is not met refuses the open", async () => {
  await assert.rejects(openKv("memory", { ...memory, durability: "process" }), (e) => {
    assert.ok(refused("unmet")(e));
    assert.equal(e.providers[0].durability, "volatile");
    return true;
  });
  await assert.rejects(openKv("memory", { ...memory, needs: ["kv.no_such_thing"] }), (e) => {
    assert.ok(refused("unmet")(e));
    assert.deepEqual(e.providers[0].missing, [{ id: "kv.no_such_thing", state: "unverified" }]);
    return true;
  });
});

test("errors cross as kinds", async () => {
  await assert.rejects(openKv("nope", memory), refused("unknownBackend"));
  await assert.rejects(openKv("memory", { ...memory, path: "x" }), refused("wrongEndpoint"));
  await assert.rejects(openKv("memory", { ...memory, durability: "forever" }), refused("invalidArgument"));
  const kv = await openKv("memory", memory);
  await assert.rejects(kv.put("k", Buffer.from("v"), -1), refused("invalidArgument"));
});

test("needs and durability have no default", async () => {
  await assert.rejects(openKv("memory", { durability: "volatile" }));
  await assert.rejects(openKv("memory", { needs: [] }));
});

test("a 64-bit integer survives the round trip", async () => {
  const stored = '{"kind":"lease","schema":1,"data":{"token":18446744073709551615,"low":-9223372036854775808,"n":7,"f":1e300}}';
  const kv = await openKv("memory", memory);
  await kv.put("r", Buffer.from(stored));
  const record = parseJson(await kv.get("r"));
  assert.equal(record.data.token, 18446744073709551615n);
  assert.equal(record.data.low, -9223372036854775808n);
  assert.equal(record.data.n, 7);
  assert.equal(record.data.f, 1e300);
  // The control: the plain parser changes the number.
  assert.notEqual(BigInt(JSON.parse(stored).data.token), 18446744073709551615n);
  assert.match(stringifyJson(record).toString(), /"token":18446744073709551615,"low":-9223372036854775808,/);
});
