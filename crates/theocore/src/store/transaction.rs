#[cfg(test)]
pub(super) use super::failures::step;
use super::*;
#[cfg(not(test))]
#[inline(always)]
pub(super) fn step() -> Result<()> {
    Ok(())
}

pub(super) fn json<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string_pretty(v).expect("文字列の表") + "\n"
}
pub(super) fn component(n: &str) -> Result<()> {
    let stem = n.split('.').next().unwrap().trim_end().to_ascii_uppercase();
    if n.is_empty()
        || n.ends_with([' ', '.'])
        || n.contains(['/', '\\', ':', '<', '>', '"', '|', '?', '*'])
        || n.chars().any(char::is_control)
        || matches!(
            stem.as_str(),
            "CON" | "AUX" | "NUL" | "PRN" | "CONIN$" | "CONOUT$"
        )
        || ["COM", "LPT"].iter().any(|p| {
            stem.strip_prefix(p)
                .is_some_and(|s| s.chars().count() == 1 && "123456789¹²³".contains(s))
        })
    {
        return Err(Error::Invalid(n.into()));
    }
    Ok(())
}
pub(super) fn valid(n: &str) -> Result<()> {
    for part in n.split('/') {
        component(part).map_err(|_| Error::Invalid(n.into()))?;
    }
    Ok(())
}
pub(super) fn unique<'a>(keys: impl Iterator<Item = &'a String>) -> Result<()> {
    let mut seen = HashSet::new();
    for n in keys {
        if !seen.insert(n.to_uppercase()) {
            return Err(Error::Invalid(n.clone()));
        }
    }
    Ok(())
}
pub(super) fn linked(m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    m.is_symlink()
}
pub(super) fn local(p: &Path) -> Result<Option<fs::Metadata>> {
    match p.symlink_metadata() {
        Ok(m) if linked(&m) => Err(Error::Link(p.into())),
        Ok(m) => Ok(Some(m)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).at(p),
    }
}
pub(super) fn parents(p: &Path) -> Result<()> {
    let mut path = PathBuf::new();
    for c in p.components() {
        path.push(c);
        if matches!(c, std::path::Component::Normal(_)) {
            local(&path)?;
        }
    }
    Ok(())
}
pub(super) fn optional(p: &Path) -> Result<Option<String>> {
    match fs::read_to_string(p) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        r => r.at(p).map(Some),
    }
}
fn remove(p: &Path) -> Result<()> {
    match fs::remove_file(p) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        r => r.at(p),
    }
}
fn stage(tmp: &Path, data: &str) -> Result<()> {
    let mut file = File::create_new(tmp).at(tmp)?;
    file.write_all(data.as_bytes()).at(tmp)?;
    file.sync_all().at(tmp)
}
impl Store {
    pub(super) fn internal(&self, k: &str) -> String {
        format!("{}/{k}", self.layout.workspace)
    }
    pub(super) fn previous_name(&self) -> String {
        self.internal("previous.json")
    }
    pub(super) fn name(&self, k: &str) -> Result<()> {
        valid(k)?;
        if !(self.layout.accepts)(k) || self.reserved(k) {
            return Err(Error::Invalid(k.into()));
        }
        Ok(())
    }
    fn reserved(&self, k: &str) -> bool {
        let mut parts = k.split('/');
        parts
            .next()
            .unwrap()
            .eq_ignore_ascii_case(self.layout.workspace)
            && parts.next().is_none_or(|n| {
                matches!(
                    n.to_ascii_lowercase().as_str(),
                    "lock" | "commit.json" | "previous.json" | "staging"
                ) || n.to_ascii_lowercase().starts_with("damaged-")
            })
    }
    pub(super) fn path(&self, k: &str) -> Result<PathBuf> {
        let mut p = self.root.clone();
        for part in k.split('/') {
            p.push(part);
            local(&p)?;
        }
        Ok(p)
    }
    pub(super) fn read(&self, k: &str) -> Result<Option<String>> {
        self.name(k)?;
        optional(&self.path(k)?)
    }
    pub(super) fn acquire(&self) -> Result<File> {
        parents(&self.root)?;
        if !fs::metadata(&self.root).at(&self.root)?.is_dir() {
            return Err(Error::Missing(
                self.root.clone(),
                io::ErrorKind::NotADirectory.into(),
            ));
        }
        let dir = self.root.join(self.layout.workspace);
        if local(&dir)?.is_none() {
            fs::create_dir_all(&dir).at(&dir)?;
        }
        let p = dir.join("lock");
        local(&p)?;
        let file = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&p)
            .at(&p)?;
        for i in 0..=20 {
            match file.try_lock() {
                Ok(()) => return Ok(file),
                Err(fs::TryLockError::WouldBlock) if i < 20 => {
                    thread::sleep(std::time::Duration::from_millis(10))
                }
                Err(e @ fs::TryLockError::WouldBlock) => return Err(Error::Busy(p, e.into())),
                Err(fs::TryLockError::Error(e)) => return Err(e).at(&p),
            }
        }
        unreachable!()
    }
    pub(super) fn lock(&self) -> Result<File> {
        let file = self.acquire()?;
        let log = self.internal("commit.json");
        let path = self.root.join(&log);
        let patch = if local(&path)?.is_some() {
            Some(
                serde_json::from_slice::<Patch>(&fs::read(&path).at(&path)?)
                    .map_err(|_| Error::Corrupt(log))?,
            )
        } else {
            None
        };
        if let Some(p) = &patch {
            unique(p.keys())?;
            for k in p.keys() {
                valid(k)?;
                if k != &self.previous_name() && self.name(k).is_err() {
                    return Err(Error::Unknown(k.clone()));
                }
                self.path(k)?;
            }
        }
        // 検査に失敗した記録と作業途中の原文は一緒に残す。
        for d in self.layout.dirs {
            let dir = self.path(d)?;
            if !dir.is_dir() {
                fs::create_dir_all(&dir).at(&dir)?;
            }
        }
        let tmp = self.root.join(self.internal("staging"));
        if local(&tmp)?.is_some() {
            remove(&tmp)?;
        }
        if let Some(p) = patch {
            self.replay(&p, &tmp, &path)?;
        }
        Ok(file)
    }
    pub(super) fn transaction(&self, p: &Patch, committed: &mut bool) -> Result<()> {
        let tmp = self.root.join(self.internal("staging"));
        let log = self.root.join(self.internal("commit.json"));
        step()?;
        stage(&tmp, &json(p))?;
        step()?;
        fs::rename(&tmp, &log).at(&log)?;
        *committed = true;
        step()?;
        self.replay(p, &tmp, &log)
    }
    fn replay(&self, p: &Patch, tmp: &Path, log: &Path) -> Result<()> {
        for (k, v) in p {
            let dest = self.root.join(k);
            if let Some(data) = v {
                stage(tmp, data)?;
                step()?;
                fs::rename(tmp, &dest).at(&dest)?;
            } else {
                remove(&dest)?;
            }
            step()?;
        }
        remove(log)?;
        step()
    }
    pub(super) fn backup(&self) -> Result<Option<Files>> {
        let n = self.previous_name();
        let Some(data) = optional(&self.path(&n)?)? else {
            return Ok(None);
        };
        let files = serde_json::from_str(&data).map_err(|_| Error::Corrupt(n))?;
        self.validate(&files)?;
        Ok(Some(files))
    }
    /// 開けない作品でも直前の原文を読み出す。
    pub fn previous(root: &Path, layout: Layout) -> Result<Files> {
        let s = Self::empty(root, layout)?;
        let _lock = s.lock()?;
        s.backup()?.ok_or_else(|| Error::Corrupt(s.previous_name()))
    }
    /// 控えと現行の先頭を検証し、ツールが指定した現行名と控えを入れ替える。
    /// 作品直下の名前は壊れた場合も含めて渡す。指定フォルダは全て退避する。
    pub fn restore(
        root: &Path,
        layout: Layout,
        check: impl FnOnce(&Files, Option<&[u8]>) -> Result<Vec<String>>,
    ) -> Result<PathBuf> {
        let s = Self::empty(root, layout)?;
        let _lock = s.lock()?;
        let prev = s
            .backup()?
            .ok_or_else(|| Error::Corrupt(s.previous_name()))?;
        let head = s.path(layout.head)?;
        let bytes = match fs::read(&head) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            r => Some(r.at(&head)?),
        };
        let current = check(&prev, bytes.as_deref())?;
        let mut patch: Patch = prev.into_iter().map(|(k, v)| (k, Some(v))).collect();
        for k in current {
            s.name(&k)?;
            patch.entry(k).or_insert(None);
        }
        unique(patch.keys())?;
        for k in patch.keys() {
            s.path(k)?;
        }
        let mut index = 1u64;
        let archive = loop {
            let dir = root.join(s.internal(&format!("damaged-{index}")));
            match fs::create_dir(&dir) {
                Ok(()) => break dir,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => index += 1,
                Err(e) => return Err(e).at(&dir),
            }
        };
        for d in layout.dirs {
            copy_tree(&root.join(d), &archive.join(d))?;
        }
        for k in patch.keys() {
            let src = root.join(k);
            let dst = archive.join(k);
            if local(&src)?.is_some() && !dst.try_exists().at(&dst)? {
                fs::create_dir_all(dst.parent().unwrap()).at(&dst)?;
                fs::copy(src, &dst).at(&dst)?;
            }
        }
        s.transaction(&patch, &mut false)?;
        Ok(archive)
    }
}
fn copy_tree(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst).at(dst)?;
    for entry in fs::read_dir(src).at(src)? {
        let e = entry.at(src)?;
        let p = e.path();
        let d = dst.join(e.file_name());
        if let Some(m) = local(&p)? {
            if m.is_dir() {
                copy_tree(&p, &d)?;
            } else if m.is_file() {
                fs::copy(&p, &d).at(&d)?;
            }
        }
    }
    Ok(())
}
