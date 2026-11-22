#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -eq 0 ]; then
    echo "usage: report-size.sh FILE..." >&2
    exit 2
fi

summary="${GITHUB_STEP_SUMMARY:-/dev/stdout}"
{
    echo "| File | Bytes | MiB |"
    echo "| --- | ---: | ---: |"
    for file in "$@"; do
        bytes=$(wc -c <"$file" | tr -d ' ')
        mib=$(awk -v b="$bytes" 'BEGIN { printf "%.2f", b / 1048576 }')
        echo "| $(basename "$file") | $bytes | $mib |"
    done
} >>"$summary"
