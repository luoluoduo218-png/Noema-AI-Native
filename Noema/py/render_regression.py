"""Compare fresh Noema video projects on two local CLI builds. Requires psutil."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

import psutil


def tree_rss(root):
    try:
        processes = [root, *root.children(recursive=True)]
    except psutil.Error:
        processes = [root]
    size = 0
    for process in processes:
        try:
            size += process.memory_info().rss
        except psutil.NoSuchProcess:
            pass
    return size


def run(binary, manifest):
    # Give each invocation its own parent so that sibling-job cache discovery
    # cannot silently turn a render into a clip copy.
    with tempfile.TemporaryDirectory(prefix="noema-regression-") as folder:
        log = Path(folder) / "output.json"
        peak = 0
        with log.open("wb") as stdout:
            start = time.perf_counter()
            with subprocess.Popen(
                [binary, "produce", manifest, "-o", folder], stdout=stdout
            ) as process:
                root = psutil.Process(process.pid)
                while process.poll() is None:
                    peak = max(peak, tree_rss(root))
                    time.sleep(0.02)
                seconds = time.perf_counter() - start
                if process.returncode:
                    raise RuntimeError(f"produce failed for {manifest} on {binary}")
        job = json.loads(log.read_bytes())
        chapters = job["chapters"]
        if any(c.get("reused") or c.get("reused_video") for c in chapters):
            raise RuntimeError("A cached clip would invalidate the comparison")
        if "video" not in job:
            raise ValueError("Use a production manifest with video enabled")
        digest = subprocess.check_output(
            [
                os.environ.get("FFMPEG", "ffmpeg"),
                "-v", "error", "-xerror", "-i", job["video"], "-map", "0:v:0",
                "-fps_mode", "passthrough", "-pix_fmt", "rgba",
                "-f", "hash", "-hash", "sha256", "-",
            ],
            text=True,
        ).strip()
        return {
            "engine": job["engine"],
            "seconds": seconds,
            "peak_rss_mib": peak / 2**20,
            "frames": job["decoded"]["frames"],
            "fps": job["fps"],
            "pixels": digest,
            "streams": [c.get("stream") for c in chapters],
        }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline", required=True, type=Path)
    parser.add_argument("--candidate", default=Path("target/release/noema"), type=Path)
    parser.add_argument("--repeat", type=int, default=3)
    parser.add_argument("projects", nargs="+", type=Path)
    args = parser.parse_args()
    if args.repeat < 1:
        parser.error("--repeat must be positive")
    builds = [("baseline", args.baseline.resolve()), ("candidate", args.candidate.resolve())]
    mismatch = False
    for manifest in args.projects:
        digest = hashlib.sha256(manifest.read_bytes()).hexdigest()
        for i in range(args.repeat):
            pair = []
            for role, binary in (builds if i % 2 == 0 else builds[::-1]):
                measured = run(binary, manifest.resolve())
                pair.append({
                    "project": str(manifest), "manifest_sha256": digest,
                    "round": i + 1, "role": role, **measured,
                })
            match = all(pair[0][k] == pair[1][k] for k in ("pixels", "frames", "fps"))
            for row in pair:
                print(json.dumps({**row, "matching_pixels": match}), flush=True)
            mismatch |= not match
    return int(mismatch)


if __name__ == "__main__":
    sys.exit(main())
