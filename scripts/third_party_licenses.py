#!/usr/bin/env python3
"""Write THIRD-PARTY-LICENSES.txt for the crates and fonts linked into sshedit.

Usage: third_party_licenses.py <output file> <target triple> [<target triple> ...]

Reads the license files that ship inside each crate in the local Cargo registry.
Only the Python standard library is needed.
"""

import json
import subprocess
import sys
from pathlib import Path

PREFIXES = ("license", "licence", "copying", "unlicense", "notice", "copyright")
# Licenses we accept. An "OR" expression passes if one side does.
ALLOWED = {
    "0BSD", "Apache-2.0", "Apache-2.0 WITH LLVM-exception", "BSD-2-Clause", "BSD-3-Clause",
    "BSL-1.0", "CC0-1.0", "ISC", "MIT", "MIT-0", "MPL-2.0", "OFL-1.1", "LicenseRef-UFL-1.0", "Ubuntu-font-1.0",
    "Unicode-3.0", "Unlicense", "Zlib", "bzip2-1.0.6",
}


def linked_packages(target):
    """Packages reachable through normal dependencies (no build or dev dependencies)."""
    out = subprocess.run(
        ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target],
        check=True, capture_output=True, text=True, encoding="utf-8",
    ).stdout
    meta = json.loads(out)
    packages = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    root = meta["resolve"]["root"]
    seen, todo = set(), [root]
    while todo:
        node = todo.pop()
        if node in seen:
            continue
        seen.add(node)
        for dep in nodes[node]["deps"]:
            if any(kind["kind"] is None for kind in dep["dep_kinds"]):
                todo.append(dep["pkg"])
    seen.discard(root)
    return [packages[i] for i in seen]


def allowed(expression):
    expression = expression.strip()
    if expression.startswith("(") and expression.endswith(")") and expression.count("(") == 1:
        expression = expression[1:-1]
    for operator, combine in ((" AND ", all), (" OR ", any)):
        parts, depth, start = [], 0, 0
        for i, char in enumerate(expression):
            depth += (char == "(") - (char == ")")
            if depth == 0 and expression.startswith(operator, i):
                parts.append(expression[start:i])
                start = i + len(operator)
        if parts:
            return combine(allowed(p) for p in parts + [expression[start:]])
    if "/" in expression:
        return any(allowed(p) for p in expression.split("/"))
    return expression in ALLOWED


def license_files(package):
    root = Path(package["manifest_path"]).parent
    files = [p for p in root.iterdir() if p.is_file() and p.name.lower().startswith(PREFIXES)]
    for folder in ("LICENSES", "fonts"):
        if (root / folder).is_dir():
            files += (root / folder).glob("*.txt")
    return sorted(set(files))


def main():
    output, targets = Path(sys.argv[1]), sys.argv[2:]
    if not targets:
        sys.exit(__doc__)
    packages = {}
    for target in targets:
        for package in linked_packages(target):
            packages[(package["name"], package["version"])] = package

    rejected = [f"{n} {v}: {p['license']}" for (n, v), p in packages.items() if not allowed(p["license"] or "")]
    if rejected:
        sys.exit("License not on the allowed list:\n" + "\n".join(sorted(rejected)))

    texts, order, overview = {}, [], []
    for (name, version), package in sorted(packages.items()):
        overview.append(f"{name} {version} ({package['license']}) {package['repository'] or ''}".rstrip())
        for path in license_files(package):
            text = path.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n").strip()
            if text not in texts:
                texts[text] = []
                order.append(text)
            texts[text].append(f"{name} {version}")
    font = Path(__file__).resolve().parent.parent / "assets" / "fonts" / "LICENSE-Inter.txt"
    inter = font.read_text(encoding="utf-8").strip()
    overview.append("Inter font (OFL-1.1) https://github.com/rsms/inter")
    texts.setdefault(inter, []).append("Inter font")
    if inter not in order:
        order.append(inter)

    line = "=" * 78
    parts = ["sshedit includes the following third-party components, all unmodified.\n"
             "The source code of each crate is available at https://crates.io/crates/<name>/<version>.\n", "\n".join(overview)]
    for text in order:
        parts.append(f"{line}\nApplies to: {', '.join(sorted(set(texts[text])))}\n{line}\n\n{text}")
    output.write_text("\n\n".join(parts) + "\n", encoding="utf-8", newline="\n")
    without = [f"{n} {v}" for (n, v), p in sorted(packages.items()) if not license_files(p)]
    print(f"{output}: {len(packages)} crates, {len(order)} license texts")
    if without:
        print("Listed without their own license file:", ", ".join(without))


if __name__ == "__main__":
    main()
