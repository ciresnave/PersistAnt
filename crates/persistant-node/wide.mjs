// SPDX-License-Identifier: MIT OR Apache-2.0
// The formats a JSON Schema gives integers that a JavaScript number cannot always hold.
export const wide = {
  uint64: [0n, 2n ** 64n - 1n],
  uint: [0n, 2n ** 64n - 1n],
  int64: [-(2n ** 63n), 2n ** 63n - 1n],
  int: [-(2n ** 63n), 2n ** 63n - 1n],
  uint128: [0n, 2n ** 128n - 1n],
  int128: [-(2n ** 127n), 2n ** 127n - 1n],
};
