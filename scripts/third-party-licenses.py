#!/usr/bin/env python3
"""Print the licence texts of everything compiled into the release binary.

The binary links ~200 crates and embeds a font and emoji drawings; their
licences (MIT, Apache-2.0, BSD, OFL, ...) ask that their notices travel with
it. This walks `cargo metadata` from waytorch through normal (not build or
dev) dependencies for the release target and prints each crate's licence
files, then the bundled assets' licences.

    scripts/third-party-licenses.py > THIRD-PARTY-LICENSES.txt
"""

import json
import subprocess
import sys
from pathlib import Path

TARGET = "x86_64-unknown-linux-musl"
LICENSE_PREFIXES = ("license", "licence", "copying", "notice", "copyright", "unlicense")
ROOT = Path(__file__).resolve().parent.parent


def main() -> int:
    meta = json.loads(
        subprocess.run(
            ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", TARGET],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout
    )
    packages = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    root = meta["resolve"]["root"]

    # Everything reachable through normal dependencies.
    seen, stack = set(), [root]
    while stack:
        for dep in nodes[stack.pop()]["deps"]:
            if any(k["kind"] is None for k in dep["dep_kinds"]) and dep["pkg"] not in seen:
                seen.add(dep["pkg"])
                stack.append(dep["pkg"])

    out = [
        "Third-party software in the waytorch binary",
        "=" * 43,
        "",
        "waytorch itself is under the MIT licence (see LICENSE). It is built from",
        "the following crates and bundles the following assets, under their own",
        "licences, reproduced below.",
        "",
    ]
    missing = []
    for pkg in sorted((packages[i] for i in seen), key=lambda p: (p["name"], p["version"])):
        crate_dir = Path(pkg["manifest_path"]).parent
        files = sorted(f for f in crate_dir.iterdir() if f.is_file() and f.name.lower().startswith(LICENSE_PREFIXES))
        out += ["", "-" * 78, f"{pkg['name']} {pkg['version']}  ({pkg.get('license') or 'see below'})"]
        if pkg.get("repository"):
            out.append(pkg["repository"])
        out.append("-" * 78)
        if not files:
            missing.append(pkg["name"])
            out.append(f"No licence file ships with this crate; it is published under {pkg.get('license')}.")
        for f in files:
            out += ["", f"== {f.name} ==", "", f.read_text(errors="replace").rstrip()]

    for name, path in [
        ("Adwaita Sans font (embedded)", "assets/AdwaitaSans-LICENSE.txt"),
        ("Noto Emoji drawings (embedded)", "assets/emoji/LICENSE"),
    ]:
        out += ["", "-" * 78, name, "-" * 78, "", (ROOT / path).read_text().rstrip()]

    print("\n".join(out))
    if missing:
        print(f"note: no licence file in: {', '.join(missing)}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
