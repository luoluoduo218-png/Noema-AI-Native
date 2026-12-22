"""Read only user-selected Codex JSONL and report deltas between usage snapshots."""

import argparse
import itertools
import json
from datetime import datetime
from pathlib import Path

FIELDS = (
    "input_tokens",
    "cached_input_tokens",
    "output_tokens",
    "reasoning_output_tokens",
    "total_tokens",
)


def snapshot_range(lines, start=0, end=-1):
    points = []
    calls = 0
    for line in lines:
        if not line.strip():
            continue
        event = json.loads(line)
        p = event.get("payload") or {}
        if not isinstance(p, dict):
            continue
        if event.get("type") == "response_item" and p.get("type") in {
            "function_call",
            "custom_tool_call",
        }:
            calls += 1
        if event.get("type") != "event_msg" or p.get("type") != "token_count":
            continue
        info = p.get("info") or {}
        totals = info.get("total_token_usage")
        if isinstance(totals, dict) and isinstance(totals.get("total_tokens"), int):
            points.append(
                (event.get("timestamp"), calls, {k: totals.get(k) for k in FIELDS})
            )
    result = {"snapshots": len(points), "usage": None, "codex_quota": None}
    if len(points) < 2:
        return result
    if end == -1:
        end = len(points) - 1
    if not 0 <= start < end < len(points):
        raise ValueError("Expected 0 <= start < end < snapshot count")
    segment = points[start : end + 1]
    (t0, c0, _), (t1, c1, _) = segment[0], segment[-1]
    duration = None
    if t0 and t1:
        duration = (
            datetime.fromisoformat(t1) - datetime.fromisoformat(t0)
        ).total_seconds()
        if duration < 0:
            raise ValueError("Usage events are out of order")
    usage = {}
    for key in FIELDS:
        series = [v[key] for _, _, v in segment]
        if not all(isinstance(n, int) for n in series):
            usage[key] = None
            continue
        if any(x > y for x, y in itertools.pairwise(series)):
            raise ValueError(
                f"{key} reset between snapshots. Choose one continuous range."
            )
        usage[key] = series[-1] - series[0]
    if usage["input_tokens"] is not None and usage["cached_input_tokens"] is not None:
        usage["uncached_input_tokens"] = (
            usage["input_tokens"] - usage["cached_input_tokens"]
        )
    result.update(
        start=start,
        end=end,
        from_time=t0,
        to_time=t1,
        elapsed_seconds=duration,
        recorded_tool_calls=c1 - c0,
        usage=usage,
    )
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("file", type=Path)
    parser.add_argument("--start", type=int, default=0)
    parser.add_argument("--end", type=int, default=-1)
    args = parser.parse_args()
    with args.file.open(encoding="utf-8") as stream:
        print(json.dumps(snapshot_range(stream, args.start, args.end), indent=2))
