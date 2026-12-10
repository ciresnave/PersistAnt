// SPDX-License-Identifier: MIT OR Apache-2.0
export type Durability = "volatile" | "process" | "machine";

export interface OpenKvOptions {
  /** Capability ids that must be on. */
  needs: string[];
  /** The least durability accepted. There is no default. */
  durability: Durability;
  path?: string;
  url?: string;
  urlEnv?: string;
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
