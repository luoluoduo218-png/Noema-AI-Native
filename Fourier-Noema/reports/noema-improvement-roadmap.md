# Noema engineering roadmap

## P0 — Reliable output

**Preflight font coverage.** The original chapter-five preview stopped after 105 frames when a text label included an unsupported subscript digit. Unchecked layout failure in Page::fit poisoned the asset lock. The release uses math layout for indices. Preflight static text, propagate structured errors and verify that unsupported glyphs are reported before workers start. Difficulty is low at project level.

**Disambiguate subscripts.** The mapper in noema-math-layout/src/source.rs can interpret c_n as a literal name. The release uses explicit c_(n) notation. Add guidance and warnings for ambiguous names. Compare numeric and alphabetic subscripts while preserving existing aliases. Difficulty is low to moderate.

## P1 — Scale and composition

**Batch particles.** Test D creates one Circle per point. Median throughput fell from about 125 frames/s at 10,000 particles to 19.4 at 100,000. Time object allocation and rasterization independently, then benchmark a point batch with shared styling. Compare coordinates, colors and output pixel differences. This requires coordinated IR and renderer work.

**Reuse topology.** C512 updates 262,144 vertices and 522,242 triangles per frame. Aggregate RSS approached 6 GiB. The builder repeatedly allocates faces and five frames can coexist. Test shared topology and reusable buffers with one, two and five workers. Measure memory, throughput and image differences. Difficulty is high.

**Unify image composition.** Page::paint transfers pixels directly to the RGBA buffer after drawing the scene. A texture primitive with explicit range, filtering, clipping and order could remove this repeated code. Use case F and chapter seven to check conjugate-bin positions, image values and overlay edges. Difficulty is moderate to high.

**Link viewports.** The Gibbs scene maps a peak into global and local coordinates manually. Reusable clipping and viewport transforms could reduce duplication. Verify mapping errors, caption clearance and behavior near subpixel widths. Difficulty is moderate.

## P2 — Authoring and measurement

Add crossing paths to the separated cells of test G. Track collision area, leader crossings and label displacement. Match repeated mathematical expressions using source ranges and stable keys. Test transposition, subscripts and repeated symbols. Add tracing for cache misses, layout, math, drawing, queue waits and encoding. Verify nested intervals sequentially before aggregating parallel work.

## P3 — Further experiments

Test GPU rendering with identical IR, fonts, transparency, normals and image precision. Vary grid size, sample count and output resolution independently. Preserve random access to scene time without requiring fully precomputed frame states.
