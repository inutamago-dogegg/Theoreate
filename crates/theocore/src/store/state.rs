use super::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::VecDeque,
    fmt::Write as _,
    time::{SystemTime, UNIX_EPOCH},
};

const RECENT: usize = 16;
const LIMIT: usize = 256 * 1024;
const AGE: u64 = 30 * 86_400_000;

pub(super) fn hex(bytes: impl IntoIterator<Item = u8>) -> String {
    let mut out = String::with_capacity(64);
    for byte in bytes {
        write!(out, "{byte:02x}").unwrap();
    }
    out
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn mark(hashes: &Files) -> String {
    let mut hash = Sha256::new();
    for (name, digest) in hashes {
        hash.update(digest);
        hash.update(b" ");
        hash.update(name);
        hash.update(b"\n");
    }
    format!("1:{}", hex(hash.finalize()))
}

/// 比較対象の原文から版の印を作る。
pub fn stamp(layout: Layout, raw: &Files) -> String {
    let hashes = raw
        .iter()
        .filter(|(k, _)| !(layout.ephemeral)(k))
        .map(|(k, v)| (k.clone(), hex(Sha256::digest(v))))
        .collect();
    mark(&hashes)
}

fn apply(hashes: &mut Files, layout: Layout, patch: &Patch) {
    for (k, v) in patch {
        if (layout.ephemeral)(k) {
            continue;
        }
        if let Some(text) = v {
            hashes.insert(k.clone(), hex(Sha256::digest(text)));
        } else {
            hashes.remove(k);
        }
    }
}

#[derive(Default)]
pub(super) struct Stamps {
    hashes: Files,
    recent: VecDeque<(String, Files)>,
}

impl Stamps {
    pub(super) fn update(&mut self, layout: Layout, patch: &Patch) {
        if patch.keys().all(|k| (layout.ephemeral)(k)) {
            return;
        }
        if self.recent.len() == RECENT {
            self.recent.pop_front();
        }
        self.recent
            .push_back((mark(&self.hashes), self.hashes.clone()));
        apply(&mut self.hashes, layout, patch);
    }

    pub(super) fn adopt(&mut self, layout: Layout, old: &Files, raw: &Files) {
        let mut patch = Patch::new();
        for (k, v) in raw {
            if old.get(k) != Some(v) {
                patch.insert(k.clone(), Some(v.clone()));
            }
        }
        for k in old.keys() {
            if !raw.contains_key(k) {
                patch.insert(k.clone(), None);
            }
        }
        self.update(layout, &patch);
    }

    pub(super) fn stale(&self, seen: &str, disk: &Files) -> Error {
        let base = if seen == mark(&self.hashes) {
            Some(&self.hashes)
        } else {
            self.recent.iter().find(|(s, _)| s == seen).map(|(_, h)| h)
        };
        let changed = base.map(|old| {
            old.keys()
                .chain(disk.keys())
                .filter(|k| old.get(*k) != disk.get(*k))
                .cloned()
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect()
        });
        Error::Stale {
            current: mark(disk),
            changed,
        }
    }
}

/// 案の記録を読み取れたか。時点との照合は履歴側で行う。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BranchStatus {
    Unknown,
    Recorded,
    Newer,
}

/// 確定時の印とツールが返した原文。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Confirmation {
    pub stamp: String,
    pub result: String,
}

/// 番号を問い合わせた結果。
#[derive(Debug, PartialEq, Eq)]
pub enum RequestStatus {
    Confirmed(Confirmation),
    NotConfirmed,
    Unknown,
}

#[derive(Serialize, Deserialize)]
struct Record {
    id: String,
    time: u64,
    body: String,
    stamp: String,
    result: String,
    #[serde(flatten)]
    extra: BTreeMap<String, Value>,
}

impl Record {
    fn confirmation(&self) -> Confirmation {
        Confirmation {
            stamp: self.stamp.clone(),
            result: self.result.clone(),
        }
    }
}

/// 履歴が作品と同時に保存する案と視点。
#[derive(Serialize, Deserialize)]
pub(crate) struct State {
    format: u64,
    pub(crate) branch: Option<String>,
    pub(crate) views: BTreeMap<String, Files>,
    requests: Vec<Record>,
    #[serde(skip_serializing_if = "Option::is_none")]
    forgotten: Option<u64>,
    #[serde(flatten)]
    extra: BTreeMap<String, Value>,
}

impl State {
    pub(super) fn empty() -> Self {
        Self {
            format: 1,
            branch: None,
            views: BTreeMap::new(),
            requests: Vec::new(),
            forgotten: None,
            extra: BTreeMap::new(),
        }
    }

    /// 記録がなかった所から始める。失われた番号を「確定していない」と答えないよう、今より前は分からないとする。
    fn fresh() -> Self {
        Self {
            forgotten: Some(now()),
            ..Self::empty()
        }
    }

    fn find(&self, id: &str) -> Option<&Record> {
        self.requests.iter().find(|r| r.id == id)
    }

    fn status(&self, id: &str, time: Option<u64>) -> RequestStatus {
        if let Some(r) = self.find(id) {
            RequestStatus::Confirmed(r.confirmation())
        } else if self.forgotten.is_some_and(|t| time.is_none_or(|v| v <= t)) {
            RequestStatus::Unknown
        } else {
            RequestStatus::NotConfirmed
        }
    }

    fn append(&mut self, record: Record, now: u64) -> Result<()> {
        let size = |r: &Record| serde_json::to_vec(r).unwrap().len() + 1;
        if size(&record) + 1 > LIMIT {
            return Err(Error::RequestTooLarge);
        }
        let time = record.time;
        self.requests.push(record);
        self.requests.sort_by_key(|r| r.time);
        let mut bytes = 1;
        let mut keep = 0;
        for r in self.requests.iter().rev().take(256) {
            bytes += size(r);
            if bytes > LIMIT || now.saturating_sub(r.time) > AGE {
                break;
            }
            keep += 1;
        }
        let discard = self.requests.len() - keep;
        if discard > 0 {
            let last = self.requests[discard - 1].time;
            // 同時刻では後から追加した記録が最後に並ぶ。
            if last >= time && self.requests.get(discard).is_none_or(|r| r.time > time) {
                return Err(Error::RequestExpired);
            }
            self.forgotten = Some(self.forgotten.unwrap_or(0).max(last));
            self.requests.drain(..discard);
        }
        Ok(())
    }
}

impl Store {
    /// 手元で採用している原文の印を返す。
    pub fn stamp(&self) -> String {
        mark(&self.stamps.hashes)
    }

    /// 開いたときに案を読み取れたかを返す。
    pub fn branch_status(&self) -> BranchStatus {
        self.branch
    }

    /// 作品のロック中に案と視点を読み出す。
    pub(crate) fn read_state(&self) -> Result<Option<State>> {
        let name = self.internal("state.json");
        let path = self.path(&name)?;
        let bytes = match fs::read(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            r => r.at(&path)?,
        };
        let value: Value =
            serde_json::from_slice(&bytes).map_err(|_| Error::Corrupt(name.clone()))?;
        match value.get("format").and_then(Value::as_u64) {
            Some(1) => serde_json::from_value(value)
                .map(Some)
                .map_err(|_| Error::Corrupt(name)),
            Some(2..) => Err(Error::Newer(name)),
            _ => Err(Error::Corrupt(name)),
        }
    }

    fn history_unknown(&self) -> bool {
        #[cfg(feature = "history")]
        {
            self.history.is_some() && self.branch == BranchStatus::Unknown
        }
        #[cfg(not(feature = "history"))]
        {
            false
        }
    }

    fn has_branch(&self, state: &State) -> bool {
        state.branch.as_deref().is_some_and(|b| !b.is_empty())
            && self
                .path(&self.internal("history"))
                .is_ok_and(|p| p.is_dir())
    }

    pub(super) fn inspect_state(&mut self) {
        match self.read_state() {
            Ok(Some(state)) if self.has_branch(&state) => self.branch = BranchStatus::Recorded,
            Err(Error::Newer(_)) => self.branch = BranchStatus::Newer,
            Err(Error::Corrupt(_)) => {
                if let Err(e) = self.quarantine() {
                    self.warning = Some(e);
                }
            }
            Err(e) => self.warning = Some(e),
            _ => (),
        }
    }

    fn quarantine(&self) -> Result<()> {
        let path = self.path(&self.internal("state.json"))?;
        let mut index = 1u64;
        loop {
            let dest = path.with_file_name(format!("damaged-state-{index}.json"));
            if local(&dest)?.is_none() {
                fs::rename(&path, &dest).at(&path)?;
                #[cfg(unix)]
                sync::directory(path.parent().unwrap()).at(&path)?;
                return Ok(());
            }
            index += 1;
        }
    }

    pub(super) fn check_state_version(&self) -> Result<()> {
        match self.read_state() {
            Ok(_) | Err(Error::Corrupt(_)) => Ok(()),
            Err(e) => Err(e),
        }
    }

    /// 復旧を済ませて番号を調べる。時刻は Unix ミリ秒。
    pub fn request_status(&mut self, id: &str, time: Option<u64>) -> Result<RequestStatus> {
        self.run(|s| {
            let _lock = s.resume()?;
            match s.read_state() {
                Ok(Some(state)) => {
                    let status = state.status(id, time);
                    if status == RequestStatus::NotConfirmed
                        && state.branch.is_some()
                        && (!s.has_branch(&state) || s.history_unknown())
                    {
                        return Ok(RequestStatus::Unknown);
                    }
                    Ok(status)
                }
                Ok(None) | Err(Error::Newer(_) | Error::Corrupt(_)) => Ok(RequestStatus::Unknown),
                Err(e) => Err(e),
            }
        })
    }

    // 別の書き手による追加も検出する。原文が同じなら照合値を再利用する。
    pub(super) fn disk_hashes(&self) -> Result<Files> {
        let mut hashes = self.stamps.hashes.clone();
        let mut names: BTreeSet<_> = hashes.keys().cloned().collect();
        for dir in ["", self.layout.workspace]
            .into_iter()
            .chain(self.layout.dirs.iter().copied())
        {
            let path = if dir.is_empty() {
                self.root.clone()
            } else {
                self.path(dir)?
            };
            for entry in fs::read_dir(&path).at(&path)? {
                let entry = entry.at(&path)?;
                let Ok(file) = entry.file_name().into_string() else {
                    continue;
                };
                let name = if dir.is_empty() {
                    file
                } else {
                    format!("{dir}/{file}")
                };
                if !entry.file_type().at(&path)?.is_dir()
                    && self.name(&name).is_ok()
                    && !(self.layout.ephemeral)(&name)
                {
                    names.insert(name);
                }
            }
        }
        for k in names {
            let disk = self.read(&k)?;
            if disk.as_ref() != self.raw.get(&k) {
                if let Some(v) = disk {
                    hashes.insert(k, hex(Sha256::digest(v)));
                } else {
                    hashes.remove(&k);
                }
            }
        }
        Ok(hashes)
    }

    /// 案と視点を含む記録を、作品と同じ確定に加える。
    pub(crate) fn stage_state(&self, patch: &mut Patch, state: &State) -> Result<()> {
        let name = self.internal("state.json");
        let path = self.path(&name)?;
        if !self.raw.is_empty() && patch.keys().any(|k| !(self.layout.ephemeral)(k)) {
            let prev = self.previous_name();
            self.path(&prev)?;
            let mut files = self.raw.clone();
            files.insert(
                name.clone(),
                optional(&path)?.unwrap_or_else(|| json(&State::fresh())),
            );
            patch.insert(prev, Some(json(&files)));
        }
        patch.insert(name, Some(serde_json::to_string(state).unwrap()));
        Ok(())
    }

    /// 見ていた版に対して番号付きの依頼を確定する。時刻は Unix ミリ秒。
    pub fn commit_request(
        &mut self,
        seen: &str,
        id: &str,
        body: &str,
        time: Option<u64>,
        next: Files,
        result: String,
    ) -> Result<Confirmation> {
        self.run(|s| {
            let _lock = s.resume()?;
            let mut state = s.read_state()?.unwrap_or_else(State::fresh);
            if let Some(r) = state.find(id) {
                return if r.body == body {
                    Ok(r.confirmation())
                } else {
                    Err(Error::RequestMismatch)
                };
            }
            let mut hashes = s.disk_hashes()?;
            if seen != mark(&hashes) || hashes != s.stamps.hashes {
                return Err(s.stamps.stale(seen, &hashes));
            }
            let mut patch = s.changes(&next)?;
            s.check_disk(&patch)?;
            apply(&mut hashes, s.layout, &patch);
            let now = now();
            let record = Record {
                id: id.into(),
                time: time.unwrap_or(now),
                body: body.into(),
                stamp: mark(&hashes),
                result,
                extra: BTreeMap::new(),
            };
            let reply = record.confirmation();
            state.append(record, now)?;
            s.stage_state(&mut patch, &state)?;
            s.commit_patch(patch, next)?;
            Ok(reply)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(time: u64, result: String) -> Record {
        Record {
            id: time.to_string(),
            body: String::new(),
            time,
            stamp: String::new(),
            result,
            extra: BTreeMap::new(),
        }
    }

    #[test]
    fn retention_and_lookup() {
        let mut state = State::empty();
        assert_eq!(state.status("?", None), RequestStatus::NotConfirmed);
        state.append(record(1, String::new()), 1).unwrap();
        state.append(record(2, String::new()), AGE + 1).unwrap();
        assert_eq!(state.requests.len(), 2);
        state
            .append(record(AGE + 2, String::new()), AGE + 2)
            .unwrap();
        assert_eq!(state.forgotten, Some(1));
        assert_eq!(state.status("1", None), RequestStatus::Unknown);
        assert_eq!(state.status("1", Some(1)), RequestStatus::Unknown);
        assert_eq!(state.status("?", Some(2)), RequestStatus::NotConfirmed);
        assert!(matches!(
            state.status("2", None),
            RequestStatus::Confirmed(_)
        ));
        let mut state = State::empty();
        for t in 0..257 {
            state.append(record(t, String::new()), t).unwrap();
        }
        assert_eq!(state.requests.len(), 256);
        assert_eq!(state.forgotten, Some(0));
        for t in [257, 258] {
            state.append(record(t, "\n".repeat(LIMIT / 4)), t).unwrap();
        }
        assert_eq!(state.requests.len(), 1);
        assert_eq!(state.forgotten, Some(257));
        assert!(serde_json::to_vec(&state.requests).unwrap().len() <= LIMIT);
    }

    #[test]
    fn stamp_format() {
        use super::super::failures::support::L;
        let raw = Files::from([
            ("project.json".into(), "abc".into()),
            (format!("{}/view.json", L.workspace), "除外".into()),
        ]);
        let line =
            b"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad project.json\n";
        assert_eq!(stamp(L, &raw), format!("1:{}", hex(Sha256::digest(line))));
    }
}
