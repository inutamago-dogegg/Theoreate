use super::*;
use std::sync::mpsc;
type Make = Box<dyn FnOnce() -> Result<Files> + Send>;
type Reply = mpsc::Sender<Result<()>>;

enum Job {
    Once(Box<dyn FnOnce(&mut Store) + Send>),
    Latest(Make, Reply),
}

fn copy_error(error: &Error) -> Error {
    use Error::*;
    let copy_io = |e: &io::Error| {
        e.raw_os_error().map_or_else(
            || io::Error::new(e.kind(), e.to_string()),
            io::Error::from_raw_os_error,
        )
    };
    match error {
        RequestMismatch => RequestMismatch,
        RequestTooLarge => RequestTooLarge,
        RequestExpired => RequestExpired,
        Stale { current, changed } => Stale {
            current: current.clone(),
            changed: changed.clone(),
        },
        Changed(n) => Changed(n.clone()),
        Invalid(n) => Invalid(n.clone()),
        Unknown(n) => Unknown(n.clone()),
        Link(p) => Link(p.clone()),
        Busy(p, e) => Busy(p.clone(), copy_io(e)),
        Missing(p, e) => Missing(p.clone(), copy_io(e)),
        Corrupt(n) => Corrupt(n.clone()),
        Newer(n) => Newer(n.clone()),
        Full(p, e) => Full(p.clone(), copy_io(e)),
        Denied(p, e) => Denied(p.clone(), copy_io(e)),
        Io(p, e) => Io(p.clone(), copy_io(e)),
        Stopped => Stopped,
    }
}

fn save_group(store: &mut Store, mut saves: Vec<(Make, Reply)>) {
    let mut failed = Vec::new();
    while let Some((make, tx)) = saves.pop() {
        match make() {
            Ok(files) => {
                let result = store.save(files);
                for (_, skipped) in saves {
                    let _ = skipped.send(result.as_ref().map(|_| ()).map_err(copy_error));
                }
                let _ = tx.send(result);
                break;
            }
            Err(e) => failed.push((tx, e)),
        }
    }
    for (tx, e) in failed.into_iter().rev() {
        let _ = tx.send(Err(e));
    }
}

fn run_jobs(store: &mut Store, rx: mpsc::Receiver<Job>) {
    let mut pending = None;
    let mut count = 0;
    while let Some(job) = pending.take().or_else(|| rx.recv().ok()) {
        count += 1;
        match job {
            Job::Once(run) => run(store),
            Job::Latest(make, tx) => {
                let mut saves = vec![(make, tx)];
                for next in rx.try_iter() {
                    match next {
                        Job::Latest(make, tx) => saves.push((make, tx)),
                        Job::Once(_) => {
                            pending = Some(next);
                            break;
                        }
                    }
                }
                count += saves.len() - 1;
                save_group(store, saves);
            }
        }
        if store.notify && count < MAX_BATCH {
            pending = pending.or_else(|| rx.try_recv().ok());
            if pending.is_some() {
                continue;
            }
        }
        store.flush_hook();
        count = 0;
    }
}
/// 作品の保存を順に処理するスレッド。
pub struct Writer(mpsc::Sender<Job>, thread::JoinHandle<Result<()>>);
// 短い連続保存をまとめつつ、読み取りだけが続いても32件ごとに通知の機会を作る。
const MAX_BATCH: usize = 32;
/// 一度だけ受け取れる仕事の結果。
#[must_use]
pub struct Receipt<T = ()>(mpsc::Receiver<Result<T>>);
impl<T> Receipt<T> {
    /// 処理の終了を待つ。
    pub fn wait(self) -> Result<T> {
        self.0.recv().map_err(|_| Error::Stopped)?
    }
    /// 未完了なら None を返す。
    pub fn poll(&self) -> Result<Option<T>> {
        match self.0.try_recv() {
            Ok(r) => r.map(Some),
            Err(mpsc::TryRecvError::Empty) => Ok(None),
            Err(_) => Err(Error::Stopped),
        }
    }
}
impl Writer {
    /// 保存の受付を始める。
    pub fn start(mut store: Store) -> Result<Self> {
        let (tx, rx) = mpsc::channel::<Job>();
        store.queued = true;
        let handle = thread::Builder::new()
            .name("保存".into())
            .spawn(move || {
                run_jobs(&mut store, rx);
                #[cfg(feature = "history")]
                if let Some(history) = store.history.clone()
                    && let Err(e) = history.close(&store)
                {
                    store.warn(e);
                }
                store.take_warning().map_or(Ok(()), Err)
            })
            .at(Path::new(""))?;
        Ok(Self(tx, handle))
    }
    /// 受付を閉じて最後の通知まで待ち、未取得の警告があれば返す。
    pub fn close(self) -> Result<()> {
        drop(self.0);
        self.1.join().map_err(|_| Error::Stopped)?
    }
    /// 保存を予約する。
    pub fn save(&self, next: Files) -> Result<Receipt> {
        self.submit(move |s| s.save(next))
    }
    /// 打つたびの保存に使う。連続した未着手分は新しい順に作り、最初に作れた形だけを書く。
    /// 飛ばした分にも書き終えてから同じ結果を返す。作成に失敗した分はその失敗を返す。
    pub fn save_latest(
        &self,
        make: impl FnOnce() -> Result<Files> + Send + 'static,
    ) -> Result<Receipt> {
        let (tx, rx) = mpsc::channel();
        self.0
            .send(Job::Latest(Box::new(make), tx))
            .map_err(|_| Error::Stopped)?;
        Ok(Receipt(rx))
    }
    /// 任意の仕事を保存と同じ列に入れる。
    pub fn submit<T: Send + 'static>(
        &self,
        job: impl FnOnce(&mut Store) -> Result<T> + Send + 'static,
    ) -> Result<Receipt<T>> {
        let (tx, rx) = mpsc::channel();
        self.0
            .send(Job::Once(Box::new(move |s| {
                let _ = tx.send(job(s));
            })))
            .map_err(|_| Error::Stopped)?;
        Ok(Receipt(rx))
    }
}
