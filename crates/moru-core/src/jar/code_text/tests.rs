use serde_json::json;

use super::*;
use crate::archive::{NewMember, write_zip};

/// Built from `tests/fixtures/code`: a mod for Java 17 with one class for
/// Java 8, and another mod in a jar inside it.
const SAMPLE: &[u8] = include_bytes!("../../../tests/fixtures/code/sample.jar");
const READS: &[u8] = include_bytes!("../../../tests/fixtures/code/reads.jar");
/// The rows of it. The game mod's tests ask for a mark for each of them.
const ROWS: &str = include_str!("../../../tests/fixtures/code/texts.json");

fn sample() -> Archive<std::io::Cursor<Vec<u8>>> {
    Archive::from_bytes(SAMPLE.to_vec()).unwrap()
}

#[test]
fn every_text_on_its_way_to_the_screen_is_found_once() {
    let mods = find(&mut sample(), "en_us", &|| false).unwrap();
    let declared: Vec<_> = mods
        .iter()
        .map(|found| (&*found.id, found.version.as_deref(), &*found.jar))
        .collect();
    assert_eq!(
        declared,
        [
            ("sample", Some("1.2"), ""),
            ("inner", Some("0.3"), "META-INF/jarjar/inner.jar")
        ]
    );
    let rows: Vec<Value> = mods
        .iter()
        .flat_map(|found| {
            found.texts.iter().map(|text| {
                let mut row = json!(text);
                row["key"] = key(&found.id, &text.text).into();
                row
            })
        })
        .collect();
    let expected: Vec<Value> = serde_json::from_str(ROWS).unwrap();
    for (row, expected) in rows.iter().zip(&expected) {
        assert_eq!(row, expected);
    }
    assert_eq!(rows.len(), expected.len());
}

#[test]
fn every_text_the_code_uses_is_there_with_its_place() {
    let mut texts = Vec::new();
    written(&mut sample(), &mut |at| {
        texts.push([at.jar, at.class, at.method, at.text].map(str::to_owned));
    });
    for place in [
        // A line's key, which nobody sees.
        ["", "sample/Shown", "withALine", "sample.title"],
        // Joined with a value, which has a character of its own.
        ["", "sample/Shown", "joined", "Speed: \u{1}% RPM"],
        [
            "META-INF/jarjar/inner.jar",
            "inner/Inner",
            "text",
            "Said by the inner mod",
        ],
    ] {
        assert!(texts.iter().any(|text| *text == place), "{place:?}");
    }
}

/// `Rewards.java` reads what whoever makes a modpack writes.
#[test]
fn a_text_out_of_a_file_is_followed_to_the_screen() {
    let mods = find(&mut sample(), "en_us", &|| false).unwrap();
    assert_eq!(
        reads(&mods[0]),
        [
            "config/sample/notes.txt | all | sample/Rewards.draw",
            "config/sample/pages/** | header.greeting | sample/Rewards.draw",
            "config/sample/rewards.json | icon.label | sample/Rewards.draw",
            "config/sample/rewards.json | id | for the program",
            "config/sample/pages/** | kind | for the program",
            "config/sample/rewards.json | name | sample/Rewards.draw",
            "? | mods.sample.Rewards.add(0) | for the program",
            "? | mods.sample.Rewards.add(2) | sample/Rewards.draw",
            "? | mods.sample.Rewards.label=(0) | sample/Rewards.draw",
        ]
    );
}

/// Each class of `src/reads` has a way of its own to get at what is in a file.
#[test]
fn every_way_to_read_a_file_is_known() {
    let mut jar = Archive::from_bytes(READS.to_vec()).unwrap();
    let mods = find(&mut jar, "en_us", &|| false).unwrap();
    assert_eq!(
        reads(&mods[0]),
        [
            "assets/*/wiki/**.md | all | reads/Wiki.draw",
            "assets/reads/text/**_story.txt | all | reads/Scroll.draw",
            "config/reads/letter.txt | all | reads/Letter.draw",
            "data/*/wiki/**.md | all | reads/Wiki.draw",
            "? | On Join | reads/Options.draw",
            "config/reads/sheet.json | footer | reads/Sheet.draw",
            "config/reads/sheet.json | heading | reads/Sheet.draw",
            "? | hello_message | reads/Greeting.hello",
            "config/reads/town.json | kind | for the program",
            "assets/*/dialogs/** | lines | reads/Dialogs$LineReader.deserialize",
            "data/*/dialogs/** | lines | reads/Dialogs$LineReader.deserialize",
            "? | messages.farewell | reads/Options.draw",
            "config/reads/rules.json | mode | for the program",
            "config/reads/town.json | motto | reads/Say.motto",
            "**/trainers/first.json | name | reads/Trainers.draw",
            "assets/reads/guide.xml | page.text | reads/Scroll.draw",
            "data/*/recipe/**.json | spell | for the program",
            "data/*/recipes/**.json | spell | for the program",
            "config/reads*.toml | tip | nobody knows where",
            "data/*/recipe/**.json | title | reads/Tome.draw",
            "data/*/recipes/**.json | title | reads/Tome.draw",
            "config/reads/traders.json | voices.* | reads/Settings$Traders.draw",
            "data/*/recipe/**.json | words | nobody knows where",
            "data/*/recipes/**.json | words | nobody knows where",
            "? | ?.addTip(0) | reads/Scripts.draw",
            "? | ?.setSign(0) | reads/Scripts.draw",
        ]
    );
}

/// Whoever translates `%s left` has to know what is left.
#[test]
fn what_goes_into_a_line_of_the_language_file_is_known() {
    use LineValue::{Item, Key, Number, Unknown};
    let mut jar = Archive::from_bytes(READS.to_vec()).unwrap();
    let mods = find(&mut jar, "en_us", &|| false).unwrap();
    let values: Vec<_> = mods[0]
        .values
        .iter()
        .map(|(key, of)| (key.as_str(), of.as_slice()))
        .collect();
    assert_eq!(
        values,
        [
            ("reads.left", &[Item, Number][..]),
            ("reads.press", &[Key, Unknown]),
            // One place puts in a player, the other a number.
            ("reads.sold", &[Item, Unknown]),
        ]
    );
}

/// The same for the texts in the code, with what the code calls the thing.
#[test]
fn what_goes_into_a_text_and_what_it_is_about_is_known() {
    use LineValue::{Item, Number, OneOf, Style, Text};
    let mut jar = Archive::from_bytes(READS.to_vec()).unwrap();
    let mods = find(&mut jar, "en_us", &|| false).unwrap();
    let of = |sought: &str| {
        let text = mods[0].texts.iter().find(|text| text.text == sought);
        let text = text.unwrap_or_else(|| panic!("{sought}"));
        (text.values.clone(), text.id.as_deref())
    };
    let one_of = |texts: [&str; 2]| OneOf(texts.map(str::to_owned).to_vec());
    assert_eq!(of("%s hour%s"), (vec![Number, one_of(["", "s"])], None));
    assert_eq!(
        of("Nothing to %s"),
        (vec![one_of(["restore", "delete"])], None)
    );
    assert_eq!(of("%sThis card is new"), (vec![Style], None));
    // The place in the text says which value it is.
    assert_eq!(of("%2$d of %1$s are left"), (vec![Item, Number], None));
    // It can be a name nobody knows, but it is no number.
    assert_eq!(of("Made by %s"), (vec![Text], None));
    assert_eq!(
        of("lower Seal costs"),
        (vec![], Some("greed_seal_discount"))
    );
    assert_eq!(of("Shield Regen"), (vec![], Some("magic_shield_reg")));
}

/// What a mod reads out of files: which, the names in there, and where it is
/// drawn.
fn reads(of: &CodeMod) -> Vec<String> {
    of.reads
        .iter()
        .map(|read| {
            let key = match &read.key {
                ReadKey::Text => "all".to_owned(),
                ReadKey::Field(names) => names.join("."),
                ReadKey::Call { on, name, arg } => {
                    format!("{}.{name}({arg})", on.as_deref().unwrap_or("?"))
                }
            };
            let drawn = match read.is_shown {
                true => read.drawn.as_deref().unwrap_or("nobody knows where"),
                false => "for the program",
            };
            format!("{} | {key} | {drawn}", read.path.as_deref().unwrap_or("?"))
        })
        .collect()
}

/// Some mods ask for a line by the English itself.
#[test]
fn a_text_with_a_line_in_the_language_file_is_that_line() {
    const TEXT: &str = "Nobody wrote a line for this";
    let mut zip = sample();
    let mut files: Vec<(String, Vec<u8>)> = zip
        .names()
        .into_iter()
        .map(|name| (name.clone(), zip.read(&name).unwrap().unwrap()))
        .collect();
    let mut is_found = || {
        let members: Vec<NewMember> = files
            .iter()
            .map(|(name, data)| NewMember {
                name,
                data,
                deflate: true,
            })
            .collect();
        let mut zip = Archive::from_bytes(write_zip(&members).unwrap()).unwrap();
        let mods = find(&mut zip, "en_us", &|| false).unwrap();
        let is_found = mods[0].texts.iter().any(|text| text.text == TEXT);
        let lang = files
            .iter_mut()
            .find(|(name, _)| name.ends_with("/en_us.json"))
            .unwrap();
        lang.1 = serde_json::to_vec(&json!({TEXT: "Somebody did"})).unwrap();
        is_found
    };
    assert!(is_found());
    assert!(!is_found());
}

/// Whatever a jar holds, looking through it ends, and ends without a panic.
#[test]
fn broken_classes_are_no_reason_to_fail() {
    let mut zip = sample();
    let classes: Vec<(String, Vec<u8>)> = zip
        .names()
        .into_iter()
        .filter(|name| name.ends_with(".class"))
        .map(|name| (name.clone(), zip.read(&name).unwrap().unwrap()))
        .collect();
    let texts = |bytes: &[u8]| {
        let mut classes: Vec<&[u8]> = classes.iter().map(|(_, bytes)| &**bytes).collect();
        classes.push(bytes);
        let read: Vec<ClassFile> = classes
            .iter()
            .filter_map(|bytes| ClassFile::read(bytes, |_| true))
            .collect();
        flow::texts(&read, &|| false).unwrap().texts.len()
    };
    for (_, whole) in &classes {
        for at in (0..whole.len()).step_by(3) {
            let mut bytes = whole.clone();
            bytes[at] = bytes[at].wrapping_add(1 + (at % 250) as u8);
            texts(&bytes);
            if at % 5 == 0 {
                texts(&whole[..at]);
            }
        }
    }
}

#[test]
fn looking_stops_when_asked() {
    assert!(find(&mut sample(), "en_us", &|| true).is_none());
}

#[test]
fn a_component_written_as_json_has_a_row_for_each_text() {
    let mut texts = Vec::new();
    let json = json!([
        "First, ",
        {"text": "second", "extra": [{"translate": "a.key", "fallback": "and third", "with": ["a value"]}],
         "hoverEvent": {"action": "show_text", "contents": "On the way"}, "color": "red"}
    ]);
    component_texts(&json, &mut texts);
    assert_eq!(
        texts,
        ["First, ", "second", "and third", "a value", "On the way"]
    );
}
