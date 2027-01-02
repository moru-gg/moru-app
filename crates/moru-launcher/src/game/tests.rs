#[cfg(unix)]
use std::sync::{Mutex, atomic::AtomicU32};

use super::*;

#[cfg(unix)]
fn running(home: &Path, script: &str) -> Running {
    let said = home.join(LOG);
    let out = File::create(&said).unwrap();
    let mut command = tokio::process::Command::new("/bin/sh");
    command
        .args(["-c", script])
        .current_dir(home)
        .stdout(out)
        .kill_on_drop(true);
    let child = command.spawn().unwrap();
    let pid = child.id().unwrap();
    let note = Note {
        pid,
        born: Process::of(pid).unwrap().born,
        started: now(),
        memory_mb: 4096,
        log: said,
        after: None,
    };
    files::write_json(&home.join(RUNNING), &note).unwrap();
    let (home, game) = (home.to_owned(), home.to_owned());
    let control = note.control(None);
    Running {
        child: Some(child),
        ..Running::again("a".to_owned(), note, control, home, game)
    }
}

#[cfg(unix)]
async fn has_said(log: &Path, words: &str) {
    while !fs::read_to_string(log).unwrap().contains(words) {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[cfg(unix)]
async fn follow(running: Running) -> (Vec<Event>, End) {
    follow_aloud(running, |_| {}).await
}

/// Runs `script` as a game. It can wait for `heard-1` in its folder until the
/// first milestone was heard, for `heard-2` until the second one was, and so
/// on: how long that takes depends on how busy this computer is.
#[cfg(unix)]
async fn follow_script(home: &Path, script: &str) -> (Vec<Event>, End) {
    let heard = AtomicU32::new(0);
    let tell = |event: &Event| {
        if !matches!(event, Event::Line(_)) {
            let heard = heard.fetch_add(1, Relaxed) + 1;
            File::create(home.join(format!("heard-{heard}"))).unwrap();
        }
    };
    follow_aloud(running(home, script), tell).await
}

#[cfg(unix)]
async fn follow_aloud(running: Running, tell: impl Fn(&Event) + Sync) -> (Vec<Event>, End) {
    let events = Mutex::new(Vec::new());
    let hear = |event| {
        tell(&event);
        events.lock().unwrap().push(event);
    };
    let end = tokio::time::timeout(Duration::from_secs(20), running.follow(&hear)).await;
    let end = end.expect("the game ends in time").unwrap();
    (events.into_inner().unwrap(), end)
}

#[cfg(unix)]
#[tokio::test]
async fn a_game_is_followed_from_its_window_to_its_end() {
    let home = tempfile::tempdir().unwrap();
    let script = "echo '[10:00:00] [Render thread/INFO]: Backend library: LWJGL version 3.3.3'; \
                  until [ -e heard-1 ]; do sleep 0.02; done; sleep 0.3; \
                  echo '[10:00:01] [Render thread/INFO]: Sound engine started'; \
                  echo '[10:00:02] [Render thread/INFO]: Connecting to play.example.net, 25570'; \
                  printf '[10:00:03] [Render thread/INFO]: Stopping!'";
    let (events, end) = follow_script(home.path(), script).await;
    let milestones: Vec<_> = events
        .iter()
        .filter(|event| !matches!(event, Event::Line(_)))
        .collect();
    assert_eq!(milestones, [&Event::Window, &Event::Ready]);
    let run = fs::read_to_string(home.path().join("runs.jsonl")).unwrap();
    let run: Run = serde_json::from_str(&run).unwrap();
    // By the clock in its log, which may have come round between the two.
    let day = 24 * 60 * 60 * 1000;
    let after = (day + run.ready.unwrap() - run.window.unwrap()) % day;
    assert_eq!(after, 1000);
    let last = events.iter().rev().find_map(|event| match event {
        Event::Line(line) => Some(line.text.as_str()),
        _ => None,
    });
    assert_eq!(last, Some("Stopping!"));
    assert_eq!((end.how, end.code), (Ending::Closed, Some(0)));
    assert!(!home.path().join(RUNNING).exists());
    let runs = fs::read_to_string(home.path().join("runs.jsonl")).unwrap();
    assert!(runs.contains("play.example.net:25570"), "{runs}");
}

#[cfg(unix)]
#[tokio::test]
async fn a_game_that_loads_says_how_many_of_its_mods_are_ready() {
    let home = tempfile::tempdir().unwrap();
    let ready = |name: &str| {
        format!(
            "[26Dec2026 19:39:06.130] [main/DEBUG] [fml.AutomaticEventSubscriber/LOADING]: \
             Attempting to inject @EventBusSubscriber classes into the eventbus for {name}\n"
        )
    };
    // What the loader wrote the last time is still there.
    let debug = home.path().join(loading::DEBUG_LOG);
    files::write(&debug, (ready("old") + &ready("older")).as_bytes()).unwrap();
    let before = std::time::SystemTime::now() - Duration::from_secs(60);
    let file = File::options().write(true).open(&debug).unwrap();
    file.set_modified(before).unwrap();
    fs::write(home.path().join("new.log"), ready("create")).unwrap();
    files::write(&home.path().join("mods/create.jar"), b"").unwrap();
    let script = "echo '[10:00:00] [main/INFO]: Loading 3 mods:'; \
                  until [ -e heard-1 ]; do sleep 0.02; done; sleep 0.7; cat new.log > logs/debug.log; \
                  until [ -e heard-2 ]; do sleep 0.02; done; \
                  echo '[10:00:01] [Render thread/INFO]: Reloading ResourceManager: vanilla'";
    let (events, _) = follow_script(home.path(), script).await;
    let loading: Vec<_> = events
        .into_iter()
        .filter_map(|event| match event {
            Event::Loading(loading) => Some(loading),
            _ => None,
        })
        .collect();
    let at = |phase, ready| Loading {
        phase,
        mods: 1,
        ready,
    };
    assert_eq!(
        loading,
        [
            at(Phase::Mods, None),
            at(Phase::Mods, Some(1)),
            at(Phase::Resources, Some(1))
        ]
    );
}

#[cfg(unix)]
#[tokio::test]
async fn a_game_that_hangs_with_an_error_is_told_and_ended() {
    let home = tempfile::tempdir().unwrap();
    // It does not listen to being asked, as Java without memory does not.
    let script = "trap '' TERM; echo 'java.lang.OutOfMemoryError: Java heap space'; \
                  while true; do sleep 0.1; done";
    let running = running(home.path(), script);
    let process = running.control.process;
    let seen = Mutex::new(Vec::new());
    let hear = |event| seen.lock().unwrap().push(event);
    let gone = async {
        // The person closes it after hearing of it.
        while !seen
            .lock()
            .unwrap()
            .contains(&Event::Trouble(Trouble::Memory { had_mb: 4096 }))
        {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(process.is_alive());
        process.kill();
    };
    let limit = Duration::from_secs(20);
    let (end, ()) = tokio::time::timeout(
        limit,
        futures_util::future::join(running.follow(&hear), gone),
    )
    .await
    .unwrap();
    let end = end.unwrap();
    assert_eq!(end.how, Ending::Crashed(Trouble::Memory { had_mb: 4096 }));
}

#[cfg(unix)]
#[tokio::test]
async fn a_game_saves_for_as_long_as_it_needs_and_only_force_ends_it_before() {
    let home = tempfile::tempdir().unwrap();
    let slow = running(
        home.path(),
        "trap 'echo saves; sleep 1; echo saved; exit 0' TERM; echo up; while true; do sleep 0.05; done",
    );
    let (control, log) = (slow.control.clone(), slow.log.clone());
    has_said(&log, "up").await;
    assert!(control.ask_to_close().await);
    has_said(&log, "saves").await;
    assert!(control.is_alive().await);
    let (_, end) = follow(slow).await;
    assert_eq!((end.how, end.code), (Ending::Stopped, Some(0)));
    assert!(fs::read_to_string(&log).unwrap().ends_with("saved\n"));

    let deaf = running(
        home.path(),
        "trap '' TERM; echo up; while true; do sleep 0.05; done",
    );
    let control = deaf.control.clone();
    has_said(&deaf.log, "up").await;
    assert!(control.ask_to_close().await);
    let waits = tokio::time::timeout(Duration::from_millis(500), follow(deaf));
    assert!(waits.await.is_err());
}

#[cfg(unix)]
#[tokio::test]
async fn a_game_that_was_ended_by_force_is_not_one_that_crashed() {
    let home = tempfile::tempdir().unwrap();
    let deaf = running(
        home.path(),
        "trap '' TERM; echo up; while true; do sleep 0.05; done",
    );
    has_said(&deaf.log, "up").await;
    deaf.control.kill().await;
    let (_, end) = follow(deaf).await;
    assert_eq!((end.how, end.code), (Ending::Stopped, Some(128 + 9)));
}

#[cfg(unix)]
#[tokio::test]
async fn a_loader_that_goes_no_further_is_closed_and_a_game_that_hung_says_why() {
    let home = tempfile::tempdir().unwrap();
    // It waits for somebody to close the window with its reasons.
    let script = "echo '[10:00:00] [main/INFO]: Loading Minecraft 1.21.1 with Fabric Loader 0.20.1'; \
                  echo '[10:00:01] [main/INFO]: Fix: add [add:fabric-api 0.1 ([[*]])], remove [], replace []'; \
                  trap 'exit 1' TERM; while true; do sleep 0.05; done";
    let (events, end) = follow(running(home.path(), script)).await;
    let missing = Trouble::MissingMods(vec![MissingMod {
        id: "fabric-api".to_owned(),
        name: None,
        needed_by: Vec::new(),
        range: "[*]".to_owned(),
        has: None,
    }]);
    assert!(events.contains(&Event::Trouble(missing.clone())));
    assert_eq!(end.how, Ending::Crashed(missing));

    // One that hung is ended by somebody who wants to know why it did.
    let hung = running(
        home.path(),
        "trap '' TERM; echo 'java.lang.OutOfMemoryError: Java heap space'; while true; do sleep 0.05; done",
    );
    has_said(&hung.log, "OutOfMemoryError").await;
    hung.control.kill().await;
    let (_, end) = follow(hung).await;
    assert_eq!(end.how, Ending::Crashed(Trouble::Memory { had_mb: 4096 }));
}

#[test]
fn a_log_that_begins_anew_is_read_from_its_start() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("latest.log");
    let mut lines = Vec::new();
    let mut follower = Follower::new(path.clone(), 0);
    let mut read = |follower: &mut Follower| {
        follower.piece(&mut |line| lines.push(line.text)).unwrap();
    };
    read(&mut follower);
    fs::write(&path, "one\ntwo\n").unwrap();
    read(&mut follower);
    fs::write(&path, "three\n").unwrap();
    read(&mut follower);
    // The old one is still open here, and only has another name.
    fs::rename(&path, folder.path().join("1.log")).unwrap();
    read(&mut follower);
    fs::write(&path, "four\n").unwrap();
    read(&mut follower);
    assert_eq!(lines, ["one", "two", "three", "four"]);
}

#[cfg(unix)]
#[tokio::test]
async fn another_launchers_game_is_not_blamed_for_the_one_before() {
    let game = tempfile::tempdir().unwrap();
    let log = game.path().join("logs/latest.log");
    files::write(&log, b"java.lang.OutOfMemoryError: Java heap space\n").unwrap();
    let before = std::time::SystemTime::now() - Duration::from_secs(60);
    let file = File::options().write(true).open(&log).unwrap();
    file.set_modified(before).unwrap();
    // It is found before it has begun its own.
    let script = "sleep 0.5; mv logs/latest.log logs/1.log; \
                  echo '[10:00:00] [Render thread/INFO]: Stopping!' > logs/latest.log; sleep 0.3";
    let mut theirs = tokio::process::Command::new("/bin/sh")
        .args(["-c", script])
        .current_dir(game.path())
        .spawn()
        .unwrap();
    let process = Process::of(theirs.id().unwrap()).unwrap();
    let note = Note {
        pid: process.pid,
        born: process.born,
        started: process.born * 1000,
        memory_mb: 4096,
        log,
        after: None,
    };
    let (control, folder) = (note.control(None), game.path().to_owned());
    let running = Running::again("a".to_owned(), note, control, folder.clone(), folder);
    let ((_, end), _) = futures_util::future::join(follow(running), theirs.wait()).await;
    assert_eq!(end.how, Ending::Closed);
}

#[test]
fn a_game_is_loaded_once_its_sound_is_there_or_somebody_plays() {
    let is_ready = |text: &str| {
        let mut heard = Heard::new(4096, "/pack".into(), 0);
        let line = format!("[10:00:00] [Render thread/INFO]: {text}\n");
        Reader::default().read(line.as_bytes(), &mut |line| heard.line(line, &|_| {}));
        heard.is_ready()
    };
    for text in [
        "Sound engine started",
        "OpenAL initialized.",
        "Error starting SoundSystem. Turning off sounds & music",
        "Starting integrated minecraft server version 1.20.1",
        "Connecting to play.example.net, 25565",
    ] {
        assert!(is_ready(text), "{text}");
    }
    assert!(!is_ready("Reloading ResourceManager: vanilla"));
}

#[test]
fn what_never_reached_the_title_did_not_end_well() {
    let ending = |lines: &[&str], code| {
        let mut heard = Heard::new(4096, "/pack".into(), 0);
        for text in lines {
            let line = Line {
                at: None,
                level: None,
                thread: String::new(),
                logger: String::new(),
                text: (*text).to_owned(),
            };
            heard.line(line, &|_| {});
        }
        heard.ending(code, None, 4096)
    };
    let missing = "Mod ID: 'geckolib', Requested by: 'a', Expected range: '[4,)', Actual version: '[MISSING]'";
    // Its own error screen closes with 0.
    assert!(matches!(
        ending(&[missing], Some(0)),
        Ending::Crashed(Trouble::MissingMods(_))
    ));
    let wrong = "Skipping jar. File mods/a.jar is a Fabric mod and cannot be loaded";
    assert_eq!(
        ending(&[wrong, "Sound engine started"], Some(0)),
        Ending::Closed
    );
    assert_eq!(
        ending(&["Sound engine started"], Some(-1)),
        Ending::Crashed(Trouble::Unknown)
    );
    assert_eq!(ending(&["Stopping!"], None), Ending::Closed);
}

#[test]
fn a_server_is_remembered_by_its_address() {
    assert_eq!(
        server("Connecting to mc.example.net, 25565").as_deref(),
        Some("mc.example.net")
    );
    assert_eq!(
        server("Connecting to 10.0.0.1, 4000").as_deref(),
        Some("10.0.0.1:4000")
    );
    assert_eq!(server("Connecting to the realm service, please wait"), None);
}

/// A Java that says what it is, and otherwise writes down how it was started.
#[cfg(unix)]
const TOLD: &str = "#!/bin/sh
for word in \"$@\"; do
  case $word in
    -XX:+Unknown) echo \"Unrecognized VM option 'Unknown'\"; echo 'Error: Could not create the Java Virtual Machine.'; exit 1;;
    -version) echo '    java.version = 21.0.1' >&2; exit;;
  esac
done
printf '%s\\n' \"$@\" > words.txt
echo \"$GREETING\" >> order.txt
echo '[10:00:00] [Render thread/INFO]: Sound engine started'
";

#[cfg(unix)]
async fn pack_of(world: &crate::fake::game::World, change: impl FnOnce(&mut Instance)) -> Instance {
    let mut pack = Instance::new("Pack", &crate::Version::vanilla("1.21.1")).unwrap();
    change(&mut pack);
    world.launcher.save(&pack).await.unwrap();
    pack
}

#[cfg(unix)]
async fn play(world: &crate::fake::game::World, pack: &Instance) -> Result<Running, Error> {
    let play = Play {
        player: Player::for_tests("Moru"),
        door: Door::Title,
    };
    let cancel = CancellationToken::new();
    world.launcher.play(&pack.id, &play, &|_| {}, &cancel).await
}

#[cfg(unix)]
#[tokio::test]
async fn a_start_goes_by_what_is_usual_and_by_what_a_pack_has_of_its_own() {
    use crate::defaults::{Defaults, Window};
    use crate::fake::game::{open, world_with};
    let world = open(world_with(TOLD, |_, game| {
        let sized = serde_json::json!({
            "rules": [{"action": "allow", "features": {"has_custom_resolution": true}}],
            "value": ["--width", "${resolution_width}", "--height", "${resolution_height}"],
        });
        game["arguments"]["game"]
            .as_array_mut()
            .unwrap()
            .push(sized);
    }))
    .await;
    let usual = |change: fn(&mut Defaults)| {
        let mut defaults = Defaults {
            memory_mb: Some(2048),
            least_memory_mb: Some(512),
            java_args: vec!["-Dall=1".to_owned()],
            window: Window::Size {
                width: 1600,
                height: 900,
            },
            before: "echo \"to $INST_NAME\" > order.txt".to_owned(),
            after: "echo \"from $INST_ID\" >> order.txt".to_owned(),
            variables: [("GREETING".to_owned(), "hello".to_owned())].into(),
            ..Defaults::default()
        };
        change(&mut defaults);
        world.launcher.set_defaults(defaults);
    };
    usual(|_| {});
    let follows = pack_of(&world, |_| {}).await;
    let running = play(&world, &follows).await.unwrap();
    assert_eq!(running.memory_mb, 2048);
    let after = running.after.clone().unwrap();
    // Another moru that finds this game running does the same after it.
    let found = world.launcher.running(&follows).await.unwrap();
    assert!(found.is_none_or(|found| found.after.as_ref() == Some(&after)));
    follow(running).await;
    let cancel = CancellationToken::new();
    after.begin().unwrap().end(&cancel).await.unwrap();
    let game = world.launcher.game_folder(&follows);
    let read = |game: &Path, name: &str| fs::read_to_string(game.join(name)).unwrap();
    assert_eq!(
        read(&game, "order.txt"),
        format!("to Pack\nhello\nfrom {}\n", follows.id)
    );
    let words = read(&game, "words.txt");
    for word in [
        "-Xmx2048M",
        "-Xms512M",
        "-XX:-UsePerfData\n-Dall=1",
        "--width\n1600\n--height\n900",
    ] {
        assert!(words.contains(word), "{word} in {words}");
    }

    let own = pack_of(&world, |pack| {
        pack.memory_mb = Some(1024);
        pack.own_java_args = Some(vec!["-Dmine=1".to_owned()]);
        pack.window = Some(Window::Full);
        pack.before = Some(String::new());
        pack.after = Some(String::new());
    })
    .await;
    let running = play(&world, &own).await.unwrap();
    assert!(running.after.is_none());
    follow(running).await;
    let words = read(&world.launcher.game_folder(&own), "words.txt");
    for word in ["-Xmx1024M", "-Dmine=1", "--fullscreen"] {
        assert!(words.contains(word), "{word} in {words}");
    }
    for word in ["-Xms", "-Dall", "--width"] {
        assert!(!words.contains(word), "{word} in {words}");
    }
}

#[cfg(unix)]
#[tokio::test]
async fn what_cannot_start_is_said_and_not_started() {
    use crate::fake::game::{open, world_with};
    let world = open(world_with(TOLD, |_, _| {})).await;
    let more_than_all = pack_of(&world, |pack| pack.memory_mb = Some(u32::MAX)).await;
    let error = play(&world, &more_than_all).await.unwrap_err();
    assert_eq!(error.code(), "too-much-memory");
    // Nothing was got for it either.
    assert!(world.site.asked().is_empty());
    let trouble = error.trouble().unwrap();
    let remedy = world.launcher.remedy(&more_than_all, &trouble).await;
    assert!(matches!(remedy, Some(Remedy::Memory { .. })));

    let unknown = pack_of(&world, |pack| {
        pack.own_java_args = Some(vec!["-XX:+Unknown".to_owned()]);
    })
    .await;
    match play(&world, &unknown).await.unwrap_err() {
        Error::JavaRefused { said } => assert_eq!(said, "Unrecognized VM option 'Unknown'"),
        error => panic!("{error}"),
    }

    let old = world.folder.path().join("own/bin/java");
    files::write(&old, b"").unwrap();
    files::write(
        &world.folder.path().join("own/release"),
        b"JAVA_VERSION=\"17.0.1\"",
    )
    .unwrap();
    let too_old = pack_of(&world, |pack| pack.java = Some(old)).await;
    let error = play(&world, &too_old).await.unwrap_err();
    assert_eq!(
        error.trouble(),
        Some(Trouble::WrongJava { needs: Some(21) })
    );

    let failing = pack_of(&world, |pack| {
        pack.before = Some("echo no; exit 4".to_owned())
    })
    .await;
    match play(&world, &failing).await.unwrap_err() {
        Error::Errand {
            is_before: true,
            code: Some(4),
            said,
        } => assert_eq!(said, "no"),
        error => panic!("{error}"),
    }
    for pack in [&more_than_all, &unknown, &too_old, &failing] {
        assert!(!world.launcher.game_folder(pack).join("words.txt").exists());
    }
}

/// Prism 12 and MultiMC 5 have written their records themselves, Prism with a
/// Java it has got for the pack. Nobody has started one until then, whoever has
/// looked at the pack.
#[cfg(unix)]
#[tokio::test]
async fn a_pack_of_another_launcher_starts_with_the_java_that_it_has_there() {
    use crate::fake::game::{open, world_with};
    use std::os::unix::fs::PermissionsExt;
    let world = open(world_with(TOLD, |_, _| {})).await;
    let folder = world.folder.path().join("theirs");
    let (java, mark) = (folder.join("jdk 21/bin/java"), folder.join("started"));
    let script = format!("#!/bin/sh\necho >> '{}'\n{TOLD}", mark.display());
    files::write(&java, script.as_bytes()).unwrap();
    fs::set_permissions(&java, fs::Permissions::from_mode(0o755)).unwrap();

    let program = java.display();
    let parts = r#"{"components": [{"uid": "net.minecraft", "version": "1.21.1"}]}"#;
    let [prism, multimc] = [
        include_str!("../elsewhere/fixtures/prism.cfg"),
        include_str!("../elsewhere/fixtures/multimc.cfg"),
    ]
    .map(|cfg| {
        cfg.replace(
            "/p/prism/java/java-runtime-epsilon/bin/java",
            &program.to_string(),
        )
    });
    let ftb = format!(r#"{{"mcVersion": "1.21.1", "embeddedJre": false, "jrePath": "{program}"}}"#);
    let gdl = format!(
        r#"{{"game_configuration": {{"version": {{"release": "1.21.1"}}, "java_override": {{"Path": "{program}"}}}}}}"#
    );
    for (name, words) in [
        ("prism/instances/A/mmc-pack.json", parts),
        ("prism/instances/A/instance.cfg", &prism),
        ("prism/instances/A/.minecraft/options.txt", ""),
        ("multimc/multimc.cfg", ""),
        ("multimc/instances/A/mmc-pack.json", parts),
        ("multimc/instances/A/instance.cfg", &multimc),
        ("multimc/instances/A/.minecraft/options.txt", ""),
        ("ftb/instances/A/instance.json", &ftb),
        ("gdl/instances/A/instance.json", &gdl),
        ("gdl/instances/A/instance/options.txt", ""),
    ] {
        files::write(&folder.join(name), words.as_bytes()).unwrap();
    }
    let roots = ["prism", "multimc", "ftb", "gdl"].map(|root| folder.join(root));
    let found = world.launcher.look_for_theirs(roots.into(), Vec::new());
    let found = found.await.unwrap();
    assert_eq!(found.packs.len(), 4);
    let mut packs = Vec::new();
    for theirs in &found.packs {
        packs.push(world.launcher.link(theirs).await.unwrap());
    }
    assert!(!mark.exists());
    for pack in packs {
        let launcher = pack.place.as_ref().unwrap().launcher;
        assert_eq!(pack.java.as_ref(), Some(&java), "{launcher:?}");
        follow(play(&world, &pack).await.unwrap()).await;
        let game = world.launcher.game_folder(&pack);
        assert!(game.join("words.txt").is_file(), "{launcher:?}");
        fs::remove_file(&mark).expect("it was started");
    }
}

/// A Java that says who plays wherever games, loaders and Javas do, and then
/// ends in the middle of something.
#[cfg(unix)]
const TELLS: &str = "#!/bin/sh
for word in \"$@\"; do
  [ \"$word\" = -version ] && { echo '    java.version = 21.0.1' >&2; exit; }
  [ \"$last\" = --accessToken ] && token=$word
  last=$word
done
mkdir -p logs crash-reports
echo \"[10:00:00] [main/INFO]: args [--accessToken, $token, --clientId, a]\"
echo \"[10:00:00] [Render thread/DEBUG]: (Session ID is token:$token:0123)\" | tee logs/latest.log > logs/debug.log
cat logs/latest.log
echo '[10:00:00] [Render thread/INFO]: Backend library: LWJGL version 3.3.3'
until [ -e seen ]; do sleep 0.02; done
echo \"java_command: Main $*\" | tee hs_err_pid$$.log
echo \"{\\\"accessToken\\\":\\\"$token\\\"}\" > crash-reports/crash-client.txt
exit 134
";

#[cfg(unix)]
#[tokio::test]
async fn nobody_finds_out_afterwards_what_somebody_played_with() {
    it_is_told_to_nobody(TELLS).await;
}

/// Some packs silence their game, and nobody knows when it has a window.
#[cfg(unix)]
#[tokio::test]
async fn nobody_finds_out_from_a_game_without_a_window_either() {
    let lines = TELLS.lines().filter(|line| !line.contains("LWJGL"));
    it_is_told_to_nobody(&lines.collect::<Vec<_>>().join("\n")).await;
}

#[cfg(unix)]
async fn it_is_told_to_nobody(java: &str) {
    use crate::fake::{
        self,
        game::{open, world_with},
    };
    let world = open(world_with(java, |_, game| {
        let told = ["--accessToken", "${auth_access_token}"].map(Into::into);
        game["arguments"]["game"]
            .as_array_mut()
            .unwrap()
            .extend(told);
    }))
    .await;
    let pack = pack_of(&world, |_| {}).await;
    let game = world.launcher.game_folder(&pack);
    let token = fake::token("c2ln");
    let play = Play {
        player: Player {
            token: token.clone(),
            ..Player::for_tests("Moru")
        },
        door: Door::Title,
    };
    // The files that have it.
    let leaks = || {
        let mut grep = std::process::Command::new("grep");
        let found = grep.args(["-rlF", &token]).arg(world.folder.path());
        String::from_utf8(found.output().unwrap().stdout).unwrap()
    };
    let start = async || {
        let cancel = CancellationToken::new();
        let running = world.launcher.play(&pack.id, &play, &|_| {}, &cancel);
        running.await.unwrap()
    };

    let running = start().await;
    let mut shown = format!("{play:?} {running:?}");
    let log = running.log.clone();
    let look = async {
        let has_told = || fs::read_to_string(&log).unwrap().contains("Session ID");
        // Soon after that, though the game goes on.
        while !has_told() || !leaks().is_empty() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        fs::write(game.join("seen"), "").unwrap();
    };
    let ((events, end), ()) = futures_util::future::join(follow(running), look).await;
    assert!(end.report.is_some());
    assert_eq!(leaks(), "");
    shown += &format!("{events:?} {end:?} {}", last_lines(&log, 100).unwrap());
    assert!(shown.contains("--accessToken …"), "{shown}");
    assert!(!shown.contains(&token), "{shown}");

    // Nobody looked when this one ended.
    let process = start().await.control.process;
    while process.is_alive() {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(world.launcher.running(&pack).await.unwrap().is_none());
    assert_eq!(leaks(), "");
}
