# Fourier Analysis

**From Rotating Circles to the Heat Equation**

How can countless circles draw a whale? This silent, eleven-minute film follows one rotating vector from its sine and cosine projections to image reconstruction and heat diffusion. All 111 English captions are embedded in the picture. An optional [English SRT](shared/subtitles/en.srt) provides searchable text.

[Watch the full film](noema/output/Fourier-Analysis.mp4) · [Watch the 150-second highlights](comparison/highlights/Noema.mp4) · [Read the report](reports/benchmark-report.md) · [Review the measurements](reports/tables.md)

![Selected frames from the English film](comparison/screenshots/focus.jpg)

## Chapters

| Start | Chapter | What to watch |
|---|---|---|
| 00:00 | [One turn, two waves](noema/output/final1.mp4) | A single point drives two traces. |
| 01:00 | [Building a square wave](noema/output/final2.mp4) | Odd harmonics add at the yellow cursor. |
| 02:10 | [The stubborn ripple](noema/output/final3.mp4) | The first peak moves toward the jump. |
| 03:00 | [A thousand circles](noema/output/final4.mp4) | Signed frequencies trace an original whale. |
| 05:00 | [Listening for frequencies](noema/output/final5.mp4) | The center of a winding reveals a frequency. |
| 06:15 | [Convolution](noema/output/final6.mp4) | Overlap area becomes a new curve. |
| 07:15 | [A landscape of waves](noema/output/final7.mp4) | Phase and magnitude change a moonlit scene. |
| 08:40 | [The flow of heat](noema/output/final8.mp4) | High spatial frequencies decay first. |
| 10:30 | [One idea, many forms](noema/output/final9.mp4) | The last arrow returns to the unit circle. |

## Evidence

- [Current production data](reports/performance.csv), [render settings](reports/environment.json), [numerical checks](reports/validation.json), [visual inspection](reports/visual-comparison.md) and [caption bounds](reports/captions.csv)
- [Stress tests](noema/tests), [three-run statistics](reports/benchmarks.csv) and [original measurements](benchmarks/baseline)
- [Original session token usage](reports/usage.json), [measurement definitions](benchmarks/README.md) and [engineering roadmap](reports/noema-improvement-roadmap.md)
- [Storyboard](shared/storyboard/README.md), [LaTeX formulas](shared/mathematics/formulas.tex), [input assets](shared/assets) and [scene code](noema/source/src)

The film and highlights were rendered for this English edition. The unchanged, language-independent stress clips and their measurements come from the original Noema run. Token counts also refer to that run. No cross-framework ranking is implied.

## Rebuild

Run from this directory in a disposable checkout. The scripts overwrite generated files with the same names. The tested setup uses Apple silicon, Rust 1.100.0, Python 3.13, FFmpeg 9.0.2 with libx264, Bash and macOS time. The bundled libraries and pinned fonts live in [noema/engine](noema/engine). Cargo may fetch crates on first use. The locked input images are included.

```bash
rustup toolchain install 1.100.0
export RUSTUP_TOOLCHAIN=1.100.0
uv venv --python 3.13 .venv
uv pip install --python .venv/bin/python -r requirements.txt
source env.sh
./build.sh
python benchmarks/scripts/environment.py
python shared/subtitles/srt.py
./fourier probe > shared/reference-data/rust.json
python shared/mathematics/validate.py
python benchmarks/scripts/run.py preview 1 2 3 4 5 6 7 8 9
python benchmarks/scripts/sheet.py preview 1 4 5 7 8
python benchmarks/scripts/sheet.py preview 2 3 6 9
```

Inspect the previews before running the full export. A cue change requires a rebuild because the Rust scene includes the caption text at compile time.

```bash
python benchmarks/scripts/run.py final 1 2 3 4 5 6 7 8 9
python benchmarks/scripts/summary.py
bash benchmarks/scripts/assemble.sh
bash benchmarks/scripts/review.sh
python benchmarks/scripts/verify.py film
python benchmarks/scripts/verify.py highlights
python benchmarks/scripts/verify.py tests
python benchmarks/scripts/audit.py
python benchmarks/scripts/release.py
```

For a fresh benchmark run, use a separate checkout and run the following groups sequentially. The runner skips existing records in benchmarks/raw-data. Historical records in benchmarks/baseline do not suppress new runs. A new benchmark replaces the corresponding test MP4 in that checkout.

```bash
python benchmarks/scripts/run.py bench BDEG
python benchmarks/scripts/run.py bench ACF
python benchmarks/scripts/summary.py
python benchmarks/scripts/verify.py tests
```

Run a single chapter with `python benchmarks/scripts/run.py final 4`, then repeat the assembly and verification steps. The chapter clips are 1920 by 1080 at 30 fps. Stress clips are 1920 by 1080 at 60 fps. Both use H.264, CRF 17, the veryfast preset and yuv420p. No audio or external caption player is required.
