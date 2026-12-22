"""Verify the skill payload, optionally publish this checkout to local Codex."""

import argparse
import hashlib
import re
import shlex
import shutil
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SKILL = ROOT / "skills/noema-pedagogy"
MANIFEST = SKILL / "manifest.yaml"


def payload():
    return sorted(
        p.relative_to(SKILL)
        for p in SKILL.rglob("*")
        if p.is_file()
        and p != MANIFEST
        and not any(
            x.startswith(".") or x == "__pycache__" for x in p.relative_to(SKILL).parts
        )
    )


def manifest(files):
    version = re.search(r'(?m)^  version: "([^"]+)"', (SKILL / "SKILL.md").read_text())[
        1
    ]
    head = MANIFEST.read_text().split("files:\n", 1)[0]
    hashes = {
        p.as_posix(): hashlib.sha256((SKILL / p).read_bytes()).hexdigest()
        for p in files
    }
    digest = hashlib.sha256(
        "".join(f"{p}\t{v}\n" for p, v in sorted(hashes.items())).encode()
    ).hexdigest()
    head = re.sub(r"(?m)^version: .*$", f'version: "{version}"', head)
    head = re.sub(r"(?m)^bundle_sha256: .*$", f'bundle_sha256: "{digest}"', head)
    return (
        head
        + "files:\n"
        + "".join(
            f'  - path: "{p}"\n    sha256: "{v}"\n' for p, v in sorted(hashes.items())
        )
    )


def write(path, data, mode=0o644):
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as temp:
        temp.write(data)
    tmp = Path(temp.name)
    tmp.chmod(mode)
    tmp.replace(path)


def install(files):
    dest = Path.home() / ".codex/skills/noema-pedagogy"
    launcher = Path.home() / ".local/bin/noema"
    if launcher.is_symlink() or (
        launcher.exists() and str(ROOT).encode() not in launcher.read_bytes()
    ):
        raise SystemExit("Existing CLI is not owned by this checkout")
    if dest.is_symlink() or any(p.is_symlink() for p in dest.rglob("*")):
        raise SystemExit("Refusing to overwrite linked skill entries")
    subprocess.run(
        ["cargo", "build", "--locked", "--release", "--bin", "noema"],
        cwd=ROOT,
        check=True,
    )
    binary = ROOT / "target/release/noema"
    if not binary.is_file():
        raise SystemExit("Expected default Cargo target directory")
    wrapper = f"""#!/bin/sh
set -eu
project={shlex.quote(str(ROOT))}
if ! command -v ffmpeg >/dev/null 2>&1 && [ -x "$project/build/bin/ffmpeg" ]; then
    PATH="$project/build/bin:$PATH"
    export PATH
fi
if [ -x "$project/target/release/noema" ]; then
    exec "$project/target/release/noema" "$@"
fi
exec "$project/noema" "$@"
"""
    changes = {
        dest / p: (SKILL / p).read_bytes() for p in files + [Path("manifest.yaml")]
    }
    changes[launcher] = wrapper.encode()
    changes = {
        p: b for p, b in changes.items() if not p.exists() or p.read_bytes() != b
    }
    if not changes:
        print("Local launcher and skill already synchronized")
        return
    (ROOT / "build").mkdir(exist_ok=True)
    backup = Path(tempfile.mkdtemp(prefix="runtime-backup-", dir=ROOT / "build"))
    if launcher.exists():
        shutil.copy2(launcher, backup / "noema")
    if dest.exists():
        shutil.copytree(dest, backup / "noema-pedagogy")
    print("Previous installation saved at", backup)
    for path, data in changes.items():
        write(path, data, 0o755 if path == launcher or path.suffix == ".py" else 0o644)
    print("Updated", len(changes), "files. Reconnect MCP for the new process.")


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument(
        "--refresh",
        action="store_true",
        help="regenerate checked-in integrity manifest",
    )
    p.add_argument(
        "--install",
        action="store_true",
        help="build release and sync the local launcher and skill",
    )
    args = p.parse_args()
    files = payload()
    expected = manifest(files)
    if args.refresh:
        write(MANIFEST, expected.encode())
    if MANIFEST.read_text() != expected:
        raise SystemExit(
            "Skill payload has changed. Review changes before using --refresh"
        )
    print("Verified", len(files), "skill files")
    if args.install:
        install(files)
