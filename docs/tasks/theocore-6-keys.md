# 依頼6　Theocoreの keys(操作の一覧とキー)

目的は [Theocore-Build.md](../Theocore-Build.md) 第1節。feature `keys`。画面は持たない。

作る人の瞬間は三つ。

- あるツールで「元に戻す」のキーを変えた。別のツールへ移っても、同じキーで戻せる。
- やりたいことはあるのに、ボタンの場所もキーも分からない。操作を名前で探し、その場で動かし、次から使うキーも分かる。
- 文を打っている途中で、一文字のキーが操作として動いてしまい、書いた物が変わる。これを起こさない。

## 今の形

| ツール | 操作の一覧 | キーの書き方 | 変えられるか |
|---|---|---|---|
| Theorenone | `src/commands.js`。ボタンから集める | `Ctrl+KeyZ`(場所で決まる名前) | 変えられる。ブラウザーの保存場所に、ツールごと |
| Theorenderer | `crates/app/src/ui/registry.rs`。登録時に重なりを調べる | eguiの型 | 変えられない |
| 画面がReactのツール | 一覧とキーの受け取りが別の所にある | `Mod+Shift+z`(文字の名前) | 変えられない |

一覧とキーが別々に書かれると、一覧に出たキーが実際と違うことがある。一つの表から両方を作る。

## 約束

1. **表。** ツールは操作ごとに、番号(`undo` など。一度決めたら変えない)、名前、探すための別の言い方、既定のキー(ないか、いくつか)、効く場面(全体か、画面の名前)を渡す。押せるかどうか、押せない理由、実行はツールが持つ。`find` は番号だけを返す。`all()` の名前はツールの名前。別の言い方はツールの分、共通の分、変更前の共通の名前の順で、重複と行の名前を除く。
2. **共通の操作。** `common(id)` で使う操作を選ぶ。番号と既定のキー（順も含む）をそろえ、名前と場面は変えてよい。別の言い方も足せる。番号の重複は `TableError::Duplicate`、共通のキーの違いは `TableError::Common`。

 | 番号 | 名前 | 既定のキー |
 |---|---|---|
 | `undo` | 元に戻す | Mod+Z |
 | `redo` | やり直す | Mod+Y、Mod+Shift+Z |
 | `save` | 保存 | Mod+S |
 | `save-as` | 別名で保存 | Mod+Shift+S |
 | `new` | 新しい作品（新規、作る） | Mod+N |
 | `open` | 開く | Mod+O |
 | `find` | 検索 | Mod+F |
 | `commands` | 操作を検索 | Mod+K |
 | `cut` `copy` `paste` | 切り取り、コピー、貼り付け | Mod+X、Mod+C、Mod+V |
 | `duplicate` | 複製 | Mod+D |
 | `delete` | 削除 | Delete、Backspace |
 | `select-all` | すべて選択 | Mod+A |
 | `play` | 再生・一時停止 | Space |
 | `fit` | 全体を表示 | Shift+1 |
 | `fit-selection` | 選択範囲を表示 | Shift+2 |

ツールがその操作を持たない時、そのキーはツールが別の用途に使ってよい(盤面のツールのSpaceなど)。
3. **キーの書き方。** `Mod+Alt+Shift+` の順の後に一つ。`Mod` はWindowsとLinuxのCtrl、MacのCommand。文字は大文字のA〜Z、数字、`F1`〜`F24`、`Space` `Enter` `Tab` `Escape` `Delete` `Backspace` `Insert` `Home` `End` `PageUp` `PageDown` `Up` `Down` `Left` `Right`、記号は `key` の印字の一文字で、Shiftを書かない(`?`、`Mod++`。 `Shift+/` は読まない)。英字、数字、名前のあるキーにはShiftを書く。大文字小文字と順の違いは、読む時にそろえる。
 - 画面から受け取る時の決まりを、関数と試験にする。`{key, code, ctrl, meta, alt, shift, composing}` を渡すと書き方を返す。英字は `key` の英字一文字を使い、違う時とMacのOption付きは `code` の `KeyX` を使う。数字は `DigitN`、テンキーは `key` が数字の時だけ。変換中、修飾キーだけ、MacのCtrl、ほかのOSのMetaは渡さない。変換中でなければ229でもMod付きは渡す。
 - WindowsとLinuxでCtrlとAltが付き、`key` が一文字で、ASCIIの英字でも位置と同じ数字でもない時は渡さない(AltGr)。`Process` などなら位置を使う。
 - 見せる時の書き方は別の関数。Windowsは `Ctrl+Shift+Z`、Macは `⇧⌘Z`。Macの `Backspace` は `⌫`、`Delete` は `⌦`。
4. **キーを受ける場所。** JavaScript の `focus(element)` は下表の小文字の値を返す。

 | Rust / JS | 場所 | 操作に渡すキー |
 |---|---|---|
 | Open / open | 通常の画面、読み取り専用や無効の文字欄 | Esc、Delete、Backspace を含むすべて |
 | Control / control | ボタンと選択欄（中の要素も）、チェックなど文字を打たない input | Backspace と Shift+Backspace だけを除く。Esc、Delete は効く |
 | Text / text | 編集できる文字欄、contenteditable とその中の要素 | Mod 付き、Mac 以外の Alt 付き、F1〜F24。F6、Shift+F6 は効く。Shift+F10 は右クリックの一覧のため欄に任せ、Esc、Delete、Backspace も欄に任せる |

 ボード以外で Backspace を効かせるかは、場面とその時のキーを見てツールが決める。

 文字の欄が自分で使う `Mod+A` `C` `V` `X` `Z` `Y` `Mod+Shift+Z` は、欄に任せるかをツールが選べる(既定は任せる)。
5. **変えたキーの置き場所。** 利用者ごとの設定の場所の `Theo/keys.json` 一つを、全部のツールが読む。Windowsは `%APPDATA%`、Macは `~/Library/Application Support`、Linuxは `$XDG_CONFIG_HOME`(なければ `~/.config`)。試験では別の場所を渡し、本物の場所には触れない。

 ```json
 {"version":1,"common":{"undo":["Mod+Z"]},"tools":{"ink":{"stamp":["M"]}}}
 ```

 - 変えた物だけを書く。空の配列は「キーなし」。既定と同じなら、消すと重なりに負ける時だけ書く。`reset` は項目を消す。`reset_all` は表にある物だけを消し、共通の操作はほかのツールでも戻る。知らない項目、ほかのツールの項目は、そのまま残す。
 - 共通の操作のキーは `common` に書き、全部のツールで変わる。ツールだけの操作は `tools` に書く。
 - 二つのツールが同時に変えても、どちらも残る。読み直して重なりを調べ、一つ変えて、`replace_file` で替えるまでを、隣の `keys.lock` のOSのロックで守る。待つのは2秒まで。ロックのファイルは残す。リンクなら先を入れ替える。
 - 開くだけでは設定を作らない。`health()` は通常 `Good`、読めなければ `Unreadable`。一項目だけ読めなければそこだけ無視して残す。版が2以上なら `Newer`。読める所だけ使い、変更も退避もしない。
 - JSON、正の整数の版、全体の形が壊れていれば、開く時か読み直す時にロックして再確認し、`keys.broken-<時刻>.json` に移す。`Broken { kept }` で退避先を返す。移せなくても既定で動く。
 - `refresh()` は、変わっていなければすぐ返る。ツールは窓が前に出た時に呼ぶ。
6. **場面の並び。** `find` には、いま効く場面を手前から順に渡す。最初に見つかった操作を返し、渡さなかった場面は見ない。手前に窓が開いていて下を止めたい時は、下の場面を渡さない。全体は `GLOBAL`(`global`)で、効かせたい時だけ並びに入れる。この名前を場面に使うのは表の誤り。Escは、一番手前の窓の場面に `Escape` の操作として置けば、その窓だけに届く。
7. **重なり。** 同時に効く場面(全体と画面、同じ画面どうし)で同じキーを持てるのは一つ。手前に重なる窓の場面(表で「重なる」と印を付ける)だけは、下の場面や全体と同じキーを持ってよく、手前が勝つ。
 - 既定どうしの重なりは、表を作る時に失敗にする。試験で気づける。
 - 変える時に重なるなら、書かずに、今そのキーを持つ操作を返す。`Ask` は、重ならなければそのまま書く。`Take` は前の持ち主からそのキーだけを外して一度に書く。最後の一つなら空にする。ただしツールだけの操作が共通から取る時は、取る側だけを書く。戻せば共通がまた効く。
 - ほかのツールで変えた共通のキーが、このツールの操作と重なる時は、このツールで本人が決めた物、共通で本人が決めた物、既定、の順に勝つ。同じ強さなら表の先が勝つ。負けた操作は、そのキーだけを失い、キーと相手を返す。黙って二つ動かさない。
8. **使えないキー。** OSが使う物(Windowsキー、Alt+F4、Alt+Tab、Ctrl+Alt+Delete、MacのCommand+Q、H、M、Tab、Space)は断り、理由を種類で返す。設定にあっても使わない。修飾なしの一文字は使える。
9. **前の設定。** 位置で書いた前の形(`Ctrl+KeyZ`)は `legacy` で読む。`KeyA`〜`KeyZ`、`Digit0`〜`Digit9`、F1〜F24と名前のある物だけ。記号の位置は配列で変わるので移さない。移すのはツールがする。前の設定は消さない。

## 使う形

```rust
let mut keys = Keys::open(place, "ink", table)?;   // 表の誤りはここで分かる
keys.all();                                // 番号、名前、別の言い方、今のキー、取られた相手
keys.find(&chord, &scopes, focus);        // 手前から順の場面。Option<番号>
keys.assign(id, vec![chord.clone()], Replace::Ask)?; // 重なれば書かずに Taken { key, by }
keys.assign(id, vec![chord], Replace::Take)?;
keys.reset(id)?; keys.reset_all()?; keys.refresh();
```

`focus` は `Focus::Open`、`Focus::Control`、`Focus::Text` のいずれか。JavaScript は `find(all, key, scopes, focus(event.target), platform)` で探す。`all()` が届く前も `label(key, platform)` で既定のキーを表示できる。

`place()` はTheoフォルダの場所だけを返す。`open_for` ではOSも指定できる。`delegate_editing(false)` で欄への委譲を切る。JavaScriptでは `find` の第6引数に偽を渡す。

`all()` は番号、名前、別の言い方、場面、今のキーと表示、取られたキーと相手、本人が変えたかをそのままJSONにでき、画面がHTMLのツールは、開いた時に一度受け取ってキーの判定を画面の側でする。判定の決まりが二つにならないよう、同じ材料の表(`tests/keys-cases.json`)を、RustとJavaScriptの両方の試験で使う。JavaScriptの側の小さな判定(`keys.js`、部品への依存なし)も、この部品と一緒に置く。

## ツールを移す時の違い

| ツール | 今の表と移す時の注意 |
|---|---|
| Theorenone | `saveAs` → `save-as`、`del` → `delete`。名前は「取り消し」「やり直し」「曲を保存」「音符を削除」「コマンド検索」に上書きできる。やり直す Ctrl+Shift+Z、Ctrl+C、Ctrl+X、Ctrl+V、Ctrl+A、Ctrl+D、複数の音符の Delete は表の外に直書き。`new` は見つからず、Backspace は未使用。 |
| Theorenderer | 保存、元に戻す、やり直す、操作を検索のキーは判定と一覧に別々に書いてある。Delete、Ctrl+D、Ctrl+C、Ctrl+V は各画面に直書き。「新しい作品」「全体を表示」は一覧ではキーなし。計算画面では F と Home で全体を表示。N 単独は比較画面で使う。Backspace は未使用。 |
| Theopuzzle | `delete` 以外の既定のキー、番号、名前は共通と同じ。文の中で Shift+F6 が新しく効く。 |

## 入れないもの

操作を探す画面、設定の画面、並べ方。操作の実行と押せない理由。マウスとペンの割り当て。二段のキー。ほかのソフトに似せた配列(選べる配列の種類は、本人が決めるまで提案のまま)。

## 試験

- 書き方の行き来と、日本語入力、数字、記号、Mac、AltGrの場合。RustとJavaScriptで同じ表。
- 二つのプロセスが、違うツールのキーを同時に50回ずつ変えても、全部残る。
- 置き換えの途中で落としても、前か後のどちらか。
- 7の重なり。負けた側が動かない。窓の場面が手前にある時、渡していない下の場面は動かず、Escは手前の一つだけに届く。
- 選択欄やボタンにいる時、Deleteが効く。
- 壊れた物、新しい版、知らない項目、読み取り専用、2秒のロック待ち。
- 文を打っている間に、一文字のキー、Space、Deleteが操作にならない。
- Windows、Linux、Macで全部。
