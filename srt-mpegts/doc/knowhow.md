# `srt-mpegts` 現状の明示設定メモ

このメモは、現状コードで SRT / TS / service runtime まわりについて、ライブラリや struct の既定値から明示的に手を入れている箇所を列挙したもの。

## `srt-mpegts` 側の明示設定

### TS / payload 分割

- TS packet size は `188` バイト固定
  - [src/srt/service.rs](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/src/srt/service.rs:15)
- 1 SRT payload は `7 * 188 = 1316` バイトにしている
  - [src/srt/service.rs](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/src/srt/service.rs:16)
  - MPEG-TS over UDP/SRT でよく使われる 7 packet 単位に寄せている

### service runtime のキュー制限

- pending payload 数の上限: `256`
  - [src/srt/service.rs](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/src/srt/service.rs:17)
- pending byte 数の上限: `512 * 1024`
  - [src/srt/service.rs](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/src/srt/service.rs:18)

### `SrtServiceConfig` の既定値

- `tsbpd_delay_ms = 120`
  - [src/srt/service.rs](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/src/srt/service.rs:65)
- `debug = false`
  - [src/srt/service.rs](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/src/srt/service.rs:66)

### `srt-mpegts-smoketest` の PTS オフセット

- `PTS_OFFSET_90KHZ` は `smoketest` 専用の先頭 PTS オフセット
  - [src/bin/srt-mpegts-smoketest.rs](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/src/bin/srt-mpegts-smoketest.rs:175)
- 未指定時の既定値は `0`
  - [src/bin/srt-mpegts-smoketest.rs](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/src/bin/srt-mpegts-smoketest.rs:178)
- 各フレームの PTS は `pts_offset_90khz + frame_index * frame_period_90khz`
  - [src/bin/srt-mpegts-smoketest.rs](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/src/bin/srt-mpegts-smoketest.rs:247)
- 現状の検証では `PTS_OFFSET_90KHZ=0` で Windows host `ffplay` / OBS とも成功している
- つまり互換性のための必須設定ではなく、PTS を 0 以外から始めたいときの調整用機能

## `ConnectionOptions` に対する明示上書き

`ConnectionOptions::default()` に対して、`build_connection()` で次を明示設定している。

- `socket_id = rand_u32() & 0x7fff_ffff`
  - [src/srt/service.rs](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/src/srt/service.rs:367)
- `initial_seq`
  - caller: `rand_u32() & 0x7fff_ffff`
  - [src/srt/service.rs](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/src/srt/service.rs:368)
- `tsbpd_delay = config.tsbpd_delay_ms`
  - [src/srt/service.rs](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/src/srt/service.rs:374)
- `passphrase`, `stream_id`, `debug`
  - config から明示的に引き渡している
  - [src/srt/service.rs](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/src/srt/service.rs:372)

## runtime 挙動で明示的に変えている点

### timer / pacing

- event loop の先頭で毎回 `fire_due_timers()` を回す
  - [src/srt/service.rs](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/src/srt/service.rs:391)
- `tokio::select!` は `biased` にしていない
  - [src/srt/service.rs](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/src/srt/service.rs:399)
- sleep 時間は「次の timer」だけでなく sender の `time_until_send()` も見て決める
  - [src/srt/service.rs](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/src/srt/service.rs:421)

これは値の変更というより、timer 飢餓や pacing 停滞を避けるための runtime 挙動変更。

## `vendor/shiguredo_srt` で公式配布版から変えている点

現状の vendor 差分は、公式 `shiguredo_srt 2026.1.0-canary.0` との差分として次だけ。

### handshake / sequence 空間

- listener は INDUCTION 受信時に caller の `initial_packet_seq` を `self.initial_seq` に引き継ぐ
  - [vendor/shiguredo_srt/src/srt_connection.rs](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/vendor/shiguredo_srt/src/srt_connection.rs:811)
- これを外すと Windows host `ffplay` で `SEQUENCE DISCREPANCY` に戻る
  - 確認 capture: [packets-ffpley-on-host-22.pcapng](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/packets-ffpley-on-host-22.pcapng)

### 既に削れた項目

- listener 側 `initial_seq=0` の明示設定
- `syn_cookie` の明示乱数化
- `srt_version=0x010503` の明示上書き
- `PACKET_FILTER` handshake flag
- single-packet DATA の `order_flag=true`
- pre-data ACK 抑止
- INDUCTION response への `initial_packet_seq` 明示設定

上の項目は削っても Windows host `ffplay` / OBS で再生できた。

### 現時点で残す必要がある項目

- listener が INDUCTION 受信時に caller の `initial_packet_seq` を `self.initial_seq` に引き継ぐ
  - [vendor/shiguredo_srt/src/srt_connection.rs](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/vendor/shiguredo_srt/src/srt_connection.rs:811)
  - 現時点ではこれだけが公式配布版との差分として残っている

## 補足

- 公式配布版からの vendor 差分は、上の 3 ファイルだけに絞れている
- ここに書いていない試行錯誤の経緯は [try.md](/home/dai/d/strawplan/techdemo-obsview/srt-mpegts/doc/try.md:1) を参照
