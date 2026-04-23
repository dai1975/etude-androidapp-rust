#!/usr/bin/env bash
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
image_name="${IMAGE_NAME:-localhost/srt-mpegts-play-kube:dev}"

cd "${script_dir}"
podman build -t "${image_name}" -f Containerfile .
