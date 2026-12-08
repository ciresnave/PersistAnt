// SPDX-License-Identifier: MIT OR Apache-2.0
// Build the addon with cargo and put it beside index.mjs as persistant.node.
import { spawnSync } from "node:child_process";
import { copyFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const run = (args) => {
  const r = spawnSync("cargo", args, { cwd: here, encoding: "utf8", stdio: ["ignore", "pipe", "inherit"] });
  if (r.status !== 0) process.exit(r.status ?? 1);
  return r.stdout;
};
run(["build", "--locked", "-p", "persistant-node"]);
const meta = JSON.parse(run(["metadata", "--locked", "--no-deps", "--format-version", "1"]));
const file = { win32: "persistant_node.dll", darwin: "libpersistant_node.dylib" }[process.platform] ?? "libpersistant_node.so";
copyFileSync(join(meta.target_directory, "debug", file), join(here, "persistant.node"));
