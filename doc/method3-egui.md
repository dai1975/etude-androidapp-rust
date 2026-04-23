# method3: egui

# 目標
 - Android で動くアプリの画面を Windows の OBS で配信する
 - Android アプリ実装はできればフル Rust.
 - もちろんCPU/GPU使用率(発熱含む)が少なく、ネットワーク帯域が低い方が望ましい

# 1. システム概要
Android端末上で動作する egui アプリの描画結果を、更新があった領域（Dirty Rect）のみ抽出し、ネットワーク経由でWindows側のレシーバーへ転送・表示する。

# 2. アーキテクチャ図（概念）

- 1. Android (Sender): egui (UI) -> wgpu (Render) -> 差分抽出 -> LZ4/QOI (圧縮) -> UDP/TCP
- 2. Windows (Receiver): UDP/TCP -> 解凍 -> wgpu (Texture Write) -> ウィンドウ表示 -> OBSキャプチャ

# 3. 主要コンポーネント詳細
## A. Android側：描画と差分抽出
GUIライブラリ: eframe (egui) を使用。

### 差分検知:
注意: egui の `FullOutput::textures_delta` はフォントキャッシュやユーザー画像など「テクスチャアトラスの更新差分」であり、**画面上の描画ピクセルの変化を表すものではありません**。Immediate Mode GUI の性質上、ネイティブGUIのような「このボタンだけが無効化された（Damage Rect）」という情報は自動では得られません。

そのため、描画ピクセルの差分を送るには以下のような自前のアプローチが必要です。
1. **CPU側でのピクセル比較（確実）**: `wgpu` (または `Screenshot` イベント) で取得した前フレームと現フレームのピクセル配列を CPU で比較し、変化があった最小の矩形（Dirty Rect）を計算する。
2. **`used_rect()` の活用**: `egui::Context::used_rect()` でUI要素が存在するバウンディングボックスを取得し、余白部分を除外して送る。
3. **自前の Rect 追跡**: 更新が頻繁なUI要素（アニメーションなど）の座標を自前で管理し、その範囲だけを抽出する。

### GPUからの読み出し:
wgpu::CommandEncoder::copy_texture_to_buffer を実行。

最適化: 画面全体ではなく、変更があった矩形範囲（Origin と Extent）のみをコピー対象にする。

### シリアライズ:
メタデータ（x, y座標、幅、高さ）+ ピクセルデータ。

圧縮: lz4_flex（高速・純Rust）または qoi（画像特化・純Rust）を使用。

## B. 通信レイヤー
プロトコル:
 - 低遅延優先なら UDP (Raw)。
 - パケット欠損による表示崩れを防ぐなら TCP または QUIC (quinn)。

ランタイム:
tokio または pollster (軽量) を使用。

## C. Windows側：レシーバー
描画: wgpu で空のテクスチャを用意。

更新: 受信した座標データに基づき、テクスチャの特定部分だけを queue.write_texture で上書き。

表示: winit でウィンドウを作成し、OBSで「ウィンドウキャプチャ」できるようにする。

# 4. 代案：AHardwareBuffer を利用したゼロコピー転送
自前でピクセルをコピー（copy_texture_to_buffer）すると、どうしても GPU → CPU の同期でオーバーヘッドが発生します。これを回避する Android 特有の手法が AHardwareBuffer です。

仕組み:
 - Android OSが管理する「共有メモリ上の画像バッファ」を直接 Rust (NDK) から操作します。
 - wgpu で描画した結果を、このバッファに直接書き込みます。

メリット:
 - ゼロコピー: CPUを介さず、OSのビデオエンコーダ（MediaCodec）に直接データを渡せます。
 - H.264/H.265連携: OS標準のハードウェアエンコーダへ流し込めるため、自前で差分計算するより圧倒的に低帯域・高品質になります。

ハードル:
 - ndk クレートや ndk-glue を使い、Android NDK の C API を叩く必要があるため、「フルRust」ではあるものの、OS依存のコードが増えます。

# 5. 推奨される開発ステップ
 - フェーズ1: eframe で Android アプリを作り、画面全体を copy_texture_to_buffer で抜き出して表示できるか確認。
 - フェーズ2: egui の更新矩形（Rect）を取得し、その範囲だけを抜き出すロジックを実装。
 - フェーズ3: lz4_flex で圧縮し、Windows側へのソケット通信を実装。
 - フェーズ4 (発展): 負荷が気になる場合、AHardwareBuffer による MediaCodec 連携（H.264送信）へ移行。

# 6. 既知の課題と解決策

## フォントの日本語対応（解決済）
eguiはデフォルトで日本語フォント（CangjieなどCJK対応フォント）を内包していないため、そのままでは日本語が「豆腐（□）」として文字化けします。
**解決策**: ビルド時に `include_bytes!` などで Noto Sans CJK JP などの `.ttf` / `.otf` ファイルをバイナリに埋め込み、アプリ起動時の `CreationContext` で `FontDefinitions` を設定することで解決できます。送信側・受信側ともに同じフォント設定を反映させれば、正しく描画・転送されます。

## 日本語IMEの動作不良（未解決）
egui（および背後のwinit）は、Windows/Linux/macOS等のネイティブ環境やAndroid環境において、OSの日本語IME（入力メソッドエディタ）との統合が不完全です。
**課題**: テキスト入力（`TextEdit`）時に、半角英数字の直接入力は可能ですが、日本語の予測変換やインライン入力が正常にイベントとして egui に渡らない、あるいは動作が非常に不安定になるというバグ（ライブラリの制限）が存在します。
このため、テキスト入力が頻繁に発生するツールアプリを egui 単体で構築する場合は注意が必要です。

