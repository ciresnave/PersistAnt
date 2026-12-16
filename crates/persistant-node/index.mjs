// SPDX-License-Identifier: MIT OR Apache-2.0
import { createRequire } from "node:module";
import { wide } from "./wide.mjs";

const native = createRequire(import.meta.url)("./persistant.node");

/** A failure from the library: `kind` plus that kind's fields. A kind not listed in index.d.ts is `unknown`. */
export class PersistAntError extends Error {
  constructor({ message, ...fields }) {
    super(message);
    this.name = "PersistAntError";
    Object.assign(this, fields);
  }
}

const call = async (work) => {
  try {
    return await work();
  } catch (e) {
    let data;
    try {
      data = JSON.parse(e.message);
    } catch {
      throw e; // not from the library (a wrong argument type, say)
    }
    throw new PersistAntError(data);
  }
};

export async function openKv(backend, { needs, durability, path, url, urlEnv }) {
  const kv = await call(() => native.openKv(backend, needs, durability, path, url, urlEnv));
  return {
    get: (key) => call(() => native.kvGet(kv, key)),
    put: (key, value, ttlMs) => call(() => native.kvPut(kv, key, value, ttlMs)),
    delete: (key) => call(() => native.kvDelete(kv, key)),
  };
}

export async function openBlob(backend, { needs, durability, path, url, urlEnv }) {
  const blob = await call(() => native.openBlob(backend, needs, durability, path, url, urlEnv));
  return {
    read: (key) => call(() => native.blobRead(blob, key)),
    readRange: (key, offset, length) =>
      call(() => native.blobReadRange(blob, key, BigInt(offset), BigInt(length))),
    readRangeIf: (key, offset, length, tag) =>
      call(() => native.blobReadRangeIf(blob, key, BigInt(offset), BigInt(length), tag)),
    write: (key, value) => call(() => native.blobWrite(blob, key, value)),
    writeStream: async (key, { atomic = false } = {}) => {
      const writer = await call(() => native.blobWriteStream(blob, key, atomic));
      let ended = false;
      const end = (work) => {
        ended = true;
        return call(work);
      };
      return {
        write: (chunk) => call(() => native.writerWrite(writer, chunk)),
        // Only `finish` publishes. Disposal aborts: a scope exit is not a safe place to publish.
        finish: () => end(() => native.writerFinish(writer)),
        abort: () => end(() => native.writerAbort(writer)),
        [Symbol.asyncDispose]: async () => {
          if (!ended) await end(() => native.writerAbort(writer));
        },
      };
    },
    delete: (key) => call(() => native.blobDelete(blob, key)),
    createExclusive: (key, value) => call(() => native.blobCreateExclusive(blob, key, value)),
    replaceAtomic: (key, value) => call(() => native.blobReplaceAtomic(blob, key, value)),
    append: (key, value) => call(() => native.blobAppend(blob, key, value)),
    stat: async (key) => {
      const entry = await call(() => native.blobStat(blob, key));
      return entry === null ? null : JSON.parse(entry);
    },
    list: async (prefix, { after, limit = 1000 } = {}) =>
      JSON.parse(await call(() => native.blobList(blob, prefix, after, limit))),
  };
}

// A value is passed on only as a kind the library has (DESIGN-BINDINGS 6): nothing is stringified.
function checked(values) {
  if (!Array.isArray(values)) refuse("invalidArgument", "parameters are an array");
  // `from` visits holes, which are refused as `undefined` is.
  return Array.from(values, (v, i) => {
    const ok =
      v === null ||
      typeof v === "boolean" ||
      typeof v === "bigint" ||
      typeof v === "number" ||
      (typeof v === "string" && v.isWellFormed()) ||
      Buffer.isBuffer(v);
    if (!ok) refuse("invalidArgument", `parameter ${i + 1} is not null, boolean, bigint, number, a well-formed string or a Buffer`);
    return v;
  });
}

const statement = (run, target) => async (sql, values = []) => {
  const params = checked(values);
  return call(() => run(target, sql, params));
};

const wrap = (tx) => ({
  execute: statement(native.txExecute, tx),
  query: statement(native.txQuery, tx),
  eraseOnCommit: () => call(() => native.txEraseOnCommit(tx)),
  commit: () => call(() => native.txCommit(tx)),
  rollback: () => call(() => native.txRollback(tx)),
});

export async function openRel(backend, { needs, durability, path, url, urlEnv }) {
  const rel = await call(() => native.openRel(backend, needs, durability, path, url, urlEnv));
  const begin = async (isolation) => wrap(await call(() => native.relBegin(rel, isolation)));
  return {
    dialect: native.relDialect(rel),
    execute: statement(native.relExecute, rel),
    executeErased: statement(native.relExecuteErased, rel),
    query: statement(native.relQuery, rel),
    begin,
    /** Commits when `work` returns and rolls back when it throws. */
    async transaction(isolation, work) {
      const tx = await begin(isolation);
      let result;
      try {
        result = await work(tx);
      } catch (e) {
        // The caller's error is the one to report, not a failure to roll back after it.
        await tx.rollback().catch(() => {});
        throw e;
      }
      await tx.commit();
      return result;
    },
  };
}

/** JSON bytes to a value. An integer a number cannot hold exactly becomes a `bigint`. */
export function parseJson(bytes) {
  return JSON.parse(Buffer.from(bytes).toString("utf8"), (_key, value, context) =>
    typeof value === "number" && /^-?\d+$/.test(context.source) && !Number.isSafeInteger(value)
      ? BigInt(context.source)
      : value,
  );
}

const refuse = (kind, message) => {
  throw new PersistAntError({ kind, message });
};

const holdsWide = (node) =>
  typeof node === "object" &&
  node !== null &&
  (Object.hasOwn(wide, node.format) || "$ref" in node || Object.values(node).some(holdsWide));

// Replace each marked field of `value` with `leaf(it, format)`, following the schema `node`.
function walk(value, node, root, leaf) {
  if (typeof node !== "object" || node === null || value === null) return value;
  if (node.$ref) {
    const target = node.$ref === "#" ? root : root.$defs?.[node.$ref.replace("#/$defs/", "")];
    if (!target) refuse("unsupported", `unresolved \`$ref\`: ${node.$ref}`);
    return walk(value, target, root, leaf);
  }
  if (Object.hasOwn(wide, node.format)) return leaf(value, node.format);
  const union = node.anyOf ?? node.oneOf;
  if (union?.length === 2 && union.some((b) => b.type === "null")) {
    return walk(value, union.find((b) => b.type !== "null"), root, leaf); // Option<T>
  }
  if ([union, node.allOf, node.patternProperties].some(holdsWide)) {
    refuse("unsupported", "a 64-bit field inside a union or a pattern map is not supported");
  }
  if (Array.isArray(value)) {
    return value.map((v, i) => walk(v, node.prefixItems?.[i] ?? node.items, root, leaf));
  }
  if (typeof value !== "object") return value;
  return Object.fromEntries(
    Object.entries(value).map(([k, v]) => [
      k,
      walk(v, Object.hasOwn(node.properties ?? {}, k) ? node.properties[k] : node.additionalProperties, root, leaf),
    ]),
  );
}

/**
 * The data of a stored record, read against its checked-in schema file (parsed). Each 64-bit field is a
 * `bigint`. An older record goes through `upgrades[from]`, which returns current data. This converts
 * and checks the envelope; it does not validate the rest of the data.
 */
export function decodeRecord(bytes, schema, upgrades = {}) {
  const { kind, schema: current } = schema["x-persistant"];
  let envelope;
  try {
    envelope = parseJson(bytes);
  } catch (e) {
    refuse("corrupt", e.message);
  }
  if (typeof envelope?.kind !== "string") refuse("corrupt", "no `kind`");
  if (envelope.kind !== kind) refuse("kindMismatch", `expected \`${kind}\`, found \`${envelope.kind}\``);
  const found = envelope.schema;
  if (!Number.isInteger(found) || found < 0) refuse("corrupt", "no `schema`");
  if (found > current || (found < current && !upgrades[found])) {
    refuse("schemaUnsupported", `\`${kind}\` schema ${found} cannot be read as ${current}`);
  }
  const data = found < current ? upgrades[found](envelope.data) : envelope.data;
  return walk(data, schema, schema, (v, format) => {
    if (typeof v !== "bigint" && !Number.isSafeInteger(v)) refuse("corrupt", `not a ${format}: ${v}`);
    return BigInt(v);
  });
}

/** `data` as the stored envelope its schema file names. Each 64-bit field must be a `bigint` in range. */
export function encodeRecord(data, schema) {
  const { kind, schema: version } = schema["x-persistant"];
  walk(data, schema, schema, (v, format) => {
    const [min, max] = wide[format];
    if (typeof v !== "bigint" || v < min || v > max) refuse("invalidArgument", `not a bigint ${format}: ${v}`);
    return v;
  });
  return stringifyJson({ kind, schema: version, data });
}

/** A value to JSON bytes. A `bigint` is written as a JSON integer. */
export function stringifyJson(value) {
  return Buffer.from(
    JSON.stringify(value, (_key, v) => (typeof v === "bigint" ? JSON.rawJSON(v.toString()) : v)),
  );
}
