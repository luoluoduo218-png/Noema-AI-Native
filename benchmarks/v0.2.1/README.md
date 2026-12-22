# The Magic of Fourier
## How can rotating circles draw the world?

[Production report](REPORT.md) · [Three-way comparison](audit/) · [Existing video editions](../../README.md#fourier-benchmark)

Nine chapters, 1920 × 1080, 30 fps. English captions are burned in. The optional SRT contains the same words. The film is silent. It uses Noema 0.2.1 through its Rust APIs. This run covers Noema alone and uses no previous experiment footage, measurements or source.

- [Completed token audit and historical comparison](audit/README.md) · [Report](REPORT.md), [visual checks](review/checks.json), [engineering roadmap](ROADMAP.md)
- [Per-run metrics](performance.csv), [three-pass summary](stress-summary.csv), [measurement conventions](data/method.md)
- [Storyboard and cues](source/story.tsv), [LaTeX reference](source/equations.tex), [math checks](tests/validation.json), [environment](data/environment.txt)
- [Animation code](source/film.rs), [frame and stress driver](source/main.rs), [matrix exercise](source/extra.rs), [original path](data/whale.svg)
- [Development cost](data/cost.json). The data directory contains sample logs and worker timings. Retired attempts stay under aborted, old-origin and first-camera.

## Reproduce in a fresh directory

Use the Noema 0.2.1 source workspace containing the crates directory and pinned font resources. Use the [Noema directory](../../Noema/) from this tag. Use the recorded Rust toolchain, Python with NumPy and psutil, and FFmpeg with libx264 on PATH. The build script creates a temporary symlink and removes it on exit. These shell commands target macOS or Linux. Copy source, tests, build.sh, run.py, extras.py and deliver.py into an empty working directory. Do not copy generated data or outputs into the fresh run.

~~~sh
export NOEMA=/absolute/path/to/Noema
mkdir -p data output review
python3 source/assets.py
python3 source/index.py
sh build.sh
python3 run.py preview
python3 run.py master
python3 run.py repeat
python3 run.py stress
python3 extras.py
./ocean probe 0 640 1 1 probe
python3 tests/verify.py
python3 deliver.py assemble examine stress highlights
python3 tests/frames.py
python3 tests/summarize.py
~~~

Each render starts its own process. The runner skips existing output and metadata pairs. For example, use `python3 run.py master 4` in a clean output tree for the whale chapter alone. The corrected source supersedes the early previews and development attempts. The existing video editions are unchanged. This directory contains source and measurements only.

## Chapter map

| Start | Subject |
| --- | --- |
| 00:00 | Rotation and complex coordinates |
| 01:00 | Odd harmonics and pointwise sums |
| 02:10 | The Gibbs overshoot |
| 03:00 | A whale traced by 1,000 circles |
| 05:00 | Frequency separation and complex winding |
| 06:15 | Convolution |
| 07:15 | Two-dimensional Fourier analysis |
| 08:40 | Heat on a rod and a plate |
| 10:30 | Return to the circle |
