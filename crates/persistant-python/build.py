# SPDX-License-Identifier: MIT OR Apache-2.0
"""Build the extension with cargo and put it in the `persistant` package."""

import json
import shutil
import subprocess
import sys
from pathlib import Path

here = Path(__file__).resolve().parent


def cargo(*args):
    return subprocess.run(["cargo", *args], cwd=here, check=True, stdout=subprocess.PIPE, text=True).stdout


cargo("build", "--locked", "-p", "persistant-python")
target = Path(json.loads(cargo("metadata", "--locked", "--no-deps", "--format-version", "1"))["target_directory"])
built, installed = {
    "win32": ("persistant_python.dll", "_persistant.pyd"),
    "darwin": ("libpersistant_python.dylib", "_persistant.abi3.so"),
}.get(sys.platform, ("libpersistant_python.so", "_persistant.abi3.so"))
shutil.copyfile(target / "debug" / built, here / "persistant" / installed)
