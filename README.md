# Noema AI-Native

Noema is a Rust engine for creating mathematical animations with code or an AI agent. Describe the mathematics, set the timing, then compile the lesson into a scene you can inspect at any frame. The same scene drives layout checks, an interactive browser player and video export.

[Try the offline player](https://raw.githubusercontent.com/luoluoduo218-png/Noema-AI-Native/main/Noema/demo/secant.html) · [Watch the short demo](https://raw.githubusercontent.com/luoluoduo218-png/Noema-AI-Native/main/Noema/demo/secant.mp4) · [Source](Noema/) · [MCP setup](Noema/README.md#connect-an-ai-agent) · [Fourier benchmark](#fourier-benchmark)

[![A secant approaches a tangent as the player updates both slopes](Noema/demo/secant.png)](Noema/demo/secant.html)

Download the HTML file and open it locally. Drag the timeline to **5.7 seconds**. The two points look almost identical, but the secant slope is still **1.01** and the tangent slope is **1.00**. Pause and open **Frame readings** to inspect the values.

## Download Noema

| Platform | Download v0.1.0 | Double-click after unzipping |
|---|---|---|
| Windows x64 · Intel or AMD | [Windows preview](https://github.com/luoluoduo218-png/Noema-AI-Native/releases/download/v0.1.0/Noema-0.1.0-Windows-x64.zip) | `Preview.cmd` |
| macOS · Apple silicon | [macOS build](https://github.com/luoluoduo218-png/Noema-AI-Native/releases/download/v0.1.0/Noema-0.1.0-macOS-arm64.zip) | `Preview.command` |

No Rust installation is needed. MP4 export requires FFmpeg with libx264. The Windows preview is unsigned and has not been tested on Windows. The macOS build is not notarized. See [release notes and checksums](https://github.com/luoluoduo218-png/Noema-AI-Native/releases/tag/v0.1.0).

## New in the v0.2.1 source

Send `{"sketch":{"plot":"x^2","sweep":[0,2],"expect":4},"video":true}` to `make` on the [compact server](Noema/docs/v0.2.md). Noema writes the scene, checks the math and renders the video. Use `edit` to change a field and `inspect` to review the result. The renderer now skips redundant drawing during pauses on the first export. See [examples and measurements](Noema/docs/v0.2.1.md).

## Build from source

Install [Rust with rustup](https://rustup.rs/) and a native linker. For MP4 export, install FFmpeg with libx264. The HTML preview works without FFmpeg. The commands below use a Unix shell.

~~~sh
git clone --depth 1 --filter=blob:none --sparse https://github.com/luoluoduo218-png/Noema-AI-Native.git
cd Noema-AI-Native
git sparse-checkout set Noema
cd Noema
mkdir -p build
./noema preview skills/noema-pedagogy/examples/secant-sweep.noema -o build/secant.html
~~~

Open `build/secant.html` in a browser. The first run builds the CLI using the pinned Rust toolchain. This checkout skips the large benchmark videos.

~~~sh
./noema export skills/noema-pedagogy/examples/secant-sweep.noema -o build/secant.mp4 --width 960 --fps 30
~~~

Edit [the lesson](Noema/skills/noema-pedagogy/examples/secant-sweep.noema) and change the final gap from `0.02` to `0.2`. Preview again to see the final slope rise to **1.10**.

## Build with Noema

| Goal | Start here |
|---|---|
| Write a lesson | [Scene language](Noema/skills/noema-pedagogy/references/dsl-quickref.md) and [examples](Noema/examples/) |
| Connect an AI agent | [Local MCP server](Noema/README.md#connect-an-ai-agent) and [authoring skill](Noema/skills/noema-pedagogy/) |
| Verify what a viewer sees | [Frame inspection and mathematical checks](Noema/README.md#inspect-a-frame) |
| Render several chapters | [Production guide](Noema/docs/production.md) and [four-chapter project](Noema/examples/production.noema.json) |
| Explore the engine | [Nine Rust crates](Noema/crates/) and [architecture](Noema/README.md#architecture) |

## Fourier benchmark

We built the same 11-minute Fourier lesson in Noema and Manim. On an Apple M6, Noema was faster in **all nine chapters** and **22 of 26 stress cases**. The original Noema scene program delivered **3.56× the offline throughput** and used **29.02% fewer total tokens** in its development session.

| Original experiment | Noema | Manim |
|---|---:|---:|
| Nine chapter exports · 19,800 frames | 95.95 s | 341.28 s |
| Offline throughput | 206.36 fps | 58.02 fps |
| Faster stress cases | 22 of 26 | 4 of 26 |
| AI session tokens | 6,451,440 | 9,089,461 |
| English edition | [Full film · 11:00](https://raw.githubusercontent.com/luoluoduo218-png/Noema-AI-Native/main/Fourier-Noema/noema/output/Fourier-Analysis.mp4) · [Highlights · 02:30](https://raw.githubusercontent.com/luoluoduo218-png/Noema-AI-Native/main/Fourier-Noema/comparison/highlights/Noema.mp4) | [Full film · 11:00](https://raw.githubusercontent.com/luoluoduo218-png/Noema-AI-Native/main/comparison-videos/Manim-Fourier.mp4) · [Highlights · 02:36](https://raw.githubusercontent.com/luoluoduo218-png/Noema-AI-Native/main/comparison-videos/Manim-highlights.mp4) |

Compare the whale at **03:00** or image filtering at **07:15**. The films are later English renders. The timings cover two specific implementations with different encoding settings. See the [full comparison](BENCHMARK.md) for architecture, CPU and memory, all seven workload families and reproduction steps.
