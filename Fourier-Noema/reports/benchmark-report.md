# Fourier Analysis — Noema production report

## What this release measures

This is the English edition of an eleven-minute educational animation. It uses the original mathematical inputs, timing, palette and Noema scene code with English captions throughout. The master contains 19,800 frames at 1920 by 1080 and 30 fps. A separate 150-second reel contains 4,500 frames. Both are silent.

The nine newly rendered chapters took **116.250 seconds** in total, including process startup and encoding. This corresponds to **170.3 frames per second** of offline throughput, or **5.87 ms per delivered frame**. The nine low-resolution previews took another 6.199 seconds. Assembly took 0.14 seconds and the highlight encode took 12.66 seconds. These timings exclude visual inspection, file packaging and the original development session.

![English edition detail views](../comparison/screenshots/focus.jpg)

| Measurement | English production | Original production |
|---|---:|---:|
| Selected chapters | 9 | 9 |
| Selected frames | 19,800 | 19,800 |
| Selected chapter time | 116.250 s | 95.949 s |
| Mean aggregate CPU | 447.4% | 465.4% |
| Peak aggregate CPU | 716.4% | 684.9% |
| Time-weighted mean aggregate RSS | 847.3 MiB | 886.9 MiB |
| Peak aggregate RSS | 1,754.3 MiB | 1,755.7 MiB |
| Operating system | macOS 27.3 | macOS 27.2.1 |

The operating system, background activity and caption lengths differed between sessions. The table records two production runs. It cannot isolate a language effect or support a comparison with another animation framework. The original session included 155 measured jobs, 83,460 delivered frames and 496.311 seconds of supervised wall time, including revisions and stress runs. The English session recorded 18 new preview and final jobs. See [current results](totals.json), [original results](../benchmarks/baseline/reports/totals.json) and [definitions](../benchmarks/README.md).

The first release build took 60.71 seconds. A second build overlapped the first and waited on Cargo's lock. Its 13.29 seconds must not be added as independent work. The original dependency build took 43.02 seconds. No separate timers isolated authoring, reading, debugging or visual design. Host GPU utilization, true physical memory attribution, energy and independent codec time are unavailable.

## AI usage carried over from the original run

| Counter | Recorded tokens |
|---|---:|
| Input | 6,399,902 |
| Cached input, included in input | 6,281,987 |
| Uncached input | 117,915 |
| Output | 51,538 |
| Reasoning output, included in output | 1,793 |
| **Total** | **6,451,440** |

These are cumulative counters from the original session's last recorded snapshot at 2026-12-16 01:08:45.911 UTC. They exclude the English edition work and subsequent messages. No estimate of model FLOPs, account quota or monetary cost was made. See [usage](usage.json) and [snapshot history](token-snapshots.json).

## How the film works

The release bundles the four Noema Rust libraries used by the scene program, pinned fonts and the project lockfile. The distribution uses English text in a layout test fixture. The production algorithms are unchanged. Noema supplies the scene primitives, vector assets, math layout, complex arithmetic, Fourier transforms, depth testing and CPU renderer. Project code handles time functions, camera projection, label placement, scene composition and measurement. The image panels use a custom pixel transfer after vector rendering, following the approach of the native image component. No precomputed frame sequences drive the animation.

1. **Rotation.** The angle drives the vector, its two projections, the numeric coordinates and the wave traces. Reversal, frequency changes and phase shifts use the same continuous angle function.
2. **Square wave.** Odd harmonics sum at a moving sample position. The full-period curve uses an 8,192-point inverse FFT. Local views evaluate the finite trigonometric sum. Parseval's identity gives the period RMS error.
3. **Gibbs overshoot.** With N odd harmonics the first peak lies at π/(2N). The relative overshoot is the excess above one divided by the jump of two. Its limit is Si(π)/π − 1/2, approximately 8.949%. An early baseline assertion conflated a finite sum with the limiting value. The verification now checks finite values, the leading correction and the extrapolated limit separately.
4. **Drawing a whale.** A closed path is sampled at 16,384 equally spaced arc lengths, centered and scaled to unit maximum radius. DC is separate. The 1,000 largest nonzero terms contain 498 negative and 502 positive frequencies. The normalized RMS distance is 0.0000538595. The main scene may hide subpixel circles while retaining every mathematical link. Test A disables that culling.
5. **Frequency analysis.** Three-dimensional curves illustrate the known components. The actual complex average uses 1,536 midpoint samples over one second. The values at 2, 5 and 9 Hz are −0.5i, −0.3i and 0.15. For these real sinusoids the positive-frequency magnitudes double to 1, 0.6 and 0.3.
6. **Convolution.** The rectangular pulse has width 2.5. The triangle has unit height, center 0.68 and half-width 1.08. A piecewise antiderivative gives the overlap area. Independent quadrature checks 71 shifts. Each frequency-domain row uses its own vertical scale and displays the measured magnitude.
7. **Images.** The 512 by 512 transforms use an unscaled forward FFT and an inverse divided by the length along each axis. The display centers the spectrum. Signed bins determine circular masks and conjugate pairs. The output uses gray zero with double gain for high-pass data and automatic contrast for a single pair. RMS uses unclipped data. The landscape height mesh uses 128 samples per axis.
8. **Heat flow.** Both domains have fixed zero boundaries and diffusivity 0.14. Three separable packets of 18 by 18 sine modes evolve on a 128 by 128 grid. Each mode decays exponentially with the sum of its squared spatial frequencies. Geometry, finite-difference normals, color, contours and the lower heat map are updated together. Five independent DST-I checks give zero boundary error and decreasing squared grid norm, from 883.644 at time zero to 0.00658 at time two.
9. **Recap.** The scenes are evaluated again with short fades, ending at the unit circle. The transitions do not match individual vertices between unrelated models.

The standard formulas are provided in [LaTeX](../shared/mathematics/formulas.tex). On screen, Noema uses its own Typst-based formula layout. The [validation results](validation.json) cover 33 numerical checks. The path verification shares the arc-length samples with the renderer and therefore does not independently validate the SVG parser.

### Example from the epicycle scene

```rust
let next = z + c * C::cis(f as f64 * TAU * q);
links.push((z, next, c.magnitude()));
z = next;
trace[f.rem_euclid(N as i32) as usize] = c.scale(N as f64)
```

Each term starts at the previous endpoint. The signed frequency controls the direction, while the wrapped index locates the corresponding inverse FFT bin. See [models.rs](../noema/source/src/models.rs).

## Stress-test findings

The 78 selected clips are from the original benchmark. All 26 configurations were run three times at 60 fps for five seconds. The original median throughput was about 152 frames/s for 5,000 linked circles, 192 for a 100,000-point curve, 38.4 for a 512 by 512 surface, 19.4 for 100,000 particles and 114.4 for a 1024 by 1024 FFT. The last two geometric workloads with low throughput still exported complete 60 fps video. The file playback rate does not describe rendering speed.

The surface workload had much higher peak memory than the other cases. Particle throughput declined sharply as the number of separate circle objects grew. The measurements combine object creation, rasterization and downstream work. Isolating the causes requires separate controlled experiments. The equation test uses manual symbol correspondence and the label test reserves separate cells. Neither establishes a general solution for arbitrary formulas or crowded layouts.

See [all case medians and ranges](tables.md), [original per-job data](../benchmarks/baseline/reports/performance.csv), [archived cases](../benchmarks/baseline/reports/archived.csv) and [the roadmap](noema-improvement-roadmap.md).
