#!/usr/bin/env bash
set -euo pipefail

source_uri="${SRT_CALLER_SOURCE:-srt://127.0.0.1:9000?mode=caller&latency=120000}"
target_uri="${SRT_CALLER_TARGET:-file:///artifacts/srt-caller-output.ts}"
startup_delay="${SRT_CALLER_STARTUP_DELAY_SECONDS:-1}"
args="${SRT_CALLER_ARGS:-}"

if [[ "${startup_delay}" != "0" ]]; then
    sleep "${startup_delay}"
fi

if [[ -z "${args}" ]]; then
    set -- "${source_uri}" "${target_uri}"
else
    eval "set -- ${args}"
fi

exec /usr/local/bin/run-with-log-timeout.sh srt-live-transmit "$@"
