#!/usr/bin/env bash
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
pod_name="${POD_NAME:-srt-mpegts-listener}"
container_name="${pod_name}-srt-mpegts"
status_file="$(mktemp)"
logs_pid=""
wait_pid=""

cleanup() {
    if [[ -n "${logs_pid}" ]]; then
        kill "${logs_pid}" >/dev/null 2>&1 || true
    fi
    if [[ -n "${wait_pid}" ]]; then
        kill "${wait_pid}" >/dev/null 2>&1 || true
    fi
    podman pod rm -f "${pod_name}" >/dev/null 2>&1 || true
    rm -f "${status_file}"
}

on_interrupt() {
    echo "interrupt received, stopping pod ${pod_name}" >&2
    cleanup
    exit 130
}

trap on_interrupt INT TERM
trap cleanup EXIT

MIRROR_LOGS_TO_STDOUT=1 bash "${script_dir}/play-listener.sh"

podman logs -f "${container_name}" &
logs_pid=$!
podman wait "${container_name}" >"${status_file}" &
wait_pid=$!
wait "${wait_pid}"
status="$(tr -d '\r\n' <"${status_file}")"
wait "${logs_pid}" || true

trap - EXIT
cleanup
echo "container ${container_name} exited with status ${status}"
exit "${status}"
