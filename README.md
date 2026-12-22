# Noema AI-Native

Noema is a Rust engine for creating mathematical animations with code or an AI agent. Describe the mathematics, set the timing, then compile the lesson into a scene you can inspect at any frame. The same scene drives layout checks, an interactive browser player and video export.

[Try the offline player](https://raw.githubusercontent.com/luoluoduo218-png/Noema-AI-Native/main/Noema/demo/secant.html) · [Watch the short demo](https://raw.githubusercontent.com/luoluoduo218-png/Noema-AI-Native/main/Noema/demo/secant.mp4) · [Source](Noema/) · [MCP setup](Noema/README.md#connect-an-ai-agent) · [Fourier benchmark](#fourier-benchmark)

[![A secant approaches a tangent as the player updates both slopes](Noema/demo/secant.png)](Noema/demo/secant.html)

Download the HTML file and open it locally. Drag the timeline to **5.7 seconds**. The two points look almost identical, but the secant slope is still **1.01** and the tangent slope is **1.00**. Pause and open **Frame readings** to inspect the values.

## Download Noema

| Platform | Download v0.2.1 | Double-click after unzipping |
|---|---|---|
| Windows x64 · Intel or AMD | [Windows preview](https://github.com/luoluoduo218-png/Noema-AI-Native/releases/download/v0.2.1/Noema-0.2.1-Windows-x64.zip) | `Preview.cmd` |
| macOS · Apple silicon | [macOS build](https://github.com/luoluoduo218-png/Noema-AI-Native/releases/download/v0.2.1/Noema-0.2.1-macOS-arm64.zip) | `Preview.command` |

No Rust installation is needed. MP4 export requires FFmpeg with libx264. The Windows preview is unsigned and has not been tested on Windows. The macOS build is not notarized. See [release notes and checksums](https://github.com/luoluoduo218-png/Noema-AI-Native/releases/tag/v0.2.1).

## New in v0.2.1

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

The latest Noema run produced an **11-minute, 1080p Fourier lesson** with 19,800 frames. Compared with the original Manim run, it used **23.51% fewer output tokens**, took **23.44% less time to produce** and delivered **3.55× the offline rendering throughput**.

[![Fourier analysis in Noema, from convolution and image reconstruction to heat flow and a whale drawn by rotating circles](benchmarks/v0.2.1/fourier.jpg)](benchmarks/v0.2.1/fourier.jpg)

| Production measurement | Noema 0.2.1 | Noema 0.1.0 | Manim |
|---|---:|---:|---:|
| Model output tokens | **39,155** | 52,512 | 51,192 |
| Uncached input tokens | **87,841** | 119,242 | 127,386 |
| Total tokens including cached input | 12,252,121 | 6,709,881 | 9,089,461 |
| Full production turn | **17m 43s** | 21m 26s | 23m 08s |
| Nine chapter exports | 96.26 s | 95.95 s | 341.28 s |
| Offline throughput | 205.70 fps | 206.36 fps | 58.02 fps |

**Compared with Noema 0.1.0**, output tokens fell 25.44% and production time fell 17.35%. Rendering was essentially flat against the original run (+0.32% elapsed) and took 17.20% less time than the earlier English re-export (116.25 s). The 100,000-particle test improved from 15.44 to 7.87 seconds. Manim finished that test in 3.92 seconds.

The new run reused a longer conversation, so its total includes 12.13 million cached input tokens. Each column represents one production turn. Scene code, encoding and concurrent workloads varied. These results measure the recorded runs and do not establish a change in model cost or isolate engine speed.

[Latest measurements and source](benchmarks/v0.2.1/) · [Token audit](benchmarks/v0.2.1/audit/) · [26 shared stress cases](benchmarks/v0.2.1/audit/stress.csv) · [Original experiment](BENCHMARK.md)

### Watch the original English editions

The videos and gallery show the earlier English editions. Compare the whale at **03:00** and image filtering at **07:15**.

| Noema | Manim |
|---|---|
| [Full film · 11:00](https://raw.githubusercontent.com/luoluoduo218-png/Noema-AI-Native/main/Fourier-Noema/noema/output/Fourier-Analysis.mp4) · [Highlights · 02:30](https://raw.githubusercontent.com/luoluoduo218-png/Noema-AI-Native/main/Fourier-Noema/comparison/highlights/Noema.mp4) | [Full film · 11:00](https://raw.githubusercontent.com/luoluoduo218-png/Noema-AI-Native/main/comparison-videos/Manim-Fourier.mp4) · [Highlights · 02:36](https://raw.githubusercontent.com/luoluoduo218-png/Noema-AI-Native/main/comparison-videos/Manim-highlights.mp4) |
