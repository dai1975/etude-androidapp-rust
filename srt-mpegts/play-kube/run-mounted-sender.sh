#!/usr/bin/env bash
set -euo pipefail

binary_path="${SRT_MPEGTS_BIN:-/host-target/debug/srt-mpegts-smoketest}"
if [[ ! -x "${binary_path}" ]]; then
    echo "mounted binary is missing or not executable: ${binary_path}" >&2
    exit 1
fi

exec /usr/local/bin/run-with-log-timeout.sh "${binary_path}"
