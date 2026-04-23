#!/usr/bin/env bash
set -euo pipefail

receiver_host="${FFMPEG_RECEIVER_HOST:-127.0.0.1}"
receiver_port="${FFMPEG_RECEIVER_PORT:-9000}"
receiver_url="${FFMPEG_INPUT_URL:-srt://${receiver_host}:${receiver_port}?mode=caller&latency=120000}"
startup_delay="${FFMPEG_STARTUP_DELAY_SECONDS:-1}"
args="${FFMPEG_ARGS:-}"

if [[ "${startup_delay}" != "0" ]]; then
    sleep "${startup_delay}"
fi

if [[ -z "${args}" ]]; then
    args="-hide_banner -loglevel debug -fflags nobuffer -analyzeduration 5000000 -probesize 5000000 -i \"$receiver_url\" -frames:v 1 -f null -"
fi

eval "set -- ffmpeg ${args}"
exec /usr/local/bin/run-with-log-timeout.sh "$@"
