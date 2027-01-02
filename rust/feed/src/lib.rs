//! The local server that feeds of subtitles connect to (docs/architecture/sources.md).
//!
//! Only this computer can reach it, and only Lumina's browser extension is listened to: any web
//! page can open a WebSocket to this computer, but it cannot pretend to another origin.

use std::{
    io::{ErrorKind, Write},
    net::{TcpListener, TcpStream},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::{channel, Receiver, Sender, TryRecvError},
        Arc,
    },
    thread,
    time::Duration,
};

use serde::Deserialize;
use tungstenite::{
    handshake::{
        server::{ErrorResponse, Request, Response},
        HandshakeError,
    },
    http::StatusCode,
    protocol::WebSocketConfig,
    Message, WebSocket,
};

pub const PORT: u16 = 47813;

/// The extension in `browser-extension/`, whose public key fixes this ID.
pub const ORIGIN: &str = "chrome-extension://bpgcbgjomappocdfdhcampkpogibmhoe";
/// The same extension installed from a store, which gives it an ID of its own.
const STORE_ORIGINS: [&str; 2] = [
    // Edge Add-ons.
    "chrome-extension://omiinofhbdeakaoemckhfffniepofeco",
    // Chrome Web Store.
    "chrome-extension://llbinelhomlcohdilonggaeddjefegkh",
];

/// What this app can do for a feed, told first. The browser updates an extension in its own time,
/// so neither side asks the other to be of its age: the extension offers what is named here, and
/// what a message lacks takes its usual value. A message once released keeps its meaning; another
/// meaning gets another name, and here a name of its own.
pub const CAN: [&str; 2] = ["read-switch", "lines"];

/// A track of some hours is well under this.
const LARGEST: usize = 4 << 20;

/// How often it is looked whether there is something to say to the feed.
const LISTEN: Duration = Duration::from_millis(100);

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Line {
    /// Seconds into the video.
    pub start: f64,
    pub length: f64,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Track {
    pub video: String,
    pub title: String,
    pub language: String,
    /// In the order they start; none if the video has no subtitles.
    pub lines: Vec<Line>,
}

/// To speak back to one feed.
#[derive(Clone, Debug)]
pub struct Reply(Sender<String>);

impl Reply {
    /// For tests of what is said to a feed.
    pub fn new() -> (Self, Receiver<String>) {
        let (say, said) = channel();
        (Self(say), said)
    }

    /// The volume kept for the voice that reads videos.
    pub fn volume(&self, value: f32) {
        self.send(serde_json::json!({ "type": "volume", "value": value }));
    }

    /// Whether the voice can read at all.
    fn can(&self) {
        self.send(serde_json::json!({ "type": "app", "can": CAN }));
    }

    pub fn voice(&self, ready: bool) {
        self.send(serde_json::json!({ "type": "voice", "ready": ready }));
    }

    /// The share of its sound the video is to keep; None for all of it.
    pub fn lower(&self, level: Option<f32>) {
        self.send(serde_json::json!({ "type": "lower", "level": level }));
    }

    /// Whether lines can be translated.
    pub fn translation(&self, ready: bool) {
        self.send(serde_json::json!({ "type": "translation", "ready": ready }));
    }

    /// Sentences of a video for its page to show: (start, end, words).
    pub fn lines(&self, video: &str, lines: &[(f64, f64, &str)]) {
        let line = |&(start, end, text): &(f64, f64, &str)| serde_json::json!({ "start": start, "end": end, "text": text });
        let lines: Vec<_> = lines.iter().map(line).collect();
        self.send(serde_json::json!({ "type": "lines", "video": video, "lines": lines }));
    }

    fn send(&self, message: serde_json::Value) {
        // A feed that has left needs to be told nothing.
        let _ = self.0.send(message.to_string());
    }
}

/// What a feed tells. `connection` tells one from an earlier one of the same name.
#[derive(Clone, Debug)]
pub enum Event {
    Joined {
        name: String,
        connection: u64,
        reply: Reply,
    },
    Track {
        name: String,
        track: Track,
    },
    Clock {
        name: String,
        /// Seconds into the video.
        position: f64,
        playing: bool,
        rate: f64,
        /// The video is to be read aloud.
        read: bool,
        /// Its sentences are to be sent back, to be shown on it.
        show: bool,
    },
    /// The voice's volume was set on the page.
    Volume {
        name: String,
        value: f32,
    },
    /// The video was left, or is no longer to be read.
    Gone {
        name: String,
    },
    Left {
        name: String,
        connection: u64,
    },
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Said {
    Hello {
        name: String,
    },
    Track(Track),
    Clock {
        position: f64,
        playing: bool,
        rate: f64,
        #[serde(default = "yes")]
        read: bool,
        #[serde(default)]
        show: bool,
    },
    Volume {
        value: f32,
    },
    Gone,
}

fn yes() -> bool {
    true
}

/// Takes connections until the program ends.
pub fn serve(listener: TcpListener, tell: impl Fn(Event) + Send + Sync + 'static) {
    let tell = Arc::new(tell);
    let connections = AtomicU64::new(0);
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let connection = connections.fetch_add(1, Ordering::Relaxed);
            let tell = tell.clone();
            thread::spawn(move || listen(stream, connection, tell.as_ref()));
        }
    });
}

// The refusal's type is the library's.
#[allow(clippy::result_large_err)]
fn ours(request: &Request, response: Response) -> Result<Response, ErrorResponse> {
    let origin = request.headers().get("origin");
    let known = |origin: &str| origin == ORIGIN || STORE_ORIGINS.contains(&origin);
    if origin.is_some_and(|origin| origin.to_str().is_ok_and(known)) {
        Ok(response)
    } else {
        let mut refused = ErrorResponse::new(None);
        *refused.status_mut() = StatusCode::FORBIDDEN;
        Err(refused)
    }
}

/// One connection, until it closes.
fn listen(stream: TcpStream, connection: u64, tell: &dyn Fn(Event)) {
    let limits = WebSocketConfig::default()
        .max_message_size(Some(LARGEST))
        .max_frame_size(Some(LARGEST));
    // Kept to answer one that only asks whether the app is there.
    let Ok(mut asking) = stream.try_clone() else {
        return;
    };
    let mut socket = match tungstenite::accept_hdr_with_config(stream, ours, Some(limits)) {
        Ok(socket) => socket,
        // Not a WebSocket at all. The extension asks so before it opens one: a refused
        // WebSocket is listed among an extension's errors, a refused question is not.
        Err(HandshakeError::Failure(tungstenite::Error::Protocol(_))) => {
            let _ = asking.write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n");
            return;
        }
        Err(_) => return,
    };
    drop(asking);
    if socket.get_ref().set_read_timeout(Some(LISTEN)).is_err() {
        return;
    }
    let (reply, said) = Reply::new();
    let mut name = None;
    while pass_on(&mut socket, &said) {
        let text = match socket.read() {
            Ok(Message::Text(text)) => text,
            Ok(Message::Close(_)) => break,
            Ok(_) => continue,
            Err(tungstenite::Error::Io(error))
                if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
            {
                continue
            }
            Err(_) => break,
        };
        // What is not understood is passed over: a feed may be newer than the app.
        let Ok(message) = serde_json::from_str::<Said>(&text) else {
            continue;
        };
        match (&name, message) {
            (None, Said::Hello { name: called }) => {
                name = Some(called.clone());
                // Before anything that joining brings.
                reply.can();
                tell(Event::Joined {
                    name: called,
                    connection,
                    reply: reply.clone(),
                });
            }
            // Nothing is heard from one that has not said who it is.
            (None, _) => break,
            (Some(name), Said::Track(track)) => tell(Event::Track {
                name: name.clone(),
                track,
            }),
            (
                Some(name),
                Said::Clock {
                    position,
                    playing,
                    rate,
                    read,
                    show,
                },
            ) => tell(Event::Clock {
                name: name.clone(),
                position,
                playing,
                rate,
                read,
                show,
            }),
            (Some(name), Said::Volume { value }) => tell(Event::Volume {
                name: name.clone(),
                value,
            }),
            (Some(name), Said::Gone) => tell(Event::Gone { name: name.clone() }),
            (Some(_), Said::Hello { .. }) => {}
        }
    }
    if let Some(name) = name {
        tell(Event::Left { name, connection });
    }
}

/// Sends what the app has to say; false once the connection is broken.
fn pass_on(socket: &mut WebSocket<TcpStream>, said: &Receiver<String>) -> bool {
    loop {
        match said.try_recv() {
            Ok(text) => {
                if socket.send(Message::text(text)).is_err() {
                    return false;
                }
            }
            Err(TryRecvError::Empty | TryRecvError::Disconnected) => return true,
        }
    }
}

#[cfg(test)]
mod tests;
