//! 作品内の時点の記録、比較と復元。
use super::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};
#[path = "history/disk.rs"]
mod disk;
use disk::*;
#[path = "history/maintenance.rs"]
mod maintenance;
pub use maintenance::discard;
#[cfg(test)]
#[path = "history/tests.rs"]
mod tests;

/// 時点を作った理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    Auto,
    Opened,
    Named,
    BeforeRestore,
    Restored,
    BeforeAi,
    Branch,
    Added,
    #[serde(other)]
    Other,
}

/// 原文を含まない時点の記録。時刻は Unix ミリ秒。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Point {
    pub id: String,
    pub time: u64,
    pub reason: Reason,
    pub branch: String,
    pub parent: Option<String>,
    pub from: Option<String>,
    request: Option<serde_json::Value>,
    files: Files,
}

/// 一覧の一行。壊れた時点も番号で示す。
#[derive(Debug)]
pub struct Entry {
    pub id: String,
    pub label: Option<String>,
    pub point: Result<Point>,
}

/// 開いたときに今の案を選んだ根拠。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Recorded,
    Matching,
    Latest,
    First,
}

/// 自動記録の間隔と現在時刻。いずれもミリ秒。
pub struct Options {
    pub interval: u64,
    pub now: Arc<dyn Fn() -> u64 + Send + Sync>,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            interval: 600_000,
            now: Arc::new(|| {
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as u64
            }),
        }
    }
}

/// 戻した原文と前後の番号。後の記録が遅れた場合も予約した番号を返す。
#[derive(Debug)]
pub struct Restored {
    pub before: String,
    pub after: String,
    pub raw: Files,
}

/// 保存と同じ列で操作する履歴。
#[derive(Clone)]
pub struct History(Arc<Session>);
struct Session {
    root: PathBuf,
    layout: Layout,
    dir: PathBuf,
    options: Options,
    branch: Mutex<Option<String>>,
    pending: Mutex<Option<Point>>,
}

/// 保存とは独立した読み取り用の写し。
pub struct Reader {
    dir: PathBuf,
    layout: Layout,
    disk: Disk,
}

fn order(a: &str, b: &str) -> std::cmp::Ordering {
    serial(a).cmp(&serial(b)).then_with(|| a.cmp(b))
}
fn hashes(layout: Layout, raw: &Files) -> Files {
    raw.iter()
        .filter(|(k, _)| !(layout.ephemeral)(k))
        .map(|(k, v)| (k.clone(), digest(v)))
        .collect()
}

impl Store {
    /// 履歴を接続し、開いた時点を記録する。失敗は take_warning に残す。
    pub fn history(&mut self, options: Options) -> (History, Choice) {
        let h = History(Arc::new(Session {
            root: self.root.clone(),
            layout: self.layout,
            dir: self.root.join(self.internal("history")),
            options,
            branch: Mutex::new(None),
            pending: Mutex::new(None),
        }));
        let mut choice = Choice::First;
        if self.branch != BranchStatus::Newer {
            self.branch = BranchStatus::Unknown;
        }
        let result: Result<()> = (|| {
            let _lock = self.resume()?;
            let mut d = h.load(true)?;
            let state = self.read_state();
            let recorded = state
                .as_ref()
                .ok()
                .and_then(|s| s.as_ref())
                .and_then(|s| s.branch.as_ref());
            let points = &d.catalog.points;
            let current = hashes(self.layout, self.raw());
            let branch =
                if let Some(b) = recorded.filter(|b| points.iter().any(|p| &p.branch == *b)) {
                    choice = Choice::Recorded;
                    Some(b.clone())
                } else if let Some(p) = points.iter().rev().find(|p| p.files == current) {
                    choice = Choice::Matching;
                    Some(p.branch.clone())
                } else if let Some(p) = points.last() {
                    choice = Choice::Latest;
                    Some(p.branch.clone())
                } else {
                    None
                };
            *h.0.branch.lock().unwrap() = branch;
            if choice == Choice::Recorded {
                self.branch = BranchStatus::Recorded;
            }
            d.writable()?;
            put(&h.0.dir, ".gitignore", b"*\n")?;
            if let Some(p) = d.catalog.intent.take()
                && serial(&p.id).is_some()
                && p.files == current
                && Some(&p.branch) == recorded
                && p.reason == Reason::Restored
                && choice == Choice::Recorded
                && !points.iter().any(|q| q.id == p.id)
                && points
                    .iter()
                    .rev()
                    .find(|q| q.branch == p.branch)
                    .is_some_and(|q| Some(&q.id) == p.parent.as_ref())
            {
                *h.0.pending.lock().unwrap() = Some(p);
            }
            if let Err(e) = state {
                self.warning = Some(e);
            }
            h.record(&mut d, self.raw(), Reason::Opened, None)?;
            if let Some(e) = d.warning {
                self.warning = Some(e)
            }
            Ok(())
        })();
        if let Err(e) = result {
            self.warning = Some(e)
        }
        let auto = h.clone();
        self.on_commit(move |raw| auto.capture(raw, Reason::Auto, None).map(|_| ()));
        self.history = Some(h.clone());
        (h, choice)
    }
}

impl History {
    fn load(&self, fresh: bool) -> Result<Disk> {
        let dir = &self.0.dir;
        local(dir.parent().unwrap())?;
        if local(dir)?.is_none() {
            ensure_dir(dir)?
        }
        Disk::scan(dir, fresh)
    }

    fn lock(&self) -> Result<File> {
        Store::empty(&self.0.root, self.0.layout)?.acquire()
    }

    fn check(&self, s: &Store) -> Result<()> {
        if !s
            .history
            .as_ref()
            .is_some_and(|h| Arc::ptr_eq(&self.0, &h.0))
        {
            return Err(Error::Invalid("history".into()));
        }
        Ok(())
    }

    fn capture(&self, raw: &Files, reason: Reason, name: Option<String>) -> Result<String> {
        let _lock = self.lock()?;
        let mut d = self.load(false)?;
        if d.catalog.points.is_empty() {
            d.writable()?;
            put(&self.0.dir, ".gitignore", b"*\n")?;
        }
        if reason == Reason::Auto && self.0.pending.lock().unwrap().is_none() {
            let branch = self.0.branch.lock().unwrap();
            if let Some(p) = d
                .catalog
                .points
                .iter()
                .rev()
                .find(|p| Some(&p.branch) == branch.as_ref())
                && (self.0.options.now)().saturating_sub(p.time) < self.0.options.interval
            {
                d.writable()?;
                if d.rebuilt {
                    d.index(&self.0.dir)?;
                }
                if let Some(e) = d.warning {
                    return Err(e);
                }
                return Ok(p.id.clone());
            }
        }
        let id = self.record(&mut d, raw, reason, name)?;
        if let Some(e) = d.warning {
            return Err(e);
        }
        Ok(id)
    }

    fn publish(&self, d: &mut Disk, p: &Point) -> Result<()> {
        let dir = &self.0.dir;
        if !d.catalog.points.iter().any(|q| q.id == p.id) {
            d.add(dir, format!("{}.point", p.id), "point", p)?;
            d.catalog.points.push(p.clone());
        }
        d.catalog.intent = None;
        d.index(dir)
    }

    fn record(
        &self,
        d: &mut Disk,
        raw: &Files,
        reason: Reason,
        name: Option<String>,
    ) -> Result<String> {
        d.writable()?;
        let dir = &self.0.dir;
        let mut pending = self.0.pending.lock().unwrap();
        if let Some(p) = pending.as_ref() {
            d.catalog.last = d.catalog.last.max(serial(&p.id).unwrap());
            self.publish(d, p)?;
            *pending = None;
        }
        let now = (self.0.options.now)();
        let mut branch = self.0.branch.lock().unwrap();
        let last = d
            .catalog
            .points
            .iter()
            .rev()
            .find(|p| Some(&p.branch) == branch.as_ref());

        let files = hashes(self.0.layout, raw);
        let parent = last.map(|p| p.id.clone());
        let id = if let Some(p) = last
            .filter(|p| p.files == files && files.values().all(|h| d.catalog.packs.contains_key(h)))
        {
            let id = p.id.clone();
            if reason == Reason::Opened || d.rebuilt {
                d.index(dir)?
            }
            id
        } else {
            let id = d.next()?;
            let mut new = Files::new();
            for (k, h) in &files {
                if !d.catalog.packs.contains_key(h) {
                    new.entry(h.clone()).or_insert_with(|| raw[k].clone());
                }
            }
            if !new.is_empty() {
                d.add(dir, format!("{id}.pack"), "pack", &new)?;
                for h in new.into_keys() {
                    d.catalog.packs.insert(h, id.clone());
                }
            }

            let p = Point {
                id: id.clone(),
                time: now,
                reason,
                branch: branch.clone().unwrap_or_else(|| id.clone()),
                parent,
                from: None,
                request: None,
                files,
            };
            let result = self.publish(d, &p);
            if d.catalog.points.last().is_some_and(|q| q.id == id) {
                *branch = Some(p.branch)
            }
            result?;
            id
        };
        if reason == Reason::Named
            && let Some(name) = name
        {
            d.label(dir, &id, Some(name))?
        }
        Ok(id)
    }

    /// 閉じる直前の変更を間隔によらず残す。Writer は自動で呼ぶ。
    pub fn close(&self, s: &Store) -> Result<()> {
        self.check(s)?;
        let _lock = self.lock()?;
        let mut d = self.load(false)?;
        self.record(&mut d, s.raw(), Reason::Auto, None)?;
        if let Some(e) = d.warning {
            return Err(e);
        }
        Ok(())
    }

    /// 今の形に名前を付ける。
    pub fn named(&self, s: &Store, name: String) -> Result<String> {
        self.check(s)?;
        self.capture(s.raw(), Reason::Named, Some(name))
    }

    /// AI による変更の直前を残す。
    pub fn before_ai(&self, s: &Store) -> Result<String> {
        self.check(s)?;
        self.capture(s.raw(), Reason::BeforeAi, None)
    }

    /// 時点の名前を変更する。None なら外す。
    pub fn label(&self, id: &str, name: Option<String>) -> Result<()> {
        let _lock = self.lock()?;
        self.load(false)?.label(&self.0.dir, id, name)
    }

    /// 別スレッドで使える読み取り用の写しを開く。
    pub fn reader(&self) -> Result<Reader> {
        Ok(Reader {
            dir: self.0.dir.clone(),
            layout: self.0.layout,
            disk: Disk::scan(&self.0.dir, true)?,
        })
    }

    /// 見ていた印を確かめ、原文と案をまとめて戻す。
    pub fn restore(&self, s: &mut Store, seen: &str, id: &str) -> Result<Restored> {
        self.check(s)?;
        let _lock = s.resume()?;
        let mut state = s.read_state()?.unwrap_or_else(state::State::empty);
        let current = s.disk_hashes()?;
        if seen != s.stamp() || current != hashes(s.layout, s.raw()) {
            return Err(s.stamps.stale(seen, &current));
        }
        let mut d = self.load(true)?;
        d.writable()?;
        let dir = &self.0.dir;
        if !d
            .catalog
            .points
            .iter()
            .any(|p| p.id == id && Some(&p.branch) == self.0.branch.lock().unwrap().as_ref())
        {
            return Err(if d.catalog.broken.contains(id) {
                Error::Corrupt(id.into())
            } else {
                Error::Unknown(id.into())
            });
        }
        let mut raw = d.get(dir, id, None)?;
        raw.retain(|k, _| !(s.layout.ephemeral)(k));
        raw.extend(
            s.raw()
                .iter()
                .filter(|(k, _)| (s.layout.ephemeral)(k))
                .map(|(k, v)| (k.clone(), v.clone())),
        );
        s.validate(&raw)?;
        if !raw.contains_key(s.layout.head) {
            return Err(Error::Corrupt(id.into()));
        }
        let mut patch = Patch::new();
        for k in raw.keys().chain(s.raw().keys()) {
            if raw.get(k) != s.raw().get(k) {
                patch.insert(k.clone(), raw.get(k).cloned());
            }
        }
        unique(patch.keys())?;
        s.check_disk(&patch)?;
        let before = self.record(&mut d, s.raw(), Reason::BeforeRestore, None)?;
        let branch = self
            .0
            .branch
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| Error::Unknown(before.clone()))?;
        state.branch = Some(branch.clone());
        s.stage_state(&mut patch, &state)?;
        let after = if raw == *s.raw() {
            before.clone()
        } else {
            d.next()?
        };
        let point = Point {
            id: after.clone(),
            branch,
            parent: Some(before.clone()),
            from: Some(id.into()),
            time: (self.0.options.now)(),
            reason: Reason::Restored,
            request: None,
            files: hashes(s.layout, &raw),
        };
        d.catalog.intent = Some(point.clone());
        d.index(dir)?;
        s.commit_patch(patch, raw.clone())?;
        s.branch = BranchStatus::Recorded;
        s.notify = false;
        if let Err(e) = self.publish(&mut d, &point) {
            *self.0.pending.lock().unwrap() = Some(point);
            s.warning = Some(e);
        }
        Ok(Restored { before, after, raw })
    }
}

impl Reader {
    /// 番号順に時点と名前を返す。
    pub fn list(&self) -> Vec<Entry> {
        let c = &self.disk.catalog;
        let mut out: Vec<_> = c
            .points
            .iter()
            .map(|p| {
                let point = if p.files.values().all(|h| c.packs.contains_key(h)) {
                    Ok(p.clone())
                } else {
                    Err(Error::Corrupt(p.id.clone()))
                };
                Entry {
                    id: p.id.clone(),
                    label: self.disk.labels.points.get(&p.id).cloned(),
                    point,
                }
            })
            .chain(c.broken.iter().map(|id| Entry {
                id: id.clone(),
                label: self.disk.labels.points.get(id).cloned(),
                point: Err(Error::Corrupt(id.clone())),
            }))
            .collect();
        out.sort_by(|a, b| order(&a.id, &b.id));
        out
    }
    /// 指定した名前の原文を読む。None なら全部。
    pub fn read(&mut self, id: &str, names: Option<&BTreeSet<String>>) -> Result<Files> {
        self.disk.get(&self.dir, id, names)
    }
    /// 二時点、または時点と現在の原文で異なる名前を返す。
    pub fn diff(&self, id: &str, other: Against<'_>) -> Result<BTreeSet<String>> {
        let find = |key: &str| {
            let c = &self.disk.catalog;
            if c.broken.contains(key) {
                return Err(Error::Corrupt(key.into()));
            }
            let p = c
                .points
                .iter()
                .find(|p| p.id == key)
                .ok_or_else(|| Error::Unknown(key.into()))?;
            if p.files.values().any(|h| !c.packs.contains_key(h)) {
                return Err(Error::Corrupt(key.into()));
            }
            Ok(&p.files)
        };
        let a = find(id)?;
        let now;
        let b = match other {
            Against::Point(key) => find(key)?,
            Against::Current(raw) => {
                now = hashes(self.layout, raw);
                &now
            }
        };
        Ok(a.keys()
            .chain(b.keys())
            .filter(|k| a.get(*k) != b.get(*k))
            .cloned()
            .collect())
    }
}

/// 比較先の番号または現在の原文。
pub enum Against<'a> {
    Point(&'a str),
    Current(&'a Files),
}
