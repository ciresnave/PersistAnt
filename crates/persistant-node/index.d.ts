// SPDX-License-Identifier: MIT OR Apache-2.0
export type Durability = "volatile" | "process" | "machine";

export interface OpenOptions {
  /** Capability ids that must be on. */
  needs: string[];
  /** The least durability accepted. There is no default. */
  durability: Durability;
  path?: string;
  url?: string;
  urlEnv?: string;
}

export type OpenKvOptions = OpenOptions;

export interface Entry {
  key: string;
  /** Size of the value in bytes. */
  len: number;
  /** The backend's token for this version of the value, if it has one. */
  tag: string | null;
}

export interface Page {
  entries: Entry[];
  /** Pass as `after` for the next page; `null` when the listing is complete. */
  next: string | null;
}

export interface BlobWriter {
  write(chunk: Buffer): Promise<void>;
  finish(): Promise<void>;
  abort(): Promise<void>;
  [Symbol.asyncDispose](): Promise<void>;
}

export interface Blob {
  read(key: string): Promise<Buffer | null>;
  /** The bytes `[offset, offset + length)`, or `null` if the key is absent; a range past the end returns the bytes that exist. Name `blob.read_range` in `needs`, so a backend that cannot is refused at the open. Numbers are converted to BigInt (a negative or non-integer is refused). */
  readRange(key: string, offset: number | bigint, length: number | bigint): Promise<Buffer | null>;
  /** As `readRange`, only if the stored value still has `tag` (the `tag` of `stat`); a value replaced since fails with kind `changed`. A backend with no version token fails with `unsupported` (none of the registry's backends has one today). Name `blob.read_range.consistent` in `needs`. */
  readRangeIf(key: string, offset: number | bigint, length: number | bigint, tag: string): Promise<Buffer | null>;
  write(key: string, value: Buffer): Promise<void>;
  /** Begin writing `key` in chunks. Only `finish()` publishes the value; `abort()`, `await using` disposal, or dropping the writer leaves the key as it was. Name `blob.write_stream` (and `blob.write_stream.atomic` for `atomic`) in `needs`, so a backend without it is refused at the open. One call at a time: a second concurrent call is refused with `invalidArgument`. */
  writeStream(key: string, options?: { atomic?: boolean }): Promise<BlobWriter>;
  delete(key: string): Promise<void>;
  /** `true` if this call created the key; `false` if it was there and nothing changed. */
  createExclusive(key: string, value: Buffer): Promise<boolean>;
  replaceAtomic(key: string, value: Buffer): Promise<void>;
  append(key: string, value: Buffer): Promise<void>;
  stat(key: string): Promise<Entry | null>;
  /** Keys starting with `prefix`, in bytewise order. `limit` defaults to 1000. */
  list(prefix: string, options?: { after?: string; limit?: number }): Promise<Page>;
}

export interface Kv {
  get(key: string): Promise<Buffer | null>;
  put(key: string, value: Buffer, ttlMs?: number): Promise<void>;
  delete(key: string): Promise<void>;
}

export type SqlValue = null | boolean | bigint | number | string | Buffer;
export type Isolation = "readCommitted" | "repeatableRead" | "serializable";

export interface Tx {
  /** The number of rows affected. */
  execute(sql: string, values?: SqlValue[]): Promise<bigint>;
  /** Rows as arrays, in select order. */
  query(sql: string, values?: SqlValue[]): Promise<SqlValue[][]>;
  /** Call before the first statement. */
  eraseOnCommit(): Promise<void>;
  commit(): Promise<void>;
  rollback(): Promise<void>;
}

export interface Rel {
  /** The dialect statements must be written in. */
  dialect: string;
  execute(sql: string, values?: SqlValue[]): Promise<bigint>;
  executeErased(sql: string, values?: SqlValue[]): Promise<bigint>;
  query(sql: string, values?: SqlValue[]): Promise<SqlValue[][]>;
  begin(isolation: Isolation): Promise<Tx>;
  /** Commits when `work` returns and rolls back when it throws. */
  transaction<T>(isolation: Isolation, work: (tx: Tx) => Promise<T>): Promise<T>;
}

export type ErrorKind =
  | "uniqueViolation"
  | "foreignKeyViolation"
  | "checkViolation"
  | "notNullViolation"
  | "serialization"
  | "deadlock"
  | "unavailable"
  | "database"
  | "transactionDone"
  | "unmet"
  | "kindMismatch"
  | "schemaUnsupported"
  | "unknownBackend"
  | "wrongEndpoint"
  | "boundRequired"
  | "serverMismatch"
  | "open"
  | "backend"
  | "unsupported"
  | "changed"
  | "corrupt"
  | "timedOut"
  | "invalidArgument"
  | "panicked"
  | "unknown";

export class PersistAntError extends Error {
  kind: ErrorKind;
  id?: string;
  known?: string[];
  got?: string;
  found?: string;
  afterMs?: number;
  constraint?: string;
  server?: {
    sqlstate: string;
    message: string;
    table: string | null;
    column: string | null;
    detail: string | null;
  };
  providers?: {
    provider: string;
    missing: { id: string; state: "off" | "unverified" }[];
    durability: Durability | "unknown" | null;
  }[];
}

export function openKv(backend: string, options: OpenKvOptions): Promise<Kv>;
/** `needs` must name at least one `blob.*` capability. */
export function openBlob(backend: string, options: OpenOptions): Promise<Blob>;
/** `needs` must name at least one `rel.*` capability. */
export function openRel(backend: string, options: OpenOptions): Promise<Rel>;
export function parseJson(bytes: Uint8Array): unknown;
export function stringifyJson(value: unknown): Buffer;
/** A checked-in schema file, parsed (`persistant::record_schema` writes it). */
export interface RecordSchema {
  "x-persistant": { kind: string; schema: number };
  [key: string]: unknown;
}

export function decodeRecord(
  bytes: Uint8Array,
  schema: RecordSchema,
  upgrades?: Record<number, (data: any) => unknown>,
): unknown;
export function encodeRecord(data: unknown, schema: RecordSchema): Buffer;
