use std::io::Write;
use std::path::PathBuf;

use moru_core::textures::Rgba;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::*;
use crate::fake::game::{Shelf, World, open, put, sha1};
use crate::fake::zipped;
use crate::files;
use crate::instance::Source;
use crate::loader::LoaderVersion;
use crate::pack::{Piece, Pieces};
use crate::platform::Platform;
use crate::setup::Version;
use crate::sites::{Site, Sites};
use crate::{Config, LoaderKind, Mangchi};

fn packed(value: &Value) -> Vec<u8> {
    let mut out = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    out.write_all(value.to_string().as_bytes()).unwrap();
    out.finish().unwrap()
}

fn hash(text: &str) -> String {
    format!("{:016x}", moru_core::lock::hash(text.as_bytes()))
}

/// Puts a file of translations on the site, and says how the index names it.
fn words(shelf: &mut Shelf, value: &Value) -> Value {
    let bytes = packed(value);
    let name = Sha256::digest(&bytes);
    let name: String = name.iter().map(|byte| format!("{byte:02x}")).collect();
    let size = bytes.len();
    shelf.insert(format!("/words/files/{name}.json.gz"), bytes);
    json!([name, size, [0]])
}

fn jar(id: &str, english: &Value, korean: &Value, noise: usize) -> Vec<u8> {
    let about = json!({"id": id, "version": "1"}).to_string();
    let mut noise = vec![0; noise];
    getrandom::fill(&mut noise).unwrap();
    zipped(&[
        ("fabric.mod.json", about.as_bytes()),
        ("a/Large.class", &noise),
        (
            &format!("assets/{id}/lang/en_us.json"),
            english.to_string().as_bytes(),
        ),
        (
            &format!("assets/{id}/lang/de_de.json"),
            english.to_string().as_bytes(),
        ),
        (
            &format!("assets/{id}/lang/ko_kr.json"),
            korean.to_string().as_bytes(),
        ),
    ])
}

fn languages() -> Languages {
    Languages {
        from: "en_us".to_owned(),
        to: "ko_kr".to_owned(),
    }
}

fn fabric() -> Version {
    Version {
        game: "1.20.1".to_owned(),
        loader: Some(LoaderVersion {
            kind: LoaderKind::Fabric,
            version: "0.16.10".to_owned(),
        }),
    }
}

/// A pack of one mod and some quests, and what moru.gg has for them.
async fn pack(mut shelf: Shelf) -> (World, Launcher, Instance) {
    let of_mod = words(
        &mut shelf,
        &json!({"lang": {
            "a.two": [["새 두 마리", hash("Two birds")]],
            "a.three": [["딴 돌", hash("Another stone")], ["돌 셋", hash("Three stones"), 1]],
            "a.five": [["다섯", hash("Something else")]],
            "a.six": [["여섯 바다"]],
        }}),
    );
    let of_pack = words(
        &mut shelf,
        &json!({
            "quests": {"quest.0A1B2C3D4E5F6071.title": [["첫걸음", hash("First steps")]]},
            "shown": {hash("Made by a script"): "스크립트"},
        }),
    );
    let other = words(
        &mut shelf,
        &json!({"shown": {hash("Second steps"): "아니다"}}),
    );
    let index = json!({"format": 1, "made": "2026-12-26T03:00:00Z", "files": {"a": of_mod}, "packs": [],
    "modpacks": [
        {"file": other, "marks": ["FFFFFFFFFFFFFFFF"], "mods": ["nobody", "has", "these", "a"]},
        {"file": of_pack, "marks": ["0A1B2C3D4E5F6071", "0000000000000000", "1111111111111111"],
            "mods": ["a"]},
    ]});
    shelf.insert(
        "/words/1.20.1/fabric/ko_kr.json.gz".to_owned(),
        packed(&index),
    );
    let world = open(shelf).await;
    let folder = world.folder.path();
    let mangchi = folder.join("mangchi-0.1.0.jar");
    files::write(
        &mangchi,
        &zipped(&[("fabric.mod.json", b"{\"id\": \"mangchi\"}")]),
    )
    .unwrap();
    let config = Config {
        mangchi: Some(Mangchi {
            jar: mangchi,
            files: None,
            fonts: None,
        }),
        ..Config::new(folder.join("moru"), "test")
    };
    let sites = Sites::at(&world.site.origin);
    let launcher = Launcher::with(config, Platform::here(), sites).unwrap();
    let mut instance = Instance::new("Pack", &fabric()).unwrap();
    instance.source = Some(Source {
        site: Site::File,
        project: None,
        version: None,
        name: "Pack".to_owned(),
        version_name: "1".to_owned(),
    });
    launcher.save(&instance).await.unwrap();
    (world, launcher, instance)
}

const FIRST: [(&str, &str); 7] = [
    ("a.one", "One fine day"),
    ("a.two", "Two birds"),
    ("a.three", "Three stones"),
    ("a.four", "Four winds"),
    ("a.five", "Five hills"),
    ("a.six", "Six lakes"),
    ("a.number", "%s"),
];

fn table(rows: &[(&str, &str)]) -> Value {
    rows.iter()
        .map(|(key, text)| ((*key).to_owned(), json!(text)))
        .collect()
}

fn lines(all: usize, own: usize, site: usize) -> Lines {
    Lines {
        all,
        own,
        site,
        ..Lines::default()
    }
}

async fn count(launcher: &Launcher, instance: &Instance, sources: &Sources) -> Speech {
    let cancel = CancellationToken::new();
    launcher
        .speech(instance, &languages(), sources, &cancel)
        .await
        .unwrap()
}

fn of(speech: &Speech, whose: &Whose) -> Lines {
    let mut speakers = speech.speakers.iter();
    let speaker = speakers.find(|speaker| speaker.whose == *whose);
    speaker.map(Speaker::all).unwrap_or_default()
}

const QUESTS: &str = r#"{ quests: [{ id: "0A1B2C3D4E5F6071", title: "First steps" }, { id: "0A1B2C3D4E5F6072", title: "Second steps" }] }"#;

fn put_first(game: &Path) -> Vec<u8> {
    let first = jar("a", &table(&FIRST), &json!({"a.one": "어느 맑은 날"}), 10);
    let silent = zipped(&[("fabric.mod.json", b"{\"id\": \"silent\"}")]);
    for (name, bytes) in [
        ("mods/a.jar", first.as_slice()),
        ("mods/silent.jar", &silent),
        (
            "config/ftbquests/quests/chapters/one.snbt",
            QUESTS.as_bytes(),
        ),
    ] {
        files::write(&game.join(name), bytes).unwrap();
    }
    first
}

/// The books of a modpack are in its game folder. A translation has their pages
/// under the mod that reads them.
#[tokio::test]
async fn a_book_of_the_pack_itself_is_known_again() {
    let (_world, launcher, mut instance) = pack(Shelf::new()).await;
    let game = launcher.game_folder(&instance);
    let page = |name: &str, text: &str| {
        json!({"name": name, "icon": "minecraft:stone", "category": "guide:a", "pages": [text]})
            .to_string()
    };
    let english = page("Lost pages", "Everything begins here.");
    let own = "patchouli_books/guide/en_us/entries/ACT1/first.json";
    files::write(&game.join(own), english.as_bytes()).unwrap();
    instance.wants_mangchi = Some(true);
    let speech = count(&launcher, &instance, &Sources::default()).await;
    assert_eq!(of(&speech, &Whose::Itself).left(), 2);

    let made = launcher.root().join("mine.json");
    let korean = page("잃어버린 쪽", "모든 것이 여기에서 시작해요.");
    let there = "patchouli_books/guide/ko_kr/entries/act1/first.json";
    let given = json!({"mods": {"patchouli": {"pages": {there: korean}}}});
    files::write(&made, given.to_string().as_bytes()).unwrap();
    instance.translations = vec![made];
    let speech = count(&launcher, &instance, &Sources::default()).await;
    let pages = of(&speech, &Whose::Itself);
    assert_eq!((pages.all, pages.left()), (2, 0));
}

/// Another mod adds to the lines of the first, with a comma too few. The game
/// doesn't read that file, and everything in the first one's stays.
#[tokio::test]
async fn a_broken_file_takes_nothing_from_a_whole_one() {
    let (_world, launcher, mut instance) = pack(Shelf::new()).await;
    let game = launcher.game_folder(&instance);
    let english = table(&[
        ("a.one", "One fine day"),
        ("a.seven", "Seven seas"),
        ("a.four", "Four winds"),
    ]);
    let first = jar("a", &english, &json!({"a.one": "어느 맑은 날"}), 10);
    let broken = "{\n\"a.one\": \"하루\"\n\"a.seven\": \"일곱 바다\"\n}";
    let second = zipped(&[
        ("fabric.mod.json", br#"{"id": "b", "version": "1"}"#),
        ("assets/a/lang/ko_kr.json", broken.as_bytes()),
    ]);
    files::write(&game.join("mods/a.jar"), &first).unwrap();
    files::write(&game.join("mods/b.jar"), &second).unwrap();
    let a = Whose::Mod("mods/a.jar".to_owned());
    let speech = count(&launcher, &instance, &Sources::default()).await;
    let there = of(&speech, &a);
    assert_eq!((there.all, there.own, there.free), (3, 1, 1));
    let korean = languages();
    let wording = launcher.wording(&instance.id, &korean, &a).await.unwrap();
    let read: Vec<_> = wording
        .iter()
        .map(|line| (line.translation.as_deref(), line.stands))
        .collect();
    assert_eq!(
        read,
        [
            (Some("어느 맑은 날"), Stands::In(By::Own)),
            (Some("일곱 바다"), Stands::Free),
            (None, Stands::Open),
        ]
    );

    // Mangchi reads it line by line.
    instance.wants_mangchi = Some(true);
    let there = of(&count(&launcher, &instance, &Sources::default()).await, &a);
    assert_eq!((there.own, there.free), (2, 0));
}

#[tokio::test]
async fn a_line_is_there_when_the_game_shows_it() {
    let (_world, launcher, mut instance) = pack(Shelf::new()).await;
    let game = launcher.game_folder(&instance);
    let first = put_first(&game);
    let a = Whose::Mod("mods/a.jar".to_owned());
    // Whatever moru.gg may have, nobody sees it in this pack.
    let speech = count(&launcher, &instance, &Sources::default()).await;
    assert_eq!(speech.speakers.len(), 2);
    assert_eq!(of(&speech, &a), lines(6, 1, 0));
    assert_eq!(of(&speech, &Whose::Itself), lines(2, 0, 0));
    assert_eq!(speech.all().percent(), Some(12));
    assert_eq!(speech.stays, BTreeMap::from([(Stays::Wordless, 1)]));
    assert!(!speech.knows_free);

    // Mangchi shows two by what they were and one without a word on that. One
    // is for another text.
    instance.wants_mangchi = Some(true);
    let speech = count(&launcher, &instance, &Sources::default()).await;
    assert_eq!(of(&speech, &a), lines(6, 1, 3));
    assert_eq!(of(&speech, &Whose::Itself), lines(2, 0, 1));

    // What he made himself comes on top, wherever the same is said.
    let made = launcher.root().join("mine.json");
    let given = json!({"shown": {hash("Second steps"): "두 걸음", hash("Two birds"): "두 새"}});
    files::write(&made, given.to_string().as_bytes()).unwrap();
    instance.translations = vec![made];
    let speech = count(&launcher, &instance, &Sources::default()).await;
    let quests = &speech.speakers[1].lines[&Purpose::Quests];
    assert_eq!((quests.here, quests.site, quests.left()), (1, 1, 0));

    // A translator can be told which of them are only there because of
    // Mangchi, whoever's words it shows for them.
    let korean = languages();
    let shown = launcher.shown(&instance.id, &korean).await.unwrap();
    let shown = shown.iter().flat_map(|of| {
        let lines = of.lines.iter();
        lines.map(|(_, source, words)| (of.file.as_str(), *source, words.as_deref().unwrap()))
    });
    let sum = |text: &str| moru_core::lock::hash(text.as_bytes());
    let line = |file, source, words| (file, sum(source), words);
    let (of_a, quests) = (
        "mods/a.jar!/assets/a/lang/en_us.json",
        "config/ftbquests/quests/chapters/one.snbt",
    );
    assert_eq!(
        shown.collect::<Vec<_>>(),
        [
            line(of_a, "Two birds", "새 두 마리"),
            line(of_a, "Three stones", "돌 셋"),
            line(of_a, "Six lakes", "여섯 바다"),
            line(quests, "First steps", "첫걸음"),
        ]
    );

    // Each line can be read beside its translation.
    let wording = launcher.wording(&instance.id, &korean, &a).await.unwrap();
    let read: Vec<_> = wording
        .iter()
        .map(|line| (line.key.as_str(), line.translation.as_deref(), line.stands))
        .collect();
    assert_eq!(
        read,
        [
            ("a.one", Some("어느 맑은 날"), Stands::In(By::Own)),
            ("a.two", Some("두 새"), Stands::In(By::Here)),
            ("a.three", Some("돌 셋"), Stands::In(By::Site)),
            ("a.four", None, Stands::Open),
            ("a.five", None, Stands::Open),
            ("a.six", Some("여섯 바다"), Stands::In(By::Site)),
        ]
    );
    let stayed = launcher
        .stayed(&instance.id, &languages(), Stays::Wordless)
        .await
        .unwrap();
    assert_eq!((stayed.len(), stayed[0].source.as_str()), (1, "%s"));
    let nobody = Whose::Mod("mods/silent.jar".to_owned());
    let wording = launcher.wording(&instance.id, &korean, &nobody).await;
    assert_eq!(wording.unwrap(), []);

    // The game's folder is only read.
    assert_eq!(files::all_in(&game).len(), 3);
    // It is counted once, until something of it changes.
    let home = launcher.home(&instance.id).unwrap();
    let counted = home.join("speech-en_us-ko_kr.json");
    let mut known: Value = files::read_json(&counted).unwrap();
    known["speech"]["pictures"] = json!(1000);
    files::write_json(&counted, &known).unwrap();
    let speech = count(&launcher, &instance, &Sources::default()).await;
    assert_eq!(speech.pictures, 1000);
    files::write(&game.join("mods/a.jar"), &first[..first.len() - 30]).unwrap();
    let speech = count(&launcher, &instance, &Sources::default()).await;
    assert_eq!((speech.pictures, speech.all().all), (0, 2));
}

#[tokio::test]
async fn what_was_put_in_is_told_from_what_the_mod_has_and_what_there_still_is() {
    let (_world, launcher, instance) = pack(Shelf::new()).await;
    let game = launcher.game_folder(&instance);
    put_first(&game);
    let korean = json!({"a.two": "새 두 마리", "a.three": "돌 셋"}).to_string();
    let about = br#"{"pack": {"pack_format": 15, "description": ""}}"#;
    let put = zipped(&[
        ("pack.mcmeta", about.as_slice()),
        ("assets/a/lang/ko_kr.json", korean.as_bytes()),
    ]);
    files::write(&game.join("resourcepacks/words.zip"), &put).unwrap();
    let on = b"resourcePacks:[\"vanilla\",\"file/words.zip\"]\n";
    files::write(&game.join("options.txt"), on).unwrap();
    let a = Whose::Mod("mods/a.jar".to_owned());
    let mut sources = Sources::default();
    let speech = count(&launcher, &instance, &sources).await;
    let found = of(&speech, &a);
    assert_eq!((found.own, found.packs, found.left()), (1, 2, 3));

    let words = "resourcepacks/words.zip".to_owned();
    sources.placed.insert(words, By::Site);
    let mut lock = Lock::new("en_us", "ko_kr");
    let entry = |text: &str| {
        let of = moru_core::lock::Origin::Model;
        moru_core::lock::LockEntry::new(text, "번역", of, None)
    };
    let of_mod = [
        ("a.four".to_owned(), entry("Four winds")),
        ("a.five".to_owned(), entry("Something else")),
    ];
    lock.insert_file("resourcepack/assets/a/lang/ko_kr.json", b"", of_mod);
    sources.offer = Some(Offered::Locked {
        lock: Arc::new(lock),
        sum: 1,
    });
    let speech = count(&launcher, &instance, &sources).await;
    let found = of(&speech, &a);
    assert_eq!((found.own, found.site, found.packs), (1, 2, 0));
    assert_eq!((found.left(), found.free), (3, 1));
    assert!(speech.knows_free);
}

/// Without Mangchi a translation is in the game as files. Its lock tells what is
/// answered, though it reads as if nobody had translated it.
#[tokio::test]
async fn an_answer_that_is_the_original_is_there_too() {
    const SAID: &str = r#"{ quests: [{ id: "0A1B2C3D4E5F6071", title: "2 in 1" }, { id: "0A1B2C3D4E5F6072", title: "Second steps" }] }"#;
    const PATH: &str = "config/ftbquests/quests/chapters/one.snbt";
    let (_world, launcher, instance) = pack(Shelf::new()).await;
    let game = launcher.game_folder(&instance);
    let english = table(&[
        ("a.name", "Silent Gear"),
        ("a.tip", "Hold it in your hand"),
        ("item.a.tongs.tooltip", "Hot!"),
        ("item.a.tongs", "§6Iron Tongs"),
    ]);
    let first = jar("a", &english, &json!({}), 10);
    files::write(&game.join("mods/a.jar"), &first).unwrap();
    let title = json!({"display": {"title": "Taking the first step"}, "criteria": {}});
    let steps = zipped(&[
        ("fabric.mod.json", br#"{"id": "steps"}"#),
        (
            "data/steps/advancements/one.json",
            title.to_string().as_bytes(),
        ),
    ]);
    files::write(&game.join("mods/steps.jar"), &steps).unwrap();
    files::write(&game.join(PATH), SAID.as_bytes()).unwrap();
    let a = Whose::Mod("mods/a.jar".to_owned());

    let lock = |id: &str, rows: &[(&str, &str, &str)]| {
        let entry = |source: &str, said: &str| {
            let of = moru_core::lock::Origin::Model;
            moru_core::lock::LockEntry::new(source, said, of, None)
        };
        let rows = rows.iter();
        let rows = rows.map(|(key, source, said)| ((*key).to_owned(), entry(source, said)));
        let mut lock = Lock::new("en_us", "ko_kr");
        lock.insert_file(id, b"", rows);
        lock.to_string()
    };
    let same = |key: &'static str| (key, english[key].as_str().unwrap());
    let answers = [same("a.name"), same("a.tip")].map(|(key, text)| (key, text, text));
    let korean = json!({"a.name": "Silent Gear", "a.tip": "Hold it in your hand"});
    let put = zipped(&[
        (
            "pack.mcmeta",
            br#"{"pack": {"pack_format": 15, "description": ""}}"#,
        ),
        (
            "moru.lock",
            lock("resourcepack/assets/a/lang/ko_kr.json", &answers).as_bytes(),
        ),
        ("assets/a/lang/ko_kr.json", korean.to_string().as_bytes()),
    ]);
    let words = "resourcepacks/words.zip";
    files::write(&game.join(words), &put).unwrap();
    let on = b"resourcePacks:[\"vanilla\",\"file/words.zip\"]\n";
    files::write(&game.join("options.txt"), on).unwrap();
    // As long as nobody says whose the pack is it may be half done.
    let mut sources = Sources::default();
    let speech = count(&launcher, &instance, &sources).await;
    assert_eq!(speech.all(), lines(7, 0, 0));

    sources.placed.insert(words.to_owned(), By::Site);
    sources.placed.insert(PATH.to_owned(), By::Here);
    let of_quests = launcher.root().join("quests.lock");
    let rows = [("quests[0].title", "2-in-1", "2 in 1")];
    let text = lock(&format!("overrides/{PATH}"), &rows);
    files::write(&of_quests, text.as_bytes()).unwrap();
    // What a server says goes into each world, and there is none yet.
    let of_worlds = launcher.root().join("worlds.lock");
    let id = "overrides/moru-world-datapacks/moru-translation/data/steps/advancements/one.json";
    let rows = [("display.title.0001", "Taking the first step", "첫걸음")];
    files::write(&of_worlds, lock(id, &rows).as_bytes()).unwrap();
    let locks = [of_quests, of_worlds];
    sources.locks = locks.map(|path| (path, By::Here)).into();
    let speech = count(&launcher, &instance, &sources).await;
    // A sentence that came back as it was is still to be translated.
    assert_eq!(of(&speech, &a), lines(4, 0, 1));
    let quests = of(&speech, &Whose::Itself);
    assert_eq!((quests.all, quests.here), (2, 1));
    let steps = of(&speech, &Whose::Mod("mods/steps.jar".to_owned()));
    assert_eq!((steps.all, steps.here), (1, 1));

    // What a thing is called says best what is left.
    let speakers = speech.speakers.iter();
    let examples: Vec<Vec<_>> = speakers
        .map(|speaker| speaker.examples.iter().collect())
        .collect();
    let [of_mod, of_quests] = ["Iron Tongs", "Second steps"].map(str::to_owned);
    let first = &examples[0][0];
    assert_eq!(*first, (&Purpose::Things, &of_mod));
    assert_eq!(
        examples[1..],
        [vec![], vec![(&Purpose::Quests, &of_quests)]]
    );

    // Every language has a count of its own.
    let german = Languages {
        to: "de_de".to_owned(),
        ..languages()
    };
    let cancel = CancellationToken::new();
    let other = launcher.speech(&instance, &german, &sources, &cancel);
    assert_eq!(other.await.unwrap().all().there(), 0);
    let there = async |languages: &Languages| {
        let wording = launcher.wording(&instance.id, languages, &a).await.unwrap();
        let there = wording
            .iter()
            .filter(|line| line.stands == Stands::In(By::Site));
        there.count()
    };
    assert_eq!((there(&languages()).await, there(&german).await), (1, 0));
}

#[tokio::test]
async fn what_only_mangchi_shows_counts_where_there_is_one_for_the_game() {
    const SAMPLE: &[u8] = include_bytes!("../../../moru-core/tests/fixtures/code/sample.jar");
    let (_world, launcher, mut instance) = pack(Shelf::new()).await;
    let game = launcher.game_folder(&instance);
    let text = json!({"type": "patchouli:text", "text": "Once upon a time"});
    let page = json!({"name": "First page", "pages": [text]}).to_string();
    // Mangchi leaves a word alone that nothing tells from somebody's own.
    let cover = json!({"name": "Tales 101", "landing_text": "Read them all"}).to_string();
    // Nothing of a pack reaches the books in a mod's data.
    let book = zipped(&[
        ("fabric.mod.json", b"{\"id\": \"tales\"}"),
        (
            "data/tales/patchouli_books/tales/book.json",
            cover.as_bytes(),
        ),
        (
            "data/tales/patchouli_books/tales/en_us/entries/first.json",
            page.as_bytes(),
        ),
    ]);
    files::write(&game.join("mods/sample.jar"), SAMPLE).unwrap();
    files::write(&game.join("mods/tales.jar"), &book).unwrap();
    let (sample, tales) = ("mods/sample.jar", "mods/tales.jar");
    let [sample, tales] = [sample, tales].map(|path| Whose::Mod(path.to_owned()));
    let in_code = |speech: &Speech| {
        let mut speakers = speech.speakers.iter();
        let speaker = speakers.find(|speaker| speaker.whose == sample);
        let lines = speaker.and_then(|speaker| speaker.lines.get(&Purpose::Code));
        lines.copied().unwrap_or_default()
    };
    // It is not in the pack yet, and may be any time.
    let speech = count(&launcher, &instance, &Sources::default()).await;
    let code = in_code(&speech).all;
    assert!(code > 3, "{speech:?}");
    assert_eq!(of(&speech, &tales), lines(3, 0, 0));
    assert_eq!(speech.stays[&Stays::NoPlace], 1);

    // Whoever goes without has one line fewer to wait for, and none more to read.
    let coupled = moru_core::jar::code_text::key("sample", "Only Minecarts can be coupled");
    let korean = json!({coupled: "광산 수레끼리만 이을 수 있어요"}).to_string();
    let put = zipped(&[
        (
            "pack.mcmeta",
            br#"{"pack": {"pack_format": 15, "description": ""}}"#,
        ),
        ("assets/sample/lang/ko_kr.json", korean.as_bytes()),
    ]);
    files::write(&game.join("resourcepacks/words.zip"), &put).unwrap();
    let on = b"resourcePacks:[\"vanilla\",\"file/words.zip\"]\n";
    files::write(&game.join("options.txt"), on).unwrap();
    let speech = count(&launcher, &instance, &Sources::default()).await;
    assert_eq!(in_code(&speech), lines(code - 1, 0, 0));
    assert_eq!(speech.stays[&Stays::NeedsMangchi], 1);
    instance.wants_mangchi = Some(true);
    let speech = count(&launcher, &instance, &Sources::default()).await;
    let found = in_code(&speech);
    assert_eq!((found.all, found.packs), (code, 1));

    // There is none for this game under Fabric.
    instance.game = "1.16.5".to_owned();
    let speech = count(&launcher, &instance, &Sources::default()).await;
    assert_eq!((in_code(&speech).all, of(&speech, &tales).all), (0, 0));
    assert_eq!(speech.stays[&Stays::NeedsMangchi], code);
    assert_eq!(speech.stays[&Stays::NoPlace], 4);
}

#[tokio::test]
async fn the_same_picture_in_two_places_counts_once() {
    let (_world, launcher, instance) = pack(Shelf::new()).await;
    let menus = launcher
        .game_folder(&instance)
        .join("config/fancymenu/assets");
    for (name, red) in [("exit.png", 20), ("leave.png", 20), ("play.png", 90)] {
        let picture = Rgba {
            width: 256,
            height: 128,
            pixels: vec![[red, 20, 60, 255]; 256 * 128],
        };
        files::write(&menus.join(name), &picture.png()).unwrap();
    }
    let speech = count(&launcher, &instance, &Sources::default()).await;
    assert_eq!(speech.pictures, 2);
}

#[tokio::test]
async fn a_mod_the_person_leaves_as_it_is_counts_nowhere() {
    let (_world, launcher, instance) = pack(Shelf::new()).await;
    put_first(&launcher.game_folder(&instance));
    let mut sources = Sources::default();
    let all = count(&launcher, &instance, &sources).await;
    assert_eq!((all.all().all, all.stays[&Stays::Wordless]), (8, 1));
    // Ids are written in many ways.
    sources.skips = ["A".to_owned()].into();
    let without = count(&launcher, &instance, &sources).await;
    assert_eq!(
        (without.all(), &without.stays),
        (lines(2, 0, 0), &BTreeMap::new())
    );
    assert_eq!(without.of_mod("mods/a.jar"), None);
    // Taken off the list it is there again.
    let again = count(&launcher, &instance, &Sources::default()).await;
    assert_eq!(again, all);
}

fn is_packed(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let name = name.strip_suffix(".disabled").unwrap_or(&name);
    path.is_dir() && (name.ends_with(".jar") || name.ends_with(".zip"))
}

fn children(folder: &Path) -> Vec<PathBuf> {
    let children = std::fs::read_dir(folder).unwrap();
    children.map(|child| child.unwrap().path()).collect()
}

/// A folder as the archive it is called like, with those inside it.
fn pack_up(folder: &Path) -> Vec<u8> {
    let (mut found, mut left) = (Vec::new(), children(folder));
    while let Some(path) = left.pop() {
        if path.is_dir() && !is_packed(&path) {
            left.extend(children(&path));
            continue;
        }
        let bytes = if path.is_dir() {
            pack_up(&path)
        } else {
            std::fs::read(&path).unwrap()
        };
        let name = path.strip_prefix(folder).unwrap().to_str().unwrap();
        found.push((name.replace('\\', "/"), bytes));
    }
    let members: Vec<_> = found
        .iter()
        .map(|(name, bytes)| (&**name, &**bytes))
        .collect();
    zipped(&members)
}

fn lay(from: &Path, to: &Path) {
    for path in children(from) {
        let to = to.join(path.file_name().unwrap());
        if is_packed(&path) {
            files::write(&to, &pack_up(&path)).unwrap();
        } else if path.is_dir() {
            lay(&path, &to);
        } else {
            files::write(&to, &std::fs::read(&path).unwrap()).unwrap();
        }
    }
}

/// Mangchi has the same packs in its `data/count` and says the same numbers in
/// the game.
#[tokio::test]
async fn there_is_as_much_to_read_as_mangchi_says() {
    let packs = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/count");
    for folder in children(&packs) {
        let (_world, launcher, mut instance) = pack(Shelf::new()).await;
        let expected: Value = files::read_json(&folder.join("count.json")).unwrap();
        assert_eq!(
            (&expected["game"], &expected["loader"]),
            (&json!("1.20.1"), &json!("fabric"))
        );
        lay(&folder.join("game"), &launcher.game_folder(&instance));
        instance.wants_mangchi = Some(true);
        for (what, translations) in [
            (&expected, Vec::new()),
            (&expected["given"], vec![folder.join("given.json")]),
        ] {
            instance.translations = translations;
            let speech = count(&launcher, &instance, &Sources::default()).await;
            let mut found: BTreeMap<Purpose, Lines> = BTreeMap::new();
            for (purpose, lines) in speech.speakers.iter().flat_map(|one| &one.lines) {
                *found.entry(*purpose).or_default() += *lines;
            }
            let found = found.iter().map(|(purpose, lines)| {
                let purpose = json!(purpose).as_str().unwrap().to_owned();
                (purpose, json!([lines.there(), lines.all]))
            });
            let found: serde_json::Map<String, Value> = found.collect();
            assert_eq!(Value::Object(found), what["purposes"], "{folder:?}");
            assert_eq!(json!(speech.all().there()), what["there"], "{folder:?}");
            assert_eq!(json!(speech.all().all), expected["all"], "{folder:?}");
        }
    }
}

#[tokio::test]
async fn another_version_is_heard_before_it_is_here() {
    let mut shelf = Shelf::new();
    let mut second = FIRST.to_vec();
    second[4].1 = "Five new hills";
    second.extend([("a.seven", "Seven seas"), ("a.eight", "Eight ways")]);
    // Too large to be downloaded for its words.
    let next = jar(
        "a",
        &table(&second),
        &json!({"a.one": "어느 맑은 날"}),
        400_000,
    );
    let listed = put(&mut shelf, "/data/P/versions/2/a.jar", next.clone());
    let (world, launcher, mut instance) = pack(shelf).await;
    instance.wants_mangchi = Some(true);
    launcher.save(&instance).await.unwrap();
    let game = launcher.game_folder(&instance);
    let first = jar("a", &table(&FIRST), &json!({"a.one": "어느 맑은 날"}), 10);
    files::write(&game.join("mods/a-1.jar"), &first).unwrap();
    let pack = Pack {
        source: instance.source.clone().unwrap(),
        version: fabric(),
        advised_memory_mb: None,
        java_args: Vec::new(),
        pieces: Pieces::from([(
            "mods/a-2.jar".to_owned(),
            Piece {
                sha1: sha1(&next),
                size: next.len() as u64,
                urls: vec![
                    listed["url"]
                        .as_str()
                        .unwrap()
                        .replace("ORIGIN", &world.site.origin),
                ],
                ..Piece::default()
            },
        )]),
        archive: None,
        numbers: Vec::new(),
    };
    let cancel = CancellationToken::new();
    let voices = launcher
        .voices(
            &instance.id,
            &pack,
            &languages(),
            &Sources::default(),
            &cancel,
        )
        .await
        .unwrap();
    assert_eq!(voices.now.all(), lines(6, 1, 3));
    let then = voices.then.of_mod("mods/a-2.jar").unwrap();
    assert_eq!(then, lines(8, 1, 3));
    // The seventh, the eighth and the changed fifth.
    assert_eq!(voices.new_lines, 3);
    // Neither the jar nor the folder for looking is left.
    assert!(!launcher.store().file(&sha1(&next)).exists());
    let home = launcher.home(&instance.id).unwrap();
    let left = files::all_in(&home);
    assert_eq!(left, ["game/mods/a-1.jar", "instance.json"]);
}

#[tokio::test]
async fn somebody_chooses_a_translation_and_goes_back_to_the_best() {
    let mut shelf = Shelf::new();
    let first = words(&mut shelf, &json!({"shown": {hash("One"): "하나"}}));
    let second = words(&mut shelf, &json!({"shown": {hash("Two"): "둘"}}));
    let corrected = words(&mut shelf, &json!({"shown": {hash("Two"): "두 개"}}));
    let list = |second: &Value| {
        let file = |place: u32, file: &Value| json!([place, file[0], file[1], 10 + place]);
        packed(&json!({"format": 1, "made": "", "files": {},
        "modpacks": [
            {"files": [[0, "00", 1, 1]], "marks": ["FFFFFFFFFFFFFFFF"], "mods": ["other"]},
            {"files": [file(0, &first), file(1, second)], "marks": [], "mods": ["a"]},
        ],
        "packs": [
            {"id": "one", "kind": "modpack", "name": "Pack", "version": "1.0", "game": [], "uploader": null,
                "by": "model", "date": "2026-12-01"},
            {"id": "two", "kind": "modpack", "name": "Pack", "version": "2.0", "game": [], "uploader": "누구",
                "by": "hand", "date": "2026-12-20", "reviews": {"count": 12, "works": 11, "stars": 4.5}},
        ]}))
    };
    let path = "/words/1.20.1/fabric/ko_kr/choices.json.gz";
    shelf.insert(path.to_owned(), list(&second));
    let later = list(&corrected);
    let (world, launcher, mut instance) = pack(shelf).await;
    let game = launcher.game_folder(&instance);
    files::write(
        &game.join("mods/a.jar"),
        &jar("a", &table(&FIRST), &json!({}), 0),
    )
    .unwrap();
    files::write(&game.join("mangchi/launcher.json"), b"{}").unwrap();
    let own = launcher.root().join("mine.json");
    instance.translations = vec![own.clone()];
    launcher.save(&instance).await.unwrap();
    let cancel = CancellationToken::new();
    let all = launcher
        .translations(&instance, &languages(), &cancel)
        .await
        .unwrap();
    let shown: Vec<_> = all
        .iter()
        .map(|one| (one.id.as_str(), one.by, one.lines, one.is_chosen))
        .collect();
    assert_eq!(
        shown,
        [
            ("one", Maker::Model, 10, false),
            ("two", Maker::Hand, 11, false)
        ]
    );
    let can_show = async |id: &str, game: &str| {
        let version = Version {
            game: game.to_owned(),
            ..instance.version()
        };
        let asked = launcher.can_show(id, &version, "ko_kr", &cancel);
        asked.await.unwrap()
    };
    assert!(can_show("two", "1.20.1").await);
    assert!(!can_show("three", "1.20.1").await);
    assert!(!can_show("two", "1.19.2").await);
    assert_eq!(all[1].uploader.as_deref(), Some("누구"));
    assert_eq!(all[1].reviews.unwrap().works, 11);

    let first_told = || -> Vec<String> {
        let told: Value = files::read_json(&game.join("mangchi/launcher.json")).unwrap();
        serde_json::from_value(told["first"].clone()).unwrap_or_default()
    };
    let instance = launcher
        .choose(&instance, Some(&all[1]), None, &cancel)
        .await
        .unwrap();
    // His own still comes with it, after the one he chose.
    assert_eq!(instance.translations.len(), 2);
    assert_eq!(instance.translations[1], own);
    assert_eq!(first_told().len(), 2);
    let all = launcher
        .translations(&instance, &languages(), &cancel)
        .await
        .unwrap();
    assert!(!all[0].is_chosen && all[1].is_chosen);

    // Somebody corrects it, and its file is called otherwise.
    assert!(
        !launcher
            .renew_choice(&instance, &languages(), &cancel)
            .await
            .unwrap()
    );
    world.shelf.lock().unwrap().insert(path.to_owned(), later);
    let lists = launcher.store().lists();
    files::remove(&lists.join("words-1.20.1-fabric-ko_kr-choices.json.gz")).unwrap();
    assert!(
        launcher
            .renew_choice(&instance, &languages(), &cancel)
            .await
            .unwrap()
    );
    let renewed = launcher.instance(&instance.id).await.unwrap();
    assert_ne!(renewed.translations[0], instance.translations[0]);

    let instance = launcher
        .choose(&instance, None, None, &cancel)
        .await
        .unwrap();
    assert_eq!((instance.translations, instance.choice), (vec![own], None));
    assert_eq!(first_told().len(), 1);
}
