# Noema AI-Native

**[Noema 0.5.2 · Latest release](https://github.com/luoluoduo218-png/Noema-AI-Native/releases/tag/v0.5.2)** · [0.5.2 source](Noema/) · [Fourier results](benchmarks/fourier-0.5.2/) · [Stress tests](benchmarks/fourier-0.5.2/stress.csv)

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

Use the [verified 0.5.2 SDK](Noema/) with Rust 1.100.0 and a native linker. MP4 export requires FFmpeg with libx264. The commands below select the exact release source independently of the default branch.

~~~sh
git clone --filter=blob:none --sparse --branch release/0.5.2 https://github.com/luoluoduo218-png/Noema-AI-Native.git
cd Noema-AI-Native
git sparse-checkout set Noema
git checkout --detach v0.5.2
cd Noema
cargo build --locked --release --bin noema
./target/release/noema --version
~~~

