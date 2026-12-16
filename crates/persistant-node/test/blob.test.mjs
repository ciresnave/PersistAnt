// SPDX-License-Identifier: MIT OR Apache-2.0
import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { openBlob, PersistAntError } from "../index.mjs";

const dirs = [];
after(() => dirs.forEach((d) => rmSync(d, { recursive: true, force: true })));

const needs = [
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
];

const fs = () => {
  const dir = mkdtempSync(join(tmpdir(), "persistant-node-"));
  dirs.push(dir);
  return openBlob("fs", { needs, durability: "process", path: join(dir, "files") });
};

const refused = (kind) => (e) => e instanceof PersistAntError && e.kind === kind;

test("read_range: the middle, past the end, absent, and refused offsets", async () => {
  const blob = await fs();
  await blob.write("r", Buffer.from("0123456789"));
  assert.deepEqual(await blob.readRange("r", 3, 4), Buffer.from("3456"));
  assert.deepEqual(await blob.readRange("r", 8, 100), Buffer.from("89"));
  assert.deepEqual(await blob.readRange("r", 50, 5), Buffer.alloc(0));
  assert.deepEqual(await blob.readRange("r", 2n, 0n), Buffer.alloc(0));
  assert.equal(await blob.readRange("absent", 0, 5), null);
  // An offset above 2^53 is carried exactly (a Number would round it): past the end, so empty.
  assert.deepEqual(await blob.readRange("r", 2n ** 53n + 1n, 1), Buffer.alloc(0));
  await assert.rejects(() => blob.readRange("r", -1, 2), refused("invalidArgument"));
  await assert.rejects(() => blob.readRange("r", 0, 2n ** 64n), refused("invalidArgument"));
});

test("a streamed write publishes only when finished", async () => {
  const blob = await fs();
  await blob.write("s", Buffer.from("old"));
  const w = await blob.writeStream("s");
  await w.write(Buffer.from("new "));
  await w.write(Buffer.from("value"));
  assert.deepEqual(await blob.read("s"), Buffer.from("old")); // nothing visible before the finish
  await w.finish();
  assert.deepEqual(await blob.read("s"), Buffer.from("new value"));
  const a = await blob.writeStream("fresh", { atomic: true });
  await a.write(Buffer.alloc(0));
  await a.write(Buffer.from("x"));
  await a.finish();
  assert.deepEqual(await blob.read("fresh"), Buffer.from("x"));
});

test("an abort, a disposal or a drop publishes nothing", async () => {
  const blob = await fs();
  await blob.write("s", Buffer.from("old"));
  const w = await blob.writeStream("s");
  await w.write(Buffer.from("half"));
  await w.abort();
  assert.deepEqual(await blob.read("s"), Buffer.from("old"));
  {
    await using d = await blob.writeStream("s"); // disposal aborts: it never publishes
    await d.write(Buffer.from("half"));
  }
  assert.deepEqual(await blob.read("s"), Buffer.from("old"));
  const dropped = await blob.writeStream("s");
  await dropped.write(Buffer.from("half")); // never finished, never aborted
  assert.deepEqual(await blob.read("s"), Buffer.from("old"));
  assert.deepEqual((await blob.list("")).entries.map((e) => e.key), ["s"]); // no staging file listed
});

test("a finished writer refuses more", async () => {
  const blob = await fs();
  const w = await blob.writeStream("s");
  await w.write(Buffer.from("a"));
  await w.finish();
  await assert.rejects(() => w.write(Buffer.from("b")), refused("invalidArgument"));
  await assert.rejects(() => w.finish(), refused("invalidArgument"));
  await assert.rejects(() => w.abort(), refused("invalidArgument"));
  assert.deepEqual(await blob.read("s"), Buffer.from("a"));
});

test("readRangeIf is refused where there is no version token", async () => {
  // No registry backend has `blob.read_range.consistent` (the matrix says `no` for fs and memory), so the
  // positive and `changed` paths are covered by persistant-blob's own conformance test, not here.
  const blob = await fs();
  await blob.write("r", Buffer.from("0123456789"));
  const entry = await blob.stat("r");
  await assert.rejects(() => blob.readRangeIf("r", 0, 3, entry.tag ?? "none"), refused("unsupported"));
  await assert.rejects(() => blob.readRangeIf("r", -1, 3, "t"), refused("invalidArgument"));
});

test("write, read, stat and delete", async () => {
  const blob = await fs();
  assert.equal(await blob.read("a"), null);
  assert.equal(await blob.stat("a"), null);
  await blob.write("a", Buffer.from([0, 255, 1]));
  assert.deepEqual(await blob.read("a"), Buffer.from([0, 255, 1]));
  const entry = await blob.stat("a");
  assert.equal(entry.key, "a");
  assert.equal(entry.len, 3);
  await blob.delete("a");
  assert.equal(await blob.read("a"), null);
});

test("an exclusive create happens once", async () => {
  const blob = await fs();
  assert.equal(await blob.createExclusive("k", Buffer.from("first")), true);
  assert.equal(await blob.createExclusive("k", Buffer.from("second")), false);
  assert.deepEqual(await blob.read("k"), Buffer.from("first"));
});

test("replace and append", async () => {
  const blob = await fs();
  await blob.append("log", Buffer.from("a"));
  await blob.append("log", Buffer.from("b"));
  assert.deepEqual(await blob.read("log"), Buffer.from("ab"));
  await blob.replaceAtomic("log", Buffer.from("c"));
  assert.deepEqual(await blob.read("log"), Buffer.from("c"));
});

test("a listing pages in key order", async () => {
  const blob = await fs();
  for (const key of ["p/2", "p/1", "p/3", "q/1"]) await blob.write(key, Buffer.from("x"));
  const first = await blob.list("p/", { limit: 2 });
  assert.deepEqual(first.entries.map((e) => e.key), ["p/1", "p/2"]);
  assert.notEqual(first.next, null);
  const rest = await blob.list("p/", { after: first.next, limit: 2 });
  assert.deepEqual(rest.entries.map((e) => e.key), ["p/3"]);
  assert.equal(rest.next, null);
});

test("refusals cross as kinds", async () => {
  await assert.rejects(openBlob("memory", { needs: ["blob.read"], durability: "process" }), refused("unmet"));
  await assert.rejects(openBlob("memory", { needs: ["kv.get"], durability: "volatile" }), refused("invalidArgument"));
  const blob = await fs();
  await assert.rejects(blob.write("kvx/a", Buffer.from("x")), refused("backend"));
});
