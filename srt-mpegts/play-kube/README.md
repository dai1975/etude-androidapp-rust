# Play Kube Test Harness

`srt-mpegts` の listener と caller 群を `podman play kube` で起動し、一定時間後に自動停止させてログを `./artifacts/` に残すためのディレクトリです。

## 事前準備

まずホストでテスト用バイナリをビルドします。

```bash
cd techdemo-obsview
cargo build -p srt-mpegts --bin srt-mpegts-smoketest
```

次に caller 用イメージを作ります。

```bash
cd srt-mpegts/play-kube
bash ./build-image.sh
```

## 起動

```bash
cd techdemo-obsview/srt-mpegts/play-kube
bash ./play.sh
```

`play.sh` は `../../target` を `/host-target` に bind mount し、`debug/srt-mpegts-smoketest` を Pod 内で実行します。ログは `./artifacts/` に出ます。

Windows の VLC / OBS から受ける listener 専用起動は次です。

```bash
cd techdemo-obsview/srt-mpegts/play-kube
bash ./play-listener.sh
```

これは host network で `0.0.0.0:9000` を listen します。Windows 側には `srt://<LinuxホストIP>:9000?mode=caller&latency=120000` を入れます。

前景でログを見ながら起動したい場合は次です。

```bash
cd techdemo-obsview/srt-mpegts/play-kube
SRT_PUBLIC_HOST=192.168.0.10 bash ./play-listener-fg.sh
```

これで sender コンテナの stdout/stderr をそのまま追い、起動時の receiver URL、接続状態の変化、定期ステータスを端末に出します。

`srt-live-transmit` caller を host network で単発起動したい場合は次です。

```bash
cd techdemo-obsview/srt-mpegts/play-kube
bash ./play-srt-caller.sh
```

既定では `srt://127.0.0.1:9000?mode=caller&latency=120000` から受けて `./artifacts/srt-caller-output.ts` に保存します。必要なら `SRT_CALLER_SOURCE` / `SRT_CALLER_TARGET` / `SRT_CALLER_ARGS` を上書きします。

OBS Media Source で入りにくい場合は、まず sender 側を probe しやすい設定にします。

```bash
cd techdemo-obsview/srt-mpegts/play-kube
SRT_PUBLIC_HOST=192.168.0.10 SAMPLE_RATE=30 INITIAL_BURST_FRAMES=0 bash ./play-listener-fg.sh
```

OBS 側の `FFmpeg Options` には `analyzeduration=5000000 probesize=5000000` を入れてください。これは protocol / demuxer / decoder option として libav に渡されます。

## 停止

```bash
bash ./down.sh
```

Pod 側には `activeDeadlineSeconds`、各コンテナ側には `timeout` が入っているので、通常は自動で止まります。`down.sh` は掃除用です。

## 主な環境変数

```bash
IMAGE_NAME=localhost/srt-mpegts-play-kube:dev
POD_NAME=srt-mpegts-smoketest
TARGET_DIR=/abs/path/to/techdemo-obsview/target
BINARY_RELPATH=debug/srt-mpegts-smoketest
RUN_SECONDS=15
ACTIVE_DEADLINE_SECONDS=25
ARTIFACTS_DIR=/abs/path/to/artifacts
SRT_BIND_ADDR=0.0.0.0:9000
SRT_STREAM_ID='#!::r=live/test,m=publish'
SAMPLE_RATE=30
INITIAL_BURST_FRAMES=0
```

## 出力

- `artifacts/*-srt-mpegts.stdout.log`
- `artifacts/*-srt-mpegts.stderr.log`
- `artifacts/*-ffmpeg.stdout.log`
- `artifacts/*-ffmpeg.stderr.log`
- `artifacts/*-srt-caller.stdout.log`
- `artifacts/*-srt-caller.stderr.log`
- `artifacts/*.meta.log`

## 補足

- `ffmpeg` は Pod 内の `127.0.0.1:9000` に caller 接続します
- `play-srt-caller.sh` は host network で `srt-live-transmit` caller を 1 コンテナ起動します
- `srt-mpegts-smoketest` は内部で `ffmpeg` を使ってサンプル H.264 を生成して送出します
- `srt-mpegts-smoketest` の既定値は `SAMPLE_RATE=30` と `INITIAL_BURST_FRAMES=0` です
- `target/` の bind mount が難しい環境では、`TARGET_DIR` を別のコピー先に向ければ動きます
- 外部クライアント向け listener は `play-listener.sh` を使います
