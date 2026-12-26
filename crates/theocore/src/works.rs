//! 作品の名前、置き場所、一覧、ごみ箱、設定。
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::HashSet,
    fs,
    io::{self, ErrorKind, Write},
    path::{Component, Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
mod bin;
pub use bin::{MoveIssue, MoveJob, Ticket};
#[cfg(test)]
mod tests;

/// 作品名を使えない理由。
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum NameIssue {
    Empty,
    Invalid(char),
    Trailing,
    Reserved,
    TooLong,
}
/// 名前を変更せずに調べる。
pub fn check_name(name: &str) -> Result<(), NameIssue> {
    use NameIssue::*;
    if name.trim().is_empty() {
        return Err(Empty);
    }
    if let Some(c) = name
        .chars()
        .find(|c| c.is_control() || r#"\/:*?"<>|"#.contains(*c))
    {
        return Err(Invalid(c));
    }
    if name.ends_with('.') || name.ends_with(char::is_whitespace) {
        return Err(Trailing);
    }
    if name.len() > 240 {
        return Err(TooLong);
    }
    let first = name
        .split('.')
        .next()
        .unwrap()
        .trim_end()
        .to_ascii_uppercase();
    if matches!(
        first.as_str(),
        "NUL" | "CON" | "PRN" | "AUX" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|p| {
        first
            .strip_prefix(p)
            .is_some_and(|v| matches!(v, "¹" | "²" | "³") || matches!(v.parse::<u8>(), Ok(1..=9)))
    }) {
        return Err(Reserved);
    }
    Ok(())
}
/// 保存先を使えない理由。
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum PlaceIssue {
    InvalidPath,
    Missing,
    NotDirectory,
    NotWritable,
}
/// 同名があるときだけ候補を添える。上限に達したら候補はない。
#[derive(Default, Debug)]
pub struct Inspection {
    pub name: Option<NameIssue>,
    pub parent: Option<PlaceIssue>,
    pub duplicate: bool,
    pub suggestion: Option<String>,
}
fn stamp() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
}
fn names(parent: &Path) -> io::Result<HashSet<String>> {
    fs::read_dir(parent)?
        .map(|e| Ok(e?.file_name().to_string_lossy().to_lowercase()))
        .collect()
}
fn available(taken: &HashSet<String>, stem: &str) -> Option<String> {
    if !taken.contains(&stem.to_lowercase()) {
        return Some(stem.into());
    }
    for n in 2..=taken.len() + 1 {
        let candidate = format!("{stem} {n}");
        if candidate.len() > 240 {
            return None;
        }
        if !taken.contains(&candidate.to_lowercase()) {
            return Some(candidate);
        }
    }
    None
}
/// 名前の候補を探せない理由。
#[derive(Debug, PartialEq, Eq)]
pub enum UniqueIssue {
    Name(NameIssue),
    Read(ErrorKind),
    NoRoom,
}
/// 元の名前か、2から始まる最初の空き番号を返す。
pub fn unique(parent: &Path, stem: &str) -> Result<String, UniqueIssue> {
    check_name(stem).map_err(UniqueIssue::Name)?;
    available(
        &names(parent).map_err(|e| UniqueIssue::Read(e.kind()))?,
        stem,
    )
    .ok_or(UniqueIssue::NoRoom)
}
fn place(parent: &Path, allow_missing: bool, prefix: &str) -> Result<HashSet<String>, PlaceIssue> {
    use PlaceIssue::*;
    if !parent.is_absolute() || parent.components().any(|c| c == Component::ParentDir) {
        return Err(InvalidPath);
    }
    let mut base = parent;
    loop {
        match fs::metadata(base) {
            Ok(m) if m.is_dir() => break,
            Ok(_) => return Err(NotDirectory),
            Err(e) if e.kind() == ErrorKind::NotFound && allow_missing => {
                base = base.parent().ok_or(Missing)?
            }
            Err(e) if e.kind() == ErrorKind::NotFound => return Err(Missing),
            Err(e) if e.kind() == ErrorKind::NotADirectory => return Err(NotDirectory),
            Err(_) => return Err(NotWritable),
        }
    }
    let probe = format!("{prefix}-{}-{}", std::process::id(), stamp());
    check_name(&probe).map_err(|_| InvalidPath)?;
    let probe = base.join(probe);
    fs::create_dir(&probe)
        .and_then(|()| fs::remove_dir(probe))
        .map_err(|_| NotWritable)?;
    if base == parent {
        names(parent).map_err(|_| NotWritable)
    } else {
        Ok(HashSet::new())
    }
}
/// 既定の保存先は未作成でも最寄りの親で書き込みを試せる。
pub fn inspect(parent: &Path, name: &str, allow_missing: bool, prefix: &str) -> Inspection {
    let mut result = Inspection {
        name: check_name(name).err(),
        ..Default::default()
    };
    match place(parent, allow_missing, prefix) {
        Err(e) => result.parent = Some(e),
        Ok(taken) if result.name.is_none() && taken.contains(&name.to_lowercase()) => {
            result.duplicate = true;
            result.suggestion = available(&taken, name)
        }
        _ => (),
    }
    result
}
/// 最近の作品。last は最終編集時刻。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub last: u64,
}
impl Entry {
    /// いずれの目印も見つからないか調べる。
    pub fn missing(&self, markers: &[&str]) -> bool {
        !markers.iter().any(|m| self.path.join(m).is_file())
    }
}
/// 再度開いた作品の編集時刻を保って先頭に移す。
pub fn opened(recent: &mut Vec<Entry>, mut entry: Entry) {
    if let Some(old) = recent.iter().find(|e| e.path == entry.path) {
        entry.last = old.last
    }
    remove(recent, &entry.path);
    recent.insert(0, entry)
}
/// 保存後の作品名と編集時刻を反映する。
pub fn update(recent: &mut [Entry], path: &Path, name: String, last: u64) {
    if let Some(e) = recent.iter_mut().find(|e| e.path == path) {
        e.name = name;
        e.last = last
    }
}
/// 一覧からだけ外す。
pub fn remove(recent: &mut Vec<Entry>, path: &Path) {
    recent.retain(|e| e.path != path)
}
/// 探し直した作品を重複なく先頭に置く。
pub fn relocate(recent: &mut Vec<Entry>, old: &Path, entry: Entry) {
    if old != entry.path {
        remove(recent, old)
    }
    opened(recent, entry)
}
/// 設定を読み、破損時は退避先も返す。
pub fn load_settings<T: Default + DeserializeOwned>(
    file: &Path,
) -> Result<(T, Option<PathBuf>), ErrorKind> {
    let data = match fs::read(file) {
        Ok(d) => d,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok((T::default(), None)),
        Err(e) => return Err(e.kind()),
    };
    if let Ok(v) = serde_json::from_slice(&data) {
        return Ok((v, None));
    }
    let backup = file.with_file_name(format!("settings.broken-{}.json", stamp()));
    drop(fs::File::create_new(&backup).map_err(|e| e.kind())?);
    if let Err(e) = fs::rename(file, &backup) {
        let _ = fs::remove_file(backup);
        return Err(e.kind());
    }
    Ok((T::default(), Some(backup)))
}
/// 同じフォルダで書き終えてから設定を入れ替える。
pub fn save_settings<T: Serialize>(file: &Path, value: &T) -> Result<(), ErrorKind> {
    let bytes = serde_json::to_vec_pretty(value).map_err(|_| ErrorKind::InvalidData)?;
    let tmp = file.with_file_name(format!(".settings-{}-{}.tmp", std::process::id(), stamp()));
    let mut f = fs::File::create_new(&tmp).map_err(|e| e.kind())?;
    let written = f.write_all(&bytes).and_then(|()| f.sync_all());
    drop(f);
    written.and_then(|()| fs::rename(&tmp, file)).map_err(|e| {
        let _ = fs::remove_file(tmp);
        e.kind()
    })
}
fn checked(path: &Path) -> io::Result<fs::Metadata> {
    let m = path.symlink_metadata()?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return Err(ErrorKind::Unsupported.into());
        }
    }
    if !m.is_dir() && !m.is_file() {
        return Err(ErrorKind::Unsupported.into());
    }
    Ok(m)
}
fn copy_tree(from: &Path, to: &Path, skip: &dyn Fn(&Path) -> bool) -> io::Result<()> {
    for item in fs::read_dir(from)? {
        let item = item?;
        let src = item.path();
        let dst = to.join(item.file_name());
        if checked(&src)?.is_dir() {
            fs::create_dir(&dst)?;
            copy_tree(&src, &dst, skip)?
        } else if !skip(&src) {
            let mut file = fs::File::create_new(dst)?;
            io::copy(&mut fs::File::open(src)?, &mut file)?;
        }
    }
    Ok(())
}
/// 新規フォルダへ複製する。除外判定には元ファイルのパスを渡す。
pub fn duplicate(from: &Path, to: &Path, skip: impl Fn(&Path) -> bool) -> Result<(), ErrorKind> {
    if !checked(from).map_err(|e| e.kind())?.is_dir() {
        return Err(ErrorKind::NotADirectory);
    }
    let parent = to.parent().ok_or(ErrorKind::InvalidInput)?;
    let base = if parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        parent
    };
    if base
        .canonicalize()
        .map_err(|e| e.kind())?
        .starts_with(from.canonicalize().map_err(|e| e.kind())?)
    {
        return Err(ErrorKind::InvalidInput);
    }
    fs::create_dir(to).map_err(|e| e.kind())?;
    copy_tree(from, to, &skip).map_err(|e| {
        let _ = fs::remove_dir_all(to);
        e.kind()
    })
}
