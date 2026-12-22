"""Short MCP authoring comparison. Counts serialized text, with no model calls."""

import argparse
import hashlib
import json
import re
import subprocess
import tempfile
from pathlib import Path

import tiktoken

from production_bench import ROOT, wire
from render_compare import decoded


def sha(data):
    return hashlib.sha256(data).hexdigest()


def verify(folder, state):
    if state["status"] != "done" or state["unverified"] != 0:
        raise RuntimeError(state)
    job = folder / state["job_id"]
    record = json.loads((job / "state.json").read_bytes())
    checks = []
    for i, chapter in enumerate(record["chapters"]):
        if chapter["verification"]["math"] != "passed":
            raise ValueError(chapter)
        report = json.loads((job / f"report-{i}.json").read_bytes())
        checks.append({
            "chapter": chapter["id"],
            "frames": chapter["frames"],
            "proof": sha((job / f"proof-{i}.png").read_bytes()),
            "verification": sha(wire(report)),
        })
    result = {"checks": checks, "frames": record["frames"]}
    if record.get("video"):
        if record["frames"] != record["decoded"]["frames"]:
            raise ValueError("decoded frame count mismatch")
        result["decoded"] = decoded(record["video"])
    return result


def measure(binary, folder, new, encoding):
    def tokens(value):
        return len(encoding.encode_ordinary(wire(value).decode()))

    def normalized(value):
        text = wire(value).decode().replace(str(folder), "/work/output")
        text = re.sub(r"noema-job-[0-9a-zA-Z]{18}", "noema-job-A0b1C2d3E4f5G6h7I8", text)
        return len(encoding.encode_ordinary(text))

    proc = subprocess.Popen(
        [binary, "mcp", "--root", ROOT, "--output-dir", folder],
        stdin=subprocess.PIPE, stdout=subprocess.PIPE,
    )
    seq = 0
    calls = []
    cases = {}

    def rpc(method, params, notification=False):
        nonlocal seq
        seq += 1
        obj = {"jsonrpc": "2.0", "method": method, "params": params}
        if not notification:
            obj["id"] = seq
        proc.stdin.write(wire(obj) + b"\n")
        proc.stdin.flush()
        if notification:
            return
        reply = json.loads(proc.stdout.readline())
        if "error" in reply or reply["result"].get("isError"):
            raise RuntimeError(reply)
        return reply["result"]

    def tool(name, **args):
        reply = rpc("tools/call", {"name": name, "arguments": args})
        content = reply.get("structuredContent")
        calls.append({
            "tool": name,
            "argument_tokens": tokens(args),
            "result_tokens": tokens(content) if content is not None else tokens(reply["content"]),
            "response_body_tokens": tokens(reply),
            "normalized_arguments": normalized(args),
            "normalized_result": normalized(content),
        })
        return content

    def finish(name, evidence):
        cases[name] = {
            "calls": len(calls), "details": list(calls), "verifications": evidence,
            **{field: sum(row[field] for row in calls) for field in (
                "argument_tokens", "result_tokens", "response_body_tokens",
                "normalized_arguments", "normalized_result"
            )},
        }
        calls.clear()

    def build(project):
        return tool("build", project=project, width=480, fps=12, video=True)

    try:
        rpc("initialize", {
            "protocolVersion": "2025-11-25", "capabilities": {},
            "clientInfo": {"name": "authoring-compare", "version": "1"},
        })
        rpc("notifications/initialized", {}, True)
        tools = rpc("tools/list", {})["tools"]
        schema = {"tools": [t["name"] for t in tools], "tokens": tokens(tools)}
        path = "skills/noema-pedagogy/examples/eigenvector-intuition"
        state = tool("build", path=path + ".noema", **(
            {"plan": True} if new else {"plan_path": path + ".plan.json"}
        ))
        finish("lesson_path", verify(folder, state))

        plot = {"plot": "x^2", "sweep": [0, 2], "seconds": 1, "expect": 4}
        state = build(plot if new else {"sketch": plot})
        finish("curve", verify(folder, state))

        ids = ["one", "two", "three"]
        turns = [1, 5, -3]
        check = {"at": 0.25, "metric": "im", "value": 1, "tolerance": 1e-9}
        chapters = [
            {"id": k, "component": {"kind": "rotation", "turns": t},
             "seconds": 1, "checks": [check]}
            for k, t in zip(ids, turns)
        ]
        if new:
            chapters = [
                {"id": ids[0], "kind": "rotation", "turns": 1,
                 "seconds": 1, "checks": [[0.25, "im", 1, 1e-9]]},
                *[{"id": k, "from": ids[0], "set": {"turns": t}}
                  for k, t in zip(ids[1:], turns[1:])],
            ]
        state = build({"chapters": chapters, "require_evidence": True})
        finish("variants", verify(folder, state))
        job = state["job_id"]
        changes = {k: {"caption": f"Turns = {t}"} for k, t in zip(ids, turns)}
        if new:
            state = tool("patch", job_id=job, changes=changes, video=True)
        else:
            for i, (k, edit) in enumerate(changes.items()):
                state = tool("patch", job_id=job, chapter=k, set=edit, video=i == 2)
                job = state["job_id"]
        finish("batch_edit", verify(folder, state))
        if new:
            check = tool("status", job_id=state["job_id"], chapter="two")["chapter"]
            answer = [check["id"], check["math"], check["checks"], check["frames"]]
        else:
            check = tool("status", job_id=state["job_id"], detail="full")["chapters"][1]
            v = check["verification"]
            answer = [check["id"], v["math"], len(v["checks"]), check["frames"]]
        finish("chapter_read", answer)

        for kind, n in [("surface", 17), ("image", 16)]:
            surface = kind == "surface"
            key = "heights" if surface else "pixels"
            data = {"expr": "x*x-y*y"} if surface else {
                "expr": "(x+y)/2", "x": [0, 1], "y": [0, 1]
            }
            if not new:
                data = []
                for j in range(n):
                    for i in range(n):
                        x, y = i / (n - 1), j / (n - 1)
                        if surface:
                            x, y = 2*x-1, 2*y-1
                            data.append(x*x-y*y)
                        else:
                            data.append((x+y)/2)
            comp = {"kind": kind, "grid": n, key: data}
            if not surface:
                comp["radius"] = [32, 0]
            metric = "center" if surface else "rms"
            probe = {"metric": metric, "at": 0, "value": 0, "tolerance": 1e-9}
            # Keep surrounding JSON identical to isolate formula savings.
            state = build({"chapters": [
                {"id": kind, "component": comp, "seconds": 1, "checks": [probe]}
            ]})
            finish(kind, verify(folder, state))
        return schema, cases
    finally:
        proc.stdin.close()
        proc.wait()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("--candidate", type=Path, default=ROOT / "target/release/noema")
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    encoding = tiktoken.get_encoding("o200k_base")
    output = {
        "tokenizer": encoding.name,
        "scope": "MCP argument JSON, structured result, and whole result body separately. No inference.",
        "normalization": "Common job ID and output folder. Raw counts retained alongside normalized counts.",
        "model_usage": None, "schema": {}, "cases": {}, "binaries": {},
    }
    for label, exe in [("before", args.baseline), ("after", args.candidate)]:
        with tempfile.TemporaryDirectory() as folder:
            output["binaries"][label] = sha(exe.read_bytes())
            schema, cases = measure(exe.resolve(), Path(folder), label == "after", encoding)
            output["schema"][label] = schema
            for name, metrics in cases.items():
                output["cases"].setdefault(name, {})[label] = metrics
    if output["schema"]["before"]["tools"] != output["schema"]["after"]["tools"]:
        raise ValueError("MCP tool set changed")
    for name, pair in output["cases"].items():
        if pair["before"]["verifications"] != pair["after"]["verifications"]:
            raise ValueError(f"{name} changed output or verification: {pair}")
        print(name, [(row["calls"], row["argument_tokens"], row["result_tokens"])
                     for row in pair.values()])
    args.output.write_text(json.dumps(output, indent=2, ensure_ascii=False) + "\n")


if __name__ == "__main__":
    main()
