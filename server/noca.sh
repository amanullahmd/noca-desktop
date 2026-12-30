#!/bin/bash
# Called by the NOCA app through SSH: one base64 line per docker compose argument on stdin.
cd "$(dirname "$0")" || exit 1
args=()
while IFS= read -r line; do args+=("$(printf %s "$line" | base64 -d)"); done
exec docker compose -f compose.yaml -f compose.server.yaml "${args[@]}" </dev/null
