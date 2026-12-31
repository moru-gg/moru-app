//! Files from the network: many at once, each checked against the checksum
//! its list gives, and gone on with from where it broke off.
//!
//! A file grows beside its place as `<name>.part` and gets its name when it is
//! whole and right, so whatever has its name can be used. What a stopped
//! download leaves is where the next one starts.

mod checksum;
mod host;
mod meter;
mod pace;
mod part;
#[cfg(test)]
mod tests;

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use futures_util::StreamExt;
use rayon::prelude::*;
use rayon::{ThreadPool, ThreadPoolBuilder};
use reqwest::header::{
    ACCEPT_ENCODING, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, HeaderMap, HeaderValue, LOCATION,
    RANGE, RETRY_AFTER,
};
use reqwest::{Client, Response, Url, redirect};
use tokio_util::sync::CancellationToken;

pub use checksum::{Checksum, is_right};
pub(crate) use meter::LAST;
pub use meter::{Again, Arrived, Arriving, Progress, Watch, Why};
pub use pace::Limits;

use crate::error::Error;
use crate::files;
use crate::sites::Site;
use host::{AT_ONCE, Host, Turn};
use meter::{Meter, Share};
use pace::Pace;
use part::{Opened, Part};

/// Files up to this size are held in memory until they are whole: asking for
/// one again costs less than keeping half of it. Larger ones go on from the
/// middle.
const SMALL: u64 = 512 * 1024;
/// How long each time until a file is asked for once more that its own list
/// names, and its site says it hasn't: Forge's does so now and then.
pub(crate) const DOUBTS: [Duration; 3] = match cfg!(test) {
    true => [Duration::from_millis(1); 3],
    false => [
        Duration::from_secs(2),
        Duration::from_secs(5),
        Duration::from_secs(10),
    ],
};
/// How often in a row a file may fail without a byte more of it.
const TRIES: u32 = 6;
/// How often all that is done again when nobody can be reached who could be
/// before: some ten minutes, for whoever changes his network.
const PATIENCE: u32 = if cfg!(test) { 10 } else { 75 };
/// The same for a file whose site says nothing while others answer: some 40
/// seconds.
const ALONE: u32 = 5;
/// The first pause after a failure. Each one is twice as long as the last, up
/// to so many.
const BEAT: Duration = Duration::from_millis(if cfg!(test) { 1 } else { 250 });
const LONGEST_BEATS: u32 = 16;
/// When nothing has come for so long, it is said.
const SILENCE: Duration = Duration::from_millis(if cfg!(test) { 40 } else { 5_000 });
const DOCUMENT_TRIES: u32 = 3;
/// How long the next bytes are waited for, and the same at sites that may
/// think for long before they send the first.
const PATIENT: Duration = Duration::from_secs(30);
const MORE_PATIENT: Duration = Duration::from_secs(120);
/// How often one site may send on to the next.
const HOPS: usize = 10;
const NO_SUCH_PART: u16 = 416;
const LARGEST_DOCUMENT: usize = 32 * 1024 * 1024;
/// A pause without a length of its own, and the longest anyone sits through.
const PAUSE: Duration = Duration::from_secs(2);
const LONGEST_PAUSE: Duration = Duration::from_secs(120);
/// What stays free: the game writes worlds and logs to the same disk, and a
/// world that cannot be saved whole is lost.
pub(crate) const SPARE: u64 = 256 * 1024 * 1024;

/// A file to have at `path`.
#[derive(Clone, Debug)]
pub struct Fetch {
    /// Where it can be had, tried in this order.
    pub urls: Vec<String>,
    pub path: PathBuf,
    pub size: Option<u64>,
    /// The file has to agree with all of them.
    pub checksums: Vec<Checksum>,
    /// A smaller transfer of the same file, tried first.
    pub packed: Option<Packed>,
    pub executable: bool,
    /// What it is called, where its address does not say. A path may stand
    /// before it.
    pub called: Option<Arc<str>>,
    /// Whether it is among the files when they are counted for a person.
    pub is_counted: bool,
    /// Whoever has it says in a list of his own that it is there.
    pub is_listed: bool,
}

/// The file as `.lzma`, as Mojang serves its Java.
#[derive(Clone, Debug)]
pub struct Packed {
    pub url: String,
    pub size: u64,
    pub checksum: Checksum,
}

impl Fetch {
    pub fn new(url: impl Into<String>, path: impl Into<PathBuf>, checksum: Checksum) -> Self {
        Self {
            urls: vec![url.into()],
            path: path.into(),
            size: None,
            checksums: vec![checksum],
            packed: None,
            executable: false,
            called: None,
            is_counted: true,
            is_listed: false,
        }
    }

    pub fn listed(mut self) -> Self {
        self.is_listed = true;
        self
    }

    pub fn size(mut self, size: impl Into<Option<u64>>) -> Self {
        self.size = size.into();
        self
    }

    pub fn called(mut self, name: &str) -> Self {
        self.called = Some(name.into());
        self
    }

    /// Whether it is at its place, by its size alone where that is known.
    pub(crate) fn is_there(&self) -> bool {
        match self.size {
            Some(size) => self
                .path
                .metadata()
                .is_ok_and(|found| found.is_file() && found.len() == size),
            None => is_right(&self.path, None, &self.checksums),
        }
    }

    /// What to call it before a person.
    fn name(&self) -> Arc<str> {
        let last = |path: &str| Arc::from(path.rsplit('/').next().unwrap_or(path));
        if let Some(name) = &self.called {
            return last(name);
        }
        let url = self.urls.first().map_or("", String::as_str);
        let name = url.split(['?', '#']).next().unwrap_or(url);
        let name = name.rsplit('/').next().unwrap_or(name);
        let mut plain = Vec::with_capacity(name.len());
        let mut rest = name;
        while let Some((before, after)) = rest.split_once('%') {
            plain.extend(before.bytes());
            let coded = after
                .get(..2)
                .and_then(|two| u8::from_str_radix(two, 16).ok());
            plain.push(coded.unwrap_or(b'%'));
            rest = if coded.is_some() { &after[2..] } else { after };
        }
        plain.extend(rest.bytes());
        String::from_utf8_lossy(&plain).into()
    }

    fn sources(&self) -> impl Iterator<Item = Source<'_>> {
        let packed = self.packed.iter().map(|packed| Source {
            url: &packed.url,
            size: Some(packed.size),
            checksums: std::slice::from_ref(&packed.checksum),
            packed: true,
        });
        packed.chain(self.urls.iter().map(|url| Source {
            url,
            size: self.size,
            checksums: &self.checksums,
            packed: false,
        }))
    }

    /// What comes over the network for it, as far as its list says.
    pub(crate) fn transfer(&self) -> u64 {
        let packed = self.packed.as_ref().map(|packed| packed.size);
        packed.or(self.size).unwrap_or(0)
    }

    /// What an earlier download left of it.
    fn have(&self) -> u64 {
        if self.transfer() <= SMALL {
            return 0;
        }
        let part = part::beside(&self.path, self.packed.is_some());
        part.metadata().map_or(0, |part| part.len())
    }

    /// What still has to come over the network for it.
    pub(crate) fn left(&self) -> u64 {
        self.transfer().saturating_sub(self.have())
    }

    /// What it still takes on disk.
    fn room(&self) -> u64 {
        let packed = self.packed.as_ref().map_or(0, |packed| packed.size);
        (self.size.unwrap_or(0) + packed).saturating_sub(self.have())
    }
}

/// How much of a file of `size` bytes is at its place, or beside it from an
/// earlier time.
pub(crate) fn here(path: &Path, size: u64) -> u64 {
    let length = |path: &Path| path.metadata().map_or(0, |found| found.len());
    if length(path) == size {
        return size;
    }
    length(&part::beside(path, false)).min(size)
}

#[derive(Clone, Copy)]
struct Source<'f> {
    url: &'f str,
    size: Option<u64>,
    checksums: &'f [Checksum],
    packed: bool,
}

/// What a batch took.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fetched {
    pub files: u32,
    /// Over the network, with what came in vain.
    pub bytes: u64,
    /// Already there and right.
    pub reused: u32,
    pub reused_bytes: u64,
    /// Gone on with from the middle.
    pub resumed: u32,
    /// Asked for once more after a failure.
    pub again: u32,
}

impl std::ops::AddAssign for Fetched {
    fn add_assign(&mut self, more: Self) {
        self.files += more.files;
        self.bytes += more.bytes;
        self.reused += more.reused;
        self.reused_bytes += more.reused_bytes;
        self.resumed += more.resumed;
        self.again += more.again;
    }
}

/// A list that changes, such as the one of all Minecraft versions.
pub struct Document {
    pub bytes: Vec<u8>,
    /// Nobody answered; these are the bytes of the last time.
    pub old: bool,
}

/// The way to the network. Clones share it, so that a site gets no more
/// requests at once from two installs than from one.
#[derive(Clone)]
pub struct Downloads(Arc<Inner>);

struct Inner {
    agent: String,
    http: Client,
    direct: OnceLock<Client>,
    /// For the sites that think for long.
    patient: OnceLock<Client>,
    slow: Vec<String>,
    keyed: Option<Keyed>,
    hosts: Mutex<HashMap<String, Arc<Host>>>,
    /// How often each site has answered with what.
    asked: Mutex<BTreeMap<(String, u16), u32>>,
    pace: Arc<Pace>,
    free: fn(&Path) -> io::Result<u64>,
}

/// What opens CurseForge, which only answers who has a key.
struct Keyed {
    /// The sites it is for. It goes to nobody else.
    origins: Vec<String>,
    key: HeaderValue,
    /// Whoever has refused it once is not asked again as long as moru runs:
    /// the site that answers questions, and the one with the files.
    is_refused: AtomicBool,
    has_no_files: AtomicBool,
}

/// `patience` is for each piece, not for a whole file.
fn client(agent: &str, policy: redirect::Policy, patience: Duration) -> Result<Client, Error> {
    let builder = Client::builder()
        .user_agent(agent)
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(patience)
        .redirect(policy);
    #[cfg(test)]
    let builder = builder.no_proxy();
    let http = builder.build();
    http.map_err(|error| Error::unreadable("HTTP client", error))
}

/// Follows a site to wherever a file may come from.
fn safe() -> redirect::Policy {
    redirect::Policy::custom(|attempt| {
        if attempt.previous().len() > HOPS {
            attempt.error("too many redirects")
        } else if is_safe(attempt.url()) {
            attempt.follow()
        } else {
            attempt.error("redirected to an unprotected address")
        }
    })
}

/// What a site is asked.
#[derive(Clone, Copy)]
struct Question<'q> {
    url: &'q str,
    wants: Wants<'q>,
}

/// What came of asking once.
enum Said {
    Answer(Answer),
    /// It is to be had there.
    Elsewhere(Url),
}

#[derive(Clone, Copy)]
enum Wants<'q> {
    /// A file as it is, from this byte on.
    File(u64),
    /// How long it is, and nothing of it.
    Size,
    /// This may come compressed.
    Document,
    /// The answer to a question in JSON, which does not fit into an address.
    Answer(&'q [u8]),
}

/// Why an attempt ended without the whole file.
enum Fail {
    /// Worth another try after a moment.
    Again(Error),
    /// Nothing came for as long as the slowest sites need.
    Silent(Error),
    /// The site asked for a pause until then, which holds back everything it
    /// is asked.
    Paused(Error, Instant),
    Never(Error),
}

impl From<Error> for Fail {
    fn from(error: Error) -> Self {
        Self::Never(error)
    }
}

impl Downloads {
    /// `agent` tells the sites who asks; Modrinth and Adoptium want a name
    /// and a way to reach us in it.
    pub fn new(agent: &str) -> Result<Self, Error> {
        Self::with_key(agent, None, Limits::default())
    }

    /// `key` is what opens CurseForge, and its sites.
    pub fn with_key(
        agent: &str,
        key: Option<(&[&str], &str)>,
        limits: Limits,
    ) -> Result<Self, Error> {
        let http = client(agent, safe(), PATIENT)?;
        let keyed = match key {
            Some((sites, key)) => {
                let bad = |what: &str| Error::unreadable(what, "it cannot be used");
                let mut key = HeaderValue::from_str(key).map_err(|_| bad("a key"))?;
                // Nobody sees it who has a request printed.
                key.set_sensitive(true);
                let origins = sites
                    .iter()
                    .map(|site| site_of(site).ok_or_else(|| bad(site)));
                Some(Keyed {
                    origins: origins.collect::<Result<_, _>>()?,
                    key,
                    is_refused: AtomicBool::new(false),
                    has_no_files: AtomicBool::new(false),
                })
            }
            None => None,
        };
        Ok(Self(Arc::new(Inner {
            agent: agent.to_owned(),
            http,
            direct: OnceLock::new(),
            patient: OnceLock::new(),
            slow: Vec::new(),
            keyed,
            hosts: Mutex::default(),
            asked: Mutex::default(),
            pace: Pace::new(limits),
            free: |folder| fs4::available_space(folder),
        })))
    }

    /// Waits longer for what these sites send. To be said before anybody else
    /// has a clone.
    pub(crate) fn is_patient_with(&mut self, sites: &[&str]) {
        let inner = Arc::get_mut(&mut self.0).expect("nobody else has it yet");
        inner.slow = sites.iter().filter_map(|site| site_of(site)).collect();
    }

    /// How long all sites are waited for, and how long those that are slow.
    #[cfg(test)]
    pub(crate) fn hurry(&mut self, patient: Duration, more: Duration) {
        let inner = Arc::get_mut(&mut self.0).unwrap();
        let client = |patience| client("moru test", safe(), patience).unwrap();
        (inner.http, inner.patient) = (client(patient), client(more).into());
    }

    /// From now on, and for what is under way.
    pub(crate) fn limit(&self, limits: Limits) {
        self.0.pace.change(limits);
    }

    /// Whether there is a key for CurseForge, and it hasn't refused it.
    pub(crate) fn has_key(&self) -> bool {
        let keyed = self.0.keyed.as_ref();
        keyed.is_some_and(|keyed| !keyed.is_refused.load(Relaxed))
    }

    /// Whether there is one, and it has.
    pub(crate) fn is_key_refused(&self) -> bool {
        self.0.keyed.is_some() && !self.has_key()
    }

    /// Whether CurseForge gives us files, as far as we know.
    pub(crate) fn has_files(&self) -> bool {
        let keyed = self.0.keyed.as_ref();
        keyed.is_some_and(|keyed| !keyed.has_no_files.load(Relaxed))
    }

    /// How often each site has answered with what: 0 is no answer.
    pub(crate) fn asked(&self) -> BTreeMap<(String, u16), u32> {
        let asked = self.0.asked.lock();
        asked.unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Has every one of `files` at its place. What is there and right is not
    /// asked for. The first file that cannot be had ends it; what came until
    /// then stays, and so does everything when `cancel` stops it. A network
    /// that goes away in the middle is waited for, and a site that says
    /// nothing is asked again for as long as others answer, whoever asks them.
    ///
    /// All of them go to one disk.
    pub async fn get(
        &self,
        files: Vec<Fetch>,
        watch: Watch<'_>,
        cancel: &CancellationToken,
    ) -> Result<Fetched, Error> {
        let got = self.get_most(files, &|_| false, watch, cancel).await?;
        Ok(got.0)
    }

    /// The same, but goes on without those of which `is_elsewhere` says that
    /// there are other ways to them: when their sites refuse them, or have
    /// something else under their names. They are told, and nothing is at
    /// their places.
    pub(crate) async fn get_most(
        &self,
        files: Vec<Fetch>,
        is_elsewhere: &(dyn Fn(&Fetch) -> bool + Sync),
        watch: Watch<'_>,
        cancel: &CancellationToken,
    ) -> Result<(Fetched, Vec<Arc<Fetch>>), Error> {
        unless_cancelled(cancel, async {
            let (stop, free) = (cancel.clone(), self.0.free);
            let (missing, mut done) = worker(move || {
                let (missing, done) = missing(files, &stop);
                room(&missing, free)?;
                let missing = missing.into_iter().map(|file| {
                    let have = file.have();
                    (file, have)
                });
                Ok::<_, Error>((missing.collect::<Vec<_>>(), done))
            })
            .await?;
            let meter = Meter::new(watch, &missing, (done.reused, done.reused_bytes));
            let mut lacking = Vec::new();
            if missing.is_empty() {
                return Ok((done, lacking));
            }
            let before = self.heard();
            let all = missing.iter().map(|(file, have)| {
                let share = meter.begins(file, *have);
                let got = self.one(file, share, before, is_elsewhere(file));
                async move { got.await.map(|is_here| (file, is_here)) }
            });
            let mut running = futures_util::stream::iter(all).buffer_unordered(AT_ONCE);
            let mut look = tokio::time::interval(SILENCE / 4);
            loop {
                tokio::select! {
                    done = running.next() => match done.transpose()? {
                        Some((file, false)) => lacking.push(file.clone()),
                        Some(_) => {}
                        None => break,
                    },
                    _ = look.tick() => meter.look(),
                }
            }
            drop(running);
            if !lacking.is_empty() {
                meter.is_through();
                let wrong = lacking.clone();
                worker(move || {
                    for file in wrong {
                        let _ = std::fs::remove_file(&file.path);
                    }
                })
                .await;
            }
            done.files = (missing.len() - lacking.len()) as u32;
            done.bytes = meter.wire.into_inner();
            done.resumed = meter.resumed.into_inner();
            done.again = meter.again.into_inner();
            Ok((done, lacking))
        })
        .await
    }

    /// A list that changes. The answer is kept at `kept`: for `fresh` it is
    /// taken without asking, and after that when nobody answers.
    pub async fn document(
        &self,
        url: &str,
        kept: &Path,
        fresh: Duration,
        cancel: &CancellationToken,
    ) -> Result<Document, Error> {
        let last = || async {
            tokio::fs::read(kept)
                .await
                .ok()
                .filter(|bytes| !bytes.is_empty())
        };
        let age = tokio::fs::metadata(kept)
            .await
            .and_then(|found| found.modified())
            .ok()
            .and_then(|at| at.elapsed().ok());
        if age.is_some_and(|age| age < fresh)
            && let Some(bytes) = last().await
        {
            return Ok(Document { bytes, old: false });
        }
        match self.text(url, cancel).await {
            Ok(bytes) => {
                let (path, copy) = (kept.to_owned(), bytes.clone());
                worker(move || files::write(&path, &copy)).await?;
                Ok(Document { bytes, old: false })
            }
            Err(Error::Cancelled) => Err(Error::Cancelled),
            Err(error) => match last().await {
                Some(bytes) => Ok(Document { bytes, old: true }),
                None => Err(error),
            },
        }
    }

    /// Something small that is not kept, such as the checksum beside a file.
    pub async fn text(&self, url: &str, cancel: &CancellationToken) -> Result<Vec<u8>, Error> {
        self.read(url, Wants::Document, cancel).await
    }

    /// The answer to a question that does not fit into an address.
    pub(crate) async fn answer(
        &self,
        url: &str,
        question: &impl serde::Serialize,
        cancel: &CancellationToken,
    ) -> Result<Vec<u8>, Error> {
        let body = serde_json::to_vec(question).map_err(|error| Error::unreadable(url, error))?;
        self.read(url, Wants::Answer(&body), cancel).await
    }

    /// `most` bytes of a file from byte `from` on, or as many as there are;
    /// none from a site that only has whole files.
    pub(crate) async fn part(
        &self,
        url: &str,
        from: u64,
        most: usize,
        cancel: &CancellationToken,
    ) -> Result<Option<Vec<u8>>, Error> {
        let question = Question {
            url,
            wants: Wants::File(from),
        };
        unless_cancelled(cancel, async {
            let mut tries = Tries::new(DOCUMENT_TRIES);
            loop {
                let answer = async {
                    let mut answer = self.ask(question).await?;
                    if from > 0 && !answer.starts_at(from) {
                        return Ok(None);
                    }
                    let mut part = Vec::with_capacity(most);
                    while part.len() < most
                        && let Some(piece) = answer.piece().await?
                    {
                        let rest = piece.len().min(most - part.len());
                        part.extend_from_slice(&piece[..rest]);
                    }
                    answer.turn.went_well();
                    Ok(Some(part))
                };
                match answer.await {
                    Ok(part) => return Ok(part),
                    Err(fail) => tries.after(fail).await?,
                }
            }
        })
        .await
    }

    /// How long a file is, for a list that does not say. None when its site
    /// does not either.
    pub(crate) async fn size(&self, url: &str, cancel: &CancellationToken) -> Option<u64> {
        let question = Question {
            url,
            wants: Wants::Size,
        };
        let asked = unless_cancelled(cancel, async { Ok(self.ask(question).await.ok()) });
        let answer = asked.await.ok()??;
        answer.turn.went_well();
        let length = answer.response.headers().get(CONTENT_LENGTH)?;
        length.to_str().ok()?.parse().ok()
    }

    async fn read(
        &self,
        url: &str,
        wants: Wants<'_>,
        cancel: &CancellationToken,
    ) -> Result<Vec<u8>, Error> {
        let question = Question { url, wants };
        unless_cancelled(cancel, async {
            let mut tries = Tries::new(DOCUMENT_TRIES);
            loop {
                let answer = async {
                    let mut answer = self.ask(question).await?;
                    let mut body = Vec::new();
                    while let Some(piece) = answer.piece().await? {
                        if body.len() + piece.len() > LARGEST_DOCUMENT {
                            return Err(Error::unreadable(shown(url), "it is too large").into());
                        }
                        body.extend_from_slice(&piece);
                    }
                    answer.turn.went_well();
                    Ok(body)
                };
                match answer.await {
                    Ok(body) => return Ok(body),
                    Err(fail) => tries.after(fail).await?,
                }
            }
        })
        .await
    }

    /// `before` is what had been heard when its batch began. Says no when it
    /// `is_elsewhere`, and isn't to be had here.
    async fn one(
        &self,
        file: &Arc<Fetch>,
        mut share: Share<'_, '_>,
        before: u64,
        is_elsewhere: bool,
    ) -> Result<bool, Error> {
        let (mut away, mut alone) = (1, 1);
        let mut doubts = DOUBTS.iter().filter(|_| file.is_listed);
        loop {
            let (had, most) = (self.heard(), share.most());
            let failed = match self.everywhere(file, &mut share).await {
                Ok(()) => {
                    share.end();
                    return Ok(true);
                }
                Err(error) if is_elsewhere && error.is_no() => {
                    share.gives_up();
                    return Ok(false);
                }
                Err(error) => error,
            };
            if failed.is_missing()
                && let Some(pause) = doubts.next()
            {
                tokio::time::sleep(*pause).await;
                share.asked_again();
                continue;
            }
            let Error::Offline { host } = &failed else {
                return Err(failed);
            };
            if share.most() > most {
                (away, alone) = (1, 1);
            }
            // As long as others answer it is not the network that has gone.
            if self.heard() > had || self.is_only_silent(file, before) {
                if alone == ALONE {
                    return Err(Error::NoAnswer {
                        file: file.name().to_string(),
                        host: host.clone(),
                    });
                }
                alone += 1;
                continue;
            }
            // Somebody has answered since, so it was there, and will be again.
            if self.heard() == before || away == PATIENCE {
                return Err(failed);
            }
            away += 1;
        }
    }

    /// Whether all others are through that have answered since `before`, and
    /// the sites of `file` never have.
    fn is_only_silent(&self, file: &Fetch, before: u64) -> bool {
        let own = file.sources().filter_map(|source| site_of(source.url));
        let own: Vec<_> = own.collect();
        let mut heard = 0;
        for (site, host) in self.hosts().iter() {
            let is_own = own.contains(site);
            if is_own && host.heard() > 0 || !is_own && host.is_awaited() {
                return false;
            }
            heard += host.heard();
        }
        heard > before
    }

    /// How much has been heard of all sites together.
    fn heard(&self) -> u64 {
        self.hosts().values().map(|host| host.heard()).sum()
    }

    /// Once at each address that has it.
    async fn everywhere(&self, file: &Arc<Fetch>, share: &mut Share<'_, '_>) -> Result<(), Error> {
        let mut first = None;
        for source in file.sources() {
            let url = Url::parse(source.url);
            let _awaited = url.map(|url| self.host(&url).awaited());
            share.turns_to(host_of(source.url));
            share.is_of(source.size.unwrap_or(0));
            let done = if source.size.is_some_and(|size| size <= SMALL) {
                self.small(source, file, share).await
            } else {
                self.large(source, file, share).await
            };
            match done {
                Ok(()) => return Ok(()),
                // Another address may have it. If none does, the first is the
                // one its list named.
                Err(
                    error @ (Error::Refused { .. }
                    | Error::Offline { .. }
                    | Error::Busy { .. }
                    | Error::TooOften { .. }
                    | Error::WrongFile { .. }),
                ) => {
                    first.get_or_insert(error);
                }
                Err(error) => return Err(error),
            }
        }
        // It has no address at all.
        Err(first.unwrap_or(Error::Blocked { files: 1 }))
    }

    async fn small(
        &self,
        source: Source<'_>,
        file: &Arc<Fetch>,
        share: &mut Share<'_, '_>,
    ) -> Result<(), Error> {
        let mut tries = Tries::new(TRIES);
        loop {
            share.is_asked_for();
            let mut body = Vec::with_capacity(source.size.unwrap_or(0) as usize);
            let answer = async {
                let _leave = self.0.pace.leave().await;
                let mut answer = self.ask(source.from(0)).await?;
                share.is_answered();
                while let Some(piece) = answer.piece().await? {
                    share.came(piece.len() as u64);
                    self.0.pace.take(piece.len()).await;
                    body.extend_from_slice(&piece);
                    if source.is_over(body.len() as u64) {
                        break;
                    }
                }
                answer.turn.went_well();
                Ok(())
            };
            match answer.await {
                Ok(()) => {
                    share.is_here();
                    let file = file.clone();
                    if worker(move || part::keep(body, &file, source.packed)).await? {
                        return Ok(());
                    }
                    share.has(0);
                    share.was_wrong();
                    tries.wrong(source.url)?;
                }
                Err(fail) => {
                    share.has(0);
                    share.failed(&fail);
                    tries.after(fail).await?;
                }
            }
            share.asked_again();
        }
    }

    async fn large(
        &self,
        source: Source<'_>,
        file: &Arc<Fetch>,
        share: &mut Share<'_, '_>,
    ) -> Result<(), Error> {
        let mut part = loop {
            let wanted = file.clone();
            match worker(move || Part::open(&wanted, source.packed)).await? {
                Opened::Done => {
                    share.has(source.size.unwrap_or(0));
                    return Ok(());
                }
                // Another install is at it.
                Opened::Held => tokio::time::sleep(Duration::from_millis(100)).await,
                Opened::Mine(part) => break part,
            }
        };
        share.has(part.have);
        let mut tries = Tries::new(TRIES);
        while !part.is_whole(source.size, source.checksums) {
            share.is_asked_for();
            let before = part.have;
            match self.stream(source, &mut part, share).await {
                Ok(()) if part.is_whole(source.size, source.checksums) => break,
                Ok(()) => {
                    share.has(0);
                    share.was_wrong();
                    part.restart().await?;
                    tries.wrong(source.url)?;
                }
                Err(fail) => {
                    if part.have > before {
                        tries.failed = 0;
                    }
                    share.failed(&fail);
                    tries.after(fail).await?;
                }
            }
            share.asked_again();
        }
        share.is_here();
        let file = file.clone();
        part.finish(file, source).await
    }

    /// Adds to `part` until the site has no more.
    async fn stream(
        &self,
        source: Source<'_>,
        part: &mut Part,
        share: &mut Share<'_, '_>,
    ) -> Result<(), Fail> {
        let _leave = self.0.pace.leave().await;
        let mut answer = self.ask(source.from(part.have)).await?;
        share.is_answered();
        if part.have > 0 && !answer.starts_at(part.have) {
            share.has(0);
            part.restart().await?;
            if answer.has_no_such_part() {
                drop(answer);
                answer = self.ask(source.from(0)).await?;
            }
        }
        if source.size.is_none()
            && let Some(rest) = answer.response.content_length()
        {
            share.is_of(part.have + rest);
            part.promised = Some(part.have + rest);
        }
        while let Some(piece) = answer.piece().await? {
            part.write(&piece).await?;
            share.came(piece.len() as u64);
            self.0.pace.take(piece.len()).await;
            if source.is_over(part.have) {
                return Ok(());
            }
        }
        answer.turn.went_well();
        match source.size.or(part.promised) {
            Some(size) if part.have < size => return Err(Fail::Again(answer.broken())),
            // Whoever doesn't say how much there is says when there is no more.
            None => part.promised = Some(part.have),
            Some(_) => {}
        }
        Ok(())
    }

    async fn ask(&self, question: Question<'_>) -> Result<Answer, Fail> {
        let Question { url, wants } = question;
        let at = Url::parse(url).ok().filter(is_safe);
        let mut at =
            at.ok_or_else(|| Error::unreadable(shown(url), "not an address to download from"))?;
        // The key would go along wherever such a site sends on to, so that is
        // followed step by step.
        let is_followed = self.key_for(&at).is_some();
        for _ in 0..HOPS {
            match self.ask_once(at, wants, is_followed).await? {
                Said::Answer(answer) => return Ok(answer),
                Said::Elsewhere(next) => at = next,
            }
        }
        Err(Error::unreadable(shown(url), "too many redirects").into())
    }

    /// The key, for a site it opens.
    fn key_for(&self, url: &Url) -> Option<&Keyed> {
        let site = url.origin().ascii_serialization();
        let keyed = self.0.keyed.as_ref();
        keyed.filter(|keyed| keyed.origins.contains(&site))
    }

    async fn ask_once(&self, url: Url, wants: Wants<'_>, is_followed: bool) -> Result<Said, Fail> {
        let keyed = self.key_for(&url);
        let is_file = matches!(wants, Wants::File(_) | Wants::Size);
        if let Some(keyed) = keyed {
            if is_file && keyed.has_no_files.load(Relaxed) {
                let (url, status) = (shown(url.as_str()), 401);
                return Err(Error::Refused { url, status }.into());
            }
            if !is_file && keyed.is_refused.load(Relaxed) {
                let site = Site::CurseForge;
                return Err(Error::KeyRefused { site }.into());
            }
        }
        let host: Arc<str> = url.host_str().unwrap_or_default().into();
        let turn = self.host(&url).turn().await;
        let is_slow = self.0.slow.contains(&url.origin().ascii_serialization());
        let http = match is_followed {
            true => self.direct()?,
            false if is_slow => self.patient()?,
            false => &self.0.http,
        };
        let mut request = match wants {
            Wants::Answer(question) => http
                .post(url.clone())
                .header(CONTENT_TYPE, "application/json")
                .body(question.to_vec()),
            Wants::Size => http.head(url.clone()),
            Wants::File(_) | Wants::Document => http.get(url.clone()),
        };
        if let Some(keyed) = keyed {
            request = request.header("x-api-key", keyed.key.clone());
        }
        if is_file {
            request = request.header(ACCEPT_ENCODING, "identity");
        }
        // CurseForge says of a part that there is no such file, and sends on
        // to a site that knows better.
        let asked_for_part = keyed.is_none() && matches!(wants, Wants::File(1..));
        if let Wants::File(from @ 1..) = wants
            && asked_for_part
        {
            request = request.header(RANGE, format!("bytes={from}-"));
        }
        let response = match request.send().await {
            Ok(response) => response,
            Err(error) => {
                self.counts(&url, 0);
                let was_silent = is_slow && error.is_timeout() && !error.is_connect();
                let host = host.to_string();
                return Err(match was_silent {
                    true => Fail::Silent(Error::Offline { host }),
                    false => Fail::Again(Error::Offline { host }),
                });
            }
        };
        turn.heard(1);
        let status = response.status().as_u16();
        self.counts(&url, status);
        let refused = || Error::Refused {
            url: shown(response.url().as_str()),
            status,
        };
        if matches!(status, 200 | 206) || status == NO_SUCH_PART && asked_for_part {
            return Ok(Said::Answer(Answer {
                response,
                turn,
                host,
            }));
        }
        match status {
            301 | 302 | 303 | 307 | 308 if is_followed && !matches!(wants, Wants::Answer(_)) => {
                turn.went_well();
                let next = response.headers().get(LOCATION);
                let next = next.and_then(|next| url.join(next.to_str().ok()?).ok());
                let next = next.filter(is_safe).ok_or_else(refused)?;
                Ok(Said::Elsewhere(next))
            }
            401 | 403 if let Some(keyed) = keyed => {
                if !is_file {
                    keyed.is_refused.store(true, Relaxed);
                    let site = Site::CurseForge;
                    return Err(Error::KeyRefused { site }.into());
                }
                // It may also keep a single file to itself.
                if status == 401 {
                    keyed.has_no_files.store(true, Relaxed);
                }
                Err(refused().into())
            }
            429 | 503 => {
                let asked = retry_after(response.headers());
                let pause = asked.unwrap_or(PAUSE).min(LONGEST_PAUSE);
                turn.slow_down(pause);
                let until = Instant::now() + pause;
                let error = match asked {
                    _ if keyed.is_some() && status == 429 => Error::TooOften {
                        site: Site::CurseForge,
                    },
                    Some(retry_after) => {
                        let host = host.to_string();
                        Error::Busy { host, retry_after }
                    }
                    None => refused(),
                };
                Err(match asked.is_some_and(|asked| asked > LONGEST_PAUSE) {
                    true => Fail::Never(error),
                    false => Fail::Paused(error, until),
                })
            }
            408 | 425 | 500..=599 => Err(Fail::Again(refused())),
            _ => Err(Fail::Never(refused())),
        }
    }

    fn counts(&self, url: &Url, status: u16) {
        let host = url.host_str().unwrap_or_default();
        let host = match url.port() {
            Some(port) => format!("{host}:{port}"),
            None => host.to_owned(),
        };
        let asked = self.0.asked.lock();
        let mut asked = asked.unwrap_or_else(PoisonError::into_inner);
        *asked.entry((host, status)).or_default() += 1;
    }

    /// For what only the site that is asked may see. It follows no redirects.
    pub(crate) fn direct(&self) -> Result<&Client, Error> {
        let Inner { agent, direct, .. } = &*self.0;
        if direct.get().is_none() {
            // Another thread may be faster, and then its one is taken.
            let _ = direct.set(client(agent, redirect::Policy::none(), PATIENT)?);
        }
        Ok(direct.wait())
    }

    fn patient(&self) -> Result<&Client, Error> {
        let Inner { agent, patient, .. } = &*self.0;
        if patient.get().is_none() {
            let _ = patient.set(client(agent, safe(), MORE_PATIENT)?);
        }
        Ok(patient.wait())
    }

    fn host(&self, url: &Url) -> Arc<Host> {
        let name = url.origin().ascii_serialization();
        self.hosts().entry(name).or_insert_with(Host::new).clone()
    }

    fn hosts(&self) -> MutexGuard<'_, HashMap<String, Arc<Host>>> {
        self.0.hosts.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A site's answer, and the leave to have it.
struct Answer {
    response: Response,
    turn: Turn,
    host: Arc<str>,
}

impl Answer {
    async fn piece(&mut self) -> Result<Option<impl std::ops::Deref<Target = [u8]> + use<>>, Fail> {
        let piece = self.response.chunk().await;
        let piece = piece.map_err(|_| Fail::Again(self.broken()))?;
        self.turn
            .heard(piece.as_ref().map_or(0, |piece| piece.len()));
        Ok(piece)
    }

    fn broken(&self) -> Error {
        Error::Offline {
            host: self.host.to_string(),
        }
    }

    /// What is kept is as long as the file or longer, and still not the file.
    fn has_no_such_part(&self) -> bool {
        self.response.status().as_u16() == NO_SUCH_PART
    }

    /// Whether it is the rest of a file from byte `from` on. A site that
    /// cannot do that sends the whole file.
    fn starts_at(&self, from: u64) -> bool {
        self.response.status().as_u16() == 206
            && self
                .response
                .headers()
                .get(CONTENT_RANGE)
                .and_then(|range| range.to_str().ok())
                .and_then(|range| range.strip_prefix("bytes ")?.split_once('-'))
                .is_some_and(|(start, _)| start.parse() == Ok(from))
    }
}

impl<'f> Source<'f> {
    fn from(self, from: u64) -> Question<'f> {
        Question {
            url: self.url,
            wants: Wants::File(from),
        }
    }

    /// More came than the file has: whatever it is, it is another one.
    fn is_over(&self, came: u64) -> bool {
        self.size.is_some_and(|size| came > size)
    }
}

struct Tries {
    most: u32,
    failed: u32,
    wrong: bool,
}

impl Tries {
    fn new(most: u32) -> Self {
        Self {
            most,
            failed: 0,
            wrong: false,
        }
    }

    /// Waits before the next try, or says that there is none.
    async fn after(&mut self, fail: Fail) -> Result<(), Error> {
        let (error, pause) = match fail {
            Fail::Never(error) => return Err(error),
            Fail::Again(error) => (error, true),
            Fail::Paused(error, _) => (error, false),
            // Each of these takes minutes, so the second is the last.
            Fail::Silent(error) => {
                self.failed += self.most / 2;
                (error, false)
            }
        };
        self.failed += 1;
        if self.failed >= self.most {
            return Err(error);
        }
        if pause {
            let beats = 1 << (self.failed - 1).min(LONGEST_BEATS.ilog2());
            tokio::time::sleep(BEAT * beats).await;
        }
        Ok(())
    }

    /// Once may be a broken transfer or what an older file left.
    fn wrong(&mut self, url: &str) -> Result<(), Error> {
        if self.wrong {
            return Err(Error::WrongFile { url: shown(url) });
        }
        self.wrong = true;
        Ok(())
    }
}

/// Splits off what is there already. The largest come first, so that the end
/// is not one long file.
fn missing(mut files: Vec<Fetch>, cancel: &CancellationToken) -> (Vec<Arc<Fetch>>, Fetched) {
    let mut places = HashSet::with_capacity(files.len());
    files.retain(|file| places.insert(file.path.clone()));
    let is_here =
        |file: &Fetch| !cancel.is_cancelled() && is_right(&file.path, file.size, &file.checksums);
    let right: Vec<bool> = up_front(|| files.par_iter().map(is_here).collect());
    let mut done = Fetched::default();
    let mut missing = Vec::new();
    for (file, right) in files.into_iter().zip(right) {
        if right {
            done.reused += 1;
            done.reused_bytes += file.size.unwrap_or(0);
        } else {
            missing.push(Arc::new(file));
        }
    }
    missing.sort_by_key(|file| Reverse(file.size.unwrap_or(u64::MAX)));
    (missing, done)
}

fn room(missing: &[Arc<Fetch>], free: fn(&Path) -> io::Result<u64>) -> Result<(), Error> {
    let Some(folder) = missing
        .first()
        .and_then(|file| file.path.ancestors().skip(1).find(|folder| folder.is_dir()))
    else {
        return Ok(());
    };
    // A drive that cannot say goes on and fails when it is full.
    let Ok(free) = free(folder) else {
        return Ok(());
    };
    let need = missing.iter().map(|file| file.room()).sum::<u64>() + SPARE;
    if need > free {
        return Err(Error::DiskFull {
            folder: folder.to_owned(),
            need: Some(need),
            free,
        });
    }
    Ok(())
}

/// HTTPS, or a server on this computer, which is how tests stand in for one.
fn is_safe(url: &Url) -> bool {
    let here = || {
        url.host_str().is_some_and(|host| {
            host.trim_matches(['[', ']'])
                .parse::<IpAddr>()
                .is_ok_and(|ip| ip.is_loopback())
        })
    };
    (url.scheme() == "https" || url.scheme() == "http" && here())
        && url.username().is_empty()
        && url.password().is_none()
}

/// What [`Downloads`] knows a site by.
fn site_of(url: &str) -> Option<String> {
    Some(Url::parse(url).ok()?.origin().ascii_serialization())
}

/// The site in an address, to be shown to a person.
fn host_of(url: &str) -> &str {
    let site = url.split_once("://").map_or(url, |(_, rest)| rest);
    let site = site.split(['/', '?', '#']).next().unwrap_or(site);
    site.rsplit_once(':').map_or(site, |(host, _)| host)
}

/// An address for a message: what follows the `?` may be a key.
fn shown(url: &str) -> String {
    url.split(['?', '#']).next().unwrap_or_default().to_owned()
}

fn retry_after(headers: &HeaderMap) -> Option<Duration> {
    // Modrinth says when it begins to count anew.
    let asked = headers.get(RETRY_AFTER);
    let asked = asked.or_else(|| headers.get("x-ratelimit-reset"))?;
    let value = asked.to_str().ok()?.trim();
    value.parse().map(Duration::from_secs).ok().or_else(|| {
        httpdate::parse_http_date(value)
            .ok()?
            .duration_since(SystemTime::now())
            .ok()
    })
}

/// Threads for what somebody waits for: to see what has to come, and to open
/// a pack. Whatever else reads or copies thousands of files does so on
/// rayon's own, and those begin nothing new before all of that is done.
static FRONT: LazyLock<ThreadPool> = LazyLock::new(|| {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let pool = ThreadPoolBuilder::new()
        .num_threads(cores.div_ceil(2))
        .thread_name(|at| format!("moru-front-{at}"));
    pool.build().expect("the threads can start")
});

pub(crate) fn up_front<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    FRONT.install(work)
}

/// File work, off the threads the network runs on.
pub(crate) async fn worker<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    match tokio::task::spawn_blocking(work).await {
        Ok(done) => done,
        Err(error) => std::panic::resume_unwind(error.into_panic()),
    }
}

pub(crate) async fn unless_cancelled<T>(
    cancel: &CancellationToken,
    work: impl Future<Output = Result<T, Error>>,
) -> Result<T, Error> {
    tokio::select! {
        biased;
        () = cancel.cancelled() => Err(Error::Cancelled),
        result = work => result,
    }
}
