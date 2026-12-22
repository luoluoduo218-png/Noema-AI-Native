"""Check teaching observations and negative controls. Human trials are separate inputs."""
import argparse
import json
import os
from pathlib import Path
import random
import statistics
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
SKILL = ROOT / "skills/noema-pedagogy/examples"
CLI = os.environ.get("NOEMA_CLI", str(ROOT / "noema"))


def run(*args, status=0):
    p = subprocess.run([CLI, *args], text=True, capture_output=True)
    if p.returncode != status:
        raise RuntimeError(f"{args}: {p.returncode} {p.stderr[:500]} {p.stdout[:500]}")
    return json.loads(p.stdout) if p.stdout.startswith("{") else None


def verify(folder):
    rows = []
    for plan in sorted([*SKILL.glob("*.plan.json"), *(ROOT / "examples").glob("*.plan.json")]):
        name = plan.name.removesuffix(".plan.json")
        ir = folder / (name + ".ir.json")
        run("compile", plan.with_name(name + ".noema"), "-o", ir)
        layout = run("check", ir)
        result = run("evidence", ir, "--plan", plan)
        rows.append(dict(lesson=name, scene_hash=result["scene_hash"], fps=result["fps"],
                         goals=len(result["results"]), passed=result["passed"],
                         observations=sum(v["samples"] for v in result["results"]),
                         layout_samples=layout["checked_times"],
                         diagnostics=[v["code"] for v in layout["diagnostics"]]))
    failures = {}
    for name, change in [
        ("secant-sweep", lambda p: p["goals"][1]["condition"].update(kind="distinct")),
        ("saddle", lambda p: p["goals"][1]["condition"].update(value=0.8)),
        ("two-trials", lambda p: p["goals"][1]["condition"].update(axis="y")),
        ("stretch", lambda p: p["goals"][0].update(entity="missing")),
    ]:
        directory = ROOT / "examples" if name == "saddle" else SKILL
        plan = json.loads((directory / (name + ".plan.json")).read_text())
        change(plan)
        path = folder / "control.json"
        path.write_text(json.dumps(plan))
        result = run("evidence", folder / (name + ".ir.json"), "--plan", path, status=2)
        failures[name] = next(g["first_failure"] for g in result["results"] if not g["passed"])
    # A truth-preserving matrix edit must update the multiplier without editing the annotation.
    source = (SKILL / "eigenvector-intuition.noema").read_text()
    for shift in (0, 1):
        test = source.replace('nice_matrix_2x2(tag: "anisotropic_non_sym", pick: 0)',
                              f"[[{4+shift},1],[2,{3+shift}]]").replace("ratio: @l1", "ratio: auto")
        path = folder / "edit.noema"
        path.write_text(test)
        observations = run("evidence", path, "--plan", SKILL / "eigenvector-intuition.plan.json")
        if abs(observations["results"][1]["min"] - 5 - shift) > 1e-8:
            raise ValueError("stale annotation after matrix edit")
    return {"lessons": rows, "negative_controls": failures, "matrix_edit": [5,6]}


def summarize(path):
    if not path:
        return None
    rows = [json.loads(s) for s in path.read_text().splitlines() if s.strip()]
    if not rows:
        raise ValueError("empty study")
    results = {}
    keys = {"author": ["first_pass", "missed_errors", "unrelated_changes",
                       "minutes", "rounds", "tokens"],
            "learner": ["prediction", "transfer", "reason", "preference"]}
    seen = set()
    for row in rows:
        key = (row["study"], row["task"], row["participant"], row["arm"])
        if key in seen or key[-1] not in ("A","B"):
            raise ValueError("duplicate observation or invalid arm")
        seen.add(key)
        for k in keys[key[0]]:
            value = row[k]
            if type(value) not in (int,float) or not 0 <= value < float("inf"):
                raise ValueError(k)
            if k in ("first_pass","prediction","transfer","reason") and value not in (0,1):
                raise ValueError(k)
            if k == "preference" and not 1 <= value <= 5:
                raise ValueError(k)
    for study, metrics in keys.items():
        for arm in ("A","B"):
            group = [r for r in rows if r["study"] == study and r["arm"] == arm]
            if group:
                results[f"{study}/{arm}"] = {"n":len(group), **{
                    k:statistics.mean(r[k] for r in group) for k in metrics}}
    return results


def assign(count, seed):
    """Balanced anonymous codes. Keep the rendering method key away from participants."""
    arms = ["A","B"] * ((count+1)//2)
    random.Random(seed).shuffle(arms)
    return [{"participant":i+1,"arm":a} for i,a in enumerate(arms[:count])]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--ratings",type=Path)
    parser.add_argument("--assign",type=int)
    parser.add_argument("--seed",type=int,default=42)
    args = parser.parse_args()
    if args.assign is not None:
        if args.assign <= 0:
            parser.error("positive participant count required")
        report = assign(args.assign,args.seed)
    else:
        with tempfile.TemporaryDirectory() as tmp:
            report = verify(Path(tmp))
        report["human_studies"] = summarize(args.ratings)
    print(json.dumps(report,indent=2,ensure_ascii=False))
