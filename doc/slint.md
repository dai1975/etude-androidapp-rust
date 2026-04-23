# slint
iced はモバイルダメぽい。
となるとあと安定してるのは slint.
android ime が動くようだし、サーフェイス取得も

```
2. wgpu 統合機能でテクスチャを直接扱う（高パフォーマンス）
配信やエンコードにおいてパフォーマンスを重視する場合、Slint を自分で用意した wgpu デバイス上で動かすことが可能です。 
方法: slint::BackendSelector::require_wgpu_28()（バージョンは状況によります）を使用して、自分で管理している wgpu::Device や wgpu::Queue を Slint に渡します。
配信への応用:
Slint が描画先として使用している wgpu::Texture（または Surface のテクスチャ）に対して直接アクセスできます。
そのテクスチャをそのまま動画エンコーダー（GPU エンコード対応のライブラリなど）の入力として渡せば、メインメモリ（RAM）への無駄なコピーを介さずに配信ループを回せます。 
Docs.rs
Docs.rs
 +2
3. レンダリング通知（Rendering Notifier）
window.set_rendering_notifier() を使うと、Slint が描画を行うタイミングでコールバックを受け取れます。この中で wgpu のコマンドエンコーダにアクセスし、描画内容を別のバッファやテクスチャにコピーする命令を差し込むことができます。 
Docs.rs
Docs.rs
```


# android IME

```
Codex> 起動はしましたが、IMEが変ですね。ひらがな、カタカナが四角にバツの表示不可文字、漢字は出ますが文字カウントが変になるみたいでバックスペースがうまく効かなくなります。入力のたびにログが出ていたので log.txt に保存しました。


IME の症状と log.txt を突き合わせて、まず「文字化けなのか」「preedit/commit の扱いなのか」を切り分けます。ログと method6 側の最小 UI
  を確認して、必要なら Slint の input method 周辺まで追います。

ログを見る限り、主因は IME イベントそのものより Slint のテキスト segmentation が日本語用データなしで動いている点です。ICU4X data error:
  No segmentation model for language: ja が連発していて、これが composition とカーソル/削除の破綻に直結していそうなので、まず Slint のフォント/segmenter 周りで日本語対応の入れ方を確認します。

日本語用の ICU4X segmentation data が見つからず、Slint のテキスト処理が fallback 失敗しているのはほぼ確定です。次は parley がどの
  segmenter 初期化をしているかを見て、crate feature で直せるのか、Slint 側の既知制約なのかを詰めます。

原因はかなり絞れました。method6 の UI 定義が悪いというより、現状の Slint/Parley の Android 日本語 IME 処理側の問題です。

  根拠は 2 つあります。
  - method6/log.txt 以降で ICU4X data error: No segmentation model for language: ja が大量に出ています。
  - Slint が使っている parley では、日本語のような complex script 向けではない segmenter を使っています。
    - parley/src/analysis/mod.rs
    - WordSegmenter::new_for_non_complex_scripts(...)
    - LineSegmenter::new_for_non_complex_scripts(...)

  この状態だと、IME の preedit/composition 中の文字境界とカーソル位置が壊れやすく、ログに出ている
  - No segmentation model for language: ja
  - SPAN_EXCLUSIVE_EXCLUSIVE spans cannot have a zero length
  がそのまま症状と一致します。
  ひらがな/カタカナの四角バツ表示、漢字は出るが文字数がずれる、Backspace が壊れる、はこの系統の不具合として筋が通っています。

つまり現時点の結論はこれです。
  - method6 アプリのコード起因ではない
  - Android 上の Slint LineEdit と日本語 IME の相性問題
  - かなり upstream 寄りの不具合

  次の現実的な選択肢は 3 つです。
  - method6 は「Android で日本語 IME 検証には不向き」と割り切る
  - Slint/Parley の新しめの版で改善有無を試す
  - Android だけ native EditText を重ねる構成にして、Slint の LineEdit は使わない

  必要なら次にやれます。
  - この内容を doc に記録
  - Slint / Parley 向け issue 用の最小再現メモを作る
  - 版上げで改善するかだけ試す
```

`icu_segmenter = { version = "1.5", features = ["compiled_data"] }` 入れれば動くとの情報もあったが、動かず。

```
04-20 19:49:35.112  9828  9828 E ImeBackDispatcher: Ime callback not found. Ignoring unregisterReceivedCallback. callbackId: 134918568
04-20 19:49:36.676  9828  9828 E SpannableStringBuilder: SPAN_EXCLUSIVE_EXCLUSIVE spans cannot have a zero length
04-20 19:49:43.865  9828  9828 E WindowManager: android.view.WindowLeaked: Activity android.app.NativeActivity has leaked window android.widget.PopupWindow$PopupDecorView{a1c709a V.E...... R....... 0,0-47,56} that was originally added here
04-20 19:49:43.865  9828  9828 E WindowManager: 	at android.view.ViewRootImpl.<init>(ViewRootImpl.java:1287)
04-20 19:49:43.865  9828  9828 E WindowManager: 	at android.view.ViewRootImpl.<init>(ViewRootImpl.java:1273)
```


```
Codex> slint はレンダラ―を選べるみたいですが、windows, android でそれぞれ何を使ってますか?


  今の method6 の feature 構成から、Windows と Android で実際に選ばれる backend / renderer をコードで確認します。推測ではなく、Slint の
  selector 実装に合わせて答えます。

Android 側は selector が別実装なので、実際にどの renderer を生成しているかだけ最後に見ます。そこまで見れば、Windows / Android の答えを確\\
  定できます。

今の method6 では、こうなっています。

  Windows:
  - backend は winit
  - renderer はデフォルトで FemtoVG

  根拠:
  - slint の default features で backend-default と renderer-femtovg が有効です。
  - selector は非 Android では winit を既定 backend にします。
    - i-slint-backend-selector/lib.rs
  - winit backend は enable_femtovg_renderer が有効ならそれを既定 renderer にします。
    - i-slint-backend-winit/lib.rs
    - i-slint-backend-winit/lib.rs

  Android:
  - backend は android-activity
  - renderer は Skia

  根拠:
  - method6 は backend-android-activity-06 を有効にしています。
    - method6/Cargo.toml
  - Android backend 実装は i_slint_renderer_skia::SkiaRenderer を直接持っています。
    - i-slint-backend-android-activity/androidwindowadapter.rs
    - i-slint-backend-android-activity/androidwindowadapter.rs
    - i-slint-backend-android-activity/androidwindowadapter.rs

補足:
  - Android の Skia は、今の feature 構成だと default(...) が使われていて、unstable-wgpu-* は有効にしていません。
  - Windows は SLINT_BACKEND=software や SLINT_BACKEND=skia のような環境変数で切り替え可能ですが、今は何も指定していないので winit +
  FemtoVG です。

```

豆腐文字はフォント入れれば行けそうだが、なんかもっと深い問題ありそう。
まぁいいか。

