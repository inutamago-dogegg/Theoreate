use super::*;
use crate::history::{Choice, History, Options, Reason, Restored};
impl Store {
    /// 履歴を接続する。記録の失敗は take_warning に残す。
    pub fn history(&mut self, options: Options) -> (History, Choice) {
        let root = self.root.clone();
        let layout = self.layout;
        let h = History::with_lock(
            &self.root.join(self.internal("history")),
            layout.ephemeral,
            options,
            move || Store::empty(&root, layout)?.acquire(),
        );
        let mut choice = Choice::First;
        let result = h
            .check_busy()
            .and_then(|()| self.resume())
            .and_then(|_lock| h.open_locked(self.raw(), self.read_state(), &mut choice));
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
        self.check(s)?;
        self.check_busy()?;
        let lock = s.resume()?;
        let state = s.read_state()?;
        let current = s.disk_hashes()?;
        if seen != s.stamp() || current != s.stamps.hashes {
            return Err(s.stamps.stale(seen, &current));
        }

        let mut patch = Patch::new();
        let prepared = self.prepare_locked(lock, s.raw(), state, id, |raw| {
            s.validate(raw)?;
            if !raw.contains_key(s.layout.head) {
                return Err(Error::Corrupt(id.into()));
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
