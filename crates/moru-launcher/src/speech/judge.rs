//! Who has words for a line, and what that makes of a pack.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use moru_core::lines;
use moru_core::lock::{self, FilePlan, Lock, SourceFile};
use moru_core::output::{self, OutputConfig};
use moru_core::parsers::Entries;
use moru_core::placeholder::{has_placeholder, outline};
use rayon::prelude::*;

use super::kept::{Of, Pages, Stayed};
use super::look::{Now, Row, Seen, Table};
use super::shelf::{Given, Shelf};
use super::{By, Languages, Lines, Purpose, Speaker, Speech, Stands, Stays, Whose};

/// What still fits beside the name of a mod.
const SHORT: usize = 48;

/// A line, or several that are one sentence.
pub(super) struct Text<'t> {
    pub table: &'t Table,
    /// [`Table::page`] of it.
    pub page: Option<&'t str>,
    pub rows: Vec<&'t Row>,
    /// The hash of all of it.
    pub sum: u64,
}

/// What somebody has for each line of a text; none where that is only known
/// to be there.
pub(super) type Words<'w> = Vec<Option<&'w str>>;

/// Everything that has words for the lines of a pack.
#[derive(Default)]
pub(super) struct Had {
    /// What Mangchi shows by itself.
    pub shelf: Shelf,
    /// What it shows because somebody chose it, first.
    pub given: Vec<(Given, By)>,
    /// What moru.gg has for the pack.
    pub offer: Option<Offer>,
}

pub(super) enum Offer {
    Given(Given),
    Locked(Arc<Lock>, OutputConfig),
}

impl Offer {
    pub(super) fn locked(lock: Arc<Lock>, languages: &Languages) -> Self {
        let mut naming = OutputConfig::new("", "");
        naming.source_locale.clone_from(&languages.from);
        naming.target_locale.clone_from(&languages.to);
        Self::Locked(lock, naming)
    }
}

pub(super) struct Judged {
    pub speech: Speech,
    /// The hash of each text that nobody has translated, and how many lines
    /// it is.
    pub open: Vec<(u64, usize)>,
    pub pages: Pages,
}

/// One of the lines that are not there for each purpose, by how little it tells
/// of the others.
#[derive(Default)]
struct Examples(BTreeMap<Purpose, (u8, String)>);

impl Examples {
    fn offer(&mut self, purpose: Purpose, rank: u8, text: impl FnOnce() -> String) {
        let best = self.0.get(&purpose);
        if best.is_none_or(|(best, _)| rank < *best) {
            self.0.insert(purpose, (rank, text()));
        }
    }
}

/// What one file makes of the whole.
#[derive(Default)]
struct Verdict {
    lines: BTreeMap<Purpose, Lines>,
    examples: Examples,
    open: Vec<(u64, usize)>,
    /// Its lines as they are kept, and those that stay by why.
    page: Vec<u8>,
    stayed: BTreeMap<Stays, (usize, Vec<u8>)>,
    /// What Mangchi shows of it, as [`Shown`](super::Shown).
    shown: Option<Vec<u8>>,
}

/// What the files of one that speaks come to.
#[derive(Default)]
struct Spoken {
    lines: BTreeMap<Purpose, Lines>,
    examples: Examples,
    pages: Vec<Vec<u8>>,
}

pub(super) fn judged(seen: &Seen, had: &Had) -> Judged {
    let plans = had.offer.as_ref().map(|offer| offer.plans(&seen.tables));
    let plans = plans.unwrap_or_default();
    let verdicts: Vec<Verdict> = seen
        .tables
        .par_iter()
        .map(|table| judge(table, had, &plans))
        .collect();
    let mut speech = Speech {
        pictures: seen.pictures,
        knows_free: had.offer.is_some(),
        ..Speech::default()
    };
    let mut open = Vec::new();
    let mut shown = Vec::new();
    let mut speakers: BTreeMap<&Whose, Spoken> = BTreeMap::new();
    let mut stayed: BTreeMap<Stays, Vec<Vec<u8>>> = BTreeMap::new();
    for (table, verdict) in seen.tables.iter().zip(verdicts) {
        open.extend(verdict.open);
        shown.extend(verdict.shown);
        for (why, (count, page)) in verdict.stayed {
            *speech.stays.entry(why).or_default() += count;
            stayed.entry(why).or_default().push(page);
        }
        if verdict.lines.is_empty() {
            continue;
        }
        let spoken = speakers.entry(&table.whose).or_default();
        for (purpose, more) in verdict.lines {
            *spoken.lines.entry(purpose).or_default() += more;
        }
        for (purpose, (rank, text)) in verdict.examples.0 {
            spoken.examples.offer(purpose, rank, || text);
        }
        spoken.pages.push(verdict.page);
    }
    for (why, of) in &seen.unseen {
        *speech.stays.entry(*why).or_default() += 1;
        stayed.entry(*why).or_default().push(row(of));
    }
    let mut pages = Vec::with_capacity(speakers.len() + stayed.len());
    for (whose, spoken) in speakers {
        let name = match whose {
            Whose::Mod(path) => seen.mods.get(path).cloned(),
            _ => None,
        };
        let examples = spoken.examples.0.into_iter();
        speech.speakers.push(Speaker {
            whose: whose.clone(),
            name,
            lines: spoken.lines,
            examples: examples
                .map(|(purpose, (_, text))| (purpose, outline(&text)))
                .collect(),
        });
        pages.push((Of::Whose(whose.clone()), spoken.pages));
    }
    pages.extend(stayed.into_iter().map(|(why, page)| (Of::Stays(why), page)));
    if !shown.is_empty() {
        pages.push((Of::Shown, shown));
    }
    Judged {
        speech,
        open,
        pages: Pages::pack(pages),
    }
}

fn judge(table: &Table, had: &Had, plans: &BTreeMap<String, FilePlan>) -> Verdict {
    let mut found: HashMap<usize, (Stands, Option<&str>)> = HashMap::new();
    let mut verdict = Verdict::default();
    let mut is_part = vec![false; table.rows.len()];
    for at in table.together.iter().flatten() {
        is_part[*at] = true;
    }
    let is_open = |at: &usize| table.rows[*at].now == Now::Open;
    let alone = (0..table.rows.len()).filter(|at| !is_part[*at] && is_open(at));
    let together = table
        .together
        .iter()
        .filter(|rows| rows.iter().any(is_open));
    let plan = plans.get(&table.source);
    let page = table.page();
    let mut of_site = Vec::new();
    for rows in together.cloned().chain(alone.map(|at| vec![at])) {
        let text = Text::of(table, page.as_deref(), &rows);
        let shown = had.shown(&text);
        let is_shown = shown.is_some();
        // The person's own words for another line may fit this one, too. Who
        // translates the rest is to leave it alone all the same.
        let behind = match &shown {
            Some((_, By::Site)) | None => None,
            Some(_) => had.on_site(&text),
        };
        let on_site = match &shown {
            Some((words, By::Site)) => Some(words),
            _ => behind.as_ref(),
        };
        if let Some(words) = on_site {
            let lines = rows.iter().zip(words).filter(|(at, _)| is_open(at));
            of_site.extend(lines.map(|(at, words)| {
                let row = &table.rows[*at];
                (&row.key, lock::hash(row.source.as_bytes()), *words)
            }));
        }
        let (stands, words) = match shown {
            Some((words, by)) => (Stands::In(by), Some(words)),
            None => match had.offered(&text, plan) {
                Some(words) => (Stands::Free, Some(words)),
                None => (Stands::Open, None),
            },
        };
        if !is_shown {
            let open = rows.iter().filter(|at| is_open(at)).count();
            verdict.open.push((text.sum, open));
        }
        for (nth, at) in rows.into_iter().enumerate() {
            let words = words.as_ref().and_then(|words| *words.get(nth)?);
            found.insert(at, (stands, words));
        }
    }
    for (at, row) in table.rows.iter().enumerate() {
        let (stands, words) = match &row.now {
            Now::There(words, by) => (Stands::In(*by), words.as_deref()),
            Now::Ready(words) => (Stands::Free, Some(words.as_str())),
            Now::Open => found.get(&at).copied().unwrap_or((Stands::Open, None)),
            Now::Stays(_) if row.source.trim().is_empty() => continue,
            Now::Stays(why) => {
                let (count, page) = verdict.stayed.entry(*why).or_default();
                *count += 1;
                add(page, &(&table.whose, &row.key, &row.source));
                continue;
            }
        };
        verdict.lines.entry(row.purpose).or_default().add(stands);
        if !matches!(stands, Stands::In(_)) {
            let rank = tells_little(row);
            let text = || row.source.clone();
            verdict.examples.offer(row.purpose, rank, text);
        }
        let kept = (row.purpose, &row.key, &row.source, words, stands);
        add(&mut verdict.page, &kept);
    }
    if !of_site.is_empty() {
        let page = verdict.shown.insert(Vec::new());
        add(page, &(&table.source, &of_site));
    }
    verdict
}

/// The less, the better a line stands for all that a mod has: what a thing is
/// called tells more than what is said of it.
fn tells_little(row: &Row) -> u8 {
    let mut parts = row.key.split('.');
    let kind = parts.next();
    let is_name = row.purpose == Purpose::Things && parts.count() == 2;
    match kind {
        Some("item" | "block" | "tile") if is_name => 0,
        _ if is_name => 1,
        _ if row.source.len() <= SHORT && !has_placeholder(&row.source) => 2,
        _ => 3,
    }
}

/// Puts one more line at the end of a list whose brackets come later.
fn add(page: &mut Vec<u8>, line: &impl serde::Serialize) {
    if !page.is_empty() {
        page.push(b',');
    }
    serde_json::to_writer(page, line).expect("a line is text");
}

fn row(of: &Stayed) -> Vec<u8> {
    let mut page = Vec::new();
    add(&mut page, &(&of.whose, &of.key, &of.source));
    page
}

impl<'t> Text<'t> {
    fn of(table: &'t Table, page: Option<&'t str>, rows: &[usize]) -> Self {
        let rows: Vec<&Row> = rows.iter().map(|at| &table.rows[*at]).collect();
        let hash = |text: &str| lock::hash(text.as_bytes());
        let sum = match &rows[..] {
            [row] => hash(&row.source),
            rows => hash(&lines::joined(rows.iter().map(|row| row.source.as_str()))),
        };
        Self {
            table,
            page,
            rows,
            sum,
        }
    }

    /// Words for all of it, cut into its lines.
    pub(super) fn cut<'w>(&self, words: &'w str) -> Words<'w> {
        match self.rows.len() {
            1 => vec![Some(words)],
            several => match lines::split(words, several) {
                Some(lines) => lines.into_iter().map(Some).collect(),
                None => vec![None; several],
            },
        }
    }
}

impl Had {
    /// What the game shows of it, though its files say nothing.
    fn shown(&self, text: &Text) -> Option<(Words<'_>, By)> {
        let mut given = self.given.iter();
        given
            .find_map(|(given, by)| Some((given.find(text)?, *by)))
            .or_else(|| Some((self.shelf.find(text)?, By::Site)))
    }

    /// The words moru.gg has for it, though the person's own come first.
    fn on_site(&self, text: &Text) -> Option<Words<'_>> {
        let given = self.given.iter().filter(|(_, by)| *by == By::Site);
        let mut words = given.filter_map(|(given, _)| given.find(text));
        words.next().or_else(|| self.shelf.find(text))
    }

    fn offered<'o>(&'o self, text: &Text, plan: Option<&'o FilePlan>) -> Option<Words<'o>> {
        match self.offer.as_ref()? {
            Offer::Given(given) => given.find(text),
            Offer::Locked(..) => {
                let plan = plan?;
                let words = |row: &&Row| Some(Some(plan.reuse.get(&row.key)?.as_str()));
                text.rows.iter().map(words).collect()
            }
        }
    }
}

impl Offer {
    /// What a lock has for the lines nobody has translated, by their files.
    fn plans(&self, tables: &[Table]) -> BTreeMap<String, FilePlan> {
        let Self::Locked(lock, naming) = self else {
            return BTreeMap::new();
        };
        let plans = tables.par_iter().filter_map(|table| {
            let id = output::file_id(naming, &table.source, &table.namespace)?;
            lock.files().get(&id)?;
            let open = table.rows.iter().filter(|row| row.now == Now::Open);
            let open: Entries = open
                .map(|row| (row.key.clone(), row.source.clone()))
                .collect();
            if open.is_empty() {
                return None;
            }
            let file = SourceFile::without_bytes(open);
            let plan = lock.plan_file(&id, &file)?;
            Some((table.source.clone(), plan))
        });
        plans.collect()
    }
}
