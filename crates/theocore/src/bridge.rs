//! 作品ごとに一つの編集状態を使う外部操作。
mod ipc;
mod protocol;
pub use ipc::{Owner, route};
pub use protocol::cli;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

/// 操作が作品を変えるか。
#[derive(Clone, Copy, Serialize, PartialEq, Eq)]
pub enum Kind {
    Read,
    Change,
}
/// CLI と MCP に共通の操作定義。入力の検証はツールが行う。
#[derive(Clone, Serialize)]
pub struct Operation {
    pub name: String,
    pub description: String,
    pub input: Value,
    pub kind: Kind,
    pub undoable: bool,
    pub destructive: bool,
    /// 所有者が処理を始めてから待つ時間。未指定なら5秒。
    pub timeout: Option<std::time::Duration>,
}
/// 後ろほど慎重。別案は履歴を使えるツールだけが許可する。
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Auto,
    Alternative,
    Diff,
}
/// 一つの操作と専門データ。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Call {
    pub name: String,
    pub input: Value,
}
/// 同じ作品に対する一回の依頼。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    Read {
        call: Call,
    },
    Change {
        base: String,
        request: String,
        mode: Option<Mode>,
        calls: Vec<Call>,
    },
    Status {
        request: String,
    },
}
/// 通信と操作の失敗。位置は一番から数える。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Error {
    Invalid {
        field: String,
    },
    Unknown {
        name: String,
    },
    Stale {
        current: String,
        changed: Vec<String>,
    },
    Reused,
    Missing,
    /// 対象作品をアプリで開く必要がある。
    AppRequired,
    Busy,
    Denied,
    Unsupported,
    Tool {
        code: String,
        message: String,
    },
    Disconnected,
    Timeout,
    /// 変更を開始したが結果は未着。番号で照会できる。
    Pending {
        request: String,
    },
    Failed {
        index: usize,
        reason: Box<Error>,
    },
}
impl Error {
    fn invalid(field: &str) -> Self {
        Self::Invalid {
            field: field.into(),
        }
    }
    fn info(&self) -> (i32, &str) {
        match self {
            Self::Invalid { .. } => (2, "入力を確認してください"),
            Self::Unknown { .. } => (3, "操作がありません"),
            Self::Stale { .. } => (4, "作品が変更されています"),
            Self::Reused => (5, "操作番号が使われています"),
            Self::Missing => (6, "作品がありません"),
            Self::Busy => (7, "使用中です"),
            Self::Denied => (8, "許可されていません"),
            Self::Unsupported => (9, "この反映方法は使えません"),
            Self::Tool { message, .. } => (10, message),
            Self::Disconnected => (11, "接続が切れました"),
            Self::Timeout => (12, "応答がありません"),
            Self::Pending { .. } => (13, "変更の結果を操作番号で確認してください"),
            Self::AppRequired => (14, "アプリで作品を開いてください"),
            Self::Failed { reason, .. } => reason.info(),
        }
    }
}
/// 成功した値または失敗の種類。
pub type Result<T> = std::result::Result<T, Error>;
/// 作品と同じ確定単位で保存する操作記録。Undo で巻き戻さない。
#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Journal(Vec<Entry>);
#[derive(Clone, Serialize, Deserialize)]
struct Entry {
    at: u64,
    id: String,
    hash: [u8; 32],
    result: Value,
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
impl Journal {
    fn get(&self, id: &str) -> Option<&Entry> {
        self.0
            .iter()
            .rev()
            .find(|e| e.id == id && now().saturating_sub(e.at) < 30 * 86400)
    }
    fn record(&self, id: &str, hash: [u8; 32], result: Value) -> Self {
        let at = now();
        let mut entries: Vec<_> = self
            .0
            .iter()
            .rev()
            .filter(|e| at.saturating_sub(e.at) < 30 * 86400)
            .take(1023)
            .cloned()
            .collect();
        entries.reverse();
        entries.push(Entry {
            at,
            id: id.into(),
            hash,
            result,
        });
        Self(entries)
    }
}
/// 開いている作品。未保存版が読めない場合は失敗を返し、保存版に戻さない。
/// 作業用の複製だけを編集し、確定時に番号と結果を作品と同じトランザクションで保存する。
/// 別々に書くと異常終了時に片方だけ残る。結果不明なら再読込まで次の変更を拒むこと。
/// 外部出力は仮置きし、既存ファイルの置換は独立した戻せない操作にする。
pub trait Tool: Sized {
    /// 対象作品を開いているアプリにだけ実行を任せる場合は true。
    const APP_ONLY: bool = false;

    /// 副作用なしで一覧を返す。
    fn operations() -> Vec<Operation>;
    /// 所有権の取得後に作品と記録を復元する。
    fn open(work: &Path) -> Result<Self>;
    /// 現在の設定を読み、案件外への送信などを許さない場合は拒否する。
    fn policy(&self, request: &Request) -> Result<Mode>;
    /// 確定済みの記録を返す。
    fn journal(&self) -> &Journal;
    /// 現在の編集状態を読む。
    fn read(&self, call: &Call) -> Result<Value>;
    /// 版を照合し、統合できない場合は Stale を返す。
    fn check(&self, base: &str) -> Result<()>;
    /// 作品に影響しない作業用の状態。
    type Draft;
    /// 変更の準備を始める。
    fn draft(&self) -> Result<Self::Draft>;
    /// 仮の状態だけに操作を適用する。
    fn stage(&self, draft: &mut Self::Draft, call: &Call) -> Result<()>;
    /// 差分または確定時の結果を作る。未対応なら Unsupported。
    fn preview(&self, draft: &Self::Draft, mode: Mode) -> Result<Value>;
    /// 一度で取り消せる単位で確定する。Diff では記録だけを保存する。
    fn commit(&mut self, draft: Self::Draft, mode: Mode, journal: Journal) -> Result<()>;
    /// 外向けの文を必要に応じて差し替える。
    fn message(error: &Error) -> String {
        error.info().1.into()
    }
}
fn operation<T: Tool>(name: &str) -> Result<Operation> {
    T::operations()
        .into_iter()
        .find(|o| o.name == name)
        .ok_or_else(|| Error::Unknown { name: name.into() })
}
fn number(id: &str) -> Result<()> {
    if id.trim().is_empty() {
        Err(Error::invalid("request"))
    } else {
        Ok(())
    }
}
fn execute<T: Tool>(tool: &mut T, r: &Request) -> Result<Value> {
    let initial = tool.policy(r)?;
    let result = match r {
        Request::Status { request } => {
            number(request)?;
            match tool.journal().get(request) {
                Some(e) => json!({"status":"applied","result":e.result}),
                None => json!({"status":"unknown"}),
            }
        }
        Request::Read { call } => {
            if operation::<T>(&call.name)?.kind != Kind::Read {
                return Err(Error::invalid("base"));
            }
            tool.read(call)?
        }
        Request::Change {
            base,
            request,
            mode,
            calls,
        } => {
            number(request)?;
            if calls.is_empty() {
                return Err(Error::invalid("calls"));
            }
            let hash =
                Sha256::digest(serde_json::to_vec(r).map_err(|_| Error::invalid("input"))?).into();
            if let Some(e) = tool.journal().get(request) {
                if e.hash != hash {
                    return Err(Error::Reused);
                }
                e.result.clone()
            } else {
                tool.check(base)?;
                let mut draft = tool.draft()?;
                for (i, c) in calls.iter().enumerate() {
                    let mut step = || {
                        let op = operation::<T>(&c.name)?;
                        if op.kind != Kind::Change || (calls.len() > 1 && !op.undoable) {
                            return Err(Error::invalid("calls"));
                        }
                        tool.stage(&mut draft, c)
                    };

                    step().map_err(|reason| Error::Failed {
                        index: i + 1,
                        reason: Box::new(reason),
                    })?;
                }
                let chosen = initial.max(mode.unwrap_or(initial)).max(tool.policy(r)?);
                let value = tool.preview(&draft, chosen)?;
                let journal = tool.journal().record(request, hash, value.clone());
                tool.check(base)?;
                if tool.policy(r)? > chosen {
                    return Err(Error::Denied);
                }
                tool.commit(draft, chosen, journal)?;
                value
            }
        }
    };
    tool.policy(r)?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retention() {
        let mut j = Journal::default();
        for i in 0..1025 {
            j.0.push(Entry {
                at: if i == 100 { 0 } else { now() },
                id: i.to_string(),
                hash: [0; 32],
                result: Value::Null,
            });
        }
        let j = j.record("last", [0; 32], Value::Null);
        assert_eq!(j.0.len(), 1024);
        assert!(j.get("0").is_none());
        assert!(j.get("100").is_none());
        assert!(j.get("last").is_some());
    }
}
