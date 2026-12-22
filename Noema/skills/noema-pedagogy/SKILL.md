---
name: noema-pedagogy
description: Plan, author, verify or revise Noema math animations, translate explanations into DSL, and repair compiler, layout or timestamped review findings with local Noema tools.
license: MIT
metadata:
  version: "2.4.1"
  target_engine: "noema"
  dsl_version: "0.2"
  rfc_baseline: "NOEMA-RFC-003"
  standard: "agentskills.io/v1"
---

# Noema Pedagogy

Choose one judgment the viewer can make. Show a counterexample or comparison with a stable reference, then connect the result to a formula. Reuse the same parameter for geometry and numeric readouts. Preserve unrelated math, cues and timing on edits.

Save the DSL 0.2 source. For a lesson with a testable visual claim, keep a sibling [lesson.plan.json](references/evidence.md) with question, transfer and goals bound to stable cue IDs. See the [secant example](examples/secant-sweep.plan.json). Use [DSL help](references/dsl-quickref.md) or MCP guide only as needed.

When the server lists make, edit and inspect, use the [compact workflow](references/production.md). For new function, secant or parametric animations, prefer make with sketch when available. Otherwise use a path and optional plan_path. Edit by job_id. Use inspect for a pending job, an error or a requested image. Request video explicitly. A positive unverified count means some chapters lack math checks.

On a full server, for projects or requested combined validation, prefer [production](references/production.md) when build is listed. Send paths once, then use job_id. Use submit for requested video and status with wait_seconds for completion. Patch only changed chapters. Fetch diagnostic detail or a review image on failure. A positive unverified count means some chapters lack math checks. If capabilities are unclear, use guide topic quick.

For routine authoring on a full server, call Noema MCP compile with brief=true or run `noema compile`. Fix compile errors and stop on success. For requested validation, use MCP check for layout and evidence for plan goals. Report only what ran. If compilation is unavailable, label the draft.

For revisions, use [incremental editing](references/editing.md) when listed by the running MCP guide. Check for errors before using a returned scene ID.

Use [detailed review and repair](references/overload-repair.md), frame inspection, comparison or export only when requested.
