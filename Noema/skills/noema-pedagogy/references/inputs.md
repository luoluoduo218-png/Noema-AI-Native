# Timed checks and contrasts

Generated from the built-in input table. Checks accept an object or an array in this order.

    ["at", "metric", "value", "tolerance"]

Use local seconds, "first", "last" or {"frame":12} in checks and focus. Frame numbers start at zero. The end instant is excluded. Only auto-repaired focus accepts the exact end. A plot adds a one-second hold.

| Kind | Metrics | One allowed contrast field |
|---|---|---|
| plot | scene evidence | plot, at, sweep |
| rotation | re, im | turns, phase |
| signal | re, im | terms |
| epicycles | components, rms, re, im | svg, counts |
| heat | max, center | alpha, modes, until |
| image | radius, rms | pixels, radius, high_pass |
| surface | max, center | heights |
| parametric | x, y, z, rho, scan axis (u by default), value if scalar | xyz, probe, sweep, scalar |
| dsl | scene evidence | source, replace |

Automatic metric corrections include real → re, real_part → re, imag → im, imaginary → im, imaginary_part → im, centre → center, ρ → rho, maximum → max.

Optionally use contrast="auto" for a supported built-in or scalar plot. For DSL specify source or replace as a unique [old,new] pair. An explicit contrast changes one mathematical input. Custom Rust uses separate checks.
