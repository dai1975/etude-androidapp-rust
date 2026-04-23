# Windows host `ffplay` / OBS 互換調査メモ

## 背景

- 対象: `srt-mpegts`
- 症状:
  - WSL 上の `ffplay` は再生できる
  - Windows host の `VLC` は再生できる
  - Windows host の `ffplay` / OBS Media Source は表示されない
- テスト環境:
  - `podman kube play` で listener / caller を起動できる
  - packet capture は WSL host 側で取得

## 初期切り分け

- `raw-srt.ts` を `srt-live-transmit` で保存し、host `ffplay` で再生できた
- `raw-srt.tsanalyze.txt` でも TS 自体は成立していた
- この時点で、主問題は MPEG-TS 生成ではなく SRT transport 相互運用と判断した

## 主要な観測

### 1. 初期は 16 packet 前後で送信が止まる

- `ffplay-on-host.txt` と初期 pcap では、host `ffplay` が最初の数 packet 後に進まなかった
- sender 側でも `seq=0..15` 付近までしか DATA が出ていなかった
- 原因は `src/srt/service.rs` の event loop が受信優先になり、timer / pacing 処理が飢餓していたこと

対応:

- loop 先頭で `fire_due_timers()` を回す
- `tokio::select!` の `biased;` を外す
- `next_wait_duration()` で timer だけでなく sender pacing も待ち時間に反映する

### 2. host `ffplay` は sequence discrepancy で即切断する

- 多くの pcap で host 側ログは `SEQUENCE DISCREPANCY. BREAKING CONNECTION.` だった
- 成功系 capture と比べると、こちらの listener は handshake 応答の sequence 空間がずれていた

成功系として比較した capture:

- `packets-ffmpeg-on-wsl-to-ffplay-on-host.pcapng`
  - WSL `ffmpeg` listener -> Windows host `ffplay`
- `packets-live-transmit-save-on-host.pcapng`
  - host `srt-live-transmit` 保存

### 3. `ffmpeg` 成功系との決定的差分

最終的に効いた差分は DATA packet の細部ではなく handshake 応答だった。

成功系では listener が:

- caller の `Initial Sequence Number` を引き継いで応答する
- `SYN cookie` を 0 固定にしない
- HS response の version / flags がこちらより新しめ

失敗時のこちらは:

- listener の `Initial Sequence Number` が 0
- `DATA seq=0..` で送信開始
- `syn_cookie=0` 固定になりやすい
- HS response が `0x00010500` / `0x0000003f` 側に寄る

## 試したが本命ではなかったもの

以下は切り分けには役立ったが、根本解決ではなかった。

### pre-data ACK 仮説

狙い:

- handshake 直後に ACK を返せば host `ffplay` が送信側を受理するのではないか

試したこと:

- periodic ACK timer で empty Full ACK を送る
- handshake 後に empty ACK を 1 回だけ送る
- success capture にあった `ACK seqno: 0` らしき挙動を再現しようとした

結果:

- ACK を連打すると即切断しやすくなった
- 1 回だけ送っても `SEQUENCE DISCREPANCY` で落ちるケースがあった
- ACK を完全に止めると即切断は止まるが、今度は映像が出ないケースもあった

判断:

- 「pre-data ACK が足りない」が本質ではなかった
- むしろ ACK は confounding factor で、handshake / sequence 不整合の方が支配的だった

### listener `initial_seq=0` 固定仮説

狙い:

- listener 側を 0 始まりに寄せれば libsrt 互換になるのではないか

結果:

- host の `ackseq` は前進せず、改善しなかった

判断:

- 0 固定ではなく、caller と sequence 空間を揃えることが重要だった

### `STREAM` flag 仮説

狙い:

- Windows host `ffplay` が message mode を受け入れておらず、stream mode を期待しているのではないか

試したこと:

- vendored `shiguredo_srt` の handshake flags に `STREAM` を追加

結果:

- handshake 後さらに早く `SEQUENCE DISCREPANCY` で落ちた

判断:

- 今回の相互運用問題は `STREAM` flag の有無ではなかった

### HSRSP latency `120/0` 仮説

狙い:

- success capture では latency 表示が `Peer Latency: 120ms / Latency: 0ms` に見えたため、そこに寄せる

試したこと:

- `HSRSP` の `recv_tsbpd_delay=120`, `send_tsbpd_delay=0`

結果:

- host `ffplay` はむしろすぐ落ちた

判断:

- latency negotiation は主因ではなかった

### listener `srt_version=1.5.2` 仮説

狙い:

- Windows host `ffplay` と同じ世代の libsrt に寄せる

試したこと:

- service 側の `ConnectionOptions.srt_version = 0x010502`

結果:

- handshake 後の即切断が増えた

判断:

- version を単純に 1.5.2 に寄せるだけでは改善しない

### `In-Order Indicator` 単独仮説

狙い:

- success capture の先頭 DATA は `In-Order Indicator: 1` だった

試したこと:

- single-packet DATA の `order_flag` だけを切り替えた

結果:

- 単独では改善しないケースがあった
- 他の handshake 条件がずれている状態では、`order_flag=1` でも即切断した

判断:

- `order_flag=1` 自体は最終状態に残ったが、単独では説明にならない
- 本命は sequence 空間と handshake 応答全体の整合だった

### sender 初期化を `LiveCc::new()` に寄せる仮説

狙い:

- 初期 burst / pacing が不自然で host が拒否しているのではないか

試したこと:

- sender の初期 `cwnd` / `packet_send_period` を `LiveCc::new()` 既定値に寄せた

結果:

- host `ffplay` はさらに早く `shutdown` するようになった

判断:

- これは相互運用を悪化させる変更だった

### 結論

上の仮説群はどれも partial signal はあったが、根本因子ではなかった。
最終的に効いたのは handshake 応答の sequence 空間と metadata を成功系に揃えることだった。

## 最終的に残した修正

### `src/srt/service.rs`

- `socket_id` を乱数化
- caller の `initial_seq` を乱数化
- `syn_cookie` を乱数化
- `srt_version = 0x010503`
- event loop の timer 飢餓対策
- sender pacing を待機時間に反映

### `vendor/shiguredo_srt/src/srt_connection.rs`

- listener が INDUCTION 受信時に caller の `initial_packet_seq` を引き継ぐ
- INDUCTION response にその `initial_packet_seq` を載せる
- CONCLUSION request/response の flags に `PACKET_FILTER` を含める
- pre-data ACK は送らない

### `vendor/shiguredo_srt/src/srt_sender.rs`

- single-packet DATA は `order_flag = true`

### `vendor/shiguredo_srt/src/srt_receiver.rs`

- peer DATA を 1 つも受信していない間は ACK を生成しない

## 結果

- Windows host `ffplay` で再生できる
- Windows host OBS Media Source でも表示できる
- `cargo test -p srt-mpegts --test ffmpeg_receive` は 5 件通過
- 成功確認 capture: `packets-ffpley-on-host-21.pcapng`

## 検証ログ

試行ごとの保全コピーは `doc/try-logs/` に置いた。

- 初期調査:
  [ffplay log](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/00-initial/ffplay-on-host.txt),
  [pcap](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/00-initial/ffplay-packets-on-host.pcapng),
  [meta](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/00-initial/20260419-115612-srt-mpegts-listener.meta.log),
  [stdout](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/00-initial/20260419-115612-srt-mpegts-listener.stdout.log),
  [stderr](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/00-initial/20260419-115612-srt-mpegts-listener.stderr.log)
- 参照: `srt-live-transmit` 保存系:
  [pcap](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/01-live-transmit-ref/packets-live-transmit-save-on-host.pcapng),
  [meta](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/01-live-transmit-ref/20260419-121049-srt-mpegts-listener.meta.log),
  [stdout](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/01-live-transmit-ref/20260419-121049-srt-mpegts-listener.stdout.log),
  [stderr](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/01-live-transmit-ref/20260419-121049-srt-mpegts-listener.stderr.log)
- 試行 `-2`:
  [pcap](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/02/packets-ffpley-on-host-2.pcapng),
  [meta](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/02/20260419-160703-srt-mpegts-listener.meta.log),
  [stdout](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/02/20260419-160703-srt-mpegts-listener.stdout.log),
  [stderr](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/02/20260419-160703-srt-mpegts-listener.stderr.log)
- 試行 `-3`:
  [pcap](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/03/packets-ffpley-on-host-3.pcapng),
  [meta](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/03/20260419-161716-srt-mpegts-listener.meta.log),
  [stdout](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/03/20260419-161716-srt-mpegts-listener.stdout.log),
  [stderr](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/03/20260419-161716-srt-mpegts-listener.stderr.log)
- 試行 `-4`:
  [pcap](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/04/packets-ffpley-on-host-4.pcapng),
  [meta](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/04/20260419-163042-srt-mpegts-listener.meta.log),
  [stdout](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/04/20260419-163042-srt-mpegts-listener.stdout.log),
  [stderr](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/04/20260419-163042-srt-mpegts-listener.stderr.log)
- 試行 `-5`:
  [pcap](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/05/packets-ffpley-on-host-5.pcapng),
  [meta](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/05/20260419-164120-srt-mpegts-listener.meta.log),
  [stdout](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/05/20260419-164120-srt-mpegts-listener.stdout.log),
  [stderr](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/05/20260419-164120-srt-mpegts-listener.stderr.log)
- 試行 `-6`:
  [pcap](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/06/packets-ffpley-on-host-6.pcapng),
  [meta](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/06/20260419-164437-srt-mpegts-listener.meta.log),
  [stdout](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/06/20260419-164437-srt-mpegts-listener.stdout.log),
  [stderr](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/06/20260419-164437-srt-mpegts-listener.stderr.log)
- 試行 `-7`:
  [pcap](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/07/packets-ffpley-on-host-7.pcapng),
  [meta](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/07/20260419-165432-srt-mpegts-listener.meta.log),
  [stdout](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/07/20260419-165432-srt-mpegts-listener.stdout.log),
  [stderr](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/07/20260419-165432-srt-mpegts-listener.stderr.log)
- 試行 `-8`:
  [pcap](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/08/packets-ffpley-on-host-8.pcapng),
  [meta](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/08/20260419-170053-srt-mpegts-listener.meta.log),
  [stdout](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/08/20260419-170053-srt-mpegts-listener.stdout.log),
  [stderr](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/08/20260419-170053-srt-mpegts-listener.stderr.log)
- 試行 `-9`:
  [pcap](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/09/packets-ffpley-on-host-9.pcapng),
  [meta](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/09/20260419-170950-srt-mpegts-listener.meta.log),
  [stdout](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/09/20260419-170950-srt-mpegts-listener.stdout.log),
  [stderr](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/09/20260419-170950-srt-mpegts-listener.stderr.log)
- 試行 `-10`:
  [pcap](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/10/packets-ffpley-on-host-10.pcapng),
  [meta](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/10/20260419-171246-srt-mpegts-listener.meta.log),
  [stdout](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/10/20260419-171246-srt-mpegts-listener.stdout.log),
  [stderr](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/10/20260419-171246-srt-mpegts-listener.stderr.log)
- 試行 `-11`:
  [pcap](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/11/packets-ffpley-on-host-11.pcapng),
  [meta](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/11/20260419-171622-srt-mpegts-listener.meta.log),
  [stdout](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/11/20260419-171622-srt-mpegts-listener.stdout.log),
  [stderr](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/11/20260419-171622-srt-mpegts-listener.stderr.log)
- 試行 `-12`:
  [pcap](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/12/packets-ffpley-on-host-12.pcapng),
  [meta](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/12/20260419-172308-srt-mpegts-listener.meta.log),
  [stdout](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/12/20260419-172308-srt-mpegts-listener.stdout.log),
  [stderr](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/12/20260419-172308-srt-mpegts-listener.stderr.log)
- 試行 `-13`:
  [pcap](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/13/packets-ffpley-on-host-13.pcapng),
  [meta](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/13/20260419-172528-srt-mpegts-listener.meta.log),
  [stdout](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/13/20260419-172528-srt-mpegts-listener.stdout.log),
  [stderr](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/13/20260419-172528-srt-mpegts-listener.stderr.log)
- 試行 `-14`:
  [pcap](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/14/packets-ffpley-on-host-14.pcapng),
  [meta](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/14/20260419-173059-srt-mpegts-listener.meta.log),
  [stdout](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/14/20260419-173059-srt-mpegts-listener.stdout.log),
  [stderr](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/14/20260419-173059-srt-mpegts-listener.stderr.log)
- 試行 `-15`:
  [pcap](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/15/packets-ffpley-on-host-15.pcapng),
  [meta](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/15/20260419-173513-srt-mpegts-listener.meta.log),
  [stdout](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/15/20260419-173513-srt-mpegts-listener.stdout.log),
  [stderr](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/15/20260419-173513-srt-mpegts-listener.stderr.log)
- 試行 `-16`:
  [pcap](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/16/packets-ffpley-on-host-16.pcapng),
  [meta](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/16/20260419-174301-srt-mpegts-listener.meta.log),
  [stdout](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/16/20260419-174301-srt-mpegts-listener.stdout.log),
  [stderr](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/16/20260419-174301-srt-mpegts-listener.stderr.log)
- 参照: `ffmpeg` 成功系:
  [pcap](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/17-ffmpeg-ref/packets-ffmpeg-on-wsl-to-ffplay-on-host.pcapng)
  このケースは `play-kube/artifacts` ではなく WSL 上の `ffmpeg` listener を使ったため、対応 artifact はない。
- 試行 `-17`:
  [pcap](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/17/packets-ffpley-on-host-17.pcapng),
  [meta](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/17/20260419-183325-srt-mpegts-listener.meta.log),
  [stdout](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/17/20260419-183325-srt-mpegts-listener.stdout.log),
  [stderr](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/17/20260419-183325-srt-mpegts-listener.stderr.log)
- 試行 `-18`:
  [pcap](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/18/packets-ffpley-on-host-18.pcapng),
  [meta](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/18/20260419-183814-srt-mpegts-listener.meta.log),
  [stdout](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/18/20260419-183814-srt-mpegts-listener.stdout.log),
  [stderr](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/18/20260419-183814-srt-mpegts-listener.stderr.log)
- 試行 `-19`:
  [pcap](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/19/packets-ffpley-on-host-19.pcapng),
  [meta](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/19/20260419-184042-srt-mpegts-listener.meta.log),
  [stdout](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/19/20260419-184042-srt-mpegts-listener.stdout.log),
  [stderr](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/19/20260419-184042-srt-mpegts-listener.stderr.log)
- 試行 `-20`:
  [pcap](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/20/packets-ffpley-on-host-20.pcapng),
  [meta](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/20/20260419-184917-srt-mpegts-listener.meta.log),
  [stdout](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/20/20260419-184917-srt-mpegts-listener.stdout.log),
  [stderr](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/20/20260419-184917-srt-mpegts-listener.stderr.log)
- 試行 `-21`:
  [pcap](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/21/packets-ffpley-on-host-21.pcapng),
  [meta](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/21/20260419-185618-srt-mpegts-listener.meta.log),
  [stdout](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/21/20260419-185618-srt-mpegts-listener.stdout.log),
  [stderr](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try-logs/21/20260419-185618-srt-mpegts-listener.stderr.log)

## まとめ

問題の本質は MPEG-TS ではなく、Windows host `libsrt` に対する listener handshake の互換性だった。
とくに listener 側の sequence 空間を caller と揃えることが重要だった。
