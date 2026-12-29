# 操作とキー設定の形式（依頼6・完了）

操作の一覧と入力判定に同じ表を使えるようにした。[使い方](../../crates/theocore/README.md)・[Rust](../../crates/theocore/src/keys.rs)・[JavaScript](../../crates/theocore/js/keys.js)

## 約束

1. **表。** ツールは操作ごとに、番号(`undo` など。一度決めたら変えない)、名前、探すための別の言い方、既定のキー(ないか、いくつか)、効く場面(全体か、画面の名前)を渡す。押せるかどうか、押せない理由、実行はツールが持つ。`find` は番号だけを返す。`all()` の名前はツールの名前。別の言い方はツールの分、共通の分、変更前の共通の名前の順で、重複と行の名前を除く。
2. **共通の操作。** `common(id)` で使う操作を選ぶ。番号と既定のキー（順も含む）をそろえ、名前と場面は変えてよい。別の言い方も足せる。共通の言い方には、変換する前のかなと英語も入る(「もどす」「undo」)。番号の重複は `TableError::Duplicate`、共通のキーの違いは `TableError::Common`。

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
 - Rust の `Press` には `{key, code, ctrl, meta, alt, shift, composing}` を渡す。JavaScript はキーボードイベントの `key`、`code`、`ctrlKey`、`metaKey`、`altKey`、`shiftKey`、`isComposing`、`keyCode` を読む。英字は `key` の英字一文字を使い、違う時とMacのOption付きは `code` の `KeyX` を使う。数字は `DigitN`、テンキーは `key` が数字の時だけ。変換中、修飾キーだけ、MacのCtrl、ほかのOSのMetaは渡さない。JavaScript は `keyCode` が229でModがない入力も除く。Rust では呼び出す側でこの判定を済ませる。
 - WindowsとLinuxでCtrlとAltが付き、`key` が一文字で、ASCIIの英字でも位置と同じ数字でもない時は渡さない(AltGr)。`Process` などなら位置を使う。
 - 見せる時の書き方は別の関数。Windowsは `Ctrl+Shift+Z`、Macは `⇧⌘Z`。Macの `Backspace` は `⌫`、`Delete` は `⌦`。
4. **キーを受ける場所。** JavaScript の `focus(element)` は下表の小文字の値を返す。

 | Rust / JS | 場所 | 操作に渡すキー |
 |---|---|---|
 | Open / open | 通常の画面、読み取り専用や無効の文字欄 | Esc、Delete、Backspace を含むすべて |
 | Control / control | ボタンと選択欄（中の要素も）、チェックなど文字を打たない input | Backspace と Shift+Backspace だけを除く。Esc、Delete は効く |
 | Text / text | 編集できる文字欄、contenteditable とその中の要素 | Mod 付き、Mac 以外の Alt 付き、F1〜F24。F6、Shift+F6 は効く。Shift+F10 は右クリックの一覧のため欄に任せ、Esc、Delete、Backspace も欄に任せる |

 自由に物を配置する編集画面以外で Backspace を効かせるかは、場面とその時のキーを見てツールが決める。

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
8. **使えないキー。** Windowsキーは入力も登録もできない。次の組み合わせは `Reserved` で断り、設定にあっても使わない。修飾なしの一文字は使える。
   - Mac以外では Alt+F4、Alt+Tab、Ctrl+Alt+Delete。
   - Macでは Command+Q、Command+H、Command+M、Command+Tab、Command+Space。
9. **前の設定。** 位置で書いた前の形(`Ctrl+KeyZ`)は `legacy` で読む。`KeyA`〜`KeyZ`、`Digit0`〜`Digit9`、F1〜F24と名前のある物だけ。記号の位置は配列で変わるので移さない。移すのはツールがする。前の設定は消さない。

## 入れないもの

操作を探す画面、設定の画面、並べ方。操作の実行と押せない理由。マウスとペンの割り当て。二段のキー。ほかのソフトに似せた配列(選べる配列の種類は、本人が決めるまで提案のまま)。
