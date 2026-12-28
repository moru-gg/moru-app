//! What the game says, line by line. It comes in two forms, and a modded
//! game mixes them: Mojang's logging writes events in XML, a loader's writes
//! lines with a head. Java itself writes neither.

use std::fmt;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

const EVENT: &str = "<log4j:Event";
const EVENT_END: &str = "</log4j:Event>";
/// An event that grows beyond this is a game gone wrong, and shown as it is.
const LONGEST: usize = 1024 * 1024;
const HIDDEN: &str = "…";
/// As much of the end of a log is read for its last lines.
const END: u64 = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
    Fatal,
}

/// One thing the game said, with the stack trace that belongs to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// `13:53:58`, or milliseconds since 1970 in a game with Mojang's logging.
    pub at: Option<At>,
    /// None for what has no head: a stack trace, or Java itself.
    pub level: Option<Level>,
    pub thread: String,
    pub logger: String,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum At {
    Millis(u64),
    /// Hours, minutes and seconds of the day it was said.
    Clock(u8, u8, u8),
}

impl Level {
    const ALL: [(Self, &str); 6] = [
        (Self::Trace, "TRACE"),
        (Self::Debug, "DEBUG"),
        (Self::Info, "INFO"),
        (Self::Warn, "WARN"),
        (Self::Error, "ERROR"),
        (Self::Fatal, "FATAL"),
    ];

    fn parse(name: &str) -> Option<Self> {
        let mut all = Self::ALL.into_iter();
        all.find_map(|(level, known)| (known == name).then_some(level))
    }
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(Self::ALL[*self as usize].1)
    }
}

impl At {
    fn clock(self) -> (u8, u8, u8) {
        match self {
            Self::Clock(hour, minute, second) => (hour, minute, second),
            Self::Millis(at) => {
                let at = i64::try_from(at).unwrap_or_default();
                let at = jiff::Timestamp::from_millisecond(at).unwrap_or_default();
                let at = at.to_zoned_datetime(jiff::tz::TimeZone::system());
                (at.hour() as u8, at.minute() as u8, at.second() as u8)
            }
        }
    }

    /// How long after `start` it was, both in milliseconds. A clock leaves
    /// open which day that was, and it is taken for the first.
    pub(super) fn after(self, start: u64) -> u64 {
        const DAY: u64 = 24 * 60 * 60;
        if let Self::Millis(at) = self {
            return at.saturating_sub(start);
        }
        let seconds = |at: Self| {
            let (hour, minute, second) = at.clock();
            (u64::from(hour) * 60 + u64::from(minute)) * 60 + u64::from(second)
        };
        (DAY + seconds(self) - seconds(Self::Millis(start))) % DAY * 1000
    }
}

/// `21:38:14`, as the clock of this computer shows it.
impl fmt::Display for At {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (hour, minute, second) = self.clock();
        write!(f, "{hour:02}:{minute:02}:{second:02}")
    }
}

/// `[13:53:58] [Render thread/INFO]: text`, whatever form it had.
impl fmt::Display for Line {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(level) = self.level {
            if let Some(at) = self.at {
                write!(f, "[{at}] ")?;
            }
            write!(f, "[{}/{level}]: ", self.thread)?;
        }
        f.write_str(&self.text)
    }
}

/// The last lines of a log, `most` of them, as a person reads them.
pub fn last_lines(log: &Path, most: usize) -> io::Result<String> {
    let mut file = File::open(log)?;
    let from = file.metadata()?.len().saturating_sub(END);
    file.seek(SeekFrom::Start(from))?;
    let mut end = Vec::new();
    file.read_to_end(&mut end)?;
    if from > 0 {
        // What is left of a line or an event says nothing.
        let cut = end.iter().position(|byte| *byte == b'\n');
        end.drain(..cut.map_or(0, |cut| cut + 1));
        let text = String::from_utf8_lossy(&end);
        let (begins, ends) = (text.find(EVENT), text.find(EVENT_END));
        if let Some(ends) = ends.filter(|ends| begins.is_none_or(|begins| *ends < begins)) {
            end = text[ends + EVENT_END.len()..].as_bytes().to_vec();
        }
    }
    let mut said = String::new();
    let mut hear = |line: Line| {
        use fmt::Write;
        // Memory is all it could fail for.
        let _ = writeln!(said, "{line}");
    };
    let mut reader = Reader::default();
    reader.read(&end, &mut hear);
    reader.finish(&mut hear);
    let lines: Vec<&str> = said.lines().collect();
    Ok(lines[lines.len().saturating_sub(most)..].join("\n"))
}

/// Makes [`Line`]s of bytes that come in pieces.
#[derive(Default)]
pub(crate) struct Reader {
    /// The start of a line that has no end yet.
    rest: Vec<u8>,
    /// The start of an event that has no end yet.
    event: String,
}

impl Reader {
    /// Hands every line that `bytes` completes to `hear`.
    pub(crate) fn read(&mut self, bytes: &[u8], hear: &mut dyn FnMut(Line)) {
        self.rest.extend_from_slice(bytes);
        let Some(end) = self.rest.iter().rposition(|byte| *byte == b'\n') else {
            return;
        };
        let rest = self.rest.split_off(end + 1);
        let whole = std::mem::replace(&mut self.rest, rest);
        for line in whole.split(|byte| *byte == b'\n') {
            let line = String::from_utf8_lossy(line.strip_suffix(b"\r").unwrap_or(line));
            self.line(&line, hear);
        }
    }

    /// There is no more: what is left is a line without an end.
    pub(crate) fn finish(&mut self, hear: &mut dyn FnMut(Line)) {
        let rest = std::mem::take(&mut self.rest);
        self.line(&String::from_utf8_lossy(&rest), hear);
        let event = std::mem::take(&mut self.event);
        for line in event.lines() {
            hear(plain(line));
        }
    }

    fn line(&mut self, line: &str, hear: &mut dyn FnMut(Line)) {
        if self.event.is_empty() {
            if line.trim_start().starts_with(EVENT) {
                self.event.push_str(line);
            } else if !line.trim().is_empty() {
                hear(plain(line));
            }
        } else {
            self.event.push('\n');
            self.event.push_str(line);
        }
        if self.event.is_empty() {
            return;
        }
        if line.trim_end().ends_with(EVENT_END) {
            let event = std::mem::take(&mut self.event);
            hear(read_event(&event).unwrap_or_else(|| plain(&event)));
        } else if self.event.len() > LONGEST {
            hear(plain(&std::mem::take(&mut self.event)));
        }
    }
}

fn read_event(event: &str) -> Option<Line> {
    let (head, body) = event.split_once('>')?;
    let attribute = |name: &str| {
        let (_, rest) = head.split_once(&format!(" {name}=\""))?;
        Some(unescaped(rest.split_once('"')?.0))
    };
    let mut text = element(body, "log4j:Message")?;
    if let Some(trace) = element(body, "log4j:Throwable") {
        text.push('\n');
        text.push_str(trace.trim_end());
    }
    Some(Line {
        at: attribute("timestamp")?.parse().ok().map(At::Millis),
        level: Level::parse(&attribute("level")?),
        thread: attribute("thread").unwrap_or_default(),
        logger: attribute("logger").unwrap_or_default(),
        text: hide(text),
    })
}

/// The text of an element that has nothing but one block of characters.
fn element(body: &str, name: &str) -> Option<String> {
    let (_, rest) = body.split_once(&format!("<{name}>"))?;
    let (inner, _) = rest.split_once(&format!("</{name}>"))?;
    match inner
        .trim()
        .strip_prefix("<![CDATA[")
        .and_then(|text| text.strip_suffix("]]>"))
    {
        // An end of the block in the text itself is written like this.
        Some(text) => Some(text.replace("]]>]]&gt;<![CDATA[", "]]>")),
        None => Some(unescaped(inner)),
    }
}

fn unescaped(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// `[13:53:58] [Render thread/INFO] [minecraft/TextureAtlas]: text`, where
/// the logger can be missing.
fn plain(line: &str) -> Line {
    head(line).unwrap_or_else(|| Line {
        at: None,
        level: None,
        thread: String::new(),
        logger: String::new(),
        text: hide(line.to_owned()),
    })
}

fn head(line: &str) -> Option<Line> {
    let (time, rest) = line.strip_prefix('[')?.split_once("] [")?;
    let (from, rest) = rest.split_once(']')?;
    let (thread, level) = from.rsplit_once('/')?;
    let (logger, text) = match rest.strip_prefix(" [") {
        Some(rest) => rest.split_once("]: ").or_else(|| rest.split_once("]:"))?,
        None => (
            "",
            rest.strip_prefix(": ").or_else(|| rest.strip_prefix(':'))?,
        ),
    };
    Some(Line {
        at: clock(time),
        level: Some(Level::parse(level)?),
        thread: thread.to_owned(),
        logger: logger.trim_end_matches('/').to_owned(),
        text: hide(text.to_owned()),
    })
}

/// `13:53:58`, or with a date before it and milliseconds behind it.
fn clock(time: &str) -> Option<At> {
    let mut parts = time.split(' ').next_back()?.split(':');
    let mut number = || {
        let part = parts.next()?;
        part.split('.').next()?.parse::<u8>().ok()
    };
    Some(At::Clock(number()?, number()?, number()?))
}

/// Old versions write down the token they sign in with, and people post
/// their logs.
fn hide(text: String) -> String {
    let mut text = text;
    for (before, end) in [
        ("token:", [':', ')']),
        ("--accessToken ", [' ', '\n']),
        ("--accessToken, ", [',', ']']),
    ] {
        let mut from = 0;
        while let Some(at) = text[from..].find(before) {
            let start = from + at + before.len();
            let length = text[start..].find(end).unwrap_or(text.len() - start);
            text.replace_range(start..start + length, HIDDEN);
            from = start + HIDDEN.len();
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clock_tells_how_long_after_the_start_something_was_said() {
        let start = 1_800_000_000_000;
        assert_eq!(At::Millis(start + 1500).after(start), 1500);
        for seconds in [0, 90, 23 * 60 * 60] {
            let (hour, minute, second) = At::Millis(start + seconds * 1000).clock();
            let said = At::Clock(hour, minute, second);
            assert_eq!(said.after(start), seconds * 1000);
        }
    }

    fn read(pieces: &[&str]) -> Vec<Line> {
        let mut lines = Vec::new();
        let mut reader = Reader::default();
        for piece in pieces {
            reader.read(piece.as_bytes(), &mut |line| lines.push(line));
        }
        reader.finish(&mut |line| lines.push(line));
        lines
    }

    #[test]
    fn events_and_lines_and_java_itself_are_read_in_one_go() {
        let lines = read(&[
            "OpenJDK 64-Bit Server VM warning: something\r\n  <log4j:Event logger=\"a.b.C\" timest",
            "amp=\"1798206763595\" level=\"WARN\" thread=\"Render thread\">\n    <log4j:Message><![CDATA[Two\nlines <b>]]></log4j:Message>\n",
            "    <log4j:Throwable><![CDATA[java.lang.Error: no\n\tat a.b.C.d(C.java:1)\n]]></log4j:Throwable>\n  </log4j:Event>\n",
            "[13:53:58] [Render thread/INFO] [minecraft/TextureAtlas]: Created: 64x64\n[13:53:59] [main/ERROR]: gone\n\tat e.f",
        ]);
        let short: Vec<_> = lines
            .iter()
            .map(|line| {
                (
                    line.at,
                    line.level,
                    line.logger.as_str(),
                    line.text.as_str(),
                )
            })
            .collect();
        assert_eq!(
            short,
            [
                (
                    None,
                    None,
                    "",
                    "OpenJDK 64-Bit Server VM warning: something"
                ),
                (
                    Some(At::Millis(1_798_206_763_595)),
                    Some(Level::Warn),
                    "a.b.C",
                    "Two\nlines <b>\njava.lang.Error: no\n\tat a.b.C.d(C.java:1)"
                ),
                (
                    Some(At::Clock(13, 53, 58)),
                    Some(Level::Info),
                    "minecraft/TextureAtlas",
                    "Created: 64x64"
                ),
                (Some(At::Clock(13, 53, 59)), Some(Level::Error), "", "gone"),
                (None, None, "", "\tat e.f"),
            ]
        );
        assert_eq!(lines[1].thread, "Render thread");
    }

    #[test]
    fn a_token_is_never_shown() {
        let lines = read(&[
            "[12:00:00] [Client thread/INFO]: (Session ID is token:eyJhbGciOi.abc-_:0123456789abcdef)\n",
            "[12:00:00] [main/INFO]: args [--uuid, 1, --accessToken, eyJhbGciOi, --clientId, ]\n",
        ]);
        assert_eq!(lines[0].text, "(Session ID is token:…:0123456789abcdef)");
        assert_eq!(
            lines[1].text,
            "args [--uuid, 1, --accessToken, …, --clientId, ]"
        );
    }

    #[test]
    fn the_last_lines_read_the_same_in_either_form() {
        let folder = tempfile::tempdir().unwrap();
        let log = folder.path().join("log.txt");
        let last = |written: &str| {
            std::fs::write(&log, written).unwrap();
            last_lines(&log, 3).unwrap()
        };
        let plain: String = (0..9_000)
            .map(|count| format!("[12:00:00] [main/INFO]: 줄 {count}\n"))
            .collect();
        let three =
            "[12:00:00] [main/INFO]: 줄 8998\n[12:00:00] [main/INFO]: 줄 8999\njava.lang.Error: no";
        assert_eq!(last(&(plain + "java.lang.Error: no")), three);

        let event = |count: u32| {
            format!(
                "<log4j:Event logger=\"a.B\" timestamp=\"1798206763595\" level=\"ERROR\" thread=\"main\">\n  \
                 <log4j:Message><![CDATA[line {count}]]></log4j:Message>\n  \
                 <log4j:Throwable><![CDATA[java.lang.Error: no\n\tat a.B.c(B.java:1)\n]]></log4j:Throwable>\n\
                 </log4j:Event>\n"
            )
        };
        let events: String = (0..900).map(event).collect();
        let said = At::Millis(1_798_206_763_595);
        let three =
            format!("[{said}] [main/ERROR]: line 899\njava.lang.Error: no\n\tat a.B.c(B.java:1)");
        assert_eq!(last(&events), three);
        // Whatever of the first one is left is not shown as it is.
        std::fs::write(&log, &events).unwrap();
        assert!(!last_lines(&log, usize::MAX).unwrap().contains("log4j"));
        assert_eq!(last("one"), "one");
    }
}
