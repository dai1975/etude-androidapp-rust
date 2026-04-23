Makepad は gpu 描画で android の IME にも対応しているようだ。
スクリーン配信については、GPU 描画結果のサーフェスを H.264 エンコーダーへ流せればなんとかなりそうである。


---
# makepad の surface 取得案

1. オフスクリーン・レンダリング (Pass) の利用
Makepadには Pass という概念があり、描画先を画面（Window）ではなく、任意の Texture に設定できます。
手順:
まず、配信したい内容を一つの Pass にまとめ、内部の Texture（FBO）に描画します。
この時点で、GPUメモリ上のテクスチャに描画結果が保持されます。
画面表示用: そのテクスチャを画面（メインサーフェス）に DrawQuad 等で貼り付けます。
配信用: 同じテクスチャを、MediaCodecの入力サーフェスへ転送します。

2. GPUメモリ内でのコピー（Blit）
テクスチャからエンコーダー用サーフェスへの転送は、ピクセルデータをCPUに書き戻すのではなく、GPU内部のコピー命令を使用します。
OpenGL ESの場合: glBlitFramebuffer や、単純なシェーダーによるテクスチャサンプリング（全画面Quad描画）を使用します。
メリット: これにより、メインの描画ロジック（複雑なUI計算など）は1回だけ実行され、配信用の処理は非常に軽量な「コピー（または再描画）」のみで済みます。

3. MediaCodecとの接続（EGLImage / Android Hardware Buffer）
最もパフォーマンスが高いのは、Androidの HardwareBuffer を介した共有です。
Makepad側で描画したテクスチャを EGLImage に変換し、それを MediaCodec が受け付ける Surface に結びつけます。
これにより、コピー処理すらスキップして、「Makepadが書き込んだメモリ領域をそのままエンコーダーが読み取る」というゼロコピーに近い運用が可能になります。
まとめ：最適な構成
Render to Texture: Makepadの Pass 機能でテクスチャに描画。
Display: そのテクスチャをスマホ画面に表示。
Encode: そのテクスチャIDを、MediaCodecのEGLコンテキスト側で glDraw してエンコーダーへ送出。
この方法なら、UIがどれだけ複雑になっても配信によるパフォーマンス低下を最小限に抑えられます。


Q. 描画先Textureを変えるのは Makepad の公開関数になってるのでしょうか

はい、MakepadのAPI設計において、描画先をテクスチャ（オフスクリーンバッファ）に切り替える機能は公開された標準的な仕組み（Pass）として提供されています。
Makepadでは、画面全体や特定のUI要素の描画先を「Window（画面）」から「Texture（メモリ上のバッファ）」へ動的に変更することが可能です。
公開APIレベルでの実装イメージ
具体的には、Cx（コンテキスト）に対して Pass と Texture を定義し、描画ループの中でそれらを指定します。
rust
// 1. テクスチャとパスを定義（live_design内や構造体で保持）
self.my_texture.set_desc(cx, TextureDesc {
    format: TextureFormat::SharedBGRA, // Android等の共有に適したフォーマット
    width: Some(1920),
    height: Some(1080),
    ..Default::default()
});

// 2. 描画先をテクスチャに設定
cx.begin_pass(&self.my_pass, None);
cx.set_pass_color_texture(&self.my_pass, 0, &self.my_texture, PassClearColor::ClearWith(vec4(0.0, 0.0, 0.0, 1.0)));

// 3. 通常の描画命令（draw_listの構築）
// ここに書いた描画内容はすべて my_texture に書き込まれます
self.main_view.draw_widget(cx, walk);

cx.end_pass(&self.my_pass);
コードは注意してご使用ください。

このアプローチの利点
カプセル化: begin_pass を呼ぶだけで、それ以降の描画命令（draw_list）の出力先が切り替わります。描画ロジック自体を書き換える必要はありません。
テクスチャの再利用: 描画が終わった self.my_texture は、そのまま画面表示用のシェーダーに渡すことも、Androidのネイティブ側（JNI経由）へテクスチャIDとして渡すこともできます。
注意点：Androidネイティブへの橋渡し
Makepadの公開関数で「テクスチャへの描画」までは完結しますが、そのテクスチャ（GPU上の実体）を Androidの MediaCodec（H.264エンコーダー）に渡す部分 は、プラットフォーム固有の処理（JNI経由でのEGLコンテキスト共有など）を自前で少し書く必要があります。
Makepadの Texture オブジェクトから、内部の texture_id (OpenGLのハンドル) を取得する関数も公開されているため、それを使ってネイティブ側と連携させる形になります。


---
# overlay を含むキャプチャについて

`CachedView` や `cached_texture_id()` を使う方法では、通常の view 内容はキャプチャできるが、`DropDown` の開いたメニューのような overlay はその texture に入らない。

理由:

- `PopupMenu` などは window overlay draw list に描かれる
- 一方で `CachedView` は自分の内容だけを texture 化している
- そのため、widget 本体は配信されても、overlay 部分は別レイヤで最後に合成される

したがって、Makepad の機能を 100% 活かした状態で、overlay も含めて GPU キャプチャしたい場合は、単に `CachedView` を使うだけでは足りない。

## overlay も含める案

案としては「本体 texture」と「overlay texture」を別々に取り、エンコード前に GPU 上で合成する方法がある。

ただし難所がある:

- Makepad 側に overlay 全体を別 texture として取り出す公開導線は、そのままでは見当たらない
- そのため、Makepad 側に capture 用 overlay pass のような仕組みを足す必要がある
- popup / tooltip / modal / cursor など、どこまでを capture 対象にするかの設計も必要
- Android/EGL 側でも、最終合成用の追加 pass を組む必要がある

結論:

- 技術的に不可能ではない
- ただし小修正では済まず、Makepad 側への機能追加に近い
- 今回の用途に対しては、実装コストと保守コストが高い

## 代替案

結果だけ表示できればよい用途については、Windows 側でも view を表示し、スマホとデータモデル更新を共有する方式で代替可能。

この方式なら:

- overlay を含む widget 表示は Windows 側でそのまま活かせる
- スマホ側は GPU エンコードと入力処理に集中できる
- 別用途にも流用しやすい

そのため、overlay 含みの完全 GPU キャプチャは保留し、必要なら将来 Makepad 側の拡張として検討するのが妥当。
