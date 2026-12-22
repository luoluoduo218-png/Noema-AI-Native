#!/bin/bash
set -eu
source ./env.sh
cd noema/output
for i in {1..9};do echo "file 'final$i.mp4'"; done >chapters.txt
/usr/bin/time -l ffmpeg -v error -y -f concat -safe 0 -i chapters.txt -map 0:v:0 -an -c copy -movflags +faststart Fourier-Analysis.mp4 2>../../benchmarks/logs/concat
mkdir -p ../../comparison/highlights
/usr/bin/time -l ffmpeg -v error -y -i Fourier-Analysis.mp4 -vf "select='between(n,4980,5369)+between(n,7650,8969)+between(n,10080,10619)+between(n,13710,14009)+between(n,14700,15509)+between(n,17220,18359)',setpts=N/30/TB" -an -c:v libx264 -preset veryfast -crf 17 -pix_fmt yuv420p -movflags +faststart ../../comparison/highlights/Noema.mp4 2>../../benchmarks/logs/highlights
