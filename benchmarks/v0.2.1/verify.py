"""Verify the published numbers using only the standard library."""

import csv
import json
from pathlib import Path
from statistics import median

base = Path(__file__).resolve().parent
audit = base / "audit"


def rows(path):
    with path.open(encoding="utf-8-sig") as f:
        return list(csv.DictReader(f))


tokens = rows(audit / "tokens.csv")
for run in tokens:
    events = rows(audit / (run["run"] + "-events.csv"))
    assert len(events) == int(run["events"])
    for key in (
        "input_tokens",
        "cached_input_tokens",
        "output_tokens",
        "total_tokens",
        "reasoning_output_tokens",
    ):
        assert sum(int(e[key]) for e in events) == int(run[key])
    for e in events:
        assert int(e["input_tokens"]) + int(e["output_tokens"]) == int(
            e["total_tokens"]
        )
    print(
        run["run"], run["output_tokens"], "output tokens,", run["elapsed_s"], "seconds"
    )
for k in ("output_tokens", "uncached_input_tokens", "elapsed_s"):
    for other in tokens[:2]:
        print(
            k,
            "reduction vs",
            other["run"],
            f"{1 - float(tokens[2][k]) / float(other[k]):.2%}",
        )
chapters = rows(audit / "chapters.csv")
for r in rows(audit / "film.csv"):
    assert abs(sum(float(c[r["run"]]) for c in chapters) - float(r["seconds"])) < 1e-6
    print(r["run"], r["seconds"], "export seconds")
runs = {r["name"]: r for r in rows(base / "performance.csv")}
for r in chapters:
    name = "master" + r["chapter"]
    assert float(r["Noema-021"]) == float(runs[name]["wall_s"])
for key in ("master", "repeat"):
    assert sum(int(r["frames"]) for n, r in runs.items() if n.startswith(key)) == 19800
for name, r in runs.items():
    if not r.get("frames"):
        continue
    meta = json.loads((base / "data" / (name + ".json")).read_text())
    assert meta["exit"] == 0 and meta["wall"] == float(r["wall_s"])
    assert sorted(
        int(x["frame"]) for x in rows(base / "data" / (name + ".csv"))
    ) == list(range(int(r["frames"])))
stress = rows(audit / "stress.csv")
assert len(stress) == 26
for s in stress:
    t = [float(runs[s["case"] + "_" + str(i)]["wall_s"]) for i in (1, 2, 3)]
    assert median(t) == float(s["new_s"])
for key in ("old_s", "manim_s"):
    print(
        "Faster than",
        key,
        sum(float(s["new_s"]) < float(s[key]) for s in stress),
        "of",
        len(stress),
    )
clips = rows(base / "data/decode.csv")
assert len(clips) == 81 and all(
    int(x["frames"]) == 300 and x["status"] == "0" for x in clips
)
print("All recorded frame counts and token deltas passed.")
