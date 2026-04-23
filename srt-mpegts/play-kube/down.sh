#!/usr/bin/env bash
set -euo pipefail

pod_name="${POD_NAME:-srt-mpegts-smoketest}"
podman pod rm -f "${pod_name}"
