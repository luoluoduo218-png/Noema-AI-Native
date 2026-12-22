# Fourier analysis with Noema 0.3.0-dev.2

This English lesson runs for 11 minutes at 1080p and 30 fps. The nine chapters took **90.24 seconds** to export. All 19,800 decoded frames had consecutive timestamps, with no identical adjacent frames. The independent mathematical checks passed **33/33**.

[Manim comparison](../../BENCHMARK.md) · [Production report](reports/benchmark-report.md) · [Chapter and stress timings](reports/tables.md) · [Visual review](reports/visual-comparison.md) · [Math checks](reports/math.json)

The original report covers Noema alone. The subsequent [usage audit](reports/tokens.json) covers the complete 16m 36s production turn. It records 36,341 output tokens and 102,006 uncached input tokens. Run `python3 compare.py` from the repository root to check both production records and all 26 shared stress cases.

## Reproduce the film

Use a fresh checkout on macOS or Linux with Rust, Python 3.12 and FFmpeg available. The scripts write measurements into the working directory, so use a separate copy to preserve the published records. From this directory, run the following in a Unix shell.

```sh
mkdir -p tests logs reports output previews
python3.12 -m venv .venv
. .venv/bin/activate
python -m pip install -r requirements.txt
ln -s "$(python -c 'import imageio_ffmpeg as f;print(f.get_ffmpeg_exe())')" ffmpeg
python assets.py
cargo build --release --locked
cargo test --release --locked
python validate.py
python run.py 1 2 3 4 5 6 7 8 9
python deliver.py
python run.py stress
python run.py extra
python inspect_media.py
python motion.py
python summarize.py
```

Open `output/Fourier-Analysis.mp4` for the silent film with English captions. The [source](src/) links directly to the [Noema workspace](../../Noema/). The original 78 shared stress exports used [the first revision](revisions/v1/). E2 and E3 were added later. The commands above use the final source for every case.

[Published library hashes](reports/engine.sha256) and [measured library hashes](reports/measured-engine.sha256) differ in one test fixture. The public math layout test spells its sample glyphs as Unicode escapes. The runtime code is unchanged.
