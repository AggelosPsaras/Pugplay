use pugplay::plugins::{Data, Host, Manifest, Plugin, Source};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const GOOD: &str = r#"{"id":"good","name":"Good","version":"1.0.0","description":"Works","icon":"icon.svg","entry":"Page.tsx","minPugplay":"0.3.0"}"#;

fn manifest(id: &str) -> &'static str {
    Box::leak(GOOD.replace("\"good\"", &format!("\"{id}\"")).into_boxed_str())
}

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pugplay-plugins-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// Counts in its data how often it was started.
struct Good(std::sync::Mutex<Option<Data>>);
impl Plugin for Good {
    fn start(&self, data: &Data) -> Result<(), String> {
        let n: u32 = data.load("starts")?.unwrap_or(0);
        data.save("starts", &(n + 1))?;
        *self.0.lock().unwrap() = Some(data.clone());
        Ok(())
    }
    fn call(&self, name: &str, args: Value) -> Result<Value, String> {
        match name {
            "echo" => Ok(args),
            "starts" => Ok(json!(self.0.lock().unwrap().as_ref().unwrap().load::<u32>("starts")?)),
            "crash" => panic!("bad {}", "call"),
            _ => Err("no".into()),
        }
    }
}

static STOPS: AtomicUsize = AtomicUsize::new(0);
/// Fails to start, and crashes while stopping.
struct Refuses;
impl Plugin for Refuses {
    fn start(&self, _: &Data) -> Result<(), String> {
        Err("No League here".into())
    }
    fn stop(&self) {
        STOPS.fetch_add(1, Ordering::SeqCst);
        panic!("and again");
    }
}

struct Crashes;
impl Plugin for Crashes {
    fn start(&self, _: &Data) -> Result<(), String> {
        panic!("start")
    }
}

/// Never finishes starting, as far as a test can tell.
struct Hangs;
impl Plugin for Hangs {
    fn start(&self, _: &Data) -> Result<(), String> {
        std::thread::sleep(Duration::from_secs(600));
        Ok(())
    }
}

fn good() -> Source {
    Source { folder: "good", manifest: GOOD, make: || Box::new(Good(Default::default())) }
}

fn host(name: &str, sources: Vec<Source>, wanted: &'static [&'static str]) -> Arc<Host> {
    Arc::new(Host::new(temp(name), "0.3.0", sources, |id| wanted.contains(&id), || {}))
}

fn state(h: &Host, id: &str) -> (&'static str, String) {
    let i = h.list().into_iter().find(|i| i.id == id).unwrap();
    (i.state, i.error.unwrap_or_default())
}

fn wait(h: &Host, id: &str) -> (&'static str, String) {
    let until = Instant::now() + Duration::from_secs(10);
    while state(h, id).0 == "starting" && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
    }
    state(h, id)
}

#[test]
fn a_manifest_has_to_be_complete_and_harmless() {
    let m = Manifest::read(GOOD, "good", "0.3.0").unwrap();
    assert_eq!((m.name.as_str(), m.min_pugplay.as_str()), ("Good", "0.3.0"));
    let err = |from: &str, to: &str| Manifest::read(&GOOD.replace(from, to), "good", "0.3.0").unwrap_err();
    assert!(err("\"name\":\"Good\",", "").contains("name"));
    assert!(err("{", "").contains("can't be read"));
    assert!(err("\"Good\"", "\" \"").contains("name"));
    assert!(err("1.0.0", "one").contains("version"));
    assert!(err("Page.tsx", "../Page.tsx").contains("entry"));
    assert!(err("Page.tsx", "Page.exe").contains("entry"));
    assert!(err("icon.svg", "https://x.com/icon.svg").contains("icon"));
    assert!(err("0.3.0", "new").contains("minPugplay"));
    assert_eq!(err("0.3.0", "0.10.0"), "It needs PugPlay 0.10.0 or newer");
    assert!(Manifest::read(GOOD, "other", "0.3.0").unwrap_err().contains("id"));
    assert!(Manifest::read(manifest(".."), "..", "0.3.0").unwrap_err().contains("id"));
}

#[test]
fn off_means_nothing_runs_and_nothing_is_written() {
    let h = host("off", vec![good()], &[]);
    h.start();
    assert_eq!(state(&h, "good").0, "off");
    assert!(h.call("good", "echo", json!(1)).is_err());
    h.stop(Duration::from_secs(5));
    assert!(!temp("off").exists());
}

#[test]
fn starts_answers_keeps_data_and_stops() {
    let h = host("good", vec![good()], &["good"]);
    h.start();
    assert_eq!(wait(&h, "good").0, "on");
    assert_eq!(h.call("good", "echo", json!({"a": 1})), Ok(json!({"a": 1})));
    h.turn("good", true).unwrap();
    assert_eq!(h.call("good", "starts", json!(null)), Ok(json!(1)));
    h.turn("good", false).unwrap();
    assert_eq!(state(&h, "good").0, "off");
    h.turn("good", true).unwrap();
    assert_eq!(h.call("good", "starts", json!(null)), Ok(json!(2)));
    h.stop(Duration::from_secs(5));
    assert_eq!(state(&h, "good").0, "off");
    let _ = std::fs::remove_dir_all(temp("good"));
}

#[test]
fn a_broken_one_shows_its_error_and_leaves_the_others_alone() {
    let source = |folder, make| Source { folder, manifest: manifest(folder), make };
    let h = host(
        "broken",
        vec![
            source("refuses", || Box::new(Refuses)),
            source("crashes", || Box::new(Crashes)),
            source("make", || panic!("make")),
            Source { folder: "unreadable", manifest: "{", make: || unreachable!() },
            good(),
        ],
        &["refuses", "crashes", "make", "unreadable", "good"],
    );
    h.start();
    assert_eq!(wait(&h, "refuses"), ("failed", "No League here".into()));
    assert_eq!(STOPS.load(Ordering::SeqCst), 1);
    assert_eq!(wait(&h, "crashes"), ("failed", "It crashed: start".into()));
    assert_eq!(wait(&h, "make"), ("failed", "It crashed: make".into()));
    assert!(wait(&h, "unreadable").1.contains("can't be read"));
    assert!(h.turn("unreadable", true).is_err() && h.turn("missing", true).is_err());
    assert_eq!(wait(&h, "good").0, "on");

    // Crashing later switches it off, and it can be turned on again.
    assert!(h.call("good", "nothing", json!(null)).is_err());
    assert_eq!(state(&h, "good").0, "on");
    assert_eq!(h.call("good", "crash", json!(null)), Err("It crashed: bad call".into()));
    assert_eq!(state(&h, "good"), ("failed", "It crashed: bad call".into()));
    h.turn("good", true).unwrap();
    assert_eq!(state(&h, "good").0, "on");
    h.turn("crashes", false).unwrap();
    assert_eq!(state(&h, "crashes"), ("off", String::new()));
    h.stop(Duration::from_secs(5));
    let _ = std::fs::remove_dir_all(temp("broken"));
}

#[test]
fn one_that_hangs_holds_up_nothing() {
    let hangs = Source { folder: "hangs", manifest: manifest("hangs"), make: || Box::new(Hangs) };
    let h = host("hangs", vec![hangs, good()], &["hangs", "good"]);
    h.start();
    assert_eq!(wait(&h, "good").0, "on");
    assert_eq!(state(&h, "hangs").0, "starting");
    let from = Instant::now();
    h.turn("hangs", false).unwrap();
    assert_eq!(state(&h, "hangs").0, "off");
    assert!(h.turn("hangs", true).unwrap_err().contains("still starting"));
    h.stop(Duration::from_millis(300));
    assert!(from.elapsed() < Duration::from_secs(5));
    assert_eq!(state(&h, "good").0, "off");
    let _ = std::fs::remove_dir_all(temp("hangs"));
}

#[test]
fn damaged_data_is_an_error_and_names_are_not_paths() {
    let dir = temp("data");
    let d = Data::new(dir.clone());
    assert_eq!(d.load::<u32>("choices"), Ok(None));
    assert_eq!(d.names(), Ok(vec![]));
    d.save("choices", &1).unwrap();
    d.save("choices", &2).unwrap();
    assert_eq!(d.load::<u32>("choices"), Ok(Some(2)));
    assert_eq!(d.names(), Ok(vec!["choices".to_string()]));
    d.save("another", &1).unwrap();
    d.remove("another").unwrap();
    assert!(d.remove("another").is_err() && d.remove("../choices").is_err());
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    assert!(d.folder("pictures").unwrap().is_dir() && d.folder("..").is_err());
    assert_eq!(d.names(), Ok(vec!["choices".to_string()]));
    std::fs::write(dir.join("choices.json"), "{").unwrap();
    assert!(d.load::<u32>("choices").is_err());
    for bad in ["", "..", "../x", "a/b", "C:x", "a.b"] {
        assert!(d.save(bad, &1).is_err() && d.load::<u32>(bad).is_err(), "{bad}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn every_plugin_that_comes_with_pugplay_is_complete() {
    let mut n = 0;
    for d in std::fs::read_dir("app/plugins").unwrap().flatten() {
        let (dir, id) = (d.path(), d.file_name().into_string().unwrap());
        let m = Manifest::read(&std::fs::read_to_string(dir.join("plugin.json")).unwrap(), &id, env!("CARGO_PKG_VERSION")).unwrap();
        assert!(dir.join(&m.icon).is_file() && dir.join(&m.entry).is_file(), "{id}");
        n += 1;
    }
    assert!(n > 0);
}
