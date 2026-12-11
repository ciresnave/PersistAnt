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

export interface Blob {
  read(key: string): Promise<Buffer | null>;
  write(key: string, value: Buffer): Promise<void>;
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

export type ErrorKind =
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
  providers?: {
    provider: string;
    missing: { id: string; state: "off" | "unverified" }[];
    durability: Durability | "unknown" | null;
  }[];
}

export function openKv(backend: string, options: OpenKvOptions): Promise<Kv>;
/** `needs` must name at least one `blob.*` capability. */
export function openBlob(backend: string, options: OpenOptions): Promise<Blob>;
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
