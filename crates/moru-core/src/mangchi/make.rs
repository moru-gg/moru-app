//! Makes the file of the rows of a job, and tells which of them the mod would
//! not show in the pack they are of.

use std::borrow::Cow;
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use rayon::prelude::*;
use serde::Serialize;
use serde_json::Value;

use super::installed::{Installed, is_text_in_line};
use super::join::{Joined, Left};
use super::kind::{self, By, Kind};
use super::pictures::PicturePlace;
use super::{Row, Rows, Texts, Translation, WordPlace, is_namespace, pages, text};
use crate::archive;
use crate::handlers::{Handler, handler_for, suffix};
use crate::jar::code_text;
use crate::language_folder::is_from_jar;
use crate::lock::{Origin, hash};
use crate::output::{
    FileOutput, LineOf, OutputConfig, Route, asset_relative, below_assets, replace_locale_in_path,
    route_for, whole_texts,
};
use crate::parsers;
use crate::quality::is_answer;
use crate::script::has_letter_of;
use crate::structured::datapack::component::may_lead_into;
use crate::structured::{self, datapack, ended, ftb, other, said};

/// What becomes of the rows of a file.
#[derive(Debug, PartialEq, Eq)]
enum Goes {
    /// By their keys into the lines of a namespace.
    Lines(String),
    /// As a page of a namespace.
    Page { namespace: String, path: String },
    /// By the names FTB Quests has for them.
    Quests,
    /// By what they say.
    Texts(By),
    /// Into a picture, or not at all.
    Nowhere,
}

impl Goes {
    fn of(config: &OutputConfig, file: &FileOutput) -> Self {
        let path = file.source_path.as_str();
        if file.source.keys().any(|key| is_from_jar(key)) {
            return Goes::Texts(By::Heard);
        }
        let Some((kind, by)) = kind::by(path) else {
            return Goes::Nowhere;
        };
        match kind {
            Kind::Pictures => Goes::Nowhere,
            Kind::Language => {
                let own = below_assets(path).and_then(|path| path.split('/').next());
                let mut names = [own, Some(&file.namespace)].into_iter().flatten();
                let name = names.find_map(|name| {
                    let name = name.to_lowercase();
                    is_namespace(&name).then_some(name)
                });
                name.map_or(Goes::Texts(By::Heard), Goes::Lines)
            }
            _ if by == By::Page => page(config, path).unwrap_or(Goes::Texts(By::Heard)),
            Kind::Quests if handler_for(path) == Some(Handler::FtbQuests) => Goes::Quests,
            _ => Goes::Texts(by),
        }
    }
}

/// Whether the file at `path` is a page that has another beside it in the
/// language it goes into.
pub(super) fn is_page(path: &str, from: &str, to: &str) -> bool {
    let mut config = OutputConfig::new("", "");
    config.source_locale = from.to_owned();
    config.target_locale = to.to_owned();
    page(&config, path).is_some()
}

/// The place of the translation of a page.
fn page(config: &OutputConfig, path: &str) -> Option<Goes> {
    let there = asset_relative(config, path).or_else(|| {
        // Books of a mod are in its `data` until 1.19, and those of a modpack
        // in the game folder.
        let member = archive::split_member(path).map_or(path, |(_, member)| member);
        let there = match member.strip_prefix("data/") {
            Some(there) => there.to_owned(),
            None if member.starts_with("patchouli_books/") => format!("patchouli/{member}"),
            None => return None,
        };
        let (from, to) = (&config.source_locale, &config.target_locale);
        Some(replace_locale_in_path(&there, from, to, false))
    })?;
    let there = there.to_lowercase();
    pages::original(&there, &config.target_locale.to_lowercase())?;
    let (namespace, path) = there.split_once('/')?;
    is_namespace(namespace).then(|| Goes::Page {
        namespace: namespace.to_owned(),
        path: path.to_owned(),
    })
}

/// How late the game reads the file: what a modpack says goes over the mods,
/// and a pack somebody puts on over both.
fn layer(path: &str) -> u8 {
    match path {
        _ if path.starts_with("mods/") => 0,
        _ if path.starts_with("resourcepacks/") => 2,
        _ => 1,
    }
}

fn read(config: &OutputConfig, path: &str) -> Option<Vec<u8>> {
    let root = Path::new(&config.modpack_root);
    archive::read_path_over(root, path, config.overlay.as_deref()).ok()
}

fn source_text(config: &OutputConfig, file: &FileOutput) -> Option<String> {
    read(config, &file.source_path).map(|bytes| crate::text::decode(&bytes))
}

impl Translation {
    /// The translation of a modpack out of the rows an export of it is made
    /// of. Its pictures come with [`Translation::add_picture`].
    pub fn of(config: &OutputConfig, files: &[FileOutput]) -> Self {
        let files = files.iter().filter(|file| !file.fresh.is_empty());
        let files = files.map(|file| (file, Goes::of(config, file)));
        let mut files: Vec<(&FileOutput, Goes)> = files.collect();
        // The file the game reads last has the first word, and before all what
        // the mod knows by more than its words.
        files.sort_by_key(|(file, goes)| {
            let is_heard = *goes == Goes::Texts(By::Heard);
            (is_heard, Reverse(layer(&file.source_path)))
        });
        let files = files.into_par_iter();
        let parts: Vec<Part> = files
            .map(|(file, goes)| Part::of(config, file, goes))
            .collect();
        let mut all = Translation {
            game: config.minecraft_version.clone(),
            ..Translation::default()
        };
        let mut bare = Vec::with_capacity(parts.len());
        let mut same = Vec::with_capacity(parts.len());
        for part in parts {
            all.add(part.made);
            bare.push(part.bare);
            same.push(part.same);
        }
        for (hash, text) in bare.into_iter().chain(same).flatten() {
            all.shown.entry(hash).or_insert(text);
        }
        all
    }
}

/// What the rows of one file make.
#[derive(Default)]
struct Part {
    made: Translation,
    /// More for `shown`: texts without their colours. Many mods make styles of
    /// those, and then ask for the words alone.
    bare: BTreeMap<u64, String>,
    /// And those whose answer is the text itself, the name of a mod for
    /// example. Nothing changes on the screen, but whoever counts knows that
    /// nobody has to translate them any more.
    same: BTreeMap<u64, String>,
}

impl Part {
    fn of(config: &OutputConfig, file: &FileOutput, goes: Goes) -> Self {
        let mut part = Part::default();
        match goes {
            Goes::Lines(namespace) => {
                let lang = lines(config, file);
                if !lang.is_empty() {
                    part.texts(namespace).lang = lang;
                }
            }
            Goes::Page { namespace, path } => {
                if let Some(text) = page_text(config, file) {
                    if !file.source_path.starts_with("mods/") {
                        let own = part.made.own.entry(namespace.clone()).or_default();
                        own.insert(path.clone());
                    }
                    part.texts(namespace).pages.insert(path, text);
                }
                // Some mods take their own language files straight out of their
                // jar, where no page of ours can be.
                if handler_for(&file.source_path) == Some(Handler::Language) {
                    part.add_texts(config, file, By::Heard, |_| true);
                }
            }
            Goes::Quests => part.add_quests(config, file),
            Goes::Texts(by) => part.add_texts(config, file, by, |_| true),
            Goes::Nowhere => {}
        }
        part
    }

    fn texts(&mut self, namespace: String) -> &mut Texts {
        self.made.mods.entry(namespace).or_default()
    }

    /// The titles and descriptions of a quest book by the names the book has
    /// for them, and the rest of it by what it says.
    fn add_quests(&mut self, config: &OutputConfig, file: &FileOutput) {
        let path = &file.source_path;
        let read = read(config, path).and_then(|original| {
            let said = structured::apply(
                Handler::FtbQuests,
                path,
                &original,
                &file.full,
                &file.source,
            );
            let said = ftb::keys::lines(path, &said.ok()?.contents).ok()?;
            Some((ftb::keys::lines(path, &original).ok()?, said))
        });
        // FTB Quests shows nothing of a file it can't read either.
        let Some((lines, said)) = read else { return };
        let list = |key: &str| key.rsplit_once('.').map_or("", |(list, _)| list).to_owned();
        let told = said.iter().filter(|line| line.place.ends_with(']'));
        let told = told.filter(|line| has_letter_of(&config.target_locale, &line.text));
        let told: HashSet<String> = told.map(|line| list(&line.key)).collect();
        let of_text = whole_texts(file, |_| false);
        for (line, said) in lines.iter().zip(&said) {
            let text = text::without_extra_backslashes(&text::clean(&said.text));
            let is_same = line.text == said.text;
            // A name like "- SteamVR" stays the same. Left out of a list, it
            // would look to the mod like a line that came later.
            let stays = told.contains(&list(&line.key)) && text::has_words(&text);
            if text.is_empty() || is_same && !stays {
                let is_answered = file.fresh.contains_key(&line.place);
                if is_answered && is_answer(&config.target_locale, &line.text, &line.text) {
                    self.same.insert(hash(line.text.as_bytes()), text);
                }
                continue;
            }
            let of_text = of_text.get(line.place.as_str());
            let mut rows = rows(file, &line.place, text, of_text);
            // What a component is as a whole nobody asks for.
            let is_known = !is_same && text::component(&line.text).is_none();
            for row in &mut rows {
                row.corrects = false;
                row.text = text::without_extra_backslashes(&row.text);
                if of_text.is_none() {
                    row.source = is_known.then(|| hash(line.text.as_bytes()));
                }
            }
            self.made.quests.insert(line.key.clone(), rows);
        }
        let known: HashSet<&str> = lines.iter().map(|line| line.place.as_str()).collect();
        // The texts in a component have rows of their own.
        self.add_texts(config, file, By::Text, |key| !known.contains(key));
    }

    /// Texts the game has no key for, by what they were.
    fn add_texts(
        &mut self,
        config: &OutputConfig,
        file: &FileOutput,
        by: By,
        is_one: impl Fn(&str) -> bool,
    ) {
        let refused = refused(file);
        let of_text = whole_texts(file, |key| refused.contains(key));
        let speaker = speaker(&file.source_path);
        let is_page = other::is_page(&file.source_path, &file.source);
        for (key, translation) in &file.full {
            let Some(source) = file.source.get(key) else {
                continue;
            };
            if refused.contains(key) || !is_one(key) {
                continue;
            }
            let line = of_text.get(key.as_str());
            let whole = match line {
                Some(LineOf::Whole(whole)) => Some((&*whole.source, &*whole.translation)),
                _ => None,
            };
            // The game has a sentence line by line, and some mods as a whole.
            let rows = whole.into_iter().chain([(&**source, &**translation)]);
            for (source, translation) in rows.chain(broken(source, translation)) {
                let (source, translation) = (said(source), said(translation));
                let translation = match is_page {
                    true => ended(&source, &translation),
                    false => Cow::Borrowed(&*translation),
                };
                let (source, translation) = (&*source, &*translation);
                let said = text::clean(translation);
                let is_line = line.is_some() && translation != source;
                if !is_line && !has_letter_of(&config.target_locale, &said) {
                    if file.fresh.contains_key(key)
                        && is_answer(&config.target_locale, source, translation)
                    {
                        let as_it_is = text::clean(source);
                        self.same.insert(hash(source.as_bytes()), as_it_is);
                    }
                    continue;
                }
                let bare = text::uncoloured(source).zip(text::uncoloured(&said));
                let made_of = hash(source.as_bytes());
                let bare = bare.map(|(source, said)| (hash(source.as_bytes()), said));
                if text::is_phrase(source) {
                    if let Some(name) = &speaker {
                        let lines = &mut self.texts(name.clone()).lang;
                        lines.insert(
                            code_text::key(name, source),
                            vec![without_source(said.clone())],
                        );
                    }
                } else if by == By::Heard
                    && let Some(place) = datapack::word_place(&file.source_path, key)
                {
                    let words = self.made.words.entry(place).or_default();
                    words.insert(made_of);
                    words.extend(bare.as_ref().map(|(hash, _)| *hash));
                }
                if let Some((hash, said)) = bare {
                    self.bare.entry(hash).or_insert(said);
                }
                self.made.shown.entry(made_of).or_insert(said);
            }
        }
        if by == By::Heard {
            for (_, pair) in on_signs(file) {
                let pairs = self.made.words.entry(WordPlace::Sign).or_default();
                pairs.insert(hash(pair.as_bytes()));
            }
        }
    }
}

/// The lines of a text that has `\n` written in it, where some mods break it.
fn broken<'t>(source: &'t str, translation: &'t str) -> Vec<(&'t str, &'t str)> {
    let lines = |text: &'t str| text.split("\\n").map(str::trim);
    let is_same = lines(source).count() == lines(translation).count();
    match source.contains("\\n") && is_same {
        true => lines(source).zip(lines(translation)).collect(),
        false => Vec::new(),
    }
}

/// The words by themselves on the signs of a building, by their keys, each with
/// a line beside it. The game reads one line after the other, and what nobody
/// could tell from a player's word it can tell from two lines of his.
fn on_signs(file: &FileOutput) -> Vec<(&str, String)> {
    let lines = file.source.iter();
    let lines = lines.filter_map(|(key, text)| Some((side_of_sign(key)?, key, text)));
    let lines: Vec<(&str, &String, &String)> = lines.collect();
    let mut found = Vec::new();
    for two in lines.windows(2) {
        let [(side, one, text), (other_side, other, next)] = two else {
            continue;
        };
        let pair = format!("{text}\n{next}");
        if side == other_side && text::is_phrase(&pair) {
            for (key, text) in [(one, text), (other, next)] {
                if !text::is_phrase(text) {
                    found.push((key.as_str(), pair.clone()));
                }
            }
        }
    }
    found
}

/// `sign.7.front` of `sign.7.front.2.0001`, and `sign.7.` of `sign.7.Text3.0001`
/// from before a sign had two sides.
fn side_of_sign(key: &str) -> Option<&str> {
    let block = key.strip_prefix("sign.")?.find('.')? + "sign.".len() + 1;
    let line = &key[block..];
    let side = line.find('.').filter(|_| !line.starts_with("Text"));
    Some(&key[..block + side.unwrap_or(0)])
}

/// The rows for the line at `key`: what it says, and before that the whole
/// sentence for the first line of one.
fn rows(file: &FileOutput, key: &str, said: String, line: Option<&LineOf<'_>>) -> Vec<Row> {
    // What somebody wrote goes over what the mod says, as it does in the
    // resource pack.
    let origin = file.origins.get(key).map(|(origin, _)| *origin);
    let corrects = matches!(origin, Some(Origin::Hand | Origin::Review));
    let row = |text, source: Option<&str>| Row {
        text,
        source: source.map(|source| hash(source.as_bytes())),
        corrects,
    };
    match line {
        Some(LineOf::Whole(whole)) => vec![
            row(text::clean(&whole.translation), Some(&whole.source)),
            row(said, None),
        ],
        Some(LineOf::Rest) => vec![row(said, None)],
        Some(LineOf::Torn) | None => {
            vec![row(said, file.source.get(key).map(String::as_str))]
        }
    }
}

/// The row of a text whose original is in its key, or that nobody knows the
/// original of.
fn without_source(text: String) -> Row {
    Row {
        text,
        source: None,
        corrects: false,
    }
}

fn lines(config: &OutputConfig, file: &FileOutput) -> Rows {
    let of_text = whole_texts(file, |_| false);
    let unread = unread_parts(config, file);
    // The overrides have the whole file. What was there in this language
    // before may be from a pack that nobody else has.
    let is_whole = route_for(&file.source_path) == Route::Override;
    let all = if is_whole { &file.full } else { &file.fresh };
    // In a file of lines a break is `\n`, as it is written there, unless it
    // says that this is an escape.
    let has_breaks = || all.values().any(|text| text.contains('\n'));
    let has_escapes = || {
        source_text(config, file)
            .is_some_and(|text| parsers::lang::has_parse_escapes_directive(&text))
    };
    let is_plain = suffix(&file.source_path) == ".lang" && has_breaks() && !has_escapes();
    let mut lines = Rows::new();
    for (key, translation) in all {
        let (name, mut said) = (text::clean(key), text::clean(translation));
        let is_new = file.fresh.contains_key(key);
        let source = file.source.get(key);
        let says_it = match source {
            Some(source) if is_new => is_answer(&config.target_locale, source, translation),
            source => source != Some(translation),
        };
        if name.is_empty() || said.is_empty() || unread.contains(key) || !says_it {
            continue;
        }
        if is_plain {
            said = said.replace('\n', "\\n");
        }
        if is_new && !code_text::is_key(key) {
            lines.insert(name, rows(file, key, said, of_text.get(key.as_str())));
        } else if !is_new || has_letter_of(&config.target_locale, &said) {
            lines.insert(name, vec![without_source(said)]);
        } else if let Some(source) = source {
            // As in `Part::same`.
            lines.insert(name, vec![without_source(text::clean(source))]);
        }
    }
    lines
}

/// The rows in a line of coloured parts that the mod does not read there, such
/// as what the mouse shows over one.
fn unread_parts(config: &OutputConfig, file: &FileOutput) -> HashSet<String> {
    let may_be_one = |key: &String| may_lead_into(key) && !is_text_in_line(key);
    let may_have_some = file.fresh.keys().any(may_be_one);
    let source = may_have_some.then(|| source_text(config, file)).flatten();
    let parts = source.map(|source| parsers::json::component_parts(&source));
    let parts = parts.into_iter().flatten();
    parts.filter(|key| !is_text_in_line(key)).collect()
}

/// The whole page in the other language, `None` when nothing in it is.
fn page_text(config: &OutputConfig, file: &FileOutput) -> Option<String> {
    let path = &file.source_path;
    let (original, handler) = (read(config, path)?, handler_for(path)?);
    let page = if handler == Handler::Language {
        parsers::json::dump_text(&crate::text::decode(&original), &file.full)
    } else {
        let written = structured::apply(handler, path, &original, &file.full, &file.source).ok()?;
        if written.taken == 0 {
            return None;
        }
        crate::text::decode(&written.contents)
    };
    if !path.ends_with(".json") {
        return Some(text::clean(&page));
    }
    // One page that is broken closes the whole book.
    let mut page: Value = serde_json::from_str(&page).ok()?;
    clean_strings(&mut page);
    Some(page.to_string())
}

fn clean_strings(value: &mut Value) {
    match value {
        Value::String(text) => *text = text::clean(text),
        Value::Array(items) => items.iter_mut().for_each(clean_strings),
        Value::Object(fields) => fields.values_mut().for_each(clean_strings),
        _ => {}
    }
}

/// The mod that has a language file in its `data`, for what it says from a
/// server. Those texts are the same in every pack.
fn speaker(path: &str) -> Option<String> {
    let (_, member) = archive::split_member(path)?;
    let (namespace, below) = member.strip_prefix("data/")?.split_once('/')?;
    let is_one = below.starts_with("lang/") && is_namespace(namespace);
    is_one.then(|| namespace.to_owned())
}

/// The rows of a file its writer would leave out.
fn refused(file: &FileOutput) -> HashSet<String> {
    let path = &file.source_path;
    let handler = structured::writer(path, &file.source);
    let refused =
        handler.map(|handler| structured::refused(handler, path, &file.full, &file.source));
    let refused = refused.into_iter().flatten();
    refused.map(|(key, _)| key).collect()
}

/// Why the mod would not show a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// It has no way to such a text.
    NoPlace,
    /// The file has as much as it takes, or the picture is too large to be
    /// drawn while somebody plays.
    NoRoom,
    /// It is a word by itself, where nothing tells it from somebody's own.
    OneWord,
    /// The mods in the pack have no such line or page.
    Missing,
    /// It is made of another text than the one that is there.
    Changed,
    /// The mod says it in this language itself.
    Own,
    /// `%s` and its kind do not fit.
    Values,
    /// It is no word, or an abbreviation that the mod has in this language too.
    Wordless,
}

impl From<Left> for Why {
    fn from(left: Left) -> Self {
        match left {
            Left::Missing => Why::Missing,
            Left::Changed => Why::Changed,
            Left::Own => Why::Own,
            Left::Values => Why::Values,
            Left::Wordless => Why::Wordless,
        }
    }
}

/// A row that the mod would not show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Unused {
    pub source_path: String,
    pub key: String,
    pub why: Why,
}

impl Installed {
    /// Which rows of `files` the mod would not show, with why. `translation`
    /// is what was made of them with `config`.
    pub fn unused(
        &self,
        config: &OutputConfig,
        files: &[FileOutput],
        translation: &Translation,
    ) -> Vec<Unused> {
        let joined = self.join(&[translation]);
        let unused = files.par_iter().map(|file| {
            let why = self.why_not(config, file, translation, &joined);
            let row = |(key, why)| Unused {
                source_path: file.source_path.clone(),
                key,
                why,
            };
            why.into_iter().map(row).collect::<Vec<_>>()
        });
        unused.flatten().collect()
    }

    fn why_not(
        &self,
        config: &OutputConfig,
        file: &FileOutput,
        translation: &Translation,
        joined: &Joined,
    ) -> Vec<(String, Why)> {
        let refused = refused(file);
        // Of a row that stays as it is, or that no file takes, nothing is
        // missed.
        let rows = file.fresh.iter().filter(|(key, said)| {
            let source = file.source.get(*key);
            !refused.contains(*key) && source.is_none_or(|source| source != *said)
        });
        let all = |why: Why| -> Vec<(String, Why)> {
            let rows = rows.clone();
            rows.map(|(key, _)| (key.clone(), why)).collect()
        };
        let each = |why: &dyn Fn(&str, &str) -> Option<Why>| -> Vec<(String, Why)> {
            let why = |(key, said): (&String, &String)| Some((key.clone(), why(key, said)?));
            rows.clone().filter_map(why).collect()
        };
        let has_letter = |said: &str| has_letter_of(&config.target_locale, said);
        match Goes::of(config, file) {
            Goes::Nowhere if kind::by(&file.source_path).is_none() => all(Why::NoPlace),
            Goes::Nowhere => match PicturePlace::of(&file.source_path) {
                Some(place) if translation.has_picture(&place) => Vec::new(),
                Some(_) => all(Why::NoRoom),
                None => all(Why::NoPlace),
            },
            Goes::Lines(namespace) => {
                let unread = unread_parts(config, file);
                let made = translation.mods.get(&namespace).map(|texts| &texts.lang);
                let english = self.english.get(&namespace);
                let shown = joined.lang.get(&namespace);
                let left = joined.left.get(&namespace);
                each(&|key, said| {
                    let is_code = code_text::is_key(key);
                    let there = english.and_then(|lines| lines.get(key));
                    if unread.contains(key) {
                        Some(Why::NoPlace)
                    } else if is_code && !has_letter(said) {
                        None
                    } else if made.is_none_or(|lines| !lines.contains_key(&text::clean(key))) {
                        Some(Why::NoRoom)
                    } else if !is_code
                        && there.is_some_and(|there| Some(there) != file.source.get(key))
                    {
                        // The line may well have the translation of another
                        // file.
                        Some(Why::Changed)
                    } else if let Some(left) = left.and_then(|left| left.get(key)) {
                        Some(Why::from(*left))
                    } else {
                        let is_there = shown.is_some_and(|lines| lines.contains_key(key));
                        (!is_there).then_some(Why::Missing)
                    }
                })
            }
            Goes::Page { namespace, path } => {
                let made = translation.mods.get(&namespace);
                let left = joined.left.get(&namespace);
                match left.and_then(|left| left.get(&path)) {
                    _ if made.is_none_or(|texts| !texts.pages.contains_key(&path)) => {
                        all(Why::NoRoom)
                    }
                    Some(left) => all(Why::from(*left)),
                    None => Vec::new(),
                }
            }
            goes @ (Goes::Quests | Goes::Texts(_)) => {
                let is_heard = goes == Goes::Texts(By::Heard);
                let signs = translation.words.get(&WordPlace::Sign);
                let on_signs = signs.filter(|_| is_heard).map(|pairs| {
                    let known = on_signs(file).into_iter();
                    let known = known.filter(|(_, pair)| pairs.contains(&hash(pair.as_bytes())));
                    known.map(|(key, _)| key).collect::<HashSet<_>>()
                });
                let is_known = |key: &str, hash| {
                    let place = datapack::word_place(&file.source_path, key);
                    let words = place.and_then(|place| translation.words.get(&place));
                    words.is_some_and(|words| words.contains(&hash))
                        || on_signs.as_ref().is_some_and(|keys| keys.contains(key))
                };
                each(&|key, said| {
                    let source = structured::said(file.source.get(key)?);
                    let made_of = hash(source.as_bytes());
                    if !has_letter(said) {
                        None
                    } else if is_heard && !text::is_phrase(&source) && !is_known(key, made_of) {
                        Some(Why::OneWord)
                    } else {
                        (!joined.shown.contains_key(&made_of)).then_some(Why::Missing)
                    }
                })
            }
        }
    }
}
