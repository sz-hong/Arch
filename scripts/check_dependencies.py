"""Validate local dependency directions without building native desktop libraries."""
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
metadata = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"], cwd=ROOT
))
allowed = {
    "arch-domain": set(),
    "arch-runtime": {"arch-domain"},
    "arch-adapters": {"arch-runtime"},
    "arch-protocol": set(),
    "arch-ipc": {"arch-protocol"},
    "arch-core": {"arch-ipc", "arch-adapters", "arch-runtime", "arch-protocol"},
    "arch-desktop": {"arch-ipc", "arch-protocol"},
}
errors = []
for package in metadata["packages"]:
    name = package["name"]
    if name not in allowed:
        errors.append(f"unclassified crate: {name}")
        continue
    for dep in package["dependencies"]:
        if dep.get("path") and dep["name"] not in allowed[name]:
            errors.append(f"unexpected local dependency: {name} -> {dep['name']}")
        if name == "arch-domain" and dep["kind"] != "dev":
            errors.append(f"domain must remain standalone: {dep['name']}")
if errors:
    raise SystemExit("\n".join(errors))
print("Workspace dependency directions OK")
