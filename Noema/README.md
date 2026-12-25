# Noema 0.5.2 SDK
This release branch includes the engine sources, lock file, fonts and authoring skill used by the macOS package. For a prebuilt CLI use the [release installer](https://github.com/luoluoduo218-png/Noema-AI-Native/releases/tag/v0.5.2). For measurements see the [Fourier report](../benchmarks/fourier-0.5.2/README.md).

Build with Rust 1.100.0 using cargo build --locked --release --bin noema from this directory. Run target/release/noema --version. Use FFmpeg with libx264 on PATH for video. To create a custom film use target/release/noema native path-to-project init and keep this SDK in place. This SDK distribution omits the full development fixture library.
