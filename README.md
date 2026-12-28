# Theoreate / Theocore

**Theoreate** は、一つの指示で複数のTheoツールをまとめて動かし、結果を一か所で確かめるためのハブです。**Theocore** は、全ツールが使う共通の部品です。どちらもこのリポジトリで扱います。

*Design documents for Theoreate, a hub that runs the Theo creative tools together, and Theocore, their shared library. Documents are in Japanese.*

## 今の状態

- **Theoreate(ハブ)**　要件と設計だけです。製品のアプリと配布版は、まだありません。つなぐツールが二つ動いてから作り始めます
- **Theocore(共通の部品)**　作品の保存、作品の一覧、履歴、CLIとMCPからの操作、資料の棚、AIへの依頼、操作の一覧とキー設定を、[Rustの部品](crates/theocore/README.md)として作っています。操作の一覧では、ツールごとに名前を変えても共通の名前で探せます。棚では、資料を増やさずに感想や囲みを直せます。GIFとMOVの原文も扱えます。連番の画像は一件として、順番と各枚の時間を保って写せます。TheopuzzleとTheorenoneには全部、Theorendererには履歴と外からの操作を除く全部が入っています

順番は [シリーズの開発計画](docs/Series-Plan.md) にあります。

## Theoシリーズ

作る人が、自分で心から面白いと思えるものを、一人で考えるより先まで作れるようにするための道具です。どれも単独で動きます。

| 道具 | 作るもの | 今 |
|---|---|---|
| [Theorenone](https://github.com/inutamago-dogegg/Theorenone) | 音楽 | 配布版あり |
| Theopuzzle | 謎、ひらめき | 非公開で開発中 |
| [Theorenderer](https://github.com/inutamago-dogegg/theorenderer) | 映像と絵 | 初期の配布版あり |
| [Theotale](https://github.com/inutamago-dogegg/theotale) | 物語と世界設定 | 設計とモック |
| [Theoreate / Theocore](https://github.com/inutamago-dogegg/theoreate) | 全部をまとめて動かすハブと、共通の部品 | 共通の部品を3つのツールに導入。ハブは設計とモックだけ |

## 使い方

ここから直接使うアプリはありません。音楽は [Theorenone](https://github.com/inutamago-dogegg/Theorenone)、絵は [Theorenderer](https://github.com/inutamago-dogegg/theorenderer) を使ってください。

[mocks/Theocore-UI.html](mocks/Theocore-UI.html) をダウンロードしてブラウザーで開くと、共通の画面の案を触れます。

## 開発

部品を直したら、Rustで `cargo test -p theocore --all-features` を動かします。プルリクエストでは、GitHubがLinux、Windows、Macで試験します。各ツールは部品の写しを持つので、直しはここの `crates/theocore/` に入れ、`tools/theocore-copy` で写し直します。

文書を変えたら、Node.jsで `node tools/check-docs.mjs` を動かし、リンク切れなどを確かめます。各リポジトリの `.claude/skills/` と `tools/check-docs.mjs` は、ここにあるものが元です。

## 文書

- [シリーズの開発計画](docs/Series-Plan.md)、[変更の記録](CHANGELOG.md)
- Theoreate　[要件](docs/Theoreate-Requirements.md)、[設計](docs/Theoreate-Architecture.md)、[中核の設計](docs/Theoreate-Core.md)
- Theocore　[部品の説明](crates/theocore/README.md)、[作る計画](docs/Theocore-Build.md)、[仕様](docs/Theocore.md)、[各ツールとの分担](docs/Theocore-Review.md)、[準備の状況](docs/Theocore-Readiness.md)、[共通の操作](docs/Theocore-UX.md)
- 画面の研究　[UIの研究と定番の調査](docs/UI-Research.md)、`docs/ui-audit/` の各ツールの点検

不具合の報告と要望は [Issues](https://github.com/inutamago-dogegg/theoreate/issues) へどうぞ。プルリクエストは受け付けていません。詳しくは [参加について](CONTRIBUTING.md) と [安全上の問題の知らせ方](SECURITY.md) にあります。

## ライセンス

ソースコード、文書、画像は、**読むために公開しています。オープンソースではありません**。複製、改変、再配布には作者の許可が要ります。全文は [LICENSE](LICENSE) にあります。
