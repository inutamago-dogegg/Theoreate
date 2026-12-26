use super::*;
use std::{
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let path = std::env::temp_dir().join(format!(
                "theo-single-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("{e}"),
            }
        }
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap()
    }
}
fn raw(text: &str) -> Files {
    Files::from([("draft".into(), text.into())])
}
fn history(dir: &Path) -> History {
    History::new(
        &dir.join("history"),
        |k| k == "view",
        Options {
            interval: 10,
            now: Arc::new(|| 100),
        },
    )
}
fn child(dir: &Path, action: &str, n: usize) -> Command {
    let mut c = Command::new(std::env::current_exe().unwrap());
    c.args(["--exact", "history::single::worker", "--nocapture"])
        .env("THEO_SINGLE_DIR", dir)
        .env("THEO_SINGLE_ACTION", action)
        .env("THEO_SINGLE_STEP", n.to_string());
    c
}
fn import(h: &History) -> String {
    h.import(&raw("昔"), 20, Reason::Auto, Some("元".into()), "old")
        .unwrap()
}
#[test]
fn worker() {
    let Some(dir) = std::env::var_os("THEO_SINGLE_DIR") else {
        return;
    };
    let dir = PathBuf::from(dir);
    let h = history(&dir);
    let n = std::env::var("THEO_SINGLE_STEP")
        .unwrap()
        .parse::<usize>()
        .unwrap();
    let action = std::env::var("THEO_SINGLE_ACTION").unwrap();
    if action == "write" {
        h.open(&raw("開始"), None).unwrap();
        for i in 0..8 {
            h.save(
                &raw(&format!("{n}-{i}")),
                Reason::Named,
                Some(format!("{n}-{i}")),
            )
            .unwrap();
        }
        return;
    }
    crate::shared::STOP.set(n);
    if action == "import" {
        import(&h);
        return;
    }
    let path = dir.join("draft");
    let old = fs::read(&path).unwrap();
    let (current, state): (Files, Option<String>) = serde_json::from_slice(&old).unwrap();
    h.open(&current, state.as_deref()).unwrap();
    let target = h.reader().unwrap().list()[0].id.clone();
    h.save(&current, Reason::Named, Some("編集".into()))
        .unwrap();
    let p = h.prepare(&current, state.as_deref(), &target).unwrap();
    let bytes = serde_json::to_vec(&(&p.restored.raw, Some(&p.state))).unwrap();
    replace_file(&path, Some(&old), &bytes).unwrap();
    p.done().unwrap();
}
#[test]
fn crash_and_reopen() {
    for action in ["restore", "import"] {
        for n in 1..=100 {
            let dir = Temp::new();
            let h = history(&dir.0);
            h.open(&raw("開始"), None).unwrap();
            let branch = h.branch().unwrap();
            let path = dir.0.join("draft");
            fs::write(
                &path,
                serde_json::to_vec(&(raw("編集"), None::<String>)).unwrap(),
            )
            .unwrap();
            let status = child(&dir.0, action, n).status().unwrap();
            assert!(status.success() || status.code() == Some(83));
            let h = history(&dir.0);
            if action == "import" {
                let id = import(&h);
                assert_eq!(import(&h), id);
                let list = h.reader().unwrap().list();
                assert_eq!(list.len(), 2);
                assert_eq!(list[0].id, id);
                assert_eq!(list[0].label.as_deref(), Some("元"));
                assert_eq!(list[1].id, branch);
            } else {
                let (current, state): (Files, Option<String>) =
                    serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
                let committed = state.is_some();
                assert_eq!(current, raw(if committed { "開始" } else { "編集" }));
                if let Some(text) = &state {
                    assert_eq!(State::parse(text).unwrap().branch(), Some(branch.as_str()));
                }
                h.open(&current, state.as_deref()).unwrap();
                assert_eq!(h.branch(), Some(branch));
                let mut r = h.reader().unwrap();
                let list = r.list();
                assert_eq!(list.len(), if committed { 3 } else { 2 });
                assert_eq!(r.read(&list[1].id, None).unwrap(), raw("編集"));
                assert_eq!(
                    list.last().unwrap().point.as_ref().unwrap().reason == Reason::Restored,
                    committed
                );
                if status.success() {
                    assert!(committed)
                }
            }
            if status.success() {
                assert!(n > 1);
                break;
            }
            assert!(n < 100)
        }
    }
}
#[test]
fn concurrent_processes() {
    let dir = Temp::new();
    let h = history(&dir.0);
    h.open(&raw("開始"), None).unwrap();
    let mut a = child(&dir.0, "write", 1).spawn().unwrap();
    let mut b = child(&dir.0, "write", 2).spawn().unwrap();
    assert!(a.wait().unwrap().success());
    assert!(b.wait().unwrap().success());
    let mut r = h.reader().unwrap();
    let mut labels = BTreeSet::new();
    for entry in r.list() {
        if let Some(label) = entry.label {
            assert_eq!(r.read(&entry.id, None).unwrap(), raw(&label));
            labels.insert(label);
        }
    }
    assert_eq!(labels.len(), 16);
}
#[test]
fn separate_works_and_import_order() {
    let a = Temp::new();
    let b = Temp::new();
    let h = history(&a.0);
    let other = history(&b.0);
    for tool in [&h, &other] {
        tool.open(&raw("開始"), None).unwrap();
    }
    let head = h.branch().unwrap();
    let first = import(&h);
    let older = h
        .import(&raw("古"), 10, Reason::Auto, None, "older")
        .unwrap();
    let tie = h
        .import(&raw("同時"), 20, Reason::Auto, None, "tie")
        .unwrap();
    assert_eq!(h.auto(&raw("編集")).unwrap(), head);
    assert_eq!(
        h.last_stamp().unwrap(),
        Some(stamp(|_| false, &raw("開始")))
    );
    let ai = h.save(&raw("編集"), Reason::BeforeAi, None).unwrap();
    let list = h.reader().unwrap().list();
    assert_eq!(
        list.iter().map(|e| e.id.clone()).collect::<Vec<_>>(),
        [older, first.clone(), tie, head.clone(), ai]
    );
    assert_eq!(
        list[2].point.as_ref().unwrap().parent.as_ref(),
        Some(&first)
    );
    assert_eq!(list[4].point.as_ref().unwrap().parent.as_ref(), Some(&head));
    for i in 0..80 {
        other
            .save(&raw(&i.to_string()), Reason::Auto, None)
            .unwrap();
    }
    let cleanup = History::new(
        &b.0.join("history"),
        |_| false,
        Options {
            interval: 0,
            now: Arc::new(|| 40 * 86_400_000),
        },
    );
    assert!(cleanup.prune(0).unwrap() > 0);
    cleanup.compact().unwrap();
    assert_eq!(h.reader().unwrap().list().len(), 5);
}
#[test]
fn state_and_unknown_branch() {
    let dir = Temp::new();
    let h = history(&dir.0);
    h.open(&raw("開始"), None).unwrap();
    for text in [
        None,
        Some("?"),
        Some(r#"{"format":2}"#),
        Some(r#"{"format":1,"branch":"?","views":{},"requests":[]}"#),
    ] {
        assert_eq!(h.open(&raw("開始"), text).unwrap(), Choice::Matching);
        assert_eq!(
            h.request_status(text, "?", None).unwrap(),
            state::RequestStatus::Unknown
        );
    }
    let id = h.branch().unwrap();
    assert!(matches!(
        h.prepare(&raw("編集"), Some(r#"{"format":2}"#), &id),
        Err(Error::Newer(_))
    ));
    assert_eq!(h.reader().unwrap().list().len(), 1);
}

#[test]
fn saved_request_and_ignored_view() {
    let dir = Temp::new();
    let h = history(&dir.0);
    let mut draft = raw("本文");
    h.open(&draft, None).unwrap();
    let id = h.branch().unwrap();
    draft.insert("view".into(), "表示".into());
    assert_eq!(h.save(&draft, Reason::BeforeAi, None).unwrap(), id);
    let mark = stamp(|k| k == "view", &draft);
    assert_eq!(h.last_stamp().unwrap().as_ref(), Some(&mark));
    let (state, reply) = State::new_record()
        .confirm("1", "body", None, mark, "ok".into())
        .unwrap();
    let text = state.text();
    assert_eq!(
        h.request_status(Some(&text), "1", None).unwrap(),
        state::RequestStatus::Confirmed(reply)
    );
    assert!(matches!(
        State::parse(&text)
            .unwrap()
            .confirm("1", "other", None, String::new(), String::new()),
        Err(Error::RequestMismatch)
    ));
    let mut r = h.reader().unwrap();
    assert!(r.diff(&id, Against::Current(&draft)).unwrap().is_empty());
    assert_eq!(r.read(&id, None).unwrap(), raw("本文"));
}
#[test]
fn imported_points_prune_by_time() {
    let dir = Temp::new();
    let h = history(&dir.0);
    h.open(&raw("今"), None).unwrap();
    let newest = h.import(&raw("二"), 30, Reason::Auto, None, "2").unwrap();
    let old = h.import(&raw("一"), 10, Reason::Auto, None, "1").unwrap();
    let named = import(&h);
    let later = History::new(
        &dir.0.join("history"),
        |_| false,
        Options {
            interval: 0,
            now: Arc::new(|| 40 * 86_400_000),
        },
    );
    assert_eq!(later.prune(0).unwrap(), 1);
    let mut reader = h.reader().unwrap();
    assert!(matches!(reader.read(&old, None), Err(Error::Unknown(_))));
    assert_eq!(reader.read(&newest, None).unwrap(), raw("二"));
    assert_eq!(reader.read(&named, None).unwrap(), raw("昔"));
}
