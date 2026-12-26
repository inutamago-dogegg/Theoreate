# pc-queue

全部の担当が、このPCでのビルドと窓の試験を通す入口。PCが固まるのを防ぐ。

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File C:\Users\user\WorkSpace\Softs\theo-work\tools\queue.ps1 -Tool Theopuzzle -Kind build -Minutes 20 -- cargo test -p theopuzzle
powershell -NoProfile -ExecutionPolicy Bypass -File C:\Users\user\WorkSpace\Softs\theo-work\tools\queue.ps1 -Status
```

- `-Tool` は Theopuzzle、Theocore、Theorenone、Theorenderer、Theotale。実行する場所は、呼んだときのフォルダ。
- 通すもの: cargo の build、test、check、clippy、run(`-Kind build`)と、窓の試験(`-Kind window`)。`cargo fmt` と文書はそのままでよい。窓の試験は、先に build で作り終えてから、試験だけを window で通す。
- 待つ時間があるので、裏で動かす。呼び出した側が終わると、待つのも動かすのもやめる。呼んですぐ終わるシェルからの切り離し起動はできない。
- `-Minutes`(既定は build 40、window 30)は、待つ時間を含めず、枠に入ってからの上限。
- 処理の中からもう一度この入口を呼ばない(断る)。
- 全員がここを通す。通さないビルドがあると、同時に動く数の上限が守れない。

## 決まり

- ビルドは同時に二本。cargo は `-j 3` まで(二本で6、12コアの半分)。省けば3、4以上を書くと3に下げて一行知らせる。窓の試験は別枠で一度に一つ。
- どちらも普通の優先度で動かす(子プロセスも)。低い優先度では、本人のアプリとCodexがCPUを使い切っている間、まったく進まなかった(同じ計算の15秒で、低いと0.3秒、普通だと9秒。2026-12-27)。
- 枠1は Theopuzzle と Theocore を来た順に。どちらも待っていなければ、ほかも使える。枠2は Theorenone、Theorenderer、Theotale の順。どれも待っていなければ、Theopuzzle と Theocore も使える。同じツールの中は来た順。窓は Theopuzzle と Theocore を来た順に、その後にほかを上の順で並べる。
- 終わったら、残った子プロセスも終わらせてから枠を空ける。

## 終了コード

元の終了コードをそのまま返す。ほかは次のとおり。元の標準出力には何も混ぜず、待っている知らせは標準エラーに出す。

| 番号 | 意味 |
|---|---|
| 240 | 上限の時間を過ぎた。始めた処理を子孫ごと終わらせた |
| 241 | 呼び出した側が先に終わった |
| 242 | 指定が正しくない、または実行できなかった |

## しくみ

待つものは `state` に札を一枚置く。札は持ち主のプロセスが開いている間だけ存在し、落ちると OS が消す。動かす処理は一つの組(ジョブ)に入れ、入口のプロセスが消えると OS が子孫ごと終わらせる。だから、枠だけが残ることも、処理だけが残ることもない。

`state` に書くため、Codex のサンドボックスの中からは使えない。Codex の回ではコードだけを書き、ビルドは回の後で流す。

正本は theoreate の `tools/pc-queue/`。`test.ps1` は、自分専用の一時フォルダに写して試すので、本番の順番には影響しない。
