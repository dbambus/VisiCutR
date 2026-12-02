#!/usr/bin/env python3
"""Write the licences of all crates linked into VisiCutR for one target.

Lists every crate of the normal dependency graph (no build or dev
dependencies) with version, licence and source, followed by the licence
texts shipped in the crates; identical texts appear once with all crates
that use them. Needs the crate sources (they are there after a build).

Usage: third-party-licenses.py TARGET OUTPUT
"""
import hashlib
import json
import subprocess
import sys
from pathlib import Path

LICENSE_FILES = ("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE", "COPYRIGHT")


def linked_packages(metadata):
    """Packages reachable from the root through normal dependencies."""
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
    root = metadata["resolve"]["root"]
    seen, stack = set(), [root]
    while stack:
        current = stack.pop()
        if current in seen:
            continue
        seen.add(current)
        for dep in nodes[current]["deps"]:
            if any(kind["kind"] is None for kind in dep["dep_kinds"]):
                stack.append(dep["pkg"])
    seen.discard(root)
    packages = {p["id"]: p for p in metadata["packages"]}
    return sorted((packages[i] for i in seen), key=lambda p: (p["name"], p["version"]))


def license_texts(package):
    folder = Path(package["manifest_path"]).parent
    files = set()
    if package.get("license_file"):
        files.add(folder / package["license_file"])
    for path in folder.iterdir():
        if path.is_file() and path.name.upper().startswith(LICENSE_FILES):
            files.add(path)
    for path in sorted(files):
        if path.is_file():
            yield path.name, path.read_text(encoding="utf-8", errors="replace").strip()


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    target, output = sys.argv[1], Path(sys.argv[2])
    project = Path(__file__).resolve().parent.parent
    metadata = json.loads(subprocess.check_output([
        "cargo", "metadata", "--locked", "--format-version", "1",
        "--filter-platform", target,
    ], cwd=project))
    packages = linked_packages(metadata)
    texts = {}
    lines = [
        "VisiCutR contains the following crates. Their licences follow below.",
        "",
    ]
    for package in packages:
        licence = package.get("license") or "see licence file"
        lines.append(f"{package['name']} {package['version']}: {licence}")
        for name, text in license_texts(package):
            key = hashlib.sha256(text.encode()).hexdigest()
            texts.setdefault(key, (text, []))[1].append(
                f"{package['name']} {package['version']} ({name})")
    for text, users in texts.values():
        lines += ["", "=" * 72, "Used by: " + ", ".join(users), "=" * 72, "", text]
    output.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"{output}: {len(packages)} crates, {len(texts)} licence texts")


if __name__ == "__main__":
    main()
