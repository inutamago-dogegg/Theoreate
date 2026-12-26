use super::*;
use std::{sync::mpsc, time::Duration};
#[cfg(windows)]
#[path = "windows_bin.rs"]
mod windows_bin;

/// ごみ箱への移動または復元に失敗した理由。
#[derive(Debug, PartialEq, Eq)]
pub enum MoveIssue {
    TooBig,
    Unavailable,
    TooLong,
    Denied,
    Other,
    Occupied,
    MissingMarker,
}
impl From<io::Error> for MoveIssue {
    fn from(e: io::Error) -> Self {
        match e.kind() {
            ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => Self::Denied,
            ErrorKind::InvalidFilename => Self::TooLong,
            _ => Self::Other,
        }
    }
}
/// ごみ箱から元の場所へ戻すための控え。
#[derive(Debug)]
pub struct Ticket {
    path: PathBuf,
    #[cfg(not(target_os = "macos"))]
    item: trash::TrashItem,
    #[cfg(target_os = "macos")]
    item: PathBuf,
}
impl Ticket {
    /// 同名がない場合だけ戻し、作品の目印を確認する。
    pub fn restore(&self, markers: &[&str]) -> Result<(), MoveIssue> {
        let parent = self.path.parent().ok_or(MoveIssue::Other)?;
        let name = self.path.file_name().ok_or(MoveIssue::Other)?;
        if names(parent)?.contains(&name.to_string_lossy().to_lowercase()) {
            return Err(MoveIssue::Occupied);
        }
        #[cfg(not(target_os = "macos"))]
        trash::os_limited::restore_all([self.item.clone()]).map_err(|_| MoveIssue::Other)?;
        #[cfg(target_os = "macos")]
        fs::rename(&self.item, &self.path)?;
        if markers.iter().any(|m| self.path.join(m).is_file()) {
            Ok(())
        } else {
            Err(MoveIssue::MissingMarker)
        }
    }
}
type Outcome = Result<Option<Ticket>, MoveIssue>;
/// 別スレッドの移動処理。結果は一度だけ受け取る。
pub struct MoveJob {
    done: mpsc::Receiver<Outcome>,
}
impl MoveJob {
    /// OSのごみ箱へ送る。
    pub fn start(path: PathBuf) -> Self {
        Self::with(path, send)
    }
    /// 移動処理を指定して開始する。
    pub fn with(path: PathBuf, action: impl FnOnce(&Path) -> Outcome + Send + 'static) -> Self {
        let (tx, done) = mpsc::channel();
        let _ = std::thread::Builder::new().spawn(move || {
            let _ = tx.send(move_folder(&path, action));
        });
        Self { done }
    }
    /// 未完了なら待たずに None を返す。
    pub fn poll(&self) -> Option<Outcome> {
        self.wait(Duration::ZERO)
    }
    /// 指定時間内に完了しなければ None を返す。
    pub fn wait(&self, timeout: Duration) -> Option<Outcome> {
        match self.done.recv_timeout(timeout) {
            Ok(v) => Some(v),
            Err(mpsc::RecvTimeoutError::Timeout) => None,
            Err(_) => Some(Err(MoveIssue::Other)),
        }
    }
}
fn move_folder(path: &Path, action: impl FnOnce(&Path) -> Outcome) -> Outcome {
    if !path.is_absolute()
        || path.file_name().is_none()
        || path.components().any(|c| c == Component::ParentDir)
        || !checked(path)?.is_dir()
    {
        return Err(MoveIssue::Other);
    }
    let result = action(path);
    if result.is_err()
        && matches!(path.symlink_metadata(), Err(e) if e.kind() == ErrorKind::NotFound)
    {
        return Ok(None);
    }
    result
}
#[cfg(windows)]
fn send(path: &Path) -> Outcome {
    Ok(windows_bin::send(path)
        .map_err(|e| windows_bin::cause(&e))?
        .map(|item| Ticket {
            path: path.into(),
            item,
        }))
}
#[cfg(not(any(windows, target_os = "macos")))]
fn send(path: &Path) -> Outcome {
    let matching = || {
        trash::os_limited::list().map(|items| {
            items
                .into_iter()
                .filter(|i| i.original_path() == path)
                .collect::<Vec<_>>()
        })
    };
    let prior = matching().map_err(|_| MoveIssue::Unavailable)?;
    trash::delete(path).map_err(|_| MoveIssue::Other)?;
    let Ok(after) = matching() else {
        return Ok(None);
    };
    let mut added = after
        .into_iter()
        .filter(|i| !prior.iter().any(|old| old.id == i.id));
    Ok(match (added.next(), added.next()) {
        (Some(item), None) => Some(Ticket {
            path: path.into(),
            item,
        }),
        _ => None,
    })
}
#[cfg(target_os = "macos")]
fn send(path: &Path) -> Outcome {
    let output=std::process::Command::new("/usr/bin/osascript").args(["-l","JavaScript","-e",r#"function run(args){
 ObjC.import('Foundation');
 const dest=Ref();
 if(!$.NSFileManager.defaultManager.trashItemAtURLResultingItemURLError($.NSURL.fileURLWithPath(args[0]),dest,null))throw Error("trash");
 return ObjC.unwrap(dest[0].path);
 }"#,"--"]).arg(path).output()?;
    if !output.status.success() {
        return Err(MoveIssue::Other);
    }
    let value = String::from_utf8(output.stdout).map_err(|_| MoveIssue::Other)?;
    let item = PathBuf::from(value.strip_suffix('\n').unwrap_or(&value));
    Ok(item.is_absolute().then(|| Ticket {
        path: path.into(),
        item,
    }))
}
