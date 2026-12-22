# Fourier’s Magic — Noema production study

A subsequent [two-run comparison](../../../BENCHMARK.md) adds [Codex usage records](tokens.json) collected after this report.

The deliverable is an eleven-minute, nine-chapter silent film with English explanations. This run evaluates the installed Noema 0.3.0-dev.2 development build only. No other experiment was used as a baseline. The local Rust libraries supplied the renderer and mathematical primitives. There were no edits to the engine, custom shaders or external animation renderers.

## What the measurements establish

The nine selected production exports took **90.243 seconds** of cumulative process wall time including sampling overhead, for 19,800 frames. Throughput was **219.4 frames per second** at 1920 × 1080. Playback is 30 fps. The internal export timers total 89.202 seconds. The highest sampled chapter process-tree RSS was **1,678,639,104 bytes**, during the heat chapter. Stream-copy assembly took 0.122 seconds. This timing excludes development, previous renders, stress tests and quality checks.

The original 26 test levels produced 78 successful 300-frame exports. Each clip is five seconds at 60 fps. The additional formula variants are tracked separately. Success measures export completion. A successful render can contain a layout defect.

- Raising the uncropped chain from 100 to 5,000 rotating terms raised the median wall time from 1.259 to 2.380 seconds. All terms are evaluated and submitted. Tiny geometry can still vanish under rasterization.
- The 100,000-point curve took 1.558 seconds versus 1.417 seconds at 1,000 points. Both sample the same smooth function. The ratio includes process and video overhead, so it cannot establish the cost of drawing one segment.
- Increasing the heat grid from 32² to 512² raised the median from 1.783 to 3.031 seconds. Each frame updates five modes, colors, view coordinates and the lit mesh. The 512² case still exceeded 60 fps offline.
- The 100,000-particle batch reached 131.0 fps. The 1024² inverse transform and image display reached 150.7 fps. A 200-label grid reached 196.2 fps. Their individual workloads differ, so these numbers do not rank underlying primitives.

See [all chapter and stress tables](tables.md), [per-run metrics](performance.csv), [ranges](stress.csv) and [raw chronological rows](runs.jsonl). The latter retains superseded runs. Each raw row can be identified by start time, case and pass. The latest numbered chapter is the selected version.

## Methods and limitations

The hardware inventory is in [host.txt](host.txt). The machine used the CPU renderer with six workers and libx264 fast CRF 16. The process-level memory allowance for streaming buffers is distinct from full process-tree RSS. A single job ran at a time. The suite used forward, reverse and forward orders. Timeouts were set at 180 seconds per stress job before testing. A fresh process initializes assets and FFT models lazily. OS file caches and thermal state were uncontrolled. Pass 1 is the first invocation in the suite and passes 2 and 3 are repeat launches. They do not constitute controlled cold and hot OS caches.

Each logs/KEY.csv row gives the word frame, zero-based index, scene construction seconds, drawing seconds and monotonic elapsed seconds at the end of drawing. Workers finish out of order. The percentiles describe the sum of the first two durations for a callback. They exclude output blocking and the opening and closing fades. Scene construction includes numerical work, typesetting and layout. Drawing includes preparation of raster paths. Per-job JSON supplies stream workers, slots, first completed pipe write, aggregate worker time, pipe write time, elapsed streaming and full export time. Several clocks overlap. Pipe write time includes backpressure. It cannot isolate video encoding. The raw samples contain elapsed seconds, summed process RSS in bytes and summed CPU percentage. Sampling every 100 ms can miss short spikes or double-count shared mappings. A first CPU sample can be zero. One fully used core corresponds to 100 percent.

At the reporting checkpoint, quota debits, model compute, model energy, GPU utilization, process-specific unified memory, separate math-only time, isolated startup, isolated codec cost, cache-generation time and peak temporary storage are **N/A**. The session supplied no reliable meters for these fields. No proxy converts lines of code or elapsed time into model usage. The source inventory and observed timestamps are in summary.json. Automated per-job measurements cover production and stress runs. Preview stream reports survive for the most recent version of each chapter. Superseded previews were overwritten, so an exact all-inclusive preview cost is unavailable.

## Engineering observations

The film uses the library interface because the short project manifest components did not expose this combination of synchronized plots, custom camera tracking, FFT masks, temperature probes and captions. This incurred substantial application code. The engine supplied the following reusable operations.

```rust
let coef = &h[..=n];
let chain = chain(coef, u);
let tip = *chain.last().unwrap();
```

The whale path uses 8,192 arc-length samples. DC is retained separately. The remaining coefficients are ranked by modulus with signed index as the tie breaker. The trace is recomputed from a truncated inverse transform, then cut at the moving pen. The displayed RMS is the norm of the omitted coefficients. All 1,000 terms contribute even when the drawing omits circles below 0.46 scene units. See src/whale.rs. The A1000 stress file disables that omission.

```rust
p.add(Shape::lit_grid([n, n], vertices, colors).unwrap(), W);
```

The plate uses a square with zero Dirichlet edges, diffusivity 0.01 and five separable sine modes. Vertex geometry and albedo are rebuilt. Native grid lighting derives the normals. The linked side map uses eight relative contour bands. The two sampled values use the nearest row to the midline. The rod and plate occupy different sections of the timeline. See src/heat.rs.

The native layout engine uses Typst mathematical input and the bundled math font. Equivalent LaTeX is supplied in the mathematical notes. A literal TeX compiler was not used. Formula motion here is explicit per-group placement. Stable cue slots and fixed label cells reduce overlap but do not provide a general dynamic collision solver. Layout and camera logic reside in lesson code. Native feedback is strong for compilation errors, while visual faults required rendered checks. The film uses explicit cuts for some changes of mathematical representation. It does not continuously morph every object.

No conclusions about relative agent suitability, development cost, model use, memory, throughput, 3D quality, formula matching, maintainability or long-term extensibility versus Manim are supported by a Noema-only run. The observed strengths are reusable numerical primitives, native frame streaming and low-friction mesh updates. The implementation cost is visible in the source inventory, particularly the custom camera, layout, timeline and monitoring code. See the [roadmap](noema-improvement-roadmap.md).

## Numerical evidence

The [33 checks](math.json) use the actual Noema probes and independent NumPy, SciPy, quadrature or closed-form references. At 1,000 odd terms the first peak is 1.17897982781086 at 0.001570796326795 radians. Its overshoot as a fraction of a two-unit jump differs from the limiting fraction by 4.17 × 10⁻⁸. The 1,000-circle reconstruction RMS is 0.0276723291 scene units. At 2, 5 and 9 Hz the one-second complex means are −0.5i, −0.3i and 0.15. The full 512² inverse transform has RMS error 1.38 × 10⁻¹⁵. All six sampled plate states have exactly zero edges and non-increasing squared norm. These are sampled numerical tests, not a proof of all rendered pixels.

![Whale reconstruction](../screens/4-4.png)

![Spatial frequencies](../screens/7-4.png)

![Heat diffusion](../screens/8-4.png)

## Cost ledger and recovery

The first recorded setup timestamp was 12:54:27 UTC on 22 December 2026. The host snapshot ended at 12:55:03. Preparation included reading the local skill and API examples, creating the isolated directory, and installing the Python environment. The initial release build reported 37.85 seconds and overlapped authoring. Chapter 1 first entered the monitored pipeline at the timestamp in runs.jsonl. By 13:03:03 the first nine chapter files existed. The initial stress sequence ended at 13:05:17. Validation and visual changes overlapped those jobs. Selected chapter revisions ended at 13:06:57, and the last supplemental stress job ended at 13:08:53. The final progress entry records the reporting checkpoint. These intervals measure elapsed session time. Separate active reading, coding, debugging and visual editing times are N/A because these activities overlapped and were not independently instrumented.

There were two recorded Rust compile errors during scene development, a missing collection type and a missing closing delimiter. A one-off revision script also stopped on an unmatched edit and was corrected manually. These did not cause production export failures. Camera tracking, projected bounds, formula placement, phase labeling, explanatory timing, the closing montage and visual hierarchy received revisions. Seven chapter exports were superseded. The original set and superseded exports are included in the measured costs. The ledger has 100 monitored processes, including 16 chapter exports and 84 stress jobs. Combined wall time is 301.280 seconds, of which 142.146 seconds went to the stress suite. The full delivery, screenshot extraction and SHA-256 decode check took 107.689 seconds separately. No charge is inferred for unmetered AI compute. There were zero core extension lines. Source counts include test harnesses separately by path.

The first 78 stress exports were followed by three E2 and three E3 trials. The median E3 wall time was 1.256 seconds. It uses explicit groups in nine cells and does not benchmark automatic symbolic matching. All 84 exports passed container timing checks. The final visual review and measurement limits are in [the inspection record](visual-comparison.md). The chapter model, standard LaTeX and input conventions are in [the mathematical storyboard](mathematics.md).
