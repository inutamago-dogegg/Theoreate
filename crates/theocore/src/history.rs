//! 作品内の時点の記録、比較と復元。
pub use crate::shared::{Error, Files, Result, replace_file};
#[cfg(unix)]
use crate::sync;
use crate::{
    shared::{At, ensure_dir, json, local, optional, step},
    state::{self, State},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};
#[cfg(test)]
mod single;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};
#[path = "history/disk.rs"]
mod disk;
use disk::*;
mod imports;
mod locking;
#[path = "history/maintenance.rs"]
mod maintenance;
pub use maintenance::discard;
#[cfg(all(test, feature = "store"))]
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
#[derive(Clone, Debug)]
pub struct Restored {
    pub before: String,
    pub after: String,
    pub raw: Files,
}

/// 保存と同じ列で操作する履歴。
#[derive(Clone)]
pub struct History(Arc<Session>);
struct Session {
    lock: Box<dyn Fn() -> Result<File> + Send + Sync>,
    ephemeral: fn(&str) -> bool,
    dir: PathBuf,
    options: Options,
    branch: Mutex<Option<String>>,
    pending: Mutex<Option<Point>>,
    deferred: Mutex<Option<Files>>,
}

/// 保存とは独立した読み取り用の写し。
pub struct Reader {
    dir: PathBuf,
    ephemeral: fn(&str) -> bool,
    disk: Disk,
}

fn order(a: &str, b: &str) -> std::cmp::Ordering {
    serial(a).cmp(&serial(b)).then_with(|| a.cmp(b))
}
fn hashes(ephemeral: fn(&str) -> bool, raw: &Files) -> Files {
    raw.iter()
        .filter(|(k, _)| !ephemeral(k))
        .map(|(k, v)| (k.clone(), digest(v)))
        .collect()
}

fn check_dir(dir: &Path) -> Result<()> {
    let parent = dir
        .parent()
        .ok_or_else(|| Error::Invalid(dir.display().to_string()))?;
    local(parent)?;
    if local(dir)?.is_none() {
        ensure_dir(dir)?
    }
    Ok(())
}
fn chronological(a: &Point, b: &Point) -> std::cmp::Ordering {
    a.time.cmp(&b.time).then_with(|| order(&a.id, &b.id))
}
/// 比較対象の原文から版の印を作る。
pub fn stamp(ephemeral: fn(&str) -> bool, raw: &Files) -> String {
    state::mark(&hashes(ephemeral, raw))
}
impl History {
    /// 履歴を置くフォルダと比較から除く名前を指定する。
    pub fn new(dir: &Path, ephemeral: fn(&str) -> bool, options: Options) -> Self {
        let path = dir.to_owned();
        Self::with_lock(dir, ephemeral, options, move || {
            check_dir(&path)?;
            let lock = path.join("lock");
            local(&lock)?;
            let file = File::options()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(&lock)
                .at(&lock)?;
            locking::acquire(file, &lock)
        })
    }
    pub(crate) fn with_lock(
        dir: &Path,
        ephemeral: fn(&str) -> bool,
        options: Options,
        lock: impl Fn() -> Result<File> + Send + Sync + 'static,
    ) -> Self {
        Self(Arc::new(Session {
            dir: dir.into(),
            ephemeral,
            options,
            lock: Box::new(lock),
            branch: Mutex::new(None),
            pending: Mutex::new(None),
            deferred: Mutex::new(None),
        }))
    }
    #[cfg(feature = "store")]
    pub(crate) fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
    fn lock(&self) -> Result<File> {
        self.check_busy()?;
        (self.0.lock)()
    }
    fn load(&self, fresh: bool) -> Result<Disk> {
        check_dir(&self.0.dir)?;
        Disk::scan(&self.0.dir, fresh)
    }
    /// 下書きの印で未完の復元を照合し、開いた時点を残す。
    pub fn open(&self, raw: &Files, text: Option<&str>) -> Result<Choice> {
        let _lock = self.lock()?;
        let mut choice = Choice::First;
        // 読めない記録は呼び出し側が原文を退避できるよう、ここでは書き換えない。
        self.open_locked(
            raw,
            Ok(text.and_then(|v| State::parse(v).ok())),
            &mut choice,
        )?;
        Ok(choice)
    }
    pub(crate) fn open_locked(
        &self,
        raw: &Files,
        state: Result<Option<State>>,
        choice: &mut Choice,
    ) -> Result<()> {
        let mut d = self.load(true)?;

        let recorded = state
            .as_ref()
            .ok()
            .and_then(|s| s.as_ref())
            .and_then(|s| s.branch.as_ref());
        let points = &d.catalog.points;
        let current = hashes(self.0.ephemeral, raw);
        let branch = if let Some(b) = recorded.filter(|b| points.iter().any(|p| &p.branch == *b)) {
            *choice = Choice::Recorded;
            Some(b.clone())
        } else if let Some(p) = points.iter().rev().find(|p| p.files == current) {
            *choice = Choice::Matching;
            Some(p.branch.clone())
        } else if let Some(p) = points.last() {
            *choice = Choice::Latest;
            Some(p.branch.clone())
        } else {
            None
        };
        *self.0.branch.lock().unwrap() = branch;

        d.writable()?;
        put(&self.0.dir, ".gitignore", b"*\n")?;
        if let Some(p) = d.catalog.intent.take()
            && serial(&p.id).is_some()
            && p.files == current
            && Some(&p.branch) == recorded
            && p.reason == Reason::Restored
            && *choice == Choice::Recorded
            && !points.iter().any(|q| q.id == p.id)
            && points
                .iter()
                .rev()
                .find(|q| q.branch == p.branch)
                .is_some_and(|q| Some(&q.id) == p.parent.as_ref())
        {
            *self.0.pending.lock().unwrap() = Some(p);
        }
        let warning = state.err();
        self.record(&mut d, raw, Reason::Opened, None)?;

        if let Some(e) = d.warning.or(warning) {
            return Err(e);
        }
        Ok(())
    }
    /// 現在の案の番号を返す。
    pub fn branch(&self) -> Option<String> {
        self.0.branch.lock().unwrap().clone()
    }
    /// 記録されている案を照合して依頼の結果を調べる。
    pub fn request_status(
        &self,
        text: Option<&str>,
        id: &str,
        time: Option<u64>,
    ) -> Result<state::RequestStatus> {
        let _lock = self.lock()?;
        let d = self.load(false)?;
        State::request_status(
            text.map(State::parse).transpose(),
            |b| d.catalog.points.iter().any(|p| p.branch == b),
            id,
            time,
        )
    }
    /// 束を展開せず、最新時点の印を読む。索引の破損時は再構築する。
    pub fn last_stamp(&self) -> Result<Option<String>> {
        if local(&self.0.dir)?.is_none() {
            return Ok(None);
        }
        let d = Disk::scan(&self.0.dir, false)?;
        d.writable()?;
        if let Some(e) = d.warning {
            return Err(e);
        }
        Ok(d.catalog.points.last().map(|p| state::mark(&p.files)))
    }
    /// 編集後に間隔を見て自動で記録する。
    pub fn auto(&self, raw: &Files) -> Result<String> {
        let result = self.capture(raw, Reason::Auto, None, true);
        if matches!(result, Err(Error::Busy(..))) {
            *self.0.deferred.lock().unwrap() = Some(raw.clone());
        }
        result
    }
    /// 間隔によらず今の形を残す。名前があれば時点に付ける。
    pub fn save(&self, raw: &Files, reason: Reason, name: Option<String>) -> Result<String> {
        self.capture(raw, reason, name, false)
    }
    fn capture(
        &self,
        raw: &Files,
        reason: Reason,
        name: Option<String>,
        use_interval: bool,
    ) -> Result<String> {
        let _lock = self.lock()?;
        let mut d = self.load(false)?;
        let deferred = self.0.deferred.lock().unwrap().take();
        if let Some(previous) = deferred
            && let Err(e) = self.record(&mut d, &previous, Reason::Auto, None)
        {
            self.0.deferred.lock().unwrap().get_or_insert(previous);
            return Err(e);
        }
        if use_interval && self.0.pending.lock().unwrap().is_none() {
            let branch = self.branch();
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

    fn store_pack(&self, d: &mut Disk, id: &str, files: &Files, raw: &Files) -> Result<()> {
        let dir = &self.0.dir;
        let mut new = Files::new();
        for (k, h) in files {
            if !d.catalog.packs.contains_key(h) {
                new.entry(h.clone()).or_insert_with(|| raw[k].clone());
            }
        }
        if !new.is_empty() {
            d.add(dir, format!("{id}.pack"), "pack", &new)?;
            for h in new.into_keys() {
                d.catalog.packs.insert(h, id.to_owned());
            }
        }

        Ok(())
    }
    /// 元の記録の鍵を使い、同じ復旧点を一度だけ取り込む。
    pub fn import(
        &self,
        raw: &Files,
        time: u64,
        reason: Reason,
        name: Option<String>,
        key: &str,
    ) -> Result<String> {
        let _lock = self.lock()?;
        let hash = digest(key);
        let dir = &self.0.dir;
        check_dir(dir)?;
        let known = imports::read(dir);
        if let Ok(keys) = &known
            && let Some(id) = keys.get(&hash)
        {
            return Ok(id.clone());
        }
        let mut d = self.load(true)?;
        d.writable()?;
        if let Some(e) = d.warning.take() {
            return Err(e);
        }
        let mut keys = imports::recover(dir, known, &d.catalog.points)?;
        if let Some(id) = keys.get(&hash) {
            return Ok(id.clone());
        }
        let source = format!("import:{hash}");
        let branch = self
            .branch()
            .or_else(|| d.catalog.points.last().map(|p| p.branch.clone()));
        let parent = d
            .catalog
            .points
            .iter()
            .rev()
            .find(|p| Some(&p.branch) == branch.as_ref() && p.time <= time)
            .map(|p| p.id.clone());
        let id = d.next()?;
        let files = hashes(self.0.ephemeral, raw);
        let mark = state::mark(&files);
        let point = Point {
            id: id.clone(),
            time,
            reason,
            branch: branch.unwrap_or_else(|| id.clone()),
            parent,
            from: None,
            files,
            request: Some(
                serde_json::json!({"id":source,"time":time,"body":format!("sha256:{hash}"),"stamp":mark,"result":id}),
            ),
        };
        put(dir, ".gitignore", b"*\n")?;
        self.store_pack(&mut d, &id, &point.files, raw)?;
        // 時点の公開を最後にし、途中終了で名前だけが抜けるのを防ぐ。
        if let Some(label) = name {
            d.write_label(dir, &id, Some(label))?;
        }
        self.publish(&mut d, &point)?;
        *self.0.branch.lock().unwrap() = Some(point.branch);
        keys.insert(hash, id.clone());
        imports::write(dir, &keys)?;
        Ok(id)
    }
    fn publish(&self, d: &mut Disk, p: &Point) -> Result<()> {
        let dir = &self.0.dir;
        if !d.catalog.points.iter().any(|q| q.id == p.id) {
            d.add(dir, format!("{}.point", p.id), "point", p)?;
            d.catalog.points.push(p.clone());
            d.catalog.points.sort_by(chronological);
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
        if d.catalog.points.is_empty() {
            put(dir, ".gitignore", b"*\n")?;
        }
        let pending = self.0.pending.lock().unwrap().clone();
        if let Some(p) = pending.as_ref() {
            d.catalog.last = d.catalog.last.max(serial(&p.id).unwrap());
            self.publish(d, p)?;
            *self.0.pending.lock().unwrap() = None;
        }
        let now = (self.0.options.now)();
        let mut branch = self.branch();
        if branch.is_none() {
            branch = d.catalog.points.last().map(|p| p.branch.clone());
            *self.0.branch.lock().unwrap() = branch.clone();
        }
        let last = d
            .catalog
            .points
            .iter()
            .rev()
            .find(|p| Some(&p.branch) == branch.as_ref());

        let files = hashes(self.0.ephemeral, raw);
        let time = last.map_or(now, |p| now.max(p.time));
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
            self.store_pack(d, &id, &files, raw)?;
            let p = Point {
                id: id.clone(),
                time,
                reason,
                branch: branch.clone().unwrap_or_else(|| id.clone()),
                parent,
                from: None,
                request: None,
                files,
            };
            let result = self.publish(d, &p);
            if result.is_ok() || d.catalog.points.iter().any(|q| q.id == id) {
                *self.0.branch.lock().unwrap() = Some(p.branch)
            }
            result?;
            id
        };
        if let Some(name) = name {
            d.label(dir, &id, Some(name))?
        }
        Ok(id)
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
            ephemeral: self.0.ephemeral,
            disk: Disk::scan(&self.0.dir, true)?,
        })
    }

    /// 現在の下書きを残す。返した値は確定または破棄までロックを保持する。
    pub fn prepare(&self, current: &Files, text: Option<&str>, id: &str) -> Result<Prepared> {
        let lock = self.lock()?;
        self.prepare_locked(
            lock,
            current,
            text.map(State::parse).transpose()?,
            id,
            |_| Ok(()),
        )
    }
    pub(crate) fn prepare_locked(
        &self,
        lock: File,
        current: &Files,
        state: Option<State>,
        id: &str,
        validate: impl FnOnce(&Files) -> Result<()>,
    ) -> Result<Prepared> {
        let reservation = locking::Reservation::new(&self.0.dir)?;
        let mut state = state.unwrap_or_else(State::new_record);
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
        raw.retain(|k, _| !(self.0.ephemeral)(k));
        raw.extend(
            current
                .iter()
                .filter(|(k, _)| (self.0.ephemeral)(k))
                .map(|(k, v)| (k.clone(), v.clone())),
        );

        validate(&raw)?;
        let before = self.record(&mut d, current, Reason::BeforeRestore, None)?;
        let branch = self
            .0
            .branch
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| Error::Unknown(before.clone()))?;
        state.branch = Some(branch.clone());

        let after = if raw == *current {
            before.clone()
        } else {
            d.next()?
        };
        let point = Point {
            id: after.clone(),
            branch,
            parent: Some(before.clone()),
            from: Some(id.into()),
            time: (self.0.options.now)().max(d.catalog.points.last().map_or(0, |p| p.time)),
            reason: Reason::Restored,
            request: None,
            files: hashes(self.0.ephemeral, &raw),
        };
        d.catalog.intent = Some(point.clone());
        d.index(dir)?;

        Ok(Prepared {
            _lock: lock,
            _reservation: reservation,
            history: self.clone(),
            disk: d,
            point,
            restored: Restored { before, after, raw },
            state: state.text(),
        })
    }
}
/// 一回の確定に使う原文と案。確定前に破棄した場合は開き直して照合する。
pub struct Prepared {
    _lock: File,
    _reservation: locking::Reservation,
    history: History,
    disk: Disk,
    point: Point,
    pub restored: Restored,
    pub state: String,
}
impl Prepared {
    /// 下書きと案の確定後に、復元後の時点を残す。
    pub fn done(mut self) -> Result<()> {
        if let Err(e) = self.history.publish(&mut self.disk, &self.point) {
            *self.history.0.pending.lock().unwrap() = Some(self.point);
            return Err(e);
        }
        Ok(())
    }
}
impl Reader {
    /// 時刻順に時点と名前を返す。時刻の読めない時点は、番号が一つ前の時点の次に置く。
    pub fn list(&self) -> Vec<Entry> {
        let c = &self.disk.catalog;
        let entry = |id: &String, point| Entry {
            id: id.clone(),
            label: self.disk.labels.points.get(id).cloned(),
            point,
        };
        let mut list: Vec<_> = c
            .points
            .iter()
            .map(|p| {
                let point = if p.files.values().all(|h| c.packs.contains_key(h)) {
                    Ok(p.clone())
                } else {
                    Err(Error::Corrupt(p.id.clone()))
                };
                entry(&p.id, point)
            })
            .collect();
        let mut broken: Vec<_> = c.broken.iter().collect();
        broken.sort_by(|a, b| order(a, b));
        for id in broken {
            let at = (0..list.len())
                .filter(|&i| order(&list[i].id, id).is_lt())
                .max_by(|&i, &j| order(&list[i].id, &list[j].id))
                .map_or(0, |i| i + 1);
            list.insert(at, entry(id, Err(Error::Corrupt(id.clone()))));
        }
        list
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
                now = hashes(self.ephemeral, raw);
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
