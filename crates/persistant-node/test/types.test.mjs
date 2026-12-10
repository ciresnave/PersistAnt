// SPDX-License-Identifier: MIT OR Apache-2.0
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { recordTypes } from "../types.mjs";

const fixture = (name) =>
  readFileSync(new URL(`../../../tests/fixtures/records/${name}`, import.meta.url), "utf8").replaceAll("\r\n", "\n");

const record = (properties, rest = {}) => ({
  "x-persistant": { kind: "k", schema: 1 },
  title: "K",
  type: "object",
  properties,
  required: Object.keys(properties),
  ...rest,
});
const u64 = { type: "integer", format: "uint64" };

test("the checked-in types are what the schema file generates", () => {
  assert.equal(recordTypes(JSON.parse(fixture("agent.schema.json"))), fixture("agent.d.ts").replace("// SPDX-License-Identifier: MIT OR Apache-2.0\n", ""));
});

test("optional, nullable, tuple, map, enum and quoted names", () => {
  const out = recordTypes(
    record(
      {
        "a-b": { anyOf: [u64, { type: "null" }] },
        pair: { type: "array", prefixItems: [u64, { type: "string" }] },
        map: { type: "object", additionalProperties: u64 },
        mode: { type: "string", enum: ["on", "off"] },
        list: { type: "array", items: { type: ["string", "null"] } },
        later: { type: "boolean" },
      },
      { required: ["a-b", "pair", "map", "mode", "list"] },
    ),
  );
  for (const line of [
    '"a-b": bigint | null;',
    "pair: [bigint, string];",
    "map: { [key: string]: bigint };",
    'mode: "on" | "off";',
    "list: (string | null)[];",
    "later?: boolean;",
  ]) {
    assert.ok(out.includes(`  ${line}\n`), `${line}\n${out}`);
  }
});

test("what decodeRecord refuses, or this cannot type, is an error", () => {
  const wrapped = { $defs: { W: { type: "object", properties: { n: u64 } } } };
  for (const [field, rest] of [
    [{ anyOf: [u64, { type: "string" }] }],
    [{ oneOf: [{ $ref: "#/$defs/W" }, { type: "string" }] }, wrapped],
    [{ allOf: [{ type: "string" }] }],
    [{ type: "object", patternProperties: { "^\\d+$": u64 } }],
    [{ $ref: "#/$defs/Missing" }],
  ]) {
    assert.throws(() => recordTypes(record({ field }, rest)), /unsupported schema/);
  }
});
