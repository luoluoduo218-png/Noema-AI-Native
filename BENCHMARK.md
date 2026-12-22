# Noema Fourier Benchmark

Two renderers, one 11-minute lesson on Fourier analysis. In the original benchmark, Noema exported nine chapters in **95.95 seconds** and Manim in **341.28 seconds**. Noema delivered **3.56× the offline throughput**. See the [v0.2.1 audit](benchmarks/v0.2.1/audit/) for the complete production turns and the latest measurements.

| English captions · 1080p · 30 fps | Noema | Manim |
|---|---|---|
| Full lesson | [Download · 11:00](https://raw.githubusercontent.com/luoluoduo218-png/Noema-AI-Native/main/Fourier-Noema/noema/output/Fourier-Analysis.mp4) | [Download · 11:00](https://raw.githubusercontent.com/luoluoduo218-png/Noema-AI-Native/main/comparison-videos/Manim-Fourier.mp4) |
| Highlights | [Download · 02:30](https://raw.githubusercontent.com/luoluoduo218-png/Noema-AI-Native/main/Fourier-Noema/comparison/highlights/Noema.mp4) | [Download · 02:36](https://raw.githubusercontent.com/luoluoduo218-png/Noema-AI-Native/main/comparison-videos/Manim-highlights.mp4) |

**Compare the full lessons side by side.** At **03:00**, watch a thousand rotating circles trace a whale. At **07:15**, compare how the two implementations show image filtering. Chapter starts match across the full films. The highlight reels use different cuts. Both films are silent English editions rendered after the original benchmark.

[Quick start](#quick-start) · [Architecture](#architecture) · [Results](#results) · [Fourier scene source](Fourier-Noema/) · [Baseline data](comparison-data/) · [Analysis script](compare.py)

![Frames from the English edition of the Noema Fourier lesson](Fourier-Noema/comparison/screenshots/focus.jpg)

## Quick start

### 1. Recompute the published results

You only need Git and Python 3.10 or later. Allow at least 2 GB for the checkout, plus extra space if you plan to build the renderer.

~~~bash
git clone --depth 1 https://github.com/luoluoduo218-png/Noema-AI-Native.git
cd Noema-AI-Native
python3 compare.py
~~~

The first 26 rows list each case, its median export time in seconds for Manim and Noema, and the speedup. For example, F512 took 9.662 seconds with Manim and 1.156 seconds with Noema, a ratio of 8.36× using unrounded times. CPU, memory and token totals follow.

Run this check before rendering. The script verifies the archived Noema stress clips against their recorded sizes and checks the frame logs. You can find the films in [Noema output](Fourier-Noema/noema/output/) and [Manim comparison videos](comparison-videos/).

### 2. Render your first Noema chapter

On an Apple silicon Mac, install the Xcode command line tools, uv, rustup and FFmpeg with libx264. Start Bash in the repository root. A separate Git worktree keeps generated files away from the published measurements.

~~~bash
git worktree add --detach ../fourier-demo HEAD
cd ../fourier-demo/Fourier-Noema
rustup toolchain install 1.100.0
export RUSTUP_TOOLCHAIN=1.100.0
uv venv --python 3.13
uv pip install --python .venv/bin/python -r requirements.txt
source env.sh
./build.sh
python benchmarks/scripts/run.py preview 1
open noema/scenes/preview1.mp4
~~~

Review the 640 × 360 preview at 3 fps. In the same terminal, export the chapter at 1080p and 30 fps.

~~~bash
python benchmarks/scripts/run.py final 1
open noema/output/final1.mp4
~~~

Replace the chapter number with any value from 1 to 9. To change a scene, find its chapter in [film.rs](Fourier-Noema/noema/source/src/film.rs). After editing Rust code or [captions](Fourier-Noema/shared/subtitles/cues.txt), run `./build.sh` again before previewing. See the [full build guide](Fourier-Noema/README.md#rebuild) for assembly and validation.

### 3. Run the Noema stress suite

From the prepared Fourier-Noema worktree, run the groups sequentially on an idle machine. The commands replace test videos and reports in that worktree. For a quick trial, `python benchmarks/scripts/run.py bench E` runs the formula scene three times. Use a fresh worktree for formal timing because the runner skips existing records.

~~~bash
python benchmarks/scripts/run.py bench BDEG
python benchmarks/scripts/run.py bench ACF
python benchmarks/scripts/summary.py
python benchmarks/scripts/verify.py tests
~~~

Check that all 78 stress jobs succeeded in `benchmarks/raw-data`. The summary can fill missing jobs from historical measurements. Match the new `reports/benchmarks.csv` to the [historical Manim results](comparison-data/stress.csv) by `case`. Divide Manim's `median_s` by Noema's `elapsed_median` to calculate speedup. The root script reproduces the published comparison.

## Architecture

**Noema** computes scene time from the frame index in its [Rust entry point](Fourier-Noema/noema/source/src/main.rs). Each worker builds a separate `Page` and writes drawing commands to a `FrameScene`. Four libraries handle scene representation, mathematical computation, formula layout and CPU rendering. Image panels also use a custom pixel transfer. Rayon processes five frames in parallel and sends ordered RGBA output to FFmpeg with five encoder threads. A render can start at a specified frame. Each batch waits for its slowest frame.

**The Manim baseline** evaluates a Python scene at each frame time, updates objects, draws through the camera and encodes with PyAV. Its stress scenes batch lines and points through ModernGL and use meshes and shaders for surfaces. The point rendering path performed particularly well at 100,000 particles.

**AI-assisted authoring** involved writing scenes, rendering previews, reading numerical checks and revising code. Noema separates [mathematical models](Fourier-Noema/noema/source/src/models.rs), [numerical probes](Fourier-Noema/noema/source/src/probe.rs) and [render jobs](Fourier-Noema/benchmarks/scripts/run.py), so an agent can check a calculation independently of video export. Both projects used validation scripts. With one development session per implementation, the experiment cannot isolate the effect of these interfaces on token use.

## Results

Both original runs report an Apple M6 with 12 CPU cores, 24 GB of unified memory and macOS 27.2.1. Each film comprises 19,800 frames at 1920 × 1080 and 30 fps. Chapter times sum the nine selected exports, including encoding. They exclude authoring, builds, revisions, inspection and assembly.

| Original measurements | Manim | Noema |
|---|---:|---:|
| Total chapter export time | 341.28 s | 95.95 s |
| Offline throughput | 58.02 fps | 206.36 fps |
| Chapters with shorter export times | 0/9 | 9/9 |
| Total time for 78 stress exports | 305.67 s | 204.30 s |
| Cases with shorter median export times | 4/26 | 22/26 |
| Cases reaching 60 fps median throughput | 21/26 | 23/26 |

Offline throughput is the number of frames exported divided by elapsed seconds. At 60 fps, a five-second stress clip exports in five seconds. Playback smoothness and interactive latency require separate measurements.

### CPU and memory

| Nine selected chapters | Manim | Noema |
|---|---:|---:|
| Time-weighted mean CPU utilization | 152.1% | 465.4% |
| Highest sampled resident memory | 803.5 MiB | 1,755.7 MiB |

One fully occupied logical core corresponds to roughly 100%. Manim sampled the Python process through the last frame submission, excluding external Node processes. Noema summed renderer and FFmpeg samples, which can count shared memory twice. Noema used more CPU concurrently and finished the nine exports 245.34 seconds sooner. The different sampling boundaries prevent a direct comparison of total computation or energy efficiency. GPU coverage was incomplete. The experiment did not measure energy, model FLOPs or billing.

[Manim metrics](comparison-data/performance.csv) · [Noema chapters](Fourier-Noema/benchmarks/baseline/reports/chapters.csv) · [Manim environment](comparison-data/environment.json) · [Noema measurement guide](Fourier-Noema/benchmarks/README.md)

### AI development sessions

| Tokens | Manim | Noema |
|---|---:|---:|
| Input | 9,038,269 | 6,657,369 |
| Cached input included above | 8,910,883 | 6,538,127 |
| Uncached input included above | 127,386 | 119,242 |
| Output | 51,192 | 52,512 |
| **Total input and output** | **9,089,461** | **6,709,881** |

Cached input accounts for most of the **2,379,580-token difference**. Output includes reasoning tokens. Both totals exclude the later English editions. Token counts alone cannot establish a proportional reduction in cost or inference compute.

[Manim usage](comparison-data/tokens.json) · [Noema snapshot](Fourier-Noema/reports/usage.json) · [Complete turns](benchmarks/v0.2.1/audit/tokens.csv)

The original Noema snapshot stopped after event 81. This table includes all 83 events.

### Performance by workload

Each case ran three times at 1080p, 60 fps and 300 frames per export. The ranges show the smallest and largest case ratios in each family. A ratio above 1 means Noema finished sooner.

| Family | Scale | Noema wins | Manim time / Noema time |
|---|---|---:|---:|
| A · Epicycles | 100–5,000 circles | 5/5 | 1.48–2.78× |
| B · Animated polylines | 1,000–100,000 points | 4/4 | 1.77–2.20× |
| C · Dynamic surfaces | 32²–512² samples | 3/5 | 0.82–1.08× |
| D · Particles | 1,000–100,000 particles | 2/4 | 0.25–2.53× |
| E · Formula transitions | Five rows | 1/1 | 2.17× |
| F · FFT image filtering | 256²–1,024² pixels | 3/3 | 4.59–9.97× |
| G · Moving labels | 10–200 labels | 4/4 | 2.08–4.49× |

The median of the 26 case ratios was **2.12×**. Dividing total export times gives **1.50×**, since long jobs carry more weight. For D100000, Manim finished in 3.92 seconds and Noema in 15.44 seconds, giving Manim 3.94× the throughput. Manim also led on D50000, C256 and C512.

In 18 cases, Noema's slowest run finished sooner than Manim's fastest. With three runs per case, small differences near parity warrant caution.

[Manim trials](comparison-data/stress.csv) · [Noema summaries](Fourier-Noema/reports/benchmarks.csv)

## Limits and verification

- The original exports used x264 CRF 16 for Manim and CRF 17 for Noema. Assets, captions, geometry and encoder threading differed. Noema could omit subpixel circles in the film and disabled that optimization for stress family A. There was no shared blind quality review or pixel equivalence test.
- Of 76 jobs in the [Manim batch log](comparison-data/order.csv), 47 overlapped Noema jobs in time. The records cannot establish whether they shared a physical machine. Resource contention remains possible. The later English Manim export also ran chapters concurrently, so summing those times would overstate elapsed production time.
- These measurements describe two specific implementations. A controlled follow-up should match assets, quality criteria and encoding settings, alternate runs on an idle host and measure single-threaded, parallel, render-only and end-to-end exports separately.

Run the following from the original checkout to verify the archive and recompute the comparison using the Python standard library.

~~~sh
(cd comparison-data && shasum -a 256 -c SHA256SUMS)
(cd Fourier-Noema && shasum -a 256 -c SHA256SUMS)
python3 compare.py
~~~
