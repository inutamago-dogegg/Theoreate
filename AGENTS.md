# Theoreate / Theocore

一つの指示で複数のセオツールをまとめて動かすハブがTheoreate。全ツールが使う共通の仕様とライブラリがTheocore。どちらもこのリポジトリで扱う。Theocoreのコードは [crates/theocore](crates/theocore/README.md) にあり、導入状況と残りの確認は [Theocore-Build.md](docs/Theocore-Build.md)。Theoreate(ハブ)は設計とモックだけ。

このリポジトリは公開されている。パソコンの場所、メールアドレスなどの個人の情報、他人の作品の記録や分析を入れない([公開リポジトリの決まり](.claude/skills/theo-workflow/SKILL.md))。変更のたびに、同じプルリクエストでREADMEと文書も今の状態に合わせる。

## 読む順番

Theocoreは [七つの部品と分担](docs/Theocore.md) から読み、[使い方と形式](crates/theocore/README.md)、[導入状況](docs/Theocore-Build.md) を確認する。以下は判断の記録。

開発の順番は [Series-Plan.md](docs/Series-Plan.md)。TheopuzzleとTheorendererが動くまで、このリポジトリの設計は増やさない。

1. [Theoreate-Requirements.md](docs/Theoreate-Requirements.md)　D01〜D30(確定)
2. [Theocore.md](docs/Theocore.md)、[Theocore-Review.md](docs/Theocore-Review.md)　D55〜D69(確定)。D70は置き換え済み。Theocoreと各ツールの分担
3. [Theocore-Readiness.md](docs/Theocore-Readiness.md)、[Theocore-UX.md](docs/Theocore-UX.md)　D71〜D82(確定)
4. [Theoreate-Architecture.md](docs/Theoreate-Architecture.md)　D31〜D45(提案)、D46(保留)
5. [Theoreate-Core.md](docs/Theoreate-Core.md)　D47〜D54(仮採用)

## 進め方

- 開発の手順は [requirements-first](.claude/skills/requirements-first/SKILL.md)、判断の記録やCodexへの依頼などの共通の決まりは [theo-workflow](.claude/skills/theo-workflow/SKILL.md) に従う。作業の前に両方を読む。
- 作れる物や作る体験が変わる判断は、どぐえぐさんが決める。未決のものは文書に「提案」として書きため、まとめて聞く。ボタンの場所、手順、文言などの細部は担当が決める。
- 決定は該当する文書に反映し、D番号を維持する。確定と提案を区別する。
- 要件、設計、調査の文書は `docs/`、操作モックは `mocks/` に置く。
- 文書と画面の文言は日本語で書く。ハブのTheoreateはWindows専用(D06)。TheocoreはWindows、Mac、Linuxで動かす。

## 守ること

- 特定のツール名による分岐をTheocoreとTheoreate Coreに入れない。
- 各ツールは、ハブがなくても単独で動く。
- 専門データの読み書きは所有するツールに任せる。
