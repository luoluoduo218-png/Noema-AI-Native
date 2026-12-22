# Diagnostic Repair and Visual Review

Save the source, reproduce with the local Noema CLI, and inspect `code`, `message`, location, `metrics`, and `suggestions` from `compile --json-diag`. Capture both streams. Fix the earliest root cause and compile again. A marked line can be the constructor site even when the failure comes from its values.

| Diagnostic | Action |
| --- | --- |
| `E_SYNTAX`, `E_TYPE`, `E_DIMENSION` | Check the exact constructor form, reference scope, tensor variance, and component dimensions. |
| `E_MATH` with catalogue determinant message | Preserve the required spectrum with a verified literal matrix. See the example below. |
| `E_EIGENPAIR`, `E_NOT_INVARIANT`, `E_MEASURE_RATIO` | Inspect the signed projection, vector and residual. Fix the paired value or pose the wrong prediction explicitly as a question. |
| `E_FIELD_CONTRADICTION` | The declared data contradict a sampled equality. Correct the fields or separate illustrative and physical quantities. |
| `E_READOUT_DOMAIN` | Keep the displayed function defined throughout the parameter range. |
| `E_MATH_ASSERTION` | Check the input and derivation. Preserve the assertion if the scene claims a verified property. |
| `E_UNPROVEN_ASSERTION` | Supply components or provenance, or declare a justified premise with `assume`. |
| `I_MATH_ASSUMPTION` | Report the assumption as a premise. Supply explicit components or provenance if the lesson calls for proof. |
| `E_TENSOR_RELATION`, `E_REWRITE_UNVERIFIED` | Check rank and algebra on both sides. Break an unsupported leap into verifiable steps or present independent claims in a formula slot. |
| `E_TYPESET` | Separate DSL identifiers, Typst math, and plain text. For missing glyphs in a caption or note, use supported text such as `first eigenvalue` in place of `λ₁`. Use `as "lambda_1"` for math notation. |
| `E_TIME_INFEASIBLE` | Inspect `metrics.cues` and `metrics.iis`. Shorten a caption, split the material, or increase the maximum cue duration. |
| `W_PLOT_DOMAIN` | Inspect the named plot or filled region. Check the function's real domain and both sides of each gap. Declare a known interior exclusion with `breaks` or narrow the drawing interval to the intended branch. If the model has a genuine pole, preserve its gap. |
| `E_PEDAGOGICAL_OVERLOAD` | Reduce simultaneous entities, split the beat, or use a roomier layout. Read the reported metrics and suggestions when supplied. |
| `E_INK_OVERLAP` | Render the reported time with its neighboring frames. Move or shorten the local label, give the formula more room, or stagger competing marks while preserving the geometry being explained. |
| `W_IMPLICIT_MASS_EXIT` | Read `metrics.exiting_ids`. Carry a still-relevant subject into the next slot, use a subdued snapshot on a proof beat, or declare `canvas_carryover: exit` for an intentional exit. |

If the compiler reports `unknown axis option`, use `axes ax = axes_2d(x: [-2, 2], y: [-1, 4], step: 1)` and put it in the same canvas slot as `curve graph = plot(f, x: [-2, 2])`. In a rewrite failure, check the first equation before the operator. A comparison vector that fails the eigenvector relation belongs in the counterexample beat. Use a genuine matched eigenpair in the proof.

## Preserve the intended matrix

`nice_matrix_3x3(eigenvalues: [3, 1, -2], det_p_max: 6)` fails because the eigenvalue differences are 2, 3, and 5. Their greatest common divisor is 1, so no permitted nonunit determinant divides all three. Raising the cap within the accepted range leaves this case unchanged. For a scene requiring this spectrum, use a literal matrix and verify its properties in `world`.

```noema
mat H3 = [[2, 1, 0], [1, 2, 0], [0, 0, -2]] as "H_3D" @role(operator)
scalar [l1, l2, l3] = eigenvalues(H3)
assert distinct_real_eigen(H3)
assert equal(l1, 3)
assert equal(l2, 1)
assert equal(l3, -2)
```

This matrix has two positive eigenvalues and one negative eigenvalue. The upper block keeps the first two eigendirections off the coordinate axes. If eigenvectors or matrix entries are also part of the lesson, verify those constraints before replacing the matrix.

## Overload circuit breaker

Split at cue boundaries. Preserve the world block verbatim, unaffected beats, equations, parent slot items, cue order and timing, targets, narration spans and explanation. Distribute the caption across the children in order. Keep the original entry and final phrasing. Every child must be smaller and the visible peak must fall when the parent can be solved.

Use MCP repair with original and candidate DSL strings, beat, children and optional plan. There are two attempts per original and beat in a connection. The CLI records attempts in .noema-repairs beside the output or in a session directory specified by --session. Keep the same directory throughout a repair. The legacy --round flag only checks the expected attempt.

```sh
noema skill-repair original.noema candidate.noema --beat crowded --children first,second --plan lesson.plan.json -o repaired.ir.json
```

## Small quantitative subjects

For `W_SMALL_SUBJECT`, read the beat, panel, reading axis, measured fraction and sample time from the diagnostic. Inspect that frame. A common axis can intentionally make one distribution narrow. Keep the comparison when it answers the question, then show the same entity in a local view with readable endpoints. When the shot is already a detail view, adjust the axis range, camera framing, or panel allocation and inspect it again.

## Timestamped review

Map notes such as `[t=4.2s | beat=intro]` to the scene timeline using `noema inspect-ir scene.ir.json`. Inspect the surrounding phrase to determine whether the change belongs in a shared world binding, the current beat, or a template boundary. Preserve stable entity IDs and unrelated timing.

- Insufficient reading time can be addressed with a longer cue range or an earlier focus.
- Dense geometry can be addressed by splitting the beat, moving an annotation, or selecting another template.
- A missing connection between a formula and a figure can be addressed with `link_pulse(eq.@symbol, [@target])`.

Recompile, run `noema check scene.ir.json -o check.json --contact-sheet findings.png`, and inspect frames immediately before and after the changed boundary. Sample a particular frame with `noema preview scene.ir.json --time 4.2 -o frame.png`. If the scene passes checks but loses its visual subject in playback, inspect scale, role, visibility, and camera movement over the whole cue.
