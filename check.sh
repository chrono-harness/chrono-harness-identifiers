#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
launcher=$(mktemp -d /tmp/identifiers-launch.XXXXXXXX)
trap 'rm -rf -- "$launcher"' EXIT
rustc --edition=2024 .chrono-harness/check.rs -o "$launcher/check"
"$launcher/check" "$0" "$@"
