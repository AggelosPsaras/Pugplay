//! Talks to a stand-in for Discord over a real pipe.
use pugplay::discord::{frame, Activity, Discord};
use serde_json::{json, Value};
use std::fs::File;
use std::io::{Read, Write};
use std::os::windows::io::FromRawHandle;
use windows_sys::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW};

fn serve(name: &str) -> File {
    let wide: Vec<u16> = format!("{name}0").encode_utf16().chain([0]).collect();
    let h = unsafe { CreateNamedPipeW(wide.as_ptr(), 3, 0, 1, 65536, 65536, 0, std::ptr::null()) };
    assert!(h as isize != -1);
    unsafe { File::from_raw_handle(h as _) }
}

fn message(f: &mut File) -> (u32, Value) {
    let mut head = [0u8; 8];
    f.read_exact(&mut head).unwrap();
    let mut body = vec![0; u32::from_le_bytes(head[4..].try_into().unwrap()) as usize];
    f.read_exact(&mut body).unwrap();
    (u32::from_le_bytes(head[..4].try_into().unwrap()), serde_json::from_slice(&body).unwrap())
}

fn game(title: &str) -> Activity {
    Activity { title: title.into(), text: "Roblox via PugPlay".into(), icon: Some("https://tr.rbxcdn.com/a".into()), since: 1000 }
}

#[test]
fn it_connects_shows_changes_and_clears() {
    let name = format!(r"\\.\pipe\pugplay-test-{}-", std::process::id());
    let mut server = serve(&name);
    let there = std::thread::spawn(move || {
        unsafe { ConnectNamedPipe(std::os::windows::io::AsRawHandle::as_raw_handle(&server) as _, std::ptr::null_mut()) };
        let hello = message(&mut server);
        server.write_all(&frame(1, br#"{"evt":"READY"}"#)).unwrap();
        let first = message(&mut server);
        server.write_all(&frame(3, b"{\"ping\":1}")).unwrap();
        let rest: Vec<_> = (0..3).map(|_| message(&mut server)).collect();
        (hello, first, rest)
    });
    let mut d = Discord::at("42", &name);
    d.show(None); // nothing to show, so it doesn't connect
    d.show(Some(&game("One")));
    d.show(Some(&game("One"))); // no change, so nothing is sent
    std::thread::sleep(std::time::Duration::from_millis(200));
    d.show(Some(&game("Two")));
    d.show(None);

    let (hello, first, rest) = there.join().unwrap();
    assert_eq!(hello, (0, json!({ "v": 1, "client_id": "42" })));
    let activity = &first.1["args"]["activity"];
    assert_eq!((first.0, &first.1["cmd"]), (1, &json!("SET_ACTIVITY")));
    assert_eq!(activity["details"], "One");
    assert_eq!(activity["state"], "Roblox via PugPlay");
    assert_eq!(activity["timestamps"]["start"], 1000);
    assert_eq!(activity["assets"]["large_image"], "https://tr.rbxcdn.com/a");
    // Nothing that would let someone join.
    for k in ["party", "secrets", "buttons"] {
        assert!(activity.get(k).is_none());
    }
    assert_eq!(rest[0], (4, json!({ "ping": 1 })));
    assert_eq!(rest[1].1["args"]["activity"]["details"], "Two");
    assert_eq!(rest[2].1["args"]["activity"], Value::Null);
}

#[test]
fn without_discord_nothing_happens() {
    let mut d = Discord::at("42", r"\\.\pipe\pugplay-test-nobody-");
    let begun = std::time::Instant::now();
    (0..100).for_each(|_| d.show(Some(&game("One"))));
    d.show(None);
    assert!(begun.elapsed().as_secs() < 1);
}

#[test]
fn long_names_are_cut() {
    assert_eq!(game(&"é".repeat(300)).json()["details"].as_str().unwrap().chars().count(), 120);
}
