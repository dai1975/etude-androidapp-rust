# method2: Dioxus で liveview を使う方式

[method1]( ./0004-design.md ) は動作はするものの、更新データ値や GUI 操作を全部自前で定義して送信する必要がある。
dioxus-liveview を使えば汎用的にできるのではないか。

問題:
データは汎用的なフレームワークに乗れるが、liveview はGUI 操作の同期はできない。



