# 創作ツールのUIを点検するための調査

同じ人が毎日、曲・映像と絵・物語・謎を作り、必要なときにまとめて操作する。点検では「作業の手間が増えない動線」「説明なしで意味が通る文言」「定番ツールと同じ操作」を別々に見る。以下は調査と点検案。製品仕様やD番号の決定は含まない。

## 1. 研究

右端は原論文、著者による解説、組織の公開指針へのリンク。指針は設計上の推奨で、実験結果とは区別する。シリーズへの適用は検証前の提案。

|項目|分かっていること|条件と限界|このシリーズでどう使うか|URL|
|---|---|---|---|---|
|R1 GOMSとKLM|GOMSで目標・操作・方法・方法の選択規則を整理し、KLMで選んだ手順の打鍵、指差し、持ち替え、心的準備、システム待ちを積算できる。|習熟済みで誤りのない定型手順。初見の探索や作曲の時間は予測しない。|同じ選択状態から音符を複製し、再び編集できるまでを比較。待ちと手の移動を別記する。|[Cardほか](https://iihm.imag.fr/blanch/ens/2010-2011/M1/EIHM/cours/1980-Card-KLM.pdf)|
|R2 Fittsの法則|目標までの距離が長く、進行方向の有効幅が狭いほど、狙って到達する時間は長くなる。|標的が分かっている指示運動。探索やドラッグ経路の難しさは別。|線の端や境界は見た目の線幅と実際につかめる幅を分けて測る。|[MacKenzie](https://www.yorku.ca/mack/mackenzie_chapter.html)|
|R3 Hickの法則|等確率の刺激に対応する反応を選ぶ課題では、選択反応時間は選択肢数の対数に応じて増える。|刺激と反応の対応が決まった実験。文章の読み比べや既知の項目の検索からメニュー数の上限は出せない。|項目を畳む前に、判断と階層移動のどちらで時間がかかるかを見る。|[Hick](https://doi.org/10.1080/17470215208416600)・[追跡レビュー](https://pubmed.ncbi.nlm.nih.gov/28434379/)|
|R4 直接操作|対象を見せ、操作を小刻みに反映し、元に戻せるようにする原則。|結果をすぐ見せられる編集向き。重い処理では最終結果との差が生じる。|トリミング中は範囲を追従表示し、取り消すと元の範囲に戻す。|[Shneiderman](https://www.cs.umd.edu/~ben/papers/Shneiderman1983Direct.pdf)|
|R5 認識と想起|候補や現在値を見せると、別画面で覚えた内容を再生する負担を減らせるという指針。|全候補の常時表示までは求めていない。|素材名を打ち直さず、最近の候補から選べるかを見る。|[Nielsen](https://www.nngroup.com/articles/ten-usability-heuristics/)|
|R6 段階的な開示|主な操作を先に示し、低頻度の詳細を必要時に開く。|詳細への入口が見つからないと逆効果。頻度は利用者次第。|通常の書き出しと、毎回形式を変える場合の両方で試す。|[Nielsen](https://www.nngroup.com/articles/progressive-disclosure/)|
|R7 既定値|選択実験のメタ分析では既定の選択肢が選ばれやすく、効果にはばらつきがある。推奨と受け取ることも影響する。|分野や提示条件が異なる。採用率から本人の好みは断定できない。|保存先の初期値を読めるようにし、変更にも同じ画面から進める。|[Jachimowiczほか](https://www.cambridge.org/core/journals/behavioural-public-policy/article/when-and-why-defaults-influence-decisions/67AF6972CFB52698A60B6BD94B70C2C0)|
|R8 情報採餌と手がかり|リンクなどの局所的な手がかりから、先に目的の情報がありそうかを判断する。|大規模な木構造の探索実験。創作画面での語彙は別途試す。|「管理」と「見つからない素材を探す」で最初に選ぶ入口を比べる。|[Pirolliほか](https://courses.ischool.berkeley.edu/i247/f05/readings/Pirolli_InfoScentHyperbolic_AVI00.pdf)|
|R9 中断と再開|中断の直前に再開の手がかりを利用できると、復帰直後の操作が速くなった。|実験課題での再開遅延。作品全体の理解が回復したかは測れない。|曲から絵に移って戻り、再生位置と選択から次の作業を再開できるか試す。|[Altmann・Trafton](https://www.interruptions.net/literature/Altmann-CogSci04.pdf)|
|R10 課題切り替え|同じ課題を続ける場合に比べ、切り替え直後は遅くなりやすい。準備で差が減っても残る。|単純課題の実験をまとめたレビュー。ウィンドウ移動の固定時間には換算できない。|一括操作で各ツールを巡回して対象を照合する回数を記録する。|[Monsell](https://pubmed.ncbi.nlm.nih.gov/12639695/)|
|R11 誤操作・確認・取消|誤りを事前に防ぎ、容易に戻せる日常操作は取消で救済する。重大で予想しにくい結果には確認を使う。|Windowsの旧版指針。反復確認には慣れが生じる。外部への影響は編集履歴で戻せないことがある。|参照の解除と原本の削除を分け、後者は対象と復元可否を示す。|[Microsoft](https://learn.microsoft.com/en-us/windows/win32/uxguide/mess-confirm)・[Nielsen](https://www.nngroup.com/articles/ten-usability-heuristics/)|
|R12 応答と待ち|即時に感じる応答、思考を保てる待ち、注意が離れる待ちを区別する。進捗が分かるときは割合、不明なら処理中を示す。|対話操作の目安と実装指針。音声の遅延許容値には転用しない。|書き出し開始はすぐ示し、総量が判明してから進捗に切り替える。|[Nielsen](https://www.nngroup.com/articles/response-times-3-important-limits/)・[Microsoft](https://learn.microsoft.com/en-us/windows/apps/design/controls/progress-controls)|
|R13 創作支援|Shneidermanは探索過程の記録と再利用、Resnickらは試行錯誤、始めやすさと多様な到達先を重視する。|創作支援の設計原則。機能数と創造性の因果関係は示さない。|謎の解法を分岐させ、失敗案から一部を拾い直せるかを見る。|[Shneiderman](https://www.cs.umd.edu/~ben/papers/Shneiderman2007Creativity.pdf)・[Resnickほか](https://ted.selker.com/wp-content/uploads/2023/08/DesignPrinciples-for-Tools.pdf)|
|R14 Cognitive Dimensions|変更の手間、隠れた依存関係、早すぎる決定の要求などの観点で表現を評価する。|観点間にトレードオフがあり、単一の点数にはならない。|人物名の変更で直す箇所と、影響を追えない分岐を数える。|[Blackwellほか](https://www.cl.cam.ac.uk/~afb21/publications/CT2001.pdf)|
|R15 人とAIの主導権|Horvitzは意図の不確かさと介入の損得を考慮する。Amershiらは能力の説明、呼び出し、拒否、修正を支える指針を整理した。|混合主導の原則とUI評価用指針。作品ごとの自動適用範囲は決まらない。|一括指示の対象が曖昧なら候補を示し、誤った対象だけ外せるか試す。|[Horvitz 1999](https://www.microsoft.com/en-us/research/wp-content/uploads/2016/11/chi99horvitz-1.pdf)・[Amershiほか 2019](https://www.microsoft.com/en-us/research/wp-content/uploads/2019/01/Guidelines-for-Human-AI-Interaction-camera-ready.pdf)|
|R16 AI発案|AIの着想を利用できた群で物語の評価が上がる一方、作品同士の類似度も上がった。|オンラインで物語を書く実験。集団内の類似度から同じ人の長期的な作風や音楽への効果は言えない。|仮説として、自案を書いてから候補を呼ぶ場合と先に見る場合で、残した異なる筋を比べる。|[Doshi・Hauser](https://arxiv.org/abs/2312.00506)|
|R17 ボタン名|押したときに実行される内容がラベルだけで伝わるようにする。|日本語の指針。周囲に対象が明示される場合は重複も点検する。|「はい」を隠しても意味が通る「コピーを保存」などを試す。|[SmartHR](https://smarthr.design/products/components/button/)|
|R18 空の状態|初回、操作の結果、エラーを分け、理由と次の行動を状況に合わせる。|一覧などの設計指針。意図的な白紙に説明を残す理由にはならない。|「作品がありません」と「条件に合う作品がありません」で入口を変える。|[IBM Carbon](https://v10.carbondesignsystem.com/patterns/empty-states-pattern/)|
|R19 エラー文|起きたこと、原因、対処を伝える。表示が狭い場合も原因と対処を優先する。|日本語の指針。原因を特定できないときは推測を断言しない。|「保存できません。保存先の空き容量が足りません。別の場所を選んでください」は容量不足を検出した場合に使う。|[SmartHR](https://smarthr.design/products/contents/error-messages/overview/)|

## 2. 定番の作法

公式ヘルプとメーカーの操作解説を比較した。Windowsのマウス操作を優先。共通は表に挙げた製品間の一致、単例は他製品との一致が未確認のもの。実機での動作、プランや版をまたぐ一致は未検証。

### 作り始める・保存する・戻る

|場面|操作|確かめたツールとURL|共通か、割れているか|
|---|---|---|---|
|A1 新規と保存先|Unity旧版はLocationにホームフォルダーが入り、直接入力か欄の端の「…」で参照。Cubase Hubは既定の場所と作品フォルダー名を指定し、既定を切ると保存時に選ぶ。|[Unity 2018.3](https://docs.unity3d.com/2018.3/Documentation/Manual/GettingStarted.html)・[Cubase Pro 15](https://www.steinberg.help/r/cubase-pro/15.0/en/cubase_nuendo/topics/project_handling/project_handling_steinberg_hub_r.html)|既定先を変更できる点は共通。参照ボタンの位置まで確認できたのはUnityだけ。|
|A2 最近の作品|Hubの最近使った作品から開く。プレビューがある曲は試聴可能。LiveはFile → Open Recent Set。|[Cubase](https://www.steinberg.help/r/cubase-pro/15.0/en/cubase_nuendo/topics/project_handling/project_handling_steinberg_hub_r.html)・[Ableton Live](https://www.ableton.com/en/manual/managing-files-and-sets/)|再開の入口は共通。起動画面とファイルメニューに分かれる。|
|A3 自動保存|FLはBackupに退避し、File → Revert to last autosaveで復帰。After Effectsはローカル作品の間隔・世代数・場所を設定。Miroの版履歴からの復元は別ボードになる。|[FL Studio](https://www.image-line.com/fl-studio-learning/fl-studio-online-manual/html/envsettings_files.htm)・[After Effects](https://helpx.adobe.com/after-effects/desktop/work-with-projects/after-effects-projects/auto-save-and-crash-recovery.html)・[Miro](https://help.miro.com/hc/en-us/articles/360021668819-Board-history-versions)|過去版を残す点は共通。復元先や保存対象は異なる。|
|A4 別名と複製|LiveとAfter Effectsは別名保存とSave a Copyを分ける。After Effectsでは前者は新しい保存先に切り替わり、後者は元のまま。CLIP STUDIO PAINTでは他アプリ用のPSD等をSave Duplicateで作れる。|[Live](https://www.ableton.com/en/manual/managing-files-and-sets/)・[After Effects](https://helpx.adobe.com/after-effects/desktop/work-with-projects/after-effects-projects/projects.html)・[CLIP STUDIO PAINT](https://help.clip-studio.com/en-us/manual_en/210_file/Save_file.htm)|複製用の操作は共通。以後の保存先まで同じとは限らない。|

### 無限キャンバス

|場面|操作|確かめたツールとURL|共通か、割れているか|
|---|---|---|---|
|B1 余白の左ドラッグ|選択ツールで余白から囲む。FigJamでは物の上から始めるとその物を移動。Obsidianもドラッグで囲める。|[Miro](https://help.miro.com/hc/en-us/articles/360017731053-Using-Miro-with-a-mouse-trackpad-or-touchscreen)・[FigJam](https://help.figma.com/hc/en-us/articles/1500004292221-Select-move-and-order-objects-in-FigJam)・[Obsidian Canvas](https://help.obsidian.md/plugins/canvas)|範囲選択は共通。通常クリックを主ボタンと解釈。手のひらモードやタッチには適用しない。|
|B2 表示の移動|Spaceを押しながらドラッグ。Miroでは右ドラッグも使える。|[Obsidian](https://help.obsidian.md/plugins/canvas)・[Milanote](https://help.milanote.com/en/articles/111393-keyboard-shortcuts)・[Miro](https://help.miro.com/hc/en-us/articles/360017731033-Shortcuts-and-hotkeys)・[右ボタン](https://help.miro.com/hc/en-us/articles/360017731053-Using-Miro-with-a-mouse-trackpad-or-touchscreen)|Space併用は共通。|
|B3 拡大縮小|Miroはマウスホイール。ObsidianはCtrlまたはSpaceとホイール。|[Miro](https://help.miro.com/hc/en-us/articles/360017731053-Using-Miro-with-a-mouse-trackpad-or-touchscreen)・[Obsidian](https://help.obsidian.md/plugins/canvas)|割れる。ホイールだけで拡大できるとは限らない。|
|B4 複数選択|Shiftを押して別の対象をクリックし、選択に加える。|[FigJam](https://help.figma.com/hc/en-us/articles/1500004292221-Select-move-and-order-objects-in-FigJam)・[Obsidian](https://help.obsidian.md/plugins/canvas)|共通。囲めない離れた対象にも使える。|
|B5 カード作成|Obsidianは余白をダブルクリック、または下部の白紙アイコン。Milanoteは既存のノート等を選びCtrl+Enterで同種を追加。MiroはNで付箋ツールを開く。|[Obsidian](https://help.obsidian.md/plugins/canvas)・[Milanote](https://help.milanote.com/en/articles/111393-keyboard-shortcuts)・[Miro](https://help.miro.com/hc/en-us/articles/360017731033-Shortcuts-and-hotkeys)|開始条件が割れる。ツールを開く操作と作成完了を区別する。|
|B6 大きさ|Obsidianは辺をドラッグ、Shift併用で縦横比維持。Miroのテキストは右端で幅を変える。|[Obsidian](https://help.obsidian.md/plugins/canvas)・[Miro](https://help.miro.com/hc/en-us/articles/360017572094-Text)|辺の操作は共通。カード全体と文字枠では変わる寸法が違う。|
|B7 長文|FigJamはドラッグで文字枠を作ると幅を保ち、折り返して下へ伸びる。Figmaのクリック作成は自動幅で手動改行。Miro付箋には文字サイズの自動調整がある。|[FigJam](https://help.figma.com/hc/en-us/articles/1500004291281-Create-text-and-links-in-FigJam)・[Figma](https://help.figma.com/hc/en-us/articles/27378154668951-Adjust-text-dimensions-and-resizing)・[Miro](https://help.miro.com/hc/en-us/articles/360017572054-Sticky-notes)|割れる。折り返しと文字縮小は別の挙動。|
|B8 線を引く|カード辺の丸から相手へ。Miroは選択後の青い点、Milanoteは矢印の先をドラッグ。|[Obsidian](https://help.obsidian.md/plugins/canvas)・[Miro](https://help.miro.com/hc/en-us/articles/360017730733-Connection-lines)・[Milanote](https://help.milanote.com/en/articles/111391-lines)|接続元から相手へ引く点は共通。|
|B9 付け替え|既存の線の端を別の物へドラッグ。FigJamでは同じ物の別の辺にも移せる。|[Miro](https://help.miro.com/hc/en-us/articles/360017730733-Connection-lines)・[FigJam](https://help.figma.com/hc/en-us/articles/1500004414542-Create-diagrams-and-flows-with-connectors-in-FigJam)|共通。線の途中を動かす操作とは異なる。|
|B10 余白で線を離す|Obsidianは新しく引いた線の先にカードを作れる。既存の線端を外す場合は切断できる。|[Obsidian](https://help.obsidian.md/plugins/canvas)|単例。他製品で同じメニューが出るか、自動生成されるかは未確認。|
|B11 複製|対象をAlt+ドラッグ。|[Milanote](https://help.milanote.com/en/articles/111393-keyboard-shortcuts)・[Miro](https://help.miro.com/hc/en-us/articles/360017731033-Shortcuts-and-hotkeys)・[Obsidian](https://help.obsidian.md/plugins/canvas)|Windowsで共通。|
|B12 整列|複数選択後、ObsidianはAlignから揃え方を選ぶ。Miroは自動レイアウトで整列・分配。|[Obsidian](https://help.obsidian.md/plugins/canvas)・[Miro](https://help.miro.com/hc/en-us/articles/360017730973-Structuring-board-content)|選択後に実行する点は共通。配置の決め方は異なる。|

### 専門編集

|場面|操作|確かめたツールとURL|共通か、割れているか|
|---|---|---|---|
|C1 物語の構成|Scrivenerの自由配置ではカードを並べてからCommit Freeformで順序を確定。Twineは本文のリンクを編集すると空のパッセージが生成・削除され、地図に矢印が出る。|[Scrivener](https://www.literatureandlatte.com/blog/5-tips-for-getting-the-most-out-of-scriveners-corkboard)・[Twine](https://play.twinery.org/reference/en/editing-stories/navigating.html)|カード表現は共通。配列順と分岐の意味は異なる。|
|C2 物語の分岐|Arcweaveは要素や分岐から接続先へドラッグ。articyではノードのピンを接続に使い、ピンに処理も持たせられる。|[Arcweave](https://docs.arcweave.com/project-items/connections)・[articy:draft](https://www.articy.com/en/adx_basics_flow2/)|接続点を使う。Twineの本文リンク方式とは割れる。|
|C3 時間変化|After Effectsでプロパティ横のストップウォッチをオフにすると全キーが消え、現在時点の値が残る。再度オンにしても復元しない。|[After Effects](https://helpx.adobe.com/after-effects/desktop/animate-in-after-effects/animation-keyframes/setting-selecting-deleting-keyframes.html)|単例。Blenderのタイムラインとキー編集は公式マニュアル本文を開けず未確認。|
|C4 絵の道具|File → Shortcut Settingsでツールやブラシサイズなどのカテゴリと項目を選び、Edit shortcutで割り当てる。|[CLIP STUDIO PAINT](https://help.clip-studio.com/en-us/manual_en/720_preferences/Shortcut_Settings.htm)|単例。メニュー以外も割り当て対象。|
|C5 音符の入力|LiveはBで描画に切り替えてドラッグで音符を追加。Cubaseの鉛筆はクリックで設定長、ドラッグで長く描く。FLは左Shift＋左ドラッグで長さを指定し、通常の初期長は最後に触れた音符に従う。|[Live](https://www.ableton.com/en/manual/editing-midi/)・[Cubase](https://www.steinberg.help/r/cubase-pro/15.0/en/cubase_nuendo/topics/midi_editors/midi_editors_note_events_with_draw_tool_drawing_c.html)・[FL Studio](https://www.image-line.com/fl-studio-learning-content/fl-studio-online-manual/html/pianoroll.htm)|描画は共通。連続入力と長さ指定、初期長が割れる。|
|C6 音符の削除|FLは右クリック、消しゴムなら左クリック。Liveの旋律描画モードでは既存音符の上を描くと消える。|[FL Studio](https://www.image-line.com/fl-studio-learning-content/fl-studio-online-manual/html/pianoroll.htm)・[Live](https://www.ableton.com/en/manual/editing-midi/)|割れる。右クリックが常にメニューとは限らない。|

### AI、検索、設定、出力と復帰

|場面|操作|確かめたツールとURL|共通か、割れているか|
|---|---|---|---|
|E1 既存の文章を直す|本文を選択 → Edit with AI → 指示。候補を原文と比較して選択範囲を置換するか、破棄・再試行する。|[Notion](https://www.notion.com/help/guides/notion-ai-for-docs)・[同社の設計解説](https://www.notion.com/blog/the-design-thinking-behind-notion-ai)|選択から始める点はE2の分類と共通。結果は本文に反映する候補。|
|E2 付箋を作る・分類する|Create with AI → Formats → Sticky notesから文章を指示するか画像を渡す。結果はボード上の付箋。既存の付箋群は選択 → Miro AI → Cluster。|[Miro](https://help.miro.com/hc/en-us/articles/28781881506834-Miro-AI-with-Sticky-notes)|新規生成と選択物の整理で入口が分かれる。|
|E3 図を作る|Actions → Make templates and diagramsで例か自前の指示を選びMake。FigJam上にボードや図を生成。指示を変えて再生成できる。|[FigJam](https://help.figma.com/hc/en-us/articles/18706554628119-Make-boards-and-diagrams-with-FigJam-AI)|E2と同じく空間上に生成。再生成時に旧案を残すかは未確認。|
|E4 作品内検索とコマンド|Twineは文字入力中以外にPで名前・本文を探し、確定するとカードを中央に選択表示。Miroは通常ボードのEdit → Commandsで道具名を探して起動。|[Twine](https://play.twinery.org/reference/en/editing-stories/navigating.html)・[Miro](https://help.miro.com/hc/en-us/articles/10389262146706-Command-palette)|候補から選ぶ点は共通。移動と実行で結果が違う。|
|E5 設定とキー|CLIP STUDIO PAINTはFileからキー割り当て。LiveはDisplay & Inputで描画時の音高固定を変更。FLはOptions → File settingsでバックアップを設定。|[CLIP STUDIO PAINT](https://help.clip-studio.com/en-us/manual_en/720_preferences/Shortcut_Settings.htm)・[Live](https://www.ableton.com/en/manual/editing-midi/)・[FL Studio](https://www.image-line.com/fl-studio-learning/fl-studio-online-manual/html/envsettings_files.htm)|設定の分類と入口は割れる。|
|E6 書き出し|ResolveはFile → Quick Exportから定番の出力、Deliverで詳細を調整しプリセット保存。Obsidianデスクトップ版はコマンドパレットからPNG出力し、表示範囲だけにもできる。|[DaVinci Resolve](https://www.blackmagicdesign.com/products/davinciresolve/edit)・[Obsidian](https://help.obsidian.md/plugins/canvas)|出力の入口も指定内容も異なる。|
|E7 素材の参照切れ|Liveは探索フォルダーを指定して自動検索、または手動で再指定。After Effectsは移送前にCollect Filesで作品と素材を集める。|[Live](https://help.ableton.com/hc/en-us/articles/360000346779-How-to-find-and-replace-missing-media-files)・[After Effects](https://helpx.adobe.com/after-effects/desktop/work-with-projects/after-effects-projects/projects.html)|事後復旧と事前予防。自動検索は単例。|

**資料の限界**　Blender公式の検索・キー編集・タイムライン、ResolveのトレーニングPDF、articy旧版ヘルプ、Cubaseの操作マニュアルPDFは本文未確認。後三者は表に挙げた公式Web解説で確認できた範囲だけを使った。研究ではDoshi・Hauserの出版社版に代えて著者公開のプレプリントを参照した。

## 3. 使える規則

提案。各行を同じ作品のコピーで試し、開始時と終了時の選択、保存先、操作履歴を照合する。根拠欄のRは研究・指針、ほかは作法の行を指す。「仮説」は元資料だけでは優劣を決められない案。機能がない場合は対象外と記録する。

|番号・点検対象|根拠|合格の見分け方|例外|
|---|---|---|---|
|01 日常操作の改修|R1|同じ開始位置から同じ結果まで旧案と新案を書き出し、追加の打鍵・持ち替え・待ちがない。|損失防止の手順は対象と防げる損失を記録して別評価。|
|02 新規作品|R7・A1|保存先を読め、変更しない場合は参照画面を開かず作成できる。変更時は参照結果が欄に戻る。|初回に書き込み可能な場所がなければ選択を求める。|
|03 再開（仮説）|R5・A2|同名の作品を別の場所に置き、開く前に場所かプレビューで選び分けられる。|履歴を無効にした場合。|
|04 別名とコピー|A4|別名保存後とコピー保存後に追記して保存し、前者は新しい方、後者は元の方だけに追記が残る。|形式変換だけの書き出しは別に試す。|
|05 自動保存の復旧|A3・R11|退避版を開いて内容を照合するまで最後の手動保存版が残る。|履歴期限を過ぎた版は対象外。|
|06 余白のドラッグ|B1・B2|選択中は囲み、移動操作中は表示だけが動く。どちらもカード座標が変わらない。|ペン描画や時間範囲の指定中。|
|07 拡大の作法|B3・R5|採用したホイール操作が操作一覧と一致し、拡大しても選択が外れない。|タッチとトラックパッドは別に試す。|
|08 離れた対象の選択|B4|離れたカードをShiftで追加でき、中間のカードは選ばれない。|順序付き一覧の範囲選択。|
|09 新しいカード（仮説）|B5・R4|作成直後にそのまま文字を打つと新しいカードに入る。|既存ファイルを貼る場合。|
|10 枠と長文|B6・B7|本文枠を狭めても全文を読め、元の幅に戻すと手動改行だけが残る。|自動幅の見出し、固定寸法で組む字幕。|
|11 つかめる端|R2・B9|通常倍率と縮小時に端点を狙い、線全体や背後のカードを動かさず付け替えられる。|端点が完全に重なる場合は拡大後に試す。|
|12 接続の取消（仮説）|R4・B8〜B10|新規線を余白に落として取消後は新しい物が残らず、付け替えを取り消すと元の相手に戻る。|意図的に確定した自由線は履歴から戻す。|
|13 複製と整列|B11・B12|Altドラッグ後も原物が残り、複製だけを選んで整列しても原物の位置が変わらない。|専門エディターでAltが別の道具に割り当て済みの場合。|
|14 物語と謎の依存関係|R14・C1・C2|Theotaleで場面、Theopuzzleで手がかりを移動し、順序や接続先が変わる操作と配置だけの操作を実行前に区別できる。|順番を持たない自由メモ。|
|15 キーの全削除|R11・C3|Theorendererで複数時点のキーを消す前に対象範囲が分かり、取消で時刻と値が復元する。|キーのない項目。|
|16 音符の編集|C5・C6|Theorenoneで現在の道具を識別でき、描画・選択・消去の各モードで同じ位置を操作して表示どおりの結果になる。|録音入力は別に試す。|
|17 中断と再開（仮説）|R9・R10|別ツールを使い戻ったとき、元の表示範囲・選択・編集位置を再探索せず作業を続けられる。|再生継続中の時刻や外部で削除された対象。|
|18 検索先|R8・E4|作品名と命令名に同じ語を含め、確定前に移動か実行かを識別できる。|検索対象が単一で見出しに明示されている場合は候補別の表示不要。|
|19 キー割り当て（仮説）|C4・E4・E5|変更後に操作一覧と実際のキーが一致し、本文入力中に単文字の命令が発火しない。|入力欄専用の編集命令。|
|20 書き出し|R6・E6|既定の出力先と範囲を確かめて詳細を開かず実行でき、詳細から戻っても設定が残る。|初回に必須の形式が未指定の場合。|
|21 長い処理|R12|開始直後に受理が分かり、総量不明時は架空の割合を出さず、終了時に成功と失敗を区別できる。|即座に結果が表示される処理。|
|22 取消と確認|R11|通常のカード削除は確認なしで戻せる。復元不能な原本削除は対象と失う内容を示し、中止すれば原本が残る。|ごみ箱に移すだけなら復元方法に応じて判定。|
|23 ボタン名|R17|初見の人がラベルと対象を見て、押すと何が変わるかを押す前に言い当てる。|閉じるだけの通知では対象名を省ける。|
|24 空の一覧|R18|未作成なら作成へ、検索結果なしなら条件解除へ進める。読み込み失敗を空の一覧として表示しない。|意図的な白紙キャンバス。|
|25 素材の復旧|R19・E7|素材を移したコピーを開き、不明な素材を特定し、場所を直して再読込できる。失敗中も編集内容が残る。|原本自体が失われた場合は復旧不能な対象を示す。|
|26 AIの置き場所|R15・E1〜E3|選択箇所の修正か新規生成かを実行前に識別でき、候補を破棄しても元の内容が残る。|読み取りのみの質問は変更候補不要。|
|27 発案の順番（仮説）|R13・R16|AI案を表示せず自案を残せ、後から案を呼び出しても自案と並べて比較できる。|本人が最初から発案を依頼した場合は先に自案を求めない。|
|28 一括操作（仮説）|R10・R15・R19|Theoreateで複数作品を指定し、一部を失敗させる。成功先と失敗先が分かり、再試行で成功済みの結果が重複しない。|全体を巻き戻す処理なら全対象が元に戻ったことを確認する。|
