// SPDX-License-Identifier: MIT OR Apache-2.0
import { createRequire } from "node:module";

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
    get: (key) => call(() => kv.get(key)),
    put: (key, value, ttlMs) => call(() => kv.put(key, value, ttlMs)),
    delete: (key) => call(() => kv.delete(key)),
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

/** A value to JSON bytes. A `bigint` is written as a JSON integer. */
export function stringifyJson(value) {
  return Buffer.from(
    JSON.stringify(value, (_key, v) => (typeof v === "bigint" ? JSON.rawJSON(v.toString()) : v)),
  );
}
