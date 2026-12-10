use super::*;
use std::time::Instant;

fn wait_for(w: &Watcher, want: Poll) -> bool {
    let end = Instant::now() + Duration::from_secs(10);
    while Instant::now() < end {
        if w.poll() == want {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

#[test]
fn reports_changes_below_the_directory() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("boards")).unwrap();
    let w = Watcher::try_start(dir.path()).unwrap();
    assert_eq!(w.poll(), Poll::Idle);

    std::fs::write(dir.path().join("boards/card.json"), "{}").unwrap();
    assert!(wait_for(&w, Poll::Changed));
    // Consumed: quiet again.
    assert_eq!(w.poll(), Poll::Idle);
}

#[test]
fn missing_directory_fails_to_start() {
    let dir = tempfile::tempdir().unwrap();
    assert!(Watcher::try_start(&dir.path().join("nope")).is_err());
}

/// A watcher whose next polls drain `batches`; the sender keeps it alive.
fn fed(
    dir: &Path,
    batches: Vec<DebounceEventResult>,
) -> (Watcher, std::sync::mpsc::Sender<DebounceEventResult>) {
    let mut w = Watcher::try_start(dir).unwrap();
    let (tx, rx) = channel();
    for b in batches {
        tx.send(b).unwrap();
    }
    w.rx = rx;
    (w, tx)
}

#[test]
fn rescan_reports_a_change() {
    let dir = tempfile::tempdir().unwrap();
    let (w, _tx) = fed(dir.path(), vec![Ok(DebouncedEventBatch::Rescan)]);
    assert_eq!(w.poll(), Poll::Changed);
    assert_eq!(w.poll(), Poll::Idle);
}

#[test]
fn empty_batch_is_idle() {
    let dir = tempfile::tempdir().unwrap();
    let (w, _tx) = fed(dir.path(), vec![Ok(DebouncedEventBatch::Events(vec![]))]);
    assert_eq!(w.poll(), Poll::Idle);
}

#[test]
fn error_batch_reports_failure() {
    let dir = tempfile::tempdir().unwrap();
    let err = notify::Error::generic("backend gone");
    let (w, _tx) = fed(dir.path(), vec![Ok(DebouncedEventBatch::Rescan), Err(err)]);
    assert_eq!(w.poll(), Poll::Failed);
}

#[test]
fn dead_watcher_reports_failure() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Watcher::try_start(dir.path()).unwrap();
    w.kill_for_test();
    assert_eq!(w.poll(), Poll::Failed);
}
