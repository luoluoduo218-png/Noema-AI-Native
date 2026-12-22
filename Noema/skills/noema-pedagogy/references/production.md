# Production API 1

## Compact server

When make is available, use one call with path and optional plan_path. It compiles, checks layout and runs any supplied evidence. The built-in examples eigenvector, secant, stretch and two-trials include their own plans. For example, send {"example":"secant"} to make. Single lessons use automatic repair by default. Project manifests keep their auto_repair setting.

Save the job_id. Call edit with a unique find and replace for DSL, or set for a native component. Specify chapter for projects. Both tools default to video=false even for a video project. Add video=true for MP4 and background=true for long requests. Inspect accepts job_id with wait_seconds, full=true for metadata or image=true for a storyboard. Ask inspect for topic alone to read help.

## Full server

Use one call for a checked lesson. Example arguments for build

    {"path":"skills/noema-pedagogy/examples/eigenvector-intuition.noema","plan_path":"skills/noema-pedagogy/examples/eigenvector-intuition.plan.json"}

Give exactly one of path, source, project or job_id. A single DSL lesson has id "lesson" and accepts plan or plan_path. Project paths end in .noema.json. All MCP paths resolve under --root. Jobs live under the first --output-dir. A new job snapshots all inputs. Use the returned job_id for further work.

- build runs locally and honors project.video (default false). submit starts a detached job (default video true). Explicit video overrides either default. Pass video:false for validation only.
- status accepts job_id, action read/cancel/resume and wait_seconds up to 120. Wait locally. Use {"action":"list"} to recover five recent IDs. Resume rechecks the chapter cache. Patch invalid inputs before retrying.
- patch accepts job_id, chapter, a unique DSL find and replace pair or a replacement chapter with the same id. This creates a new job. Use background:true for long changes. Reuse requires matching engine, settings, inputs and artifact hashes.
- detail defaults to minimal. Use diagnostic for paths and issue IDs, review for an image or full for job metadata. review accepts job_id and optional chapter or offset. It returns up to 12 chapters, up to three frames for one chapter, or the failed observation. Video reviews use decoded frames.
- For a deliverable check status=done, video path, warnings and unverified. A check only establishes the stated observation. Keep missing checks visible.

Project fields include width (1920), fps (30), workers (1–4), accent (RGB bytes), require_evidence (false), auto_repair (false), video and chapters. Give every chapter a unique id and either DSL source/path with plan/plan_path or a native component with checks. Auto repair can remove a single Markdown wrapper, extend an opening caption within existing cue limits or adjust two-column weights. All layout and supplied math checks must pass. See guide topic components for native math and examples/production.noema.json for a complete project.
