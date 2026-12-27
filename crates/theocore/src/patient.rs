//! ほかのプログラムが一瞬だけ開いているファイルの入れ替え。
use std::{io, path::Path};

/// Windows では、検査や索引のプログラムがファイルを開いている間、入れ替えと削除が断られる。
/// 短い間だけやり直す。書き込み禁止のファイルは待っても変わらないので、すぐに返す。
pub(crate) fn patient(path: &Path, mut work: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    #[cfg(windows)]
    {
        use std::time::{Duration, Instant};
        // ERROR_ACCESS_DENIED と ERROR_SHARING_VIOLATION
        const HELD: [Option<i32>; 2] = [Some(5), Some(32)];
        let limit = Instant::now() + Duration::from_millis(500);
        loop {
            match work() {
                Err(e)
                    if HELD.contains(&e.raw_os_error())
                        && Instant::now() < limit
                        && path
                            .symlink_metadata()
                            .map_or(true, |m| m.is_file() && !m.permissions().readonly()) =>
                {
                    std::thread::sleep(Duration::from_millis(10));
                }
                result => return result,
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        work()
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::{
        fs,
        os::windows::fs::OpenOptionsExt,
        thread,
        time::{Duration, Instant},
    };

    #[test]
    fn waits_only_for_a_short_hold() {
        let dir = std::env::temp_dir().join(format!("theo-patient-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let (tmp, file) = (dir.join("tmp"), dir.join("file"));
        fs::write(&file, "前").unwrap();
        fs::write(&tmp, "後").unwrap();
        // 読み取りだけを許して開く。削除と入れ替えは断られる。
        let hold = || {
            fs::File::options()
                .read(true)
                .share_mode(1)
                .open(&file)
                .unwrap()
        };
        let swap = || patient(&file, || fs::rename(&tmp, &file));
        let held = hold();
        assert!(swap().is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "前");
        let release = thread::spawn(move || {
            thread::sleep(Duration::from_millis(100));
            drop(held);
        });
        swap().unwrap();
        release.join().unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "後");

        let original = file.metadata().unwrap().permissions();
        let mut locked = original.clone();
        locked.set_readonly(true);
        fs::set_permissions(&file, locked).unwrap();
        fs::write(&tmp, "次").unwrap();
        let start = Instant::now();
        assert!(swap().is_err());
        assert!(start.elapsed() < Duration::from_millis(400));
        fs::set_permissions(&file, original).unwrap();
        fs::remove_dir_all(dir).unwrap();
    }
}
