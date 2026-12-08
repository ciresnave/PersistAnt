// SPDX-License-Identifier: MIT OR Apache-2.0
// Generated from the schema of record `agent`, version 2. Do not edit.

export interface Peer {
  id: bigint;
  weight: number;
}

export interface Agent {
  balance: bigint;
  fence: bigint;
  history: bigint[];
  last_seen: bigint | null;
  name: string;
  peers: Peer[];
}
