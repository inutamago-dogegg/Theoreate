//! ほかのプログラムが開いているファイルの入れ替えと削除。
use std::{fs, io, path::Path};

/// 途中で落ちても、前か後のどちらかが必ず元の名前で残る入れ替え。
///
/// Windows の `fs::rename` は、検査や索引のプログラムが入れ替え先を開いていると、
/// 相手がすべての共有を許していても断られる。名前だけを一度に付け替える呼び方を先に使う。
pub(crate) fn rename(from: &Path, to: &Path) -> io::Result<()> {
    patient(to, || {
        #[cfg(windows)]
        if posix(from, to).is_ok() {
            return Ok(());
        }
        // 対応していない置き場所や長い名前は、標準の方法に任せる。
        fs::rename(from, to)
    })
}

/// 共有を許さないプログラムが開いている間は、短い間だけやり直す。
/// 書き込み禁止のファイルは待っても変わらないので、すぐに返す。
pub(crate) fn remove(path: &Path) -> io::Result<()> {
    patient(path, || fs::remove_file(path))
}

#[cfg(windows)]
fn posix(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::{
        ffi::OsStrExt,
        fs::OpenOptionsExt,
        io::{AsRawHandle, RawHandle},
    };
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetFileInformationByHandle(
            file: RawHandle,
            class: i32,
            info: *const core::ffi::c_void,
            size: u32,
        ) -> i32;
    }
    // FILE_RENAME_INFO の先頭。この直後に名前が続く。
    #[repr(C)]
    struct Head {
        flags: u32,
        root: usize,
        bytes: u32,
    }
    const NAME: usize = std::mem::offset_of!(Head, bytes) + 4;
    const DELETE: u32 = 0x0001_0000;
    const SYNCHRONIZE: u32 = 0x0010_0000;
    const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const RENAME_INFO_EX: i32 = 22;
    const REPLACE_AND_POSIX: u32 = 1 | 2;

    let name: Vec<u16> = std::path::absolute(to)?.as_os_str().encode_wide().collect();
    let file = fs::File::options()
        .access_mode(DELETE | SYNCHRONIZE)
        .custom_flags(OPEN_REPARSE_POINT)
        .open(from)?;
    // 末尾に文字の終わりを一つ置く。u64 で確保して並びをそろえる。
    let size = (NAME + (name.len() + 1) * 2).max(size_of::<Head>());
    let mut info = vec![0u64; size.div_ceil(8)];
    let start = info.as_mut_ptr().cast::<u8>();
    // SAFETY: info は Head と名前の全体を収める大きさで、8バイト境界にある。
    // file は呼び出しの間ずっと開いている。
    let done = unsafe {
        start.cast::<Head>().write(Head {
            flags: REPLACE_AND_POSIX,
            root: 0,
            bytes: (name.len() * 2) as u32,
        });
        std::ptr::copy_nonoverlapping(name.as_ptr().cast::<u8>(), start.add(NAME), name.len() * 2);
        SetFileInformationByHandle(
            file.as_raw_handle(),
            RENAME_INFO_EX,
            start.cast(),
            size as u32,
        )
    };
    if done == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn patient(path: &Path, mut work: impl FnMut() -> io::Result<()>) -> io::Result<()> {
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
        os::windows::fs::OpenOptionsExt,
        thread,
        time::{Duration, Instant},
    };

    #[test]
    fn passes_a_sharing_program_and_waits_for_others() {
        let dir = std::env::temp_dir().join(format!("theo-patient-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let (tmp, file) = (dir.join("tmp"), dir.join("file"));
        fs::write(&file, "前").unwrap();
        fs::write(&tmp, "後").unwrap();
        // すべての共有を許して開いている相手は、待たずに越えられる。
        let shared = fs::File::options()
            .read(true)
            .share_mode(7)
            .open(&file)
            .unwrap();
        let start = Instant::now();
        rename(&tmp, &file).unwrap();
        assert!(start.elapsed() < Duration::from_millis(400));
        assert_eq!(fs::read_to_string(&file).unwrap(), "後");
        assert!(!tmp.exists());
        drop(shared);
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
        let swap = || rename(&tmp, &file);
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
        assert_eq!(fs::read_to_string(&file).unwrap(), "後");
        fs::set_permissions(&file, original).unwrap();
        fs::remove_dir_all(dir).unwrap();
    }
}
