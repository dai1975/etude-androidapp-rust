#!/usr/bin/env bash
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
workspace_dir="$(cd "${script_dir}/../.." && pwd)"
artifacts_dir="${ARTIFACTS_DIR:-${script_dir}/artifacts}"
target_dir="${TARGET_DIR:-${workspace_dir}/target}"
binary_relpath="${BINARY_RELPATH:-debug/srt-mpegts-smoketest}"
binary_path="${target_dir}/${binary_relpath}"
image_name="${IMAGE_NAME:-localhost/srt-mpegts-play-kube:dev}"
pod_name="${POD_NAME:-srt-mpegts-smoketest}"
run_seconds="${RUN_SECONDS:-15}"
active_deadline_seconds="${ACTIVE_DEADLINE_SECONDS:-25}"
container_timeout_seconds="${CONTAINER_TIMEOUT_SECONDS:-$((run_seconds + 6))}"
rendered_yaml="${script_dir}/pod.rendered.yaml"

mkdir -p "${artifacts_dir}"

if [[ ! -x "${binary_path}" ]]; then
    echo "built binary not found: ${binary_path}" >&2
    echo "build it first with: cargo build -p srt-mpegts --bin srt-mpegts-smoketest" >&2
    exit 1
fi

if ! podman image exists "${image_name}"; then
    bash "${script_dir}/build-image.sh"
fi

cat >"${rendered_yaml}" <<EOF
apiVersion: v1
kind: Pod
metadata:
  name: ${pod_name}
spec:
  restartPolicy: Never
  activeDeadlineSeconds: ${active_deadline_seconds}
  volumes:
    - name: target-dir
      hostPath:
        path: ${target_dir}
    - name: artifacts-dir
      hostPath:
        path: ${artifacts_dir}
  containers:
    - name: srt-mpegts
      image: ${image_name}
      command: ["/usr/local/bin/run-mounted-sender.sh"]
      env:
        - name: LOG_NAME
          value: srt-mpegts
        - name: RUN_SECONDS
          value: "${container_timeout_seconds}"
        - name: SMOKETEST_RUN_SECONDS
          value: "${run_seconds}"
        - name: SRT_MPEGTS_BIN
          value: /host-target/${binary_relpath}
        - name: SRT_ROLE
          value: listener
        - name: SRT_BIND_ADDR
          value: 0.0.0.0:9000
        - name: SRT_DEBUG
          value: "true"
      volumeMounts:
        - name: target-dir
          mountPath: /host-target
          readOnly: true
        - name: artifacts-dir
          mountPath: /artifacts
    - name: ffmpeg
      image: ${image_name}
      command: ["/usr/local/bin/run-ffmpeg-receiver.sh"]
      env:
        - name: LOG_NAME
          value: ffmpeg
        - name: RUN_SECONDS
          value: "${container_timeout_seconds}"
        - name: FFMPEG_RECEIVER_HOST
          value: 127.0.0.1
        - name: FFMPEG_RECEIVER_PORT
          value: "9000"
      volumeMounts:
        - name: artifacts-dir
          mountPath: /artifacts
EOF

podman play kube --replace "${rendered_yaml}"
