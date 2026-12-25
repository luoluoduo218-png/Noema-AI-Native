# Noema engineering findings

These findings concern the measured workflow only. No changes were made to the engine.

## P1 · Formula fidelity
Try raw LaTeX summation or a matrix in native Labels. The failed draft in benchmarks/logs/draft-a100-0 preserved the parser error. A more subtle failure is visible in first/screenshots/still-37.png. An alphabetic subscript may print as an underscore. In crates/noema-math-layout/src/source.rs, math_symbol treats some compound identifiers as quoted text. Native math also translates an ASCII asterisk into a multiplication dot. Explicit grouped indices and the mathematical convolution star fix this film. Add a short reference table to the authoring skill and diagnostic snapshots for ambiguous tokens. Small documentation change, medium parser change. Verify equivalent glyphs and baselines for coefficients, partial derivatives and convolution.

## P1 · Projection and depth
The v4 heat preview showed the lower map in front of the raised surface. The custom projection used the opposite depth sign from crates/noema-ir/src/raster3d.rs. Compare v5 and scene7.rs. Provide one documented projection with an explicit near direction and an example of heat contours on a raised mesh. A small recipe and an occlusion fixture would avoid repeating the sign error. A full new scene graph is unnecessary for this case.

## P1 · Measurements and authoring
See scene6.rs and reports/chapters.csv. FFT, image conversion, layout and shape preparation share the update interval. Native drawing then has a separate raster interval. Pure numerical cost cannot be inferred from the combined update timer. Add optional named timer scopes beside Frame::updated with a disabled fast path and test that frame hashes remain identical. Medium engineering cost. Validate timing overhead and separation on F256–F1024.

## P2 · Review and labels
A small moving cursor on a fixed waveform triggered a 163-frame low-motion flag in the first cut. The review image helped diagnose it. Keep the warning and let an author attach a motion region or a tracked numeric quantity. Include bounding boxes of static captions in preview checks. Compare the first and final frequency views and test guides near all four edges. G uses reserved cells, so unconstrained label packing remains an open test.

## P2 · Reuse
The nine chapters share one native module. A local formula edit invalidates broad portions of the proof. For future productions, split modules by dependency and share math through the documented native resource interface. Compare invalidated chapter counts on a one-caption edit. Keep the single-module result for this benchmark.

## P3 · Scaling
Profile increasing FFT sizes and grid sizes with equal worker budgets before changing backends. Consider a native reusable spectrum and mask component if profiling confirms conversion or allocation overhead. Measure against the existing complete frame timings, including memory and decode checks. No P0 blocker was observed.
