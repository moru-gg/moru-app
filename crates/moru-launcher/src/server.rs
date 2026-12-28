//! Asking a server whether it is there and who plays on it, as the game does
//! for its list. <https://minecraft.wiki/w/Java_Edition_protocol/Server_List_Ping>

use std::net::IpAddr;
use std::time::{Duration, Instant};

use hickory_resolver::TokioResolver;
use hickory_resolver::proto::rr::RData;
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::CancellationToken;
use crate::Launcher;
use crate::content::plain_text;

const PORT: u16 = 25565;
/// Whoever takes longer is not there for somebody who wants to play.
const PATIENCE: Duration = Duration::from_secs(3);
/// Its name server may be slow, and then it goes on without it.
const SRV_PATIENCE: Duration = Duration::from_secs(1);
/// The longest text the game takes.
const LONGEST: usize = 4 * 32767;
/// Somebody who only asks has no version of his own.
const NO_VERSION: i32 = -1;

/// What a server says of itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    /// How many play on it, and how many could.
    pub players: u32,
    pub room: u32,
    pub ping: Duration,
    /// Which versions of the game it lets in, in its own words.
    pub game: String,
    /// What it shows below its name.
    pub says: String,
}

impl Launcher {
    /// Asks the server at an address out of the game's list. None when nobody
    /// answers within a few seconds.
    pub async fn ask_server(&self, address: &str, cancel: &CancellationToken) -> Option<Answer> {
        let (host, port) = parse(address)?;
        let asked = async {
            let (to, port) = whereabouts(&host, port).await;
            ask(&host, &to, port).await
        };
        tokio::select! {
            biased;
            () = cancel.cancelled() => None,
            answer = tokio::time::timeout(PATIENCE, asked) => answer.ok().flatten(),
        }
    }
}

/// `play.example.net`, `10.0.0.2:25570`, `[2001:db8::1]:25565`.
fn parse(address: &str) -> Option<(String, Option<u16>)> {
    let address = address.trim();
    let (host, port) = if let Some(rest) = address.strip_prefix('[') {
        let (host, rest) = rest.split_once(']')?;
        (host, rest.strip_prefix(':'))
    } else {
        match address.split_once(':') {
            // More than one is an address of the newer kind.
            Some((_, rest)) if rest.contains(':') => (address, None),
            Some((host, port)) => (host, Some(port)),
            None => (address, None),
        }
    };
    let port = match port {
        Some(port) => Some(port.parse().ok()?),
        None => None,
    };
    let host = host.trim_end_matches('.');
    (!host.is_empty() && host.len() <= 253).then(|| (host.to_owned(), port))
}

/// A name may stand for a server elsewhere, and on another port.
async fn whereabouts(host: &str, port: Option<u16>) -> (String, u16) {
    let given = (host.to_owned(), port.unwrap_or(PORT));
    if given.1 != PORT || host.parse::<IpAddr>().is_ok() || host == "localhost" {
        return given;
    }
    let found = async {
        let resolver = TokioResolver::builder_tokio().ok()?.build().ok()?;
        let name = format!("_minecraft._tcp.{host}.");
        let answers = resolver.srv_lookup(name).await.ok()?;
        let places = answers
            .answers()
            .iter()
            .filter_map(|record| match &record.data {
                RData::SRV(place) => Some(place),
                _ => None,
            });
        let first = places.min_by_key(|place| place.priority)?;
        let target = first.target.to_utf8();
        let target = target.trim_end_matches('.');
        (!target.is_empty()).then(|| (target.to_owned(), first.port))
    };
    let found = tokio::time::timeout(SRV_PATIENCE, found).await;
    found.ok().flatten().unwrap_or(given)
}

async fn ask(name: &str, to: &str, port: u16) -> Option<Answer> {
    let mut server = TcpStream::connect((to, port)).await.ok()?;
    let _ = server.set_nodelay(true);
    let mut hello = vec![0];
    number(&mut hello, NO_VERSION);
    number(&mut hello, name.len() as i32);
    hello.extend(name.bytes());
    hello.extend(port.to_be_bytes());
    // What comes next is only a question.
    number(&mut hello, 1);
    let mut question = Vec::new();
    for part in [&hello[..], &[0]] {
        number(&mut question, part.len() as i32);
        question.extend(part);
    }
    let asked = Instant::now();
    server.write_all(&question).await.ok()?;
    let answer = packet(&mut server).await?;
    let first = asked.elapsed();
    let mut rest = &answer[..];
    (take_number(&mut rest)? == 0).then_some(())?;
    let length = take_number(&mut rest)? as usize;
    let answer: Value = serde_json::from_slice(rest.get(..length)?).ok()?;
    let ping = echo(&mut server).await.unwrap_or(first);
    let count = |value: &Value| u32::try_from(value.as_i64().unwrap_or(0)).unwrap_or(0);
    Some(Answer {
        players: count(&answer["players"]["online"]),
        room: count(&answer["players"]["max"]),
        ping,
        game: answer["version"]["name"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        says: plain_text(&answer["description"]).trim().to_owned(),
    })
}

/// How long it takes there and back, as some work a while on their answer.
async fn echo(server: &mut TcpStream) -> Option<Duration> {
    let sent = [9, 1, 0, 0, 0, 0, 0, 0, 0, 1];
    let asked = Instant::now();
    server.write_all(&sent).await.ok()?;
    let answer = packet(server).await?;
    (answer[..] == sent[1..]).then(|| asked.elapsed())
}

async fn packet(server: &mut TcpStream) -> Option<Vec<u8>> {
    let mut length = 0;
    for place in 0..3 {
        let byte = server.read_u8().await.ok()?;
        length |= usize::from(byte & 0x7f) << (7 * place);
        if byte & 0x80 == 0 {
            let mut bytes = vec![0; (length <= LONGEST + 8).then_some(length)?];
            server.read_exact(&mut bytes).await.ok()?;
            return Some(bytes);
        }
    }
    None
}

/// Seven bits a byte, the lowest first.
fn number(out: &mut Vec<u8>, number: i32) {
    let mut rest = number.cast_unsigned();
    while rest > 0x7f {
        out.push(rest as u8 | 0x80);
        rest >>= 7;
    }
    out.push(rest as u8);
}

fn take_number(bytes: &mut &[u8]) -> Option<i32> {
    let mut number = 0;
    for place in 0..5 {
        let (byte, rest) = bytes.split_first()?;
        *bytes = rest;
        number |= u32::from(byte & 0x7f) << (7 * place);
        if byte & 0x80 == 0 {
            return Some(number.cast_signed());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use tokio::net::TcpListener;

    use super::*;
    use crate::Config;

    fn asker(folder: &tempfile::TempDir) -> Launcher {
        Launcher::new(Config::new(folder.path(), "test")).unwrap()
    }

    #[tokio::test]
    async fn a_server_says_who_is_there_and_silence_is_none() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            let (mut asked, _) = listener.accept().await.unwrap();
            let hello = packet(&mut asked).await.unwrap();
            assert_eq!(packet(&mut asked).await.unwrap(), [0]);
            let text = r#"{"version": {"name": "Paper 1.21.1"}, "players": {"max": 20, "online": 3},
                "description": {"text": "§aHello ", "extra": [{"text": "there"}]}}"#;
            let mut answer = vec![0];
            number(&mut answer, text.len() as i32);
            answer.extend(text.bytes());
            let mut out = Vec::new();
            number(&mut out, answer.len() as i32);
            out.extend(answer);
            asked.write_all(&out).await.unwrap();
            let echo = packet(&mut asked).await.unwrap();
            let mut back = vec![echo.len() as u8];
            back.extend(echo);
            asked.write_all(&back).await.unwrap();
            hello
        });
        let folder = tempfile::tempdir().unwrap();
        let (launcher, cancel) = (asker(&folder), CancellationToken::new());
        let address = format!("127.0.0.1:{port}");
        let answer = launcher.ask_server(&address, &cancel).await.unwrap();
        assert_eq!((answer.players, answer.room), (3, 20));
        assert_eq!(
            (answer.game.as_str(), answer.says.as_str()),
            ("Paper 1.21.1", "Hello there")
        );
        assert!(answer.ping < PATIENCE);
        let hello = server.await.unwrap();
        // No version, the name it was asked by, the port, and only a question.
        let mut expected = vec![0, 0xff, 0xff, 0xff, 0xff, 0x0f, 9];
        expected.extend(b"127.0.0.1");
        expected.extend(port.to_be_bytes());
        expected.push(1);
        assert_eq!(hello, expected);
        // Nobody listens there any more.
        assert_eq!(launcher.ask_server(&address, &cancel).await, None);
    }

    #[tokio::test]
    async fn one_that_only_listens_is_not_waited_for() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let folder = tempfile::tempdir().unwrap();
        let cancel = CancellationToken::new();
        cancel.cancel();
        assert_eq!(asker(&folder).ask_server(&address, &cancel).await, None);
        let began = Instant::now();
        let (launcher, cancel) = (asker(&folder), CancellationToken::new());
        assert_eq!(launcher.ask_server(&address, &cancel).await, None);
        assert!(began.elapsed() < PATIENCE * 2);
    }

    #[test]
    fn an_address_is_read_as_the_game_reads_it() {
        let read = |address| parse(address).map(|(host, port)| (host, port.unwrap_or(0)));
        let is = |host: &str, port| Some((host.to_owned(), port));
        assert_eq!(read(" play.example.net "), is("play.example.net", 0));
        assert_eq!(read("10.0.0.2:25570"), is("10.0.0.2", 25570));
        assert_eq!(read("[2001:db8::1]:7"), is("2001:db8::1", 7));
        assert_eq!(read("2001:db8::1"), is("2001:db8::1", 0));
        assert_eq!(read("host:port"), None);
        assert_eq!(read(""), None);
    }
}
