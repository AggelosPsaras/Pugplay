//! Shows an activity in the Discord app on this PC, over the pipe Discord
//! opens for that. Needs only an application ID: no login, token or secret.
//! What Discord answers, such as who is signed in, is dropped unread.

use serde_json::{json, Value};
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::io::AsRawHandle;
use std::ptr::null_mut;
use std::time::{Duration, Instant};
use windows_sys::Win32::System::Pipes::PeekNamedPipe;

const RETRY: Duration = Duration::from_secs(15);
const ANSWER: Duration = Duration::from_secs(3);
const HANDSHAKE: u32 = 0;
const FRAME: u32 = 1;
const CLOSE: u32 = 2;
const PING: u32 = 3;
const PONG: u32 = 4;

#[derive(Debug, Clone, PartialEq)]
pub struct Activity {
    pub title: String,
    pub text: String,
    /// The address of a picture.
    pub icon: Option<String>,
    /// Unix time the timer counts from.
    pub since: i64,
}

impl Activity {
    pub fn json(&self) -> Value {
        // Discord turns down anything longer.
        let title: String = self.title.chars().take(120).collect();
        let mut v = json!({
            "type": 0,
            "details": title,
            "state": self.text,
            "timestamps": { "start": self.since },
            // The member list then shows the title, not the application's name.
            "status_display_type": 2,
        });
        if let Some(i) = &self.icon {
            v["assets"] = json!({ "large_image": i, "large_text": title });
        }
        v
    }
}

pub fn frame(op: u32, body: &[u8]) -> Vec<u8> {
    [&op.to_le_bytes()[..], &(body.len() as u32).to_le_bytes()[..], body].concat()
}

struct Pipe(File);

impl Pipe {
    fn send(&mut self, op: u32, body: &[u8]) -> io::Result<()> {
        self.0.write_all(&frame(op, body))
    }

    /// The next message, if there is one. Doesn't wait.
    fn next(&mut self) -> io::Result<Option<(u32, Vec<u8>)>> {
        let mut ready = 0u32;
        if unsafe { PeekNamedPipe(self.0.as_raw_handle() as _, null_mut(), 0, null_mut(), &mut ready, null_mut()) } == 0 {
            return Err(io::Error::last_os_error());
        }
        if ready < 8 {
            return Ok(None);
        }
        let mut head = [0u8; 8];
        self.0.read_exact(&mut head)?;
        let word = |i: usize| u32::from_le_bytes([head[i], head[i + 1], head[i + 2], head[i + 3]]);
        if word(4) > 1024 * 1024 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut body = vec![0; word(4) as usize];
        self.0.read_exact(&mut body)?;
        Ok(Some((word(0), body)))
    }

    /// Answers pings and drops everything else.
    fn tidy(&mut self) -> io::Result<()> {
        while let Some((op, body)) = self.next()? {
            match op {
                PING => self.send(PONG, &body)?,
                CLOSE => return Err(io::ErrorKind::ConnectionAborted.into()),
                _ => {}
            }
        }
        Ok(())
    }
}

pub struct Discord {
    app: String,
    /// Where the pipes are, without the number at the end.
    at: String,
    pipe: Option<Pipe>,
    shown: Option<Activity>,
    tried: Option<Instant>,
    sent: u64,
}

impl Discord {
    pub fn new(app: &str) -> Self {
        Self::at(app, r"\\.\pipe\discord-ipc-")
    }

    pub fn at(app: &str, at: &str) -> Self {
        Discord { app: app.into(), at: at.into(), pipe: None, shown: None, tried: None, sent: 0 }
    }

    /// Makes Discord show this, or nothing. Call often: it only sends changes,
    /// and tries again later if Discord isn't there.
    pub fn show(&mut self, want: Option<&Activity>) {
        if self.update(want).is_err() {
            // Discord clears the activity itself when the pipe closes.
            (self.pipe, self.shown) = (None, None);
        }
    }

    fn update(&mut self, want: Option<&Activity>) -> io::Result<()> {
        if self.pipe.is_none() {
            if want.is_none() || self.tried.is_some_and(|t| t.elapsed() < RETRY) {
                return Ok(());
            }
            self.tried = Some(Instant::now());
            self.pipe = Some(self.connect()?);
        }
        let Some(pipe) = &mut self.pipe else { return Ok(()) };
        pipe.tidy()?;
        if self.shown.as_ref() == want {
            return Ok(());
        }
        self.sent += 1;
        let body = json!({
            "cmd": "SET_ACTIVITY",
            "args": { "pid": std::process::id(), "activity": want.map(Activity::json) },
            "nonce": self.sent.to_string(),
        });
        pipe.send(FRAME, body.to_string().as_bytes())?;
        self.shown = want.cloned();
        if want.is_none() {
            // Nothing to show, so there's no reason to stay connected.
            (self.pipe, self.tried) = (None, None);
        }
        Ok(())
    }

    fn connect(&self) -> io::Result<Pipe> {
        let open = |i| OpenOptions::new().read(true).write(true).open(format!("{}{i}", self.at)).ok();
        let mut p = Pipe((0..10).find_map(open).ok_or(io::ErrorKind::NotFound)?);
        p.send(HANDSHAKE, json!({ "v": 1, "client_id": self.app }).to_string().as_bytes())?;
        let begun = Instant::now();
        while begun.elapsed() < ANSWER {
            match p.next()? {
                Some((FRAME, _)) => return Ok(p),
                Some((CLOSE, _)) => return Err(io::ErrorKind::ConnectionRefused.into()),
                _ => std::thread::sleep(Duration::from_millis(20)),
            }
        }
        Err(io::ErrorKind::TimedOut.into())
    }
}
