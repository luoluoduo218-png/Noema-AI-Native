# Noema AI-Native

**[Noema 0.5.2 · Latest release](https://github.com/luoluoduo218-png/Noema-AI-Native/releases/tag/v0.5.2)** · [0.5.2 source](https://github.com/luoluoduo218-png/Noema-AI-Native/tree/6c9016269c29edfc8ddaef594a9bec1db31cfef5/Noema) · [Fourier results](benchmarks/fourier-0.5.2/) · [Stress tests](benchmarks/fourier-0.5.2/stress.csv)

Noema is a Rust engine for creating mathematical animations with code or an AI agent. The 0.5.2 release is distributed as source. The release page includes the Fourier data archive.

## Fourier benchmark · 0.5.2

On an Apple M6 with 24 GiB unified memory, the revised **11-minute, 1080p30** film rendered and passed decode verification in **91.85 seconds**. The first cut took 95.10 seconds. These were different edits. This run measured Noema only.

| Measurement | Result |
|---|---:|
| Decoded frames | 19,800 |
| Offline throughput | 215.56 frames/s |
| Sampled peak process-tree RSS | 1,823.75 MiB |
| Numerical checks | 54 passed |
| Stress exports | 81 completed |

The suite covered 5,000 linked circles and vectors, curves with 100,000 samples, 512 × 512 lit surfaces, 100,000 particles, formula transformations, 1024 × 1024 FFT filtering and 200 tracked labels. Each case ran three times at 1080p60 for five seconds. See the [full report](benchmarks/fourier-0.5.2/report.md) for timing boundaries, AI usage and the limits of each test.

## Build from source

Use the [verified 0.5.2 SDK](https://github.com/luoluoduo218-png/Noema-AI-Native/tree/6c9016269c29edfc8ddaef594a9bec1db31cfef5/Noema) with Rust 1.100.0 and a native linker. MP4 export requires FFmpeg with libx264. The commands below select the exact release source independently of the default branch.

~~~sh
git clone --filter=blob:none --sparse --branch release/0.5.2 https://github.com/luoluoduo218-png/Noema-AI-Native.git
cd Noema-AI-Native
git sparse-checkout set Noema
git checkout --detach 6c9016269c29edfc8ddaef594a9bec1db31cfef5
cd Noema
cargo build --locked --release --bin noema
./target/release/noema --version
~~~

## Interactive example from the earlier edition

[Try the offline player](https://raw.githubusercontent.com/luoluoduo218-png/Noema-AI-Native/main/Noema/demo/secant.html) · [Watch the short demo](https://raw.githubusercontent.com/luoluoduo218-png/Noema-AI-Native/main/Noema/demo/secant.mp4) · [MCP setup](Noema/README.md#connect-an-ai-agent)

[![A secant approaches a tangent as the player updates both slopes](Noema/demo/secant.png)](Noema/demo/secant.html)

Download the HTML file and open it locally. Drag the timeline to **5.7 seconds**. The two points look almost identical, but the secant slope is still **1.01** and the tangent slope is **1.00**. Pause and open **Frame readings** to inspect the values.

## Earlier documentation and examples

| Goal | Start here |
|---|---|
| Write a lesson | [Scene language](Noema/skills/noema-pedagogy/references/dsl-quickref.md) and [examples](Noema/examples/) |
| Connect an AI agent | [Local MCP server](Noema/README.md#connect-an-ai-agent) and [authoring skill](Noema/skills/noema-pedagogy/) |
| Verify what a viewer sees | [Frame inspection and mathematical checks](Noema/README.md#inspect-a-frame) |
| Render several chapters | [Production guide](Noema/docs/production.md) and [four-chapter project](Noema/examples/production.noema.json) |
| Explore the engine | [Nine Rust crates](Noema/crates/) and [architecture](Noema/README.md#architecture) |

## Historical Fourier benchmark · 0.3.0-dev.2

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
