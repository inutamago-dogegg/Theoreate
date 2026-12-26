use super::*;
use std::{
    io::{self, Read, Write},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};
#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix as os;
#[cfg(windows)]
mod win;
#[cfg(windows)]
use win as os;

pub(super) const LIMIT: usize = 4 * 1024 * 1024;
const WAIT: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(3);
fn key(path: &Path) -> Result<String> {
    let mut digest = Sha256::new();
    digest.update(os::user()?.as_bytes());
    digest.update([0]);
    digest.update(path.as_os_str().as_encoded_bytes());
    use std::fmt::Write as _;
    let mut hex = String::with_capacity(64);
    for b in digest.finalize() {
        write!(hex, "{b:02x}").unwrap()
    }
    Ok(hex)
}
fn canonical(path: &Path) -> Result<PathBuf> {
    let p = path.canonicalize().map_err(|e| {
        if e.kind() == io::ErrorKind::PermissionDenied {
            Error::Denied
        } else {
            Error::Missing
        }
    })?;
    if !p.is_dir() {
        return Err(Error::Missing);
    }
    Ok(p)
}
fn transfer(
    mut bytes: &mut [u8],
    end: Instant,
    mut f: impl FnMut(&mut [u8]) -> io::Result<usize>,
) -> Result<()> {
    while !bytes.is_empty() {
        if Instant::now() >= end {
            return Err(Error::Timeout);
        }
        match f(bytes) {
            Ok(0) => return Err(Error::Disconnected),
            Ok(n) => bytes = &mut bytes[n..],
            Err(e)
                if e.kind() == io::ErrorKind::WouldBlock
                    || cfg!(windows) && e.raw_os_error() == Some(232) =>
            {
                thread::sleep(POLL)
            }
            Err(_) => return Err(Error::Disconnected),
        }
    }
    Ok(())
}
fn send(s: &mut os::Stream, v: &impl Serialize) -> Result<()> {
    let mut data = serde_json::to_vec(v).map_err(|_| Error::invalid("json"))?;
    if data.len() > LIMIT {
        return Err(Error::invalid("length"));
    }
    let end = Instant::now() + WAIT;
    transfer(&mut (data.len() as u32).to_le_bytes(), end, |b| s.write(b))?;
    transfer(&mut data, end, |b| s.write(b))
}
fn receive<V: serde::de::DeserializeOwned>(s: &mut os::Stream) -> Result<V> {
    let end = Instant::now() + WAIT;
    let mut size = [0; 4];
    transfer(&mut size, end, |b| os::read(s, b))?;
    let n = u32::from_le_bytes(size) as usize;
    if n > LIMIT {
        return Err(Error::invalid("length"));
    }
    let mut data = vec![0; n];
    transfer(&mut data, end, |b| os::read(s, b))?;
    serde_json::from_slice(&data).map_err(|_| Error::invalid("json"))
}
type Active = Arc<Mutex<Option<String>>>;
struct Job {
    request: Request,
    reply: mpsc::Sender<Result<Value>>,
    until: Instant,
}
fn serve(s: &mut os::Stream, tx: mpsc::SyncSender<Job>, active: Active) -> Result<Value> {
    let request = receive(s)?;
    if let Request::Status { request: id } = &request
        && active.lock().unwrap().as_ref() == Some(id)
    {
        return Ok(json!({"status":"running"}));
    }
    let (reply, rx) = mpsc::channel();
    tx.try_send(Job {
        request,
        reply,
        until: Instant::now() + WAIT,
    })
    .map_err(|_| Error::Busy)?;
    rx.recv_timeout(WAIT).map_err(|_| Error::Timeout)?
}
/// 作品を開く間だけ保持する窓口。編集状態を閉じてから破棄する。
pub struct Owner {
    rx: mpsc::Receiver<Job>,
    active: Active,
    stop: Arc<AtomicBool>,
    listener: Option<thread::JoinHandle<os::Listener>>,
}
impl Owner {
    /// 所有者がいれば指定時間まで待つ。取得するまで作品を開かない。
    pub fn acquire(work: &Path, wait: Duration) -> Result<Self> {
        let name = key(&canonical(work)?)?;
        let start = Instant::now();
        let mut socket = loop {
            match os::Listener::bind(&name) {
                Err(Error::Busy) if start.elapsed() < wait => thread::sleep(POLL),
                other => break other?,
            }
        };
        let (tx, rx) = mpsc::sync_channel(32);
        let active = Active::default();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let current = active.clone();
        let listener = thread::Builder::new()
            .spawn(move || {
                let mut workers = Vec::<thread::JoinHandle<()>>::new();
                while !flag.load(Ordering::Acquire) {
                    workers.retain(|w| !w.is_finished());
                    if workers.len() < 32
                        && let Some(mut stream) = socket.accept()
                    {
                        let sender = tx.clone();
                        let running = current.clone();
                        if let Ok(w) = thread::Builder::new().spawn(move || {
                            let result = serve(&mut stream, sender, running);
                            if let Err(e) = send(&mut stream, &result)
                                && matches!(e, Error::Invalid { .. })
                            {
                                let _ = send(&mut stream, &Result::<Value>::Err(e));
                            }
                            // Windows では最後のハンドルを閉じる前に相手の読み取りを待つ。
                            #[cfg(windows)]
                            let _ = transfer(&mut [0], Instant::now() + WAIT, |b| {
                                os::read(&mut stream, b)
                            });
                        }) {
                            workers.push(w)
                        }
                    } else {
                        thread::sleep(POLL)
                    }
                }
                socket
            })
            .map_err(|_| Error::Busy)?;
        Ok(Self {
            rx,
            active,
            stop,
            listener: Some(listener),
        })
    }
    fn run<T: Tool>(&self, tool: &mut T, r: &Request) -> Result<Value> {
        if let Request::Change { request, .. } = r {
            *self.active.lock().unwrap() = Some(request.clone())
        }
        let result = execute(tool, r);
        *self.active.lock().unwrap() = None;
        result
    }
    /// 呼び出したスレッドで待ち行列の先頭を一件処理する。
    pub fn poll<T: Tool>(&self, tool: &mut T, wait: Duration) -> bool {
        let Ok(job) = self.rx.recv_timeout(wait) else {
            return false;
        };
        if Instant::now() < job.until {
            let _ = job.reply.send(self.run(tool, &job.request));
        }
        true
    }
}
impl Drop for Owner {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.listener.take() {
            let _ = handle.join();
        }
    }
}
/// 所有者へ転送し、不在時だけ一時的に作品を開く。送信後は自動再送しない。
pub fn route<T: Tool>(work: &Path, r: &Request) -> Result<Value> {
    let path = canonical(work)?;
    let name = key(&path)?;
    let start = Instant::now();
    loop {
        match os::connect(&name) {
            Ok(mut stream) => {
                send(&mut stream, r)?;
                let result = receive(&mut stream)?;
                #[cfg(windows)]
                let _ = stream.write_all(&[1]);
                return result;
            }
            Err(Error::Busy) => {}
            Err(e) => return Err(e),
        }
        match Owner::acquire(&path, Duration::ZERO) {
            Ok(owner) => {
                let mut tool = T::open(&path)?;
                let result = owner.run(&mut tool, r);
                while owner.poll(&mut tool, Duration::from_millis(35)) && start.elapsed() < WAIT {}
                return result;
            }
            Err(Error::Busy) if start.elapsed() < WAIT => thread::sleep(POLL),
            Err(e) => return Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn isolation() {
        let path =
            std::env::temp_dir().join(format!("bridge-isolation-{}-{}", std::process::id(), now()));
        std::fs::create_dir(&path).unwrap();
        let owner = Owner::acquire(&path, Duration::ZERO).unwrap();
        let name = key(&canonical(&path).unwrap()).unwrap();
        let connect = || {
            let start = Instant::now();
            loop {
                if let Ok(s) = os::connect(&name) {
                    break s;
                }
                assert!(start.elapsed() < WAIT);
                thread::sleep(POLL)
            }
        };
        let mut stalled = connect();
        stalled.write_all(&[2]).unwrap();
        let mut cut = connect();
        cut.write_all(&[5, 0, 0, 0, 1]).unwrap();
        drop(cut);
        for bytes in [vec![1, 0, 0, 0, b'{'], vec![255; 4]] {
            let mut stream = connect();
            stream.write_all(&bytes).unwrap();
            let e: Result<Value> = receive(&mut stream).unwrap();
            assert!(matches!(e, Err(Error::Invalid { .. })));
        }
        assert!(matches!(
            Owner::acquire(&path, Duration::ZERO),
            Err(Error::Busy)
        ));
        drop(stalled);
        drop(owner);
        std::fs::remove_dir(&path).unwrap();
    }
}
