// SPDX-License-Identifier: MIT OR Apache-2.0
// The schema file and the stored records are the ones tests/record_schema.rs reads.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { decodeRecord, encodeRecord, parseJson, PersistAntError } from "../index.mjs";

const fixture = (name) => readFileSync(new URL(`../../../tests/fixtures/records/${name}`, import.meta.url));
const schema = JSON.parse(fixture("agent.schema.json"));
const upgrades = { 1: ({ token, ...rest }) => ({ ...rest, fence: token, balance: 0 }) };

test("a marked field is a bigint whatever its value", () => {
  const { data } = parseJson(fixture("agent.v2.json"));
  assert.equal(data.history[0], 7); // the control: without the schema, a small one is a number
  const record = decodeRecord(fixture("agent.v2.json"), schema);
  assert.equal(record.fence, 9007199254740993n); // 2^53 + 1
  assert.equal(record.balance, 0n);
  assert.deepEqual(record.history, [7n, 18446744073709551615n]);
  assert.deepEqual(record.peers, [{ id: 1n, weight: 2 }]);
  assert.equal(record.last_seen, null);
});

test("an old record upgrades to the same data", () => {
  assert.deepEqual(
    decodeRecord(fixture("agent.v1.json"), schema, upgrades),
    decodeRecord(fixture("agent.v2.json"), schema),
  );
});

test("what is written is read back", () => {
  const record = decodeRecord(fixture("agent.v2.json"), schema);
  const bytes = encodeRecord(record, schema);
  assert.match(bytes.toString(), /"fence":9007199254740993\b/);
  assert.deepEqual(decodeRecord(bytes, schema), record);
});

test("a record that does not fit is refused", () => {
  const refused = (kind) => (e) => e instanceof PersistAntError && e.kind === kind;
  const envelope = (kind, version, data = {}) => Buffer.from(JSON.stringify({ kind, schema: version, data }));
  assert.throws(() => decodeRecord(envelope("other", 2), schema), refused("kindMismatch"));
  assert.throws(() => decodeRecord(envelope("agent", 3), schema), refused("schemaUnsupported"));
  assert.throws(() => decodeRecord(fixture("agent.v1.json"), schema), refused("schemaUnsupported"));
  assert.throws(() => decodeRecord(envelope("agent", 2, { fence: 1.5 }), schema), refused("corrupt"));
  const record = decodeRecord(fixture("agent.v2.json"), schema);
  assert.throws(() => encodeRecord({ ...record, fence: 7 }, schema), refused("invalidArgument"));
  assert.throws(() => encodeRecord({ ...record, fence: -1n }, schema), refused("invalidArgument"));
});

test("a type that holds itself is followed", () => {
  const tree = {
    "x-persistant": { kind: "t", schema: 1 },
    properties: { n: { type: "integer", format: "uint64" }, next: { anyOf: [{ $ref: "#" }, { type: "null" }] } },
  };
  const bytes = Buffer.from('{"kind":"t","schema":1,"data":{"n":1,"next":{"n":2,"next":null}}}');
  assert.equal(decodeRecord(bytes, tree).next.n, 2n);
});

test("a 64-bit field inside a union is refused, not guessed", () => {
  const union = {
    "x-persistant": { kind: "u", schema: 1 },
    oneOf: [{ properties: { a: { type: "integer", format: "uint64" } } }, { type: "string" }],
  };
  const bytes = Buffer.from('{"kind":"u","schema":1,"data":{"a":1}}');
  assert.throws(() => decodeRecord(bytes, union), (e) => e.kind === "unsupported");
});
