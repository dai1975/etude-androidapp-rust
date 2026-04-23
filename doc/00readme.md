# 目的
Rust で android アプリを作る技術調査。

アプリは、特に自動化ゲームのメモツールを想定。
PC でゲームをやりつつ、スマホでレシピを確認したり生産計画を立てたりする。

変わり種として、このアプリの画面を配信にも載せられるようにしてみよう。
操作している画面はもちろん、どうせなら操作以外の画面(ToDoリストとか)も載せたいか。
Windows でもツールを動かし、データを同期できると良さそうだ。


技術的課題は、
 - windows/android クロスプラットフォーム
 - データ同期は問題なかろう
 - android での画面キャプチャと配信

以下、調査結果

 - まずはざっと設計してみる。
   ()[design1.md]

 - まずは dioxus で、データとGUIイベントの同期でいけるか。
   [method1: Dioxus で自前のデータ更新・描画イベントを同期する方式]( ./method1-dioxus-eventsync.md )

- Dioxus には liveview というのがあるようで、これを試す。
   [method2: Dioxus Liveview]( ./method2-dioxus-liveview.md )

 - GPU レンダリングのフレームワークなら描画バッファを取れないか
   [method3: egui]( ./method3-egui.md )

 - GPU 方式は android GPU で動いても IME が上手く扱えないケースがある。キャプチャ要件も整理する。
   [android-ime と画面キャプチャ]( ./design2.md )

 - Android の MediaProjection API を使ってみる。
   [method4: Dioxus + android MediaProjection API via NDK]( ./method4-dioxus-mediaprojection.ms )

 - MediaProjection は使いにくい。やはり GPU か。
   - [method5: Makepad]( ./method5-makepad.md )
   - [iced]( ./iced.md )
   - [method6: Slint]( ./method6-slint.md )


