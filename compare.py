"""Verify the published Fourier production comparison with Python 3.10+."""

import csv
import datetime as dt
import json
from pathlib import Path
from statistics import median

ROOT = Path(__file__).resolve().parent
RUN = ROOT / "benchmarks/v0.3.0-dev.2"
DATA = RUN / "reports"
BASE = ROOT / "comparison-data"


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def rows(path):
    with path.open(encoding="utf-8-sig") as f:
        return list(csv.DictReader(f))


def usage(name, folder):
    counts = read(folder / "tokens.json")
    events = rows(DATA / f"{name}-events.csv")
    assert len(events) == counts["records"]
    u = counts["usage"]
    for key, value in u.items():
        assert sum(int(e[key]) for e in events) == value
    assert u["input_tokens"] + u["output_tokens"] == u["total_tokens"]
    uncached = u["input_tokens"] - u["cached_input_tokens"]
    assert uncached == counts["uncached_input_tokens"]
    start, end = [dt.datetime.fromisoformat(counts[k].replace("Z", "+00:00"))
                  for k in ("start", "end")]
    return [u["output_tokens"], uncached, uncached + u["output_tokens"],
            u["total_tokens"], (end - start).total_seconds()]


def production():
    events = [json.loads(line) for line in (DATA / "runs.jsonl").read_text().splitlines()]
    assert all(r["exit"] == 0 and not r["timeout"] for r in events)
    chapters = {r["case"]: r for r in events if r["case"].isdigit()}
    assert set(chapters) == set("123456789")
    base = {r["key"]: r for r in rows(BASE / "performance.csv")}
    original = [base[f"{i}-full"] for i in range(1, 10)]
    frames = sum(int(r["frames"]) for r in original)
    assert frames == sum(r["frames"] for r in chapters.values()) == 19800
    render = sum(r["wall_s"] for r in chapters.values())
    reference = sum(float(r["total"]) for r in original)
    assert abs(render - read(DATA / "summary.json")["final_chapter_wall_s"]) < 1e-6
    new = usage("noema", DATA) + [render, frames / render]
    old = usage("manim", BASE) + [reference, frames / reference]
    labels = ["Output tokens", "Uncached input", "Uncached input + output",
              "Total tokens", "Production (s)", "Export (s)", "Frames/s"]
    for metric, n, m in zip(labels, new, old):
        change = f"{n/m:.2f}x" if metric == "Frames/s" else f"{1-n/m:.2%} reduction"
        print(f"{metric:25} {n:12,.2f} {m:12,.2f} {change}")
    return events, base


def stress(events, base):
    shared = rows(BASE / "stress.csv")
    recorded = {r["case"]: r for r in rows(DATA / "stress.csv")}
    cases = {row["case"] for row in shared}
    assert len(cases) == len(shared) == 26
    assert set(recorded) == cases | {"E2", "E3"}
    media = read(DATA / "stress-media.json")
    assert len(media) == 84
    for r in media.values():
        assert (r["frames"], r["width"], r["height"], r["seconds"]) == (300, 1920, 1080, 5)
    medians = {}
    for k in recorded:
        trials = [r for r in events if r["case"] == k]
        assert len(trials) == 3 and all(r["callbacks"] == 300 for r in trials)
        medians[k] = median(r["wall_s"] for r in trials)
        assert medians[k] == float(recorded[k]["wall_s_median"])
    times = []
    for row in shared:
        k = row["case"]
        trials = [base[f"{k}-{p}"] for p in ("cold", "warm1", "warm2")]
        assert all(int(r["frames"]) == 300 for r in trials)
        m = median(float(r["total"]) for r in trials)
        assert m == float(row["median_s"])
        times.append((k, medians[k], m))
    return times


def verify_film():
    checks = read(DATA / "math.json")
    assert len(checks) == 33 and all(v["passed"] for v in checks.values())
    lines = (RUN / "logs/frames.sha256").read_text().splitlines()
    hashes = [r.split(",") for r in lines if not r.startswith("#")]
    assert [int(r[2]) for r in hashes] == list(range(19800))
    assert all(a[-1] != b[-1] for a, b in zip(hashes, hashes[1:]))


if __name__ == "__main__":
    verify_film()
    print("Metric                           Noema        Manim")
    times = stress(*production())
    for k, n, m in times:
        print(f"{k:25} {n:12.4f} {m:12.4f} {m/n:.2f}x")
    wins = sum(n < m for _, n, m in times)
    a = sum(n for _, n, _ in times)
    b = sum(m for _, _, m in times)
    print(f"Lower median in {wins}/{len(times)} cases")
    print(f"Sum of medians: {a:.2f} s vs {b:.2f} s ({1-a/b:.2%} reduction)")
