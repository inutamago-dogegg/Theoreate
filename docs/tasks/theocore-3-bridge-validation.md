# bridge の組み込みと検証

開いたままの作品を外から編集し、返事が切れても変更を重ねないための手順。D71〜D75 の分担は次のとおり。

- アプリは作品を読む前に Owner::acquire し、所有中だけ編集する。後発のアプリは指定した時間だけ待ち、使用中なら開かない。一時所有者を強制終了すると確定中の編集が切れるため。画面のイベント処理から poll を待ち時間ゼロで呼ぶ。未保存の版と変更箇所は Tool::read、check で返す。
- Tool::policy で案件ごとの権限を確かめる。開始時より緩い設定は次回から有効。確定直前にさらに厳しくなったら拒否する。ツール内の長い処理の中断、派生資料の共有制限、ファイルを直接操作する別経路の制御はツール側に残る。
- draft、stage は作業用の複製だけに触れる。既存ファイルの置換は undoable=false の単独操作とし、新規出力は仮置きする。別案を作れない場合は preview で Unsupported を返す。
- commit は作品と Journal を同時に確定する。番号だけ別ファイルに後書きすると、直後の異常終了を判別できない。差分だけなら記録だけを更新する。記録は直近30日かつ最大1024件。期限外では重複を検出できない。応答が切れたら status で照合し、分からないまま新しい番号でやり直さない。
- 通信は4 MiBまで、送受信は各5秒まで。入力の専門的な制約はツールが検証する。結果の文字列はデータとしてのみ返す。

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

## Windows での実測（2026-12-27）

指定の cargo-low.ps1 で bridge の test を実行。単体2件、別プロセス4件、既存の写し検査2件に合格。GUI サブシステムの実行ファイルに親からパイプを渡した場合、日本語を含む JSON を読み書きできた。clippy の全ターゲット警告禁止と fmt の検査に合格。実行ファイルが必要なので、初回は試験名を指定せずに test を実行する。

通常の端末からの直接起動、別利用者からの接続拒否、Unix、本物の Codex、実製品の保存と Undo、別案の確定は未検証。