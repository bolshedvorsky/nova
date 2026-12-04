#!/bin/bash
# capture.sh <label> - save a screenshot of the running Nova VM (started with --control) as docs/screenshots/v<version>-<label>.png
# The version is 0.5.<number of prompt rows in docs/PROMPTS.md>, the same number the OS prints in `ver`.
set -e
cd "$(dirname "$0")/.."
label="$1"; [ -n "$label" ] || { echo "usage: $0 <label>"; exit 1; }
n=$(grep -c '^| [0-9]' docs/PROMPTS.md)
out="docs/screenshots/v$(cat VERSION).$n-$label.png"
python3 scripts/utm.py shot "$out"
echo "$out"
