use pugplay::db::Db;
use pugplay::model::{Detect, Game};
use pugplay::schedule::{Scanner, Schedule, BACKUP, SETTLE, STALE};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const T: i64 = 1_800_000_000;

/// One that has done its scan at the start, at `T`.
fn started() -> Schedule {
    let mut s = Schedule::default();
    s.watch(false, T);
    assert!(s.start(None, T));
    s
}

fn step(s: &mut Schedule, running: bool, now: i64) -> bool {
    s.watch(running, now);
    s.start(Some(T), now)
}

#[test]
fn scans_at_the_start_and_then_only_every_hour() {
    let mut s = started();
    let scans: Vec<i64> = (0..=BACKUP + 60).step_by(5).filter(|t| step(&mut s, false, T + t)).collect();
    assert_eq!(scans, [BACKUP + 5]);
}

#[test]
fn a_recent_scan_by_another_copy_does_not_replace_the_one_at_the_start() {
    let mut s = Schedule::default();
    s.watch(false, T);
    assert!(s.start(Some(T - 10), T));
}

#[test]
fn opening_the_window_scans_only_if_the_last_is_old() {
    let mut s = started();
    s.opened(Some(T), T + STALE);
    assert!(!step(&mut s, false, T + STALE));
    s.opened(Some(T), T + STALE + 1);
    assert!(step(&mut s, false, T + STALE + 1));
}

#[test]
fn a_scan_follows_a_few_seconds_after_a_game_closes() {
    let mut s = started();
    assert!(!step(&mut s, true, T + 10));
    assert!(!step(&mut s, false, T + 20));
    assert!(!step(&mut s, false, T + 20 + SETTLE - 1));
    assert!(step(&mut s, false, T + 20 + SETTLE));
    assert!(!step(&mut s, false, T + 20 + SETTLE + 5));
}

#[test]
fn nothing_scans_while_a_game_runs() {
    let mut s = started();
    s.watch(true, T + 5);
    assert!(!s.waiting());
    s.ask();
    s.opened(Some(T), T + 2 * BACKUP);
    assert!(s.waiting());
    assert!((0..4 * BACKUP).step_by(5).all(|t| !step(&mut s, true, T + 5 + t)));
    // Everything that was due becomes a single scan.
    let end = T + 5 + 4 * BACKUP;
    assert!(!step(&mut s, false, end));
    assert!(step(&mut s, false, end + SETTLE));
    assert!(!step(&mut s, false, end + SETTLE + 5));
}

#[test]
fn a_game_running_at_the_start_holds_back_the_first_scan() {
    let mut s = Schedule::default();
    s.watch(true, T);
    assert!(!s.start(None, T));
    assert!(s.waiting());
}

#[test]
fn a_game_that_restarts_itself_is_not_scanned_in_between() {
    let mut s = started();
    step(&mut s, true, T + 5);
    assert!(!step(&mut s, false, T + 10));
    assert!(!step(&mut s, true, T + 10 + SETTLE));
}

#[test]
fn scan_now_does_not_wait_for_anything_else() {
    let mut s = started();
    s.ask();
    assert!(step(&mut s, false, T + 1));
}

#[test]
fn a_clock_set_back_does_not_stop_scans() {
    let mut s = started();
    assert!(step(&mut s, false, T - 86400));
}

#[test]
fn scanning_never_holds_up_the_caller() {
    static GO: AtomicBool = AtomicBool::new(false);
    let mut scanner = Scanner::new(|| {
        while !GO.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(5));
        }
        vec![Game::new("Steam", "1", "One", Detect::Folder("C:\\One".into()))]
    });
    let mut db = Db::memory().unwrap();
    // The scan can't finish yet, so these return only because nothing waits for it.
    scanner.step(&db, false, T);
    assert!(scanner.scanning() && !scanner.collect(&mut db, T));
    // Opening the window during the first scan doesn't ask for a second.
    scanner.opened(&db, T);
    scanner.ask();
    GO.store(true, Ordering::Relaxed);
    let begun = Instant::now();
    while !scanner.collect(&mut db, T + 3) {
        assert!(begun.elapsed() < Duration::from_secs(20), "the scan never finished");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(db.games().unwrap().len(), 1);
    assert_eq!(db.last_scan(), Some(T + 3));
    scanner.step(&db, false, T + 4);
    assert!(!scanner.scanning());
}
