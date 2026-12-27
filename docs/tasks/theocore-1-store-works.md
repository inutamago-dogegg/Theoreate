# 依頼1　Theocoreの store と works

目的と約束は [Theocore-Build.md](../Theocore-Build.md)。先に全部読む。

## 作るもの

`crates/theocore/`(Rust 2024、feature `store`、`works`)と、このリポジトリの最小のワークスペース、`.github/workflows/test.yml`(WindowsとUbuntu。Rustに関わるファイルが変わったときだけ)。

出発点は、Theopuzzleの `crates/core/src/storage.rs`、`storage/failures.rs`、`app/src/library.rs`、`app/src/recycle.rs`、`app/src/main.rs` の設定と一覧の部分。Theorendererの `crates/app/src/ui/creation.rs`、`crates/core/src/storage/{guard,writer}.rs` も読み、判定が違う所は、壊さない側と使う人に親切な側にそろえる。名前を黙って書き換えず、使えないことと候補を返す。

1. **store**
   - 作業フォルダ名、扱う名前の判定、比較に使わない名前(視点など)を、ツールが渡す。
   - 名前と中身の組の保存、読み込み、`previous.json`、`commit.json` からの続行、壊れた側を残しての復元、外の変更の検知、書き込み用のスレッドと結果の受け取り。
   - 文字のファイルに加え、照合値を名前にする大きなファイルを一度だけ置く関数。使われていない物は、履歴と直前の版を確かめるまで消さない。
   - 一つのファイルを安全に入れ替える関数(Theorenone、Theorendererでも使う)。期待する中身と違えば上書きしない。
   - 三者の突き合わせのうち、作品の意味を知らずにできる部分。
2. **works**
   - 名前と保存先の確かめ、候補の名前、最近の作品、複製、ごみ箱と復元、壊れた設定の退避。
   - 時間のかかるごみ箱の処理は別スレッドで行い、終わりを受け取れる。
3. **配り方**
   - `ORIGIN.json` と、それを確かめる試験。改行の違いで失敗しないこと。
   - 写しを作る、更新する小さな道具 `tools/theocore-copy`(引数は写し先のリポジトリ)。写し先の変更が正本にないときは、消さずに止まる。

## 確かめること

- 保存の各段階で強制終了した試験を、別プロセスで行う(Theopuzzleの failures.rs と同じ方式)。
- 空き容量不足、読み取り専用、同じ作品を二つ開く、リンク、外の変更、未知のファイル、新しい形式の版、日本語と長い名前。
- Theopuzzleの作業用の写しで `storage.rs` と `library.rs` を theocore に差し替え、元の試験を書き換えずに通す。差分を `theopuzzle-store.patch` として残す。Theopuzzleのリポジトリにはpushしない。
- 1,000枚の作品で、一枚を直したときの保存時間を差し替えの前後で測る。

## 変えてはいけないもの

Theopuzzleのファイルの形とバイト列。本人が普段使うフォルダ。使い勝手の判断が必要になったら、決めずに選択肢を報告する。

## 報告

変えたファイル、公開した関数の一覧、試験の結果、測った値、確かめていないことを短く。
