# Noema AI-Native

Noema is a Rust engine for creating mathematical animations with code or an AI agent. Describe the mathematics, set the timing, then compile the lesson into a scene you can inspect at any frame. The same scene drives layout checks, an interactive browser player and video export.

[Try the offline player](https://raw.githubusercontent.com/luoluoduo218-png/Noema-AI-Native/main/Noema/demo/secant.html) · [Watch the short demo](https://raw.githubusercontent.com/luoluoduo218-png/Noema-AI-Native/main/Noema/demo/secant.mp4) · [Source](Noema/) · [MCP setup](Noema/README.md#connect-an-ai-agent) · [Fourier benchmark](#fourier-benchmark)

[![A secant approaches a tangent as the player updates both slopes](Noema/demo/secant.png)](Noema/demo/secant.html)

Download the HTML file and open it locally. Drag the timeline to **5.7 seconds**. The two points look almost identical, but the secant slope is still **1.01** and the tangent slope is **1.00**. Pause and open **Frame readings** to inspect the values.

## Noema 0.3.0-dev.2

[Download Noema](#download-noema) or [build from source](#build-from-source) to define a surface with a formula, reuse a chapter with different parameters, or revise several chapters in one request. The CPU renderer now streams frames in order under a memory budget and supports image layers, point batches and lit grids. [Try the authoring examples](Noema/docs/authoring.md).

## Download Noema

Download **v0.3.0-dev.2**, the development build used in the Fourier benchmark. Extract the entire ZIP, then open the launcher or try `demo/secant.html` offline.

| Platform | Prebuilt package | Double-click after unzipping |
|---|---|---|
| Windows x64 · Intel or AMD | [Download Windows x64 ZIP](https://github.com/luoluoduo218-png/Noema-AI-Native/releases/download/v0.3.0-dev.2/Noema-0.3.0-dev.2-Windows-x64.zip) | `Preview.cmd` |
| macOS · Apple silicon | [Download macOS arm64 ZIP](https://github.com/luoluoduo218-png/Noema-AI-Native/releases/download/v0.3.0-dev.2/Noema-0.3.0-dev.2-macOS-arm64.zip) | `Preview.command` |

No Rust installation is needed. MP4 export requires FFmpeg with libx264. The Windows preview is unsigned and has not been tested on Windows. The macOS build is not notarized. See [release notes and checksums](https://github.com/luoluoduo218-png/Noema-AI-Native/releases/tag/v0.3.0-dev.2).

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

Both runs used **ChatGPT 6.3 Astra** with **medium reasoning effort**.

**Noema rendered the 11-minute lesson at 3.78× Manim’s throughput** and used **29.01% fewer model output tokens**. On the same 19,800-frame target at 1080p and 30 fps, the nine chapter exports took **90.24 seconds** in Noema and **341.28 seconds** in Manim.

**26 of 26 stress tests** — Noema recorded a lower median export time in every shared case. Each case ran three times per framework. The sum of the 26 medians fell from 102.88 s to 44.26 s, a **56.97% reduction**. [Explore all 26 results](BENCHMARK.md#stress-tests).

| Metric | Noema 0.3.0-dev.2 | Manim | Noema vs. Manim |
|---|---:|---:|---:|
| Model output tokens | 36,341 | 51,192 | **29.01% fewer** |
| Uncached input tokens | 102,006 | 127,386 | **19.92% fewer** |
| Uncached input + output | 138,347 | 178,578 | **22.53% fewer** |
| Total tokens including cache | 5,759,296 | 9,089,461 | **36.64% fewer** |
| Total production time | 16m 36s | 23m 08s | **28.23% less** |
| Chapter export time | 90.24 s | 341.28 s | **73.56% less** |
| Offline throughput | 219.41 fps | 58.02 fps | **3.78×** |

Both runs used an Apple M6. The Manim measurements come from the original production. [Methods and verification](BENCHMARK.md) · [Source and measurements](benchmarks/v0.3.0-dev.2/) · [33 math checks](benchmarks/v0.3.0-dev.2/reports/math.json)

| Drawing with circles | Image filtering | Heat diffusion |
|:---:|:---:|:---:|
| [![Whale traced by rotating vectors](benchmarks/v0.3.0-dev.2/screens/4-4.png)](benchmarks/v0.3.0-dev.2/screens/4-4.png) | [![Filtering a moonlit scene](benchmarks/v0.3.0-dev.2/screens/7-4.png)](benchmarks/v0.3.0-dev.2/screens/7-4.png) | [![Heat surface and contours](benchmarks/v0.3.0-dev.2/screens/8-4.png)](benchmarks/v0.3.0-dev.2/screens/8-4.png) |

### Watch the original English editions

These videos show the earlier English editions. The stills above come from the new run. Compare the whale at **03:00** and image filtering at **07:15**.

| Noema | Manim |
|---|---|
| [Full film · 11:00](https://raw.githubusercontent.com/luoluoduo218-png/Noema-AI-Native/main/Fourier-Noema/noema/output/Fourier-Analysis.mp4) · [Highlights · 02:30](https://raw.githubusercontent.com/luoluoduo218-png/Noema-AI-Native/main/Fourier-Noema/comparison/highlights/Noema.mp4) | [Full film · 11:00](https://raw.githubusercontent.com/luoluoduo218-png/Noema-AI-Native/main/comparison-videos/Manim-Fourier.mp4) · [Highlights · 02:36](https://raw.githubusercontent.com/luoluoduo218-png/Noema-AI-Native/main/comparison-videos/Manim-highlights.mp4) |
