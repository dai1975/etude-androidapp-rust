#!/usr/bin/env bash
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
workspace_dir="$(cd "${script_dir}/../.." && pwd)"
artifacts_dir="${ARTIFACTS_DIR:-${script_dir}/artifacts}"
target_dir="${TARGET_DIR:-${workspace_dir}/target}"
binary_relpath="${BINARY_RELPATH:-debug/srt-mpegts-smoketest}"
binary_path="${target_dir}/${binary_relpath}"
image_name="${IMAGE_NAME:-localhost/srt-mpegts-play-kube:dev}"
pod_name="${POD_NAME:-srt-mpegts-listener}"
run_seconds="${RUN_SECONDS:-3600}"
active_deadline_seconds="${ACTIVE_DEADLINE_SECONDS:-$((run_seconds + 30))}"
container_timeout_seconds="${CONTAINER_TIMEOUT_SECONDS:-$((run_seconds + 10))}"
srt_bind_addr="${SRT_BIND_ADDR:-0.0.0.0:9000}"
srt_stream_id="${SRT_STREAM_ID:-}"
rendered_yaml="${script_dir}/pod.listener.rendered.yaml"
escaped_stream_id="${srt_stream_id//\\/\\\\}"
escaped_stream_id="${escaped_stream_id//\"/\\\"}"
mirror_logs_to_stdout="${MIRROR_LOGS_TO_STDOUT:-0}"

mkdir -p "${artifacts_dir}"

if [[ ! -x "${binary_path}" ]]; then
    echo "built binary not found: ${binary_path}" >&2
    echo "build it first with: cargo build -p srt-mpegts --bin srt-mpegts-smoketest" >&2
    exit 1
fi

if [[ "${IMAGE_AUTO_BUILD:-1}" == "1" ]]; then
    bash "${script_dir}/build-image.sh"
elif ! podman image exists "${image_name}"; then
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
          value: srt-mpegts-listener
        - name: MIRROR_LOGS_TO_STDOUT
          value: "${mirror_logs_to_stdout}"
        - name: RUN_SECONDS
          value: "${container_timeout_seconds}"
        - name: SMOKETEST_RUN_SECONDS
          value: "${run_seconds}"
        - name: SRT_MPEGTS_BIN
          value: /host-target/${binary_relpath}
        - name: SRT_PUBLIC_HOST
          value: "${SRT_PUBLIC_HOST:-}"
        - name: SRT_ROLE
          value: listener
        - name: SRT_BIND_ADDR
          value: ${srt_bind_addr}
        - name: SRT_DEBUG
          value: "true"
EOF

if [[ -n "${srt_stream_id}" ]]; then
    cat >>"${rendered_yaml}" <<EOF
        - name: SRT_STREAM_ID
          value: "${escaped_stream_id}"
EOF
fi

cat >>"${rendered_yaml}" <<EOF
      volumeMounts:
        - name: target-dir
          mountPath: /host-target
          readOnly: true
        - name: artifacts-dir
          mountPath: /artifacts
EOF

podman play kube --replace "${rendered_yaml}"
