use super::{Failure, State};

/// 起きたこと、次の行動、残った分の案内。
#[derive(Debug, PartialEq, Eq)]
pub struct Words {
    pub what: String,
    pub next: String,
    pub kept: Option<String>,
}

fn words(what: &str, next: &str, kept: bool) -> Words {
    Words {
        what: what.into(),
        next: next.into(),
        kept: kept.then(|| "届いた分は残っています。".into()),
    }
}

impl State {
    /// 今していることを短く伝える。
    pub fn words(&self) -> String {
        match self {
            Self::Connecting => "接続しています。",
            Self::Accepted => "依頼を受け取りました。",
            Self::Thinking => "考えています。",
            Self::Searching => "出典を探しています。",
            Self::Opening(host) => return format!("{host}を開いています。"),
            Self::Writing => "返事を書いています。",
            Self::Waiting => "まとまった返事を受け取るところです。",
        }
        .into()
    }
}

impl Failure {
    /// 戻る時刻には、本人の地域に合わせた表示を渡す。
    pub fn words(&self, kept: bool, returns: Option<&str>) -> Words {
        let retry = "もう一度頼んでください。";
        let (what, next) = match self {
            Self::Missing => (
                "Codexが見つかりません。",
                "Codexをインストールしてください。",
            ),
            Self::Outdated => ("Codexの版が古くて使えません。", "Codexを更新してください。"),
            Self::Login => ("ログインが必要です。", "Codexにログインしてください。"),
            Self::Limit(_) => {
                let next = returns.map_or_else(
                    || "再び使えるまで待ってください。".into(),
                    |t| format!("{t}以降にもう一度頼んでください。"),
                );
                return words("利用上限に達しました。", &next, kept);
            }
            Self::Offline => (
                "接続できませんでした。",
                "インターネットの接続を確認してください。",
            ),
            Self::Timeout => (
                "返事が制限時間に間に合いませんでした。",
                "依頼を分けてみてください。",
            ),
            Self::Interrupted => ("返事が途中で途切れました。", retry),
            Self::InvalidReply => ("指定した形の返事を受け取れませんでした。", retry),
            Self::Isolation => (
                "ほかの道具を外せませんでした。",
                "Codexの道具の設定を確認してください。",
            ),
            Self::Storage => (
                "返事を保存できませんでした。",
                "保存先と空き容量を確認してください。",
            ),
            Self::Busy => (
                "使用中です。",
                "今の依頼が終わってからもう一度頼んでください。",
            ),
            Self::Settings => (
                "今の設定では使えません。",
                "Codexの設定を確認してください。",
            ),
        };
        words(what, next, kept)
    }
}

/// 取りやめたときの案内。
pub fn cancelled_words(kept: bool) -> Words {
    words(
        "依頼を取りやめました。",
        "必要ならもう一度頼んでください。",
        kept,
    )
}

/// 保存できなくなったときの案内。
pub fn not_kept_words() -> Words {
    words(
        "返事を保存できません。",
        "必要な部分をコピーしてください。",
        false,
    )
}
