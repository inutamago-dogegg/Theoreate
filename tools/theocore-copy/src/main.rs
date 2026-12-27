#[path = "../../../crates/theocore/tests/common/mod.rs"]
mod common;
use common::*;
use std::{
    collections::BTreeSet,
    fs,
    io::{self, ErrorKind},
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Debug)]
enum Failure {
    Io(ErrorKind),
    Git,
    Dirty,
    Unmanaged,
    Changed(BTreeSet<String>),
    Rollback(PathBuf),
}
impl From<io::Error> for Failure {
    fn from(e: io::Error) -> Self {
        Self::Io(e.kind())
    }
}
fn git(root: &Path, args: &[&str]) -> Result<String, Failure> {
    let output = Command::new("git").current_dir(root).args(args).output()?;
    if !output.status.success() {
        return Err(Failure::Git);
    }
    String::from_utf8(output.stdout).map_err(|_| Failure::Git)
}
fn source(root: &Path) -> Result<Origin, Failure> {
    let dir = root.join("crates/theocore");
    metadata(&root.join("crates"))?;
    let commit = git(root, &["rev-parse", "HEAD"])?;
    if !git(
        root,
        &[
            "status",
            "--porcelain",
            "--untracked-files=all",
            "--ignored",
            "--",
            "crates/theocore",
            ":!crates/theocore/target",
        ],
    )?
    .is_empty()
        || present(&dir.join("ORIGIN.json"))?
    {
        return Err(Failure::Dirty);
    }
    let remote = git(root, &["remote", "get-url", "origin"]).unwrap_or_default();
    let repository = remote
        .trim()
        .trim_end_matches('/')
        .trim_end_matches(".git")
        .rsplit(['/', '\\', ':'])
        .next()
        .filter(|name| !name.is_empty())
        .or_else(|| root.file_name()?.to_str())
        .ok_or(Failure::Git)?;
    Ok(Origin {
        repository: repository.into(),
        commit: commit.trim().into(),
        files: scan(&dir)?,
    })
}
fn present(path: &Path) -> io::Result<bool> {
    match metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}
fn verify(dir: &Path) -> Result<(), Failure> {
    if !present(&dir.join("ORIGIN.json"))? {
        return Err(Failure::Unmanaged);
    }
    let changed = differences(dir, &read(dir)?)?;
    if changed.is_empty() {
        Ok(())
    } else {
        Err(Failure::Changed(changed))
    }
}
fn distribute(src: &Path, repo: &Path, origin: &Origin) -> Result<(), Failure> {
    if !metadata(repo)?.is_dir() {
        return Err(Failure::Unmanaged);
    }
    let parent = repo.join("crates");
    if !present(&parent)? {
        fs::create_dir(&parent)?
    }
    let dest = parent.join("theocore");
    let exists = present(&dest)?;
    if exists {
        verify(&dest)?
    }
    let stage = parent.join(format!(".theocore-copy-{}", std::process::id()));
    fs::create_dir(&stage)?;
    let new = stage.join("new");
    let old = stage.join("old");
    let result = (|| {
        fs::create_dir(&new)?;
        for file in origin.files.keys() {
            let target = new.join(file);
            fs::create_dir_all(target.parent().unwrap())?;
            fs::copy(src.join(file), target)?;
        }
        fs::write(
            new.join("ORIGIN.json"),
            serde_json::to_vec_pretty(origin).map_err(io::Error::from)?,
        )?;
        verify(&new)?;
        if exists {
            verify(&dest)?;
            fs::rename(&dest, &old)?;
        }
        let mut moved_target = false;
        let install = (|| -> Result<(), Failure> {
            if exists {
                verify(&old)?;
                if old.join("target").is_dir() {
                    fs::rename(old.join("target"), new.join("target"))?;
                    moved_target = true;
                }
            }
            fs::rename(&new, &dest)?;
            Ok(())
        })();
        if let Err(error) = install {
            if exists {
                if moved_target && fs::rename(new.join("target"), old.join("target")).is_err() {
                    return Err(Failure::Rollback(stage.clone()));
                }
                if fs::rename(&old, &dest).is_err() {
                    return Err(Failure::Rollback(stage.clone()));
                }
            }
            return Err(error);
        }
        if exists {
            fs::remove_dir_all(&old)?
        }
        Ok(())
    })();
    if !matches!(result, Err(Failure::Rollback(_))) {
        if new.exists() {
            fs::remove_dir_all(new)?
        }
        fs::remove_dir(&stage)?;
    }
    result
}
fn run() -> Result<(), Failure> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [repo] = args.as_slice() else {
        return Err(Failure::Io(ErrorKind::InvalidInput));
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let origin = source(root)?;
    distribute(&root.join("crates/theocore"), Path::new(repo), &origin)
}
fn main() {
    if let Err(e) = run() {
        match e {
            Failure::Changed(paths) => {
                for p in paths {
                    eprintln!("不一致  {p}")
                }
            }
            Failure::Io(kind) => eprintln!("入出力エラー  {kind:?}"),
            Failure::Rollback(p) => eprintln!("復旧用フォルダを残しました  {}", p.display()),
            Failure::Unmanaged => eprintln!("配布元の記録がありません"),
            Failure::Dirty => eprintln!("正本に未コミットの変更または配布元の記録があります"),
            Failure::Git => eprintln!("正本の履歴を確認できません"),
        }
        std::process::exit(1)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refresh_only_verified_copy() {
        let temp = Temp::new();
        let repo = &temp.0;
        let src = repo.join("source");
        fs::create_dir(&src).unwrap();
        fs::write(src.join("old"), "old").unwrap();
        fs::write(repo.join("Cargo.toml"), "keep").unwrap();
        let mut origin = Origin {
            repository: "repo".into(),
            commit: "abc".into(),
            files: scan(&src).unwrap(),
        };
        let dest = repo.join("crates/theocore");
        fs::create_dir_all(&dest).unwrap();
        assert!(matches!(
            distribute(&src, repo, &origin),
            Err(Failure::Unmanaged)
        ));
        fs::remove_dir(&dest).unwrap();
        distribute(&src, repo, &origin).unwrap();
        fs::write(dest.join("old"), "user").unwrap();
        fs::write(dest.join("extra"), "x").unwrap();
        fs::remove_file(src.join("old")).unwrap();
        fs::write(src.join("new"), "new").unwrap();
        origin.files = scan(&src).unwrap();
        assert!(matches!(distribute(&src,repo,&origin),Err(Failure::Changed(p)) if p.len()==2));
        assert_eq!(fs::read(dest.join("old")).unwrap(), b"user");
        fs::write(dest.join("old"), "old").unwrap();
        fs::remove_file(dest.join("extra")).unwrap();
        fs::create_dir(dest.join("target")).unwrap();
        fs::write(dest.join("target/x"), "x").unwrap();
        fs::write(src.join("new"), "changed").unwrap();
        assert!(distribute(&src, repo, &origin).is_err());
        assert!(dest.join("old").exists());
        fs::write(src.join("new"), "new").unwrap();
        distribute(&src, repo, &origin).unwrap();
        assert!(!dest.join("old").exists());
        assert!(dest.join("target/x").exists());
        assert_eq!(read(&dest).unwrap(), origin);
        verify(&dest).unwrap();
        assert_eq!(fs::read(repo.join("Cargo.toml")).unwrap(), b"keep");
    }
}
