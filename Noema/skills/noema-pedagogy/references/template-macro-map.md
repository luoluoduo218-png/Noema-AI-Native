# Beat Templates and Teaching Macros

Choose a layout for the relationship viewers need to see. The table uses representative slot names. Supply only the slots your beat needs.

| Template | Typical slots | Use |
| --- | --- | --- |
| `full_canvas_stage` | `canvas` | One visual argument |
| `split_canvas_derivation(65%, 35%)` | `canvas` and `derivation` or `formula` | Geometry alongside symbolic work |
| `before_after_dual` | `before` and `after` | States on a synchronized viewport |
| `top_formula_bottom_visual` | `banner` and `canvas` | A headline formula with a wide figure |
| `side_by_side_matrix_geo` | `matrix` and `canvas` | A matrix or concrete tensor beside its geometric consequence |
| `zoom_inspector` | `main` and `inspector` | Main view and a focused detail panel |
| `proof_ladder` | `derivation` and `notes` | Equivalent steps and anchored margin text |
| `input_machine_output` | `input`, `operator`, and `output` | Composition and transformation pipelines |
| `grid_gallery` | `gallery` | Two to four comparable cases. A single list can be laid out as cells. |
| `title_thesis_card` | `title` and `thesis` | A question or conclusion with caption or formula content |

A `caption` is a beat property. Named weights such as `split_canvas_derivation(65%, 35%)` are proportions. Use `grid_gallery` with a list of entities. A `2x2` token is outside the weight syntax.

## Teaching macros

Use these named forms directly inside a beat. See [the eigenvector example](../examples/eigenvector-intuition.noema) for macro placement.

| Form | Effect and authoring rule |
| --- | --- |
| `use macro example_first(concrete: [@a], general: [eq], link: [@a])` | Reveals numeric and symbolic material and draws attention to the link. Declare the contents in a slot. |
| `use macro invariant_tracking(subject: [@e1, @e2], transform: @A, trace: span_line)` | Marks the subjects as invariant. With a 2×2 matrix, transforms them and adds optional vector span lines. Use `ghost` for a field-driven symbolic link to a 2D field. |
| `use macro transform_and_compare(space: @grid, by: @A, highlight: [@a, @b])` | Transforms the selected geometry by a 2×2 matrix and focuses the named objects. |
| `use macro zoom_into_term(eq: eq1, term: @lambda, target_geo: @target)` | Pulses the named term and associated geometry. Add `zoom: true` for intentional zoom. Use an inspector slot for a separate detail view. |
| `use macro counterexample_break(claim_caption: "Test this claim", naive: @a, counter: @b)` | Paces a claim and reveals its counterexample. Supply the underlying visuals in the beat. |
| `use macro before_after_side_by_side(before: [grid, @v], after: [grid(transformed: @A), @v], sync_camera: true)` | Populates both slots. Omit explicit `before` and `after` slots when using this macro. |

A macro may introduce cues and affect the schedule. Read the emitted beat and cue times before placing subsequent events. Use precise cue primitives when the lesson needs different timing.

For a misconception, start with `full_canvas_stage` or `before_after_dual`. For concrete-to-general reasoning, use a geometry and formula split with `example_first` or explicit reveal cues. For an invariant under a matrix, start with `side_by_side_matrix_geo` or `full_canvas_stage` and `invariant_tracking`. For a single term, declare the equation first and then use `zoom_into_term` or `link_pulse`. Let a pure proof use `proof_ladder` with small checked rewrites and row-bound notes.

## Phrasing

`Setup` introduces the question. `Build` develops the example. `Reveal` marks the visible insight. `Settle` closes a phrase and allows the camera and timing solver to stabilize the result. Give readers time when important symbols first appear.
