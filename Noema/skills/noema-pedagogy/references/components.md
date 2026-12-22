# Native project components

    {"require_evidence":true,"chapters":[{"id":"orbit","seconds":4,"label":"Vector","component":{"kind":"rotation"},"checks":[{"at":1,"metric":"im","value":1,"tolerance":1e-8}]}]}

Optional title, caption and label are single lines. Checks sample frame floor(at × fps) in chapter seconds. The normalized chapter time q is frame time divided by seconds. Each component is an object with kind and the fields below. A component can also be the name of a preset in the project's components dictionary.

- rotation takes turns (1) and phase in radians (0). signal takes terms as [amplitude, cycles per chapter, phase] triples. Metrics re and im are the coordinates of the sum.
- epicycles takes svg (one closed SVG path d), samples (power of two, 16–65536), counts (positive, below samples and at most 8192), zoom (1–512), full (draw tiny circles too). Each count gets one equal-duration pass. Arc-length samples are centered and normalized to unit maximum radius. DC precedes signed frequencies ordered by decreasing magnitude. Metrics components, re, im, rms exclude DC from the circle count.
- image takes png (rooted square image on black) or grid and row-major grayscale pixels in [0,1]. Grid is a power of two from 2 to 1024. radius is a pair of Fourier bin radii. Set high_pass:true for the complement of the centered disk. Metrics radius and rms use the unclipped result.
- surface takes grid and row-major heights in [-1,1]. heat takes grid (128), positive alpha, nonnegative until and modes as [m,n,amplitude] on the zero-boundary unit square with time q × until. Each sine product decays by exp(−απ²(m²+n²)t). Grids use 2–512 samples per axis. Metrics max and center refer to the grid maximum and index floor(grid/2) on both axes.
