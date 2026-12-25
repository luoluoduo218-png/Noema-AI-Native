# Noema AI-Native

[**Noema 0.5.2 · Latest release**](https://github.com/luoluoduo218-png/Noema-AI-Native/releases/tag/v0.5.2) · [Source](https://github.com/luoluoduo218-png/Noema-AI-Native/tree/b34706666bf1f9c9688700281734bdbc1a06c39f/Noema) · [Build](#build-from-source) · [Noema vs. Manim](#fourier-benchmark) · [All stress tests](BENCHMARK.md#stress-tests)

Noema is a Rust engine for mathematical animation. A scene can connect a complex number to a circle in space, a changing equation to a plot, or a heat field to a moving 3D surface.

[![Hopf fibration with 108 color-matched points and interlocking circles](gallery/hopf-0.jpg)](gallery/hopf-0.jpg)

## Inside the Hopf fibration

Each point on the left selects a circle on the right. Color tracks the correspondence as the camera passes between the rings. The 30-second Noema 0.4.0 study projects 108 fibers from the three-sphere and resolves their depth per pixel. Its verification log records 173,340 pair checks across 30 samples.

| A linked pair · 00:05 | Inside the fibers · 00:15 | Pulling back · 00:23.5 |
|:---:|:---:|:---:|
| [![Two highlighted Hopf circles crossing at different depths](gallery/hopf-5.jpg)](gallery/hopf-5.jpg) | [![Close view of interwoven cyan, yellow and violet arcs](gallery/hopf-15.jpg)](gallery/hopf-15.jpg) | [![The complete bundle of projected circles from an oblique angle](gallery/hopf-23.5.jpg)](gallery/hopf-23.5.jpg) |

## Forty-Four Years to Meet at Dusk

The film tells the story of a love letter from the OpenAI EIM-1 agent experiment. How can two symbols, “early” and “late,” encode a time to meet?

Each symbol splits the remaining interval in the golden ratio and selects one of the two parts. This recursive subdivision encodes the meeting time in the letter. The film traces how the Fibonacci sequence counts the possible letters of a given duration and how a repeating pattern leads to a limit of 7:30 p.m.

| Counting paths · 05:27 | Iterating a map · 07:25 | Meeting at dusk · 10:25 |
|:---:|:---:|:---:|
| [![Branching paths and the Fibonacci counts for each year](gallery/dusk-327.jpg)](gallery/dusk-327.jpg) | [![Cobweb diagram with the matching table of iterates](gallery/dusk-445.jpg)](gallery/dusk-445.jpg) | [![A clock over a moonlit lake at the end of the lesson](gallery/dusk-625.jpg)](gallery/dusk-625.jpg) |

## Fourier benchmark

**Noema 0.5.2 vs. Manim 0.22.1** · [Methods and measurements](BENCHMARK.md) · [Production CSV](benchmarks/fourier-0.5.2/production-comparison.csv) · [26 stress comparisons](benchmarks/fourier-0.5.2/comparison.csv)

Both runs used the **same animation prompt** and **GPT-6.3 Astra** with **medium reasoning effort**.

In this 11-minute Fourier benchmark, Noema used **39.87% fewer total tokens** and took **24.09% less time** to complete production than Manim. Noema’s recorded export throughput was **3.72×** Manim’s.

Both films cover nine chapters at 1920 × 1080 and 30 fps. Total tokens include cached input, which accounts for nearly all of the difference in token counts. The percentage does not measure cost savings.

| Metric | Noema 0.5.2 | Manim 0.22.1 | Noema relative to Manim |
|---|---:|---:|---:|
| Total tokens | 5,465,299 | 9,089,461 | 39.87% lower |
| Production turn | 17m 33.54s | 23m 07.94s | 24.09% lower |
| Offline frames/s | 215.56 | 58.02 | 3.72× |
| Recorded export (s) | 91.85 | 341.28 | 73.09% lower |
| Output tokens | 42,087 | 51,192 | 17.79% lower |
| Uncached input | 110,045 | 127,386 | 13.61% lower |
| Uncached input + output | 152,132 | 178,578 | 14.81% lower |
| Cached input | 5,313,167 | 8,910,883 | 40.37% lower |
| Peak RSS (MiB) | 1,823.75 | 803.50 | Different sampling scopes |

These are separate Apple M6 productions. Noema includes the final decode check in one command. Manim sums nine chapter jobs and excludes assembly. Encoding presets, scene implementations, background load and memory sampling differed. The ratios describe these runs only.

Of **26 shared stress cases**, Noema had the lower median in **22**. Manim had the lower median on the **32², 64², 128² and 256²** surface grids. At 512², Noema took 5.60 s and Manim 6.40 s. The sums of the 26 medians were **58.03 s** and **102.88 s**, respectively.

| 1,000 circles · 04:34 | 2D Fourier filtering · 07:57 | Heat diffusion · 09:46 |
|:---:|:---:|:---:|
| [![Moving pen at the end of a chain of Fourier circles](gallery/fourier-19.jpg)](gallery/fourier-19.jpg) | [![Moonlit landscape with magnitude, phase, mask and reconstruction](gallery/fourier-33.jpg)](gallery/fourier-33.jpg) | [![Three temperature peaks above a synchronized floor map](gallery/fourier-38.jpg)](gallery/fourier-38.jpg) |

These frames come from the English Noema film. The two showcase films above are separate from the benchmark. Select any frame to inspect the full-resolution image.

[Noema production report](benchmarks/fourier-0.5.2/report.md) · [54 numerical checks](benchmarks/fourier-0.5.2/math.json) · [Historical Manim records](comparison-data/) · [Manim film](https://raw.githubusercontent.com/luoluoduo218-png/Noema-AI-Native/main/comparison-videos/Manim-Fourier.mp4)

## Build from source

Use the [verified 0.5.2 SDK](https://github.com/luoluoduo218-png/Noema-AI-Native/tree/b34706666bf1f9c9688700281734bdbc1a06c39f/Noema) with Rust 1.100.0 and a native linker. MP4 export requires FFmpeg with libx264. The commands below select the exact release source independently of the default branch.

~~~sh
git clone --filter=blob:none --sparse --branch release/0.5.2 https://github.com/luoluoduo218-png/Noema-AI-Native.git
cd Noema-AI-Native
git sparse-checkout set Noema
git checkout --detach b34706666bf1f9c9688700281734bdbc1a06c39f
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
