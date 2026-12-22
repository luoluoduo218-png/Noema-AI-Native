# Multi-chapter production

Run these commands from the Noema source directory. Install FFmpeg with libx264 before exporting.

~~~sh
mkdir -p build/production
cargo build --release --locked --bin noema
target/release/noema produce examples/production.noema.json -o build/production
~~~

The [sample project](../examples/production.noema.json) renders 18 seconds at 30 fps. It shows a rotating vector, a third harmonic, a heart traced by epicycles and a heat field. Look for `status` equal to `done`, four completed chapters, 540 decoded frames and zero unverified chapters. The JSON response includes the path to `movie.mp4` inside a new job directory.

## Define a project

Use a stable ID for each chapter. A [sketch](v0.2.1.md) generates a lesson and its math checks from a function or pair of expressions. See the [three-chapter example](../examples/sketches.noema.json). A chapter can supply a lesson through `source` or `path`, with a corresponding `plan` or `plan_path`. Alternatively, pair a native [component](../skills/noema-pedagogy/references/components.md) with numerical checks. The CLI resolves paths relative to the manifest. MCP resolves them relative to the authorized root.

Set `video` to false for validation only. Enable `require_evidence` to reject chapters without checks. A project supports 1 to 128 chapters, 1 to 4 workers, even widths from 320 to 1920 pixels and 1 to 60 fps. The standalone MCP export limit is 7,200 frames. Use project jobs for longer lessons.

## Reuse video across builds

Keep the same output directory when running `produce` again. Noema can reuse matching clips from recent completed jobs, including when chapters move. It rechecks the current project and verifies the assembled video. Use a new output directory to measure a cold build.

For the three-tool server, see the [compact workflow](v0.2.md). The table below uses the full server.

## Use MCP for revisions

Start with the [MCP setup](../README.md#connect-an-ai-agent). Keep the returned job ID for later calls.

| Task | Tool | Arguments |
|---|---|---|
| Validate | build | `{"path":"examples/production.noema.json","video":false}` |
| Render in the background | submit | `{"path":"examples/production.noema.json"}` |
| Wait for progress | status | `{"job_id":"JOB","wait_seconds":60}` |
| Find recent jobs | status | `{"action":"list"}` |
| Review a chapter | review | `{"job_id":"JOB","chapter":"drawing"}` |
| Cancel or resume | status | `{"job_id":"JOB","action":"resume"}` or use `cancel` |

Use `patch` to revise a job while preserving the original. The engine checks input, configuration and artifact hashes before reusing completed chapters. Changes to video settings can require a fresh render. Review the per-chapter reports and sampled frames before delivery. The decoder checks frame counts and selected thumbnails, so watch the final video for defects between samples.
