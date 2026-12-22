# Fourier production audit

Each column covers one complete production turn with gpt-6.3-astra. The Noema 0.2.1 turn ran from 10:25:49 to 10:43:31 UTC on December 22, 2026. The measurements exclude engine development and the subsequent audit.

| Completed production turn | Manim | Noema 0.1.0 | Noema 0.2.1 |
|---|---:|---:|---:|
| Usage events | 112 | 83 | 81 |
| Input | 9,038,269 | 6,657,369 | 12,212,966 |
| Cached input | 8,910,883 | 6,538,127 | 12,125,125 |
| Uncached input | 127,386 | 119,242 | 87,841 |
| Output | 51,192 | 52,512 | 39,155 |
| Reasoning within output | 3,780 | 1,809 | 3,296 |
| Total tokens | 9,089,461 | 6,709,881 |  |
| Turn wall seconds | 1,387.94 | 1,285.71 | 1,062.63 |

Each `last_token_usage` record matches the difference between successive `total_token_usage` counters. The earlier Noema 0.1.0 snapshot ended at event 81 of 83. This table includes both remaining events.

Output includes tool calls, reasoning and responses. Noema 0.2.1 used **25.44% fewer output tokens** than Noema 0.1.0 and **23.51% fewer** than Manim. The film uses the Rust API. The [compact sketch examples](../../../Noema/docs/v0.2.1.md) measure a separate task.

## Rendering

| Nine chapters, 19,800 frames | Seconds | Relative throughput of Noema 0.2.1 |
|---|---:|---:|
| Manim original | 341.28 | 3.55x |
| Noema original | 95.95 | 0.997x |
| Manim English re-export | 551.48 | 5.73x |
| Noema English re-export | 116.25 | 1.21x |
| Noema 0.2.1 English | 96.26 | 1.00x |

Noema 0.2.1 reduced export time by 17.20% relative to the Noema 0.1.0 English re-export and by 71.80% relative to the original Manim export. Against original Noema the heat chapter dropped from 28.71 to 20.59 seconds but the whale increased from 15.61 to 18.40. Weighted CPU rose from 465% to 918% and peak sampled RSS from 1,756 to 2,067 MiB. CPU coverage differs for Manim. Timings exclude assembly. The new repeat took 94.87 seconds.

Across 26 shared stress names, the new median was lower in 7 versus original Noema and 20 versus Manim. Sums of per-case medians were 60.95, 68.35 and 102.88 seconds for new Noema, original Noema and Manim. The improvement is concentrated in expensive workloads. D100000 fell from 15.44 to 7.87 seconds, still above Manim's 3.92. F512 rose from 1.16 to 1.60 seconds. E2 has no historical counterpart and is excluded.

These are descriptive comparisons. The old runs overlapped, including 47 Manim jobs overlapping Noema jobs in the historical script. The new runs used independent scene implementations, a different camera and encoding settings (new Noema fast CRF 16 versus original Noema veryfast CRF 17). The old English exports were separate jobs with overlapping processes. The token data refer to original production turns only. No controlled engine-only speedup can be inferred.

Run `python3 benchmarks/v0.2.1/verify.py` from the repository root. See [tokens](tokens.csv), [film timings](film.csv), [chapter timings](chapters.csv) and [stress cases](stress.csv). Event files contain counts and timestamps only.
