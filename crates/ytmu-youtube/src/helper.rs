//! Runs the Python helper and matches its replies to our requests.

use std::{
    collections::HashMap,
    io::{self, BufRead, BufReader, Write},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
};

use async_channel::{Receiver, Sender};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize)]
#[serde(tag = "method", rename_all = "snake_case")]
pub(crate) enum Request<'a> {
    Search { query: &'a str },
    Home,
    Tracks { collection: &'a str },
    Similar { track: &'a str },
    Lyrics { track: &'a str },
    Resolve { track: &'a str },
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Outcome {
    /// Its shape depends on the request.
    Ok(serde_json::Value),
    Error(Failure),
}

#[derive(Debug, Deserialize)]
pub(crate) struct Failure {
    pub kind: FailureKind,
    pub message: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum FailureKind {
    Unavailable,
    Connection,
    Setup,
    Internal,
}

#[derive(Serialize)]
struct NumberedRequest<'a> {
    id: u64,
    #[serde(flatten)]
    request: Request<'a>,
}

#[derive(Deserialize)]
struct Reply {
    id: u64,
    #[serde(flatten)]
    outcome: Outcome,
}

/// A running helper process. Dropping it ends the process.
pub(crate) struct Helper {
    process: Child,
    stdin: ChildStdin,
    next_id: u64,
    pending: Arc<Pending>,
}

impl Helper {
    pub fn start(command: &mut Command) -> io::Result<Self> {
        let mut process = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let stdin = process.stdin.take().expect("stdin was set to piped");
        let stdout = process.stdout.take().expect("stdout was set to piped");

        let pending = Arc::new(Pending::default());
        let helper = Self {
            process,
            stdin,
            next_id: 0,
            pending: Arc::clone(&pending),
        };

        thread::Builder::new()
            .name("yt-dlp-replies".into())
            .spawn(move || {
                read_replies(stdout, &pending);
                pending.close();
            })?;
        Ok(helper)
    }

    /// Sends a request. The outcome arrives on the returned channel, which
    /// closes without one if the helper stops first.
    pub fn send(&mut self, request: Request<'_>) -> io::Result<Receiver<Outcome>> {
        let id = self.next_id;
        self.next_id += 1;

        let mut line = serde_json::to_vec(&NumberedRequest { id, request })?;
        line.push(b'\n');

        // Register first: the reply could arrive before `write_all` returns.
        let outcome = self.pending.register(id);
        self.stdin.write_all(&line)?;
        Ok(outcome)
    }

    pub fn has_stopped(&self) -> bool {
        self.pending.is_closed()
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        // Errors mean the process is already gone, which is what we want.
        // Waiting lets the system forget the finished process.
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

fn read_replies(stdout: ChildStdout, pending: &Pending) {
    for line in BufReader::new(stdout).lines() {
        let reply = line.and_then(|line| Ok(serde_json::from_str::<Reply>(&line)?));
        match reply {
            Ok(reply) => pending.complete(reply.id, reply.outcome),
            Err(error) => {
                // We can't tell which request this was for, so give up on the
                // helper rather than leave someone waiting forever.
                eprintln!("ytmu: unreadable reply from the yt-dlp helper: {error}");
                return;
            }
        }
    }
}

/// Requests waiting for a reply. `None` once the helper has stopped.
struct Pending(Mutex<Option<HashMap<u64, Sender<Outcome>>>>);

impl Default for Pending {
    fn default() -> Self {
        Self(Mutex::new(Some(HashMap::new())))
    }
}

impl Pending {
    /// If the helper has stopped, the returned channel is already closed.
    fn register(&self, id: u64) -> Receiver<Outcome> {
        let (sender, receiver) = async_channel::bounded(1);
        if let Some(requests) = self.lock().as_mut() {
            requests.insert(id, sender);
        }
        receiver
    }

    fn complete(&self, id: u64, outcome: Outcome) {
        let sender = self
            .lock()
            .as_mut()
            .and_then(|requests| requests.remove(&id));
        if let Some(sender) = sender {
            // Fails only if the caller stopped waiting, which is fine.
            let _ = sender.try_send(outcome);
        }
    }

    /// Dropping the senders tells everyone still waiting that no reply is coming.
    fn close(&self) {
        *self.lock() = None;
    }

    fn is_closed(&self) -> bool {
        self.lock().is_none()
    }

    fn lock(&self) -> MutexGuard<'_, Option<HashMap<u64, Sender<Outcome>>>> {
        // No code panics while holding this lock, so the data is always valid.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
