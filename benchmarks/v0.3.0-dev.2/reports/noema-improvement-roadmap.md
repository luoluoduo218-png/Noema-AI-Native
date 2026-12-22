# Noema improvement roadmap

The observations apply to this implementation and local development build. They do not establish defects in every Noema authoring interface.

## P0 — correctness

No blocking core defect was demonstrated. The most consequential authoring error was an inverted camera offset while following the whale. Reproduce by changing the final minus sign on the vertical tip correction in src/whale.rs to plus, then compare chapter 4 at 54 and 108 seconds. A view-space sign was applied twice. The corrected formula keeps the tip fixed during zoom. Add an authoring test for the unzoomed identity and the fully tracked center. Small effort, high impact.

## P1 — legibility and geometry

- In tests/E1-1.mp4 near second four, independent fades place matrix entries over outgoing coefficients. The explicit sequence in src/stress.rs under E2 separates these phases. Provide a reusable transition helper that matches source spans and checks bounding boxes throughout an interval. Medium effort. Verify all 300 frames with glyph bounds, including exponents.
- In chapter 5 the oblique camera originally exceeded the viewport. src/signal.rs now normalizes width using the projected basis vectors. A camera-fit utility for a projected box would remove this repeated work. Medium effort. Sweep every camera angle and assert margins.
- Stress case G uses fixed cells. The layout avoids most contention by construction. A real label-placement benchmark needs crossings, edge cases, a displacement penalty and a count of occluded pixels. Add those to the authoring skill first. Only move the solver into the runtime after profiling. Medium effort.

## P2 — measurement and authoring

- src/main.rs rebuilds a CpuRenderer from the frame's assets. The local text cache saves typesetting but raster paths are rebuilt. Compare a persistent glyph atlas against the current build with identical decoded frames. Medium effort. Do not attribute all drawing time to glyph creation.
- Expose separate counters for model calculation, layout, rasterization, encoder drain and cache use. Current work and write durations overlap. Instrument the native frame callback and streaming pipeline with monotonic spans. Medium effort. Compare with single-worker traces.
- Provide recipes for signed harmonics, a constant term, centered conjugate masks, and zero-boundary heat modes. These are skill-level additions with low implementation cost. Use the same independent numerical probes as regression tests.

## P3 — controlled research

Evaluate native GPU support for grids and textures only after matching color, depth, sampling and export semantics. Compare frame hashes or bounded pixel differences and include transfer costs. Preserve explicit static mathematical inputs and avoid introducing a second general-purpose animation object system solely for this benchmark. No GPU speedup or cross-engine ranking is inferred here.
