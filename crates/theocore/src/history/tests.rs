use super::*;
use crate::store::failures::support::{Folder, L, data, open};
use crate::store::{RequestStatus, Store, Writer};
#[cfg(feature = "fault")]
use std::io;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;

const DAY: u64 = 86_400_000;
fn options(time: &Arc<AtomicU64>) -> Options {
    let time = time.clone();
    Options {
        interval: 0,
        now: Arc::new(move || time.load(Ordering::Relaxed)),
    }
}
fn setup() -> (Folder, Store, History) {
    let dir = Folder::new();
    let mut s = Store::create(&dir, L, data(false)).unwrap();
    let (h, c) = s.history(Options::default());
    assert_eq!(c, Choice::First);
    assert!(s.take_warning().is_none());
    (dir, s, h)
}
fn rows(h: &History) -> Vec<Entry> {
    h.reader().unwrap().list()
}
fn view() -> String {
    format!("{}/view.json", L.workspace)
}

#[test]
fn raw_restore_and_old_writer() {
    let (dir, mut s, h) = setup();
    let first = h.named(&s, "先".into()).unwrap();
    assert_eq!(rows(&h).len(), 1);
    let seen = s.stamp();
    s.save(data(true)).unwrap();
    assert!(matches!(
        h.restore(&mut s, &seen, &first),
        Err(Error::Stale { .. })
    ));
    let mut canonical = data(true);
    canonical.insert(L.head.into(), "前".into());
    s.adopt(data(true), canonical).unwrap();
    let mark = s.stamp();
    let r = h.restore(&mut s, &mark, &first).unwrap();
    let mut expected = data(false);
    expected.insert(view(), "後".into());
    assert_eq!(r.raw, expected);
    assert_eq!(open(&dir).unwrap().raw(), &expected);
    let list = rows(&h);
    assert_eq!(list.len(), 3);
    assert_eq!(list[1].id, r.before);
    assert_eq!(list[2].id, r.after);
    let p = list[2].point.as_ref().unwrap();
    assert_eq!(p.parent.as_ref(), Some(&r.before));
    assert_eq!(p.from.as_ref(), Some(&first));
    assert_eq!(p.branch, first);
    let mut reader = h.reader().unwrap();
    assert_eq!(
        reader
            .read(&first, Some(&BTreeSet::from([L.head.into()])))
            .unwrap()
            .len(),
        1
    );
    assert!(
        reader
            .diff(&first, Against::Current(&expected))
            .unwrap()
            .is_empty()
    );
    assert!(
        !reader
            .diff(&first, Against::Point(&r.before))
            .unwrap()
            .contains(&view())
    );
    let mut old = open(&dir).unwrap();
    old.save(data(true)).unwrap();
    let mut again = open(&dir).unwrap();
    let (new, c) = again.history(Options::default());
    assert_eq!(c, Choice::Recorded);
    assert_eq!(
        rows(&new).last().unwrap().point.as_ref().unwrap().branch,
        first
    );
    assert_eq!(rows(&new).len(), 4);
}

#[test]
fn busy_restore_and_deferred_hook() {
    let (_dir, mut s, h) = setup();
    let id = h.branch().unwrap();
    let p = h.prepare(s.raw(), None, &id).unwrap();
    let seen = s.stamp();
    let start = std::time::Instant::now();
    assert!(matches!(
        h.restore(&mut s, &seen, &id),
        Err(Error::Busy(..))
    ));
    assert!(start.elapsed() < std::time::Duration::from_secs(1));
    drop(p);
    let auto = h.clone();
    s.on_commit(move |raw| {
        let _prepared = auto.prepare(&data(false), None, &id)?;
        auto.auto(raw).map(|_| ())
    });
    s.save(data(true)).unwrap();
    assert!(matches!(s.take_warning(), Some(Error::Busy(..))));
    assert_eq!(rows(&h).len(), 1);
    assert_eq!(*s.raw(), data(true));
    h.save(&data(false), Reason::Auto, None).unwrap();
    assert_eq!(rows(&h).len(), 3);
    h.close(&s).unwrap();
    assert_eq!(rows(&h).len(), 4);
}

#[test]
fn blocked_and_retry() {
    let (_dir, mut s, h) = setup();
    let id = rows(&h)[0].id.clone();
    let seen = s.stamp();
    h.fork(&mut s, &seen, None, "別".into()).unwrap();
    let active = h.branch();
    let path = &h.0.dir;
    let saved = path.with_file_name("saved");
    fs::rename(path, &saved).unwrap();
    fs::write(path, b"x").unwrap();
    s.save(data(true)).unwrap();
    assert!(s.take_warning().is_some());
    let seen = s.stamp();
    assert!(h.restore(&mut s, &seen, &id).is_err());
    assert!(h.fork(&mut s, &seen, None, "新".into()).is_err());
    assert!(h.switch(&mut s, &seen, &id).is_err());
    assert_eq!(h.branch(), active);
    assert_eq!(*s.raw(), data(true));
    fs::remove_file(path).unwrap();
    fs::rename(saved, path).unwrap();
    h.close(&s).unwrap();
    assert_eq!(rows(&h).len(), 3);
}

#[test]
fn interval_clock_and_deduplication() {
    let dir = Folder::new();
    let time = Arc::new(AtomicU64::new(DAY));
    let mut s = Store::create(&dir, L, data(false)).unwrap();
    let (h, _) = s.history(Options {
        now: options(&time).now,
        ..Options::default()
    });
    time.store(DAY - 1, Ordering::Relaxed);
    s.save(data(true)).unwrap();
    assert_eq!(rows(&h).len(), 1);
    time.store(DAY + 600_000, Ordering::Relaxed);
    let mut changed = data(true);
    changed.insert(view(), "視点".into());
    s.save(changed).unwrap();
    assert_eq!(rows(&h).len(), 2);
    time.store(0, Ordering::Relaxed);
    s.save(data(false)).unwrap();
    h.close(&s).unwrap();
    let list = rows(&h);
    assert_eq!(list.len(), 3);
    assert!(list[2].id > list[1].id);
    let mut hashes = BTreeSet::new();
    for e in fs::read_dir(&h.0.dir).unwrap() {
        let path = e.unwrap().path();
        if path.extension().is_some_and(|x| x == "pack") {
            for key in pack(&path).unwrap().into_keys() {
                assert!(hashes.insert(key))
            }
        }
    }
    assert_eq!(hashes.len(), 5);
}

#[test]
fn damaged_files_and_rebuild() {
    let (dir, mut s, h) = setup();
    let first = h.named(&s, "元".into()).unwrap();
    h.label(&first, Some("次".into())).unwrap();
    s.save(data(true)).unwrap();
    let second = h.before_ai(&s).unwrap();
    s.save(data(false)).unwrap();
    h.close(&s).unwrap();
    let path = &h.0.dir;
    let index = path.join("index");
    let bytes = fs::read(&index).unwrap();
    for remove in [true, false] {
        if remove {
            fs::remove_file(&index).unwrap()
        } else {
            fs::write(&index, b"?").unwrap()
        }
        open(&dir).unwrap().history(Options::default());
        assert_eq!(fs::read(&index).unwrap(), bytes);
    }
    fs::write(path.join("labels"), b"?").unwrap();
    assert_eq!(rows(&h)[0].label.as_deref(), Some("元"));
    for ext in ["pack", "point"] {
        let file = path.join(format!("{second}.{ext}"));
        let good = fs::read(&file).unwrap();
        fs::write(&file, b"?").unwrap();
        let list = rows(&h);
        assert!(list[0].point.is_ok() && list[1].point.is_err() && list[2].point.is_ok());
        assert!(h.used_blobs(|_| Ok(BTreeSet::new())).is_err());
        assert!(h.compact().is_err());
        fs::write(file, good).unwrap();
    }
    fs::write(
        path.join(format!("{second}.point")),
        b"theo-history 2 point x\n",
    )
    .unwrap();
    assert!(matches!(h.before_ai(&s), Err(Error::Newer(_))));
}

#[test]
fn branch_fallback_and_reader_thread() {
    let (dir, mut s, h) = setup();
    let mut reader = h.reader().unwrap();
    let id = reader.list()[0].id.clone();
    let worker = thread::spawn(move || {
        for _ in 0..50 {
            assert_eq!(reader.read(&id, None).unwrap()[L.head], "前");
        }
    });
    s.save(data(true)).unwrap();
    h.close(&s).unwrap();
    worker.join().unwrap();
    let state = dir.join(L.workspace).join("state.json");
    fs::write(
        &state,
        r#"{"format":1,"branch":"missing","views":{},"requests":[]}"#,
    )
    .unwrap();
    let mut s = open(&dir).unwrap();
    assert_eq!(s.history(Options::default()).1, Choice::Matching);
    assert_eq!(s.request_status("?", None).unwrap(), RequestStatus::Unknown);
    fs::write(&state, b"?").unwrap();
    fs::write(dir.join(L.head), "外").unwrap();
    let mut s = open(&dir).unwrap();
    assert_eq!(s.history(Options::default()).1, Choice::Latest);
    assert!(!state.exists());
}

#[test]
fn retention_boundaries() {
    let now = 40 * DAY + 1_800_000;
    let points = |ages: &[u64]| {
        ages.iter()
            .enumerate()
            .map(|(i, age)| Point {
                id: i.to_string(),
                time: now - age,
                reason: Reason::Auto,
                branch: "b".into(),
                parent: None,
                from: None,
                request: None,
                files: Files::new(),
            })
            .collect::<Vec<_>>()
    };
    let p = points(&[
        DAY + 1,
        DAY,
        DAY - 60_000,
        6 * DAY + 1,
        6 * DAY,
        7 * DAY + 1,
        7 * DAY,
        0,
    ]);
    assert_eq!(
        discard(&p, &Files::new(), now, 0),
        BTreeSet::from(["0".into(), "3".into(), "5".into()])
    );
    let p = points(&[8 * DAY + 1_800_001, 8 * DAY + 1_800_000, 0]);
    assert!(discard(&p, &Files::new(), now, 0).is_empty());
    assert_eq!(discard(&p, &Files::new(), now, 60).len(), 1);
    let mut p = points(&[30 * DAY + 1, 30 * DAY, 29 * DAY + 1, 29 * DAY, 0]);
    for q in &mut p {
        q.reason = Reason::BeforeAi
    }
    assert_eq!(
        discard(&p, &Files::new(), now, 0),
        BTreeSet::from(["0".into()])
    );
    assert!(discard(&p, &Files::from([("0".into(), "名".into())]), now, 0).is_empty());
}

#[test]
#[ignore = "容量と時間を計測"]
fn thousand_files() {
    use std::time::Instant;
    for enabled in [false, true] {
        let dir = Folder::new();
        let mut raw = data(false);
        for i in 0..1000 {
            raw.insert(
                format!("cards/{i}"),
                format!("本文 {i} {}", "あ".repeat(100)),
            );
        }
        let mut s = Store::create(&dir, L, raw.clone()).unwrap();
        let start = Instant::now();
        let h = enabled.then(|| s.history(options(&Arc::new(AtomicU64::new(0)))).0);
        let first = start.elapsed();
        let start = Instant::now();
        for i in 1..100 {
            for j in 0..3 {
                raw.insert(format!("cards/{}", i * 3 + j), format!("編集 {i} {j}"));
            }
            s.save(raw.clone()).unwrap();
        }
        println!(
            "履歴 {enabled} 初回 {first:?} 保存99回 {:?}",
            start.elapsed()
        );
        if let Some(h) = h {
            let bytes: u64 = fs::read_dir(&h.0.dir)
                .unwrap()
                .map(|e| e.unwrap().metadata().unwrap().len())
                .sum();
            let start = Instant::now();
            let mut r = h.reader().unwrap();
            let list = r.list();
            assert_eq!(list.len(), 100);
            let elapsed = start.elapsed();
            let start = Instant::now();
            assert_eq!(r.read(&list[99].id, None).unwrap().len(), raw.len() - 1);
            println!("容量 {bytes} 一覧 {elapsed:?} 一時点 {:?}", start.elapsed());
        }
    }
}
#[test]
fn retry_after_commit() {
    for reopen in [false, true] {
        let (dir, mut s, h) = setup();
        let target = rows(&h)[0].id.clone();
        s.save(data(true)).unwrap();
        let path = h.0.dir.clone();
        let log = path.with_file_name("commit.json");
        s.on_step(move |n| {
            if n > 3 && !log.exists() {
                fs::rename(&path, path.with_file_name("offline"))?;
                fs::write(&path, b"x")?;
            }
            Ok(())
        });
        let seen = s.stamp();
        let restored = h.restore(&mut s, &seen, &target).unwrap();
        assert!(s.take_warning().is_some());
        assert_eq!(s.raw()[L.head], "前");
        fs::remove_file(&h.0.dir).unwrap();
        fs::rename(h.0.dir.with_file_name("offline"), &h.0.dir).unwrap();
        if reopen {
            let mut next = open(&dir).unwrap();
            next.history(Options::default());
            assert!(next.take_warning().is_none());
        } else {
            h.close(&s).unwrap();
        }
        let list = rows(&h);
        let p = list.last().unwrap().point.as_ref().unwrap();
        assert_eq!(p.id, restored.after);
        assert_eq!(p.reason, Reason::Restored);
        assert_eq!(p.parent.as_ref(), Some(&restored.before));
    }
}

#[test]
fn writer_close_and_references() {
    let (_dir, s, h) = setup();
    let writer = Writer::start(s).unwrap();
    writer.save(data(true)).unwrap().wait().unwrap();
    writer.close().unwrap();
    let list = rows(&h);
    assert_eq!(list.len(), 2);
    h.label(&list[1].id, Some("名前".into())).unwrap();
    h.label(&list[1].id, None).unwrap();
    assert_eq!(rows(&h)[1].label, None);
    assert_eq!(
        h.used_blobs(|raw| Ok(BTreeSet::from([raw[L.head].clone()])))
            .unwrap(),
        BTreeSet::from(["前".into(), "後".into()])
    );
}

#[cfg(feature = "fault")]
#[path = "fault.rs"]
mod fault;

#[test]
fn views_labels_and_recovery() {
    let (dir, mut s, h) = setup();
    let first = h.branch().unwrap();
    let seen = s.stamp();
    let fork = h.fork(&mut s, &seen, None, "同名".into()).unwrap();
    let second = fork.after;
    assert_eq!(fork.after_stamp, seen);
    assert!(h.switch(&mut s, &seen, &second).unwrap().is_none());
    let mut changed = s.raw().clone();
    changed.insert(view(), "別視点".into());
    s.save(changed.clone()).unwrap();
    h.switch(&mut s, &seen, &first).unwrap().unwrap();
    assert_eq!(s.raw(), &data(false));
    h.switch(&mut s, &seen, &second).unwrap().unwrap();
    assert_eq!(s.raw(), &changed);
    assert_eq!(rows(&h).len(), 2);
    h.rename_branch(&first, "同名".into()).unwrap();
    assert!(matches!(
        h.delete_branch(&second),
        Err(BranchError::Current)
    ));
    h.delete_branch(&first).unwrap();
    assert!(h.switch(&mut s, &seen, &first).is_err());
    h.undelete_branch(&first).unwrap();
    let labels = h.0.dir.join("labels");
    h.rename_branch(&second, "別".into()).unwrap();
    fs::write(&labels, b"?").unwrap();
    let list = h.reader().unwrap().branches();
    assert_eq!(list.len(), 2);
    assert!(list.iter().all(|b| b.labels_damaged));
    h.switch(&mut s, &seen, &first).unwrap().unwrap();
    fs::write(dir.join(L.workspace).join("state.json"), b"?").unwrap();
    let mut reopened = open(&dir).unwrap();
    let (h, choice) = reopened.history(Options::default());
    assert_eq!(choice, Choice::Matching);
    assert_eq!(
        h.reader()
            .unwrap()
            .branches()
            .iter()
            .filter(|b| b.current)
            .count(),
        1
    );
    let other = if h.branch().as_ref() == Some(&first) {
        &second
    } else {
        &first
    };
    h.switch(&mut reopened, &seen, other).unwrap().unwrap();
    let newer = br#"{"format":2}"#;
    fs::write(&labels, newer).unwrap();
    assert!(matches!(
        h.rename_branch(other, "不可".into()),
        Err(Error::Newer(_))
    ));
    assert!(matches!(
        h.fork(&mut reopened, &seen, None, "不可".into()),
        Err(Error::Newer(_))
    ));
    assert_eq!(fs::read(labels).unwrap(), newer);
}

#[test]
fn external_and_legacy_changes_follow_branch() {
    let (dir, mut s, h) = setup();
    let first = h.branch().unwrap();
    let seen = s.stamp();
    let second = h.fork(&mut s, &seen, None, "別".into()).unwrap().after;
    fs::write(dir.join(L.head), "外").unwrap();
    let mut s = open(&dir).unwrap();
    let (h, _) = s.history(Options::default());
    let seen = s.stamp();
    let r = h.switch(&mut s, &seen, &first).unwrap().unwrap();
    assert_eq!(r.before_stamp, seen);
    assert_eq!(
        h.reader().unwrap().read(&r.before, None).unwrap()[L.head],
        "外"
    );
    open(&dir).unwrap().save(data(true)).unwrap();
    let mut s = open(&dir).unwrap();
    let (h, _) = s.history(Options::default());
    let seen = s.stamp();
    h.switch(&mut s, &seen, &second).unwrap().unwrap();
    assert_eq!(s.raw()[L.head], "外");
    let seen = s.stamp();
    h.switch(&mut s, &seen, &first).unwrap().unwrap();
    assert_eq!(s.raw(), &data(true));
}
