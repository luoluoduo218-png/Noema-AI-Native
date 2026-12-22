"""Recompute the historical comparison from the two preserved exports."""

import csv
import datetime as dt
import json
import statistics as s
from pathlib import Path

a = Path("comparison-data")
n = Path("Fourier-Noema")

b = n / "benchmarks/baseline"


def rows(p):
    return list(csv.DictReader(p.read_text(encoding="utf-8-sig").splitlines()))


M = {r["case"]: r for r in rows(a / "stress.csv")}
N = {r["case"]: r for r in rows(n / "reports/benchmarks.csv")}
assert len(M) == len(N) == 26 and M.keys() == N.keys()
baseline = {r["key"]: r for r in rows(a / "performance.csv")}
rat = []
X = []
Y = []
sep = 0
print("case Manim_s Noema_s speedup")
for k in M:
    x = []
    y = []
    for i, t in enumerate(["cold", "warm1", "warm2"], 1):
        u = k + "-" + t
        v = k + "-" + str(i)
        j = baseline[u]
        (p,) = list(b.glob(f"raw-data/{v}-*.json"))
        noema_run = json.loads((p).read_text())
        assert (
            int(j["frames"]) == noema_run["frames"] == 300
            and noema_run["status"] == "ok"
        )
        f = p.with_suffix(".frames")
        assert [
            int(r[0]) for r in list(csv.reader(f.read_text().splitlines()))[1:]
        ] == list(range(300)), f
        assert (n / f"noema/tests/{v}.mp4").stat().st_size == noema_run["bytes"]
        x.append(float(j["total"]))
        y.append(noema_run["elapsed"])
    h = s.median(x)
    g = s.median(y)
    assert h == float(M[k]["median_s"]) and g == float(N[k]["elapsed_median"])
    print(k, round(h, 3), round(g, 3), round(h / g, 2))
    X += x
    Y += y
    rat.append(h / g)
    sep += min(x) > max(y)
print(
    "stress seconds, total ratio, median ratio, wins, separated ranges:",
    sum(X),
    sum(Y),
    sum(X) / sum(Y),
    s.median(rat),
    sum(r > 1 for r in rat),
    sep,
)
for z in [X, Y]:
    print(
        "cases reaching 60 fps:",
        sum(s.median(z[i : i + 3]) <= 5 for i in range(0, 78, 3)),
    )
A = [baseline[f"{i}-full"] for i in range(1, 10)]
B = rows(b / "reports/chapters.csv")
for L, k in [(A, "total"), (B, "elapsed")]:
    print(sum(int(r["frames"]) for r in L), sum(float(r[k]) for r in L))
print([round(float(r["total"]) / float(t["elapsed"]), 2) for r, t in zip(A, B)])
jobs = [
    (dt.datetime.fromisoformat(r["utc"]).timestamp(), float(r["elapsed"]), r["name"])
    for r in rows(b / "reports/performance.csv") + rows(b / "reports/archived.csv")
]
over = [
    (k, w)
    for t, k, d, _ in csv.reader((a / "order.csv").read_text().splitlines())
    for u, e, w in jobs
    if float(t) < u + e and u < float(t) + float(d)
]
print("Manim batch jobs overlapping Noema jobs:", len({k for k, w in over}))
for r in B:
    (p,) = [p for p in b.rglob(Path(r["source"]).name + ".json")]
    assert json.loads((p).read_text())["elapsed"] == float(r["elapsed"])
r = [z for z in rows(a / "performance.csv") if z["key"].endswith("-full")]
for data, key, cpu in [(r, "total", "cpu_pct_mean"), (B, "elapsed", "cpu_mean")]:
    duration = sum(float(z[key]) for z in data)
    print(
        "seconds, fps, weighted CPU %, peak RSS MiB:",
        duration,
        19800 / duration,
        sum(float(z[key]) * float(z[cpu]) for z in data) / duration,
        max(float(z["rss_peak_MiB"]) for z in data),
    )
u = json.loads((a / "tokens.json").read_text())["usage"]
events = rows(Path("benchmarks/v0.2.1/audit/Noema-010-events.csv"))
v = {key: sum(int(e[key]) for e in events) for key in u}
for data in (u, v):
    assert data["input_tokens"] + data["output_tokens"] == data["total_tokens"]
    print(
        "input, cached, output, total:",
        *[
            data[k]
            for k in (
                "input_tokens",
                "cached_input_tokens",
                "output_tokens",
                "total_tokens",
            )
        ],
    )
print("token reduction %:", 100 * (1 - v["total_tokens"] / u["total_tokens"]))
