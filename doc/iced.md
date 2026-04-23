iced は Elm スタイルで wgpu 描画なので好ましい。
以前は android 対応や IME で課題があったが、最近はどうだろう。

ちなみに web gemini だと、以下のようにすれば gpu サーフェス取れそうである。

```
3. Iced を既存の wgpu アプリに組み込む（Integration） 
アプリ全体の描画内容を配信したい場合に最も確実な方法です。
方法: iced_wgpu をライブラリとして使い、自分自身で wgpu の Device, Queue, Surface を管理するコード（winit などを使用）を書きます。
手順:
自分で wgpu::Surface::get_current_texture() を呼び出し、テクスチャビューを取得。
そのビューを Iced のレンダラー（Renderer::present）に渡して UI を描画させる。
描画済みのテクスチャをコピー、あるいはそのままエンコーダーのソースとして利用する。 
```

ただ、iced は公式にはモバイルは未対応。
有志の成果はあるが、安定していないようだ。
