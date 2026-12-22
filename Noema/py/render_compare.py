"""Time alternating release exports and verify every decoded frame with FFmpeg."""

import argparse
import json
import os
import subprocess
import tempfile
from pathlib import Path
from statistics import median
from time import perf_counter

ROOT = Path(__file__).resolve().parents[1]
SAMPLES = ROOT / "skills/noema-pedagogy/examples"


def decoded(movie):
    return subprocess.check_output(
        [
            os.environ.get("FFMPEG", "ffmpeg"),
            "-v",
            "error",
            "-i",
            movie,
            "-map",
            "0:v",
            "-f",
            "hash",
            "-hash",
            "sha256",
            "-",
        ],
        text=True,
    ).strip()


def project_runs(binaries, rounds, cold_only=False):
    manifest = ROOT / "examples/production.noema.json"
    cases = ("cold",) if cold_only else ("cold", "repeat", "edit")
    times = {case: [[], []] for case in cases}
    digests = {}
    for r in range(rounds):
        for i in (r % 2, 1 - r % 2):
            with tempfile.TemporaryDirectory() as tmp:
                edited = json.loads(manifest.read_text())
                edited["chapters"][0]["title"] = "One full rotation"
                changed = Path(tmp) / "changed.noema.json"
                changed.write_bytes(json.dumps(edited).encode())
                for case in times:
                    source = changed if case == "edit" else manifest
                    start = perf_counter()
                    state = json.loads(
                        subprocess.check_output(
                            [binaries[i], "produce", source, "-o", tmp]
                        )
                    )
                    times[case][i].append(perf_counter() - start)
                    if (
                        state["status"] != "done"
                        or state["unverified"]
                        or state["decoded"]["frames"] != 540
                    ):
                        raise ValueError(f"Validation failed in {case}")
                    if (
                        i == 1
                        and state.get("reused_video", 0)
                        != {"cold": 0, "repeat": 4, "edit": 3}[case]
                    ):
                        raise ValueError(f"Unexpected cache behavior in {case}")
                    digest = decoded(state["video"])
                    if digests.setdefault(case, digest) != digest:
                        raise ValueError(f"Decoded frames differ in {case}")
    if not cold_only and (
        digests["cold"] != digests["repeat"] or digests["edit"] == digests["cold"]
    ):
        raise ValueError("Unexpected change or stale title")
    for case, pair in times.items():
        before, after = map(median, pair)
        print(
            json.dumps(
                {
                    "project": case,
                    "seconds": pair,
                    "median_s": [before, after],
                    "speedup": before / after,
                    "decoded": digests[case],
                }
            ),
            flush=True,
        )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("--candidate", type=Path, default=ROOT / "target/release/noema")
    parser.add_argument("--rounds", type=int, default=6)
    parser.add_argument("--width", type=int, default=1280)
    parser.add_argument("--fps", type=int, default=30)
    parser.add_argument("--scene", type=Path, action="append")
    parser.add_argument(
        "--project",
        action="store_true",
        help="Compare cold, repeated and one-chapter edits on the production project",
    )
    parser.add_argument(
        "--cold-project",
        action="store_true",
        help="Render the four-chapter project only in fresh directories",
    )
    args = parser.parse_args()
    if args.rounds < 1:
        parser.error("rounds must be positive")
    binaries = [args.baseline.resolve(), args.candidate.resolve()]
    if args.project or args.cold_project:
        return project_runs(binaries, args.rounds, args.cold_project)
    scenes = args.scene or [
        SAMPLES / f"{name}.noema" for name in ("secant-sweep", "eigenvector-intuition")
    ]
    with tempfile.TemporaryDirectory() as tmp:
        movie = Path(tmp) / "out.mp4"
        for scene in scenes:
            times = [[], []]
            digest = None
            for r in range(args.rounds):
                for i in (r % 2, 1 - r % 2):
                    command = [
                        binaries[i],
                        "export",
                        scene,
                        "--fps",
                        str(args.fps),
                        "--width",
                        str(args.width),
                        "-o",
                        movie,
                    ]
                    start = perf_counter()
                    subprocess.run(command, check=True, stdout=subprocess.DEVNULL)
                    times[i].append(perf_counter() - start)
                    current = decoded(movie)
                    if digest is not None and digest != current:
                        raise ValueError(f"Decoded frames differ for {scene}")
                    digest = current
                    movie.unlink()
            before, after = map(median, times)
            print(
                json.dumps(
                    {
                        "scene": scene.name,
                        "width": args.width,
                        "fps": args.fps,
                        "seconds": times,
                        "median_s": [before, after],
                        "speedup": before / after,
                        "decoded": digest,
                    }
                ),
                flush=True,
            )


if __name__ == "__main__":
    main()
