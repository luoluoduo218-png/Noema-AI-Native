# Planning and visual design

## Find the action that explains the math

Start with the audience's existing intuition. When a common prediction is informative, show it, test it with a simple case, and let the viewer see where it breaks. For eigenvectors, track a generic arrow and an eigendirection as the same matrix acts on both. An unmoved span line makes the difference visible. Introduce the equation after the geometric distinction is legible.

For a longer lesson, build a shot list with question, action, insight, and visual prerequisites. A useful arc is question → concrete case → invariant or contrast → formal statement → settled result. Select the stages the lesson needs. Put a `Settle` after a dense reveal or near the conclusion. A pause after two or three active beats is a pacing heuristic. Check actual cue times and reading load.

| Audience | How to make it legible |
| --- | --- |
| High school | Start with visible numbers, plain language, and one variable at a time. |
| Undergraduate | Show a concrete case, then introduce the standard notation beside its geometric referent. |
| Graduate | Tie the motion to a hypothesis, invariant, or boundary case. State each premise that does mathematical work. |
| Applied | Show an input, its effect on the output, and what changes when one parameter crosses a useful threshold. |

## Compose around a stable visual anchor

- Give one object or relationship the highest emphasis in each beat. Use `primary` for the main subject, `invariant` for the property or identity that carries, `contrast` for the comparison, and `operator` for the acting operation. Assign `ambient` to structure such as a reference grid. Use a label, position, or shape as a second cue when color distinguishes two important quantities.
- Keep entity IDs, roles, axis ranges, and relative scale stable through a comparison. Use `focus` for emphasis, and reserve explicit camera changes for details that are otherwise unreadable. Check both frames when changing from a large canvas to a narrow split. Check the protected contour or curve under `backdrop: dim`.
- A caption should tell the viewer what changed or where to look. Keep it short enough to read while watching the action. Use one or two local callouts at a time. For a formula, reveal a single operation, use its term selector to point to the live geometry, then give the viewer time to connect them. Switch to a proof layout for a stretch of pure algebra.
- Give a change one coherent motion over its cue. Hold the axes and keep the moving input in domain. For a positive approach across orders of magnitude, use a log sweep. For a discrete transition, let the change happen at meaningfully separated states. Inspect the midpoint as well as the endpoints.
- When changing modes, decide what the viewer needs to retain. Keep the shared visual subject in canvas slots across beats. On a proof beat, retain a subdued `backdrop_dim` only if the geometry is still informative, or use `exit` when the argument can stand alone. Use the [template guide](template-macro-map.md) for slot forms.

## Pick a view from the mathematics

Choose the least reference information that lets the viewer answer the shot's question. For an area comparison, the shared baseline and height of the rectangles can establish the ratio. To read a coordinate, supply a unit or a labeled reference. When comparing distributions on one scale, preserve the domain and units across the comparison. In a close view of one distribution, identify its endpoints so the viewer can interpret the change of scale. Explain a visual encoding when the picture alone could imply a different quantity, such as vertical offsets used to separate one-dimensional samples.

Choose the encoding before the animation. To compare two vector magnitudes, draw proportional shafts with one scale and check a known ratio. To compare flow directions, use equal-length arrows. To show samples on a line, use a strip. To count repeated outcomes, use frequency stacks with the bin width and count axis made clear. Keep theoretical density or probability and empirical counts on separately identified scales. For a field that doubles, a fixed threshold follows a value through space, while relative levels show whether shape changes. Use a numeric legend when viewers must distinguish those cases.

Tie a numeric label to the quantity named in the caption. For an algorithm, distinguish sweep progress, the selected zero-based index, and the value stored in the cell. For a curve with a known pole, identify its location while planning and inspect the adjacent branches. In geometry, preserve the reference direction for an angle or the same endpoints for a length comparison. These choices can fit in the action or insight of the existing shot list.

| Domain | View and anchor |
| --- | --- |
| Linear algebra | Show a transformed grid with a ghost reference or pair the original and the image. Keep the same vector IDs and emphasize the span that survives. Choose clean eigenvalues and verify the chosen directions. |
| Calculus | Use fixed axes and a moving secant, tangent, or area boundary. Add a stationary reference for the limiting case. Check endpoint values and have all dependent marks follow the same parameter. |
| Derivation | Keep equivalent rows aligned and link a changing term to the same colored object. Put an independent observation in its own formula slot. |
| Probability | Start from area-proportional partitions or a density on fixed axes. Use the same seed when comparing sampling poses. Distinguish density height from event area, and show binomial mass at integer outcomes. |
| Discrete and ML | Keep cell or node positions fixed while one pointer, active edge, or error term changes. Use a clean input → operator → output view when explaining composition. |
| Geometry and physics | Show the construction before adding auxiliary lines. Keep the marked angle, length, flux region, or trajectory visible. Identify whether a field is a numerical model, a symbolic relation, or an illustration. |
| 3D | Start with an oblique view and a subdued background. Omit grid lines and contours unless requested or needed to teach parameter directions or equal values. A companion 2D section makes signed shape or slope easier to read. |

## Review 3D as geometry

Build a mesh and any attached `surface_curve` in the same world coordinates and canvas. Sample both from the same model and test depth at intersections and along contact lines. For a curve that must sit on a coarse mesh, use the mesh's piecewise planar surface or refine the tessellation where the curve departs from it. Keep indexed triangles consistently wound, with intentional seams and enough samples around the silhouette. Inspect a target-size render for angular edges, shading bands, depth glitches, and captions crossing the subject.

Use a supported camera motion only after testing its exact form with the installed engine. The 0.2 [mesh example](../examples/surface-section.noema) uses a fixed projection. Its sharp fold follows the function. Check for faces that project edge-on and remove grid lines that coincide with important features. The example dims the sheet while emphasizing the crease and the section, which otherwise blend into the lit face. A smooth curved surface may require different mesh sampling and renderer support. Compare the preview with an exported frame if the request is about output fidelity.
