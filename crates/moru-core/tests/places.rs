//! Every kind of place where texts turned up in modpacks, each as a small
//! made-up file: those a player meets, and those that only look like it. What
//! the core finds of them stands beside each, so that whoever changes a reader
//! sees at once what else came or went with it.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::Path;

use flate2::{Compression, write::GzEncoder};
use moru_core::archive::{NewMember, write_zip};
use moru_core::scanner::{ScanResult, Scanner};
use regex::Regex;
use serde::Deserialize;
use serde_json::Value;

const PLACES: &str = include_str!("fixtures/places.json");

#[derive(Deserialize)]
struct Place {
    what: String,
    r#for: Reader,
    /// As a scan calls it.
    place: String,
    /// Texts in the code of the jar, for what only that tells.
    #[serde(default)]
    code: Vec<String>,
    /// Other files it takes for that, by where they are.
    #[serde(default)]
    beside: BTreeMap<String, String>,
    /// The file, or the NBT of one as JSON.
    file: Value,
    texts: Vec<String>,
    /// Whether the core finds them.
    found: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Reader {
    Player,
    /// A player too, but a song or a person is called the same in any language.
    Name,
    /// Only whoever makes the pack.
    Maker,
    Nobody,
}

/// A class with a method that uses each of `texts`.
fn class_with(texts: &[String]) -> Vec<u8> {
    fn utf8(class: &mut Vec<u8>, text: &str) {
        class.push(1);
        class.extend((text.len() as u16).to_be_bytes());
        class.extend(text.as_bytes());
    }
    let mut class = vec![0xCA, 0xFE, 0xBA, 0xBE, 0, 0, 0, 52];
    class.extend((8 + 2 * texts.len() as u16).to_be_bytes());
    utf8(&mut class, "sample/Pages");
    class.extend([7, 0, 1]);
    utf8(&mut class, "java/lang/Object");
    class.extend([7, 0, 3]);
    for name in ["open", "()V", "Code"] {
        utf8(&mut class, name);
    }
    let mut code = Vec::new();
    for (index, text) in texts.iter().enumerate() {
        let at = 8 + 2 * index as u8;
        utf8(&mut class, text);
        class.extend([8, 0, at]);
        // ldc, pop
        code.extend([0x12, at + 1, 0x57]);
    }
    code.push(0xB1);
    // A public class with one static method and its code.
    class.extend([0, 0x21, 0, 2, 0, 4, 0, 0, 0, 0]);
    class.extend([0, 1, 0, 9, 0, 5, 0, 6, 0, 1, 0, 7]);
    class.extend((12 + code.len() as u32).to_be_bytes());
    class.extend([0, 1, 0, 0]);
    class.extend((code.len() as u32).to_be_bytes());
    class.extend(code);
    class.extend([0; 6]);
    class
}

fn nbt(value: &Value) -> (u8, Vec<u8>) {
    let string = |text: &str| {
        let mut bytes = (text.len() as u16).to_be_bytes().to_vec();
        bytes.extend(text.as_bytes());
        bytes
    };
    match value {
        Value::String(text) => (8, string(text)),
        Value::Array(items) => {
            let items: Vec<_> = items.iter().map(nbt).collect();
            let mut bytes = vec![items.first().map_or(0, |item| item.0)];
            bytes.extend((items.len() as i32).to_be_bytes());
            bytes.extend(items.into_iter().flat_map(|item| item.1));
            (9, bytes)
        }
        Value::Object(fields) => {
            let mut bytes = Vec::new();
            for (name, value) in fields {
                let (kind, value) = nbt(value);
                bytes.push(kind);
                bytes.extend(string(name));
                bytes.extend(value);
            }
            bytes.push(0);
            (10, bytes)
        }
        number => {
            let number = number.as_i64().expect("text, lists, objects and numbers");
            (3, (number as i32).to_be_bytes().to_vec())
        }
    }
}

fn file(value: &Value) -> Vec<u8> {
    if let Value::String(text) = value {
        return text.clone().into_bytes();
    }
    let mut gzip = GzEncoder::new(vec![], Compression::fast());
    gzip.write_all(&[10, 0, 0]).unwrap();
    gzip.write_all(&nbt(value).1).unwrap();
    gzip.finish().unwrap()
}

fn write(root: &Path, path: &str, bytes: &[u8]) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

fn zip(members: &[(&str, &[u8])]) -> Vec<u8> {
    let members: Vec<_> = members
        .iter()
        .map(|&(name, data)| NewMember {
            name,
            data,
            deflate: false,
        })
        .collect();
    write_zip(&members).unwrap()
}

fn scan(root: &Path) -> ScanResult {
    Scanner::new("en_us", "ko_kr", &[]).scan(root).unwrap()
}

/// What the core finds in a modpack that has nothing but the file, in as many
/// archives as its place says.
fn texts(place: &Place) -> Vec<String> {
    let mut parts: Vec<&str> = place.place.split("!/").collect();
    let mut bytes = file(&place.file);
    let class = class_with(&place.code);
    while parts.len() > 1 {
        let mut members = vec![(parts.pop().unwrap(), bytes.as_slice())];
        if parts.len() == 1 && !place.code.is_empty() {
            members.push(("sample/Pages.class", &class));
        }
        bytes = zip(&members);
    }
    let root = tempfile::tempdir().unwrap();
    write(root.path(), parts[0], &bytes);
    for (path, file) in &place.beside {
        write(root.path(), path, file.as_bytes());
    }
    let scan = scan(root.path());
    let marks = Regex::new("<[^<>]*>|\u{a7}.").unwrap();
    scan.all_translation_pairs()
        .filter_map(|pair| scan.source_entries(pair))
        .flat_map(|entries| entries.into_values())
        .map(|text| marks.replace_all(&text, "").into_owned())
        .collect()
}

#[test]
fn every_place_is_read_as_it_was() {
    let places: Vec<Place> = serde_json::from_str(PLACES).unwrap();
    let mut wrong = Vec::new();
    let mut counts = [[0; 2]; 4];
    for place in &places {
        let texts = texts(place);
        let has = |text: &&String| texts.iter().any(|found| found.contains(text.as_str()));
        let found = place.texts.iter().filter(has).count();
        let is_found = found == place.texts.len();
        println!(
            "{}\t{}",
            if is_found { "found" } else { "missing" },
            place.what
        );
        if is_found != place.found || (found > 0 && !is_found) {
            wrong.push(format!(
                "{}: {found} of {:?} in {texts:?}",
                place.what, place.texts
            ));
        }
        counts[place.r#for as usize][usize::from(is_found)] += 1;
    }
    for reader in [Reader::Player, Reader::Name, Reader::Maker, Reader::Nobody] {
        let [missing, found] = counts[reader as usize];
        println!("for {reader:?}: {found} found, {missing} not");
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(counts[Reader::Nobody as usize][1], 0, "a text nobody sees");
}

/// A mod's own page, what lies over it, and what its code never asks for.
#[test]
fn a_folder_for_each_language_counts_when_the_code_opens_it() {
    let root = tempfile::tempdir().unwrap();
    // The last one is a tag that is called like the folder.
    let code = [
        "sample:manual/",
        "/assets/sample/text/",
        "sample:book",
        "text",
    ];
    let code = class_with(&code.map(str::to_owned));
    let page = b"Drills\nThey dig deep.\n";
    let jar = zip(&[
        ("sample/Pages.class", &code),
        ("assets/sample/manual/en_us/drill.txt", page),
        ("assets/sample/manual/en_us/pump.txt", page),
        ("assets/sample/manual/ko_kr/pump.txt", "펌프\n".as_bytes()),
        ("assets/sample/text/night_en_us.txt", page),
        ("assets/sample/wiki/en_us/drill.txt", page),
    ]);
    write(root.path(), "mods/sample.jar", &jar);
    for own in [
        "sample/manual/en_us/drill.txt",
        "sample/text/night_en_us.txt",
        "other/manual/en_us/drill.txt",
    ] {
        write(
            root.path(),
            &format!("kubejs/assets/{own}"),
            b"Drills\nThey dig here.\n",
        );
    }

    let scan = scan(root.path());
    let mut rows: Vec<(&str, Vec<String>)> = scan
        .all_translation_pairs()
        .map(|pair| {
            let keys = scan.source_entries(pair).unwrap().into_keys();
            (pair.source_path.as_str(), keys.collect())
        })
        .collect();
    rows.sort();
    let keys = |keys: [&str; 2]| keys.map(str::to_owned).to_vec();
    assert_eq!(
        rows,
        [
            // Over the mod's own, as any resource pack.
            (
                "kubejs/assets/sample/manual/en_us/drill.txt",
                keys(["text.1.0", "text.2.0"])
            ),
            // Out of the jar itself, whatever a pack has there.
            (
                "mods/sample.jar!/assets/sample/text/night_en_us.txt",
                keys(["jar:text.1.0", "jar:text.2.0"])
            ),
        ]
    );
}
