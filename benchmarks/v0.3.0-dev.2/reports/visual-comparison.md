# Noema visual inspection

This is a single-engine review. There is no second image stream. The original review sampled each chapter at 10, 30, 50, 70 and 90 percent of its duration. This archive includes selected full-resolution stills. The contact sheets below are reduced views. Each motion link covers twelve consecutive decoded frames starting at the chapter midpoint. This review does not certify every transition or subpixel feature.

|Chapter|Still sheet|Motion|Observation|
|---|---|---|---|
|1|[Turns](../output/1.mp4.png)|[Frames](../screens/motion-1.png)|Real and imaginary traces share the tip’s phase. Axis shadows remain legible. The opening fades up from black.|
|2|[Sums](../output/2.mp4.png)|[Frames](../screens/motion-2.png)|The moving sample crosses the four rows. Two small blue magnifications show the jump and plateau. High-order ripples approach the output pixel limit.|
|3|[Gibbs](../output/3.mp4.png)|[Frames](../screens/motion-3.png)|The red excess stays visible. The global rectangle becomes a thin line near 1,000 terms.|
|4|[Circles](../output/4.mp4.png)|[Frames](../screens/motion-4.png)|The first zoom trial lost the tip. A corrected translation keeps the chain centered. The highest magnification is dense. The final outline is visible without the chain.|
|5|[Signal](../output/5.mp4.png)|[Frames](../screens/motion-5.png)|Width normalization corrected an off-screen projected axis. Small amplitude labels are close to the traces at some views. The winding stage uses actual complex means.|
|6|[Convolution](../output/6.mp4.png)|[Frames](../screens/motion-6.png)|Reflection and translation precede the shaded product. The leader points to the overlap. The product disappears when the shift leaves the support.|
|7|[FFT](../output/7.mp4.png)|[Frames](../screens/motion-7.png)|The masked image, phase map, contrast-enhanced edges and phase donor are distinct. Phase swaps use discrete before-and-after states. The selected conjugate points are very close to DC.|
|8|[Heat](../output/8.mp4.png)|[Frames](../screens/motion-8.png)|A smaller projected footprint protects the bottom labels. The linked heat map is beside the surface rather than underneath it. The side map uses relative contour levels.|
|9|[Return](../output/9.mp4.png)|[Frames](../screens/motion-9.png)|Seven short reprises are separated by fades. The rotation and English closing line fade out together.|

## File checks

Full decode gave 19,800 consecutive frame timestamps and no adjacent identical decoded SHA-256 hashes. See [video metadata](video.json), [all hashes](../logs/frames.sha256) and [dark interval samples](../screens/dark.png). The detector flagged eleven intervals using a five-percent luma threshold. The opening and closing fades are intentional. The 180-second flag is the sparse single-circle scene and the final chapter contains deliberate dips between reprises. The detector classified these mostly dark backgrounds as black. No unintended blank section was identified in the sampled images. Equally spaced timestamps and unique hashes do not exclude animation stutter.

Every stress MP4 has 300 timed video samples at 1920 × 1080 and 60 fps according to its MP4 sample tables. See [stress file checks](stress-media.json). The E1 matrix transition overlapped text. E2 separated the matrix phase but still blended two expressions and passed through a nearly empty frame. E3 moves the coefficient term and matrix into different rows, staggers replacement and preserves the coefficient color. See [the revised preview](../previews/e3.png). E1 and E2 are retained for measurement and defect reproduction. The variants have different workloads. Do not pool their performance.

## Motion audit

The [motion scan](motion.csv) excludes the header, progress line and captions. It crops the 1920 × 720 plot area beginning at row 234, downsamples to 480 × 180 and measures the grayscale range over all 30 frames in each second. In 634 of 660 seconds (96.1 percent), at least 100 pixels changed by 48 or more gray levels. At a stricter 200-pixel threshold, 623 seconds qualified. This is a visual change proxy. It can include numeric readouts and fades and does not prove that a given percentage constitutes mathematically meaningful instruction.
