# Fourier benchmark

[Noema 0.5.2 study](benchmarks/fourier-0.5.2/) · [Manim 0.22.1 baseline](comparison-data/) · [Reproduction script](compare.py)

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

## Production measurements

The Noema session ran on December 25, 2026, and the archived Manim session on December 16, 2026. The comparison was assembled after the independent Noema production. No Manim scenes were rerendered. Each complete turn includes the final reply and excludes follow-up publication work. The two model configurations were not independently matched.

- **Tokens.** All [77 Noema events](benchmarks/fourier-0.5.2/events.csv) and [112 Manim events](comparison-data/manim-events.csv) sum to their respective [Noema](benchmarks/fourier-0.5.2/tokens.json) and [Manim](comparison-data/tokens.json) counters. The earlier [Noema snapshot](benchmarks/fourier-0.5.2/usage.json) stopped before the final reply at 40,584 output tokens. The complete turn ended at 42,087. Reasoning is included once. Cached tokens count toward total context processed. Neither price nor quota can be inferred.
- **Time.** Noema reached its first complete export at approximately 734.6 s. The final master finished at approximately 908.3 s. The complete turn lasted 1,053.540 s including checks and reporting. The corresponding Manim turn lasted 1,387.940 s. Noema stress tests overlapped other work. Do not add these intervals.
- **Export.** The table uses the full 91.85 s export of the delivered Noema film. The earlier 95.10 s export is listed separately in the [run report](benchmarks/fourier-0.5.2/report.md). The 0.90 s cached retrieval and the separate highlight reel are excluded. The throughput denominator uses 19,800 frames. Noema used FFmpeg libx264 fast, Manim used PyAV libx264 veryfast, both at CRF 16 with yuv420p.
- **Memory.** Noema reports sampled summed RSS across the command and its descendants at approximately 0.4 s intervals. Shared pages may be counted more than once. Manim records the maximum reported chapter RSS. These values cannot establish which engine requires less memory.

[Export records](benchmarks/fourier-0.5.2/performance.csv) · [Manim jobs](comparison-data/performance.csv) · [Noema environment](benchmarks/fourier-0.5.2/environment.json) · [Manim environment](comparison-data/environment.json)

## Chapters

| # | Chapter | Frames | Noema stream s | Manim job s |
|---:|---|---:|---:|---:|
| 1 | Rotation | 1,800 | 6.308 | 16.503 |
| 2 | Addition | 2,100 | 7.191 | 20.235 |
| 3 | Gibbs | 1,500 | 5.213 | 17.686 |
| 4 | Orbits | 3,600 | 14.532 | 92.778 |
| 5 | Frequency | 2,250 | 8.496 | 31.341 |
| 6 | Convolution | 1,800 | 6.028 | 17.657 |
| 7 | Image | 2,550 | 12.650 | 85.006 |
| 8 | Heat | 3,300 | 20.364 | 51.935 |
| 9 | Return | 900 | 4.859 | 8.141 |
| | **Total** | **19,800** | **85.640** | **341.284** |

Noema's per-chapter stream timers omit command overhead and final verification. The headline uses the full **91.852 s** command. The historical Manim records contain separate chapter jobs. The two columns have different boundaries. [Unrounded chapter data](benchmarks/fourier-0.5.2/chapter-comparison.csv) · [Frame percentiles](benchmarks/fourier-0.5.2/chapters.csv)

## Stress tests

Of **26 shared stress cases**, Noema had the lower median in **22**. Manim had the lower median on the **32², 64², 128² and 256²** surface grids. At 512², Noema took 5.60 s and Manim 6.40 s. The sums of the 26 medians were **58.03 s** and **102.88 s**, respectively. That is a **43.59%** lower sum for Noema. This statistic gives more weight to slow cases. Small differences, especially the 0.018 s gap on C256, should be read alongside the three-run ranges.

| Case | Workload | Noema median s | Manim median s | Manim / Noema | Lower median |
|---|---|---:|---:|---:|---|
| A100 | Circles and vectors | 1.260 | 2.622 | 2.081× | Noema |
| A500 | Circles and vectors | 1.358 | 2.570 | 1.892× | Noema |
| A1000 | Circles and vectors | 1.526 | 2.696 | 1.767× | Noema |
| A2000 | Circles and vectors | 1.776 | 2.699 | 1.519× | Noema |
| A5000 | Circles and vectors | 2.648 | 2.930 | 1.107× | Noema |
| B1000 | Curve samples | 1.373 | 2.700 | 1.966× | Noema |
| B10000 | Curve samples | 1.405 | 2.780 | 1.978× | Noema |
| B50000 | Curve samples | 1.464 | 2.755 | 1.881× | Noema |
| B100000 | Curve samples | 1.523 | 3.067 | 2.014× | Noema |
| C32 | Lit grid | 2.779 | 2.659 | 0.957× | **Manim** |
| C64 | Lit grid | 2.864 | 2.820 | 0.985× | **Manim** |
| C128 | Lit grid | 3.138 | 3.052 | 0.973× | **Manim** |
| C256 | Lit grid | 3.691 | 3.673 | 0.995× | **Manim** |
| C512 | Lit grid | 5.600 | 6.401 | 1.143× | Noema |
| D1000 | Particles | 1.561 | 2.640 | 1.691× | Noema |
| D10000 | Particles | 2.073 | 2.860 | 1.380× | Noema |
| D50000 | Particles | 2.303 | 3.465 | 1.504× | Noema |
| D100000 | Particles | 2.237 | 3.923 | 1.754× | Noema |
| E1 | Formula transition | 1.243 | 2.040 | 1.642× | Noema |
| F256 | 2D FFT | 1.543 | 9.423 | 6.106× | Noema |
| F512 | 2D FFT | 1.887 | 9.662 | 5.119× | Noema |
| F1024 | 2D FFT | 7.561 | 12.039 | 1.592× | Noema |
| G10 | Tracked labels | 1.147 | 1.538 | 1.341× | Noema |
| G50 | Tracked labels | 1.217 | 2.586 | 2.124× | Noema |
| G100 | Tracked labels | 1.340 | 3.654 | 2.726× | Noema |
| G200 | Tracked labels | 1.510 | 5.625 | 3.726× | Noema |

Each case exported 300 frames at 1080p60 three times per implementation. Ratios use unrounded medians. The [paired CSV](benchmarks/fourier-0.5.2/comparison.csv) includes min and max times. E2 adds three Noema-only formula trials, bringing its total to 81. It is excluded from the 78 pairs of case and repeat slots. The same identifiers indicate comparable workload sizes. They do not guarantee identical geometry, renderer settings, cache state or label layout. Noema C uses a changing sinusoidal mesh, and G assigns reserved cells. The largest FFT test performs a forward transform, changing mask and inverse transform every frame.

[Noema stress summary](benchmarks/fourier-0.5.2/stress.csv) · [Manim stress summary](comparison-data/stress.csv) · [Implementation notes](benchmarks/fourier-0.5.2/report.md) · [Visual review](benchmarks/fourier-0.5.2/visual-comparison.md)

## Reproduce the comparison

Run `python3 compare.py` from the repository root using Python 3.10 or newer. The script validates all token counts, chapter frame totals, three-run medians, the 54 recorded numerical checks and the decoded continuity summary. It checks the committed comparison CSVs without rendering. Run `python3 compare.py --write` to regenerate the three derived CSVs. The older Noema study is retained as an archive and does not enter any current calculation.
