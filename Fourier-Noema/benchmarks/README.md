# Measurement guide

## Provenance

The English edition writes preview and final chapter records to raw-data. The original production records live under baseline. Each job has a JSON summary, a frame log, a process sample log and an encoder log. An empty encoder log means FFmpeg printed no errors. File paths in historical job records are relative to the original run. Resolve their stems under baseline/raw-data, baseline/initial/raw or baseline/typeset/raw. Historical video hashes refer to that run. Only the current English film, its derivatives and the unchanged 78 selected stress clips are included as playable media.

The original run comprised 155 measured jobs. The original performance.csv covers 134 jobs and archived.csv covers the other 21. The archive includes replaced surface and equation measurements, an early failed numerical assertion and a superseded motion scan. Earlier production logs preserve failed attempts, including a stopped voice experiment. No audio files are distributed. Local paths in build logs were generalized and the session identifier was removed. The numerical token counters are unchanged.

## How to read a job

- The first line of the frame log reports process initialization through worker setup. The remaining columns are frame number, instrumented math time, update time including math, drawing time including image transfer, pipe write time and elapsed time through delivery. Times are seconds.
- The first delivery includes lazy initialization and waits for the first parallel batch. It measures the handoff to the encoder. Median, P95 and P99 in the tables describe update plus draw time per frame. Multiple frames can execute simultaneously.
- Wall time starts before launching the renderer and ends when both processes exit. The supervisor polls at roughly 100 ms intervals. Offline throughput divides delivered frames by wall time. Output frame rate controls playback.
- Resource samples contain elapsed seconds, render CPU percent, render RSS bytes, encoder CPU percent and encoder RSS bytes. Aggregate CPU can exceed 100 percent. One fully occupied logical core represents 100 percent. Shared pages can be counted twice in summed RSS. Short peaks can fall between samples.
- The pipe can block while the encoder catches up. Neither pipe time nor encoder tail measures standalone encoding cost. GPU load, physical unified memory, energy, isolated cache time and uninstrumented math are unavailable. A missing measurement is never a measured zero.
- Each process starts with an empty in-process asset cache. The operating system's page cache was left alone. Repeat runs can benefit from that cache. There was no controlled system-wide cold start.

## Stress cases

| ID | Workload | Sizes |
|---|---|---|
| A | Linked epicycles and vectors, tiny-circle culling disabled | 100, 500, 1000, 2000, 5000 |
| B | Updated polyline samples | 1000, 10000, 50000, 100000 |
| C | Lit surface with changing heights, normals and colors | 32, 64, 128, 256, 512 samples per side |
| D | Particles in a radial shear field | 1000, 10000, 50000, 100000 |
| E | Manually matched mathematical subexpressions, indices and matrices | One five-row sequence |
| F | Circular filtering of a real two-dimensional FFT | 256, 512, 1024 pixels per side |
| G | Moving targets, elbow leaders and numeric labels in separate cells | 10, 50, 100, 200 |

Each case has three runs of 300 frames and a 180-second timeout. Groups ran in forward, reverse and rotated order. Revisions to C and E were measured again. The chapter timeout was 1800 seconds. The native renderer used five frame workers and the encoder used five threads. See [the runner](scripts/run.py) and [the test scenes](../noema/source/src/scenes.rs).
