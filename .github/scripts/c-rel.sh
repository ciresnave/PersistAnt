#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# Build the C library and run its relational test (crates/persistant-c/tests/rel.c) on one backend.
# Usage: c-rel.sh <sqlite|postgres|mysql|mariadb> <path or URL>
set -euo pipefail
cargo build --locked -p persistant-c
out="${CARGO_TARGET_DIR:-target}"
cc -std=c11 -Wall -Wextra -Werror -fsanitize=address,undefined -fno-sanitize-recover=all \
  -I crates/persistant-c/include crates/persistant-c/tests/rel.c \
  -L "$out/debug" -lpersistant_c -o "$out/c-rel"
LD_LIBRARY_PATH="$out/debug" "$out/c-rel" "$1" "$2"
