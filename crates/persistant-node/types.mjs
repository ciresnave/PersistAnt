// SPDX-License-Identifier: MIT OR Apache-2.0
// TypeScript declarations for a record, from its checked-in schema file and nothing else.
// Usage: node types.mjs <name.schema.json>   (prints the .d.ts)
import { readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";
import { wide } from "./wide.mjs";

// Anything else changes what a value may be, so it is refused rather than typed loosely.
const known = new Set([
  "$defs", "$ref", "$schema", "additionalProperties", "anyOf", "const", "default", "deprecated",
  "description", "enum", "examples", "format", "items", "maxItems", "maxLength", "maximum",
  "minItems", "minLength", "minimum", "oneOf", "pattern", "prefixItems", "properties", "readOnly",
  "required", "title", "type", "uniqueItems", "writeOnly", "x-persistant",
]);

const identifier = /^[A-Za-z_$][A-Za-z0-9_$]*$/;
const refuse = (why) => {
  throw new Error(`unsupported schema: ${why}`);
};
const named = (name) => (identifier.test(name ?? "") ? name : refuse(`not a type name: ${name}`));
const union = (types) => [...new Set(types)].join(" | ");

function type(node, root) {
  if (node === true) return "unknown";
  if (node === false) return "never";
  const bad = Object.keys(node).find((k) => !known.has(k));
  if (bad) refuse(`\`${bad}\``);
  const branches = node.anyOf ?? node.oneOf;
  const shape = ["$ref", "type", "enum", "const", "properties"].filter((k) => k in node);
  if (branches) {
    if (shape.length) refuse(`a union beside \`${shape[0]}\``);
    const types = branches.map((b) => type(b, root));
    // decodeRecord converts 64-bit fields through `Option` only.
    const option = branches.length === 2 && branches.some((b) => b.type === "null");
    if (!option && holdsBigint(branches, root, new Set())) refuse("a 64-bit field inside a union");
    return union(types);
  }
  if (node.$ref) {
    if (shape.length > 1) refuse(`\`$ref\` beside \`${shape[1]}\``);
    if (node.$ref === "#") return named(root.title);
    const name = node.$ref.replace("#/$defs/", "");
    if (!Object.hasOwn(root.$defs ?? {}, name)) refuse(`unresolved \`$ref\`: ${node.$ref}`);
    return named(name);
  }
  if ("const" in node) return JSON.stringify(node.const);
  if (node.enum) return union(node.enum.map((v) => JSON.stringify(v)));
  if (node.type === undefined) {
    if (shape.length || "items" in node || "format" in node) refuse("no `type`");
    return "unknown";
  }
  return union([node.type].flat().map((t) => single(t, node, root)));
}

function single(t, node, root) {
  switch (t) {
    case "null":
    case "string":
    case "boolean":
      return t;
    case "number":
    case "integer":
      return Object.hasOwn(wide, node.format) ? "bigint" : "number";
    case "array": {
      const item = () => type(node.items ?? true, root);
      if (!node.prefixItems) {
        const of = item();
        return of.includes(" | ") ? `(${of})[]` : `${of}[]`;
      }
      if ((node.items ?? false) !== false) refuse("a tuple with further items");
      return `[${node.prefixItems.map((p) => type(p, root)).join(", ")}]`;
    }
    case "object": {
      const extra = node.additionalProperties;
      if (!node.properties) return `{ [key: string]: ${type(extra ?? true, root)} }`;
      if (typeof extra === "object") refuse("named properties beside a map");
      return `{ ${fields(node, root).join(" ")} }`;
    }
    default:
      return refuse(`type \`${t}\``);
  }
}

const fields = (node, root) =>
  Object.entries(node.properties).map(([key, value]) => {
    const name = identifier.test(key) ? key : JSON.stringify(key);
    const optional = node.required?.includes(key) ? "" : "?";
    return `${name}${optional}: ${type(value, root)};`;
  });

function holdsBigint(node, root, seen) {
  if (typeof node !== "object" || node === null) return false;
  if (Object.hasOwn(wide, node.format)) return true;
  if (node.$ref && !seen.has(node.$ref)) {
    seen.add(node.$ref);
    const target = node.$ref === "#" ? root : root.$defs?.[node.$ref.replace("#/$defs/", "")];
    if (holdsBigint(target, root, seen)) return true;
  }
  return Object.values(node).some((v) => holdsBigint(v, root, seen));
}

function declare(name, node, root) {
  if (node.type === "object" && node.properties) {
    type(node, root); // the same checks as an inline object
    return `export interface ${name} {\n${fields(node, root).map((f) => `  ${f}\n`).join("")}}\n`;
  }
  return `export type ${name} = ${type(node, root)};\n`;
}

export function recordTypes(schema) {
  const { kind, schema: version } = schema["x-persistant"];
  const defs = Object.entries(schema.$defs ?? {}).map(([n, d]) => declare(named(n), d, schema));
  const head = `// Generated from the schema of record \`${kind}\`, version ${version}. Do not edit.\n`;
  return [head, ...defs, declare(named(schema.title), schema, schema)].join("\n");
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  process.stdout.write(recordTypes(JSON.parse(readFileSync(process.argv[2], "utf8"))));
}
