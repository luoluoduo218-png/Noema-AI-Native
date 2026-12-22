"""Compare inline make arguments and video output on three custom animations."""

import argparse
import json
import subprocess
import tempfile
from pathlib import Path
from statistics import median
from time import perf_counter

from production_bench import ROOT, wire
from render_compare import decoded


def run(binary, project, folder):
    path = folder / "lesson.noema.json"
    path.write_bytes(wire(project))
    start = perf_counter()
    state = json.loads(subprocess.check_output([binary, "produce", path, "-o", folder]))
    elapsed = perf_counter() - start
    if (
        state["status"] != "done"
        or state["unverified"]
        or state["reused"]
        or state.get("reused_video")
        or state["decoded"]["frames"] != state["frames"]
    ):
        raise ValueError(f"Expected verified cold production in {folder}")
    job = Path(state["directory"])
    report = json.loads((job / "report-0.json").read_text())
    return (
        job,
        elapsed,
        (
            report["hash"],
            report["evidence"],
            report["layout"]["checked_times"],
            state["frames"],
            decoded(state["video"]),
        ),
    )


def main():
    import tiktoken

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("--candidate", type=Path, default=ROOT / "target/release/noema")
    parser.add_argument("--rounds", type=int, default=6)
    args = parser.parse_args()
    if args.rounds < 1:
        parser.error("rounds must be positive")
    encoding = tiktoken.get_encoding("o200k_base")

    def count(**arguments):
        return len(encoding.encode_ordinary(wire(arguments).decode()))

    project = json.loads((ROOT / "examples/sketches.noema.json").read_text())
    cases = project.pop("chapters")
    results = []
    for case in cases:
        # Untimed expansion gives the baseline the exact source it must author.
        sketch = dict(project, chapters=[case])
        with tempfile.TemporaryDirectory() as tmp:
            job, _, measured = run(args.candidate, sketch, Path(tmp))
            source = (job / "source-0.noema").read_text()
            # Remove indentation and blank lines. Compile the exact shorter input
            # on the reference binary before counting tokens.
            source = " ".join(
                line.strip() for line in source.splitlines() if line.strip()
            )
            plan = json.loads((job / "plan-0.plan.json").read_text())
            chapter = {"id": case["id"], "source": source, "plan": plan}
        inputs = [
            (args.baseline, dict(project, chapters=[chapter])),
            (args.candidate, sketch),
        ]
        times = [[], []]
        for r in range(args.rounds):
            for i in (r % 2, 1 - r % 2):
                with tempfile.TemporaryDirectory() as tmp:
                    _, elapsed, output = run(*inputs[i], Path(tmp))
                if output != measured:
                    raise ValueError(
                        f"Changed scene, evidence, layout or video in {case['id']}"
                    )
                times[i].append(elapsed)
        before, after = map(median, times)
        results.append(
            {
                "id": case["id"],
                "seconds": times,
                "median_s": [before, after],
                "speedup": before / after,
                "sketch": count(sketch=case["sketch"]),
                "source": count(source=source),
                "source_and_plan": count(source=source, plan=plan),
                "scene_hash": measured[0],
                "checked_times": measured[2],
                "frames": measured[3],
                "decoded": measured[4],
            }
        )
    print(json.dumps({"tokenizer": encoding.name, "cases": results}, indent=2))


if __name__ == "__main__":
    main()
