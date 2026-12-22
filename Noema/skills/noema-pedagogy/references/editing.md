# Editing a compiled lesson

Use `guide` without arguments to see the running server's tool fields, executable, build profile, FFmpeg availability, export limits and authorized output directories. The tool field lists come from the active MCP schemas. Reconnect after upgrading a server.

## Edit cycle

1. Call `compile` with `source` or `path`. Use `brief: true` for short replies. Check `isError` before reading `scene_id`.
2. To edit a snapshot, send one unique source fragment. Include enough surrounding text to disambiguate it.

```json
{
  "patch": {
    "scene_id": "<id from compile>",
    "find": "slot.formula: [time, nx, ny]",
    "replace": "slot.formula: [nx, ny]"
  },
  "brief": true,
  "mode": "layout"
}
```

3. A successful compile returns a new snapshot. A patch edits memory only. Apply the same change to the working file or export the snapshot. A failed patch leaves the old snapshot available. The four most recent source snapshots are addressable. Only the last successful solve supplies reusable local frames.
4. Read `incremental.rebuilt` and `incremental.reused`. Global parsing, timing, camera constraints, seam assembly and IR validation still run. Global math, parameter tracks and shared camera changes may invalidate more beats. A video export encodes the complete timeline.

| Mode | Result |
|---|---|
| fast | Parse and semantic checks only. No scene ID, rendered layout or saved change. |
| compile (default) | Incremental solve and snapshot. |
| layout | Also check the scene using cached results keyed by resolved content. Inspect layout.passed. |
| full | Also force fresh layout checks for the complete scene. |

`check` accepts `beat` for a scoped report and `fresh: true` to bypass layout reuse. A beat report covers its incoming transition. Include the next beat when checking its exit. Scene reports include all checked and reused beat IDs. Neither validates the intended teaching claim without an evidence plan.

For `E_ALIAS_RELATION` inspect the alias entity and invalid token. A readout supplies its own equals sign. Use `as "cos(t)"` for the label. When present, `metrics.edit` supplies a suggested UTF-8 byte range [start_byte, end_byte) and replacement for that exact source revision. Verify the change and recompile.

## Visual review

Call `storyboard` with a scene ID. Read thumbnails in row order. The default selection shows one midpoint per beat. Ask for `transitions`, `extrema` (sweep parameters), `risks` (layout errors and detail crops) or `contacts` with `pair: ["v","w"]`. Contacts sample 13 times per beat and rank shared low-resolution pixels. They can miss a brief crossing or detect two close strokes. Verify with `frame` or `evidence`. Alternatively supply 1–64 explicit `times` without a selection. Pages have up to 12 tiles, 1–4 columns and a zero-based `next_offset` to pass as `offset`.

Parametric paths refine connected intervals automatically. Keep one logical curve per trajectory. Use breaks for known exclusions. The sampler tests chord deviation in world coordinates, with bounded depth and at most 4096 inserted points per path evaluation. It cannot guarantee a pixel error for arbitrary zoom, transforms or extreme frequencies.

## Local delivery

Repeat `--output-dir` at server startup for separate existing directories. Check the order in `guide.output_dirs`. With two directories, `export` can accept `name: "lesson"`, `output_index: 0`, `video_output_index: 1`, `video: true` and `srt: true`. The stem is a plain name without a path. Named exports publish completed files via hard links and refuse existing destinations. Omit the stem and video index for a fresh subdirectory. SubRip times use the solved caption intervals. Supplying a plan requires passing evidence and layout checks.
