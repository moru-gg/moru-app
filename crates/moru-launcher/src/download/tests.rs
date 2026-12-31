use std::fs;
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};

use super::*;
use crate::fake::{Reply, Request, Site};

const KEY: &str = "a secret";

/// Bytes that do not repeat, so that a piece in the wrong place shows.
fn bytes(size: usize) -> Vec<u8> {
    let mut state = 0x2545_f491u32;
    let next = |_| {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state as u8
    };
    (0..size).map(next).collect()
}

/// A folder to download into, and the means to.
struct Desk {
    downloads: Downloads,
    folder: tempfile::TempDir,
}

impl Desk {
    fn new() -> Self {
        Self {
            downloads: Downloads::new("moru test").unwrap(),
            folder: tempfile::tempdir().unwrap(),
        }
    }

    /// With what opens these sites.
    fn with_key(sites: &[&Site]) -> Self {
        let sites: Vec<&str> = sites.iter().map(|site| site.origin.as_str()).collect();
        let key = Some((&sites[..], KEY));
        Self {
            downloads: Downloads::with_key("moru test", key, Limits::default()).unwrap(),
            ..Self::new()
        }
    }

    async fn text(&self, url: &str) -> Result<Vec<u8>, Error> {
        self.downloads.text(url, &CancellationToken::new()).await
    }

    fn fetch(&self, url: String, name: &str, body: &[u8]) -> Fetch {
        Fetch::new(url, self.folder.path().join(name), Checksum::sha1_of(body))
            .size(body.len() as u64)
    }

    async fn get<'f>(&self, files: impl IntoIterator<Item = &'f Fetch>) -> Result<Fetched, Error> {
        let cancel = CancellationToken::new();
        let files = files.into_iter().cloned().collect();
        self.downloads.get(files, &|_| {}, &cancel).await
    }

    /// Every file in the folder.
    fn names(&self) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(self.folder.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

/// Answers with `reply`, which hears how many requests came before.
async fn site(reply: impl Fn(u32, &Request) -> Reply + Send + Sync + 'static) -> Site {
    let times = AtomicU32::new(0);
    Site::new(move |request| reply(times.fetch_add(1, SeqCst), request)).await
}

fn starts(site: &Site) -> Vec<Option<usize>> {
    site.asked().iter().map(Request::from).collect()
}

#[tokio::test]
async fn a_large_file_goes_on_from_where_it_broke_off() {
    let body = bytes(3_000_000);
    let served = body.clone();
    let site = site(move |times, request| {
        let reply = Reply::file(request, &served);
        match times {
            0 => reply.broken_after(1_000_000),
            1 => reply.broken_after(500_000),
            _ => reply,
        }
    })
    .await;
    let desk = Desk::new();
    let file = desk.fetch(site.url("/my%20client.jar?1"), "client.jar", &body);
    let here = desk.fetch(site.url("/here"), "here.jar", b"here");
    fs::write(&here.path, "here").unwrap();
    let told = Mutex::new(Vec::new());
    let watch = |progress| told.lock().unwrap().push(progress);
    let done = desk
        .downloads
        .get(vec![file.clone(), here], &watch, &CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(fs::read(&file.path).unwrap(), body);
    assert_eq!(starts(&site), [None, Some(1_000_000), Some(1_500_000)]);
    assert_eq!((done.bytes, done.again), (body.len() as u64, 2));
    assert_eq!(desk.names(), ["client.jar", "here.jar"]);
    let told = told.into_inner().unwrap();
    let whole = body.len() as u64;
    let at = |files, bytes, again| Progress {
        files,
        of_files: 1,
        bytes,
        of_bytes: whole,
        reused: 1,
        reused_bytes: 4,
        wire: bytes,
        through: files,
        again,
        ..Progress::default()
    };
    let again = Again {
        name: "my client.jar".into(),
        why: Why::Offline,
        times: 2,
    };
    assert_eq!(told.first(), Some(&at(0, 0, Vec::new())));
    let mut last = told.last().unwrap().clone();
    let arrived = last.arrived.drain(..).map(|one| (one.name, one.bytes));
    assert_eq!(
        arrived.collect::<Vec<_>>(),
        [("my client.jar".into(), whole)]
    );
    assert_eq!(last, at(1, whole, vec![again]));
}

#[tokio::test]
async fn what_has_to_come_twice_counts_once_and_says_why() {
    let body = bytes(900_000);
    let (right, mut wrong) = (body.clone(), body.clone());
    wrong[7] ^= 1;
    let site = site(move |times, request| match times {
        0 => Reply::file(request, &wrong),
        1 => Reply::file(request, &right).broken_after(300_000),
        _ => Reply::file(request, &right),
    })
    .await;
    let desk = Desk::new();
    let file = desk.fetch(site.url("/"), "0a1b", &body);
    let file = file.called("mods/a mod.jar");
    let told = Mutex::new(Vec::new());
    let watch = |progress| told.lock().unwrap().push(progress);
    let cancel = CancellationToken::new();
    let done = desk.downloads.get(vec![file], &watch, &cancel).await;
    assert_eq!(done.unwrap().bytes, 1_800_000);
    let told = told.into_inner().unwrap();
    assert!(told.is_sorted_by_key(|told| told.bytes));
    assert!(told.is_sorted_by_key(|told| told.wire));
    // As long as it is behind, that is said, and all of it is there but that.
    let behind: Vec<_> = told.iter().filter(|told| told.twice > 0).collect();
    assert!(behind.iter().all(|told| told.bytes == 900_000));
    assert!(behind.iter().any(|told| told.twice == 600_000));
    let last = told.last().unwrap();
    assert_eq!((last.bytes, last.twice, last.files), (900_000, 0, 1));
    let whys: Vec<_> = told
        .iter()
        .flat_map(|told| told.again.last())
        .map(|again| (&*again.name, again.why, again.times))
        .collect();
    assert_eq!(whys.first(), Some(&("a mod.jar", Why::Wrong, 1)));
    assert_eq!(whys.last(), Some(&("a mod.jar", Why::Offline, 2)));
}

#[tokio::test]
async fn files_under_way_are_named_with_where_they_come_from() {
    let bodies = [bytes(700_000), bytes(1_000_000), bytes(10)];
    let served = bodies.clone();
    let site = Site::new(move |request| match request.path.as_str() {
        "/busy.jar" => Reply::new(503, ""),
        "/large.jar" => Reply::file(request, &served[1]).stalled_after(400_000),
        _ => Reply::file(request, &served[0]).stalled_after(200_000),
    })
    .await;
    let desk = Desk::new();
    let files = vec![
        desk.fetch(site.url("/small.jar"), "a", &bodies[0]),
        desk.fetch(site.url("/large.jar"), "b", &bodies[1]),
    ];
    let told = Mutex::new(Progress::default());
    let cancel = CancellationToken::new();
    let watch = |progress: Progress| {
        if progress.wire == 600_000 {
            cancel.cancel();
        }
        *told.lock().unwrap() = progress;
    };
    let stopped = desk.downloads.get(files, &watch, &cancel).await;
    assert!(matches!(stopped, Err(Error::Cancelled)));
    let now = |name: &str, bytes, of_bytes| Arriving {
        name: name.into(),
        host: "127.0.0.1".into(),
        bytes,
        of_bytes,
        stuck: None,
    };
    assert_eq!(
        told.lock().unwrap().now,
        [
            now("large.jar", 400_000, 1_000_000),
            now("small.jar", 200_000, 700_000)
        ]
    );

    // One that does not come says why, once its site has said it.
    let busy = desk.fetch(site.url("/busy.jar"), "c", &bodies[2]);
    let told = Mutex::new(Progress::default());
    let cancel = CancellationToken::new();
    let watch = |progress: Progress| {
        if matches!(progress.waits, Some(Why::Busy(_))) {
            *told.lock().unwrap() = progress;
            cancel.cancel();
        }
    };
    let stopped = desk.downloads.get(vec![busy], &watch, &cancel).await;
    assert!(matches!(stopped, Err(Error::Cancelled)));
    let told = told.into_inner().unwrap();
    assert_eq!(
        (&*told.now[0].name, told.now[0].stuck),
        ("busy.jar", told.waits)
    );
}

#[tokio::test]
async fn only_what_a_site_has_to_send_is_waited_for() {
    let desk = Desk::new();
    let file = desk.fetch("http://127.0.0.1:9/".to_owned(), "a.jar", &[0; 10]);
    let file = Arc::new(file);
    let told = Mutex::new(Progress::default());
    let watch = |progress| *told.lock().unwrap() = progress;
    let meter = Meter::new(&watch, &[(file.clone(), 4)], (0, 0));
    let mut share = meter.begins(&file, 4);
    let after_a_while = async || {
        tokio::time::sleep(SILENCE).await;
        meter.look();
        told.lock().unwrap().waits
    };
    // What is here of it is read through first.
    assert_eq!(after_a_while().await, None);
    share.turns_to("maven.minecraftforge.net");
    share.is_asked_for();
    assert_eq!(after_a_while().await, Some(Why::Offline));
    let silent = || told.lock().unwrap().silent.clone();
    assert_eq!(silent().as_deref(), Some("maven.minecraftforge.net"));
    let until = Instant::now() + LONGEST_PAUSE;
    let refused = Error::Refused {
        url: String::new(),
        status: 503,
    };
    share.failed(&Fail::Paused(refused, until));
    assert_eq!(after_a_while().await, Some(Why::Busy(until)));
    assert_eq!(silent(), None);
    let host = String::new();
    share.failed(&Fail::Again(Error::Offline { host }));
    assert_eq!(after_a_while().await, Some(Why::Offline));
    assert_eq!(silent(), None);
    // It is not the network when somebody else has answered since.
    meter.begins(&file, 0).is_answered();
    assert_eq!(after_a_while().await, Some(Why::Offline));
    assert_eq!(silent().as_deref(), Some("maven.minecraftforge.net"));
    share.is_answered();
    share.came(6);
    assert_eq!(told.lock().unwrap().waits, None);
    // A large one takes its time to be unpacked and put down.
    share.is_here();
    assert_eq!(after_a_while().await, None);
    share.end();
    let told = told.lock().unwrap();
    assert_eq!((told.through, told.waits), (1, None));
}

#[tokio::test]
async fn a_site_that_says_no_and_then_nothing_is_only_slow() {
    let body = bytes(1_000);
    let firsts: [fn() -> Reply; 4] = [
        || Reply::new(404, ""),
        || Reply::new(522, ""),
        || Reply::new(503, "").header("retry-after", "0"),
        || Reply::ok([0u8; 1_000]),
    ];
    for first in firsts {
        let served = body.clone();
        let site = site(move |times, _| match times {
            0 => first(),
            _ => Reply::ok(served.clone()).after(SILENCE * 6),
        })
        .await;
        let desk = Desk::new();
        let file = desk.fetch(site.url("/a.jar"), "a.jar", &body).listed();
        let waited = Mutex::new(Vec::new());
        let watch = |told: Progress| {
            if told.waits.is_some() {
                waited.lock().unwrap().push((told.waits, told.silent));
            }
        };
        let cancel = CancellationToken::new();
        let get = desk.downloads.get(vec![file], &watch, &cancel);
        assert_eq!(get.await.unwrap().again, 1);
        let waited = waited.into_inner().unwrap();
        assert!(!waited.is_empty());
        for (why, silent) in waited {
            assert_eq!(why, Some(Why::Offline));
            assert_eq!(silent.as_deref(), Some("127.0.0.1"));
        }
    }
}

#[tokio::test]
async fn how_long_a_file_is_can_be_asked() {
    let site = Site::new(|request| match request.path.as_str() {
        "/there" => Reply::ok("a library"),
        _ => Reply::new(404, "gone"),
    })
    .await;
    let desk = Desk::new();
    let cancel = CancellationToken::new();
    let size = |url: String| {
        let (downloads, cancel) = (&desk.downloads, &cancel);
        async move { downloads.size(&url, cancel).await }
    };
    assert_eq!(size(site.url("/there")).await, Some(9));
    assert_eq!(size(site.url("/gone")).await, None);
    assert_eq!(size("http://127.0.0.1:9/".to_owned()).await, None);
}

#[tokio::test]
async fn a_network_that_goes_away_is_waited_for() {
    let body = bytes(2_000_000);
    let served = body.clone();
    let site = site(move |times, request| match times {
        0 => Reply::file(request, &served).broken_after(1_000_000),
        // Far longer than one file is asked for that cannot be had.
        1..30 => Reply::nothing(),
        _ => Reply::file(request, &served),
    })
    .await;
    let desk = Desk::new();
    let file = desk.fetch(site.url("/"), "client.jar", &body);
    let told = Mutex::new(Vec::new());
    let watch = |progress: Progress| told.lock().unwrap().push(progress);
    let cancel = CancellationToken::new();
    let done = desk.downloads.get(vec![file.clone()], &watch, &cancel);
    assert_eq!(done.await.unwrap().bytes, body.len() as u64);
    assert_eq!(fs::read(&file.path).unwrap(), body);
    let mut told = told.into_inner().unwrap();
    let half = |told: &Progress| (told.bytes, told.of_bytes) == (1_000_000, 2_000_000);
    assert!(told.iter().any(|told| told.waits.is_some() && half(told)));
    // Nothing that is here goes away or counts twice while it waits.
    assert!(told.is_sorted_by_key(|told| told.bytes));
    assert_eq!(told.pop().unwrap().waits, None);

    // Where there was none from the start it is said soon.
    let site = Site::new(|_| Reply::nothing()).await;
    let nobody = desk.get([&desk.fetch(site.url("/"), "a.jar", b"a")]).await;
    assert!(matches!(nobody, Err(Error::Offline { .. })));
    assert_eq!(site.asked().len() as u32, TRIES);
}

#[tokio::test]
async fn a_site_that_says_nothing_while_others_answer_is_not_the_network() {
    let bodies = [bytes(4_000), bytes(5_000)];
    let (body, late) = (bodies[0].clone(), bodies[1].clone());
    let others = Site::new(move |_| Reply::ok(body.clone())).await;
    let desk = Desk::new();

    // It is back after more tries than would do for the network.
    let slow = site(move |times, _| match times {
        ..=TRIES => Reply::nothing(),
        _ => Reply::ok(late.clone()),
    })
    .await;
    let file = desk.fetch(slow.url("/"), "late.jar", &bodies[1]);
    // The game's files come in one batch, and those of a pack in another.
    let another_batch = async {
        for at in 0..10_000 {
            let file = desk.fetch(others.url("/"), &at.to_string(), &bodies[0]);
            desk.get([&file]).await.unwrap();
        }
    };
    tokio::select! {
        () = another_batch => panic!("it should have been back long ago"),
        came = desk.get([&file]) => assert_eq!(came.unwrap().files, 1),
    }

    // One that never comes ends it by its name, also when all others are
    // through.
    let silent = Site::new(|_| Reply::nothing()).await;
    let desk = Desk::new();
    let files = [
        desk.fetch(others.url("/"), "there.jar", &bodies[0]),
        desk.fetch(silent.url("/never.jar"), "never.jar", &bodies[1]),
    ];
    match desk.get(&files).await {
        Err(Error::NoAnswer { file, .. }) => assert_eq!(file, "never.jar"),
        other => panic!("{other:?}"),
    }
    assert_eq!(silent.asked().len() as u32, TRIES * ALONE);
    assert_eq!(desk.names(), ["there.jar"]);
}

#[tokio::test]
async fn a_stopped_download_is_gone_on_with_the_next_time() {
    let body = bytes(2_000_000);
    let served = body.clone();
    let site = site(move |times, request| {
        let reply = Reply::file(request, &served);
        match times {
            0 => reply.stalled_after(1_200_000),
            _ => reply,
        }
    })
    .await;
    let desk = Desk::new();
    let file = desk.fetch(site.url("/"), "client.jar", &body);
    let part = part::beside(&file.path, false);
    let cancel = CancellationToken::new();
    let watch = |_| {};
    let download = desk.downloads.get(vec![file.clone()], &watch, &cancel);
    let person = async {
        while part.metadata().map_or(0, |part| part.len()) < 900_000 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        cancel.cancel();
    };
    let (stopped, ()) = tokio::join!(download, person);
    assert!(matches!(stopped, Err(Error::Cancelled)));
    assert_eq!(desk.names(), ["client.jar.part"]);

    let told = Mutex::new(Vec::new());
    let watch = |progress: Progress| told.lock().unwrap().push(progress.bytes);
    let again = CancellationToken::new();
    let done = desk.downloads.get(vec![file.clone()], &watch, &again);
    let done = done.await.unwrap();
    assert_eq!(fs::read(&file.path).unwrap(), body);
    let from = starts(&site)[1].unwrap();
    // It begins with what is here, and is through with all of it.
    let told = told.into_inner().unwrap();
    assert_eq!((told[0], told.last()), (from as u64, Some(&2_000_000)));
    assert!(from >= 900_000, "gone on with from {from}");
    assert_eq!((done.resumed, done.bytes), (1, (body.len() - from) as u64));
    assert_eq!(desk.names(), ["client.jar"]);
}

#[tokio::test]
async fn another_file_under_the_same_address_is_asked_for_twice_and_never_kept() {
    for size in [2_000, 900_000] {
        let promised = bytes(size);
        let mut other = promised.clone();
        other[size / 2] ^= 1;
        let (right, wrong) = (promised.clone(), other.clone());
        let mended = site(move |times, request| {
            Reply::file(request, if times == 0 { &wrong } else { &right })
        })
        .await;
        let desk = Desk::new();
        let file = desk.fetch(mended.url("/"), "a.jar", &promised);
        desk.get([&file]).await.unwrap();
        assert_eq!(fs::read(&file.path).unwrap(), promised);

        let changed = site(move |_, request| Reply::file(request, &other)).await;
        let desk = Desk::new();
        let file = desk.fetch(changed.url("/a.jar?key=secret"), "a.jar", &promised);
        match desk.get([&file]).await {
            Err(Error::WrongFile { url }) => assert_eq!(url, changed.url("/a.jar")),
            other => panic!("{other:?}"),
        }
        assert!(!file.path.exists());
        assert_eq!(changed.asked().len(), 2);
    }
}

#[tokio::test]
async fn what_an_older_file_left_is_thrown_away() {
    let body = bytes(1_500_000);
    let served = body.clone();
    let site = site(move |_, request| Reply::file(request, &served)).await;
    // As long as a piece of the file, as long as all of it, and longer.
    for left in [700_000, body.len(), body.len() + 1] {
        let desk = Desk::new();
        let file = desk.fetch(site.url("/"), "a.jar", &body);
        fs::write(part::beside(&file.path, false), vec![7; left]).unwrap();
        desk.get([&file]).await.unwrap();
        assert_eq!(fs::read(&file.path).unwrap(), body);
    }
}

#[tokio::test]
async fn a_busy_site_gets_the_pause_it_asks_for() {
    let body = bytes(4_000);
    let desk = Desk::new();
    for asks in ["retry-after", "x-ratelimit-reset"] {
        let served = body.clone();
        let site = site(move |times, _| match times {
            0 => Reply::new(429, "").header(asks, "1"),
            _ => Reply::ok(served.clone()),
        })
        .await;
        let files: Vec<_> = (0..20)
            .map(|at| desk.fetch(site.url("/"), &format!("{asks}-{at}.ogg"), &body))
            .collect();
        let began = std::time::Instant::now();
        let done = desk.get(&files).await.unwrap();
        assert!(began.elapsed() >= Duration::from_secs(1), "{asks}");
        assert_eq!((done.files, done.again), (20, 1));
    }

    let closed = Site::new(|_| Reply::new(429, "").header("retry-after", "3600")).await;
    let began = std::time::Instant::now();
    match desk.get([&desk.fetch(closed.url("/"), "a", &body)]).await {
        Err(Error::Busy { retry_after, .. }) => assert_eq!(retry_after.as_secs(), 3600),
        other => panic!("{other:?}"),
    }
    assert!(began.elapsed() < Duration::from_secs(1));
}

#[tokio::test]
async fn only_sites_that_think_for_long_are_waited_for_so_long() {
    let thinks = |_, _: &Request| Reply::ok("late").after(Duration::from_millis(600));
    let (slow, other) = (site(thinks).await, site(thinks).await);
    let mut desk = Desk::new();
    desk.downloads.is_patient_with(&[&slow.origin]);
    desk.downloads
        .hurry(Duration::from_millis(100), MORE_PATIENT);
    assert_eq!(desk.text(&slow.url("/")).await.unwrap(), b"late");
    assert!(desk.text(&other.url("/")).await.is_err());
    let asked = [&slow, &other].map(|site| site.asked().len());
    assert_eq!(asked, [1, DOCUMENT_TRIES as usize]);
}

#[tokio::test]
async fn a_slow_site_that_never_says_anything_is_asked_twice() {
    let silent = site(|_, _| Reply::ok("never").after(Duration::from_secs(60))).await;
    let mut desk = Desk::new();
    desk.downloads.is_patient_with(&[&silent.origin]);
    let patient = Duration::from_millis(50);
    desk.downloads.hurry(patient, patient * 2);
    assert!(desk.text(&silent.url("/")).await.is_err());
    assert_eq!(silent.asked().len(), 2);
    let file = desk.fetch(silent.url("/a.jar"), "a.jar", b"never");
    assert!(desk.get([&file]).await.is_err());
    assert_eq!(silent.asked().len(), 4);
}

#[tokio::test]
async fn what_its_own_list_names_is_there_even_if_the_site_says_no() {
    let body = bytes(1_000);
    let served = body.clone();
    let site = site(move |times, request| match (times, &*request.path) {
        (2, "/forge.jar") => Reply::ok(served.clone()),
        _ => Reply::new(404, ""),
    })
    .await;
    let desk = Desk::new();
    let listed = desk.fetch(site.url("/forge.jar"), "forge.jar", &body);
    let done = desk.get([&listed.listed()]).await.unwrap();
    assert_eq!((done.files, site.asked().len()), (1, 3));
    // In the end it is believed, and at once of what somebody else names.
    let gone = desk.fetch(site.url("/gone.jar"), "gone.jar", &body);
    for (gone, asked) in [(gone.clone().listed(), 1 + DOUBTS.len()), (gone, 1)] {
        site.asked().clear();
        assert!(desk.get([&gone]).await.unwrap_err().is_missing());
        assert_eq!(site.asked().len(), asked);
    }
}

#[tokio::test]
async fn a_full_disk_is_said_before_anything_is_asked_for() {
    let site = Site::new(|_| Reply::ok("")).await;
    let mut desk = Desk::new();
    let body = bytes(1_000_000);
    let file = desk.fetch(site.url("/"), "a.jar", &body);
    Arc::get_mut(&mut desk.downloads.0).unwrap().free = |_| Ok(SPARE + 999_999);
    match desk.get([&file]).await {
        Err(Error::DiskFull { need, free, .. }) => {
            assert_eq!((need, free), (Some(SPARE + 1_000_000), SPARE + 999_999));
        }
        other => panic!("{other:?}"),
    }
    assert!(site.asked().is_empty());

    let ran_full = Error::file(&file.path, io::ErrorKind::StorageFull.into());
    assert_eq!(ran_full.code(), "disk-full");
}

#[tokio::test]
async fn only_what_is_missing_or_damaged_is_asked_for() {
    let bodies = [bytes(3_000), bytes(4_000), bytes(5_000)];
    let served = bodies.clone();
    let site = Site::new(move |request| {
        let at: usize = request.path[1..].parse().unwrap();
        Reply::ok(served[at].clone())
    })
    .await;
    let desk = Desk::new();
    let files: Vec<_> = (0..3)
        .map(|at| desk.fetch(site.url(&format!("/{at}")), &at.to_string(), &bodies[at]))
        .collect();
    desk.get(&files).await.unwrap();
    let mut damaged = bodies[1].clone();
    damaged[7] ^= 1;
    fs::write(&files[1].path, damaged).unwrap();
    fs::remove_file(&files[2].path).unwrap();
    site.asked().clear();
    let done = desk.get(&files).await.unwrap();
    assert_eq!((done.reused, done.reused_bytes), (1, 3_000));
    assert_eq!((done.files, done.bytes), (2, 9_000));
    let mut asked: Vec<_> = site.asked().iter().map(|r| r.path.clone()).collect();
    asked.sort();
    assert_eq!(asked, ["/1", "/2"]);
}

#[tokio::test]
async fn another_address_has_what_the_first_does_not() {
    let site = Site::new(|request| match request.path.as_str() {
        "/there" => Reply::ok("a library"),
        _ => Reply::new(404, "gone"),
    })
    .await;
    let desk = Desk::new();
    let mut file = desk.fetch(site.url("/gone"), "a.jar", b"a library");
    match desk.get([&file]).await {
        Err(Error::Refused { url, status }) => {
            assert_eq!((url, status), (site.url("/gone"), 404));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(site.asked().len(), 1);
    file.urls.push(site.url("/there"));
    desk.get([&file]).await.unwrap();
}

#[tokio::test]
async fn a_key_stays_with_its_own_sites_and_a_part_is_asked_for_where_the_file_is() {
    let body = bytes(1_500_000);
    let served = body.clone();
    let cellar = site(move |times, request| match times {
        0 => Reply::file(request, &served).broken_after(1_000_000),
        _ => Reply::file(request, &served),
    })
    .await;
    // As CurseForge does: it knows no parts, and its files are elsewhere.
    let there = cellar.url("/files/1/2/a.jar");
    let door = Site::new(move |request| match request.path.as_str() {
        _ if request.from().is_some() => Reply::new(404, ""),
        "/said" => Reply::ok("an answer"),
        _ => Reply::new(302, "").header("location", there.clone()),
    })
    .await;
    let desk = Desk::with_key(&[&door]);
    let file = desk.fetch(door.url("/files/1/2/a.jar"), "a.jar", &body);
    let done = desk.get([&file]).await.unwrap();
    assert_eq!((done.files, done.again), (1, 1));
    assert_eq!(fs::read(&file.path).unwrap(), body);
    assert_eq!(desk.text(&door.url("/said")).await.unwrap(), b"an answer");

    let (door, cellar) = (door.asked(), cellar.asked());
    assert_eq!((door.len(), cellar.len()), (3, 2));
    assert!(
        door.iter()
            .all(|asked| asked.header("x-api-key") == Some(KEY))
    );
    assert!(
        cellar
            .iter()
            .all(|asked| asked.header("x-api-key").is_none())
    );
    assert!(cellar[1].from().is_some_and(|from| from > 500_000));
}

#[tokio::test]
async fn what_nobody_gives_does_not_stop_the_others_and_never_lies_there() {
    let body = bytes(2_000);
    let (right, wrong) = (body.clone(), bytes(2_001)[1..].to_vec());
    let site = Site::new(move |request| match request.path.as_str() {
        "/right" => Reply::ok(right.clone()),
        "/wrong" => Reply::ok(wrong.clone()),
        "/down" => Reply::new(502, ""),
        _ => Reply::new(404, ""),
    })
    .await;
    let desk = Desk::new();
    let fetch = |name: &str| {
        let url = site.url(&format!("/{name}"));
        desk.fetch(url, name, &body).called(name)
    };
    let mut nowhere = fetch("nowhere");
    nowhere.urls.clear();
    let files = vec![fetch("gone"), fetch("wrong"), nowhere, fetch("right")];
    let (cancel, last) = (CancellationToken::new(), Mutex::new(Progress::default()));
    let watch = |progress: Progress| *last.lock().unwrap() = progress;
    let get = |files| desk.downloads.get_most(files, &|_| true, &watch, &cancel);
    let (done, lacking) = get(files).await.unwrap();
    let mut names: Vec<_> = lacking.iter().map(|file| file.name()).collect();
    names.sort();
    assert_eq!(names, ["gone", "nowhere", "wrong"].map(Arc::from));
    assert_eq!((done.files, desk.names()), (1, vec!["right".to_owned()]));
    // What came of the wrong one counts for nothing.
    let last = last.lock().unwrap().clone();
    assert_eq!((last.files, last.bytes, last.now.len()), (1, 2_000, 0));
    // A site that is down hasn't said no.
    let down = get(vec![fetch("down")]).await;
    assert!(matches!(down, Err(Error::Refused { status: 502, .. })));
}

#[tokio::test]
async fn whoever_refuses_the_key_is_not_asked_again() {
    let site = || {
        Site::new(|request| match request.path.as_str() {
            "/own" => Reply::new(403, ""),
            "/files" => Reply::new(401, ""),
            _ => Reply::new(403, r#"{"message": "a secret is no key"}"#),
        })
    };
    let (api, files) = (site().await, site().await);
    let desk = Desk::with_key(&[&api, &files]);
    assert!(desk.downloads.has_key() && desk.downloads.has_files());
    for _ in 0..2 {
        let said = desk.text(&api.url("/mods?name=a")).await.unwrap_err();
        assert!(matches!(said, Error::KeyRefused { .. }));
        assert!(!format!("{said} {said:?}").contains(KEY));
    }
    assert_eq!(api.asked().len(), 1);
    assert!(desk.downloads.is_key_refused() && desk.downloads.has_files());

    // One file it may keep to itself, and still give the others.
    for (path, status, asked) in [("/own", 403, 1), ("/files", 401, 2), ("/files", 401, 2)] {
        let said = desk.get([&desk.fetch(files.url(path), "a", b"a")]).await;
        assert!(matches!(said, Err(Error::Refused { status: said, .. }) if said == status));
        assert_eq!(files.asked().len(), asked);
    }
    assert!(!desk.downloads.has_files());
}

#[tokio::test]
async fn too_many_questions_are_said_after_the_pauses_the_site_asks_for() {
    let site = site(|times, request| match (times, request.path.as_str()) {
        (0, _) => Reply::new(429, "").header("retry-after", "1"),
        (_, "/often") => Reply::new(429, "").header("retry-after", "0"),
        _ => Reply::ok("an answer"),
    })
    .await;
    let desk = Desk::with_key(&[&site]);
    let began = std::time::Instant::now();
    assert_eq!(desk.text(&site.url("/")).await.unwrap(), b"an answer");
    assert!(began.elapsed() >= Duration::from_secs(1));
    let said = desk.text(&site.url("/often")).await;
    assert!(matches!(said, Err(Error::TooOften { .. })));
    assert_eq!(site.asked().len(), 2 + DOCUMENT_TRIES as usize);
    // It is about the questions, not about the key.
    assert!(desk.downloads.has_key());
}

#[test]
fn a_file_is_known_by_the_sums_curseforge_has() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.jar");
    let own = format!("{:08x}", 3_042_456_682_u32);
    for sum in ["6ca93278c4f7e6ef9aa020b17c9f3eca", &own] {
        let sums = [Checksum::parse(sum).unwrap()];
        for (bytes, is_it) in [("moru!!!", true), ("moru!!?", false)] {
            fs::write(&path, bytes).unwrap();
            assert_eq!(is_right(&path, Some(7), &sums), is_it, "{sum}");
        }
    }
}

#[tokio::test]
async fn two_installs_download_a_large_file_once() {
    let body = bytes(2_000_000);
    let served = body.clone();
    let site = site(move |_, request| Reply::file(request, &served)).await;
    let desk = Desk::new();
    let file = [desk.fetch(site.url("/"), "a.jar", &body)];
    let (one, other) = tokio::join!(desk.get(&file), desk.get(&file));
    let (one, other) = (one.unwrap(), other.unwrap());
    assert_eq!(one.bytes + other.bytes, body.len() as u64);
    assert_eq!(site.asked().len(), 1);
    assert_eq!(desk.names(), ["a.jar"]);
}

fn lzma(raw: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let options = lzma_rust2::LzmaOptions::with_preset(1);
    let mut packer = lzma_rust2::LzmaWriter::new_use_header(Vec::new(), &options, None).unwrap();
    packer.write_all(raw).unwrap();
    packer.finish().unwrap()
}

#[tokio::test]
async fn a_packed_file_is_unpacked_and_checked() {
    for size in [3_000, 2_000_000] {
        let raw = bytes(size);
        let packed = lzma(&raw);
        let other = lzma(&bytes(size - 1));
        let served = [raw.clone(), packed.clone(), other.clone()];
        let site = Site::new(move |request| {
            Reply::file(
                request,
                match request.path.as_str() {
                    "/java.lzma" => &served[1],
                    "/other.lzma" => &served[2],
                    _ => &served[0],
                },
            )
        })
        .await;
        for (name, packed) in [("/java.lzma", &packed), ("/other.lzma", &other)] {
            let desk = Desk::new();
            let mut file = desk.fetch(site.url("/java"), "bin/java", &raw);
            file.executable = true;
            file.packed = Some(Packed {
                url: site.url(name),
                size: packed.len() as u64,
                checksum: Checksum::sha1_of(packed),
            });
            site.asked().clear();
            desk.get([&file]).await.unwrap();
            assert_eq!(fs::read(&file.path).unwrap(), raw);
            let asked: Vec<_> = site.asked().iter().map(|r| r.path.clone()).collect();
            // What is packed is another file: the plain one is still there.
            assert_eq!(asked.last().unwrap() == "/java", name == "/other.lzma");
            assert_eq!(
                fs::read_dir(desk.folder.path().join("bin"))
                    .unwrap()
                    .count(),
                1
            );
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = file.path.metadata().unwrap().permissions().mode();
                assert_eq!(mode & 0o111, 0o111);
            }
        }
    }
}

#[tokio::test]
async fn without_a_network_the_last_list_is_used() {
    let site = Site::new(|_| Reply::ok("[1]")).await;
    let desk = Desk::new();
    let kept = desk.folder.path().join("lists/versions.json");
    let cancel = CancellationToken::new();
    let ask = |url: String, fresh| {
        let (downloads, kept, cancel) = (&desk.downloads, &kept, &cancel);
        async move { downloads.document(&url, kept, fresh, cancel).await }
    };
    let now = Duration::ZERO;
    let nobody = "http://127.0.0.1:9/".to_owned();
    let first = ask(nobody.clone(), now).await;
    assert!(matches!(first, Err(Error::Offline { .. })));
    assert!(!ask(site.url("/"), now).await.unwrap().old);
    let kept = ask(nobody, now).await.unwrap();
    assert_eq!((kept.bytes.as_slice(), kept.old), (&b"[1]"[..], true));
    ask(site.url("/"), Duration::from_secs(600)).await.unwrap();
    assert_eq!(site.asked().len(), 1);
}

#[tokio::test]
async fn nothing_is_asked_for_without_encryption() {
    let desk = Desk::new();
    for url in [
        "http://example.com/a",
        "file:///etc/passwd",
        "https://a:b@c.d/e",
        "",
    ] {
        let failed = desk.get([&desk.fetch(url.into(), "a", b"a")]).await;
        assert!(matches!(failed, Err(Error::Unreadable { .. })), "{url}");
    }
}
