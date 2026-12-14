#!/usr/bin/env python3
"""Writes LICENSE and THIRD-PARTY-LICENSES.txt into the directory given as the argument.

The notices cover every crate linked into the macOS binary, with the license files each one
ships. A crate that ships none gets the MIT text, so it must offer MIT.
"""
import json
import pathlib
import shutil
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
TARGETS = ["aarch64-apple-darwin", "x86_64-apple-darwin"]
LICENSE_FILES = ("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE")

MIT = """Permission is hereby granted, free of charge, to any person obtaining a copy of this
software and associated documentation files (the "Software"), to deal in the Software
without restriction, including without limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons
to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or
substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED,
INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR
PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE
FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR
OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
"""


def linked_crates():
    """Third-party packages reachable from quire-app through normal dependencies."""
    found = {}
    for target in TARGETS:
        meta = json.loads(subprocess.check_output(
            ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target],
            cwd=ROOT,
        ))
        packages = {p["id"]: p for p in meta["packages"]}
        nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
        stack = [i for i, p in packages.items() if p["name"] == "quire-app"]
        seen = set()
        while stack:
            i = stack.pop()
            if i in seen:
                continue
            seen.add(i)
            stack += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
        # Quire's own crates have no source: they are covered by LICENSE.
        found.update({i: packages[i] for i in seen if packages[i]["source"]})
    return sorted(found.values(), key=lambda p: (p["name"], p["version"]))


def section(package):
    name, version, license = package["name"], package["version"], package["license"]
    head = f"\n== {name} {version} ({license})\n{package.get('repository') or ''}\n"
    folder = pathlib.Path(package["manifest_path"]).parent
    files = sorted(f for f in folder.iterdir() if f.is_file() and f.name.upper().startswith(LICENSE_FILES))
    if files:
        return head + "".join(f"\n-- {f.name}\n\n{f.read_text(errors='replace').strip()}\n" for f in files)
    if "MIT" not in (license or ""):
        sys.exit(f"{name} {version} ships no license file and does not offer MIT ({license})")
    holders = ", ".join(package["authors"]) or f"the {name} authors"
    return head + f"\nUsed under the MIT license.\n\nCopyright (c) {holders}\n\n{MIT}"


def main():
    out = pathlib.Path(sys.argv[1])
    shutil.copyfile(ROOT / "LICENSE", out / "LICENSE")
    intro = "Quire includes the following third-party crates.\n"
    (out / "THIRD-PARTY-LICENSES.txt").write_text(intro + "".join(section(p) for p in linked_crates()))


if __name__ == "__main__":
    main()
