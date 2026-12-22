# Test the judgment in the shot

Use a JSON object with version 1, question, transfer and goals. The transfer question is for a learner and has no automatic score. Keep the same plan when comparing layouts. Run `noema evidence scene.noema --plan scene.plan.json --fps 60` or MCP evidence with scene_id and the inline plan. Compare a second compiled variant with compare_to. Inspect failed frames. A missing ID, invisible subject or empty window cannot satisfy a goal.

Each goal specifies during (unique cue or beat ID), entity, at (first, middle, last or all), optional view and skip_seconds for a declared entrance transition, and condition. The window includes its start and excludes its end. A negative gap means two disks overlap.

| condition.kind | Observation |
| --- | --- |
| visible | Foreground subject present |
| same_line | Both shaft endpoints within 0.01 vu of span_line(entity) |
| signed_label | Active verified measure and visible shaft in that view |
| signed_scale | Add a signed value to compare actual before and after displacements. |
| length_ratio | Add measure_cue. Both projected displacement components in after must equal the signed factor times those in before. |
| distinct / merge | Two projected point disks have positive clearance / touch or overlap |
| readout | Add value and tolerance. Check the real number and its rendered digits. |
| slope | Add readout. Match the chord slope to a displayed quantity. |
| endpoint | Add axis (x or y) and readout. Match the last world coordinate of a visible curve to the displayed quantity. |

See [eigenvectors](../examples/eigenvector-intuition.plan.json), [secants](../examples/secant-sweep.plan.json) and [two trials](../examples/two-trials.plan.json). Maximum 64 goals, 24000 observations and 240 fps per evaluation. Use several short windows for long lessons.
