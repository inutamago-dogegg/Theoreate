//! 作品の文字ファイルをまとめて確定し、開くときに未完了の保存を続ける。
#[cfg(unix)]
use crate::sync;
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    thread,
};
pub(crate) mod state;
mod transaction;
pub use state::{BranchStatus, Confirmation, RequestStatus, stamp};
use transaction::*;
mod binary;
pub use binary::replace_file;
#[cfg(feature = "history")]
#[path = "history.rs"]
pub mod history;
mod writer;
pub use writer::{Receipt, Writer};
#[cfg(test)]
mod failures;

/// 作品の相対名と本文。
pub type Files = BTreeMap<String, String>;
/// 変更する本文。None は削除。
pub type Patch = BTreeMap<String, Option<String>>;
/// 保存処理の結果。
pub type Result<T> = std::result::Result<T, Error>;

/// ツールが所有するファイルの規則。
#[derive(Clone, Copy)]
pub struct Layout {
    pub workspace: &'static str,
    pub dirs: &'static [&'static str],
    pub head: &'static str,
    pub accepts: fn(&str) -> bool,
    pub ephemeral: fn(&str) -> bool,
}

/// 保存失敗の種類。入出力の失敗には元のエラーを保持する。
#[derive(Debug)]
pub enum Error {
    RequestMismatch,
    RequestTooLarge,
    RequestExpired,
    Stale {
        current: String,
        changed: Option<Vec<String>>,
    },
    Changed(String),
    Invalid(String),
    Unknown(String),
    Link(PathBuf),
    Busy(PathBuf, io::Error),
    Missing(PathBuf, io::Error),
    Corrupt(String),
    Newer(String),
    Full(PathBuf, io::Error),
    Denied(PathBuf, io::Error),
    Io(PathBuf, io::Error),
    Stopped,
}
impl Error {
    /// 入出力の失敗なら元のエラーをそのまま取り出す。
    pub fn into_io_error(self) -> Option<io::Error> {
        match self {
            Self::Busy(_, e)
            | Self::Missing(_, e)
            | Self::Full(_, e)
            | Self::Denied(_, e)
            | Self::Io(_, e) => Some(e),
            _ => None,
        }
    }
}
impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Busy(_, e)
            | Self::Missing(_, e)
            | Self::Full(_, e)
            | Self::Denied(_, e)
            | Self::Io(_, e) => Some(e),
            _ => None,
        }
    }
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Busy(p, _) => write!(f, "Busy({})", p.display()),
            Self::Missing(p, _) => write!(f, "Missing({})", p.display()),
            Self::Full(p, _) => write!(f, "Full({})", p.display()),
            Self::Denied(p, _) => write!(f, "Denied({})", p.display()),
            Self::Io(p, _) => write!(f, "Io({})", p.display()),
            _ => write!(f, "{self:?}"),
        }
    }
}
trait At<T> {
    fn at(self, p: &Path) -> Result<T>;
}
impl<T> At<T> for io::Result<T> {
    fn at(self, p: &Path) -> Result<T> {
        self.map_err(|e| {
            let ctor = match e.kind() {
                io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Error::Full,
                io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => {
                    Error::Denied
                }
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => Error::Missing,
                _ => Error::Io,
            };
            ctor(p.into(), e)
        })
    }
}

type Hook = Box<dyn FnMut(&Files) -> Result<()> + Send>;
/// 作品を開いた時点の原文と、再出力した場合の基準。
pub struct Store {
    root: PathBuf,
    layout: Layout,
    raw: Files,
    stamps: state::Stamps,
    branch: BranchStatus,
    canonical: Files,
    pending: Option<(Patch, Files)>,
    hook: Option<Hook>,
    #[cfg(feature = "history")]
    history: Option<history::History>,
    queued: bool,
    notify: bool,
    displaced: Option<Files>,
    #[cfg(any(test, feature = "fault"))]
    step: Option<Box<dyn FnMut(usize) -> io::Result<()> + Send>>,
    warning: Option<Error>,
}
impl Store {
    fn empty(root: &Path, layout: Layout) -> Result<Self> {
        component(layout.workspace)?;
        let s = Self {
            root: root.into(),
            layout,
            raw: Files::new(),
            stamps: state::Stamps::default(),
            branch: BranchStatus::Unknown,
            canonical: Files::new(),
            pending: None,
            hook: None,
            #[cfg(feature = "history")]
            history: None,
            queued: false,
            notify: false,
            displaced: None,
            #[cfg(any(test, feature = "fault"))]
            step: None,
            warning: None,
        };
        s.name(layout.head)?;
        for d in layout.dirs {
            valid(d)?;
        }
        Ok(s)
    }
    /// 新しい作品の初回保存を行う。
    pub fn create(root: &Path, layout: Layout, initial: Files) -> Result<Self> {
        let mut s = Self::empty(root, layout)?;
        ensure_dir(root)?;
        s.save(initial)?;
        Ok(s)
    }
    /// 復旧後、ツールが読み取り関数を使って原文と再出力結果を返す。
    pub fn open(
        root: &Path,
        layout: Layout,
        load: impl FnOnce(&dyn Fn(&str) -> Result<Option<String>>) -> Result<(Files, Files)>,
    ) -> Result<Self> {
        let mut s = Self::empty(root, layout)?;
        let _lock = s.lock()?;
        s.inspect_state();
        let (raw, canonical) = load(&|n| s.read(n))?;
        s.adopt(raw, canonical)?;
        Ok(s)
    }
    /// 保存時の比較に使う原文。
    pub fn raw(&self) -> &Files {
        &self.raw
    }
    /// 編集の基準。
    pub fn canonical(&self) -> &Files {
        &self.canonical
    }
    /// Writer は返事の後に直近の確定原文をまとめて通知する。単独では保存処理の最後に呼ぶ。
    /// 別プロセスが書いても手元の原文は変わらないため、作品のロックは持たない。
    pub fn on_commit(&mut self, f: impl FnMut(&Files) -> Result<()> + Send + 'static) {
        self.hook = Some(Box::new(f));
    }
    /// 保存ごとに1から数えた段階を通知する。3は確定直後。失敗時は保存を中断する。
    #[cfg(any(test, feature = "fault"))]
    pub fn on_step(&mut self, f: impl FnMut(usize) -> io::Result<()> + Send + 'static) {
        self.step = Some(Box::new(f));
    }
    /// 保存とは別に履歴の失敗を受け取る。
    pub fn take_warning(&mut self) -> Option<Error> {
        self.warning.take()
    }
    fn finish(&mut self, patch: Patch, next: Files) {
        if patch.is_empty() {
            return;
        }
        self.stamps.update(self.layout, &patch);
        for (k, v) in patch {
            if let Some(v) = v {
                self.raw.insert(k, v);
            } else {
                self.raw.remove(&k);
            }
        }
        self.canonical = next;
        self.displaced = None;
        self.notify = self.hook.is_some();
    }
    fn flush_hook(&mut self) {
        if !std::mem::take(&mut self.notify) {
            return;
        }
        let old = self.displaced.take();
        let raw = old.as_ref().unwrap_or(&self.raw);
        if let Some(f) = &mut self.hook {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(raw)));
            if let Err(e) = result.unwrap_or(Err(Error::Stopped)) {
                self.warning = Some(e);
            }
        }
    }
    fn run<T>(&mut self, work: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        let result = work(self);
        if !self.queued {
            self.flush_hook();
        }
        result
    }
    fn resume(&mut self) -> Result<File> {
        let lock = self.lock()?;
        if let Some((patch, next)) = self.pending.take() {
            self.finish(patch, next);
        }
        Ok(lock)
    }
    /// 基準から変わったファイルだけをまとめて保存する。
    pub fn save(&mut self, next: Files) -> Result<()> {
        self.run(|s| s.save_locked(next))
    }
    fn save_locked(&mut self, next: Files) -> Result<()> {
        let _lock = self.resume()?;
        let mut patch = self.changes(&next)?;
        if patch.is_empty() {
            return Ok(());
        }
        self.check_disk(&patch)?;
        if !self.raw.is_empty() && patch.keys().any(|k| !(self.layout.ephemeral)(k)) {
            let prev = self.previous_name();
            self.path(&prev)?;
            patch.insert(prev, Some(json(&self.raw)));
        }
        self.commit_patch(patch, next)
    }
    fn changes(&self, next: &Files) -> Result<Patch> {
        let mut patch = Patch::new();
        // 両方とも名前順なので、変更のないカードを一枚ずつ検索し直さない。
        let mut old = self.canonical.iter().peekable();
        for (k, v) in next {
            while let Some((removed, _)) = old.next_if(|(name, _)| *name < k) {
                patch.insert(removed.clone(), None);
            }
            if old.next_if(|(name, _)| *name == k).map(|(_, value)| value) != Some(v) {
                patch.insert(k.clone(), Some(v.clone()));
            }
        }
        for (removed, _) in old {
            patch.insert(removed.clone(), None);
        }
        if patch.is_empty() {
            return Ok(patch);
        }
        if patch.keys().any(|k| !self.canonical.contains_key(k)) {
            unique(next.keys())?;
        }
        unique(patch.keys())?;
        Ok(patch)
    }
    fn check_disk(&self, patch: &Patch) -> Result<()> {
        let head = self.layout.head;
        for k in
            std::iter::once(head).chain(patch.keys().map(String::as_str).filter(|k| *k != head))
        {
            self.name(k)?;
            let path = self.path(k)?;
            if (k == head || !(self.layout.ephemeral)(k))
                && optional(&path)?.as_ref() != self.raw.get(k)
            {
                return Err(Error::Changed(k.into()));
            }
        }
        Ok(())
    }
    fn commit_patch(&mut self, mut patch: Patch, next: Files) -> Result<()> {
        let mut committed = false;
        let result = self.transaction(&patch, &mut committed);
        patch.remove(&self.previous_name());
        patch.remove(&self.internal("state.json"));
        if let Err(e) = result {
            if committed {
                self.pending = Some((patch, next));
            }
            return Err(e);
        }
        self.finish(patch, next);
        Ok(())
    }
    /// 指定した名前だけを読み直し、原文の候補と変更名を返す。
    pub fn refresh<'a>(
        &mut self,
        names: impl IntoIterator<Item = &'a str>,
    ) -> Result<(Files, Vec<String>)> {
        self.run(|s| s.refresh_locked(names))
    }
    fn refresh_locked<'a>(
        &mut self,
        names: impl IntoIterator<Item = &'a str>,
    ) -> Result<(Files, Vec<String>)> {
        let _lock = self.resume()?;
        let mut disk = self.raw.clone();
        let mut changed = Vec::new();
        for k in names {
            if k.eq_ignore_ascii_case(&self.internal("state.json")) {
                continue;
            }
            let v = self.read(k)?;
            if v.as_ref() != disk.get(k) {
                changed.push(k.to_owned());
                if let Some(v) = v {
                    disk.insert(k.into(), v);
                } else {
                    disk.remove(k);
                }
            }
        }
        unique(disk.keys())?;
        Ok((disk, changed))
    }
    /// 突き合わせ済みの原文と再出力結果を同時に採用する。
    pub fn adopt(&mut self, raw: Files, canonical: Files) -> Result<()> {
        if self.pending.is_some() {
            return Err(Error::Corrupt(self.internal("commit.json")));
        }
        for files in [&raw, &canonical] {
            self.validate(files)?;
        }
        self.stamps.adopt(self.layout, &self.raw, &raw);
        let old = std::mem::replace(&mut self.raw, raw);
        if self.notify && self.displaced.is_none() {
            self.displaced = Some(old);
        }
        self.canonical = canonical;
        Ok(())
    }
    fn validate(&self, files: &Files) -> Result<()> {
        unique(files.keys())?;
        for k in files.keys() {
            self.name(k)?;
        }
        Ok(())
    }
}

/// 片側だけの変更を双方に反映する。両側に値がある競合では手元を優先できる。
pub fn reconcile<K: Ord + Clone, V: Clone + PartialEq>(
    base: &BTreeMap<K, V>,
    here: &mut BTreeMap<K, V>,
    there: &mut BTreeMap<K, V>,
    prefer_local: bool,
) {
    let keys: BTreeSet<_> = here.keys().chain(there.keys()).cloned().collect();
    for k in keys {
        let (a, b) = (here.get(&k), there.get(&k));
        if a == b {
            continue;
        }
        let keep = if a == base.get(&k) {
            b
        } else if b == base.get(&k) || (prefer_local && a.is_some() && b.is_some()) {
            a
        } else {
            continue;
        };
        if let Some(v) = keep.cloned() {
            here.insert(k.clone(), v.clone());
            there.insert(k, v);
        } else {
            here.remove(&k);
            there.remove(&k);
        }
    }
}
