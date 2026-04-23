#!/usr/bin/env bash
set -euo pipefail

mkdir -p /artifacts

log_name="${LOG_NAME:-run}"
run_seconds="${RUN_SECONDS:-15}"
mirror_logs_to_stdout="${MIRROR_LOGS_TO_STDOUT:-0}"
timestamp="$(date +%Y%m%d-%H%M%S)"
stdout_log="/artifacts/${timestamp}-${log_name}.stdout.log"
stderr_log="/artifacts/${timestamp}-${log_name}.stderr.log"
meta_log="/artifacts/${timestamp}-${log_name}.meta.log"

{
    printf 'start=%s\n' "$(date --iso-8601=seconds)"
    printf 'run_seconds=%s\n' "${run_seconds}"
    printf 'cwd=%s\n' "$(pwd)"
    printf 'command='
    printf '%q ' "$@"
    printf '\n'
} | tee "${meta_log}"

set +e
if [[ "${mirror_logs_to_stdout}" == "1" ]]; then
    timeout --signal=TERM --kill-after=2s "${run_seconds}" "$@" \
        > >(tee "${stdout_log}") \
        2> >(tee "${stderr_log}" >&2)
    status=$?
else
    timeout --signal=TERM --kill-after=2s "${run_seconds}" "$@" >"${stdout_log}" 2>"${stderr_log}"
    status=$?
fi
set -e

{
    printf 'end=%s\n' "$(date --iso-8601=seconds)"
    printf 'exit_code=%s\n' "${status}"
    printf 'stdout_log=%s\n' "${stdout_log}"
    printf 'stderr_log=%s\n' "${stderr_log}"
} >> "${meta_log}"

if [[ "${status}" -eq 124 ]]; then
    echo "timed out after ${run_seconds}s" | tee -a "${meta_log}"
fi

exit "${status}"
