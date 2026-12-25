# Noema 0.5.2 · Fourier benchmark

**[Download the matching 0.5.2 SDK source](https://github.com/luoluoduo218-png/Noema-AI-Native/archive/b34706666bf1f9c9688700281734bdbc1a06c39f.zip)** · [Browse the verified source](https://github.com/luoluoduo218-png/Noema-AI-Native/tree/b34706666bf1f9c9688700281734bdbc1a06c39f/Noema)

[Open the release and data archive](https://github.com/luoluoduo218-png/Noema-AI-Native/releases/tag/v0.5.2) · [Full report](report.md) · [27 case summaries](stress.csv) · [Individual timings](performance.csv) · [Frame percentiles](chapters.csv)

[**Compare with Manim 0.22.1**](../../BENCHMARK.md) · [Complete-turn token counters](tokens.json) · [Production table](production-comparison.csv) · [Stress results](comparison.csv)

This run compares workloads and two edits of the same 11-minute Noema film on an Apple M6 with 24 GiB unified memory. The cross-framework comparison uses archived Manim data after production. Both edits rendered 19,800 frames at 1920 × 1080, 30 fps. Timings include encoding and decode verification.

| Export | Wall time | Offline frames/s | Sampled peak RSS |
|---|---:|---:|---:|
| First export | 95.10 s | 208.21 | 2,177.66 MiB |
| Final export | 91.85 s | 215.56 | 1,823.75 MiB |

The edits and background load differed. The change in wall time cannot establish a speedup. Reusing the existing master took 0.90 s. All 54 [numerical checks](math.json) passed. The [session counters](usage.json) include cached context. Quota, GPU usage and energy were unavailable.

## What the 81 stress runs tested

Each run exported five seconds at 1080p60, or 300 frames. The original 26 cases ran three times in rotating order. E2 added three runs. All 24,300 stress frames decoded. Each draft and each export had a 180-second timeout. The last columns show the median of three full exports for the largest load in each row. Offline throughput can exceed or fall below the 60 fps playback rate.

| Test | Work per frame | Sizes | Median s | Frames/s |
|---|---|---|---:|---:|
| A | Chain rotating circles and vectors, update centers and endpoint | 100, 500, 1,000, 2,000, 5,000 pairs | 2.65 | 113.31 |
| B | Rebuild a changing modulated sine curve | 1k, 10k, 50k, 100k samples | 1.52 | 197.02 |
| C | Update lit surface geometry, normals and vertex colors | 32², 64², 128², 256², 512² | 5.60 | 53.57 |
| D | Move particles through a radius-dependent rotation field | 1k, 10k, 50k, 100k particles | 2.24 | 134.13 |
| E1 | Move sums, change exponents and transpose a matrix | Four formula rows | 1.24 | 241.43 |
| E2 | Track colored terms through splitting, substitution and regrouping | Four staggered rows | 1.29 | 233.05 |
| F | Apply a changing frequency mask between forward and inverse 2D FFTs | 256², 512², 1024² pixels | 7.56 | 39.68 |
| G | Update moving points, leader lines and text in reserved cells | 10, 50, 100, 200 labels | 1.51 | 198.72 |

At maximum load C and F took longer to render than their five-second playback duration. E uses explicit symbol identities and native math layout. G measures reserved-cell placement with moving endpoints. It does not benchmark a general collision solver. Worker counts vary with the declared scratch memory. Short-run CPU and RSS sampling is approximate. See the report for timing boundaries and review warnings.
