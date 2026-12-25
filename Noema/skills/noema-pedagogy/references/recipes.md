# Repeated scenes

Use project.chapters, with any of these optional fields.

    {"parameters":{"speed":1},"style":{"seconds":4,"accent":[78,205,196]},
     "templates":{"spin":{"kind":"rotation","turns":"$speed","invariants":[["re^2+im^2",1,1e-6]]}},
     "chapters":[{"id":"a","use":"spin","focus":[1]},
                 {"id":"b","use":"spin","phase":1,"seconds":{"follow":"a","scale":1.5},"depends_on":["a"]}]}

- Template fields are copied once. Local overrides win. Parameter references use whole values like "$speed" in component, sketch, title, label, caption, params, seconds, accent or focus. No substitution in source, IDs, paths or evidence. Use edit with {"job_id":"…","parameters":{"speed":2}}. Combine with changes. Changing a bound field directly replaces that link. For inline DSL or SVG use exact original pairs. Combine fields in one edit, e.g. `{"changes":{"wave":{"replace":[["old","new"]],"focus":[2]}}}`. Each fragment must occur once and edits must be disjoint.
- Use seconds="auto" for caption-paced components and custom chapters. It also reserves time for checks and focus. Follow a previous component or custom chapter with scale and add in seconds. Keep numeric durations for exact cues. Automatic timing can add up to one second for undersampled motion or stages on flexible, unlinked components without checks after zero. It never changes the delivery fps. Use camera="auto" for visibility planning or "orbit"/"fixed" for a specific motion on parametric surfaces. Optional style supplies seconds, accent or camera defaults.
- Invariants use [measured expression,independent target,tolerance] at up to five distinct frames. Use actual metric names. Include separate checks for direction, sign and other claims. A conserved radius cannot prove frequency.
- depends_on lists earlier IDs for transitive rechecks. A from copy keeps explicit links but other fields stay a snapshot. Edit dependent narrative and checks deliberately. For structural edits repeat `draft` on the file or pass `base_id` with a revised inline project. Use inspect only for specific details.

See [inputs](inputs.md) for named checks and frame anchors. Keep `"last"` or `{"frame":12}` unchanged when retiming. Numeric seconds stay fixed. Plots add one second of hold. Focus-only edits on built-in components can reuse checks and overlapping samples. For rejected edits see [preflight](preflight.md).

Custom drawings can reuse one module with different inputs. Template overrides and from/set merge the top level of params. Nested values replace a whole field. An inherited check remains frozen, so use a template with separate checks when the expected result changes.

    {"parameters":{"travel":1200},"templates":{"move":{"custom":"intro","params":{"start":200,"distance":"$travel"}}},"chapters":[{"id":"a","use":"move","seconds":4,"checks":[[0,"x",200,0.001]]},{"id":"b","from":"a","set":{"params":{"distance":600}}}]}

On custom focus-only edits, Noema can reuse overlapping tiles and their checked measurements. Current checks and analytic agreement still run. Changing a module, parameters, private assets or a declared dependency invalidates affected chapters.
