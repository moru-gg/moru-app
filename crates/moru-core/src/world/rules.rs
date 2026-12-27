//! Rules of a resource pack that give a thing its look by what it is called:
//! those OptiFine made up, which CIT Resewn and Entity Texture Features read
//! too, and since Java 1.21.5 those of the game's own item definitions. A
//! thing with another name would lose its look, so they get to know both.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::io::{self, Read, Seek};
use std::ops::Range;

use regex::Regex;
use zip::ZipArchive;

use super::copy::PackFiles;
use super::resources::asset;
use super::save::Save;
use super::scan::{self, Scanned};
use super::sentence::Part;
use super::text::{Answers, Class, Unit};
use crate::archive::member_path;
use crate::structured::datapack::component;
use crate::structured::datapack::value::{self, Kind, Parse, Value};

/// What a rule goes by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Subject {
    Name,
    /// A line of an item's lore.
    Lore,
    /// What a book is called.
    Title,
}

impl Subject {
    fn of(class: Class) -> Option<Self> {
        match class {
            Class::Name(_) => Some(Subject::Name),
            Class::Lore => Some(Subject::Lore),
            Class::Title => Some(Subject::Title),
            _ => None,
        }
    }

    /// Of a setting in a property file: `nbt.display.Name`, `name.1`.
    fn asked(key: &str, file: &str) -> Option<Self> {
        let is_name = ["display.Name", "custom_name", "item_name", "CustomName"]
            .iter()
            .any(|end| key.ends_with(end));
        let numbered = key.strip_prefix("name.").or(key.strip_prefix("names."));
        let numbered = numbered.is_some_and(|number| number.parse::<u32>().is_ok());
        if is_name || numbered || (key == "name" && file.contains("/gui/")) {
            return Some(Subject::Name);
        }
        if key == "nbt.title" || key.contains("written_book_content.title") {
            return Some(Subject::Title);
        }
        let lore = |part: &str| matches!(part, "Lore" | "lore" | "minecraft:lore" | "~lore");
        key.split('.').any(lore).then_some(Subject::Lore)
    }
}

enum Takes {
    /// What the pattern matches, or nobody can say what that is.
    Like(Option<Regex>, String),
    Only(String),
}

impl Takes {
    fn has(&self, text: &str) -> bool {
        match self {
            Takes::Only(own) => own == text,
            Takes::Like(Some(pattern), says) => {
                pattern.is_match(text)
                    // CIT Resewn asks the whole component as well.
                    || (says.contains('"')
                        && (says.contains(&format!("\"{text}\""))
                            || pattern.is_match(&format!(r#"{{"text":"{text}"}}"#))))
            }
            Takes::Like(None, says) => says.contains(text),
        }
    }
}

struct Rule {
    subject: Subject,
    takes: Takes,
    /// Whether it can take another name besides.
    holds: bool,
}

/// All a map's resource packs have.
#[derive(Default)]
pub(super) struct Rules {
    /// The path of a pack and the name of a member in it.
    files: Vec<(String, String)>,
    /// Each with the number of its file.
    all: Vec<(usize, Rule)>,
}

impl Rules {
    /// Add those of the pack at `path`.
    pub fn read<R: Read + Seek>(&mut self, path: &str, pack: &mut ZipArchive<R>) {
        let files: Vec<(usize, String)> = (0..pack.len())
            .filter_map(|index| {
                let name = pack.name_for_index(index)?.ok()?;
                may_have(&name).then(|| (index, name.into_owned()))
            })
            .collect();
        for (index, name) in files {
            let Ok(bytes) = scan::read_member(pack, index) else {
                continue;
            };
            // One in another encoding can't be written again as it is.
            let text = String::from_utf8_lossy(&bytes);
            let whole = matches!(text, Cow::Borrowed(_));
            let said = read(&name, &text);
            if said.is_empty() {
                continue;
            }
            let file = self.files.len();
            self.all.extend(said.into_iter().map(|said| {
                let holds = said.rule.holds && whole;
                (file, Rule { holds, ..said.rule })
            }));
            self.files.push((path.to_owned(), name));
        }
    }

    fn of(&self, subject: Subject, text: &str) -> impl Iterator<Item = &(usize, Rule)> {
        let rules = self.all.iter();
        rules.filter(move |(_, rule)| rule.subject == subject && rule.takes.has(text))
    }

    /// `None` for what no rule goes by, or else whether all that do can take
    /// another name.
    pub fn of_name(&self, name: &str) -> Option<bool> {
        let rules = self.of(Subject::Name, name).map(|(_, rule)| rule.holds);
        rules.reduce(|all, holds| all && holds)
    }

    /// [`Self::of_name`] for all a unit says.
    pub fn of_unit(&self, unit: &Unit) -> Option<bool> {
        let subject = Subject::of(unit.class)?;
        if self.all.is_empty() {
            return None;
        }
        let lines: Vec<String> = unit.lines.iter().map(|line| plain(line)).collect();
        let rules = lines.iter().flat_map(|line| self.of(subject, line));
        rules
            .map(|(_, rule)| rule.holds)
            .reduce(|all, holds| all && holds)
    }
}

fn plain(line: &[Part]) -> String {
    line.iter().filter_map(Part::text).collect()
}

/// Whether a member of a pack may have rules.
fn may_have(name: &str) -> bool {
    asset(name).is_some_and(|asset| {
        asset.ends_with(".properties") || (asset.ends_with(".json") && asset.contains("/items/"))
    })
}

/// Whether `name` only tells the pack what to draw and says nothing to a
/// person: `avsal_comms`, `MalTrident`.
pub(super) fn is_key(name: &str) -> bool {
    let camel = |pair: &[u8]| pair[0].is_ascii_lowercase() && pair[1].is_ascii_uppercase();
    name.is_ascii()
        && !name.contains(' ')
        && (name.contains(['_', '/', ':', '.'])
            || !name.contains(char::is_uppercase)
            || name.as_bytes().windows(2).any(camel))
}

// --- files -------------------------------------------------------------------------

/// A rule as its file says it.
struct Said<'t> {
    rule: Rule,
    way: Way<'t>,
}

enum Way<'t> {
    /// The value of a setting: where it is, the pattern in it as Java has it,
    /// and what goes before that.
    Setting(Range<usize>, String, &'static str),
    /// A name a case of an item definition is for, its only words, and
    /// whether it is in a list.
    Case(Value<'t>, Option<Value<'t>>, bool),
}

impl Said<'_> {
    /// Let it take `names` too: what goes where in its file.
    fn with(&self, names: &BTreeSet<&str>) -> (Range<usize>, String) {
        match &self.way {
            Way::Setting(at, own, flags) => {
                let mut value = format!("regex:{flags}(?:{own}");
                for name in names {
                    value.push('|');
                    name.chars().for_each(|c| spell(&mut value, c));
                }
                value.push(')');
                (at.clone(), value)
            }
            Way::Case(name, words, listed) => {
                let mut all = name.raw().to_owned();
                for new in names {
                    let Some(words) = words else { break };
                    let mut other = name.raw().to_owned();
                    let mut token = String::new();
                    words.write_token(&mut token, new);
                    let at = words.range().start - name.start;
                    other.replace_range(at..at + words.raw().len(), &token);
                    all = all + ", " + &other;
                }
                if !listed {
                    all = format!("[{all}]");
                }
                (name.range(), all)
            }
        }
    }
}

fn read<'t>(name: &str, text: &'t str) -> Vec<Said<'t>> {
    if name.ends_with(".properties") {
        let settings = settings(text).into_iter();
        return settings
            .filter_map(|(key, at)| {
                let subject = Subject::asked(&key, name)?;
                Some(setting(subject, text, at))
            })
            .collect();
    }
    let mut cases = Vec::new();
    if text.contains("custom_name") || text.contains("item_name") || text.contains("lore") {
        // What a broken one says before its end still holds.
        if let Ok(model) = value::parse_json(text, 0) {
            let _ = by_name(model, &mut cases);
        }
    }
    cases
}

/// The settings of a property file, and where the value of each is.
fn settings(text: &str) -> Vec<(String, Range<usize>)> {
    let mut settings = Vec::new();
    let mut next = 0;
    while next < text.len() {
        let line = |from: usize| {
            let end = text[from..].find('\n').map_or(text.len(), |end| from + end);
            from..end
        };
        let first = line(next);
        let start = first.end - text[first.clone()].trim_start().len();
        next = first.end + 1;
        if text[start..].starts_with(['#', '!']) || start == first.end {
            continue;
        }
        let mut end = first.end;
        // With a backslash at its end it goes on in the next line.
        while next < text.len() && {
            let own = text[start..end].trim_end_matches('\r');
            (own.len() - own.trim_end_matches('\\').len()) % 2 == 1
        } {
            end = line(next).end;
            next = end + 1;
        }
        let own = text[start..end].trim_end();
        let mut between = None;
        let mut chars = own.char_indices();
        while let Some((at, c)) = chars.next() {
            match c {
                '\\' => _ = chars.next(),
                '=' => {
                    between = Some(at);
                    break;
                }
                // CIT Resewn has names with one in them.
                ':' => between = between.or(Some(at)),
                _ => {}
            }
        }
        let Some(between) = between else { continue };
        let value = own[between + 1..].trim_start();
        let end = start + own.len();
        settings.push((unescape(own[..between].trim_end()), end - value.len()..end));
    }
    settings
}

fn setting<'t>(subject: Subject, text: &str, at: Range<usize>) -> Said<'t> {
    let raw = &text[at.clone()];
    let says = unescape(raw);
    let own = says.trim_start_matches('!');
    let (own, whole) = match own.strip_prefix("raw:") {
        Some(own) => (own, false),
        None => (own, own.len() == says.len()),
    };
    let kind = own.split_once(':').map_or("", |(kind, _)| kind);
    let written = |from: usize| own[from..].chars();
    let mut pattern = String::new();
    match kind {
        // Its backslashes are the file's.
        "regex" | "iregex" => {
            let at = raw.find("regex").unwrap_or_default();
            pattern.push_str(raw[at..].split_once(':').map_or("", |(_, own)| own));
        }
        "pattern" | "ipattern" => {
            let mut chars = written(kind.len() + 1);
            while let Some(c) = chars.next() {
                match c {
                    '*' => pattern.push_str(".*"),
                    '?' => pattern.push('.'),
                    '\\' => spell(&mut pattern, chars.next().unwrap_or(c)),
                    _ => spell(&mut pattern, c),
                }
            }
        }
        _ => written(0).for_each(|c| spell(&mut pattern, c)),
    }
    let flags = if kind.starts_with('i') { "(?iu)" } else { "" };
    let takes = Regex::new(&format!(r"\A{flags}(?:{})\z", unescape(&pattern))).ok();
    Said {
        rule: Rule {
            subject,
            holds: whole && takes.is_some(),
            takes: Takes::Like(takes, says),
        },
        way: Way::Setting(at, pattern, flags),
    }
}

/// What a property file means by `raw`: `\u00a7` is one letter.
fn unescape(raw: &str) -> String {
    let mut units: Vec<u16> = Vec::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        let c = match (c, chars.clone().next()) {
            ('\\', Some(escaped)) => {
                chars.next();
                match escaped {
                    'u' => {
                        let digits: String = chars.by_ref().take(4).collect();
                        units.extend(u16::from_str_radix(&digits, 16));
                        continue;
                    }
                    '\r' | '\n' => {
                        chars = chars.as_str().trim_start().chars();
                        continue;
                    }
                    'n' => '\n',
                    't' => '\t',
                    'r' => '\r',
                    'f' => '\x0c',
                    _ => escaped,
                }
            }
            _ => c,
        };
        units.extend_from_slice(c.encode_utf16(&mut [0; 2]));
    }
    String::from_utf16_lossy(&units)
}

/// Write `c` for a pattern in a property file to take as it is. Those who
/// read them take different numbers of backslashes away, so there are none
/// but those of the letters such a file can't have.
fn spell(out: &mut String, c: char) {
    let written = match c {
        '$' | '.' | '|' | '?' | '*' | '+' | '(' | ')' | '{' | '}' => write!(out, "[{c}]"),
        '\\' | '^' | '[' | ']' => write!(out, "."),
        ' '..='~' => write!(out, "{c}"),
        _ => {
            let mut units = [0; 2];
            let mut units = c.encode_utf16(&mut units).iter();
            units.try_for_each(|unit| write!(out, "\\u{unit:04x}"))
        }
    };
    written.expect("a string takes everything");
}

/// The cases of a choice by name: `{"property": "component", "component":
/// "custom_name", "cases": [{"when": "Golden Key", "model": …}]}`, which may
/// be inside another choice.
fn by_name<'t>(node: Value<'t>, found: &mut Vec<Said<'t>>) -> Parse<()> {
    node.items(|item| by_name(item, found))?;
    let [component, cases] = node.fields(["component", "cases"])?;
    let component = component.map(Value::text).transpose()?.flatten();
    let subject = component.and_then(|id| match id.strip_prefix("minecraft:").unwrap_or(&id) {
        "custom_name" | "item_name" => Some(Subject::Name),
        "lore" => Some(Subject::Lore),
        _ => None,
    });
    node.members(|key, value| match key.as_ref() {
        "cases" if subject.is_some() => Ok(()),
        _ => by_name(value, found),
    })?;
    let Some((cases, subject)) = cases.zip(subject) else {
        return Ok(());
    };
    cases.items(|case| {
        let [when, model] = case.fields(["when", "model"])?;
        if let Some(when) = when {
            // A list is any of them.
            match when.kind {
                Kind::List => when.items(|name| {
                    found.push(named(name, subject, true)?);
                    Ok(())
                })?,
                _ => found.push(named(when, subject, false)?),
            }
        }
        model.map_or(Ok(()), |model| by_name(model, found))
    })
}

fn named<'t>(name: Value<'t>, subject: Subject, listed: bool) -> Parse<Said<'t>> {
    let mut whole = String::new();
    let mut words = Vec::new();
    component::visit(name, &mut |part: Value<'t>, _| {
        let text = part.text()?.unwrap_or_default();
        if !text.is_empty() {
            words.push(part);
        }
        whole.push_str(&text);
        Ok(())
    })?;
    // The game compares the pieces too, so another name has to be in as many.
    let words = match words.as_slice() {
        [only] => Some(*only),
        _ => None,
    };
    Ok(Said {
        rule: Rule {
            subject,
            takes: Takes::Only(whole),
            holds: words.is_some(),
        },
        way: Way::Case(name, words, listed),
    })
}

// --- both names --------------------------------------------------------------------

/// Every name, title and line of lore that changes, and what it becomes.
fn renamed(answers: &Answers) -> Vec<(Subject, String, String)> {
    let names = answers.names.iter().flat_map(|(name, new)| {
        let new = new.iter().flatten();
        new.map(|new| (Subject::Name, name.clone(), new.clone()))
    });
    let units = answers.units.iter().filter_map(|(unit, answers)| {
        let subject = Subject::of(unit.class)?;
        Some(answers.iter().flatten().flat_map(move |answer| {
            let lines = unit.lines.iter().zip(answer);
            lines.map(move |(line, new)| (subject, plain(line), new.said(line)))
        }))
    });
    let renamed = names.chain(units.flatten());
    renamed.filter(|(_, old, new)| old != new).collect()
}

/// Put into `packs` the files whose rules go by what changes with `answers`,
/// to take its old name and its new one.
pub(super) fn both_names(
    save: &Save,
    scanned: &Scanned,
    answers: &Answers,
    packs: &mut PackFiles,
) -> Result<(), String> {
    let rules = &scanned.resources.rules;
    if rules.all.is_empty() {
        return Ok(());
    }
    let renamed = renamed(answers);
    let mut files: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (subject, old, _) in &renamed {
        for (file, _) in rules.of(*subject, old) {
            let (pack, member) = &rules.files[*file];
            files.entry(pack).or_default().insert(member);
        }
    }
    let unreadable = |path: &str, error: io::Error| format!("{path}: {error}");
    if let Some(index) = scan::resources(save) {
        let path = save.files[index].path.as_str();
        if let Some(members) = files.remove(path) {
            let bytes = save.reader().pack(index);
            let mut pack = bytes
                .and_then(scan::open_pack)
                .map_err(|error| unreadable(path, error))?;
            put(path, &mut pack, members, &renamed, packs)
                .map_err(|error| unreadable(path, error))?;
        }
    }
    for (path, mut pack) in save.beside() {
        if let Some(members) = files.remove(path.as_str()) {
            put(&path, &mut pack, members, &renamed, packs)
                .map_err(|error| unreadable(&path, error))?;
        }
    }
    Ok(())
}

fn put<R: Read + Seek>(
    path: &str,
    pack: &mut ZipArchive<R>,
    members: BTreeSet<&str>,
    renamed: &[(Subject, String, String)],
    packs: &mut PackFiles,
) -> io::Result<()> {
    for member in members {
        let Some(index) = pack.index_for_name(member) else {
            continue;
        };
        let bytes = scan::read_member(pack, index)?;
        // One in another encoding has no rule that takes more.
        let Ok(mut text) = String::from_utf8(bytes) else {
            continue;
        };
        let mut edits = Vec::new();
        for said in read(member, &text).iter().filter(|said| said.rule.holds) {
            let Rule { subject, takes, .. } = &said.rule;
            let names = renamed
                .iter()
                .filter(|(of, old, new)| of == subject && takes.has(old) && !takes.has(new));
            let names: BTreeSet<&str> = names.map(|(.., new)| new.as_str()).collect();
            if !names.is_empty() {
                edits.push(said.with(&names));
            }
        }
        if edits.is_empty() {
            continue;
        }
        edits.sort_by_key(|(at, _)| at.start);
        for (at, new) in edits.into_iter().rev() {
            text.replace_range(at, &new);
        }
        packs.insert(member_path(path, member), text.into_bytes());
    }
    Ok(())
}
