"""Compare Noema's production math kernels against SymPy, mpmath, and SciPy."""
import argparse
from itertools import permutations
import json
from pathlib import Path
import hashlib
import platform
import random
import shutil
import subprocess

import mpmath as mp
import scipy
import scipy.linalg
import sympy as sp


ROOT = Path(__file__).resolve().parents[1]
mp.mp.dps = 60


def command(*args, fallback="unavailable"):
    p = subprocess.run(args, cwd=ROOT, text=True, capture_output=True)
    return p.stdout.strip() if p.returncode == 0 else fallback


def cases():
    for i in range(394):
        yield {"op":"catalogue", "index":i}
    rng = random.Random(42)
    for size in (2,3,4):
        for i in range(40):
            a = [[rng.randint(-7,7) for _ in range(size)] for _ in range(size)]
            if i % 2 == 0:
                a = [[a[min(j,k)][max(j,k)] for j in range(size)] for k in range(size)]
            yield {"op":"eigen", "matrix":a}
    for expr in ["x^3-2*x+5", "sin(x)^2", "exp(x)/(1+x^2)", "sqrt(1+x^2)", "ln(1+x^2)", "tan(x/4)"]:
        for x in [-2, -0.5, 0, 0.5, 2]:
            yield {"op":"curve","expression":expr,"x":x}
    for i in range(30):
        yield {"op":"intersection","p":[i,-2],"u":[2,i+1],"q":[-1,2*i],"v":[-1,2]}


def error(query, result, reference_disagreements):
    op = query["op"]
    if op == "catalogue":
        a = sp.Matrix([[int(x) for x in row] for row in result["matrix"]])
        exact = sorted(map(int,a.eigenvals()),reverse=True)
        diffs = [abs(v-w) for v,w in zip(result["eigen"]["values"], exact, strict=True)]
        for direction,root in zip(result["eigen"]["vectors"],exact,strict=True):
            v = mp.matrix(direction)
            diffs.extend(abs(x) for x in (mp.matrix(a.tolist()) * v-root*v))
        return float(max(diffs))
    if op == "eigen":
        actual = [complex(z["re"],z["im"]) for z in result]
        refs = scipy.linalg.eigvals(query["matrix"])
        def match(reference):
            return min(max(abs(a-b)/max(1,abs(b)) for a,b in zip(actual,perm)) for perm in permutations(reference))
        # A second eigensolver with a different precision/algorithm, including multiplicities.
        high = mp.eig(mp.matrix(query['matrix']), left=False, right=False)
        high_error = float(match(list(map(complex,high))))
        scipy_error = float(match(refs))
        if scipy_error > 1e-9:
            # For multiple roots a backward-stable solver can split the roots.
            # Resolve disagreements with the exact characteristic polynomial,
            # retaining the original discrepancy and both errors in the report.
            exact = sp.Matrix(query["matrix"]).charpoly().as_poly().all_roots()
            exact_error = float(match([complex(z.evalf(60)) for z in exact]))
            reference_disagreements.append({"matrix":query["matrix"],"scipy_forward_error":scipy_error,
                                            "mpmath_forward_error":high_error,"exact_forward_error":exact_error,
                                            "exact_roots":[str(z) for z in exact]})
            return max(exact_error, high_error)
        return max(scipy_error, high_error)
    if op == "curve":
        x = sp.Symbol("x")
        expr = sp.sympify(query["expression"].replace("^","**"),locals={"x":x})
        sample = {x:sp.Rational(query["x"])}
        value = expr.evalf(60,subs=sample)
        derivative = expr.diff(x).evalf(60,subs=sample)
        return max(abs(float(value)-result["value"]), abs(float(derivative)-result["slope"]))
    p,u,q,v = [sp.Matrix(query[k]) for k in ("p","u","q","v")]
    ab = sp.Matrix.hstack(u,-v).inv()*(q-p)
    return max(abs(float(a)-b) for a,b in zip(p+u*ab[0],result,strict=True))


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--probe", type=Path, help="existing noema-math-probe binary")
    p.add_argument("--out", type=Path)
    args = p.parse_args()
    cargo = shutil.which("cargo") or str(Path.home()/".cargo/bin/cargo")
    cmd = [args.probe.resolve()] if args.probe else [cargo, "run", "--quiet", "-p", "noema-math", "--bin","noema-math-probe"]
    qs = list(cases())
    raw = subprocess.run(cmd, cwd=ROOT, input="".join(json.dumps(q)+"\n" for q in qs), capture_output=True, text=True)
    if raw.returncode:
        raise SystemExit(raw.stderr)
    metrics, failures, disagreements = {}, [], []
    for q,line in zip(qs,raw.stdout.splitlines(),strict=True):
        r=json.loads(line)
        diff=error(q,r["result"],disagreements) if "result" in r else float("inf")
        op=q["op"]
        rows=metrics.setdefault(op,{"cases":0,"max_error":0.0})
        rows["cases"] += 1
        if diff != float("inf"):
            rows["max_error"]=max(rows["max_error"],diff)
        # Per-case oracle budget for ordinary double precision on small, well-conditioned fixtures.
        if diff>1e-9:
            failures.append({"query":q,"actual":r,"error":diff if diff!=float("inf") else None})
    report = {"harness":"math_differential", "hardware":platform.platform()+" "+platform.machine(),
              "cpu":command("sysctl","-n","machdep.cpu.brand_string") if platform.system()=="Darwin" else platform.processor(),
              "revision":command("git","rev-parse","HEAD"),
              "rustc":command(str(Path(cargo).with_name("rustc")),"-V"),
              "libraries":{"sympy":sp.__version__,"scipy":scipy.__version__,"mpmath":mp.__version__},
              "harness_sha256":hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
              "source_sha256":{str(path.relative_to(ROOT)):hashlib.sha256(path.read_bytes()).hexdigest() for path in sorted((ROOT/"crates/noema-math/src").rglob("*.rs"))},
              "reference_disagreements":disagreements,"comparison_budget":1e-9,"seed":42,"cases":len(qs),"groups":metrics,"failures":failures}
    output=json.dumps(report,indent=2,ensure_ascii=False,allow_nan=False)
    if args.out:
        args.out.parent.mkdir(parents=True,exist_ok=True)
        args.out.write_text(output+"\n")
    print(output)
    raise SystemExit(bool(failures))

if __name__ == "__main__":
    main()
