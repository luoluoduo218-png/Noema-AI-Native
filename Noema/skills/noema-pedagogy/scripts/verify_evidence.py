"""Run the shipped teaching observations against the installed engine."""
import json
import os
from pathlib import Path
import subprocess

examples = Path(__file__).resolve().parents[1] / "examples"
for plan in sorted(examples.glob("*.plan.json")):
    source = plan.with_name(plan.name.removesuffix(".plan.json") + ".noema")
    output = subprocess.check_output([os.environ.get("NOEMA_CLI", "noema"), "evidence",
                                      source, "--plan", plan], text=True)
    data = json.loads(output)
    if not data["passed"]:
        raise SystemExit(output)
    print(source.name, sum(goal["samples"] for goal in data["results"]))
