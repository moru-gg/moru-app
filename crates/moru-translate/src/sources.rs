//! The glossary and persistent translation memory used by one run.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use moru_core::batching::Entries;
use moru_core::entry::{EntryAction, classify_entry};
pub use moru_core::glossary::filter::IndexedTerms as StaticTerms;
use moru_core::glossary::harvest::{Harvest, translated_term};
use moru_core::glossary::miner::clean_text;
use moru_core::glossary::one_word::{Place, Said, confined, is_one_word, numbers, reach, tokens};
use moru_core::glossary::store::RunGlossary;
use moru_core::glossary::{LangPair, TermOrigin, TermRule, key_scope_covers, vanilla};
use moru_core::placeholder::plain;
use moru_core::quality::{Mention, mention, says, says_all};
use moru_core::tm::{
    LOCAL_ORIGIN, MANUAL_ORIGIN, REVIEWED_ORIGIN, SHARED_VERSION, Tm, TmError, TmRow,
};
use sha2::{Digest, Sha256};

use crate::terms::propose::owner;

/// Only unanimous name translations in the installed pack become bindings.
/// The user's and the community's glossary aliases have first refusal.
pub fn harvest_into(rules: &mut Vec<TermRule>, files: &[crate::LaneFile], target_locale: &str) {
    let harvested = harvested_rules(rules, Vec::new(), files, target_locale, || false);
    rules.extend(harvested.expect("not stopped"));
}

/// The rules the pack's own translations give, and what `learned`, words the
/// person's other packs have a name for, may say in this one. The pack's own
/// word for something comes first.
///
/// No partial harvest is published on stop. Missing target keys can never
/// be reusable names, so only iterate installed translations.
pub fn harvested_rules<'a>(
    rules: &[TermRule],
    learned: Vec<TermRule>,
    files: impl IntoIterator<Item = &'a crate::LaneFile>,
    target_locale: &str,
    stop: impl Fn() -> bool,
) -> Option<Vec<TermRule>> {
    let files: Vec<&crate::LaneFile> = files.into_iter().collect();
    let mut known = HashSet::with_capacity(rules.len());
    for rule in rules {
        if stop() {
            return None;
        }
        known.extend(
            std::iter::once(&rule.source)
                .chain(&rule.aliases)
                .map(|s| s.to_lowercase()),
        );
    }
    let learned: Vec<TermRule> = learned
        .into_iter()
        .filter(|rule| !known.contains(&rule.source.to_lowercase()))
        .collect();
    let mut harvest = Harvest::new(known);
    for file in &files {
        if stop() {
            return None;
        }
        for (key, target) in &file.existing {
            if stop() {
                return None;
            }
            if let Some(source) = file.source.get(key)
                && let Some(term) = translated_term(target_locale, key, source, target)
            {
                harvest.observe(term, &file.namespace);
            }
        }
    }
    let mut names = harvest.finish(&stop)?;
    for (rule, _) in &mut names {
        rule.from_mod = true;
    }
    if !learned.is_empty() {
        let own: HashSet<String> = names.iter().map(|(r, _)| r.source.to_lowercase()).collect();
        let theirs = learned.into_iter();
        let theirs = theirs.filter(|rule| !own.contains(&rule.source.to_lowercase()));
        names.extend(theirs.map(|rule| (rule, BTreeSet::new())));
    }
    confined(names, said(&files, target_locale), stop)
}

/// What the pack of `files` says, and which rows still want a translation.
pub(crate) fn said<'a>(
    files: &'a [&'a crate::LaneFile],
    target_locale: &'a str,
) -> impl Iterator<Item = Said<'a>> + Clone {
    files.iter().flat_map(move |file| {
        let by = match file.namespace.as_str() {
            "" => owner(&file.path),
            namespace => namespace,
        };
        file.source.iter().map(move |(key, text)| {
            let existing = file.existing.get(key).map(String::as_str);
            let action = classify_entry(target_locale, key, text, existing);
            Said {
                by,
                key: (action == EntryAction::Translate).then_some(key.as_str()),
                text,
            }
        })
    })
}

/// The rules a batch is prompted with and validated against.
pub trait TermSource: Send + Sync {
    fn index(&self, pair: &LangPair) -> Option<&StaticTerms>;

    /// Every rule of the pair, prompted or not: a run's own names never bind
    /// a surface one of them covers. The prompted rules unless a source
    /// keeps more.
    fn known(&self, pair: &LangPair) -> Option<&StaticTerms> {
        self.index(pair)
    }
}

impl TermSource for StaticTerms {
    fn index(&self, _: &LangPair) -> Option<&StaticTerms> {
        Some(self)
    }
}

impl TermSource for RunGlossary {
    fn index(&self, pair: &LangPair) -> Option<&StaticTerms> {
        (*pair == self.pair).then(|| self.index())
    }

    fn known(&self, pair: &LangPair) -> Option<&StaticTerms> {
        (*pair == self.pair).then(|| RunGlossary::known(self))
    }
}

/// Changes when rows are translated in another way, so that nobody gets a
/// text back that today's prompts and checks would not have made.
const TRANSLATED_BY: &str = "scenes 1";

/// The fingerprint of a whole glossary, as `moru.lock` has it.
pub fn glossary_version(rules: &[TermRule]) -> String {
    let mut lines = Vec::with_capacity(rules.len());
    for rule in rules {
        let mut aliases: Vec<&str> = std::iter::once(rule.source.as_str())
            .chain(rule.aliases.iter().map(String::as_str))
            .collect();
        aliases.sort_unstable();
        aliases.dedup();
        let mut line = aliases.join("|");
        line.push('@');
        line.push_str(&rule.key_scope.join(","));
        line.push('=');
        line.push_str(&rule.target);
        if let Some(note) = &rule.note {
            line.push('#');
            line.push_str(note);
        }
        lines.push(line);
    }
    lines.sort_unstable();
    fingerprint(TRANSLATED_BY, &lines)
}

fn fingerprint(first: &str, lines: &[String]) -> String {
    let mut digest = Sha256::new();
    digest.update(first);
    for (i, line) in lines.iter().enumerate() {
        if i != 0 {
            digest.update(b"\x1e");
        }
        digest.update(line);
    }
    let hash = digest.finalize();
    format!(
        "{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        hash[0], hash[1], hash[2], hash[3], hash[4], hash[5]
    )
}

/// The translation memory as one run uses it.
///
/// A line is remembered under how it was asked for, which is one for the
/// whole job, and under the names of the glossary that it mentions. Another
/// job with the same names in it finds it whatever else its glossary has.
/// With other names the line still answers when it says all of them.
#[derive(Debug)]
pub struct TmMemory {
    tm: Tm,
    terms: StaticTerms,
    /// How every version of this job begins.
    asked: String,
    outgrown: Outgrown,
}

/// Ends the version of a line that has a name the person decided: once it is
/// taken back, the line is no good.
pub const PERSONS: char = '!';

/// In the version of a line made since names of one word keep to their mod.
const SINCE: char = '+';

/// `tm_meta` key: what jobs before moru 3 called by one word, for whatever mod
/// a line was from: [`words_held`] by the pair of languages and the version
/// that lines of the job have together.
pub const WORDS_HELD: &str = "words_once_held";

/// By a word in lower case, what lines with it were told it is called, and
/// whether a mod says so; else a model did.
pub type WordsHeld = BTreeMap<String, BTreeMap<String, bool>>;

/// The names of one word that a job from before moru 3 held its lines to, by
/// every word it took for them. Only what it told its models kept a word from
/// being taken for another: the game's `Red`, a button, did not.
pub fn words_held(terms: &RunGlossary) -> WordsHeld {
    let own = terms.index().rules().iter();
    let own: HashSet<String> = own.map(|rule| rule.source.to_lowercase()).collect();
    let mut held = WordsHeld::new();
    let learned =
        |rule: &&TermRule| rule.origin == TermOrigin::Extracted && !rule.hint && is_one_word(rule);
    for rule in terms.rules().iter().filter(learned) {
        let word = rule.source.trim().to_lowercase();
        let forms = numbers(&word).into_iter();
        for form in forms.filter(|form| *form == word || !own.contains(form)) {
            let called = held.entry(form).or_default();
            *called.entry(rule.target.clone()).or_default() |= rule.from_mod;
        }
    }
    held
}

/// Words a remembered line may say because one mod's name for something was
/// everybody's once: `Red` as `레즈`, after a family of blocks.
#[derive(Debug, Default)]
struct Outgrown {
    held: BTreeMap<String, WordsHeld>,
    /// By the word in lower case.
    words: HashMap<String, Vec<Gone>>,
}

/// What a word was called and is not any more.
#[derive(Debug)]
struct Gone {
    called: String,
    /// The pack calls it something else; if not, nobody can say.
    otherwise: bool,
    /// The keys of the rows where a model's name for it still holds.
    own: Vec<String>,
}

impl Outgrown {
    /// Of the words lines were held to, those that the game and the mods of
    /// `files` do not call so: what most of them say is right, whoever said
    /// it first.
    fn new(held: BTreeMap<String, WordsHeld>, pair: &LangPair, files: &[&crate::LaneFile]) -> Self {
        let mut all = WordsHeld::new();
        for (word, renderings) in held.values().flatten() {
            let known = all.entry(word.clone()).or_default();
            for (called, of_mod) in renderings {
                *known.entry(called.clone()).or_default() |= of_mod;
            }
        }
        let decided = all
            .iter()
            .filter(|(_, called)| called.values().any(|of_mod| !of_mod));
        let decided: Vec<&str> = decided.map(|(word, _)| word.as_str()).collect();
        let places = reach(&decided, said(files, &pair.target), || false).expect("not stopped");
        let places: HashMap<&str, Place> = decided.into_iter().zip(places).collect();
        let mut heard: HashMap<String, HashMap<String, HashSet<&str>>> = HashMap::new();
        let mut hear = |source: &str, target: &str, by| {
            let word = clean_text(source).to_lowercase();
            if all.contains_key(&word) {
                let called = heard.entry(word).or_default();
                called.entry(clean_text(target)).or_default().insert(by);
            }
        };
        for file in files {
            for (key, target) in &file.existing {
                if let Some(source) = file.source.get(key)
                    && !source.trim().contains(' ')
                {
                    hear(source, target, file.namespace.as_str());
                }
            }
        }
        let of_game = vanilla::lang_file(&pair.source).zip(vanilla::lang_file(&pair.target));
        if let Some((source, target)) = &of_game {
            for (key, text) in source.iter().filter(|(_, text)| !text.contains(' ')) {
                if let Some(target) = target.get(key) {
                    hear(text, target, "minecraft");
                }
            }
        }
        let mut words: HashMap<String, Vec<Gone>> = HashMap::new();
        for (word, renderings) in &all {
            // `Player` says what `Players` are.
            let mut called: HashMap<&str, HashSet<&str>> = HashMap::new();
            for number in numbers(word) {
                for (rendering, by) in heard.get(&number).into_iter().flatten() {
                    if rendering.to_lowercase() != number {
                        called.entry(rendering).or_default().extend(by);
                    }
                }
            }
            let mods = |rendering: &str| called.get(rendering).map_or(0, HashSet::len);
            let gone = renderings.iter().filter_map(|(old, of_mod)| {
                let place = places.get(word.as_str()).filter(|_| !of_mod);
                if place.is_some_and(|place| place.everywhere) {
                    return None;
                }
                let others = called.keys().filter(|other| *other != old);
                let most = others.map(|other| mods(other)).max().unwrap_or(0);
                let own = mods(old);
                (own == 0 || most >= own).then(|| Gone {
                    called: old.clone(),
                    otherwise: most > 0,
                    own: place.map_or_else(Vec::new, |place| place.scope.clone()),
                })
            });
            let gone: Vec<Gone> = gone.collect();
            if !gone.is_empty() {
                words.insert(word.clone(), gone);
            }
        }
        Outgrown { held, words }
    }

    /// Whether `row`, a line made before, says one of them that none of
    /// `told`, the names for `key`, says today.
    fn has(&self, pair: &LangPair, key: &str, row: &TmRow, told: &[&TermRule]) -> bool {
        if self.words.is_empty() {
            return false;
        }
        let (seen, shown) = (plain(&row.source), plain(&row.target));
        // Of a line with a version of its own nobody knows the job.
        let job = self.held.get(&row.glossary_version);
        tokens(&seen).any(|word| {
            let lowered = word.to_lowercase();
            let of_job = |old: &&Gone| {
                job.is_none_or(|job| {
                    let held = job.get(&lowered);
                    held.is_some_and(|held| held.contains_key(&old.called))
                })
            };
            let old = self.words.get(&lowered).into_iter().flatten();
            old.filter(of_job).any(|old| {
                let sure = || {
                    let rule = TermRule::new(word, &old.called, TermOrigin::Extracted);
                    old.otherwise || mention(&pair.source, &seen, &rule) == Some(Mention::Firm)
                };
                !told.iter().any(|rule| rule.target == old.called)
                    && (old.own.is_empty() || !key_scope_covers(&old.own, key))
                    && says(&pair.target, &shown, &old.called)
                    && sure()
            })
        })
    }
}

impl TmMemory {
    /// `terms`: the run's glossary, without this run's own bindings.
    /// `style`: what the person set for the whole job
    /// ([`crate::prompt::style_directives`]).
    pub fn new(tm: Tm, terms: StaticTerms, style: &str) -> Self {
        TmMemory {
            tm,
            terms,
            asked: asked(style),
            outgrown: Outgrown::default(),
        }
    }

    /// The same for a job of the pack that `files` are of: only it can tell
    /// which lines have a word they should not have been told.
    pub fn in_pack<'a>(
        self,
        pair: &LangPair,
        files: impl IntoIterator<Item = &'a crate::LaneFile>,
    ) -> Self {
        let held = self.tm.get_meta(WORDS_HELD).ok().flatten();
        let held = held.and_then(|held| serde_json::from_str(&held).ok());
        let mut held: BTreeMap<String, BTreeMap<String, WordsHeld>> = held.unwrap_or_default();
        let outgrown = match held.remove(&pair.to_string()) {
            Some(held) if !held.is_empty() => {
                Outgrown::new(held, pair, &files.into_iter().collect::<Vec<_>>())
            }
            _ => Outgrown::default(),
        };
        TmMemory { outgrown, ..self }
    }

    /// The same for a glossary that has grown.
    pub(crate) fn with_terms(self, terms: StaticTerms) -> Self {
        TmMemory { terms, ..self }
    }

    pub fn tm(&self) -> &Tm {
        &self.tm
    }

    /// What the row `source` of `key` is remembered under.
    pub fn version(&self, key: &str, source: &str) -> String {
        self.version_of(&self.held_to(key, source))
    }

    /// The names the row `source` of `key` has to have.
    fn held_to(&self, key: &str, source: &str) -> Vec<&TermRule> {
        let mut rules = self.terms.rules_in(key, source);
        rules.retain(|rule| !rule.hint);
        rules
    }

    fn version_of(&self, rules: &[&TermRule]) -> String {
        let mut names: Vec<String> = rules
            .iter()
            .map(|rule| format!("{}={}", rule.source.to_lowercase(), rule.target))
            .collect();
        names.sort_unstable();
        names.dedup();
        let mut version = format!("{}{}", self.asked, fingerprint("", &names));
        // A job from before that goes on still has them all.
        let held = |rule: &&TermRule| rule.from_mod && !rule.hint && is_one_word(rule);
        if !rules.iter().any(held) {
            version.push(SINCE);
        }
        if rules.iter().any(|rule| rule.origin == TermOrigin::Manual) {
            version.push(PERSONS);
        }
        version
    }

    /// The translation of `source` as the row of `key`.
    pub fn answer(
        &self,
        pair: &LangPair,
        key: &str,
        source: &str,
    ) -> Result<Option<String>, TmError> {
        let mut rows = self.tm.rows_of(pair, source, &self.asked)?;
        rows.retain(|row| row.covers(key));
        if rows.is_empty() {
            return Ok(None);
        }
        let told = self.terms.rules_in(key, source);
        let mut rules = told.clone();
        rules.retain(|rule| !rule.hint);
        let version = self.version_of(&rules);
        let before = version.replace(SINCE, "");
        // An equal rank is the job's own row's, and then the newest one's.
        let of_job = |row: &TmRow| {
            if row.glossary_version == SHARED_VERSION {
                Some(0)
            } else if row.glossary_version == version || row.glossary_version == before {
                Some(2)
            } else {
                let holds = !row.glossary_version.ends_with(PERSONS)
                    && says_all(&pair.target, &row.target, &rules)
                    && (row.glossary_version.contains(SINCE)
                        || !self.outgrown.has(pair, key, row, &told));
                holds.then_some(1)
            }
        };
        let best = rows
            .into_iter()
            .filter_map(|row| Some(((row.rank(), of_job(&row)?), row)))
            .max_by_key(|(rank, _)| *rank);
        Ok(best.map(|(_, row)| row.target))
    }

    /// The rows among `entries` (`key, source`) it has a translation of.
    pub(crate) fn hits<'a>(
        &self,
        pair: &LangPair,
        entries: impl Iterator<Item = (&'a str, &'a str)>,
    ) -> Result<Entries, TmError> {
        entries
            .filter_map(|(key, source)| {
                let found = self.answer(pair, key, source).transpose()?;
                Some(found.map(|text| (key.to_owned(), text)))
            })
            .collect()
    }

    /// Keep `translations` (`key, source, translated`) for the next job.
    pub(crate) fn remember<'a>(
        &self,
        pair: &LangPair,
        translations: impl Iterator<Item = (&'a str, &'a str, &'a str)>,
    ) -> Result<usize, TmError> {
        self.keep(pair, translations, LOCAL_ORIGIN)
    }

    /// [`TmMemory::remember`] for translations a reviewer read.
    pub(crate) fn remember_reviewed<'a>(
        &self,
        pair: &LangPair,
        translations: impl Iterator<Item = (&'a str, &'a str, &'a str)>,
    ) -> Result<usize, TmError> {
        self.keep(pair, translations, REVIEWED_ORIGIN)
    }

    fn keep<'a>(
        &self,
        pair: &LangPair,
        translations: impl Iterator<Item = (&'a str, &'a str, &'a str)>,
        origin: &str,
    ) -> Result<usize, TmError> {
        let rows =
            translations.map(|(key, source, text)| (source, text, self.version(key, source)));
        self.tm.store_each(pair, rows, origin, &[] as &[&str])
    }

    /// Whether `translated` was read by a reviewer when it was stored, or
    /// written by a person. An unreadable memory remembers nothing.
    pub(crate) fn is_reviewed(&self, pair: &LangPair, source: &str, translated: &str) -> bool {
        let read = |row: &TmRow| {
            row.target == translated
                && (row.origin == REVIEWED_ORIGIN || row.origin == MANUAL_ORIGIN)
        };
        let rows = self.tm.rows_of(pair, source, &self.asked);
        rows.is_ok_and(|rows| rows.iter().any(read))
    }
}

/// How every version of a job with `style` begins.
pub fn asked(style: &str) -> String {
    let mut begins = fingerprint(TRANSLATED_BY, &[style.to_owned()]);
    begins.push('.');
    begins
}

/// The rule `index` gives `term` as a whole at `key`: the per-key selection
/// prompts use, scope precedence included.
pub(crate) fn covering_rule(index: &StaticTerms, key: &str, term: &str) -> Option<TermRule> {
    let term = term.to_lowercase();
    index
        .select([(key, term.as_str())])
        .into_iter()
        .find(|rule| {
            let mut surfaces = rule.surfaces().into_iter();
            !rule.hint && surfaces.any(|surface| surface.to_lowercase() == term)
        })
}

/// Whether a rule of `index` covers `term` at `key` with a rendering that
/// `target` lacks: such a row keeps the rule's rendering.
pub(crate) fn ruled_otherwise(index: &StaticTerms, key: &str, term: &str, target: &str) -> bool {
    covering_rule(index, key, term).is_some_and(|rule| !target.contains(rule.target.as_str()))
}

#[cfg(test)]
mod tests {
    use indexmap::IndexMap;

    use super::*;
    use crate::LaneFile;

    /// `rows`: key, source, and what the mod's own file says, if anything.
    fn file(namespace: &str, rows: &[(&str, &str, &str)]) -> LaneFile {
        let entries = |text: fn(&(&str, &str, &str)) -> String| {
            let rows = rows.iter().map(|row| (row.0.to_owned(), text(row)));
            rows.filter(|(_, text)| !text.is_empty())
                .collect::<IndexMap<_, _>>()
        };
        LaneFile {
            path: format!("mods/{namespace}.jar!/assets/{namespace}/lang/en_us.json"),
            handler: "language".into(),
            namespace: namespace.into(),
            source: entries(|row| row.1.to_owned()),
            existing: entries(|row| row.2.to_owned()),
        }
    }

    fn pack() -> Vec<LaneFile> {
        vec![
            file("brewery", &[("item.brewery.stock", "Stock", "육수")]),
            file("xtones", &[("block.xtones.reds", "Reds", "레즈")]),
            file(
                "waystones",
                &[("block.waystones.waystone", "Waystone", "차원석")],
            ),
            file(
                "ae2",
                &[("gui.ae2.a", "Keep this item in stock always", "")],
            ),
            file(
                "rails",
                &[("gui.rails.a", "No rails are left in stock", "")],
            ),
            file("shops", &[("gui.shops.a", "How many are in stock now", "")]),
        ]
    }

    /// What the row is told, a hint with a question mark.
    fn told(rules: &StaticTerms, key: &str, text: &str) -> Vec<String> {
        let rules = rules.rules_in(key, text).into_iter();
        rules
            .map(|rule| format!("{}{}", rule.target, if rule.hint { "?" } else { "" }))
            .collect()
    }

    #[test]
    fn a_word_of_one_mod_is_no_rule_for_the_others() {
        let rules = harvested_rules(&[], Vec::new(), &pack(), "ko_kr", || false).unwrap();
        assert!(rules.iter().all(|rule| rule.from_mod));
        let rules = StaticTerms::new(rules);
        assert_eq!(
            told(&rules, "item.brewery.stock_pot", "Stock Pot"),
            ["육수"]
        );
        assert!(told(&rules, "gui.ae2.stock", "Stock").is_empty());
        assert!(told(&rules, "gui.ae2.wire", "Red wire").is_empty());
        assert_eq!(told(&rules, "quests[0].title", "Waystones"), ["차원석?"]);
    }

    #[test]
    fn words_from_other_packs_are_hints_and_the_packs_own_come_first() {
        let rule =
            |source: &str, target: &str| TermRule::new(source, target, TermOrigin::Extracted);
        let learned = vec![
            rule("A", "알파"),
            rule("Stocks", "주식"),
            rule("Hastur", "하스터"),
            rule("Waystone", "웨이스톤"),
        ];
        let rules = harvested_rules(&[], learned, &pack(), "ko_kr", || false).unwrap();
        let rules = StaticTerms::new(rules);
        assert!(told(&rules, "quests[0].text", "A deal with stocks").is_empty());
        assert_eq!(told(&rules, "quests[0].text", "Hastur waits"), ["하스터?"]);
        assert_eq!(told(&rules, "quests[0].text", "One waystone"), ["차원석?"]);
    }

    /// The memory of a job from before, which held its lines to `old`, in a
    /// job of the pack of `files`.
    fn remembered(old: &[TermRule], lines: &[(&str, &str)], files: &[LaneFile]) -> TmMemory {
        let pair = LangPair::new("en_us", "ko_kr");
        let made = asked("") + &glossary_version(old);
        let tm = Tm::open_in_memory().unwrap();
        let rows = lines
            .iter()
            .map(|(source, text)| (*source, *text, made.as_str()));
        tm.store_each(&pair, rows, LOCAL_ORIGIN, &[] as &[&str])
            .unwrap();
        let old = RunGlossary::new(pair.clone(), old.to_vec());
        let held = BTreeMap::from([(made.clone(), words_held(&old))]);
        let held = BTreeMap::from([(pair.to_string(), held)]);
        tm.set_meta(WORDS_HELD, &serde_json::to_string(&held).unwrap())
            .unwrap();
        let rules = harvested_rules(&[], Vec::new(), files, "ko_kr", || false).unwrap();
        TmMemory::new(tm, StaticTerms::new(rules), "").in_pack(&pair, files)
    }

    #[test]
    fn a_line_with_another_mods_word_is_asked_again_once() {
        let pair = LangPair::new("en_us", "ko_kr");
        let of_mod = |source: &str, target: &str| TermRule {
            from_mod: true,
            ..TermRule::new(source, target, TermOrigin::Extracted)
        };
        let mut files = pack();
        files.push(file(
            "menu",
            &[
                ("gui.menu.red", "Red", "빨간색"),
                ("gui.menu.b", "Size", "크기"),
            ],
        ));
        let memory = remembered(
            &[
                of_mod("Reds", "레즈"),
                of_mod("Sizes", "크기"),
                of_mod("Waystone", "차원석"),
            ],
            &[
                ("Red", "레즈"),
                ("Red wire", "레즈 전선"),
                ("Pick a size", "크기를 고르세요"),
                ("Two waystones", "차원석 두 개"),
            ],
            &files,
        );
        let answer = |source| memory.answer(&pair, "gui.a.b", source).unwrap();
        assert_eq!(answer("Red"), None);
        assert_eq!(answer("Red wire"), None);
        // What the pack calls so anyway, and what it is told today.
        assert_eq!(answer("Pick a size").as_deref(), Some("크기를 고르세요"));
        assert_eq!(answer("Two waystones").as_deref(), Some("차원석 두 개"));

        // Whatever comes of asking again stands.
        let again = [("gui.a.b", "Red wire", "레즈 전선")];
        memory.remember(&pair, again.into_iter()).unwrap();
        assert_eq!(answer("Red wire").as_deref(), Some("레즈 전선"));
    }

    #[test]
    fn a_word_a_model_decided_stays_in_the_lines_it_is_right_for() {
        let pair = LangPair::new("en_us", "ko_kr");
        let decided =
            |source: &str, target: &str| TermRule::new(source, target, TermOrigin::Extracted);
        let files = [
            file("tiles", &[("block.tiles.a", "Copper Lines", "")]),
            file("menu", &[("gui.menu.lines", "Lines", "선")]),
            file(
                "signs",
                &[("pages.1", "Here the Seekers met their end", "")],
            ),
            file(
                "ruins",
                &[("pages.2", "Not one of the Seekers came back", "")],
            ),
        ];
        let memory = remembered(
            &[decided("Lines", "줄무늬"), decided("Seeker", "수색자")],
            &[
                ("Copper Lines", "구리 줄무늬"),
                ("Power lines", "전력 줄무늬"),
                ("Seekers", "수색자들"),
            ],
            &files,
        );
        let answer = |key, source| memory.answer(&pair, key, source).unwrap();
        let tiles = answer("block.tiles.a", "Copper Lines");
        assert_eq!(tiles.as_deref(), Some("구리 줄무늬"));
        assert_eq!(answer("gui.power.a", "Power lines"), None);
        // Two mods write it as a name.
        let seekers = answer("gui.power.b", "Seekers");
        assert_eq!(seekers.as_deref(), Some("수색자들"));
    }

    #[test]
    fn a_line_is_remembered_by_the_names_it_has_to_have() {
        let hint = TermRule {
            hint: true,
            ..TermRule::new("Hastur", "하스터", TermOrigin::Extracted)
        };
        let memory = |terms: Vec<TermRule>| {
            let tm = Tm::open_in_memory().unwrap();
            TmMemory::new(tm, StaticTerms::new(terms), "").version("a", "Hastur waits")
        };
        assert_eq!(memory(vec![hint.clone()]), memory(Vec::new()));
        let rule = TermRule {
            hint: false,
            ..hint
        };
        assert_ne!(memory(vec![rule]), memory(Vec::new()));
    }
}
