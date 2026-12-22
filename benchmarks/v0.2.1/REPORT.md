# The Magic of Fourier | Noema 0.2.1

The final eleven-minute film contains 19,800 frames, nine indexed chapters and 94 English caption cues. Resolution is 1920 × 1080 at 30 fps. The final MP4 is 82,280,031 bytes. The 152-second selection includes Gibbs, epicycles, winding, image filtering and heat. A 600-frame separate clip issues all thousand circles and vectors during the last construction without the radius cutoff.

## Measured rendering

The retained first runs for the final version sum to **96.257 seconds**, or **205.70 offline frames per second**. The independent repeats sum to **94.873 seconds**. Final assembly took 0.142 seconds. These sums combine the eight unchanged chapters with a replacement for chapter 4. The earlier camera revision took 91.756 and 90.379 seconds across all chapters. Keep these revisions separate. Each final chapter matched its repeat byte for byte. These are first and repeated process runs with no persistent frame cache. No inference about a cold OS cache follows.

| Chapter | First seconds | Repeat seconds | First worker p95, ms | Mean CPU, % of one core |
| --- | ---: | ---: | ---: | ---: |
| Rotation | 6.78 | 6.65 | 7.56 | 911 |
| Harmonics | 7.93 | 7.71 | 12.41 | 842 |
| Gibbs | 6.23 | 5.63 | 15.51 | 853 |
| Epicycles | 18.40 | 18.42 | 16.17 | 801 |
| Winding | 8.73 | 8.77 | 9.30 | 925 |
| Convolution | 6.99 | 7.04 | 15.60 | 869 |
| Imaging | 16.20 | 15.56 | 92.08 | 1,001 |
| Heat | 20.59 | 20.79 | 99.74 | 1,016 |
| Recap | 4.40 | 4.31 | 92.76 | 956 |

Peak sampled aggregate process RSS reached 2,067 MiB on the first pass and 2,073 MiB on the repeat. Separate worker latency and elapsed throughput reflect parallel processing. See [per-run data](performance.csv) and [measurement definitions](data/method.md). The environment was a 12-core Apple M6 with 24 GiB unified memory on macOS 27.3. GPU utilization, device-specific memory, energy and isolated encoding time are N/A.

## Independent stresses

The [full table](stress-summary.csv) gives ranges for all 27 settings. All 81 retained outputs decoded to exactly 300 frames each at 60 fps, including the supplemental E2 exercise. The following figures are medians of three runs. Fixed timeout was 180 seconds per trial. Cases used rotated ordering, with replacements and supplementary trials run separately. Timing includes startup, FFmpeg and polling latency. Short tests are sensitive to scheduling.

| Case | Work | Seconds | Offline fps |
| --- | --- | ---: | ---: |
| A | 5,000 epicycles | 1.636 | 183.3 |
| B | 100,000 curve samples | 1.502 | 199.7 |
| C | 512 × 512 lit mesh | 6.099 | 49.2 |
| D | 100,000 particles | 7.867 | 38.1 |
| E2 | Indexed terms and matrix substitutions | 1.267 | 236.8 |
| F | 1,024 × 1,024 FFT filter | 2.244 | 133.7 |
| G | 200 labeled points | 1.263 | 237.5 |

The large mesh and particle cases ran below the requested playback rate. Offline encoding retained all frames. C512 reached 5,257 MiB of summed RSS. A includes subpixel strokes and a 33-point approximation per circle. B samples a smooth signal even when the curve is oversampled by many orders of magnitude. G uses separated cells and stable anchors. It does not test arbitrary free-moving label collisions.

## Verification and construction

[See the earlier English edition and its frame gallery](../../README.md#fourier-benchmark)

[Independent checks](tests/validation.json) compare Rust probes with NumPy, closed forms and a piecewise antiderivative. The Gibbs excess at 1,000 odd terms is **8.948991% of a jump of two**. The 1,000-term whale RMS distance is **0.00005219** in the normalized complex plane. The maximum convolution discrepancy was 0.00000245 or less. Full 512-square round trip error was below 1.1e-14. The boundary and modal decay tests passed. The heat solution evaluates a finite sine expansion directly and has no time-stepping stability restriction. Checks cover selected numerical states and one complete image. Pixel review is separate.

The original whale uses cubic segments sampled at 256 intervals each, then 8,192 uniform arc-length samples. The constant term places the center. Remaining signed frequencies are sorted by decreasing magnitude. The main camera suppresses subpixel circle strokes below 0.65 viewport units while retaining the full sum. The trace uses an inverse FFT of the selected coefficients. In the native scene client the key dependencies are explicit.

~~~rust
let z = chain(&co[..=n], u);
let last = z[n];
~~~

The 2D image experiment uses a procedural lake and crescent. It centers frequency coordinates for display, applies symmetric masks to unshifted complex data, and normalizes the inverse in both axes. Phase exchange blends complex coefficients toward the new spectrum. Measurements use unclipped values. The heat plate uses a 128-square depth-tested mesh with evolving normals plus an adjacent quantized contour map. The 3D frequency view is an analytic orthographic projection. The actual spectral estimate comes from 2,048 samples of a one-second complex mean. A positive-frequency sine contributes negative imaginary amplitude. The one-sided amplitude doubles the magnitude for positive integer bins.

## Scope and cost

Noema's Rust crates supply FFTs, complex operations, glyph outlines, frame objects, CPU painting, depth-tested lighting and parallel H.264 export. The client supplies the storyboard, mathematical scene logic, camera transforms, layouts, tracked leaders and grayscale display. The pixel mapping writes scalar tiles into Noema's RGBA buffer after the vector pass. No other animation framework or precomputed frame sequence was used. The reference formulas are in [LaTeX](source/equations.tex). Screen math uses Noema's native Typst layout. Captions replace speech. Transitions include cuts and explicit object motion. Formula matching and label placement are hand-authored. See [visual checks](review/checks.json).

The [cost ledger](data/cost.json) records measured phases and individual source sizes. Initial setup through the first production launch took 514 seconds, including overlapping development and stress work. Timed application attempts consumed 458.24 summed process-wall seconds including retired renders. Assembly, compilation, verification, previews outside the runner and report work are separate. Exclusive reading, coding, debugging and polishing time is N/A. The 1,037-line film module and 469-line shared Rust driver are custom application work. Core modifications total zero lines. The selected source and script files contain 24,639 tokens using o200k_base. This file-size metric omits dialogue, retries, tool definitions, reasoning and returned data. The completed [Codex audit](audit/README.md) records 12,252,121 total tokens, including 12,125,125 cached input, 87,841 uncached input and 39,155 output. Accelerator compute and Codex quota remain N/A.

Fourteen timed starts exited with signal 9 during an executable replacement. The exact OS cause is unconfirmed. Atomic replacement resolved subsequent starts. A separate invalid zero-duration smoke invocation was rejected. Both are counted. Untimed launch checks, one compile error from mixed numeric types, a report serialization error, literal subscript formatting, camera tracking and the A origin correction were handled during development. Original A measurements used the viewport center for the first vector and were replaced with DC-anchored measurements. The original zoom multiplied an interpolated focus by scale twice. Both revisions are retained. Development jobs and normal system activity may have affected the timings.

No Manim material was opened or rendered during production. The subsequent audit compares archived measurements. The experiment cannot establish relative token use, cost, speed, memory, image quality, maintainability or superiority against another engine. It measures the native Noema client on this device. It does not measure the cost of using the compact sketch interface for this long film. [Engineering priorities](ROADMAP.md) distinguish client fixes from proposals for the core.
