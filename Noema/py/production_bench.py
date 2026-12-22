"""Compare real MCP round trips on identical DSL and evidence. No model calls."""

import argparse
import json
import subprocess
import tempfile
from pathlib import Path
from statistics import median
from time import perf_counter

ROOT = Path(__file__).resolve().parents[1]
SAMPLES = ROOT / "skills/noema-pedagogy/examples"


def wire(value):
    return json.dumps(value, separators=(",", ":"), ensure_ascii=False).encode()


def run(binary, out, style, encoding=None):
    compact = style in ("compact", "example")
    args = [binary, "mcp", "--root", ROOT, "--output-dir", out]
    if compact:
        args.append("--compact")
    p = subprocess.Popen(
        args,
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
    )
    seq = 0
    records = []

    def rpc(method, params, notify=False):
        nonlocal seq
        seq += 1
        data = {"jsonrpc": "2.0", "method": method, "params": params}
        if not notify:
            data["id"] = seq
        p.stdin.write(wire(data) + b"\n")
        p.stdin.flush()
        if notify:
            return
        reply = json.loads(p.stdout.readline())
        if reply.get("error") or reply["result"].get("isError"):
            raise RuntimeError(reply)
        return reply["result"]

    def tokens(value):
        return len(encoding.encode_ordinary(wire(value).decode()))

    def call(name, **kwargs):
        t = perf_counter()
        reply = rpc("tools/call", {"name": name, "arguments": kwargs})
        value = reply["structuredContent"]
        records.append(
            {
                "tool": name,
                "seconds": perf_counter() - t,
                "input_bytes": len(wire(kwargs)),
                "result_bytes": len(wire(value)),
            }
        )
        if encoding is not None:
            records[-1]["tokens"] = tokens(kwargs) + tokens(value)
        return value

    try:
        rpc(
            "initialize",
            {
                "protocolVersion": "2025-11-25",
                "capabilities": {},
                "clientInfo": {"name": "workflow-bench", "version": "1"},
            },
        )
        rpc("notifications/initialized", {}, True)
        tools = rpc("tools/list", {})["tools"]
        path = "skills/noema-pedagogy/examples/eigenvector-intuition.noema"
        plan = json.loads((SAMPLES / "eigenvector-intuition.plan.json").read_text())
        if compact or style in ("build", "paths"):
            options = (
                {"plan": plan}
                if style == "build"
                else {
                    "plan_path": "skills/noema-pedagogy/examples/eigenvector-intuition.plan.json"
                }
            )
            if style == "example":
                item = call("make", example="eigenvector")
            else:
                item = call(
                    "make" if compact else "build", path=path, fps=30, **options
                )
            assert item["status"] == "done" and item["unverified"] == 0
            report = json.loads((out / item["job_id"] / "report-0.json").read_text())
        else:
            scene = call("compile", path=path, brief=style == "brief")["scene_id"]
            if style == "separate":
                assert call("check", scene_id=scene)["passed"]
            report = call("evidence", scene_id=scene, plan=plan, fps=30)["reports"][0]
        assert report["evidence"]["passed"] and not report["layout"]["hard_errors"]
        return {
            "tools": len(tools),
            "schema_bytes": len(wire(tools)),
            "schema_tokens": tokens(tools) if encoding else None,
            "payload_tokens": sum(r["tokens"] for r in records) if encoding else None,
            "calls": len(records),
            "seconds": sum(x["seconds"] for x in records),
            "input_bytes": sum(x["input_bytes"] for x in records),
            "result_bytes": sum(x["result_bytes"] for x in records),
            "records": records,
            "hash": report["evidence"]["scene_hash"],
            "checks": report["layout"]["checked_times"],
            "evidence": report["evidence"]["results"],
        }
    finally:
        p.stdin.close()
        p.wait(timeout=15)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--bin", type=Path, default=ROOT / "target/release/noema")
    parser.add_argument("--output", type=Path)
    parser.add_argument("--rounds", type=int, default=8)
    parser.add_argument(
        "--tokens",
        action="store_true",
        help="Count serialized JSON tokens using tiktoken o200k_base",
    )
    parser.add_argument(
        "--baseline",
        type=Path,
        help="Optional older binary for the four full-profile workflows",
    )
    args = parser.parse_args()
    encoding = None
    if args.tokens:
        import tiktoken

        encoding = tiktoken.get_encoding("o200k_base")
    if not 1 <= args.rounds <= 100:
        parser.error("rounds must be 1 to 100")
    styles = ["separate", "brief", "build", "paths", "compact", "example"]
    rows = {k: [] for k in styles}
    reference = None
    with tempfile.TemporaryDirectory() as directory:
        for n in range(args.rounds):
            offset = n % len(styles)
            order = styles[offset:] + styles[:offset]
            for k in order:
                binary = (
                    args.bin
                    if k in ("compact", "example")
                    else (args.baseline or args.bin)
                )
                item = run(binary.resolve(), Path(directory), k, encoding)
                signature = {
                    key: item.pop(key) for key in ("hash", "checks", "evidence")
                }
                if reference is None:
                    reference = signature
                if signature != reference:
                    raise ValueError("Mismatched scene or checks")
                rows[k].append(item)
    summary = {}
    for k, items in rows.items():
        v = {
            x: items[0][x]
            for x in ("tools", "schema_bytes", "calls", "input_bytes", "result_bytes")
        }
        if encoding:
            for field in ("schema_tokens", "payload_tokens"):
                v[field] = median(item[field] for item in items)
        v["median_ms"] = round(1000 * median(a["seconds"] for a in items), 2)
        summary[k] = v
        print(k, v)
    data = {
        "binary": str(args.bin.resolve()),
        "baseline": str((args.baseline or args.bin).resolve()),
        "rounds": args.rounds,
        "tokenizer": "o200k_base" if encoding else None,
        "reference": reference,
        "units": "compact JSON argument and structuredContent bytes, local tools/call time only",
        "model_tokens": None,
        "codex_quota": None,
        "summary": summary,
        "runs": rows,
    }
    if args.output:
        args.output.write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n")


if __name__ == "__main__":
    main()
