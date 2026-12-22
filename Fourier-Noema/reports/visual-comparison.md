# Visual inspection of the English edition

The master contains 19,800 frames at exactly 1/30 second intervals. There were no identical adjacent decoded YUV frames. The five frames with maximum luma at or below 24 are frames 0, 1, 19797, 19798 and 19799, all within the opening and closing fades. The highlights contain 4,500 frames. All 78 stress files decoded to 300 frames at 60 fps.

The [English SRT](../shared/subtitles/en.srt) covers 660 seconds with 111 consecutive cues. Sampling each cue midpoint in the decoded master placed bright caption pixels within x = 124 to 1794 and y = 1001 to 1040. The mathematical scene ends above this band. The [cue table](captions.csv) records each measured box. The check validates text in the source and samples visible caption bounds. It does not perform character recognition on every frame.

![Caption samples](../comparison/screenshots/sample-captions.png)

## Review samples

Five PNGs per chapter and two-second motion samples are available in [screenshots](../comparison/screenshots). Times below are local to each chapter.

| Chapter | Still frames in seconds | Clip start | Focus |
|---|---|---:|---|
| 1 | 6, 18, 30, 42, 54 | 41 | Reversal and linked projections |
| 2 | 7, 21, 35, 49, 63 | 56 | Harmonic sums and fine ripples |
| 3 | 5, 15, 25, 35, 45 | 32 | Peak labels and changing horizontal scale |
| 4 | 12, 36, 60, 84, 108 | 104 | Nested circles and the retained outline |
| 5 | 7.5, 22.5, 37.5, 52.5, 67.5 | 48 | Depth and the winding center |
| 6 | 6, 18, 30, 42, 54 | 33 | Sliding overlap and integrated area |
| 7 | 8.5, 25.5, 42.5, 59.5, 76.5 | 74 | Spectrum, phase and contrast |
| 8 | 11, 33, 55, 77, 99 | 64 | Contours and cooling |
| 9 | 3, 9, 15, 21, 27 | 23 | Return to Euler's identity |

![Chapters one through five](../final12345.jpg)
![Chapters six through nine](../final6789.jpg)
![Motion samples](../comparison/screenshots/sequence.jpg)
![Stress cases](../comparison/screenshots/stress.jpg)

## Limits

The motion test samples every fifth pixel in x = 60 to 1859 and y = 128 to 959, excluding the title, progress bar and captions. It counts a frame pair when more than 0.1% of samples change by over six luma units. **86.31%** of pairs passed. At thresholds of 0.05% and 0.2%, the results are 89.99% and 77.41%. See [chapter statistics](motion.csv) and [all frame pairs](../benchmarks/results/motion.csv). Pixel motion alone cannot establish the educational meaning of the change.

The Gibbs window has a minimum display width. The epicycle pen can move abruptly between reconstruction passes. Dense circles are difficult to distinguish at maximum magnification. The upper heat surface hides part of the lower map, and leaders can cross grid lines. Inspection used sampled images and temporal sequences alongside automated checks of the whole film.
