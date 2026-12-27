use super::*;
use crate::history::{Addition, BranchError, Choice, History, Options, Reason, Restored, Target};
impl Store {
    /// 履歴を接続する。記録の失敗は take_warning に残す。
    pub fn history(&mut self, options: Options) -> (History, Choice) {
        let root = self.root.clone();
        let layout = self.layout;
        let h = History::with_lock(
            &self.root.join(self.internal("history")),
            self.root.join(layout.workspace).join("lock"),
            layout.ephemeral,
            options,
            move || Store::empty(&root, layout)?.acquire(),
        );
        let mut choice = Choice::First;
        let result = h
            .check_busy()
            .and_then(|()| self.resume())
            .and_then(|lock| h.open_locked(lock, self.raw(), self.read_state(), &mut choice));
        if choice == Choice::Recorded {
            self.branch = BranchStatus::Recorded
        } else if self.branch != BranchStatus::Newer {
            self.branch = BranchStatus::Unknown
        }
        if let Err(e) = result {
            self.warning = Some(e)
        }
        let auto = h.clone();
        self.on_commit(move |raw| auto.auto(raw).map(|_| ()));
        self.history = Some(h.clone());
        (h, choice)
    }
}
impl History {
    fn check(&self, s: &Store) -> Result<()> {
        if !s.history.as_ref().is_some_and(|h| self.same(h)) {
            return Err(Error::Invalid("history".into()));
        }
        Ok(())
    }

    /// 閉じる直前の形を残す。
    pub fn close(&self, s: &Store) -> Result<()> {
        self.check(s)?;
        self.save(s.raw(), Reason::Auto, None).map(|_| ())
    }
    /// 今の形に名前を付ける。
    pub fn named(&self, s: &Store, name: String) -> Result<String> {
        self.check(s)?;
        self.save(s.raw(), Reason::Named, Some(name))
    }

    /// AI による変更の直前を残す。
    pub fn before_ai(&self, s: &Store) -> Result<String> {
        self.check(s)?;
        self.save(s.raw(), Reason::BeforeAi, None)
    }

    /// 見ていた印を確かめ、原文と案をまとめて戻す。
    pub fn restore(&self, s: &mut Store, seen: &str, id: &str) -> Result<Restored> {
        self.change(s, seen, Target::Restore(id))
    }
    /// 今の形または指定時点から別案を作り、移る。
    pub fn fork(
        &self,
        s: &mut Store,
        seen: &str,
        from: Option<&str>,
        name: String,
    ) -> Result<Restored> {
        self.change(s, seen, Target::Fork(from, name))
    }
    /// 案の末尾へ移る。今の案なら書き込まない。
    pub fn switch(&self, s: &mut Store, seen: &str, id: &str) -> Result<Option<Restored>> {
        self.check(s)?;
        if self.branch().as_deref() == Some(id) {
            return Ok(None);
        }
        self.change(s, seen, Target::Switch(id)).map(Some)
    }
    /// 作品を復旧してから別案の時点と状態の両方を調べる。
    pub fn store_request_status(
        &self,
        s: &mut Store,
        id: &str,
        time: Option<u64>,
    ) -> Result<RequestStatus> {
        self.check(s)?;
        self.check_busy()?;
        let _lock = s.resume()?;
        self.status_locked(s.read_state(), id, time)
    }
    /// 作品を変えず、開いていない案へ一時点を足す。
    pub fn add_to_branch(
        &self,
        s: &mut Store,
        request: Addition<'_>,
    ) -> std::result::Result<Confirmation, BranchError> {
        self.check(s)?;
        self.check_busy()?;
        let _lock = s.resume()?;
        s.validate(request.raw)?;
        if !request.raw.contains_key(s.layout.head) {
            return Err(Error::Invalid(s.layout.head.into()).into());
        }
        self.add_locked(s.read_state()?, request)
    }
    fn change(&self, s: &mut Store, seen: &str, target: Target<'_>) -> Result<Restored> {
        self.check(s)?;
        self.check_busy()?;
        let lock = s.resume()?;
        let state = s.read_state()?;
        let current = s.disk_hashes()?;
        if seen != s.stamp() || current != s.stamps.hashes {
            return Err(s.stamps.stale(seen, &current));
        }

        let mut patch = Patch::new();
        let prepared = self.prepare_locked(lock, s.raw(), state, target, |raw| {
            s.validate(raw)?;
            if !raw.contains_key(s.layout.head) {
                return Err(Error::Corrupt(s.layout.head.into()));
            }

            for k in raw.keys().chain(s.raw().keys()) {
                if raw.get(k) != s.raw().get(k) {
                    patch.insert(k.clone(), raw.get(k).cloned());
                }
            }
            unique(patch.keys())?;
            s.check_disk(&patch)?;

            Ok(())
        })?;
        s.stage_text(&mut patch, prepared.state.clone())?;
        let restored = prepared.restored.clone();
        s.commit_patch(patch, restored.raw.clone())?;
        s.branch = BranchStatus::Recorded;
        s.notify = false;
        if let Err(e) = prepared.done() {
            s.warning = Some(e)
        }
        Ok(restored)
    }
}
