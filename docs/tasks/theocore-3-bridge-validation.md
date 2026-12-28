# bridge の組み込みと検証

開いたままの作品を外から編集し、返事が切れても変更を重ねないための手順。D71〜D75 の分担は次のとおり。

- 作品を読む前に所有権を取る。既定は `Owner::acquire`、通知付きは `acquire_with_wake`、鍵や独自の上限を使うなら `acquire_for` を使う。後発のアプリは指定時間待ち、使用中なら開かない。複数の窓が一つの編集状態を共有する設計（D72）は、この窓口だけでは実現できない。画面から待ち時間ゼロで `poll` を呼び、未保存の版と変更箇所は `Tool::read` と `check` で返す。
- Tool::policy で案件ごとの権限を確かめる。開始時より緩い設定は次回から有効。確定直前にさらに厳しくなったら拒否する。ツール内の長い処理の中断、派生資料の共有制限、ファイルを直接操作する別経路の制御はツール側に残る。
- draft、stage は作業用の複製だけに触れる。既存ファイルの置換は undoable=false の単独操作とし、新規出力は仮置きする。別案を作れない場合は preview で Unsupported を返す。
- commit は作品と State を同時に確定する。番号だけ別ファイルに後書きすると、直後の異常終了を判別できない。差分だけなら記録だけを更新する。[番号の記録](theocore-2-format.md)は追加時に整理する。30日を過ぎても残る場合があり、記録を失うと重複を判定できない。応答が切れたら status で照合し、分からないまま新しい番号でやり直さない。
- 通信の上限は [Tool::LIMIT](theocore-3-bridge.md) で決まる。依頼の送受信と返答の転送は各5秒まで。入力の専門的な制約はツールが検証する。結果の文字列はデータとしてのみ返す。

## 待ち受けと期限

作品を開いたままでも定期的に起こさない。Windows は重複 I/O の完了と停止イベント、Unix はソケットと停止用のソケット対を poll で待つ。Owner::acquire_with_wake の通知は通信スレッドから届くので、画面にイベントを送ってすぐ戻る。画面側では通知がまとまる場合も考え、poll に Duration::ZERO を渡し、false まで処理する。通知が不要なら従来の acquire を使える。

転送先で開始を待つ時間は5秒。開始後の返答待ちは Operation.timeout で指定し、None は5秒。batch は含まれる操作の最長値を使う。定義は呼び出し側と所有者でそろえる。呼び出し側は開始待ち、操作、転送の時間を合わせて待ち、開始の判定は所有者に任せる。所有者がいない場合は [APP_ONLY の指定](theocore-3-bridge.md) に従う。

| 所有者での状態 | CLI 終了コード | JSON の error |
|---|---|---|
| 開始待ちで期限切れ。後から実行しない | 12 | `{"kind":"timeout"}` |
| 読み取りの結果待ちで期限切れ | 12 | `{"kind":"timeout"}` |
| 変更を開始し、結果待ちで期限切れ | 13 | `{"kind":"pending","request":"r1"}` |
| 通常の変更を送信後、切断または受信期限切れ | 11 | `{"kind":"disconnected"}` |
| `APP_ONLY` の変更を送信後、切断または受信期限切れ | 13 | `{"kind":"pending","request":"r1"}` |

読み取りの返事に `"image":{"mimeType":"image/png","data":"Base64"}` を入れると、MCP では絵として分けて渡し、文字の返事と structuredContent からは外す。文字のままだと、AIは絵を見られず、長い文字列だけを読むことになる。CLI では入れた形のまま返す。

MCPの `tools/call` は未知の操作や引数がオブジェクトでない呼び出しにJSON-RPCエラーを返す。操作の実行に失敗すると `result.isError` が真になり、structuredContentとcontentのテキストに同じ失敗が入る。pending や切断の後は CLI の status で同じ番号を調べる。waiting、running なら再照会し、applied なら result と stamp を使う。結果待ちの期限で実行中の処理は中止しない。

## 番号と確定結果

CLIの変更と batch の time は依頼を出した時刻（Unixミリ秒、省略可）。MCP の変更にも同じ値を渡す。照会は `status --work "<作品>" --request r1 --time 1790000000000`。未来の時刻は記録時と照会時に現在までに丸める。番号を照合してから版を調べる。照合値は base、mode、calls の順に並べた JSON 配列の SHA-256 に `sha256:` を付ける。時刻だけを変えた再送は同じ依頼になる。

初回と再送の返事は `{"stamp":"確定後の印","result":結果}`。Store では request_status、previous_request、commit_request に渡す。独自形式では State::previous と confirm を使い、作品と State::text() を一緒に保存する。競合時も commit が返した確定結果を使う。結果の JSON が8 KiBを超えたら初回だけ全文を返し、再送と照会には `{"omitted":true}` を結果として返す。中身は読み直し、印で同じ形かを確かめる。

| status | 意味 |
|---|---|
| applied | 確定済み。変更の返事に status を加える |
| waiting | 窓口で開始待ち。期限切れで列を外れる |
| running | 実行中。同じ番号の再送が待っていてもこちらを優先する |
| not_applied | 回答時点で未確定。記録が読め、破棄した記録があれば依頼時刻がその境界より後で、待機中でも実行中でもない。まだ届いていない依頼までは保証しない |
| unknown | 記録の欠落や破損、案や時点の不明、破棄した範囲との重なりなどで判定できない |

2026-12-27の追加時点で未実行だった試験は、Storeの競合、再送、大きな結果、未来時刻、別プロセスでの待機から確定まで（`waiting_running_applied`）。

## 試験用の実行ファイル

bridge の test 後に target/debug/examples/bridge_mock.exe を使う。自分で作った空の一時フォルダを指定する。通常は文章、--grid 付きは表。別々のフォルダを使う。

    bridge_mock.exe operations --json
    bridge_mock.exe mcp --work "<試験用フォルダ>"
    bridge_mock.exe serve "<試験用フォルダ>"
    bridge_mock.exe read_word --work "<試験用フォルダ>" --json "{}"
    bridge_mock.exe edit --work "<試験用フォルダ>" --json -
    bridge_mock.exe status --work "<試験用フォルダ>" --request r1

edit の標準入力例は `{"base":"0","request":"r1","input":{"value":"雪"}}`。表では value を整数にする。batch では input の代わりに `"calls":[{"name":"edit","input":{"value":"雪"}}]` を指定する。MCP の read_word は {}、edit は同じ変更入力を受け取る。別の番号で古い版を送ると拒否を試せる。--diff は差分限定、--deny は拒否。--before、--after は異常終了試験専用。

## 参照と試験

旧版は [2025-06-18](https://modelcontextprotocol.io/specification/2025-06-18/basic/lifecycle) と [2025-11-25](https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle)、実際の順序は Codex 0.170.0 の traffic.jsonl。セッション固有の識別子は試験に含めない。新版は [版の指定](https://modelcontextprotocol.io/specification/2026-07-28/basic/versioning)、[道具](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)、[型](https://modelcontextprotocol.io/specification/2026-07-28/schema) を参照。SDK は版の追従を任せられるが依存追加が必要なため、指定された標準入出力の範囲だけ実装し、版ごとの試験を残す。

crates/theocore/tests/bridge.rs で同じ操作を二種類の別プロセスに送り、版、結果、終了コード、所有者のプロセス番号を比較する。ipc の isolation は切断、待機、長すぎる入力と不正な JSON を同時に扱う。

次の試験は2026-12-27の待機処理変更時点で未実行。pending_change は CLI と MCP の変更、照会、同番号の再送を確認する。expired_queue_never_runs は未開始の失効、read_deadline は短い期限、extended_read は5秒を超える読み取り、stop_idle_listener は破棄と再取得を確認する。計測はほかの試験と分け、次のコマンドで10秒間の待機中のプロセスCPU時間と、起動後の初回を除く101回の MCP 読み取りの往復時間の中央値を記録する。

    cargo test -p theocore --features bridge --test bridge idle_cpu_and_latency -- --ignored --nocapture --test-threads=1

## Windowsでの初期実装の実測（2026-12-27、待機処理の変更前）

bridgeだけを有効にし、試験名を絞らずに実行した記録（標準の手順は `cargo test -p theocore --features bridge`）。単体2件、別プロセス4件、既存の写し検査2件に合格。GUI サブシステムの実行ファイルに親からパイプを渡した場合、日本語を含む JSON を読み書きできた。clippy の全ターゲット警告禁止と fmt の検査に合格。

## 未検証項目

通常の端末からの直接起動、別利用者からの接続拒否、Unix、本物の Codex、実製品の保存と Undo、別案の確定は未検証。
