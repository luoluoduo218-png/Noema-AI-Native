# Noema 0.5.2 SDK

[Release notes](https://github.com/luoluoduo218-png/Noema-AI-Native/releases/tag/v0.5.2) · [Fourier benchmark](../benchmarks/fourier-0.5.2/)

Build from this directory using Rust 1.100.0 with a native linker. For video, install FFmpeg with libx264 and put it on PATH.

~~~sh
cargo build --locked --release --bin noema
./target/release/noema --version
./target/release/noema native my-film init
~~~

Keep the SDK in place for native projects. See the [authoring guide](skills/noema-pedagogy/SKILL.md). This distribution includes the engine, lock file, fonts and skill. The full development fixture library is omitted.
