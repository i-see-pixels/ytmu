#!/usr/bin/env bash
# Starts the installed ytmu, waits until its tools are installed, and checks that
# it works. Leaves target/screenshot.png. Used by GitHub Actions.
set -euo pipefail
cd "$(dirname "$0")/../.."

"${YTMU:-ytmu}" &
app=$!
for _ in $(seq 240); do
    [ -f "${XDG_DATA_HOME:-$HOME/.local/share}/ytmu/installed.txt" ] && break
    kill -0 $app
    sleep 1
done
sleep 10
import -window root target/screenshot.png
kill -0 $app
pgrep -P $app -f 'Answers ytmu'
kill $app
