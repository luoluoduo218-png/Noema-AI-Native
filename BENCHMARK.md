# Fourier benchmark

Both runs used **ChatGPT 6.3 Astra** with **medium reasoning effort**.

[Noema 0.3.0-dev.2](Noema/) and Manim 0.22.1 each produced an eleven-minute Fourier lesson at 1920 × 1080, 30 fps. Noema exported the nine chapters in **90.24 s** against **341.28 s** for Manim. That is **3.78× the throughput** and **73.56% less export time**.

[Production comparison](README.md#fourier-benchmark) · [Noema study](benchmarks/v0.3.0-dev.2/) · [Manim data](comparison-data/) · [Verification script](compare.py)

## Stress tests

**Noema had the lower median in all 26 shared cases.** Each trial exported 300 frames at 1080p and 60 fps. Each row shows the median of three wall times per implementation. The last column divides Manim time by Noema time before rounding.

| Case | Workload | Noema (s) | Manim (s) | Speedup |
|---|---|---:|---:|---:|
| A100 | Rotating vectors | 1.259 | 2.622 | **2.08×** |
| A500 | Rotating vectors | 1.259 | 2.570 | **2.04×** |
| A1000 | Rotating vectors | 1.377 | 2.696 | **1.96×** |
| A2000 | Rotating vectors | 1.621 | 2.699 | **1.67×** |
| A5000 | Rotating vectors | 2.380 | 2.930 | **1.23×** |
| B1000 | Curve points | 1.417 | 2.700 | **1.90×** |
| B10000 | Curve points | 1.410 | 2.780 | **1.97×** |
| B50000 | Curve points | 1.549 | 2.755 | **1.78×** |
| B100000 | Curve points | 1.558 | 3.067 | **1.97×** |
| C32 | Heat grid | 1.783 | 2.659 | **1.49×** |
| C64 | Heat grid | 1.820 | 2.820 | **1.55×** |
| C128 | Heat grid | 1.919 | 3.052 | **1.59×** |
| C256 | Heat grid | 2.152 | 3.673 | **1.71×** |
| C512 | Heat grid | 3.031 | 6.401 | **2.11×** |
| D1000 | Particles | 1.538 | 2.640 | **1.72×** |
| D10000 | Particles | 2.029 | 2.860 | **1.41×** |
| D50000 | Particles | 2.250 | 3.465 | **1.54×** |
| D100000 | Particles | 2.290 | 3.923 | **1.71×** |
| E1 | Formula transition | 1.313 | 2.040 | **1.55×** |
| F256 | Image transform | 1.569 | 9.423 | **6.01×** |
| F512 | Image transform | 1.552 | 9.662 | **6.23×** |
| F1024 | Image transform | 1.991 | 12.039 | **6.05×** |
| G10 | Labels | 1.166 | 1.538 | **1.32×** |
| G50 | Labels | 1.191 | 2.586 | **2.17×** |
| G100 | Labels | 1.311 | 3.654 | **2.79×** |
| G200 | Labels | 1.529 | 5.625 | **3.68×** |

Across the 26 cases, the sum of medians was **44.26 s** for Noema and **102.88 s** for Manim, a **56.97% reduction**. This statistic weights longer exports more heavily. The largest ratio was **6.23×** on F512. The narrowest was **1.23×** on A5000.

Noema completed 84 stress exports. The comparison uses 78 per framework. Two additional Noema formula variants, E2 and E3, have no matching Manim trials. E1 measured the original transition, which had a text overlap. See the [visual review](benchmarks/v0.3.0-dev.2/reports/visual-comparison.md) for the revisions.

[Paired medians](benchmarks/v0.3.0-dev.2/reports/comparison.csv) · [Noema runs](benchmarks/v0.3.0-dev.2/reports/performance.csv) · [Manim runs](comparison-data/performance.csv)

## Production measurements

Each implementation has one complete Codex production turn. The [85 Noema events](benchmarks/v0.3.0-dev.2/reports/noema-events.csv) and [112 Manim events](benchmarks/v0.3.0-dev.2/reports/manim-events.csv) contain only timestamps and usage counts. Output includes reasoning. Uncached input subtracts cached input. Total tokens include the cache. These counts do not measure billing or energy.

Production took 996.071 seconds for Noema and 1,387.940 seconds for Manim, including the final response. The Noema report’s 16m 08s interval starts at project setup and stops at its reporting checkpoint. All percentages use unrounded values.

For Noema, take the last successful export of each chapter. For Manim, take the nine original full exports. Divide 19,800 by the sum of chapter times for offline throughput. This excludes previews, earlier attempts and film assembly. Playback remains 30 fps.

The [Noema run](benchmarks/v0.3.0-dev.2/reports/environment.json) and [historical Manim run](comparison-data/environment.json) used Apple M6 hardware. Scene code, encoders, system load and software versions differed. The original Manim jobs overlapped other work. The figures describe the recorded productions and do not isolate renderer performance or rank visual quality.

## Reproduce the comparison

From the repository root, run the following with Python 3.10 or newer. The script reads the committed data without rendering or installing packages.

~~~sh
python3 compare.py
~~~

It checks token events, all 19,800 frame timestamps, adjacent frame hashes, 33 numerical results and 84 stress clip records before reporting the two sets of timings. See the [build instructions](benchmarks/v0.3.0-dev.2/#reproduce-the-film) to render Noema locally.
