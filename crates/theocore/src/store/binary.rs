use super::*;
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicU64, Ordering};

struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
fn staged<T>(dir: &Path, write: impl FnOnce(&mut File) -> io::Result<T>) -> Result<(Temp, T)> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    loop {
        let path = dir.join(format!(
            ".store-{}-{}.tmp",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut f = match File::create_new(&path) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            r => r.at(&path)?,
        };
        let temp = Temp(path);
        step()?;
        let value = write(&mut f).at(&temp.0)?;
        step()?;
        f.sync_all().at(&temp.0)?;
        step()?;
        return Ok((temp, value));
    }
}
fn verify(path: &Path, expected: Option<&[u8]>) -> Result<()> {
    local(path)?;
    let bytes = match fs::read(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        r => Some(r.at(path)?),
    };
    if bytes.as_deref() != expected {
        return Err(Error::Changed(path.to_string_lossy().into_owned()));
    }
    Ok(())
}
/// 同じフォルダで同期を済ませ、直前にも原文を確認して入れ替える。
pub fn replace_file(path: &Path, expected: Option<&[u8]>, new: &[u8]) -> Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| Error::Invalid(path.display().to_string()))?;
    verify(path, expected)?;
    let (tmp, ()) = staged(dir, |f| f.write_all(new))?;
    verify(path, expected)?;
    if expected.is_none() {
        publish(&tmp.0, path, |src, dst| fs::hard_link(src, dst))?;
    } else {
        fs::rename(&tmp.0, path).at(path)?;
    }
    #[cfg(unix)]
    {
        drop(tmp);
        sync::directory(dir).at(dir)?;
    }
    step()
}
fn publish(
    tmp: &Path,
    path: &Path,
    link: impl FnOnce(&Path, &Path) -> io::Result<()>,
) -> Result<()> {
    match link(tmp, path) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            Err(Error::Changed(path.display().to_string()))
        }
        Err(_) => {
            verify(path, None)?;
            fs::rename(tmp, path).at(path)
        }
        Ok(()) => Ok(()),
    }
}
#[test]
fn without_hard_links() {
    let folder = super::failures::support::Folder::new();
    let tmp = folder.join("tmp");
    let dest = folder.join("dest");
    fs::write(&tmp, b"a").unwrap();
    publish(&tmp, &dest, |_, _| Err(io::ErrorKind::Unsupported.into())).unwrap();
    fs::write(&tmp, b"b").unwrap();
    assert!(matches!(
        publish(&tmp, &dest, |_, _| Err(io::ErrorKind::Unsupported.into())),
        Err(Error::Changed(_))
    ));
    assert_eq!(fs::read(dest).unwrap(), b"a");
}
fn hash(reader: &mut impl Read, mut out: impl Write) -> io::Result<String> {
    let mut digest = Sha256::new();
    let mut buf = [0; 65536];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        digest.update(&buf[..n]);
        out.write_all(&buf[..n])?;
    }
    use std::fmt::Write as _;
    let mut name = String::with_capacity(64);
    for byte in digest.finalize() {
        write!(&mut name, "{byte:02x}").unwrap();
    }
    Ok(name)
}
fn extension(ext: &str) -> bool {
    !ext.is_empty() && ext.bytes().all(|b| b.is_ascii_alphanumeric())
}
fn blob(n: &str) -> bool {
    n.split_once('.').is_some_and(|(id, ext)| {
        id.len() == 64
            && id
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            && extension(ext)
    })
}
impl Store {
    fn blob_dir(&self, dir: &str) -> Result<PathBuf> {
        valid(dir)?;
        if dir
            .split('/')
            .next()
            .unwrap()
            .eq_ignore_ascii_case(self.layout.workspace)
        {
            return Err(Error::Invalid(dir.into()));
        }
        self.path(dir)
    }
    /// 大きなファイルを同期後に公開し、拡張子付きのファイル名を返す。
    pub fn put_blob(&self, dir: &str, mut reader: impl Read, ext: &str) -> Result<String> {
        if !extension(ext) {
            return Err(Error::Invalid(ext.into()));
        }
        let folder = self.blob_dir(dir)?;
        ensure_dir(&folder)?;
        let (tmp, id) = staged(&folder, |f| hash(&mut reader, f))?;
        let name = format!("{id}.{ext}");
        let _lock = self.acquire()?;
        let dest = self.blob_dir(dir)?.join(&name);
        if local(&dest)?.is_some() {
            let mut existing = File::open(&dest).at(&dest)?;
            if hash(&mut existing, io::sink()).at(&dest)? != id {
                return Err(Error::Corrupt(name));
            }
        } else {
            fs::rename(&tmp.0, &dest).at(&dest)?;
            #[cfg(unix)]
            sync::directory(&folder).at(&folder)?;
        }
        step()?;
        Ok(name)
    }
    /// 現在と控えで使われない直下の照合値名だけを消す。未確定なら見送る。
    /// used には現在、取り消し・やり直し、履歴、未保存の内容が使う名前をすべて含める。
    pub fn sweep_blobs(
        &self,
        dir: &str,
        mut used: BTreeSet<String>,
        references: impl FnOnce(&Files) -> Result<BTreeSet<String>>,
    ) -> Result<usize> {
        let _lock = self.acquire()?;
        if local(&self.path(&self.internal("commit.json"))?)?.is_some() {
            return Ok(0);
        }
        if let Some(prev) = self.backup()? {
            used.extend(references(&prev)?);
        }
        let path = self.blob_dir(dir)?;
        if local(&path)?.is_none() {
            return Ok(0);
        }
        let mut count = 0;
        for entry in fs::read_dir(&path).at(&path)? {
            let e = entry.at(&path)?;
            let Ok(n) = e.file_name().into_string() else {
                continue;
            };
            if !blob(&n) || used.contains(&n) {
                continue;
            }
            let p = e.path();
            let m = p.symlink_metadata().at(&p)?;
            if m.is_file() && !m.is_symlink() {
                fs::remove_file(&p).at(&p)?;
                count += 1;
            }
        }
        Ok(count)
    }
}
