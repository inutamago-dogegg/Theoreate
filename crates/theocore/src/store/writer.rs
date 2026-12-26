use super::*;
use std::sync::mpsc;
type Job = Box<dyn FnOnce(&mut Store) + Send>;
/// 作品の保存を順に処理するスレッド。
pub struct Writer(mpsc::Sender<Job>);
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
        thread::Builder::new()
            .name("保存".into())
            .spawn(move || {
                for job in rx {
                    job(&mut store);
                }
            })
            .at(Path::new(""))?;
        Ok(Self(tx))
    }
    /// 保存を予約する。
    pub fn save(&self, next: Files) -> Result<Receipt> {
        self.submit(move |s| s.save(next))
    }
    /// 任意の仕事を保存と同じ列に入れる。
    pub fn submit<T: Send + 'static>(
        &self,
        job: impl FnOnce(&mut Store) -> Result<T> + Send + 'static,
    ) -> Result<Receipt<T>> {
        let (tx, rx) = mpsc::channel();
        self.0
            .send(Box::new(move |s| {
                let _ = tx.send(job(s));
            }))
            .map_err(|_| Error::Stopped)?;
        Ok(Receipt(rx))
    }
}
