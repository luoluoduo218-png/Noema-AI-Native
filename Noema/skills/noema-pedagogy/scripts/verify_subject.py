"""Check the shared-scale warning and the same subject's detail view. No dependencies."""
import json
import os
from pathlib import Path
import subprocess
import sys

source = Path(__file__).resolve().parents[1] / "examples/subject-control.noema"
run = subprocess.run([os.environ.get("NOEMA_CLI", "noema"), "review", str(source)],
                     capture_output=True, text=True)
if run.returncode:
    sys.exit(run.stderr or run.stdout)
report = json.loads(run.stdout)
warnings = report["diagnostics"]
if (report["findings"] or len(warnings) != 1 or warnings[0]["code"] != "W_SMALL_SUBJECT"
        or warnings[0]["beat_id"] != "compare" or warnings[0]["metrics"]["subject"] != "pdf"):
    sys.exit(json.dumps(report, ensure_ascii=False))
print(json.dumps({"ok": True, "subject": "pdf",
                  "common_width_fraction": warnings[0]["metrics"]["fraction"],
                  "local_warning": False}))
