//! 確認用の起動も含め、子孫をまとめて終了する。
use std::{
    io,
    path::Path,
    process::{Child, Command, Stdio},
};
pub(super) struct Tree {
    pub(super) child: Child,
    #[cfg(windows)]
    _job: std::os::windows::io::OwnedHandle,
}
impl Tree {
    pub(super) fn spawn(bin: &std::ffi::OsStr, args: &[String], dir: &Path) -> io::Result<Self> {
        #[cfg(windows)]
        let mut cmd = Command::new(bin);
        #[cfg(unix)]
        let mut cmd = {
            use std::os::unix::process::CommandExt;
            // exec 後も監視役を同じプロセスグループに残す。
            let mut c = Command::new("/bin/sh");
            c.process_group(0).arg("-c").arg(r#"owner=$1; shift; group=$$
 (while kill -0 "$owner" 2>/dev/null; do sleep 1; done; kill -KILL -"$group") </dev/null >/dev/null 2>&1 &
 exec "$@""#).arg("worker").arg(std::process::id().to_string()).arg(bin);
            c
        };
        #[cfg(test)]
        if std::env::var("TEST_JOB_STAGE").as_deref() == Ok("owner") {
            cmd.env("TEST_JOB_STAGE", "child");
        }
        #[cfg(test)]
        let fake;
        #[cfg(test)]
        let args = if dir.join("test-transport").exists() {
            cmd.env("THEO_FAKE_ARGS", serde_json::to_string(args).unwrap());
            fake = ["--exact", "assist::codex::tests::fake", "--nocapture"].map(String::from);
            &fake[..]
        } else {
            args
        };
        cmd.args(args)
            .current_dir(dir)
            .env_remove("CODEX_THREAD_ID")
            .env_remove("CODEX_INTERNAL_ORIGINATOR_OVERRIDE")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        return win::spawn(cmd);
        #[cfg(unix)]
        Ok(Self {
            child: cmd.spawn()?,
        })
    }
    pub(super) fn stop(&mut self) {
        #[cfg(unix)]
        // SAFETY: process_group(0) created a new group led by this child.
        unsafe {
            unsafe extern "C" {
                fn kill(pid: i32, signal: i32) -> i32;
            }
            kill(-(self.child.id() as i32), 9);
        }
        #[cfg(windows)]
        {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }
}
impl Drop for Tree {
    fn drop(&mut self) {
        self.stop()
    }
}
#[cfg(windows)]
mod win {
    use super::*;
    use std::os::windows::{
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    };
    use windows::Win32::{
        Foundation::{HANDLE, INVALID_HANDLE_VALUE},
        System::{Diagnostics::ToolHelp::*, JobObjects::*, Threading::*},
    };
    fn own(h: HANDLE) -> io::Result<OwnedHandle> {
        if h.is_invalid() || h == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the caller transfers a fresh, valid, closeable handle.
        Ok(unsafe { OwnedHandle::from_raw_handle(h.0) })
    }
    pub(super) fn spawn(mut cmd: Command) -> io::Result<Tree> {
        // SAFETY: non-inheritable unnamed job. All pointers below are valid for
        // the synchronous calls and each handle is closed exactly once by its owner.
        unsafe {
            let job = own(CreateJobObjectW(None, None).map_err(io::Error::other)?)?;
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                HANDLE(job.as_raw_handle()),
                JobObjectExtendedLimitInformation,
                (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of_val(&info) as u32,
            )
            .map_err(io::Error::other)?;
            let child = cmd
                .creation_flags((CREATE_NO_WINDOW | CREATE_SUSPENDED).0)
                .spawn()?;
            let tree = Tree { child, _job: job };
            AssignProcessToJobObject(
                HANDLE(tree._job.as_raw_handle()),
                HANDLE(tree.child.as_raw_handle()),
            )
            .map_err(io::Error::other)?;
            let snapshot =
                own(CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0).map_err(io::Error::other)?)?;
            let mut entry = THREADENTRY32 {
                dwSize: std::mem::size_of::<THREADENTRY32>() as u32,
                ..Default::default()
            };
            let mut ok = Thread32First(HANDLE(snapshot.as_raw_handle()), &mut entry);
            while ok.is_ok() {
                if entry.th32OwnerProcessID == tree.child.id() {
                    let thread = own(OpenThread(THREAD_SUSPEND_RESUME, false, entry.th32ThreadID)
                        .map_err(io::Error::other)?)?;
                    match ResumeThread(HANDLE(thread.as_raw_handle())) {
                        u32::MAX => return Err(io::Error::last_os_error()),
                        1 => return Ok(tree),
                        _ => {}
                    }
                }
                ok = Thread32Next(HANDLE(snapshot.as_raw_handle()), &mut entry);
            }
            Err(io::Error::last_os_error())
        }
    }
}
