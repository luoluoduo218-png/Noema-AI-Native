# Noema DSL Quick Reference

Target `dsl_version = "0.2"`. The working examples are complete scenes verified with the Noema 0.1.0 CLI. Shorter declaration blocks below go inside `world {}`. Use the active compiler to confirm any form introduced in a newer build. Use `noema migrate` for a 0.1 file when migration is needed.

## Scene and world declarations

A scene has `world` declarations and one or more named `beat` blocks. Declare world entities before use. Use ASCII identifiers for world entities and field coordinates. Use semantic roles such as `primary`, `invariant`, `contrast`, `operator`, `ambient`, and `warning`. The layout engine chooses the presentation colors.

```noema
dsl_version = "0.2"
scene "A transformation" (seed: 42, theme: "midnight_oklch", aspect: 16:9) {
  world {
    mat A = nice_matrix_2x2(tag: "anisotropic_non_sym", pick: 0)
    vec v = [1, 0] @role(contrast)
    vec [e1, e2] = eigenvectors(A) @role(invariant)
    scalar [l1, l2] = eigenvalues(A)
    assert distinct_real_eigen(A)
    assert angle_between(e1, e2) in [50deg, 130deg]
  }
  beat apply_map (template: full_canvas_stage, phrasing: Reveal) {
    slot.canvas: [grid_2d(), v, e1, e2]
    caption: "Which directions survive the map?"
    cue apply_A (duration: range(1.0s, 2.4s, pref: 1.6s), narration_span: opt("intro")) {
      transform(grid_2d, by: @A)
      focus([@e1, @e2], backdrop: dim)
    }
  }
}
```

- `mat A = [[2, 1], [0, 1]]`, `vec v = [1, 2]`, `point P = [1, 1]`, `scalar c = 2`, and `expr f = x^2` create numeric entities. `curve graph = sample_curve(f, x, -2, 2, 33)` samples an analytic expression.
- `nice_matrix_2x2` accepts `all`, `anisotropic_non_sym`, `saddle`, and `reflection_stretch`. `nice_matrix_3x3(eigenvalues: [l1, l2, l3], det_p_max: 6)` needs three distinct integer eigenvalues and a compatible basis from the finite catalogue. For a prescribed spectrum, prepare a literal matrix fallback and [check the intended spectrum](overload-repair.md#preserve-the-intended-matrix).
- Supported predicates include `equal(a, b)`, `positive(a)`, `on_curve(P, f)`, `perpendicular(a, b)`, `not_collinear(a, b)`, `angle_between(a, b) in [lowdeg, highdeg]`, and `distinct_real_eigen(A)`. Use `tangent_line(f, at: x0)` where a tangent direction vector is expected.
- An `on_degenerate(A): compile_error` policy checks repeated eigenvalues for a matrix and singular components for a concrete tensor. The matrix-only values `highlight_jordan_block` and `fallback_numeric` are separate policies.

## Scalar fields and tensors

A field has named coordinates and an analytic scalar expression. Use immutable constants from `world`. Sample it with `at(F, [x, y])`, take the gradient with `grad(F, [x, y])`, or declare `field L = laplacian(F)`. `laplacian(F, [x, y])` evaluates the Laplacian directly. Draw a 2D field as contours by placing it in a geometry slot.

```noema
field potential(x, y) = 0.5 * (x^2 + y^2) @role(contrast)
field laplacian_phi = laplacian(potential)
scalar lap_at_origin = at(laplacian_phi, [0, 0])
vec grad_at_probe = grad(potential, [1, 1])
region probe = infinitesimal_cell(center: [0, 0], field: potential, extent: 0.35)
curve rays = parallel_geodesics(count: 5, potential: potential, strength: 0.8)
assert equal(lap_at_origin, 2)
```

Use `slot.canvas: [grid_2d(warped_by: 0.4 * @potential), potential, probe, rays]` for a field-driven grid and trajectories. `warped_by` takes a 2D scalar field with an optional scale. The trajectories use the negative gradient of the field as acceleration. A field-driven warp is a geometric illustration.

```noema
tensor g(rank: [0, 2], symmetric: true) = [[-1, 0], [0, 2]]
tensor T(rank: [0, 2], symmetric: true) = [[4, 3], [3, 6]]
operator connection = levi_civita_connection(g)
tensor Ricci = ricci(g)
scalar R = trace(g, Ricci)
tensor Einstein = Ricci - (1 / 2) * R * g
scalar contraction = trace(g, T)
scalar off_diagonal = component(T, [0, 1])
assert non_singular(g)
assert metric_compatible(connection, g)
assert divergence_free(connection, Einstein)
assert equal(contraction, -1)
```

Rank is `[upper_index_count, lower_index_count]`. A concrete component matrix is supported for rank two. Arithmetic checks index variance and component shape. `trace(g, T)` contracts with the inverse metric. With constant metric components in the chosen coordinates, the connection is flat and `ricci(g)` evaluates to zero. `ricci(g)` retains provenance when the metric is abstract.

Use explicit symbolic declarations and premises for new abstract scenes. Display notation can change without renaming the semantic ID.

```noema
symbolic tensor g_munu(rank: [0, 2], symmetric: true) as "g_(mu nu)"
symbolic tensor T_munu(rank: [0, 2], symmetric: true) as "T_(mu nu)"
symbolic tensor R_munu(rank: [0, 2], symmetric: true) as "R_(mu nu)" @role(operator)
symbolic scalar kappa
assume non_singular(g_munu)
operator nabla = levi_civita_connection(g_munu)
assume divergence_free(nabla, T_munu)
assert metric_compatible(nabla, g_munu)
```

An abstract declaration retains rank and variance. `component` and `trace` produce symbolic results for abstract components. Contracted Bianchi applies when the tensor expression has matching Ricci and metric provenance. An assertion on an explicitly symbolic object that cannot be established needs a justified premise or an explicit derivation. Report an `I_MATH_ASSUMPTION` diagnostic as a hypothesis. Older unmarked abstract declarations may surface a legacy premise diagnostic.

Append `as "…"` to a world declaration to set its Typst math notation in formulas. Keep the script identifier in selectors and predicates. For example, `eq.@R_munu` still selects the term displayed by `as "R_(mu nu)"`. For a derivative label such as `as "f′(1)"`, use the mathematical prime character (U+2032).

## Functions, plots, and parameters

Declare a pure function such as `fn f(x) = x^2`. Plots and calculus geometry take a declared one-coordinate function or field. Ranges and points are in mathematical world space. Numeric expression functions include `sin`, `cos`, `tan`, `exp`, `ln`, `log`, and `sqrt`. A function name used in a Typst formula may have a different meaning or syntax in a numeric expression. For instance, the [fold example](../examples/surface-section.noema) uses `0.5 * sqrt(x^2)` for numeric height and `as "abs(x) / 2"` for its visual notation.

```noema
param eps: f64 = 1.0
fn f(x) = x^2
axes ax = axes_2d(x: [-2, 3], y: [-1, 10], step: 1)
curve graph = plot(f, x: [-2, 3])
curve secant = secant_line(f, x0: 1.0, dx: eps)
curve tangent_at_one = tangent(f, at: 1.0)
region area = area_under(f, from: 0, to: 2)
region boxes = riemann_sum(f, from: 0, to: 2, n: 4)
number_line axis = number_line([-3, 3], step: 1, labels: true)
```

Put the axes and the plot in the same geometry slot, for example `slot.canvas: [ax, graph, secant, tangent_at_one]`. Use `x:` or `range:` for a plot domain. Leave out `grid: subdued` in `axes_2d` and `on: ax` / `domain:` in `plot`. Use the template and semantic roles to shape emphasis.

Use `labels: true` on `axes_2d` or `number_line` to show numeric ticks. The default omits numbers. Labels are thinned to fit the available space. For a shared comparison, reuse the same axis entity through the phrase. For local detail, declare a narrower axis in a new phrase and keep the data entity and seed.

To declare known exclusions, use `plot(f, x: [-1, 1], breaks: [0.01])`. The same option applies to `area_under` and `parametric`; for a parametric curve the break is in the parameter domain. Supply finite, strictly increasing constant coordinates inside the interval. Each side forms its own path, and each filled branch closes on its own baseline. This describes the drawing domain. A finite shaded image cannot establish convergence of an improper integral.

Use `sweep(@eps, to: 0.02)` inside a cue to change a typed parameter declaratively. The endpoint is a finite unitless number. A plot, secant, vector field, contour or grid warp follows the parameters in its defining expression. Functions may call earlier functions. Give local coordinates names distinct from parameters captured by a called function. Keep the full sweep in the domain of the dependent expressions. World numeric assertions evaluate the initial state.

Use `sweep(@eps, to: 0.02, scale: log)` when equal cue progress should yield equal ratios. Both endpoints must be positive. The default `scale: linear` interpolates the parameter values directly. The cue applies easing once. Secants, tangents, parameter readouts and array selection evaluate at the requested timestamp. When a sweep can change a plot's connected branches, the player samples its defining function again at that timestamp. Other sampled continuous geometry uses linear interpolation between baked keys.

- Use `fn slope = diff(f)` for the analytic derivative. Evaluate `scalar v = at(slope, [1])`.
- Use `sum(f, from: 1, to: 5)` over an inclusive integer range of up to 4096 terms. `integral(f, from: 0, to: 2)` computes a finite-interval numerical integral. `integrate` is an alias. `limit(f, at: 0, side: both)` probes a finite numerical limit. The available sides are `both`, `left`, and `right`. Convergence of the probes is numerical evidence.
- Declare `curve path = parametric(fx, fy, t: [0, 2 * pi])` with two one-coordinate functions. Declare `curve flow = vector_field(Fx, Fy, x: [-2, 2], y: [-2, 2], samples: 7)` with two two-coordinate fields. Sample the scalar divergence or planar curl with `div(flow, at: [0, 0])` or `curl(flow, at: [0, 0])`.

A vector field takes `length: direction` for equal shafts at nonzero vectors, `length: proportional, scale: 0.25` to draw one quarter world unit per unit of magnitude, or the default `length: compressed` for a bounded length proportional to `m / (1 + m)`. Only proportional mode takes `scale`, a positive constant that defaults to 1. Fix camera scale and arrow scale together when comparing magnitudes.

For an absolute scalar-field threshold, declare `curve iso = contours(F, levels: [1, 2], legend: true)` and place `iso` in the slot. Use one to eight finite, strictly increasing constant expressions. For relative shape, use `levels: relative` (default). The six fractions of the sampled range are 0.08, 0.19, 0.36, 0.55, 0.74, and 0.90. The scalar field takes two coordinates. Its contour view samples the square from −2.4 to 2.4 on each axis. A numeric legend is opt-in and shows the current field values of levels that have paths; the adjacent swatch matches the curve. A raw field in a slot still uses automatic relative contours.

The `from` and `to` bounds of `area_under` and `riemann_sum` are fixed when declared. Use a parameterized boundary for a moving interval. The following pair shares the same moving horizontal endpoint. Put both curves beside a plot on fixed axes that cover `0 ≤ x ≤ 2` and `0 ≤ y ≤ 5`. In a cue, `sweep(@right, to: 2)` advances the boundary. Add a second vertical edge at the fixed endpoint if it helps.

```noema
param right: f64 = 0.5
fn f(x) = 1 + x^2
fn boundary_x(t) = right * t
fn boundary_y(t) = f(right * t)
fn edge_x(t) = right
fn edge_y(t) = t * f(right)
curve moving_top = parametric(boundary_x, boundary_y, t: [0, 1]) @role(invariant)
curve moving_edge = parametric(edge_x, edge_y, t: [0, 1]) @role(contrast)
```

## Geometry, probability, and discrete diagrams

```noema
point O = [0, 0]
point A = [2, 0]
point B = [0, 2]
curve edge = segment(O, A)
curve line_ab = line(A, B)
curve circle_o = circle(center: O, radius: 1)
curve quarter = arc(center: O, radius: 1, from: 0deg, to: 90deg)
curve angle = angle_arc(A, O, B, radius: 0.4)
curve corner = right_angle(A, O, B, size: 0.25)
region triangle = polygon([O, A, B])
region disk = region(circle_o)
region weights = partition_rect([1, 2, 3], width: 4, height: 1)
vec v = [1, 2]
```

Use `span_line(@v)` directly in a slot. A `region` takes a closed boundary. Use mathematical units for lengths and degrees for arc sweeps. Positive rectangle weights determine area ratios along the partition axis. Use `axis: y` for a vertical partition.

Use `mesh panel = triangle_mesh([[0,0,0],[2,0,0],[0,2,0]], [[0,1,2]])` for indexed triangles in 3D. Place `curve level = surface_curve([[0.25,0.25,0],[1,0.25,0],[0.25,1,0]])` alongside the mesh in the same canvas slot. Supply 2 to 8192 world-space vertices on the surface. The curve uses the mesh depth buffer with a small offset towards the viewer. The [folded surface example](../examples/surface-section.noema) shows a complete 3D stage. Verify any proposed 3D camera motion against the active build first.

```noema
dist gaussian = normal(mu: 0, sigma: 1)
dist count = binomial(n: 8, p: 0.5)
dist fraction = beta(a: 2, b: 5)
curve pdf = density(gaussian, from: -4, to: 4)
pointcloud draws = samples(gaussian, n: 64, seed: 42, view: strip)
pointcloud counts = samples(count, n: 64, seed: 42, view: frequency, bin_width: 1)
scalar height_at_origin = density_at(gaussian, 0)

param index: f64 = 0
array list = array([2, 3, 5, 7, 11])
pointer cursor = pointer(@list, index)
mat M = [[0, 1], [1, 0]]
array cells = matrix_cells(@M)
graph network = graph(nodes: ["A", "B"], edges: [[0, 1]])
```

For one-dimensional samples, `view: strip` places each observation at its exact x and y = 0. Repeated observations coincide. With `view: frequency`, each observation contributes one point to a vertical count stack starting at 1. For bin width w (default 1) and integer k, the bin centered on kw includes its left endpoint (k − ½)w and excludes its right endpoint (k + ½)w. Set the y range in counts and label the bin width when relevant. The default `view: staggered` separates points into seven rows for visibility. Its row height carries no statistical value.

Put the pointer and its array in the same slot. Index cells from zero in row-major order. A pointer takes a fixed integer or a parameter, rounded to the nearest index while sweeping. Keep the entire sweep within the array's index range. Use `slot.banner: index_of(@cursor)` to display the selected cell's integer index. Use `slot.banner: @index` to display the continuous sweep value to two decimal places. Graph edges are undirected and use zero-based node indices.

Use `param sigma: f64 = 1` and `dist bell = normal(mu: 0, sigma: sigma)` to let `sweep(@sigma, to: 1.6)` drive both density and samples. A beta distribution can capture either shape parameter. A binomial distribution can capture `p` and takes a fixed trial count. Samples use the specified seed at every pose. A binomial density view draws probability mass at integer outcomes. `density_at` uses the initial parameter values.

### Bind a ruler cursor to a probability

The bottom endpoint reads the single-trial probability on the x axis. The top endpoint reads the probability of two independent successes on the plotted curve. At 2 seconds the banner reads 0.50 and the cursor spans (0.5, 0) to (0.5, 0.25). Query both with `noema inspect-frame lesson.noema --time 2 --select p,cursor`.

```noema
dsl_version = "0.2"
scene "Two independent successes" {
  world {
    param p: f64 = 0.2
    fn chance(x) = x^2
    fn mark_x(t) = p
    fn mark_y(t) = t * chance(p)
    curve both = plot(chance, range: [0, 1]) @role(primary)
    curve cursor = parametric(mark_x, mark_y, t: [0, 1]) @role(contrast)
    axes unit = axes_2d(x: [0, 1], y: [0, 1], step: 0.25, labels: true)
  }
  beat compare (template: top_formula_bottom_visual) {
    slot.banner: @p
    slot.canvas: [unit, both, cursor]
    caption: "Square the single-trial probability for two independent successes."
    cue vary (duration: range(4s, 4s, pref: 4s)) { sweep(@p, to: 0.8) }
  }
}
```

## Beats and cues

Use a named template and declare its slots. Use seconds (`s`) for cue ranges, degrees (`deg`) for angle quantities, and percent (`%`) for explicit slot weights. The lexer also recognizes logical units (`vu`). World geometry takes mathematical coordinates. The [template guide](template-macro-map.md) lists the current templates and examples. `slot.canvas: [grid_2d(), @v]` creates a geometric panel. `slot.banner: claim = (@v == @w)` creates a formula. Use `slot.notes: [note(claim, text: "Compare the two sides")]` after declaring that formula to align the note with its row.

- In a beat, use `subject: read_x(@pdf)` or `subject: read_y(@pdf)` for one plotted entity in a slot of that beat. The compiler measures its settled visible extent along that axis in each containing panel. Below 12% it can emit `W_SMALL_SUBJECT`.
- Set `phrasing: Setup`, `Build`, `Reveal`, or `Settle`. `Settle` creates a phrase barrier. Foreground geometry and labels set a shared world scale across the phrase. Ambient grids can clip to each viewport.
- Use `duration: range(0.8s, 2.2s, pref: 1.3s)` for cue timing. Use `seq { ... }` or `par { ... }` inside a beat. Buffer short captions and formula steps into the cue's reading time.
- Use `reveal(eq2)`, `reveal_steps([eq2, eq3], stagger: 0.5s)`, or `stagger(0.5s) { reveal(eq2) reveal(eq3) }` inside a cue.
- Use `hide([@a, @b])` to fade objects out within a beat, `pulse(@v)` to highlight an object, and `trace(@v)` to show the path of a transformed 2D point or vector.
- Use `grid_2d(transformed: @A)` or `plane(transformed: @A)` when `plane` is a declared grid alias. `warped_by` applies to grid views, including declared aliases.
- Inside a cue, use `camera: frame([@a, @b])` to pan at the current scale, `camera: zoom_to([@a, @b])` to explicitly reframe with a scale change, or `camera: lock` to hold the pose through the cue. The `zoom_into_term` macro accepts `zoom: true` to opt into camera zoom.
- Use `focus([@a, @b], backdrop: dim)` or `link_pulse(eq.@symbol, [@target])`. Focus affects visual emphasis only. Formula targets must exist in the named equation.
- Set `canvas_carryover: backdrop_dim` in the options of a beat without an active canvas to retain a subdued snapshot of the previous foreground. Use `canvas_carryover: exit` for an intentional exit, including a replacement by a new subject in the next canvas. The compiler reports `W_IMPLICIT_MASS_EXIT` for large unmarked exits between non-Settle beats.
- Use `annotate(@target, text: "...", layer_policy: overlay_with_halo)` for a short callout. `measure(@v, ratio: @r, style: bracket_pulse)` takes a vector and a numeric scalar.
- Use `annotate(angle_between(@v.before, @v.after), text: "Turn", layer_policy: overlay_with_halo)` to display the angle between the beat's opening and closing vector states.
- Optional transitions include `transition: crossfade`, `wipe`, `instant`, and `morph_along(@path)`.

## Equations and proof boundaries

Use an explicit rewrite where a concrete algebraic operation matters, for example `eq2 = rewrite(eq1, op: move_term(@lambda * @v, to: lhs))`, `eq3 = rewrite(eq2, op: factor_out(@v))`, or a checked target `eq3 = rewrite(eq2, to: ((@A - @lambda * I) * @v == 0))`. For scalar substitution use `substitute(@name, using: eq_def)` with a defining equality. The tensor rewrite layer supports connection-aware substitutions and factors in its checked algebra scope. See the [field and tensor example](../examples/field-and-tensor.noema). The engine checkout also includes `examples/einstein-field-equations.noema` for a larger tensor scene.

For a concrete eigenvector proof, use the matched eigenvector and eigenvalue from the same matrix in each row, as in the [eigenvector example](../examples/eigenvector-intuition.noema). Keep the generic comparison vector separate. In quoted captions and notes, use plain language or ASCII indices if the renderer flags a glyph. Use Typst math such as `as "lambda_1"` for a subscripted symbol.

Write a formula with one relation or a chain, for example `eq = (@a == @b != 0)`. Supported relations are `==`, `!=`, `<`, `<=`, `>`, `>=`, `~=`, and `propto`. Use `=>` between propositions. An ordered comparison requires scalar operands. A compiler-checked numeric relation differs from a symbolic proposition declared by the author.

Successive rows in `slot.derivation` are checked for equivalence. Let independent statements use slots such as `slot.formula` or `slot.banner`. The engine's rewrite verifier has a finite set of supported equivalences and identities. Compile each step before claiming proof.

## Authoring red lines and sandbox

- Keep the script declarative. Use typed primitives and bounded sampling instead of general-purpose loops, recursion, and mutable local variables.
- Use cue-driven parameter changes. Arbitrary per-frame updater callbacks are outside the DSL.
- Use world coordinates to describe mathematical objects. Pixel coordinates and raw colors are outside the DSL.

The sandbox is a typed constructor. Use only the approved deterministic programs `orbit`, `pulse`, or `lissajous` and supply their numeric parameters and world-space envelope. For example, `procedural marker = sandbox(program: orbit, params: [0, 0, 2, 0.9], envelope: [-2, -0.9, 4, 1.8], tier: Tier1CpuPure)`.

## Numerical and symbolic scope

Use finite inputs within constructor limits. A field-driven drawing or convergence estimate illustrates the supplied model. Arbitrary symbolic integration, limit proofs, and coordinate-dependent metric curvature require additional mathematical definitions and verification.

## Compile a script

Use `noema compile lesson.noema --json-diag -o lesson.ir.json` for routine authoring. Use MCP check or the CLI to inspect layout and evidence to check the plan. For an explicit audit, see [review and repair](overload-repair.md).

## Frame evidence and annotations

Export defaults to 60 fps, interactive preview to 30. Choose 30 or 60 in the viewer and step to the neighboring frame. Use `noema export lesson.noema --fps 24 -o lesson.mp4` for a specific delivery rate. `--manifest delivery.json` records the resolved output settings. `--no-captions` omits the movie footer.

`caption: "…"` in a beat supplies the fallback explanation. Inside a cue the same syntax overrides it for that cue. Give parallel cues at most one active caption. An empty cue caption clears the footer for the interval. The same timestamped text is available to an external compositor.

Inside a cue use `callout(@v, text: "Minimum stretch", side: right, align: left)`. Side accepts auto, left, right, top, bottom; align accepts auto, left, center, right. Supply `view: canvas` when the target appears in more than one view. The solver connects a visible 2D contour or vector tip to a horizontal landing and places the text. Use one stable mathematical entity for the label and the measured quantity.

`noema inspect-frame lesson.ir.json --frame 3000 --fps 60 --select theta` queries the 50 s sample. Choose `--time` for an exact time. For axes and curves use `--view canvas` and optionally `--space panel`; world is the default. A half-open `--range 0..120` or `--range all` streams JSONL. Keep the protocol version, scene hash, frame and returned units when bridging into other renderers. Reuse the unrounded value for geometry and the display text for on-screen numbers.

`noema review lesson.noema --beat intro --measure theta` reports local failures, warnings and parameter extrema at export frames. Use `--details report.json` for full findings or `--contact-sheet evidence.png` for overviews and local crops. `--cache-dir PATH` selects a cache and `--no-cache` forces a fresh review. Run `noema check lesson.ir.json` for full reference checks before final delivery.

### Share a computed readout across a shot

In `world` declare `param p: f64 = 0.2`, `fn chance(x) = x^2` and `readout both_chance = chance(p) as "p^2"`. Use `slot.formula: [p, both_chance]` in a split template. Sweep `p` and reuse `chance(p)` for geometry. Readouts display two decimals. Compare the unrounded `value` in inspect-frame and inspect the rendered digits near a rounding boundary. Keep expressions finite for the entire scene. See [stretch](../examples/stretch.noema) and [probability](../examples/two-trials.noema).

For a transformed vector use `measure(@e1, ratio: auto, style: bracket_pulse)` after its matrix transform, or give a named numeric scalar to check an independently specified value. Inspect-frame exposes signed measure bindings, vector shafts and chord definitions. Keep before and after views at common scale. Use [observations](evidence.md) for statements about the whole path.
