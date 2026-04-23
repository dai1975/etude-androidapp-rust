# method4: Dioxus と MediaProjection を用いた H.264 ハードウェアエンコード転送

# 目標
- Android 端末上で動作する、実用的なテキスト入力（日本語 IME 完全対応）が可能な GUI ツールアプリを構築する。
- 端末の画面（アプリ画面）を高速・低遅延・低負荷で Windows の OBS に転送する。
- UI は WebView ベースの `Dioxus` を採用し、OS 標準の IME を完璧に動作させる。
- 画面キャプチャとエンコードは、Android OS 標準の `MediaProjection` とハードウェアエンコーダ (`MediaCodec`) を利用し、CPU 負荷を極限まで下げる。

# 1. システム概要（アプローチ B の実践）

これまでの `method3` (egui による自前描画ピクセル抜き出し) では、完璧な日本語 IME の対応が難しく、また CPU によるピクセル処理がパフォーマンスのボトルネックになっていました。

`method4` ではアーキテクチャを抜本的に変更し、UI の描画は完全に Web 技術 (Dioxus) と Android OS の WebView に任せます。そして、画面の取得は OS レベルの機能である `MediaProjection` を利用し、取得した画面の Surface をそのままハードウェアエンコーダ (`MediaCodec`) に直結させることで、Rust のコード上で生ピクセルを一切触ることなく H.264 ストリームを生成し、ネットワーク転送を行います。

# 2. アーキテクチャ図（概念）

```text
[ Android (Sender) ]
+-----------------------------------------------------------+
| 1. UI Layer (Dioxus / WebView)                            |
|    - 完璧な日本語 IME 対応                                |
|    - HTML/CSS ベースのレイアウト                          |
+-----------------------------------------------------------+
| 2. Capture Layer (Kotlin Plugin + MediaProjection)        |
|    - ユーザーに画面録画のパーミッションを要求             |
|    - Foreground Service (Android 14対応) の起動           |
|    - VirtualDisplay を作成し、画面出力を Surface に流す   |
+-----------------------------------------------------------+
| 3. Encode Layer (Kotlin MediaCodec API)                   |
|    - ハードウェアで H.264 エンコードを実行                |
|    - エンコードされた NAL ユニットを JNI 経由で Rust に渡す|
+-----------------------------------------------------------+
| 4. Network Layer (Rust tokio TCP/UDP)                     |
|    - JNI で受け取った H.264 ストリームを Windows 側へ送信 |
+-----------------------------------------------------------+
             |
             V
[ Windows (Receiver) ]
+-----------------------------------------------------------+
| 5. Decode & Render Layer                                  |
|    - 受信した H.264 ストリームをデコード (ffmpeg 等)      |
|    - ウィンドウに描画し、OBS のウィンドウキャプチャで配信 |
+-----------------------------------------------------------+
```

# 3. Dioxus 0.7.4 での Android ネイティブ連携実装の知見

Dioxus 0.7.4 において、Android の高度なネイティブ機能（`MediaProjection` や `Foreground Service` など）を利用するためには、以下のアーキテクチャ・手順を取ることがベストプラクティスです。

## A. アプリケーションエントリと `main` 関数
- Dioxus 0.7.4 は `tao` をウィンドウ作成のバックエンドに使用しており、内部で自動的に JNI エントリポイントや Kotlin の `MainActivity` (`WryActivity` の継承) などを生成・隠蔽しています。
- そのため、Rust 側のエントリポイントは `android_main` や `tao::android_binding!` などのマクロを**使わず**、標準の `#[no_mangle] pub fn main()` (または単なる関数として定義し、Dioxusの仕組みに任せる) を記述するだけで動作します。
- `dx build --platform android` コマンドを実行するだけで、裏側で Android プロジェクトが生成・ビルドされます。

## B. Kotlin モジュールの統合 (`manganis` FFI マクロ)
- Dioxus に同梱されているアセットバンドラ `manganis` の `#[ffi]` マクロを活用することで、Rust プロジェクト内に配置した完全な Android ライブラリモジュール (Gradle プロジェクト) を、Dioxus アプリケーションに自動的にリンク・マージできます。
- これにより、`dx` コマンドが自動生成するプロジェクトを Eject することなく、自前の Kotlin コード (`Service` や `Activity` のカスタマイズ) を追加可能です。

```rust
#[cfg(target_os = "android")]
#[manganis::ffi("src/android_plugin")]
extern "Kotlin" { ... }
```

## C. JNI によるコールバック (Kotlin -> Rust)
- Kotlin 側 (MediaCodec 等) で発生したイベントやデータを Rust 側に伝えるには、従来通り JNI の命名規則に従った Rust 関数をエクスポートします。
- 注意点として、非 UI スレッドや Service から Rust 関数を呼び出す場合、事前に `System.loadLibrary("main")` などを実行して、Rust の共有ライブラリが Kotlin 側にロードされていることを保証する必要があります。

```rust
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "C" fn Java_com_example_method4_CaptureService_sendToRust(
    mut env: jni::JNIEnv,
    _class: jni::objects::JClass,
    data: jni::objects::JByteArray,
) { ... }
```

# 4. Android 14 (API 34) 以降における MediaProjection の制約

画面キャプチャを実装するにあたり、Android 14 で厳格化された以下の制約に対処する必要があります。

1. **Foreground Service の必須化と権限**
   - キャプチャを行う Service は `foregroundServiceType="mediaProjection"` として宣言・起動しなければなりません。
   - `AndroidManifest.xml` に `android.permission.FOREGROUND_SERVICE_MEDIA_PROJECTION` 権限の追加が必須です。
2. **NotificationChannel の必須化**
   - Foreground Service 起動時に表示する Notification は、Android 8.0 以降 `NotificationChannel` の登録が必須です。これを怠ると Service 起動時にクラッシュします。
3. **MediaProjection.Callback の登録義務**
   - `createVirtualDisplay` を呼び出してキャプチャを開始する前に、**必ず `registerCallback` を使用してコールバックを登録**しなければなりません。
   - コールバックを登録しない場合、`IllegalStateException` がスローされアプリがクラッシュします。
   - 登録時の `Handler` 引数に `null` を渡すとコールバックが無効とみなされてクラッシュするため、メインスレッドの `Looper` などを明示的に渡す必要があります。
4. **ホストアプリの除外 (App Selector)**
   - Android 14 の「単一のアプリ (A single app)」を共有する UI ダイアログにおいて、**キャプチャを要求したアプリ自身（ホストアプリ）は、合わせ鏡（無限ループ）防止の観点から、OS によってリストから自動的に除外**されます。
   - 自アプリの画面を配信したい場合は、ダイアログ上で「画面全体 (Entire screen)」を選択する必要があります。

# 5. 課題・次のステップ
- 取得した H.264 の NAL ユニット (byte array) を JNI 経由で Rust 側に渡し、そこから WebSocket 等で Windows (OBS) 側にストリーミング転送する処理を実装する。
- UI の状態管理 (Dioxus の `Signal`) と非同期ストリーミングの橋渡しを行う。
