---
name: noema-pedagogy
description: Create and revise mathematical animations in Noema, including 3D and custom Rust scenes. Review the draft and deliver one automatically verified MP4.
license: MIT
metadata:
  version: "3.4.0"
  target_engine: "noema"
  dsl_version: "0.2"
  rfc_baseline: "NOEMA-RFC-003"
  standard: "agentskills.io/v1"
---

# Noema Pedagogy

1. **Draft.** Use `draft` with `{"project":{"plot":"x^2","sweep":[0,2],"expect":4}}` or a [manifest](references/author.md). Pair claims with independent [checks](references/evidence.md). Let Noema sample the motion. Include [shots](references/preview.md) only for precise views or readings. For long local films use `draft -o sheet.png`.
2. **Review once.** Check timing, labels and evidence on the returned sheet, including any `included_at_y` detail. Batch revisions by ID with `edit` or repeat local `draft` on the same files. Use `inspect` only for remaining gaps, waits or [method names](references/api.md). Keep the job on preview errors.
3. **Finish once** when requested. For long MCP jobs use `wait_seconds` up to 120. Deliver on `next=deliver`. On `next=review` check flagged evidence. Preserve quality. Skip routine traces, re-encoding and extra scripts.

Prefer [recipes](references/recipes.md) and [components](references/components.md). Use [noema native DIR init](references/native.md) once for custom Rust. Keep one film and let Noema handle builds and caches. Local fallback is `noema film FILE` or `noema native DIR`. For standalone [DSL](references/dsl-quickref.md) compile and stop on success unless asked for more.
