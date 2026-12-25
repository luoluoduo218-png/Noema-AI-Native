# Mixed scenes in a trusted local film

Use `noema native DIR init` once for a new directory. Keep the generated project. Repeat the same Noema commands. Unchanged standard builds start directly after verification. No manual Cargo runs, executable paths or build scripts. The starter mixes a custom scene with a built-in plot. Change film.json and src/intro.rs. Reuse the module with different params. Only distinct drawing programs need new modules in `noema_cli::film!(intro => measure, detail);`.

- Put [components](components.md), DSL and custom chapters together. Keep stable IDs. Use `f.param("distance")?` for numbers or f.params for JSON. Use [variants](recipes.md) to change inputs without recompiling scene code.
- Keep the scaffold signatures. Compute the model once per draw. Paint the full RGBA buffer and return finite measurements from the geometry. With `=> measure` return identical values at the same time. Noema cross-checks the analytical hook against sampled drawings. For pixel-dependent checks omit that hook. Provide independent targets in film.json.
- Compute visible values once and reuse them for checks. After painting return `Ok(f.measurements(|| Measurements::from([("x".into(),x)])))`. Only defer side-effect-free evidence computations. Normal delivery skips that closure. Keep frame inputs, geometry, resource initialization and errors outside. Generate expensive layers only when visible or needed for measurements.
- Use `labels.size("eq")?` and `scene.text_at("eq",[800.,100.],[0.5,0.5],1.,ink)?` to center text or math and reserve its bounds. Use [text](api.md) for decimal alignment. Avoid a second layout pass or font dependency.
- Keep callbacks deterministic and safe under concurrent, out-of-order frames. Put one immutable tuple or struct in `f.resources(|params| ...)` for labels, geometry, camera, data and reusable plans. One initialization per loaded chapter, independent of time. Use `f.png("bg.png")?` for assets/intro/bg.png in module intro. Private files belong under src/intro.rs, src/intro/ and assets/intro/. Shared files elsewhere under src/ and assets/ invalidate custom chapters and their dependents. Toolchain and dependency changes can affect all chapters. Declare real earlier inputs with depends_on. Avoid undeclared external files.
- For phased motion use `let q=f.progress(0.2,0.7)?;` every frame. The first draft sample records intervals for supplemental review. For conditional or very short events give explicit focus times. Keep separate numeric goals.
- For stationary projected surfaces construct `Surface::new([nx,ny],point,color)?` once in the resource bundle. Call `scene.fixed_surface(grid)?` before dynamic 3D shapes. Noema reuses fixed tiles and redraws every tile touched by moving 3D shapes. Use `scene.surface` for moving vertices or cameras. The depth pass respects background and foreground order.
- Use the [API cards](api.md) or `noema api Canvas::fixed_surface,with_number,assets`. Draw a background, keep all depth-tested shapes contiguous, then add foreground overlays. Screen space is 1600 × 900, y down. World geometry uses View, y up. `pixels` and crops use device pixels. Review overlaps and occlusion. For a planned pan see [rendering](rendering.md).
- `noema native DIR draft` checks changes, resolves dependencies and previews the result. Edit the same files and repeat. Retain the current project and jobs directory. For known details combine draft with `--shots` to avoid a second launch. Otherwise use `noema native DIR preview --shots '[{"chapter":"motion","at":[1.9,2,2.1],"metrics":["x"]}]'` only for unresolved details.
- `noema native DIR finish` uses the current checked draft. Read [delivery warnings](preview.md). Use the returned delivery directory for precise decoded crops. Leave tracing disabled during normal authoring.

The matching CLI needs its local checkout and offline Cargo dependencies. MCP never runs arbitrary Rust. To share strips and decoded previews, pass the same `--jobs ABSOLUTE_MCP_OUTPUT` on local draft, preview and finish. Use the job ID with MCP inspect. MCP can redraw independent built-ins and return matching checked native proof tiles or measurements. Run fresh custom redraws, precision crops and revisions locally. Use the same --jobs path throughout. Relative -o and --jobs resolve from the calling directory.

When making an independent film start with init and copy author files only. For a genuinely new mathematical target keep the old draft and evidence. Use a fresh jobs directory for a separate version, document the changed premise and verify its independent targets. Never switch directories to silence a failing check.

## Contours on a surface

Omit decorative grid lines and contour extraction by default. Skip generating hidden overlays. When the user requests isolines or the lesson compares equal values, call `Shape::surface_contours` on a lit grid or indexed mesh. Keep the original vertex colors. The scalar can differ from camera depth.

```rust
let surface = noema_cli::ir::Shape::lit_grid([nx, ny], projected, rgb)?;
let lines = surface.surface_contours(&temperature, &[0.1, 0.2, 0.3])?;
scene.shape(surface, [60, 128, 220, 255]);
for path in lines {
    scene.shape(path.into_curve(1.5, 0.001), [240, 245, 255, 212]);
}
```

Use the same depth pass. Tune the small positive bias to the depth scale, keeping front objects opaque. Width is in logical screen units. Supply one finite value per vertex in mesh order and finite, strictly increasing levels. Position and depth interpolate on the actual triangles. Each path has a level and points. Closed loops repeat their first point. Branches end at their junction. Flat triangles generate no internal lines. To draw a matching map, use the two vertex IDs in each point's `edge` and interpolate the map coordinates by `fraction` before consuming the path. For curved fields check grid resolution separately from interpolation residuals.
