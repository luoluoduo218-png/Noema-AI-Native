# One draft for the film

Read a brief or paper in the current conversation. Pick the visible mathematical change, relevant assumptions and one independent prediction. Keep requested sources and claims in the author notes. Choose the [teaching pattern](pedagogy-patterns.md) to suit the audience. No separate model, lesson questionnaire or planning file is needed.

Pass `draft` an object like this.

```json
{"project":{"fps":30,"width":1920,"chapters":[
  {"id":"slope","plot":"x^2","at":1,"sweep":[1,0.02],"expect":2.02},
  {"id":"orbit","kind":"rotation","turns":1,"seconds":4,"checks":[[2,"re",-1,1e-6]]}
]}}
```

- A file request is `{"project":"lessons/film.noema.json"}`. Resolve the manifest under the MCP root. Files inside it use the manifest directory, as in `film`. Inline assets use the MCP root. A DSL chapter accepts `{"id":"d","path":"a.noema","plan":true}` for sibling `a.plan.json` or inline `source` and optional `plan`.
- Use [components](components.md) for geometry, heat, images, 3D or SVG. Heights and pixels accept `{"expr":"x*x-y*y","x":[-1,1],"y":[-1,1]}`. Prefer [templates and parameters](recipes.md) for repeated shots. Use [rendering](rendering.md) for camera and encoding choices.
- Set `require_evidence` if every chapter must carry checks. Keep independent [checks](inputs.md) for quantitative claims. A plot without an expected value has only a consistency check. An optional `contrast` checks whether an incorrect input would be detected.
- Call `edit` with `{"job_id":"…","changes":{"orbit":{"caption":"Half a turn"},"slope":{"seconds":6}}}`. Use `{"d":[["old","new"]]}` inside changes for unique inline DSL or SVG fragments. Keep IDs across insertions and reorders. Resubmit a changed manifest by path in the same output directory. Pass `base_id` to branch from a specific snapshot. After `edit` keep working with the returned ID. A file resubmission reads disk, so include any edits you want to keep.
- When custom drawing is needed, keep all standard chapters inside the [same native film](native.md). For local file authoring use `noema film FILE draft`. Edit the same manifest in place and repeat draft. Use `noema film FILE preview --chapter orbit --at 2` for details and `noema film FILE finish` for delivery. Stay in the chosen project for the entire revision.
