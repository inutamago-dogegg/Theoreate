# 作品の保存と管理（依頼1・完了）

保存と作品一覧を共通化した。store は中断した保存の続行と外部変更の検出、works は名前と保存先の検査、複製、ごみ箱と復元を扱う。既存作品の形式とバイト列を保つことが移行の条件。

[使い方と約束](../../crates/theocore/README.md)・[store.rs](../../crates/theocore/src/store.rs)・[store/transaction.rs](../../crates/theocore/src/store/transaction.rs)・[works.rs](../../crates/theocore/src/works.rs)
