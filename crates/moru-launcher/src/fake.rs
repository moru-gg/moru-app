//! A site on this computer that answers what a test tells it to, and small
//! archives for it to send.

pub(crate) mod game;

use std::collections::HashMap;
use std::io::{Cursor, Write};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio::task::JoinSet;

/// A zip, or a jar, with these files.
pub(crate) fn zipped(members: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in members {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// What Mojang would give somebody to play with: two objects of JSON, and a
/// signature.
pub(crate) fn token(signature: &str) -> String {
    let [about, says] = [r#"{"alg":"RS256"}"#, r#"{"xuid":"25"}"#];
    let [about, says] = [about, says].map(|object| URL_SAFE_NO_PAD.encode(object));
    format!("{about}.{says}.{signature}")
}

pub(crate) struct Request {
    /// With its query.
    pub(crate) path: String,
    pub(crate) body: String,
    headers: HashMap<String, String>,
}

impl Request {
    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }

    /// Where the wanted part of the file starts.
    pub(crate) fn from(&self) -> Option<usize> {
        let range = self.header("range")?;
        range
            .strip_prefix("bytes=")?
            .strip_suffix('-')?
            .parse()
            .ok()
    }
}

pub(crate) struct Reply {
    status: u16,
    headers: Vec<(&'static str, String)>,
    body: Vec<u8>,
    end: End,
    /// Held until whoever asked has all of it.
    on_its_way: Option<watch::Receiver<()>>,
    /// How long nothing of it comes.
    after: Duration,
}

/// Knows whether any of the replies that are [`Reply::among`] it is still on
/// its way.
pub(crate) type UnderWay = Arc<watch::Sender<()>>;

enum End {
    Whole,
    /// The connection breaks after this many bytes of the body.
    Broken(usize),
    /// Nothing more comes after this many.
    Stalled(usize),
    /// It hangs up without a word.
    Nothing,
    /// The same, once all of these have arrived.
    NothingAfter(UnderWay),
}

impl Reply {
    pub(crate) fn new(status: u16, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: body.into(),
            end: End::Whole,
            on_its_way: None,
            after: Duration::ZERO,
        }
    }

    pub(crate) fn after(mut self, long: Duration) -> Self {
        self.after = long;
        self
    }

    /// As when there is no network.
    pub(crate) fn nothing() -> Self {
        Self {
            end: End::Nothing,
            ..Self::ok("")
        }
    }

    /// As when the network goes away: what came through before that is read by
    /// then, however busy this computer is.
    pub(crate) fn nothing_after(before: &UnderWay) -> Self {
        Self {
            end: End::NothingAfter(before.clone()),
            ..Self::ok("")
        }
    }

    pub(crate) fn among(mut self, all: &UnderWay) -> Self {
        self.on_its_way = Some(all.subscribe());
        self
    }

    pub(crate) fn ok(body: impl Into<Vec<u8>>) -> Self {
        Self::new(200, body)
    }

    /// As a file server does it: from where the request asks.
    pub(crate) fn file(request: &Request, body: &[u8]) -> Self {
        match request.from() {
            None => Self::ok(body),
            Some(from) if from < body.len() => Self::new(206, &body[from..]).header(
                "content-range",
                format!("bytes {from}-{}/{}", body.len() - 1, body.len()),
            ),
            Some(_) => Self::new(416, ""),
        }
    }

    pub(crate) fn header(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }

    pub(crate) fn broken_after(mut self, bytes: usize) -> Self {
        self.end = End::Broken(bytes);
        self
    }

    pub(crate) fn stalled_after(mut self, bytes: usize) -> Self {
        self.end = End::Stalled(bytes);
        self
    }
}

type Answer = dyn Fn(&Request) -> Reply + Send + Sync;

/// Runs until it is dropped.
pub(crate) struct Site {
    pub(crate) origin: String,
    asked: Arc<Mutex<Vec<Request>>>,
    _tasks: JoinSet<()>,
}

impl Site {
    pub(crate) async fn new(answer: impl Fn(&Request) -> Reply + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let mut tasks = JoinSet::new();
        let (answer, heard): (Arc<Answer>, _) = (Arc::new(answer), asked.clone());
        tasks.spawn(async move {
            let mut open = JoinSet::new();
            loop {
                let (socket, _) = listener.accept().await.unwrap();
                open.spawn(serve(socket, answer.clone(), heard.clone()));
            }
        });
        Self {
            origin,
            asked,
            _tasks: tasks,
        }
    }

    pub(crate) fn url(&self, path: &str) -> String {
        format!("{}{path}", self.origin)
    }

    pub(crate) fn asked(&self) -> std::sync::MutexGuard<'_, Vec<Request>> {
        self.asked.lock().unwrap()
    }
}

/// One request a connection; whoever hangs up is no problem of the site's.
async fn serve(mut socket: TcpStream, answer: Arc<Answer>, heard: Arc<Mutex<Vec<Request>>>) {
    let Some(request) = read(&mut socket).await else {
        return;
    };
    let reply = answer(&request);
    heard.lock().unwrap().push(request);
    tokio::time::sleep(reply.after).await;
    match &reply.end {
        End::Nothing => return,
        End::NothingAfter(before) => return before.closed().await,
        End::Whole | End::Broken(_) | End::Stalled(_) => {}
    }
    let mut head = format!(
        "HTTP/1.1 {} -\r\nconnection: close\r\ncontent-length: {}\r\n",
        reply.status,
        reply.body.len()
    );
    for (name, value) in &reply.headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    let _ = socket.write_all(head.as_bytes()).await;
    let sent = match reply.end {
        End::Whole => reply.body.len(),
        End::Broken(bytes) | End::Stalled(bytes) => bytes,
        End::Nothing | End::NothingAfter(_) => 0,
    };
    let _ = socket.write_all(&reply.body[..sent]).await;
    let _ = socket.flush().await;
    if matches!(reply.end, End::Stalled(_)) {
        std::future::pending::<()>().await;
    }
    if reply.on_its_way.is_some() {
        // Whoever has read to the end hangs up.
        let _ = socket.shutdown().await;
        let _ = socket.read(&mut [0]).await;
    }
}

async fn read(socket: &mut TcpStream) -> Option<Request> {
    let mut bytes = Vec::new();
    let head = loop {
        if socket.read_buf(&mut bytes).await.ok()? == 0 {
            return None;
        }
        if let Some(end) = bytes.windows(4).position(|window| window == b"\r\n\r\n") {
            break end + 4;
        }
    };
    let mut lines = str::from_utf8(&bytes[..head]).ok()?.split("\r\n");
    let path = lines.next()?.split(' ').nth(1)?.to_owned();
    let headers: HashMap<String, String> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.to_ascii_lowercase(), value.trim().to_owned()))
        .collect();
    let length = headers.get("content-length");
    let end = head + length.map_or(Some(0), |length| length.parse().ok())?;
    while bytes.len() < end {
        if socket.read_buf(&mut bytes).await.ok()? == 0 {
            return None;
        }
    }
    Some(Request {
        path,
        body: String::from_utf8_lossy(&bytes[head..end]).into_owned(),
        headers,
    })
}
