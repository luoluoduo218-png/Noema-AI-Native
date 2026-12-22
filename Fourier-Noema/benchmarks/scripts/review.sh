#!/bin/bash
set -eu
source ./env.sh
python benchmarks/scripts/sheet.py final 1 2 3 4 5
python benchmarks/scripts/sheet.py final 6 7 8 9
python benchmarks/scripts/clips.py
python benchmarks/scripts/gallery.py
python benchmarks/scripts/captions.py
