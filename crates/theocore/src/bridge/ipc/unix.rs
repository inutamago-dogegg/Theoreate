use super::*;
use std::{
    fs::{self, File},
    os::{
        fd::AsRawFd,
        unix::{
            fs::{DirBuilderExt, MetadataExt},
            net::{UnixListener, UnixStream},
        },
    },
};
pub(super) type Stream = UnixStream;
pub(super) fn read(s: &mut Stream, data: &mut [u8]) -> io::Result<usize> {
    s.read(data)
}
unsafe extern "C" {
    fn geteuid() -> u32;
}
pub(super) fn user() -> Result<String> {
    Ok(unsafe { geteuid() }.to_string())
}
fn location(name: &str) -> Result<PathBuf> {
    let dir = PathBuf::from(format!("/tmp/theocore-{}", user()?));
    if let Err(e) = fs::DirBuilder::new().mode(0o700).create(&dir)
        && e.kind() != io::ErrorKind::AlreadyExists
    {
        return Err(Error::Denied);
    }
    let m = dir.symlink_metadata().map_err(|_| Error::Denied)?;
    if !m.is_dir() || m.uid() != unsafe { geteuid() } || m.mode() & 0o077 != 0 {
        return Err(Error::Denied);
    }
    Ok(dir.join(name))
}
#[cfg(any(target_os = "linux", target_os = "android"))]
fn same(s: &Stream) -> bool {
    unsafe extern "C" {
        fn getsockopt(fd: i32, level: i32, opt: i32, data: *mut [u32; 3], len: *mut u32) -> i32;
    }
    let mut cred = [0; 3];
    let mut len = 12;
    unsafe {
        getsockopt(s.as_raw_fd(), 1, 17, &mut cred, &mut len) == 0
            && len == 12
            && cred[1] == geteuid()
    }
}
#[cfg(not(any(target_os = "linux", target_os = "android")))]
fn same(s: &Stream) -> bool {
    unsafe extern "C" {
        fn getpeereid(fd: i32, uid: *mut u32, gid: *mut u32) -> i32;
    }
    let (mut uid, mut gid) = (0, 0);
    unsafe { getpeereid(s.as_raw_fd(), &mut uid, &mut gid) == 0 && uid == geteuid() }
}
fn verify(s: Stream) -> Result<Stream> {
    if !same(&s) {
        return Err(Error::Denied);
    }
    s.set_nonblocking(true).map_err(|_| Error::Disconnected)?;
    Ok(s)
}
pub(super) fn connect(name: &str) -> Result<Stream> {
    let path = location(name)?;
    if !path.exists() {
        return Err(Error::Busy);
    }
    let (tx, rx) = mpsc::channel();
    thread::Builder::new()
        .spawn(move || {
            let _ = tx.send(Stream::connect(path));
        })
        .map_err(|_| Error::Busy)?;
    verify(
        rx.recv_timeout(WAIT)
            .map_err(|_| Error::Timeout)?
            .map_err(|_| Error::Busy)?,
    )
}
pub(super) struct Listener {
    socket: UnixListener,
    path: PathBuf,
    _lock: File,
}
impl Listener {
    pub(super) fn bind(name: &str) -> Result<Self> {
        let path = location(name)?;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path.with_extension("lock"))
            .map_err(|_| Error::Denied)?;
        lock.try_lock().map_err(|_| Error::Busy)?;
        if path.exists() {
            fs::remove_file(&path).map_err(|_| Error::Denied)?
        }
        let socket = UnixListener::bind(&path).map_err(|_| Error::Busy)?;
        socket
            .set_nonblocking(true)
            .map_err(|_| Error::Disconnected)?;
        Ok(Self {
            socket,
            path,
            _lock: lock,
        })
    }
    pub(super) fn accept(&mut self) -> Option<Stream> {
        verify(self.socket.accept().ok()?.0).ok()
    }
}
impl Drop for Listener {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}
