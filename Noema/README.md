# Noema

This directory contains the complete Rust workspace, CLI, MCP server, browser player, fonts and example lessons. The [Fourier benchmark](../benchmarks/v0.3.0-dev.2/) links directly to this workspace. Try [multi-chapter authoring](docs/authoring.md) with Noema 0.3.0-dev.2.

## Compile a lesson

Use a Unix shell in this directory with rustup and a native linker installed. On macOS, the Xcode command line tools provide the linker. The launcher builds the CLI on first use. Cargo downloads pinned dependencies, and the checked-in WebAssembly renderer lets you generate previews without a separate web build.

~~~sh
mkdir -p build
lesson=skills/noema-pedagogy/examples/secant-sweep
./noema compile "$lesson.noema" -o build/secant.json --json-diag
./noema check build/secant.json
./noema preview build/secant.json -o build/secant.html
~~~

Open the HTML file locally. You can also download the [prebuilt player](https://raw.githubusercontent.com/luoluoduo218-png/Noema-AI-Native/main/Noema/demo/secant.html). The file embeds the scene and renderer. Drag the timeline, step one frame at a time or select a named beat.

## Inspect a frame

The [secant lesson](skills/noema-pedagogy/examples/secant-sweep.noema) samples half the square of x at 1 and at 1 plus a shrinking gap. The secant slope equals 1 plus half the gap. At 5.7 seconds, the gap is 0.02. The secant and tangent look nearly coincident, yet the frame still shows slopes of 1.01 and 1.00.

~~~sh
./noema inspect-frame build/secant.json --frame 171 --fps 30 --select secant_m
./noema preview build/secant.json --time 5.7 --width 960 -o build/frame.png
./noema evidence build/secant.json --plan skills/noema-pedagogy/examples/secant-sweep.plan.json
~~~

The layout checker samples keyframes and intermediate states. An evidence plan tests specific mathematical and visual claims on export frames. Review warnings and the actual film as well. Passing a plan only establishes the properties it checks.

## Export a video

Install FFmpeg with libx264 and put it on PATH, or set `FFMPEG` to the executable path. Use a release build for long renders.

~~~sh
cargo build --release --locked --bin noema
target/release/noema export build/secant.json --width 1280 --fps 30 -o build/secant.mp4
~~~

To change the lesson, edit the source and recompile the JSON, or pass the .noema source directly to preview or export. See the [production guide](docs/production.md) for multi-chapter jobs.

## Connect an AI agent

Add `--compact` immediately after `mcp` in the configuration below to expose only `make`, `edit` and `inspect`. Create the output directory first. Try `make` with `{"example":"secant"}` to run a checked lesson, or add `"video":true` to render it. See [compact setup, repair limits and benchmarks](docs/v0.2.md).

For a custom curve, send `{"sketch":{"plot":"x^2","sweep":[0,2],"expect":4},"video":true}` to `make`. Noema saves a video, editable source and a verification plan. See [sketches and first-render measurements](docs/v0.2.1.md).

### Full interface

Build the release executable above, then run `mkdir -p build/mcp`. For an MCP client with stdio support, use the following configuration. Replace each example path with the absolute path on your machine.

~~~json
{
  "mcpServers": {
    "noema": {
      "command": "/path/to/Noema/target/release/noema",
      "args": ["mcp", "--root", "/path/to/Noema", "--output-dir", "/path/to/Noema/build/mcp"]
    }
  }
}
~~~

The client launches a local process. The server communicates through standard input and output. Without a root it accepts inline scenes only. Without an existing output directory, export is disabled. Grant access only to the lesson files and output locations you intend to share with the client.

Try asking your agent to do the following.

> Compile skills/noema-pedagogy/examples/secant-sweep.noema with layout checks. Inspect frame 171 at 30 fps, show the two slope values and verify the matching evidence plan before exporting a video.

See the [authoring skill](skills/noema-pedagogy/SKILL.md), [language reference](skills/noema-pedagogy/references/dsl-quickref.md) and [editing guide](skills/noema-pedagogy/references/editing.md). A scene ID belongs to its MCP connection. Recompile the source after reconnecting. Project jobs use persistent job IDs.

## Architecture

| Crate | Responsibility |
|---|---|
| [noema-dsl](crates/noema-dsl/) | Parse lessons, check semantics and migrate older inputs |
| [noema-math](crates/noema-math/) | Evaluate mathematical models, expressions and transforms |
| [noema-math-layout](crates/noema-math-layout/) | Shape text and typeset mathematics with bundled fonts |
| [noema-solver](crates/noema-solver/) | Resolve timing, layout, camera paths and animation tracks |
| [noema-ir](crates/noema-ir/) | Store the resolved scene and evaluate it at any time on native or WebAssembly targets |
| [noema-checker](crates/noema-checker/) | Check layout and evaluate lesson observations |
| [noema-render](crates/noema-render/) | Rasterize frames and stream video to the encoder |
| [noema-cli](crates/noema-cli/) | Expose commands, preview, project jobs and MCP tools |
| [noema-bench](crates/noema-bench/) | Compile a corpus and record scene hashes |

## Development

Run the Rust suite from this directory. Python 3.10+ runs the additional lesson checks. Node.js runs the browser renderer regression test. The optional Python research utilities list dependencies in [py/requirements.txt](py/requirements.txt).

~~~sh
cargo test --locked --workspace
python3 py/sync_runtime.py
python3 py/lesson_eval.py
node crates/noema-cli/web/check-player.cjs
~~~

After changing the shared evaluator, rebuild the embedded player and the CLI.

~~~sh
rustup target add wasm32-unknown-unknown
RUSTFLAGS="--remap-path-prefix=$HOME=/builder -C strip=symbols" cargo build --release --locked --target wasm32-unknown-unknown -p noema-ir
cp target/wasm32-unknown-unknown/release/noema_ir.wasm crates/noema-cli/web/player.wasm
node crates/noema-cli/web/check-player.cjs
cargo build --locked --release --bin noema
~~~
