//! Words in the fonts a map brings, and what isn't any.

use super::*;
use crate::entry::{EntryAction, Literal, classify_entry, why_literal};

const HEART: &str = ".#.#. ##### ##### .###. ..#..";
const TEMPLE: &str = "..#.. ##### .#.#. .#.#. #####";
const RUNE: &str = "#..## .##.. ..##. ##..#";

/// A world that shows `texts`, with a font of pictures, one of letters and one
/// whose signs could be either.
fn world(texts: &[&str]) -> World {
    let world = small(3700, "1.20.4", "", &shown(texts));
    let font = |file: &str, chars: &str| {
        format!(
            r#"{{"providers":[{{"type":"bitmap","file":"p:{file}.png","ascent":7,"chars":["{chars}"]}}]}}"#
        )
    };
    let red = [230, 20, 20];
    let fonts = [
        ("icons", "AB심", cells(&[TEMPLE, HEART, HEART], red)),
        ("talk", "Welcom", written("Welcom", [255; 3])),
        ("runes", "Dighre", cells(&[RUNE; 6], [255; 3])),
    ];
    let fonts = fonts.map(|(name, chars, picture)| {
        [
            (
                format!("assets/p/font/{name}.json"),
                font(name, chars).into_bytes(),
            ),
            (format!("assets/p/textures/{name}.png"), picture),
        ]
    });
    let files = fonts.iter().flatten();
    let files: Vec<(&str, &[u8])> = files.map(|(name, file)| (&name[..], &file[..])).collect();
    world.file("resources.zip", zipped(&files));
    world
}

fn shown(texts: &[&str]) -> String {
    let texts = texts.iter().map(|text| format!("tellraw @a {text}"));
    texts.collect::<Vec<_>>().join("\n")
}

/// The text of a component in a font.
fn in_font(text: &str, font: &str) -> String {
    format!(r#"{{"text":"{text}","font":"{font}"}}"#)
}

#[test]
fn pictures_in_the_place_of_letters_are_no_text() {
    let temple = in_font("AAA", "p:icons");
    let beside = format!(r#"["",{},{{"text":" Museum"}}]"#, in_font("BA", "p:icons"));
    let one_each = ["A", "B", "A"].map(|letter| in_font(letter, "p:icons"));
    let one_each = format!("[{}]", one_each.join(","));
    let world = world(&[
        &temple,
        &beside,
        &one_each,
        &in_font("심", "p:icons"),
        // The game's own signs that nobody reads.
        &in_font("Secret words", "alt"),
        &in_font("Welcome", "p:talk"),
        // Any other font has letters.
        &in_font("BA", "p:gone"),
    ]);
    let drawn = |text: &str| (text.to_owned(), Reason::Drawn);
    let mut stays = left(&world);
    stays.sort();
    let mut all = ["AAA", "BA", "ABA", "심", "Secret words"].map(drawn);
    all.sort();
    assert_eq!(stays, all);

    let scan = scan(&world.root);
    let texts: Vec<String> = rows(&scan).into_iter().map(|(_, text)| text).collect();
    assert_eq!(texts, ["<1>%1$s Museum", "Welcome", "BA"]);
    let copy = copy_to(&world.root, &world.out, "copy", |_, text| {
        Some(
            text.replace("Museum", "박물관")
                .replace("Welcome", "환영해요"),
        )
    });
    let function = "datapacks/p/data/p/functions/f.mcfunction";
    let copied = std::fs::read_to_string(copy.path.join(function)).unwrap();
    let new = beside.replace("Museum", "박물관");
    assert!(copied.contains(&new), "{copied}");
    assert!(
        copied.contains(&temple) && copied.contains(&one_each),
        "{copied}"
    );
}

/// Each letter of a line that shakes has a font of its own, with that one in
/// many places. Another font for it would have it stand still or change into
/// any letter.
#[test]
fn words_whose_letters_each_have_a_font_stay_as_they_are() {
    let letter = |c: char, how: &str| {
        let font = format!("p:one/{}", c.to_ascii_lowercase());
        format!(r#"{{"text":"{c}","font":"{font}"{how}}}"#)
    };
    let shaking = |text: &str, how: &str| {
        let letters = text.chars().map(|c| match c {
            ' ' => r#"{"text":" "}"#.to_owned(),
            c => letter(c, how),
        });
        letters.collect::<Vec<_>>().join(",")
    };
    let obfuscated = r#","obfuscated":true"#;
    let whole = format!("[{}]", shaking("Do it", obfuscated));
    let part = format!(
        r#"["",{{"text":"I said "}},{}]"#,
        shaking("Do it", obfuscated)
    );
    let texts = [&whole[..], &part, &in_font("Welcome", "p:talk")];
    let world = small(3700, "1.20.4", "", &shown(&texts));
    let one = |c: char| {
        let (large, name) = (c.to_ascii_uppercase(), c.to_ascii_lowercase());
        let font = format!(
            r#"{{"providers":[{{"type":"bitmap","file":"p:{name}.png","ascent":7,"chars":["{large}{name}"]}}]}}"#
        );
        [
            (format!("assets/p/font/one/{name}.json"), font.into_bytes()),
            (
                format!("assets/p/textures/{name}.png"),
                written(&format!("{large}{name}"), [255; 3]),
            ),
        ]
    };
    let files: Vec<_> = "doit".chars().flat_map(one).collect();
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(name, file)| (&name[..], &file[..]))
        .collect();
    world.file("resources.zip", zipped(&files));

    assert_eq!(left(&world), [("Do it".to_owned(), Reason::Drawn)]);
    let scan = scan(&world.root);
    let texts: Vec<String> = rows(&scan).into_iter().map(|(_, text)| text).collect();
    assert_eq!(texts, ["I said %1$s%2$s %3$s%4$s", "Welcome"]);
}

/// Nobody asks for a translation of what may be pictures, but a person can.
#[test]
fn what_may_be_pictures_waits_for_a_person() {
    let world = world(&[
        &in_font("Dig here", "p:runes"),
        // Letters nobody would write to say something.
        &in_font("gh", "p:runes"),
        &in_font("rrr", "p:runes"),
    ]);
    let drawn = |text: &str| (text.to_owned(), Reason::Drawn);
    assert_eq!(left(&world), ["gh", "rrr"].map(drawn));
    let scan = scan(&world.root);
    let [(row, text)] = &rows(&scan)[..] else {
        panic!("{:?}", rows(&scan))
    };
    assert_eq!(text, "Dig here");
    let key = row.split_once('#').unwrap().1;
    assert!(crate::world::is_drawn(key), "{key}");
    let action = classify_entry("ko_kr", key, text, None);
    assert_eq!(action, EntryAction::Literal(None));
    assert_eq!(why_literal(key, text), Some(Literal::Drawn));

    let copy = copy_to(&world.root, &world.out, "copy", |_, _| {
        Some("여기를 파요".to_owned())
    });
    let function = "datapacks/p/data/p/functions/f.mcfunction";
    let copied = std::fs::read_to_string(copy.path.join(function)).unwrap();
    assert!(
        copied.contains(&in_font("여기를 파요", "p:runes")),
        "{copied}"
    );
    let pack = std::fs::read(copy.path.join("resources.zip")).unwrap();
    let font = &resources::members(pack)["assets/p/font/runes.json"];
    let font = String::from_utf8_lossy(font);
    assert!(font.contains("minecraft:default"), "{font}");
}
