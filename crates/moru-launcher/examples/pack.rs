//! Brings packs in and to other versions without a window of our own:
//!
//! ```text
//! pack <folder> bring <site> <project> <version>     or a file
//! pack <folder> install <site> <project> <version>   as the app does it
//! pack <folder> preview <pack> <site> <project> <version>
//! pack <folder> change <pack> <site> <project> <version>
//! pack <folder> undo <pack>
//! pack <folder> go-on                    with everything that broke off
//! pack <folder> speech <pack> [<site> <project> <version> | offered]
//!     as it is, and as another version or with moru.gg's best translation
//! pack <folder> list
//! pack <folder> mods <pack>              what is in it, and what is newer
//! pack <folder> missing <pack>           adds what its mods need
//! pack <folder> update <pack> [mine]     its mods, or only the person's
//! pack <folder> export <pack> <file> [prism]
//! pack <folder> elsewhere [<folder of a launcher> …]
//! pack <folder> <link|copy> <name> [<folder of a launcher> …]
//! pack <folder> inside <site> <project> <version>
//! pack <folder> search <site> <words>
//! pack <folder> releases <site> <project>
//! pack <folder> ask <address of a server> …
//! pack <folder> asks <pack>              what it says is to be got by hand
//! pack <folder> kin <pack> <file>        whether a file is a version of it
//! pack <folder> beside <pack> <name> <site> <project> <version>
//! pack <folder> translations <pack> [<number> | none]    and chooses one
//! pack <folder> official <pack> <folder of the official launcher>
//! pack <folder> app <project> <file> [<folder of the CurseForge app>]
//!     says what the app has to open, waits until it is through, and links it
//! pack <folder> picture <pack> <file>    what it shows behind its title
//! pack <folder> javas [<program or folder>]
//! pack <folder> room                     what could be deleted
//! pack <folder> move <other folder>
//! ```

use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use moru_launcher::{
    CancellationToken, Config, Error, Format, Instance, Item, Kind, Languages, Launcher, Lines,
    Mangchi, Offered, Official, Origin, Pack, Purpose, Query, Release, Site, Sources, Speech,
    Stage, Wish, Worlds,
};

fn site(name: &str) -> Site {
    match name {
        "ftb" => Site::Ftb,
        "curseforge" => Site::CurseForge,
        _ => Site::Modrinth,
    }
}

#[tokio::main]
async fn main() -> Result<(), Error> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let [folder, verb, rest @ ..] = &words[..] else {
        eprintln!("pack <folder> <bring|preview|change|undo|list|search|releases> …");
        return Ok(());
    };
    let launcher = Launcher::new(Config {
        words: std::env::var("MORU_WORDS").ok(),
        scans: std::env::var_os("MORU_SCANS").map(Into::into),
        // `speech` counts what only the mod can show in packs that have it.
        mangchi: std::env::var_os("MORU_MANGCHI").map(|jar| Mangchi {
            jar: jar.into(),
            files: None,
            fonts: None,
        }),
        ..Config::new(folder, "moru-gg/moru-app/tests (moru.gg)")
    })?;
    let cancel = CancellationToken::new();
    let began = Instant::now();
    let last = Mutex::new(None);
    let tell = |stage: Stage| {
        let mut last = last.lock().unwrap();
        let is_new = last.is_none_or(|(at, kind): (Instant, _)| {
            kind != std::mem::discriminant(&stage) || at.elapsed() > Duration::from_secs(2)
        });
        if is_new {
            println!("[{:6.2}] {stage:?}", began.elapsed().as_secs_f64());
            *last = Some((Instant::now(), std::mem::discriminant(&stage)));
        }
    };
    let done = |what: &str| println!("[{:6.2}] {what}", began.elapsed().as_secs_f64());
    match (*verb, rest) {
        ("bring", which) => {
            let pack = open(&launcher, which, &tell, &cancel).await?;
            done(&format!(
                "{} {}: {:?}, {} mods, {} MB",
                pack.source.name,
                pack.source.version_name,
                pack.version,
                pack.mods(),
                pack.bytes() / 1_000_000
            ));
            let name = pack.source.name.clone();
            let instance = launcher
                .bring(&name, &pack, Some("ko_kr"), &tell, &cancel)
                .await?;
            done(&instance.id);
        }
        ("install", [of, project, version]) => {
            let releases = launcher.releases(site(of), project, &cancel).await?;
            let is_it = |release: &&Release| release.item.version.as_deref() == Some(*version);
            let release = releases.iter().find(is_it).expect("such a version");
            let begun = launcher.begin_release(project, release, Some("ko_kr"), None);
            let id = begun.await?.id;
            launcher.go_on(&id, &tell, &cancel).await?;
            done(&id);
        }
        ("preview", [id, which @ ..]) => {
            let pack = open(&launcher, which, &tell, &cancel).await?;
            done("opened");
            let preview = launcher.preview(id, &pack, &tell, &cancel).await?;
            println!("{preview:#?}");
            done("looked");
        }
        ("change", [id, which @ ..]) => {
            let pack = open(&launcher, which, &tell, &cancel).await?;
            done("opened");
            let worlds = Worlds::AsTheyAre;
            launcher.change(id, &pack, worlds, &tell, &cancel).await?;
            done("changed");
        }
        ("speech", [id, which @ ..]) => {
            let languages = Languages {
                from: "en_us".to_owned(),
                to: "ko_kr".to_owned(),
            };
            let mut sources = Sources::default();
            let say = |what: &str, speech: &Speech| {
                let lines = |lines: Lines| {
                    let (there, all) = (lines.there(), lines.all);
                    format!("{there} of {all}, {} left", lines.left())
                };
                let all = speech.all();
                done(&format!("{what}: {:?}%, {}", all.percent(), lines(all)));
                println!(
                    "    own {}, moru.gg {}, here {}, resource packs {}; {} pictures",
                    all.own, all.site, all.here, all.packs, speech.pictures
                );
                for purpose in Purpose::ALL {
                    let of = speech.speakers.iter();
                    let of = of.filter_map(|speaker| speaker.lines.get(&purpose).copied());
                    println!("    {purpose:?}: {}", lines(of.sum()));
                }
                let mut most: Vec<_> = speech.speakers.iter().collect();
                most.sort_by_key(|speaker| std::cmp::Reverse(speaker.all().left()));
                for speaker in most.iter().take(12) {
                    println!("    {:?}: {}", speaker.whose, lines(speaker.all()));
                }
                println!("    stays: {:?}", speech.stays);
            };
            if let [] | ["offered"] = which {
                let instance = launcher.instance(id).await?;
                if !which.is_empty() {
                    let all = launcher.translations(&instance, &languages, &cancel);
                    let best = all.await?.into_iter().next();
                    done(&format!("{best:?}"));
                    sources.offer = best.map(Offered::Listed);
                }
                let count = launcher.speech(&instance, &languages, &sources, &cancel);
                let speech = count.await?;
                say("now", &speech);
                let (all, free) = (speech.all().all, speech.all().free);
                let with = moru_launcher::percent(speech.all().there() + free, all);
                println!("    moru.gg has {free} more: {with:?}%");
                return Ok(());
            }
            let pack = open(&launcher, which, &tell, &cancel).await?;
            done("opened");
            let voices = launcher.voices(id, &pack, &languages, &sources, &cancel);
            let voices = voices.await?;
            say("now", &voices.now);
            say("then", &voices.then);
            done(&format!(
                "{} new lines without a translation",
                voices.new_lines
            ));
        }
        ("ask", addresses) => {
            for address in addresses {
                done(&format!(
                    "{address}: {:?}",
                    launcher.ask_server(address, &cancel).await
                ));
            }
        }
        ("go-on", []) => {
            for instance in launcher.instances().await?.all {
                let id = &instance.id;
                if launcher.coming(id).await?.is_none() {
                    continue;
                }
                let left = launcher.so_far(id, &cancel).await?;
                let left = left.map(|far| far.left());
                done(&format!("{id}: {left:?} bytes left"));
                launcher.go_on(id, &tell, &cancel).await?;
                done(&format!("{id} is whole"));
            }
        }
        ("undo", [id]) => {
            let worlds = Worlds::AsTheyAre;
            launcher.undo_change(id, worlds, &tell, &cancel).await?;
            done("undone");
        }
        ("mods" | "missing" | "update" | "export", [id, more @ ..]) => {
            let instance = launcher.instance(id).await?;
            contents(&launcher, &instance, verb, more, &tell, &cancel).await?;
            done(verb);
        }
        ("asks", [id]) => {
            let instance = launcher.instance(id).await?;
            let asks = launcher.asks(&instance).await?;
            done(&format!("{asks:#?}"));
        }
        ("kin", [id, file]) => {
            let instance = launcher.instance(id).await?;
            let mut pack = open(&launcher, &[file], &tell, &cancel).await?;
            let kin = launcher.kin(&instance, &mut pack, &cancel).await?;
            done(&format!("{kin:?}: {:?}", pack.source));
        }
        ("beside", [id, name, which @ ..]) => {
            let pack = open(&launcher, which, &tell, &cancel).await?;
            let beside = launcher.begin_beside(id, name, &pack, &tell, &cancel);
            let beside = beside.await?;
            done(&format!("{} is laid out", beside.id));
            launcher.go_on(&beside.id, &tell, &cancel).await?;
            done("done");
        }
        ("translations", [id, which @ ..]) => {
            let languages = Languages {
                from: "en_us".to_owned(),
                to: "ko_kr".to_owned(),
            };
            let instance = launcher.instance(id).await?;
            let all = launcher
                .translations(&instance, &languages, &cancel)
                .await?;
            done(&format!("{} translations", all.len()));
            for one in &all {
                println!("{one:?}");
            }
            if let [number] = which {
                let choice = number
                    .parse()
                    .ok()
                    .and_then(|number: usize| all.get(number));
                let instance = launcher.choose(&instance, choice, None, &cancel).await?;
                done(&format!(
                    "{:?} {:?}",
                    instance.choice, instance.translations
                ));
            }
        }
        ("app", [project, file, also @ ..]) => {
            let item = Item {
                site: Site::CurseForge,
                project: (*project).to_owned(),
                version: Some((*file).to_owned()),
            };
            println!("{}", item.app_link().expect("two numbers"));
            let also: Vec<_> = also.iter().map(Into::into).collect();
            let last = Mutex::new((0, 0));
            let tell = |count, of| {
                if std::mem::replace(&mut *last.lock().unwrap(), (count, of)) != (count, of) {
                    println!("[{:6.2}] {count} of {of}", began.elapsed().as_secs_f64());
                }
            };
            let theirs = launcher.wait_for_app(&item, &also, &tell, &cancel).await?;
            done(&format!("{} {:?}", theirs.name, theirs.version));
            let instance = launcher.link(&theirs).await?;
            done(&format!("linked as {}: {:?}", instance.id, instance.source));
        }
        ("picture", [id, file]) => {
            let instance = launcher.instance(id).await?;
            let picture = launcher.menu_picture(&instance).await;
            let size = picture.as_ref().map(Vec::len);
            if let Some(picture) = picture {
                std::fs::write(file, picture).expect("the file can be written");
            }
            done(&format!("{size:?} bytes"));
        }
        ("javas", which) => {
            let found = match which {
                [path, ..] => vec![launcher.java_at(Path::new(path)).await?],
                [] => launcher.javas().await,
            };
            for java in &found {
                println!("{java:?}");
            }
            done(&format!("{} found", found.len()));
        }
        ("room", []) => done(&format!("{:?}", launcher.to_free().await?)),
        ("move", [to]) => {
            let there = launcher.move_to(Path::new(to), &tell, &cancel).await?;
            done(&format!("now in {}", there.root().display()));
        }
        ("official", [id, folder]) => {
            let official = Official::at(folder).expect("no list of packs there");
            let handed = launcher.hand_over(id, &official, &tell, &cancel).await?;
            if let Some(why) = handed {
                done(&format!("without Mangchi: {why}"));
            }
            done("handed over");
        }
        ("elsewhere" | "link" | "copy", which) => {
            let (name, roots) = match (*verb, which) {
                ("elsewhere", roots) => (None, roots),
                (_, [name, roots @ ..]) => (Some(*name), roots),
                _ => panic!("which pack?"),
            };
            let roots: Vec<_> = roots.iter().map(Into::into).collect();
            let found = launcher.elsewhere(&roots).await?;
            for pack in &found.packs {
                let weight = launcher.weigh(pack).await;
                println!(
                    "{} {:?} {:?} {weight:?}",
                    pack.name, pack.place, pack.version
                );
                if name != Some(pack.name.as_str()) {
                    continue;
                }
                let instance = if *verb == "link" {
                    launcher.link(pack).await?
                } else {
                    launcher.copy(pack, &tell, &cancel).await?
                };
                done(&instance.id);
            }
            for error in found.broken {
                println!("{error}");
            }
            done("looked");
        }
        ("inside", [of, project, version]) => {
            let item = Item {
                site: site(of),
                project: (*project).to_owned(),
                version: Some((*version).to_owned()),
            };
            let inside = launcher.look_into(&item, &cancel).await?;
            done(&format!(
                "{:?}: {} mods, {} files, {} MB, {} MB to download",
                inside.version,
                inside.mods,
                inside.files,
                inside.bytes / 1_000_000,
                inside.lots.bytes() / 1_000_000
            ));
            if let Some(version) = &inside.version {
                let languages = ["ko_kr".to_owned()];
                let besides = launcher.besides(version, &languages, &cancel);
                done(&format!("{:?}", besides.await?));
            }
        }
        ("search", [of, words @ ..]) => {
            let query = Query {
                words: words.join(" "),
                limit: 20,
                ..Query::default()
            };
            let found = launcher.search(site(of), &query, &cancel).await?;
            done(&format!("{} in all", found.total));
            let newest = launcher.newest(&found.projects, &cancel).await?;
            for project in &found.projects {
                let newest = newest.get(&project.id).map(|release| &release.name);
                println!(
                    "{} {} {newest:?}: {}",
                    project.id, project.name, project.about
                );
            }
            done("and their newest versions");
        }
        ("releases", [of, project]) => {
            for release in launcher.releases(site(of), project, &cancel).await? {
                println!(
                    "{} {} {:?} {:?}",
                    release.item.version.unwrap_or_default(),
                    release.name,
                    release.channel,
                    release.games
                );
            }
        }
        _ => {
            for instance in launcher.instances().await?.all {
                println!("{} {:?}", instance.id, instance.source);
            }
        }
    }
    Ok(())
}

async fn contents(
    launcher: &Launcher,
    instance: &Instance,
    verb: &str,
    more: &[&str],
    tell: &(dyn Fn(Stage) + Send + Sync),
    cancel: &CancellationToken,
) -> Result<(), Error> {
    if verb == "export" {
        let outline = launcher.outline(instance, cancel).await?;
        println!("{outline:#?}");
        let advised = outline.parts.iter().filter(|part| part.is_advised);
        let wish = Wish {
            format: match more {
                [_, "prism"] => Format::Prism,
                _ => Format::Modrinth,
            },
            name: instance.name.clone(),
            version: "1".to_owned(),
            parts: (advised
                .chain(&outline.homeless)
                .map(|part| part.path.clone()))
            .collect(),
            ..Wish::default()
        };
        let to = Path::new(more.first().expect("to which file?"));
        return launcher.export(instance, &wish, to, tell, cancel).await;
    }
    if verb == "missing" {
        for put in launcher.add_missing(instance, tell, cancel).await? {
            println!("{} {} at {}", put.name, put.version, put.path);
        }
        return Ok(());
    }
    let mut all = launcher.contents(instance, Kind::Mod).await?;
    launcher.look_up(instance, &mut all, cancel).await?;
    if verb == "update" {
        all.retain(|one| more != ["mine"] || one.origin != Origin::Pack);
        for put in launcher.update(instance, &all, tell, cancel).await? {
            let old = put.instead.map(|old| old.version);
            println!("{} {} for {old:?}", put.name, put.version);
        }
        return Ok(());
    }
    for one in &all {
        let newer = one.update.as_ref().map(|release| &release.name);
        println!(
            "{} {} on: {} {:?} newer: {newer:?} needed by {} {:?}",
            one.path,
            one.version,
            one.is_on,
            one.origin,
            one.needed_by.len(),
            one.problem
        );
    }
    Ok(())
}

async fn open(
    launcher: &Launcher,
    which: &[&str],
    tell: &(dyn Fn(Stage) + Send + Sync),
    cancel: &CancellationToken,
) -> Result<Pack, Error> {
    match which {
        [of, project, version] => {
            let item = Item {
                site: site(of),
                project: (*project).to_owned(),
                version: Some((*version).to_owned()),
            };
            launcher.open_release(&item, tell, cancel).await
        }
        [path, ..] => {
            let mut pack = launcher.open_file(Path::new(path), cancel).await?;
            launcher.recognize(&mut pack, cancel).await;
            Ok(pack)
        }
        [] => panic!("which pack?"),
    }
}
