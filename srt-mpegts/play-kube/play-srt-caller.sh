#!/usr/bin/env bash
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
artifacts_dir="${ARTIFACTS_DIR:-${script_dir}/artifacts}"
image_name="${IMAGE_NAME:-localhost/srt-mpegts-play-kube:dev}"
pod_name="${POD_NAME:-srt-live-transmit-caller}"
run_seconds="${RUN_SECONDS:-15}"
active_deadline_seconds="${ACTIVE_DEADLINE_SECONDS:-$((run_seconds + 10))}"
container_timeout_seconds="${CONTAINER_TIMEOUT_SECONDS:-$((run_seconds + 2))}"
rendered_yaml="${script_dir}/pod.srt-caller.rendered.yaml"
source_uri="${SRT_CALLER_SOURCE:-srt://127.0.0.1:9000?mode=caller&latency=120000}"
target_uri="${SRT_CALLER_TARGET:-file:///artifacts/srt-caller-output.ts}"
escaped_source_uri="${source_uri//\\/\\\\}"
escaped_source_uri="${escaped_source_uri//\"/\\\"}"
escaped_target_uri="${target_uri//\\/\\\\}"
escaped_target_uri="${escaped_target_uri//\"/\\\"}"
escaped_args="${SRT_CALLER_ARGS:-}"
escaped_args="${escaped_args//\\/\\\\}"
escaped_args="${escaped_args//\"/\\\"}"

mkdir -p "${artifacts_dir}"

if ! podman image exists "${image_name}"; then
    bash "${script_dir}/build-image.sh"
fi

cat >"${rendered_yaml}" <<EOF
apiVersion: v1
kind: Pod
metadata:
  name: ${pod_name}
spec:
  hostNetwork: true
  restartPolicy: Never
  activeDeadlineSeconds: ${active_deadline_seconds}
  volumes:
    - name: artifacts-dir
      hostPath:
        path: ${artifacts_dir}
  containers:
    - name: srt-caller
      image: ${image_name}
      command: ["/usr/local/bin/run-srt-caller.sh"]
      env:
        - name: LOG_NAME
          value: srt-caller
        - name: RUN_SECONDS
          value: "${container_timeout_seconds}"
        - name: SRT_CALLER_SOURCE
          value: "${escaped_source_uri}"
        - name: SRT_CALLER_TARGET
          value: "${escaped_target_uri}"
EOF

if [[ -n "${escaped_args}" ]]; then
    cat >>"${rendered_yaml}" <<EOF
        - name: SRT_CALLER_ARGS
          value: "${escaped_args}"
EOF
fi

cat >>"${rendered_yaml}" <<EOF
      volumeMounts:
        - name: artifacts-dir
          mountPath: /artifacts
EOF

podman play kube --replace "${rendered_yaml}"
