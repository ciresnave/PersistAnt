#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Go and .NET callers of persistant-c: each loads the built library and checks `persistant_abi_version()` against
`PERSISTANT_ABI_VERSION` in `crates/persistant-c/include/persistant.h` (DESIGN-BINDINGS 7.2).

    python scripts/wrapper-check/run.py <path to persistant_c.dll> [--toolchains DIR]

Build the library first (`cargo build -p persistant-c`). The toolchains are per-user, in DIR when it exists (a CI runner has them on PATH) (default
`$PERSISTANT_TOOLCHAINS`, else `C:/Projects/PersistAnt-toolchains`): `go-extract/go/bin` and `dotnet`. PATH is set here
only; nothing system-wide is touched. A missing tool FAILS the check, it is never skipped. Controls: a wrong
expected version, and a wrong expected row id, must make each caller fail, or the check says nothing. Standard library only; Windows (the Go caller
uses syscall.NewLazyDLL, so it needs no C compiler).
"""
import os
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
HEADER = os.path.join(ROOT, "crates", "persistant-c", "include", "persistant.h")


def header_version():
    m = re.search(r"^#define\s+PERSISTANT_ABI_VERSION\s+(\d+)", open(HEADER, encoding="utf-8").read(), re.M)
    if not m:
        sys.exit("no PERSISTANT_ABI_VERSION in the header")
    return int(m.group(1))


def run(cmd, cwd, env):
    # CreateProcess looks the program up on this process's PATH, not env's: resolve it on env's PATH.
    exe = shutil.which(cmd[0], path=env["PATH"])
    if exe is None:
        print(f"{cmd[0]}: not found on PATH", file=sys.stderr)
        return 127
    cmd = [exe] + cmd[1:]
    p = subprocess.run(cmd, cwd=cwd, env=env, capture_output=True, text=True)
    sys.stdout.write(p.stdout)
    sys.stderr.write(p.stderr)
    return p.returncode


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    tc = os.environ.get("PERSISTANT_TOOLCHAINS", "C:/Projects/PersistAnt-toolchains")
    if "--toolchains" in sys.argv:
        tc = sys.argv[sys.argv.index("--toolchains") + 1]
        args = [a for a in args if a != tc]
    if len(args) != 1:
        sys.exit(__doc__)
    dll = os.path.abspath(args[0])
    if not os.path.isfile(dll):
        sys.exit(f"{dll}: not a file (cargo build -p persistant-c first)")
    env = dict(os.environ)
    gobin = os.path.join(tc, "go-extract", "go", "bin")
    # Per-user toolchains, when they exist, come first; on a CI runner Go and .NET are already on PATH.
    local = [d for d in (gobin, os.path.join(tc, "dotnet")) if os.path.isdir(d)]
    env["PATH"] = os.pathsep.join(local + [env["PATH"]])
    env["DOTNET_CLI_TELEMETRY_OPTOUT"] = "1"
    env["DOTNET_NOLOGO"] = "1"
    if os.path.isdir(os.path.join(tc, "dotnet")):
        env["DOTNET_ROOT"] = os.path.join(tc, "dotnet")
    env["GOFLAGS"] = "-mod=mod"
    env["CGO_ENABLED"] = "0"
    want = header_version()
    print(f"header ABI version {want}; library {dll}")
    failed = []
    for tool, ver in (("go", ["go", "version"]), ("dotnet", ["dotnet", "--version"])):
        if run(ver, ROOT, env) != 0:
            failed.append(f"{tool}: not runnable (install it per-user in {tc})")
    if failed:
        sys.exit("FAIL: " + "; ".join(failed))
    callers = (
        ("go", ["go", "run", ".", dll], os.path.join(ROOT, "scripts", "wrapper-check", "go")),
        ("dotnet", ["dotnet", "run", "--", dll], os.path.join(ROOT, "scripts", "wrapper-check", "dotnet")),
    )
    for name, cmd, cwd in callers:
        if run(cmd + [str(want)], cwd, env) != 0:
            failed.append(f"{name}: the library did not report ABI version {want}")
        # Control: a wrong expectation must fail.
        if run(cmd + [str(want + 1)], cwd, env) == 0:
            failed.append(f"{name}: control failed, a wrong expected version was accepted")
    # The relational calls (open, dialect, execute with parameters, query, rows) on a new SQLite file: each caller
    # inserts id 42 and a text with a non-ASCII letter, reads them back, and must find the id it was told to expect.
    # Control: told to expect 43, each must fail.
    with tempfile.TemporaryDirectory() as tmp:
        n = 0
        for name, cmd, cwd in callers:
            tail = {"go": ["go", "run", ".", "rel"], "dotnet": ["dotnet", "run", "--", "rel"]}[name]
            for expect, must_pass in (("42", True), ("43", False)):
                n += 1
                db = os.path.join(tmp, f"rel{n}.db")
                code = run(tail + [dll, db, expect], cwd, env)
                if must_pass and code != 0:
                    failed.append(f"{name} rel: the relational calls did not read id {expect}")
                if not must_pass and code == 0:
                    failed.append(f"{name} rel: control failed, a wrong expected id was accepted")
    if failed:
        sys.exit("FAIL: " + "; ".join(failed))
    print("wrapper-check: ok (go and dotnet both read the header's ABI version and the relational calls on SQLite; both refused a wrong expectation)")


if __name__ == "__main__":
    main()
