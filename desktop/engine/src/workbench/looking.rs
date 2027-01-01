//! Looking at something before it is translated: what is in it, whether somebody has translated it already, and what that
//! would take.

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};

use gpui::{App, Context, SharedString};
use moru_core::{purpose::Purpose, scanner::normalize_mod_id, world::MapWay};
use moru_frame::{Both, ByName, Language, NoCurseForge, is_korean};
use moru_launcher::{CancellationToken, Instance, Languages, Launcher, Offered, Sources};
use moru_pack::data::{Estimate, Gift};
use moru_rate::data::Of;
use moru_translate::{JobOptions, Scope, TextKind, previous, scope};
use moru_workbench::{
    data::{
        self, Act, Blocked, Check, Ends, Form, Instead, Looked, Lost, Offer, OneAi, Pack,
        PayerKind, Slow, Stage, Start, Why,
    },
    figures,
};
use serde_json::json;
use tokio::{
    join,
    sync::mpsc::{UnboundedSender, unbounded_channel},
};
use translator::{
    INTO_WORLD, InstanceMetadata, Keep, Now, Order, Rest, ScanEvent, ScanSummary, ScopePreview,
    SharedMap, Tone, Unread, WayView,
};

use super::{
    Bench, Only, looks,
    maps::{self, Lies, With},
    say, working,
};
use crate::{Changed, Engine, JobId, accounts, import, rate, words};

/// How often it is shown how far the mods of a file are.
const FAR: Duration = Duration::from_millis(500);

fn changes_price(
    patch: &serde_json::Map<String, serde_json::Value>,
    settings: &translator::Settings,
) -> bool {
    let mut changes = patch.iter().filter(|(name, _)| {
        matches!(
            name.as_str(),
            "translate_model"
                | "terms_model"
                | "pictures_model"
                | "review_model"
                | "review_merge_model"
                | "role_efforts"
                | "model_efforts"
                | "fallbacks"
                | "translation"
                | "compact_short_batches"
                | "review"
        )
    });
    let Some(first) = changes.next() else {
        return false;
    };
    let current = serde_json::to_value(settings).expect("settings are JSON");
    std::iter::once(first).chain(changes).any(|(name, value)| {
        if name == "translation"
            && let Some(group) = value.as_object()
        {
            group.iter().any(|(name, value)| {
                name != "auto_resume" && current["translation"].get(name) != Some(value)
            })
        } else {
            current.get(name) != Some(value)
        }
    })
}

/// What is looked at now. There is only ever one: reading a pack takes all the computer has.
pub(super) struct Look {
    pub(super) page: String,
    turn: u64,
    pack: Arc<Pack>,
    /// From the first into the second.
    pair: (String, String),
    looked: Looked,
    found: Option<Found>,
    /// Nothing more has to be decided before it can begin.
    is_ready: bool,
    /// For about half of it, in hours. That has to be said each time.
    is_slow: bool,
    /// A copy of the world is changed, where that isn't the usual.
    copies: bool,
    /// How it is written, where that isn't as usual.
    tone: Tone,
    /// The choice that is being counted, by its number.
    counting: Option<u64>,
    /// It is still looked through what an earlier translation has already.
    compares: bool,
    /// What somebody thinks of leaving out, and what it would take then.
    draft: Option<(Scope, Option<data::Cost>)>,
    /// What the other AIs would take for it.
    others: HashMap<String, data::Cost>,
    chooses_pack: bool,
    begins: bool,
    problem: Option<data::Problem>,
    only: Option<Only>,
    /// What gets the mods that a pack's file only names.
    comes: Option<JobId>,
    /// What moru.gg has said of a pack's file, once it was asked about it by its name.
    named: Option<Named>,
}

enum Named {
    Asking,
    /// It has one for just this version, by its id there.
    Has(String),
    HasNothing,
    Unanswered,
}

pub(super) struct Found {
    /// As the translator writes it.
    folder: String,
    is_map: bool,
    scan: ScanSummary,
    /// What is left out of it unless somebody says otherwise.
    usual: Scope,
    /// Nothing shows the text in the code of its mods, so nobody is asked about that.
    hides_code: bool,
    /// What is left of its mods and places without the lines that a translation has already.
    left: Option<Vec<scope::Unit>>,
    /// Some of those lines only 망치 shows, whoever wants them kept or not.
    shows_some: bool,
    /// Those of them that somebody would see translated, for the screen.
    units: Arc<[data::Unit]>,
    kept: Kept,
    /// Which lines of an earlier translation are to be kept.
    keep: Keep,
    /// What moru.gg has of a map.
    shared: Option<SharedMap>,
    before: Option<Before>,
    /// What the one before doesn't have yet.
    rest: Option<Rest>,
}

/// A translation that is through.
#[derive(Clone)]
struct Before {
    id: String,
    modpack: String,
    version: Option<String>,
    is_taken: bool,
    /// Of a map: it isn't in there.
    is_away: bool,
    /// The lines that stayed as they were.
    left: usize,
}

/// What is wanted of the translator.
struct Asked {
    folder: PathBuf,
    /// The resource pack a map is read with.
    with: With,
    /// What of a map is to be translated, and into what, where somebody has said so already.
    wished: Option<Scope>,
    /// The translation of a map that is to come out in this way, too.
    more: Option<(String, MapWay)>,
    /// Where pictures are laid down that are inside a file.
    pictures: PathBuf,
    pair: (String, String),
    /// Whether moru.gg is asked too.
    asks_site: bool,
    /// Mods that stay out of every pack.
    skips: Vec<String>,
    before: Vec<Before>,
    /// It is translated without the mods it only names.
    takes_file: bool,
    /// What the last translation left out isn't left out again: this one takes the place of what is in the game.
    only_whole: bool,
    /// Who can say whether 망치 is in the pack: without it nobody sees the text in the code of mods.
    of: Option<(Launcher, Instance)>,
    /// What moru.gg has for that pack in these languages, as far as it is known.
    offer: Option<Offered>,
}

/// What is left out unless somebody says otherwise. Whether pictures are translated and how a map comes out stay as they
/// were the `last` time, and what nobody would see stays out.
pub(super) fn usual_scope<'a>(
    mods: impl Iterator<Item = &'a String>,
    skips: &[String],
    last: &Scope,
) -> Scope {
    let skips: HashSet<String> = skips.iter().map(|id| normalize_mod_id(id)).collect();
    let stays = |kind: &&TextKind| matches!(kind, TextKind::Pictures | TextKind::Code);
    Scope {
        mods: mods.filter(|id| skips.contains(*id)).cloned().collect(),
        kinds: last.kinds.iter().filter(stays).copied().collect(),
        way: last.way,
        ..Scope::default()
    }
}

/// The next translation of a pack takes the place of the one in the game. So what somebody leaves out stays in after all,
/// unless it is out of that one too, or always is.
pub(super) fn leave_in(mut scope: Scope, usual: &Scope, given_way: Option<&Scope>) -> Scope {
    let is_out = |has: &dyn Fn(&Scope) -> bool| has(usual) || given_way.is_some_and(has);
    scope.mods.retain(|id| is_out(&|of| of.mods.contains(id)));
    scope
        .files
        .retain(|path| is_out(&|of| of.files.contains(path)));
    scope
        .purposes
        .retain(|purpose| is_out(&|of| of.purposes.contains(purpose)));
    scope
}

/// What comes of it.
struct Seen {
    pair: (String, String),
    metadata: Option<InstanceMetadata>,
    /// How it lies there, if it is a map.
    lies: Option<Lies>,
    there: There,
}

enum There {
    /// It doesn't say which language it is in.
    NoLanguage,
    /// It only names so many of its mods.
    Names(usize),
    Text(Box<Found>),
}

/// What there is before anybody has looked.
pub(super) fn not_yet(page: &str) -> Stage {
    Stage::Check(Arc::new(Check {
        pack: Arc::new(nameless(page)),
        source: "en_us".into(),
        target: "ko_kr".into(),
        looked: nothing_seen(),
    }))
}

fn nothing_seen() -> Looked {
    Looked::Checking {
        done: 0,
        total: None,
    }
}

fn nameless(path: &str) -> Pack {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    Pack {
        name: name.into(),
        icon: None,
        version: None,
        minecraft: None,
        loader: None,
        launcher: None,
        path: path.into(),
        map: false,
        thing: None,
        missing_mods: None,
    }
}

/// The language it is in, when that is another than was thought.
async fn written(bench: &Bench, pair: &(String, String)) -> Option<String> {
    let language = bench.pack_language().await.ok().flatten()?;
    (language != pair.0 && language != pair.1).then_some(language)
}

/// Has the launcher count the lines of a pack that has 망치 in it, unless it has already: what that shows of moru.gg's
/// translations is known from there, and nobody should pay for it.
async fn count_shown(bench: &Bench, asked: &Asked) {
    let Some((launcher, record)) = &asked.of else {
        return;
    };
    if !launcher.shows_words(record).await {
        return;
    }
    let sources = Sources {
        offer: asked.offer.clone(),
        ..rate::sources(
            launcher,
            record,
            Some(bench),
            asked.skips.iter().cloned().collect(),
        )
    };
    let languages = Languages {
        from: asked.pair.0.clone(),
        to: asked.pair.1.clone(),
    };
    let never = CancellationToken::new();
    let counted = launcher.speech(record, &languages, &sources, &never);
    if let Err(error) = counted.await {
        log::info!("{}: what the mod shows isn't known: {error}", record.id);
    }
}

async fn see(
    bench: &Bench,
    asked: Asked,
    tell: UnboundedSender<ScanEvent>,
) -> Result<Seen, String> {
    count_shown(bench, &asked).await;
    let (folder, lies) = match asked.of {
        Some(_) => (bench.open(asked.folder).await?, None),
        None => maps::open(bench, asked.folder, asked.with, &asked.pictures).await?,
    };
    let metadata = bench.selected_instance().await?;
    let is_map = metadata.as_ref().is_some_and(|metadata| metadata.map);
    let version = metadata
        .as_ref()
        .and_then(|metadata| metadata.version.clone());
    let missing_mods = metadata.as_ref().and_then(|metadata| metadata.zip);
    let missing_mods = missing_mods.map(|zip| zip.missing_mods);
    let mut pair = asked.pair;
    if let Some(names) = missing_mods.filter(|names| *names > 0 && !asked.takes_file) {
        return Ok(Seen {
            pair,
            metadata,
            lies,
            there: There::Names(names),
        });
    }
    if pair.0 == pair.1 {
        match written(bench, &pair).await {
            Some(language) => pair.0 = language,
            None => {
                return Ok(Seen {
                    pair,
                    metadata,
                    lies,
                    there: There::NoLanguage,
                });
            }
        }
    }
    loop {
        let (source, target) = pair.clone();
        let tell = tell.clone();
        let scan = bench.scan_selected(source.clone(), target.clone(), move |event| {
            tell.send(event).ok();
        });
        let mut scan = scan.await?;
        if scan.entries == 0
            && let Some(language) = written(bench, &pair).await
        {
            pair.0 = language;
            continue;
        }
        let mut hides_code = false;
        if let Some((launcher, record)) = &asked.of {
            let runs = launcher.runs_mangchi(&record.version());
            take_code(bench, &pair, &mut scan, runs).await?;
            hides_code = !runs;
        }
        if is_map {
            settle_way(bench, &pair, &mut scan, asked.wished.clone()).await?;
        }
        let ids = scan.units.iter().flat_map(|unit| &unit.ids);
        let usual = usual_scope(ids, &asked.skips, &scan.scope);
        let mut before = asked.before.into_iter();
        let mut before = match &asked.more {
            Some((id, way)) => {
                scan.scope.way = *way;
                before.find(|before| before.id == *id)
            }
            None => before.find(|before| before.modpack == folder && before.version == version),
        };
        // A look begins with what the last translation left out. Once that one is through, the rest is what is wanted.
        let mut rest_of_it = None;
        if (before.is_some() || asked.only_whole) && !usual.within(&scan.scope) {
            let (source, target) = pair.clone();
            let counted = bench.scope_preview(source, target, usual.clone(), None, None);
            let counted = counted.await?;
            // What it has is kept, and nobody should see a number first that has it in it.
            let (source, target) = pair.clone();
            let kept = bench.translated_here(source, target).await.ok().flatten();
            rest_of_it = Some(kept.unwrap_or(counted));
            before = None;
        }
        let map = async {
            match asked.asks_site && is_map && scan.pending > 0 {
                true => bench.shared_map(source, target).await,
                false => Ok(None),
            }
        };
        let rest = async {
            let before = before.as_ref().filter(|before| !before.is_taken)?;
            let way = asked.more.as_ref().map(|(_, way)| *way);
            bench.rest_offers(before.id.clone(), way).await.ok()
        };
        // Without moru.gg it is translated here.
        let (map, rest) = join!(map, rest);
        let left = left(std::mem::take(&mut scan.units_left));
        let mut found = Found {
            folder,
            is_map,
            units: say::units(left.as_deref().unwrap_or(&scan.units), hides_code),
            left,
            shows_some: scan.shown > 0,
            kept: Kept::default(),
            keep: Keep::Usual,
            shared: map.ok().flatten(),
            before,
            rest: rest.filter(|rest| rest.lines > 0),
            scan,
            usual,
            hides_code,
        };
        if let Some(counted) = rest_of_it {
            found.recount(counted);
        }
        return Ok(Seen {
            pair,
            metadata,
            lies,
            there: There::Text(Box::new(found)),
        });
    }
}

/// The way a map can come out in: this one, or another where nobody can have that.
fn possible_way(ways: &[WayView], wished: MapWay) -> MapWay {
    let is_open = |way: &MapWay| {
        let mut ways = ways.iter();
        ways.any(|known| known.work.way == *way && known.work.blocked.is_none())
    };
    let mut open = [wished, MapWay::Overwrite, MapWay::Pack].into_iter();
    open.find(is_open).unwrap_or(wished)
}

/// Has a map come out as somebody has chosen, or as the last time, as far as this one can.
async fn settle_way(
    bench: &Bench,
    (source, target): &(String, String),
    scan: &mut ScanSummary,
    wished: Option<Scope>,
) -> Result<(), String> {
    let mut scope = wished.unwrap_or_else(|| scan.scope.clone());
    scope.way = possible_way(&scan.ways, scope.way);
    if scope != scan.scope {
        let counted = bench.scope_preview(source.clone(), target.clone(), scope, None, None);
        recount(scan, counted.await?);
    }
    Ok(())
}

/// Only 망치 shows the text in the code of mods, so without one for the version of the game it stays as it is.
async fn take_code(
    bench: &Bench,
    (source, target): &(String, String),
    scan: &mut ScanSummary,
    runs: bool,
) -> Result<(), String> {
    let mut files = scan.units.iter().flat_map(|unit| &unit.files);
    let is_out = scan.scope.kinds.contains(&TextKind::Code);
    if is_out != runs || !files.any(|file| file.kind == TextKind::Code) {
        return Ok(());
    }
    let mut scope = scan.scope.clone();
    if runs {
        scope.kinds.remove(&TextKind::Code);
    } else {
        scope.kinds.insert(TextKind::Code);
    }
    let counted = bench.scope_preview(source.clone(), target.clone(), scope, None, None);
    recount(scan, counted.await?);
    Ok(())
}

/// Lines that an earlier translation has already.
#[derive(Clone, Copy, Default)]
struct Kept {
    lines: usize,
    /// That one was for a part of what is wanted now, or for this very version, so what is left isn't new.
    was_part: bool,
}

/// Another choice, or another AI, comes to other numbers. Says what an earlier translation keeps.
fn recount(scan: &mut ScanSummary, counted: ScopePreview) -> Kept {
    (scan.scope, scan.left_out) = (counted.scope, counted.left_out);
    (scan.files, scan.entries) = (counted.files, counted.entries);
    (scan.existing, scan.shown) = (counted.existing, counted.shown);
    (scan.mended, scan.pending) = (counted.mended, counted.pending);
    (scan.offers, scan.ways) = (counted.offers, counted.ways);
    let Some(previous) = counted.previous else {
        return Kept::default();
    };
    let mut sources = previous.sources.iter().filter(|source| source.rows > 0);
    let is_part = |kind| matches!(kind, previous::Kind::Part | previous::Kind::Shared);
    Kept {
        lines: previous.reused,
        was_part: sources.any(|source| is_part(source.kind)),
    }
}

/// The translator says nothing of them where all of them are work.
fn left(units: Vec<scope::Unit>) -> Option<Vec<scope::Unit>> {
    (!units.is_empty()).then_some(units)
}

impl Found {
    fn recount(&mut self, mut counted: ScopePreview) {
        let had_left = self.left.is_some();
        self.left = left(std::mem::take(&mut counted.units));
        self.kept = recount(&mut self.scan, counted);
        if had_left || self.left.is_some() {
            self.units = say::units(self.work(), self.hides_code);
        }
    }

    /// Its mods and places. Of those too only what nobody has translated yet is work, as long as that is kept.
    fn work(&self) -> &[scope::Unit] {
        self.left.as_deref().unwrap_or(&self.scan.units)
    }

    fn has_pictures(&self) -> bool {
        self.pictures() > 0
    }

    /// As the translator writes it.
    pub(super) fn folder(&self) -> &str {
        &self.folder
    }

    /// What a map takes depends on what comes out of it.
    fn way(&self) -> Option<&WayView> {
        let mut ways = self.scan.ways.iter();
        ways.find(|way| way.work.way == self.scan.scope.way)
    }

    fn has_no_room(&self) -> bool {
        let blocked = self.way().and_then(|way| way.work.blocked);
        blocked == Some(scope::NO_ROOM)
    }

    fn pictures(&self) -> usize {
        match (&self.rest, self.way()) {
            (Some(rest), _) => rest.pictures,
            (None, Some(way)) => way.work.pictures,
            (None, None) => self.scan.pictures,
        }
    }

    fn offers(&self) -> &[translator::Offer] {
        match (&self.rest, self.way()) {
            (Some(rest), _) => &rest.offers,
            (None, Some(way)) => &way.offers,
            (None, None) => &self.scan.offers,
        }
    }

    /// Whether nothing is left out that usually isn't.
    fn is_whole(&self) -> bool {
        self.usual.within(&self.scan.scope)
    }

    /// Whether mods or kinds of text are left out there that usually aren't. Words in pictures and in code are no such kinds.
    fn is_a_part(&self, scope: &Scope) -> bool {
        let usual = &self.usual;
        !(scope.mods.is_subset(&usual.mods) && scope.files.is_empty() && scope.purposes.is_empty())
    }

    /// The translation of a map that isn't in it, though nothing is missing in that.
    fn away(&self) -> Option<&str> {
        let before = self.before.as_ref().filter(|before| before.is_away);
        let before = before.filter(|_| self.rest.is_none());
        before.map(|before| before.id.as_str())
    }

    /// What there is to say before it can begin. None when it can.
    fn stands_before(&self) -> Option<Looked> {
        let scan = &self.scan;
        if let Some(before) = &self.before {
            return self.rest.is_none().then(|| Looked::Nothing {
                why: match before.left {
                    0 => Why::Translated,
                    left => Why::Left(left),
                },
                job: Some(before.id.clone().into()),
            });
        }
        if scan.pending == 0 && !self.has_pictures() {
            return Some(Looked::Nothing {
                why: match (scan.existing, scan.shown) {
                    (0, _) => Why::Empty,
                    (_, 0) => Why::Existing,
                    _ => Why::Shown,
                },
                job: None,
            });
        }
        let shared = self.shared.as_ref()?;
        Some(Looked::SharedMap {
            shared: data::SharedMap {
                name: shared.name.clone().into(),
                version: shared.version.clone().map(Into::into),
                author: shared.author.clone().map(Into::into),
                exact: shared.exact,
                lines: shared.lines,
                of: shared.of,
                downloads: usize::try_from(shared.downloads).unwrap_or(0),
                way: Some(say::way(shared.way)),
            },
            taking: false,
            problem: None,
        })
    }

    /// Lines that the game would never show, which are left out by themselves.
    fn unseen(&self) -> usize {
        let files = self.work().iter().flat_map(|unit| &unit.files);
        let of_code = files.filter(|file| self.hides_code && file.kind == TextKind::Code);
        of_code.map(|file| file.work.lines).sum()
    }

    /// What nobody can read, by whose it is and what it is for. Of what is left out nobody expects anything.
    fn lost(&self) -> Vec<Lost> {
        let scope = &self.scan.scope;
        let is_out = |unread: &&Unread| {
            let root = scope::root(&unread.path);
            let mut units = self.scan.units.iter();
            let of_mod = units.find(|unit| unit.root == root);
            let options = JobOptions {
                scope: Some(scope.clone()),
                ..JobOptions::default()
            };
            of_mod.is_some_and(|unit| unit.ids.iter().any(|id| scope.mods.contains(id)))
                || options.leaves_out(&unread.path)
        };
        let mut lost: Vec<Lost> = Vec::new();
        for unread in self.scan.unread.iter().filter(|unread| !is_out(unread)) {
            let file = || unread.path.rsplit('/').next().unwrap_or_default();
            let one = Lost {
                name: unread.of.as_deref().unwrap_or_else(file).to_owned().into(),
                purpose: say::purpose_of(unread.kind),
            };
            if !lost.contains(&one) {
                lost.push(one);
            }
        }
        lost
    }

    /// Everything but this left out. None when there is nothing of it.
    pub(super) fn only(&self, only: &Only) -> Option<Scope> {
        if let Only::Kind(purpose) = only {
            return self.only_for(*purpose);
        }
        let is_wanted = |unit: &&scope::Unit| match only {
            Only::Parts(parts) => parts.iter().any(|part| is_of(part, &unit.root)),
            Only::Kind(_) | Only::World(_) => true,
        };
        let (wanted, others): (Vec<_>, Vec<_>) = self.work().iter().partition(is_wanted);
        if wanted.is_empty() {
            return None;
        }
        let mut scope = self.without_code();
        for unit in others {
            match unit.ids.first() {
                Some(id) => {
                    scope.mods.insert(id.clone());
                }
                None if !unit.root.is_empty() => {
                    scope.files.insert(unit.root.clone());
                }
                // Files beside the pack's folders have no path in common.
                None => {
                    let files = unit.files.iter().map(|file| file.path.clone());
                    scope.files.extend(files);
                }
            }
        }
        Some(scope)
    }

    /// Nothing but what nobody would see left out: that stays out of a part as well.
    fn without_code(&self) -> Scope {
        let mut scope = Scope::default();
        if self.scan.scope.kinds.contains(&TextKind::Code) {
            scope.kinds.insert(TextKind::Code);
        }
        scope
    }

    fn only_for(&self, wanted: Purpose) -> Option<Scope> {
        let files = self.work().iter().flat_map(|unit| &unit.files);
        let purposes = files.flat_map(|file| &file.purposes);
        let (wanted, others): (BTreeSet<_>, BTreeSet<_>) = purposes
            .filter(|(_, lines)| *lines > 0)
            .map(|(purpose, _)| *purpose)
            .partition(|purpose| *purpose == wanted);
        (!wanted.is_empty()).then(|| {
            let (code, purposes) = others
                .into_iter()
                .partition::<BTreeSet<_>, _>(|purpose| *purpose == Purpose::Code);
            let code = code.iter().map(|_| TextKind::Code);
            Scope {
                // Mods that stay out of every pack stay out of this too.
                mods: self.usual.mods.clone(),
                kinds: code.chain([TextKind::Pictures]).collect(),
                purposes,
                ..Scope::default()
            }
        })
    }
}

/// Whether what the translator calls `root` is this mod or pack.
fn is_of(part: &Of, root: &str) -> bool {
    let root = root.trim_end_matches('/');
    match part {
        Of::Mod(path) => {
            let archive = root.strip_suffix('!');
            let file = |path: &str| path.rsplit(['/', '\\']).next().map(str::to_owned);
            archive.and_then(file) == file(path)
        }
        Of::Pack(path) => root.trim_end_matches('!') == &**path,
    }
}

impl Look {
    pub(super) fn found(&self) -> Option<&Found> {
        self.found.as_ref()
    }

    /// Nobody has seen yet what is there, and somebody is at it.
    pub(super) fn is_reading(&self) -> bool {
        self.found.is_none() && matches!(self.looked, Looked::Checking { .. })
    }

    /// From what it is translated into what.
    pub(super) fn pair(&self) -> (String, String) {
        self.pair.clone()
    }

    /// Only a resource pack is there, without its map.
    pub(super) fn is_alone(&self) -> bool {
        let thing = self.pack.thing;
        thing.is_some_and(|thing| thing.form == Form::Pack)
    }

    /// Whether the folder of a world is to be changed itself. None for what is never changed: a file, or a resource pack.
    fn in_place(&self) -> Option<bool> {
        let thing = self.pack.thing;
        let is_folder = thing.is_some_and(|thing| thing.form == Form::Folder);
        is_folder.then_some(INTO_WORLD.goes_in(MapWay::Overwrite, Some(!self.copies)))
    }

    /// The same for what comes out of it: a resource pack alone changes no world, and goes where the game has its others.
    fn goes_in(&self) -> Option<bool> {
        let found = self.found.as_ref();
        let is_pack = found.is_some_and(|found| found.scan.scope.way == MapWay::Pack);
        self.in_place().map(|here| here || is_pack)
    }

    /// It is being found out what was given for it.
    pub(super) fn reads_given(&mut self) -> u64 {
        (self.chooses_pack, self.problem) = (true, None);
        self.turn
    }

    pub(super) fn has_read_given(&mut self) {
        self.chooses_pack = false;
    }
}

/// The problem of a file whose mods only CurseForge knows.
fn no_mods(why: NoCurseForge) -> &'static str {
    match why {
        NoCurseForge::Closed => "curseforge-closed",
        NoCurseForge::Busy => "curseforge-busy",
        NoCurseForge::Silent => "curseforge-silent",
        NoCurseForge::Gone => "curseforge-gone",
        NoCurseForge::Offline => "curseforge-offline",
    }
}

/// The words for something said in both languages at once.
pub(super) fn both(say: impl Fn(Language) -> String) -> Both {
    Both {
        ko: say(Language::Korean).into(),
        en: say(Language::English).into(),
    }
}

/// What it takes as far as it can be said in one line.
fn estimate(offer: &Offer) -> Option<Estimate> {
    let cost = match (offer.cost.payer.kind, offer.cost.usd) {
        (PayerKind::Free, _) => both(|language| say::word(say::FREE, language)),
        (PayerKind::Plan, _) => both(|language| say::word(say::NOT_MORE, language)),
        (PayerKind::Key | PayerKind::Organization, None) => return None,
        (PayerKind::Key | PayerKind::Organization, Some(usd)) => both(|language| match language {
            Language::Korean => {
                let exact = figures::exact(usd);
                format!("{} (US{exact})", figures::about(usd, language))
            }
            Language::English => figures::about(usd, language),
        }),
    };
    let minutes = offer.minutes?;
    Some(Estimate {
        cost,
        time: both(|language| figures::duration(minutes, language)),
        by: offer.cost.payer.provider.clone(),
    })
}

impl Engine {
    /// The look at this turn, if nothing else is looked at by now.
    pub(super) fn look_at_turn(&mut self, turn: u64) -> Option<&mut Look> {
        let look = self.translating.look.as_mut();
        look.filter(|look| look.turn == turn)
    }

    /// What a place that is no job yet shows.
    pub(super) fn stage_of_look(&self, page: &str) -> Option<Stage> {
        let translating = &self.translating;
        let look = translating.look.as_ref().filter(|look| look.page == page);
        let check = |pack: &Arc<Pack>, pair: (&str, &str), looked: Looked| {
            Stage::Check(Arc::new(Check {
                pack: pack.clone(),
                source: pair.0.into(),
                target: pair.1.into(),
                looked,
            }))
        };
        if let Some(error) = &translating.trouble {
            let problem = say::problem(error);
            let pack = Arc::new(self.known_of(page, None));
            return Some(check(&pack, ("en_us", "ko_kr"), Looked::Failed { problem }));
        }
        // It is looked at as soon as the translator is there.
        let Some(look) = look else {
            let pack = Arc::new(self.known_of(page, None));
            return Some(check(&pack, ("en_us", "ko_kr"), nothing_seen()));
        };
        if let Some(found) = look.found().filter(|_| look.is_ready) {
            return Some(Stage::Start(Arc::new(self.start_of(look, found))));
        }
        if let Some(start) = self.first_sight(look) {
            return Some(Stage::Start(Arc::new(start)));
        }
        let pair = (look.pair.0.as_str(), look.pair.1.as_str());
        let mut looked = look.looked.clone();
        if let Looked::File { comes, problem, .. } = &mut looked {
            let job = look.comes.and_then(|job| self.job(job));
            *comes = job.map(|job| self.far_of(job).percent);
            if let Some(problem) = problem
                && problem.code == no_mods(NoCurseForge::Silent)
            {
                problem.code = no_mods(self.by_now(NoCurseForge::Silent)).into();
            }
        }
        Some(check(&look.pack, pair, looked))
    }

    /// What the launcher knows of what is at a place.
    pub(super) fn known_of(&self, page: &str, only: Option<&Only>) -> Pack {
        let Some(pack) = self.pack(page) else {
            return self.known_map(page);
        };
        let (record, folder) = (&pack.record, self.launcher.game_folder(&pack.record));
        if let Some(Only::World(world)) = only {
            let path = folder.join("saves").join(world);
            return Pack {
                map: true,
                minecraft: Some(record.game.clone().into()),
                loader: loader_of(pack),
                ..self.known_map(&path.to_string_lossy())
            };
        }
        let source = record.source.as_ref();
        Pack {
            name: record.name.clone().into(),
            icon: pack.look.icon.clone(),
            version: source.map(|source| source.version_name.clone().into()),
            minecraft: Some(record.game.clone().into()),
            loader: loader_of(pack),
            path: folder.to_string_lossy().into_owned().into(),
            ..nameless(page)
        }
    }

    /// What is no pack here, as far as somebody has looked at it.
    fn known_map(&self, path: &str) -> Pack {
        let lies = self.translating.lies.get(path);
        let home = self.home_of(path).map(|(pack, _)| pack);
        Pack {
            icon: lies.and_then(|lies| lies.icon.clone()),
            thing: lies.map(|lies| lies.thing),
            loader: home.and_then(loader_of),
            ..nameless(path)
        }
    }

    /// The language packs are looked at in, and the one they are translated into.
    pub(crate) fn usual_languages(&self, cx: &App) -> (String, String) {
        let translating = &self.translating;
        let into = match translating.settings.target.as_str() {
            "" if is_korean(cx) => "ko_kr",
            "" => "en_us",
            target => target,
        };
        (translating.source.clone(), into.to_owned())
    }

    /// The same for what is looked at here, where somebody may have chosen others for this time.
    fn languages_of_look(&self, page: &str, cx: &App) -> (String, String) {
        let (from, into) = self.usual_languages(cx);
        let place = self.translating.page(page);
        let wish = place.map(|place| (place.from.clone(), place.into.clone()));
        let (from_here, into_here) = wish.unwrap_or_default();
        (from_here.unwrap_or(from), into_here.unwrap_or(into))
    }

    pub(super) fn leave_look(&mut self, page: &str) {
        let translating = &mut self.translating;
        if let Some(place) = translating.pages.iter_mut().find(|place| place.id == page) {
            (place.from, place.into, place.takes_file) = (None, None, false);
            (place.instead, place.with, place.more) = (None, With::Found, None);
        }
        if translating.look.take_if(|look| look.page == page).is_some()
            && let Some(bench) = &translating.bench
        {
            bench.cancel_scan();
        }
    }

    /// Looks at what is at a place, whatever is known of it.
    pub(super) fn look_through(&mut self, page: &str, cx: &mut Context<Self>) {
        let Some(bench) = self.bench() else { return };
        let mut pages = self.translating.pages.iter_mut();
        let Some(place) = pages.find(|place| place.id == page) else {
            return;
        };
        place.job = None;
        let (only, takes_file) = (place.only.clone(), place.takes_file);
        let (instead, with, more) = (
            place.instead.clone(),
            place.with.clone(),
            place.more.clone(),
        );
        let pack = Arc::new(match &instead {
            Some(instead) => self.known_map(&instead.to_string_lossy()),
            None => self.known_of(page, only.as_ref()),
        });
        let pair = self.languages_of_look(page, cx);
        let of = self.pack(page).filter(|_| !pack.map && instead.is_none());
        let of = of.map(|pack| (self.launcher.clone(), pack.record.clone()));
        let is_usual = |languages: &Languages| {
            (languages.from.as_str(), languages.to.as_str()) == (pair.0.as_str(), pair.1.as_str())
        };
        let offer = self.counted_for().filter(|languages| is_usual(languages));
        let offer = offer.and_then(|_| self.known_offer(page)).cloned();
        // What moru.gg has goes into a pack as files. Only of a map it is a job like those that are made here.
        let takes_taken = pack.map || of.is_none();
        let only_whole = !pack.map && !self.takes_parts(page);
        let translating = &mut self.translating;
        let settings = &translating.settings;
        let through = translating.jobs.iter().filter(|job| {
            matches!(job.now, Now::Done) && job.target == pair.1 && !job.is_example && !job.is_mock
        });
        // Nor for what comes out of the same map.
        let last = translating.look.as_ref();
        let last = last.filter(|look| look.page == page && look.pack.path == pack.path);
        let last = last.and_then(Look::found).filter(|found| found.is_map);
        let wished = last.map(|found| found.scan.scope.clone());
        let asked = Asked {
            wished,
            folder: instead.unwrap_or_else(|| PathBuf::from(&*pack.path)),
            with,
            more,
            pictures: self.launcher.root().join(looks::SHOWN),
            pair: pair.clone(),
            asks_site: settings.check_existing && translating.site.is_some(),
            offer: of.as_ref().and(offer),
            of,
            skips: settings.translation.skip_mods.clone(),
            before: through
                // A part of it can be translated whatever was before.
                .filter(|_| matches!(only, None | Some(Only::World(_))))
                .filter(|job| takes_taken || job.taken.is_none())
                .map(|job| Before {
                    id: job.id.clone(),
                    modpack: job.modpack.clone(),
                    version: job.instance.as_ref().and_then(|of| of.version.clone()),
                    is_taken: job.taken.is_some(),
                    is_away: job.is_map && !maps::is_in_map(job),
                    left: job.quality.as_ref().map_or(0, |of| of.kept_source),
                })
                .collect(),
            takes_file,
            only_whole,
        };
        translating.turn += 1;
        let turn = translating.turn;
        // Another language is no other wish for how it is written, and how long it may take.
        let before = translating.look.take_if(|look| look.page == page);
        let usual = (
            Tone::default(),
            false,
            !INTO_WORLD.goes_in(MapWay::Overwrite, None),
        );
        let (tone, is_slow, copies) =
            before.map_or(usual, |look| (look.tone, look.is_slow, look.copies));
        translating.look = Some(Look {
            page: page.to_owned(),
            turn,
            pack,
            pair,
            looked: nothing_seen(),
            found: None,
            is_ready: false,
            is_slow,
            copies,
            tone,
            counting: None,
            compares: false,
            draft: None,
            others: HashMap::new(),
            chooses_pack: false,
            begins: false,
            problem: None,
            only,
            comes: None,
            named: None,
        });
        let (tell, mut told) = unbounded_channel();
        cx.spawn(async move |engine, cx| {
            while let Some(event) = told.recv().await {
                let go_on = |engine: &mut Self, cx: &mut Context<Self>| {
                    engine.seen_so_far(turn, event, cx);
                };
                if engine.update(cx, go_on).is_err() {
                    break;
                }
            }
        })
        .detach();
        self.work(
            async move || see(&bench, asked, tell).await,
            cx,
            move |engine, seen, cx| {
                engine.seen(turn, seen, cx);
                engine.price_again(cx);
                engine.show_translating(cx);
            },
        );
    }

    fn seen_so_far(&mut self, turn: u64, event: ScanEvent, cx: &mut Context<Self>) {
        let look = self.look_at_turn(turn);
        let Some(look) = look.filter(|look| look.found.is_none()) else {
            return;
        };
        look.looked = Looked::Checking {
            done: event.done,
            total: event.total,
        };
        self.stir(cx);
    }

    fn seen(&mut self, turn: u64, seen: Result<Seen, String>, cx: &mut Context<Self>) {
        let Some(look) = self.look_at_turn(turn) else {
            return;
        };
        let seen = match seen {
            Ok(seen) => seen,
            Err(error) => {
                log::info!("{}: {error}", look.page);
                look.looked = Looked::Failed {
                    problem: say::problem(&error),
                };
                return;
            }
        };
        look.pair = seen.pair;
        let mut pack = Pack::clone(&look.pack);
        if let Some(metadata) = seen.metadata {
            pack = with_metadata(&pack, &metadata);
        }
        if let Some(lies) = &seen.lies {
            pack.thing = Some(lies.thing);
            pack.icon = lies.icon.clone().or(pack.icon);
        }
        look.pack = Arc::new(pack);
        let page = look.page.clone();
        let found = match seen.there {
            There::Text(found) => *found,
            There::NoLanguage => {
                look.looked = Looked::Languages;
                return;
            }
            There::Names(mods) => {
                let file = look.page.rsplit(['/', '\\']).next().unwrap_or_default();
                look.looked = Looked::File {
                    file: file.to_owned().into(),
                    mods,
                    comes: None,
                    installed: None,
                    problem: None,
                };
                return;
            }
        };
        // Its own page says where it is, and has it go in from there.
        if let Some(id) = found.away().map(str::to_owned) {
            if let Some(lies) = seen.lies {
                self.translating.lies.insert(found.folder, lies);
            }
            self.open_job(&page, &id, cx);
            return self.translating.leave_choice(&page);
        }
        let mut scope = None;
        if let Some(only) = &look.only
            && !matches!(only, Only::World(_))
        {
            scope = found.only(only);
            if scope.is_none() {
                look.looked = Looked::Nothing {
                    why: Why::Empty,
                    job: None,
                };
                return;
            }
        }
        let stands = found.stands_before();
        look.is_ready = stands.is_none();
        if let Some(stands) = stands {
            look.looked = stands;
        }
        let keeps = !found.is_map && found.rest.is_none();
        let folder = found.folder.clone();
        let with = found.is_map.then(|| With::of(&found.scan));
        // It was counted as it is usually written.
        if scope.is_none() && look.tone != Tone::default() {
            scope = Some(found.scan.scope.clone());
        }
        look.found = Some(found);
        self.know_estimate();
        if let Some(scope) = scope {
            self.count_scope(scope, cx);
        }
        if let Some(with) = with {
            self.read_with(&page, with);
        }
        if let Some(lies) = seen.lies {
            self.translating.lies.insert(folder.clone(), lies);
        }
        if keeps {
            // Somebody has had moru.gg asked about it by its name before, and it has some.
            let offers = self.translations_offered(&page).unwrap_or_default();
            match offers.is_empty() || self.is_on_a_site(&page) {
                true => self.keep_earlier(turn, folder, cx),
                false => self.ask_by_name(cx),
            }
        }
    }

    /// Another language is looked at with the same resource pack, whoever has found it.
    fn read_with(&mut self, page: &str, with: With) {
        let mut pages = self.translating.pages.iter_mut();
        if let Some(place) = pages.find(|place| place.id == page) {
            place.with = with;
        }
    }

    /// Only this is wanted of a pack that somebody has looked at as a whole, and nothing is read again for it. False where
    /// nobody has, or where there is nothing of it.
    pub(super) fn look_only_at(&mut self, page: &str, only: &Only, cx: &mut Context<Self>) -> bool {
        let translating = &mut self.translating;
        let look = translating.look.as_mut();
        let look = look.filter(|look| look.page == page && look.only.is_none());
        let Some(look) = look.filter(|_| !matches!(only, Only::World(_))) else {
            return false;
        };
        let Some(found) = look.found.as_mut().filter(|found| !found.is_map) else {
            return false;
        };
        let Some(scope) = found.only(only) else {
            return false;
        };
        // What was translated before is of all of this one.
        (found.before, found.rest) = (None, None);
        look.only = Some(only.clone());
        // Something of it is left, or nobody would have asked for it.
        look.is_ready = true;
        translating.pages.retain(|place| place.id != page);
        let place = super::Page {
            id: page.to_owned(),
            only: Some(only.clone()),
            ..super::Page::default()
        };
        translating.pages.insert(0, place);
        self.count_scope(scope, cx);
        self.show_translating(cx);
        true
    }

    /// What an earlier translation keeps is known a little after the first numbers.
    fn keep_earlier(&mut self, turn: u64, folder: String, cx: &mut Context<Self>) {
        if !self.translating.settings.translation.reuse_previous {
            return;
        }
        let (Some(bench), Some(look)) = (self.bench(), self.look_at_turn(turn)) else {
            return;
        };
        // Nobody should agree to a price for lines that are there already.
        look.compares = true;
        let (source, target) = look.pair.clone();
        self.work(
            async move || bench.previous_translation(folder, source, target).await,
            cx,
            move |engine, kept, cx| {
                let reuses = engine.translating.settings.translation.reuse_previous;
                let Some(look) = engine.look_at_turn(turn) else {
                    return;
                };
                look.compares = false;
                let is_counted = look.counting.is_none();
                let mut recount = false;
                // Whoever has turned it off in the settings meanwhile wants none of it.
                if let (Ok(Some(kept)), Some(found)) = (kept, &mut look.found)
                    && reuses
                {
                    match is_counted {
                        true => found.recount(kept),
                        // A count that is under way may have begun before this was known.
                        false => recount = true,
                    }
                }
                if recount {
                    engine.count_again(cx);
                }
                engine.know_estimate();
                engine.price_again(cx);
                engine.show_translating(cx);
            },
        );
    }

    /// Keeps for the pack's page what this has come to.
    fn know_estimate(&mut self) {
        let Some(look) = &self.translating.look else {
            return;
        };
        // That page counts the whole pack, so what a part of it comes to is no word for there.
        let whole = look
            .found()
            .filter(|found| look.only.is_none() && found.is_whole() && !found.is_map);
        let Some(found) = whole else {
            return;
        };
        let offers = self.offers_of(&found.scan.offers);
        let chosen = usual_preset(&offers, say::preset(self.translating.settings.preset));
        let chosen = offers.iter().find(|offer| offer.preset == chosen);
        let (page, estimate) = (look.page.clone(), chosen.and_then(estimate));
        match estimate {
            Some(estimate) => drop(self.translating.estimates.insert(page, estimate)),
            None => drop(self.translating.estimates.remove(&page)),
        }
    }

    /// The ways to translate it, each with what it takes.
    pub(super) fn offers_of(&self, offers: &[translator::Offer]) -> Vec<Offer> {
        let offers = offers.iter().map(|offer| {
            let ai = say::provider(&offer.crew.translate);
            let cost = |quote| say::cost(quote, say::payer(ai, &self.translating.ais));
            let settings = &self.translating.settings;
            let provider = say::provider(&settings.translate_model);
            let automatic_local = (say::LOCAL.contains(&provider) || provider == "custom")
                && settings.ai == provider
                && !settings.seen.contains("model_roles");
            let custom_roles = !settings.translate_model.is_empty() && !automatic_local
                || !settings.terms_model.is_empty()
                || !settings.pictures_model.is_empty()
                || !settings.review_model.is_empty()
                || !settings.review_merge_model.is_empty()
                || !settings.role_efforts.is_empty()
                || !settings.model_efforts.is_empty()
                || !settings.fallbacks.is_empty();
            let crew = moru_settings::data::Role::ALL
                .into_iter()
                .filter(|role| {
                    !matches!(
                        role,
                        moru_settings::data::Role::Review | moru_settings::data::Role::Merge
                    ) || !offer.crew.depth.is_off()
                })
                .map(|role| {
                    let work = crate::settings::role_work(role);
                    let id = offer.crew.model(work);
                    let provider = say::provider(id);
                    let billing = say::payer(provider, &self.translating.ais);
                    let suffix = match billing.kind {
                        data::PayerKind::Plan => moru_frame::Word("구독", "Subscription"),
                        data::PayerKind::Free => moru_frame::Word("이 컴퓨터", "On this computer"),
                        data::PayerKind::Key | data::PayerKind::Organization => {
                            moru_frame::Word("사용량 결제", "Pay per use")
                        }
                    };
                    let ai = moru_frame::Both {
                        ko: format!("{} · {}", say::ai(provider), suffix.0).into(),
                        en: format!("{} · {}", say::ai(provider), suffix.1).into(),
                    };
                    data::CrewMember {
                        key: role.key().into(),
                        id: id.to_owned().into(),
                        role: moru_settings::role_name(role).into(),
                        ai,
                        model: say::model(id),
                        effort: moru_settings::effort_name(
                            offer.efforts.get(work).map_or("", |effort| effort.as_str()),
                        )
                        .into(),
                        missing: self.role_account_missing(id),
                    }
                })
                .collect();
            Offer {
                preset: say::preset(offer.preset),
                crew,
                custom_roles,
                minutes: say::minutes(offer.quote.minutes),
                cost: cost(&offer.quote),
                model: say::model(&offer.crew.translate),
                reads: say::reads(&offer.crew),
                slow: offer.slow.as_ref().map(|slow| Slow {
                    minutes: say::minutes(slow.minutes),
                    cost: cost(slow),
                }),
                blind: !offer.quote.sees,
            }
        });
        offers.collect()
    }

    /// The page where it begins, with what the launcher has counted: that is here at once, while the translator still reads
    /// the pack. What it takes is said once that is through.
    fn first_sight(&self, look: &Look) -> Option<Start> {
        let is_reading = look.found.is_none() && matches!(look.looked, Looked::Checking { .. });
        if !is_reading || look.only.is_some() || !self.is_counted(&look.page) {
            return None;
        }
        let counted = self.counted_for()?;
        if (&counted.from, &counted.to) != (&look.pair.0, &look.pair.1) {
            return None;
        }
        let (speech, tally) = (self.speech_of(&look.page)?, self.tally(&look.page)?);
        if tally.left() + speech.pictures == 0 {
            return None;
        }
        Some(Start {
            lines: tally.left(),
            existing: tally.done,
            pictures: speech.pictures,
            blocked: Some(Blocked::Counting),
            ..self.beginning(look)
        })
    }

    /// What is chosen for it, before anybody knows what there is.
    fn beginning(&self, look: &Look) -> Start {
        let translating = &self.translating;
        let usual = &translating.settings.translation;
        let mut jobs = translating.jobs.iter();
        let runs = self.running(look).is_some();
        Start {
            pack: look.pack.clone(),
            source: look.pair.0.clone().into(),
            target: look.pair.1.clone().into(),
            instead_of: self.instead_of(look),
            lines: 0,
            kept: 0,
            kept_part: false,
            anew: false,
            existing: 0,
            shown: 0,
            mended: 0,
            pictures: 0,
            all_pictures: None,
            lost: Vec::new(),
            units: Arc::default(),
            scope: data::Scope::default(),
            unseen: 0,
            offers: None,
            chosen: say::preset(translating.settings.preset),
            slow: false,
            ais: self.ais_with(&look.others),
            draft: None,
            goes_on: usual.auto_resume,
            ends: self.ends(look),
            speech: say::speech(look.tone.speech.unwrap_or(usual.speech_level)),
            terms: say::terms(look.tone.terms.unwrap_or(usual.term_style)),
            is_rest: false,
            only_whole: false,
            blocked: None,
            limit: usual.budget_usd,
            queues: jobs.any(|job| working::is_at_work(&job.now)),
            runs,
            free: look.only.is_none() && self.has_free(look),
            by_name: self.asked_by_its_name(look).filter(|_| look.only.is_none()),
            problem: look.problem.clone(),
            map: None,
            ways: Vec::new(),
        }
    }

    fn start_of(&self, look: &Look, found: &Found) -> Start {
        let translating = &self.translating;
        let settings = &translating.settings;
        let scan = &found.scan;
        let mut offers = self.offers_of(found.offers());
        let takes_pictures =
            found.has_pictures() && !scan.scope.kinds.contains(&TextKind::Pictures);
        if !takes_pictures {
            for offer in &mut offers {
                offer.crew.retain(|member| member.key != "pictures");
            }
        }
        let chosen = usual_preset(&offers, say::preset(settings.preset));
        let offer = offers.iter().find(|offer| offer.preset == chosen);
        let is_slow = look.is_slow && offer.is_some_and(|offer| offer.slow.is_some());
        // What else comes out of a map is known at once, before it is counted again.
        let whole = found.way().map_or(scan.pending, |way| way.work.lines);
        let (lines, kept) = match &found.rest {
            // All that its translation has already.
            Some(rest) if found.is_map => (rest.lines, whole.saturating_sub(rest.lines)),
            Some(rest) => (rest.lines, found.kept.lines),
            None => (whole.saturating_sub(found.kept.lines), found.kept.lines),
        };
        let is_counting = look.counting.is_some() || look.compares || look.chooses_pack;
        // Lines that are kept are a translation too, even where there is nothing more to do.
        let takes_over = kept > 0 && !found.is_map && found.rest.is_none();
        let blocked = if is_counting {
            Some(Blocked::Counting)
        } else if offers.is_empty() {
            Some(Blocked::NoAi)
        } else if self.knows_ais()
            && offer.is_some_and(|offer| offer.crew.iter().any(|member| member.missing))
        {
            Some(if offer.is_some_and(|offer| offer.custom_roles) {
                Blocked::RoleAccount
            } else {
                Blocked::NoAi
            })
        } else if lines == 0 && !takes_pictures && !takes_over {
            Some(Blocked::Nothing)
        } else if found.has_no_room() {
            Some(Blocked::NoRoom)
        } else if look.begins {
            Some(Blocked::Starting)
        } else {
            None
        };
        let in_place = look.in_place();
        let map = scan.map.as_ref();
        let map = map.map(|map| maps::facts(map, scan, in_place, look.chooses_pack));
        let ways = scan.ways.iter().map(|way| {
            let mut offers = self.offers_of(&way.offers).into_iter();
            let offer = offers.find(|offer| offer.preset == chosen);
            let cost = offer.map(|offer| match offer.slow.filter(|_| is_slow) {
                Some(slow) => slow.cost,
                None => offer.cost,
            });
            say::way_out(way, cost.filter(|_| !is_counting))
        });
        let ways = ways.collect();
        let start = self.beginning(look);
        Start {
            lines,
            kept,
            kept_part: found.kept.was_part,
            // Where nothing is kept there is nothing to go back to.
            anew: found.keep == Keep::Nothing
                && found.rest.is_none()
                && (settings.translation.reuse_previous || found.shows_some),
            existing: scan.existing,
            shown: scan.shown,
            mended: scan.mended,
            pictures: found.pictures(),
            lost: found.lost(),
            units: found.units.clone(),
            scope: say::scope(&scan.scope, found.is_map, found.hides_code),
            unseen: found.unseen(),
            // While another AI is asked what it takes, nobody has an offer.
            offers: (!is_counting || !offers.is_empty()).then_some(offers),
            chosen,
            slow: is_slow,
            draft: look.draft.as_ref().map(|(scope, cost)| data::Draft {
                scope: say::scope(scope, found.is_map, found.hides_code),
                cost: cost.clone(),
            }),
            is_rest: found.rest.is_some(),
            only_whole: !found.is_map
                && self
                    .given_way(&look.page, None)
                    .is_some_and(|of| of.is_none_or(|scope| !found.is_a_part(scope))),
            blocked,
            // What moru.gg has is for all of it, as it is.
            free: start.free && found.is_whole() && found.rest.is_none(),
            by_name: start
                .by_name
                .filter(|_| found.is_whole() && found.rest.is_none()),
            map,
            ways,
            ..start
        }
    }

    /// Every AI there is, with what is known of what it would take.
    fn ais_with(&self, others: &HashMap<String, data::Cost>) -> Vec<OneAi> {
        let ais = accounts::ais(self).into_iter();
        ais.map(|ai| OneAi {
            cost: others.get(&*ai.id).cloned(),
            ai,
        })
        .collect()
    }

    /// The translation of this into the same language that isn't through yet.
    fn running(&self, look: &Look) -> Option<&translator::Job> {
        let job = self.translating.open_job_of(&look.page)?;
        (job.source == look.pair.0 && job.target == look.pair.1).then_some(job)
    }

    /// The language it is translated into otherwise, where this is another one.
    fn instead_of(&self, look: &Look) -> Option<Instead> {
        let place = self.translating.page(&look.page)?;
        place.into.as_ref()?;
        let usual = self.counted_for().map(|languages| languages.to.clone());
        let usual = usual.filter(|usual| *usual != look.pair.1)?;
        let mut jobs = self.translating.jobs.iter();
        let is_in = |job: &translator::Job| {
            job.applied
                && job.target == usual
                && self.translating.place_at(&job.modpack) == look.page
        };
        let pack = self.pack(&look.page);
        let given = pack.and_then(|pack| pack.note.as_ref());
        Some(Instead {
            is_in: jobs.any(is_in) || given.is_some_and(|note| note.is_in),
            language: usual.into(),
        })
    }

    /// What becomes of the translation.
    fn ends(&self, look: &Look) -> Ends {
        let is_here = self.pack(&look.page).is_some() || look.pack.map;
        match (
            is_here && self.translating.settings.auto_apply,
            look.pack.map,
        ) {
            (false, _) => Ends::Saved,
            (true, false) if self.shows_by_mod(&look.page) => {
                Ends::Shown(self.when_seen(&look.page, &look.pair.1, true))
            }
            (true, _) => Ends::PutIn,
        }
    }

    /// The pack that is looked at, if that is in the language everybody has asked moru.gg about.
    fn pack_as_usual(&self, look: &Look) -> Option<&crate::Pack> {
        let languages = self.counted_for()?;
        let pack = self.pack(&look.page);
        pack.filter(|_| languages.to == look.pair.1)
    }

    /// Whether moru.gg has a translation of just this version of a pack that isn't in it.
    fn has_free(&self, look: &Look) -> bool {
        let gift = self.pack_as_usual(look);
        let gift = gift.and_then(|pack| self.gift(pack, None));
        matches!(gift, Some(Gift::Offered(given)) if given.fits)
            || matches!(look.named, Some(Named::Has(_)))
    }

    /// What has come of asking moru.gg about it by its name. None where it isn't asked about like that, or has one.
    fn asked_by_its_name(&self, look: &Look) -> Option<ByName> {
        if self.pack(&look.page).is_some() {
            let pack = self.pack_as_usual(look)?;
            // Whoever has put one together here himself knows whose it is.
            let is_from_file = pack.record.source.is_some();
            let is_offered = self.gift(pack, None).is_some();
            let asked = self.came_of_asking(&look.page);
            return asked.filter(|_| is_from_file && !is_offered);
        }
        let translating = &self.translating;
        let may_ask = translating.settings.check_existing && translating.site.is_some();
        // Without its version nobody could say which translation is for it.
        let is_file = look.pack.missing_mods.is_some() && look.pack.version.is_some();
        if !may_ask || !is_file || look.pack.map {
            return None;
        }
        match look.named {
            None => Some(ByName::Unasked),
            Some(Named::Asking) => Some(ByName::Asking),
            Some(Named::Unanswered) => Some(ByName::Unanswered),
            Some(Named::Has(_)) => None,
            // The lines of one for another version stay as they are, and the page says so.
            Some(Named::HasNothing) => {
                let keeps = |found: &Found| found.kept.lines > 0 || found.keep == Keep::Nothing;
                let stays = look.compares || look.found().is_some_and(keeps);
                (!stays).then_some(ByName::Nothing)
            }
        }
    }

    /// Nobody knows any more what it takes, until it is counted again.
    pub(super) fn forget_price(&mut self) {
        self.translating.turn += 1;
        let counting = self.translating.turn;
        if let Some(look) = &mut self.translating.look
            && let Some(found) = &mut look.found
        {
            found.scan.offers.clear();
            for way in &mut found.scan.ways {
                way.offers.clear();
            }
            if let Some(rest) = &mut found.rest {
                rest.offers.clear();
            }
            look.others.clear();
            (look.draft, look.counting) = (None, Some(counting));
        }
    }

    /// Another AI, or another way to use one, costs something else.
    pub(super) fn count_again(&mut self, cx: &mut Context<Self>) {
        let found = self.translating.look.as_ref().and_then(Look::found);
        if let Some(scope) = found.map(|found| found.scan.scope.clone()) {
            self.count_scope(scope, cx);
        }
    }

    /// What the one before doesn't have, at the price of the AI that is in use now.
    fn count_rest(&mut self, id: String, way: Option<MapWay>, cx: &mut Context<Self>) {
        let Some(bench) = self.bench() else { return };
        self.translating.turn += 1;
        let counting = self.translating.turn;
        let Some(look) = &mut self.translating.look else {
            return;
        };
        let turn = look.turn;
        (look.counting, look.problem) = (Some(counting), None);
        let count = async move || bench.rest_offers(id, way).await;
        self.work(count, cx, move |engine, counted, cx| {
            let look = engine.look_at_turn(turn);
            let Some(look) = look.filter(|look| look.counting == Some(counting)) else {
                return;
            };
            look.counting = None;
            match (counted, &mut look.found) {
                (Ok(rest), Some(found)) => found.rest = Some(rest),
                (Err(error), _) => look.problem = Some(say::problem(&error)),
                (Ok(_), None) => {}
            }
            engine.show_translating(cx);
        });
    }

    fn count_scope(&mut self, scope: Scope, cx: &mut Context<Self>) {
        let found = self.translating.look.as_ref().and_then(Look::found);
        if let Some(found) = found.filter(|found| found.rest.is_some())
            && let Some(before) = &found.before
        {
            let way = found.is_map.then_some(found.scan.scope.way);
            return self.count_rest(before.id.clone(), way, cx);
        }
        let Some(bench) = self.bench() else { return };
        self.translating.turn += 1;
        let counting = self.translating.turn;
        let Some(look) = &mut self.translating.look else {
            return;
        };
        let turn = look.turn;
        let ((source, target), tone) = (look.pair.clone(), look.tone);
        let in_place = look.in_place();
        let Some(found) = &mut look.found else { return };
        let keep = found.keep.clone();
        // The switch is over at once, and its numbers follow.
        let before = std::mem::replace(&mut found.scan.scope, scope.clone());
        (look.counting, look.problem, look.draft) = (Some(counting), None, None);
        look.others.clear();
        self.work(
            async move || {
                let counted = bench.scope_preview_in(source, target, scope, tone, keep, in_place);
                counted.await
            },
            cx,
            move |engine, counted, cx| {
                let look = engine.look_at_turn(turn);
                let Some(look) = look.filter(|look| look.counting == Some(counting)) else {
                    return;
                };
                look.counting = None;
                let Some(found) = &mut look.found else { return };
                match counted {
                    Ok(counted) => found.recount(counted),
                    Err(error) => {
                        found.scan.scope = before;
                        look.problem = Some(say::problem(&error));
                    }
                }
                engine.know_estimate();
                engine.price_again(cx);
                engine.show_translating(cx);
            },
        );
    }

    /// Changes the settings that this and later translations go by.
    pub(crate) fn patch(&mut self, patch: serde_json::Value, cx: &mut Context<Self>) {
        let (Some(bench), serde_json::Value::Object(patch)) = (self.bench(), patch) else {
            return;
        };
        let prices_change = changes_price(&patch, &self.translating.settings);
        let reuse_enabled = patch
            .get("translation")
            .and_then(|group| group.get("reuse_previous"))
            .and_then(serde_json::Value::as_bool)
            == Some(true);
        self.advanced.saving += 1;
        self.advanced.problem = None;
        self.advanced.cause = None;
        if prices_change {
            self.translating.turn += 1;
            let counting = self.translating.turn;
            if let Some(look) = &mut self.translating.look
                && look.found.is_some()
            {
                look.counting = Some(counting);
                look.draft = None;
            }
            self.show_translating(cx);
        }
        cx.emit(Changed::Settings);
        self.work(
            async move || bench.patch_settings(patch).await,
            cx,
            move |engine, kept, cx| {
                engine.advanced.saving -= 1;
                match kept {
                    Ok(settings) => {
                        let refresh_roles = engine.roles_need_refresh(&settings);
                        let found_shared = engine.translating.finds_shared();
                        engine.translating.settings = settings;
                        if engine.translating.finds_shared() != found_shared {
                            engine.turn_finding(cx);
                        }
                        if refresh_roles {
                            engine.look_at_roles(cx);
                        }
                        if prices_change {
                            engine.count_again(cx);
                        }
                        if reuse_enabled {
                            let earlier = engine.translating.look.as_ref().and_then(|look| {
                                let found = look.found.as_ref()?;
                                (!found.is_map && found.rest.is_none())
                                    .then(|| (look.turn, found.folder.clone()))
                            });
                            if let Some((turn, folder)) = earlier {
                                engine.keep_earlier(turn, folder, cx);
                            }
                        }
                        engine.show_translating(cx);
                        engine.count_next(cx);
                    }
                    Err(error) => {
                        log::warn!("the settings can't be kept: {error}");
                        let problem = moru_frame::Both {
                            ko: "설정을 저장하지 못했어요".into(),
                            en: "Could not save settings".into(),
                        };
                        engine.say(problem.say(cx), cx);
                        engine.advanced.problem = Some(problem);
                        engine.advanced.cause = Some(error.into());
                        if prices_change {
                            engine.count_again(cx);
                        }
                    }
                }
                cx.emit(Changed::Settings);
            },
        );
    }

    pub(super) fn act_on_look(&mut self, page: &str, act: Act, cx: &mut Context<Self>) {
        let is_here = self.pack(page).is_some();
        let look = self.translating.look.as_mut();
        let Some(look) = look.filter(|look| look.page == page) else {
            return;
        };
        match act {
            Act::CheckAgain => self.look_through(page, cx),
            Act::SetLanguages(source, target) => {
                let (source, target) = match source == target {
                    // Picked for both, a language takes the place of the other, which takes its own.
                    true => (look.pair.1.clone(), look.pair.0.clone()),
                    false => (source.to_string(), target.to_string()),
                };
                let mut pages = self.translating.pages.iter_mut();
                if let Some(place) = pages.find(|place| place.id == page) {
                    // Whoever chooses it here means this one. All the others go by the settings.
                    (place.from, place.into) = (Some(source), Some(target));
                }
                self.look_through(page, cx);
            }
            Act::TranslateAnyway => {
                look.is_ready = true;
                if let Some(found) = &mut look.found {
                    let nothing = match found.is_map {
                        true => Keep::Usual,
                        false => Keep::Nothing,
                    };
                    if std::mem::replace(&mut found.keep, nothing.clone()) != nothing {
                        self.count_again(cx);
                    }
                }
            }
            Act::TranslateRest => {
                if let Some(found) = &mut look.found {
                    found.keep = match &found.shared {
                        Some(shared) => Keep::OfMap(shared.id.clone()),
                        None => Keep::Usual,
                    };
                    // There may be nothing to begin with, as at first.
                    look.is_ready = !matches!(look.looked, Looked::Nothing { .. });
                    self.count_again(cx);
                }
            }
            Act::TakeShared if look.pack.map => self.take_map(cx),
            Act::TakeShared if is_here => self.apply_shared(page, None, cx),
            Act::TakeShared => self.take_for_file(cx),
            Act::FindByName => {
                if is_here {
                    self.find_shared_by_name(page, cx);
                }
                self.ask_by_name(cx);
            }
            Act::Install => self.take_in_file(cx),
            Act::TranslateFile => {
                let mut pages = self.translating.pages.iter_mut();
                if let Some(place) = pages.find(|place| place.id == page) {
                    place.takes_file = true;
                }
                self.look_through(page, cx);
            }
            Act::ChooseMapPack { zip } => {
                let choose = async move |bench: Bench| bench.choose_map_pack(zip).await;
                self.choose_map_pack(choose, cx);
            }
            Act::ClearMapPack => {
                let clear = async |bench: Bench| {
                    bench.clear_map_pack().await?;
                    Ok(Some(()))
                };
                self.choose_map_pack(clear, cx);
            }
            Act::TakeOffered => {
                let scan = look.found().map(|found| &found.scan);
                let offered = scan.and_then(|scan| scan.offered.as_ref());
                if let Some(path) = offered.map(|offered| PathBuf::from(&offered.path)) {
                    self.give_pack(path, cx);
                }
            }
            Act::ChooseMap { zip } => self.choose_map(page, zip, cx),
            Act::Give(files) => self.give(page, files, cx),
            Act::SetInPlace(here) => {
                look.copies = !here;
                // A copy may need less room on the disk, or more.
                self.count_again(cx);
            }
            Act::Choose(preset) => {
                let preset = say::chosen_preset(preset);
                self.translating.settings.preset = preset;
                self.know_estimate();
                self.patch(json!({ "preset": preset }), cx);
            }
            Act::SetSlow(on) => look.is_slow = on,
            Act::SetScope(scope) => {
                if let Some(scope) = self.chosen(&scope) {
                    self.count_scope(scope, cx)
                }
            }
            Act::PriceScope(scope) => self.price_draft(&scope, cx),
            Act::PriceAis => self.price_ais(cx),
            Act::UseAi(ai) => self.connect_ai(&ai, cx),
            Act::SetTone(speech, terms) => {
                look.tone = Tone {
                    speech: Some(say::chosen_speech(speech)),
                    terms: Some(say::chosen_terms(terms)),
                };
                // Lines that were translated before are only kept where they were written the same way.
                self.count_again(cx);
            }
            Act::Begin(agreed) => self.begin_job(&agreed, cx),
            Act::Watch => {
                let look = self.translating.look.as_ref();
                let job = look.and_then(|look| self.running(look));
                if let Some(job) = job.map(|job| job.id.clone()) {
                    self.open_job(page, &job, cx);
                }
            }
            // The others are for a job.
            _ => {}
        }
    }

    /// Has the mods of a pack's file come. What it becomes is translated from there on like any other pack.
    fn take_in_file(&mut self, cx: &mut Context<Self>) {
        let look = self.translating.look.as_mut();
        let Some(look) = look.filter(|look| look.comes.is_none()) else {
            return;
        };
        if let Looked::File { problem, .. } = &mut look.looked {
            *problem = None;
        }
        let (turn, file) = (look.turn, PathBuf::from(&*look.page));
        self.show_translating(cx);
        let launcher = self.launcher.clone();
        let open = async move || import::open_file(&launcher, &file).await;
        self.work(open, cx, move |engine, opened, cx| {
            if engine.look_at_turn(turn).is_none() {
                return;
            }
            match opened {
                Ok(pack) => {
                    let job = engine.unpack(pack.source.name.clone(), Arc::new(pack), cx);
                    let job = job.made(move |engine, id, cx| {
                        engine.find_out_about(vec![id.to_owned()], cx);
                        engine.file_is_pack(turn, id, cx);
                    });
                    let job = engine.begin(job, cx);
                    if let Some(look) = engine.look_at_turn(turn) {
                        look.comes = Some(job);
                    }
                    engine.follow_file(turn, job, cx);
                }
                Err(error) => {
                    engine.met(&error, cx);
                    // Of what is in a file only the numbers of CurseForge's have to be asked for.
                    let code = words::no_curseforge(&error).map_or("failed", no_mods);
                    let detail = SharedString::from(error.to_string());
                    if let Some(look) = engine.look_at_turn(turn) {
                        look.fail(data::Problem {
                            code: code.into(),
                            detail,
                        });
                    }
                }
            }
            engine.show_translating(cx);
        });
    }

    /// Shows how far its mods are for as long as they come.
    fn follow_file(&mut self, turn: u64, job: JobId, cx: &mut Context<Self>) {
        cx.spawn(async move |engine, cx| {
            loop {
                cx.background_executor().timer(FAR).await;
                let show = |engine: &mut Self, cx: &mut Context<Self>| {
                    let comes = engine.job(job).is_some_and(|job| !job.is_done());
                    let Some(look) = engine.look_at_turn(turn) else {
                        return false;
                    };
                    if !comes {
                        // Given up, or stopped by something that the downloads say.
                        look.comes = None;
                    }
                    engine.show_translating(cx);
                    comes
                };
                if !engine.update(cx, show).unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
    }

    fn file_is_pack(&mut self, turn: u64, id: &str, cx: &mut Context<Self>) {
        if let Some(look) = self.look_at_turn(turn)
            && let Looked::File { installed, .. } = &mut look.looked
        {
            *installed = Some(id.to_owned().into());
            self.show_translating(cx);
        }
    }

    /// The choice as the translator has it.
    fn chosen(&self, scope: &data::Scope) -> Option<Scope> {
        let look = self.translating.look.as_ref()?;
        let found = look.found.as_ref()?;
        let mut scope = say::chosen_scope(scope);
        // Nobody was asked about what the game never shows.
        if found.hides_code {
            scope.kinds.insert(TextKind::Code);
        }
        let given_way = self.given_way(&look.page, None).filter(|_| !found.is_map);
        Some(match given_way {
            Some(of) => leave_in(scope, &found.usual, of),
            None => scope,
        })
    }

    /// What it would take without what somebody thinks of leaving out.
    fn price_draft(&mut self, scope: &data::Scope, cx: &mut Context<Self>) {
        let Some(bench) = self.bench() else { return };
        let Some(scope) = self.chosen(scope) else {
            return;
        };
        let Some(look) = &mut self.translating.look else {
            return;
        };
        let turn = look.turn;
        let (source, target) = look.pair.clone();
        look.draft = Some((scope.clone(), None));
        let asked = scope.clone();
        let count = async move || {
            let counted = bench.scope_price(source, target, asked);
            counted.await
        };
        self.work(count, cx, move |engine, counted, cx| {
            let wanted = say::preset(engine.translating.settings.preset);
            let offers = match counted {
                Ok(counted) => engine.offers_of(&counted.offers),
                Err(error) => {
                    log::info!("nobody knows what this choice takes: {error}");
                    Vec::new()
                }
            };
            let chosen = usual_preset(&offers, wanted);
            let mut offers = offers.into_iter();
            let offer = offers.find(|offer| offer.preset == chosen);
            let look = engine.look_at_turn(turn);
            // Something else may be chosen by now.
            if let Some(look) = look
                && let Some((drafted, cost)) = &mut look.draft
                && *drafted == scope
            {
                let is_slow = look.is_slow;
                *cost = offer.map(|offer| match offer.slow.filter(|_| is_slow) {
                    Some(slow) => slow.cost,
                    None => offer.cost,
                });
                engine.show_translating(cx);
            }
        });
    }

    /// What it would take with each of the other AIs that are connected.
    fn price_ais(&mut self, cx: &mut Context<Self>) {
        let Some(bench) = self.bench() else { return };
        let Some(look) = &self.translating.look else {
            return;
        };
        let (turn, (source, target)) = (look.turn, look.pair.clone());
        let is_open = |found: &Found| found.rest.is_none();
        let is_counted = look.counting.is_none() && !look.compares;
        if !is_counted || !look.found().is_some_and(is_open) || !look.others.is_empty() {
            return;
        }
        let others = accounts::ais(self).into_iter();
        let others = others.filter(|ai| ai.is_connected() && !ai.in_use);
        let others: Vec<String> = others.map(|ai| ai.id.to_string()).collect();
        if others.is_empty() {
            return;
        }
        let ask = async move || bench.offers_of(source, target, others).await;
        self.work(ask, cx, move |engine, asked, cx| {
            let asked = match asked {
                Ok(asked) => asked,
                Err(error) => {
                    return log::info!("nobody knows what the other AIs take: {error}");
                }
            };
            // The page has a line of its own for the best one of an AI.
            let wanted = say::preset(engine.translating.settings.preset);
            let wanted = match wanted {
                data::Preset::Best => data::Preset::Balanced,
                wanted => wanted,
            };
            let costs = asked.into_iter().filter_map(|ai| {
                let offers = engine.offers_of(&ai.offers);
                let chosen = usual_preset(&offers, wanted);
                let mut offers = offers.into_iter();
                let offer = offers.find(|offer| offer.preset == chosen)?;
                Some((ai.provider, offer.cost))
            });
            let costs: HashMap<_, _> = costs.collect();
            if let Some(look) = engine.look_at_turn(turn) {
                look.others = costs;
                engine.show_translating(cx);
            }
        });
    }

    pub(super) fn choose_map_pack<Given: Send + 'static>(
        &mut self,
        choose: impl AsyncFnOnce(Bench) -> Result<Option<Given>, String> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(bench) = self.bench() else { return };
        let look = self.translating.look.as_mut();
        let Some(look) = look.filter(|look| look.pack.map && !look.chooses_pack) else {
            return;
        };
        (look.chooses_pack, look.problem) = (true, None);
        let turn = look.turn;
        self.work(
            async move || choose(bench).await,
            cx,
            move |engine, chosen, cx| {
                let Some(look) = engine.look_at_turn(turn) else {
                    return;
                };
                look.chooses_pack = false;
                match chosen {
                    // Its lines are others now.
                    Ok(Some(_)) => engine.scan_again(cx),
                    Ok(None) => {}
                    Err(error) => look.fail(say::problem(&error)),
                }
                engine.show_translating(cx);
            },
        );
    }

    /// Counts the lines of a map once more, with the resource pack it has now.
    fn scan_again(&mut self, cx: &mut Context<Self>) {
        let Some(bench) = self.bench() else { return };
        let Some(look) = &mut self.translating.look else {
            return;
        };
        if !look.is_ready {
            let page = look.page.clone();
            return self.look_into_open(&page, cx);
        }
        look.chooses_pack = true;
        let (turn, pair) = (look.turn, look.pair.clone());
        let wished = look.found().map(|found| found.scan.scope.clone());
        let page = look.page.clone();
        let scan = async move || {
            let scan = bench.scan_selected(pair.0.clone(), pair.1.clone(), |_| {});
            let mut scan = scan.await?;
            settle_way(&bench, &pair, &mut scan, wished).await?;
            Ok::<_, String>(scan)
        };
        self.work(scan, cx, move |engine, scan, cx| {
            let Some(look) = engine.look_at_turn(turn) else {
                return;
            };
            look.chooses_pack = false;
            match (scan, &mut look.found) {
                (Ok(scan), Some(found)) => {
                    let with = With::of(&scan);
                    found.units = say::units(&scan.units, false);
                    (found.scan, found.kept) = (scan, Kept::default());
                    engine.read_with(&page, with);
                }
                (Err(error), _) => look.fail(say::problem(&error)),
                (Ok(_), None) => {}
            }
            engine.show_translating(cx);
        });
    }

    /// Looks once more at what is open already, so that what was chosen for it stays.
    fn look_into_open(&mut self, page: &str, cx: &mut Context<Self>) {
        let Some(bench) = self.bench() else { return };
        self.translating.turn += 1;
        let turn = self.translating.turn;
        let asks_site = self.translating.settings.check_existing && self.translating.site.is_some();
        let look = self.translating.look.as_mut();
        let Some(look) = look.filter(|look| look.page == page) else {
            return;
        };
        (look.turn, look.looked, look.found) = (turn, nothing_seen(), None);
        let (source, target) = look.pair.clone();
        let see = async move || {
            let scan = bench.scan_selected(source.clone(), target.clone(), |_| {});
            let scan = scan.await?;
            let shared = match asks_site && scan.pending > 0 {
                true => bench.shared_map(source.clone(), target.clone()).await.ok(),
                false => None,
            };
            Ok::<_, String>(Seen {
                pair: (source, target),
                metadata: None,
                lies: None,
                there: There::Text(Box::new(Found {
                    folder: scan.folder.clone(),
                    is_map: true,
                    left: None,
                    shows_some: false,
                    units: say::units(&scan.units, false),
                    kept: Kept::default(),
                    keep: Keep::Usual,
                    shared: shared.flatten(),
                    before: None,
                    rest: None,
                    // Mods are left out of modpacks only.
                    usual: usual_scope(std::iter::empty(), &[], &scan.scope),
                    hides_code: false,
                    scan,
                })),
            })
        };
        self.work(see, cx, move |engine, seen, cx| {
            engine.seen(turn, seen, cx);
            engine.show_translating(cx);
        });
    }

    /// Begins for what somebody has read and agreed to, and for nothing else.
    fn begin_job(&mut self, agreed: &data::Cost, cx: &mut Context<Self>) {
        let Some(bench) = self.bench() else { return };
        let Some(look) = &self.translating.look else {
            return;
        };
        let Some(found) = look.found() else { return };
        let start = self.start_of(look, found);
        let scope = &found.scan.scope;
        let given_way = self.given_way(&look.page, None);
        let given_way = given_way.filter(|_| !found.is_map && !start.is_rest);
        // It was chosen before the translation came that it would take the place of.
        if given_way.is_some_and(|of| leave_in(scope.clone(), &found.usual, of) != *scope) {
            let page = look.page.clone();
            let into = self
                .translating
                .page(&page)
                .and_then(|page| page.into.clone());
            return self.look_for(&page, None, into, cx);
        }
        let shown = start.offers.as_deref().unwrap_or_default();
        let can_begin = start.blocked.is_none() && !start.runs;
        if !can_begin || !is_agreed(shown, start.chosen, start.slow, agreed) {
            return;
        }
        let mut offers = found.offers().iter();
        let Some(offer) = offers.find(|offer| say::preset(offer.preset) == start.chosen) else {
            return;
        };
        let quote = offer.slow.as_ref().filter(|_| start.slow);
        let quote = quote.unwrap_or(&offer.quote);
        let expected = quote.minutes.map(|minutes| (minutes, quote.parts.clone()));
        let order = Order {
            preset: Some(offer.preset),
            price: say::price(quote),
            without_limit: quote.unpriced.is_some(),
            ..Order::default()
        };
        let expect = move |engine: &mut Self, job: &str, settings: Option<translator::Settings>| {
            if let Some(settings) = settings {
                engine.translating.settings = settings;
            }
            if let Some((minutes, parts)) = expected {
                let heard = &mut engine.translating.heard;
                heard
                    .entry(job.to_owned())
                    .or_default()
                    .expect(minutes, &parts);
            }
        };
        if let (Some(before), true) = (&found.before, found.rest.is_some()) {
            let id = before.id.clone();
            let is_map = found.is_map;
            let order = Order {
                ai: self.used_ai().map(str::to_owned),
                scope: is_map.then(|| found.scan.scope.clone()),
                in_place: look.goes_in(),
                apply: is_map.then_some(true),
                ..order
            };
            let go_on = async move || Ok((bench.resume_job(id, order).await?, None));
            return self.make_job(go_on, expect, cx);
        }
        let order = Order {
            // What comes out of a map is all there is of its translation.
            apply: Some(found.is_map || start.ends != Ends::Saved),
            slow: Some(start.slow),
            scope: Some(found.scan.scope.clone()),
            tone: look.tone,
            keep: match &found.keep {
                Keep::OfMap(id) => Some(id.clone()),
                Keep::Usual | Keep::Nothing => None,
            },
            anew: found.keep == Keep::Nothing,
            in_place: look.goes_in(),
            ..order
        };
        let (source, target) = look.pair.clone();
        let begin = async move || {
            let job = bench.start_job(source, target, order).await?;
            Ok((job, Some(bench.settings())))
        };
        self.make_job(begin, expect, cx);
    }

    /// Has a job made of what is looked at, and shows that from then on.
    fn make_job<With: Send + 'static>(
        &mut self,
        make: impl AsyncFnOnce() -> Result<(translator::Job, With), String> + Send + 'static,
        with: impl FnOnce(&mut Self, &str, With) + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(look) = &mut self.translating.look else {
            return;
        };
        if std::mem::replace(&mut look.begins, true) {
            return;
        }
        look.problem = None;
        let (turn, page) = (look.turn, look.page.clone());
        self.work(make, cx, move |engine, made, cx| {
            match made {
                Ok((job, more)) => {
                    let id = job.id.clone();
                    with(engine, &id, more);
                    engine.follow(job, cx);
                    // Unless somebody has gone on to something else there.
                    if engine.look_at_turn(turn).is_some() {
                        engine.show_made(&page, &id, cx);
                    }
                }
                Err(error) => {
                    if let Some(look) = engine.look_at_turn(turn) {
                        look.begins = false;
                        look.fail(say::problem(&error));
                    }
                }
            }
            engine.show_translating(cx);
        });
    }

    fn show_made(&mut self, page: &str, id: &str, cx: &mut Context<Self>) {
        self.translating.look = None;
        let mut pages = self.translating.pages.iter_mut();
        if let Some(place) = pages.find(|place| place.id == page) {
            (place.job, place.only) = (Some(id.to_owned()), None);
            (place.instead, place.with, place.more) = (None, With::Found, None);
        }
        let job = self.translating.job(id);
        if job.is_some_and(working::is_done) {
            self.read_finished(id, cx);
        }
    }

    /// Asks moru.gg about a pack's file by its name, because somebody has pressed for that.
    fn ask_by_name(&mut self, cx: &mut Context<Self>) {
        let Some(bench) = self.bench() else { return };
        let Some(look) = &mut self.translating.look else {
            return;
        };
        let Some(found) = &look.found else { return };
        let (turn, folder, target) = (look.turn, found.folder.clone(), look.pair.1.clone());
        // Nobody should agree to a price for lines that it may have.
        (look.named, look.compares) = (Some(Named::Asking), true);
        let asked = folder.clone();
        let ask = async move || bench.existing_by_name(asked, target).await;
        self.work(ask, cx, move |engine, found, cx| {
            let Some(look) = engine.look_at_turn(turn) else {
                return;
            };
            let named = match found {
                Ok(Some(found)) if found.exact => Named::Has(found.pack_id),
                Ok(_) => Named::HasNothing,
                Err(error) => {
                    log::info!("nobody says which translations {folder} has: {error}");
                    Named::Unanswered
                }
            };
            (look.named, look.compares) = (Some(named), false);
            engine.keep_earlier(turn, folder, cx);
            engine.show_translating(cx);
        });
    }

    /// Gets what moru.gg has of a pack's file, as files for whoever plays it.
    fn take_for_file(&mut self, cx: &mut Context<Self>) {
        let Some(bench) = self.bench() else { return };
        let Some(look) = &self.translating.look else {
            return;
        };
        let Some(Named::Has(id)) = &look.named else {
            return;
        };
        let (id, (source, target)) = (id.clone(), look.pair.clone());
        self.make_job(
            async move || Ok((bench.take_existing(id, source, target, |_| {}).await?, ())),
            |_, _, ()| {},
            cx,
        );
    }

    /// Gets what moru.gg has of a map.
    fn take_map(&mut self, cx: &mut Context<Self>) {
        let Some(bench) = self.bench() else { return };
        let Some(look) = &mut self.translating.look else {
            return;
        };
        let (source, target) = look.pair.clone();
        let shared = look.found.as_ref().and_then(|found| found.shared.as_ref());
        let Some(shared) = shared else { return };
        let (id, url) = (shared.id.clone(), shared.url.clone());
        if let Looked::SharedMap {
            taking, problem, ..
        } = &mut look.looked
        {
            (*taking, *problem) = (true, None);
        }
        self.make_job(
            async move || Ok((bench.take_map(id, url, source, target).await?, ())),
            |_, _, ()| {},
            cx,
        );
    }
}

/// Whether the price somebody has read is still the price of what he pressed the button for.
fn is_agreed(offers: &[Offer], chosen: data::Preset, is_slow: bool, agreed: &data::Cost) -> bool {
    let mut offers = offers.iter();
    let Some(offer) = offers.find(|offer| offer.preset == chosen) else {
        return false;
    };
    let slow = offer.slow.as_ref().filter(|_| is_slow);
    let cost = slow.map_or(&offer.cost, |slow| &slow.cost);
    let said = |cost: &data::Cost| {
        let payer = &cost.payer;
        let to = (payer.kind, payer.provider.clone());
        (to, cost.usd, cost.cap, cost.unpriced.clone())
    };
    said(cost) == said(agreed)
}

impl Look {
    /// Says what went wrong where it stands.
    fn fail(&mut self, why: data::Problem) {
        if self.is_ready {
            self.problem = Some(why);
            return;
        }
        match &mut self.looked {
            Looked::SharedMap {
                taking, problem, ..
            } => (*taking, *problem) = (false, Some(why)),
            Looked::File { problem, .. } => *problem = Some(why),
            looked => *looked = Looked::Failed { problem: why },
        }
    }
}

fn loader_of(pack: &crate::Pack) -> Option<SharedString> {
    let loader = pack.record.loader.as_ref();
    loader.map(|loader| loader.kind.name().into())
}

/// The best way there is that is no better than what somebody wants.
pub(super) fn usual_preset(offers: &[Offer], wanted: data::Preset) -> data::Preset {
    let place = |preset: data::Preset| preset as u8;
    let fitting = offers
        .iter()
        .map(|offer| offer.preset)
        .filter(|preset| place(*preset) <= place(wanted));
    fitting
        .max_by_key(|preset| place(*preset))
        .or(offers.first().map(|offer| offer.preset))
        .unwrap_or(wanted)
}

/// What the files themselves say, where the launcher knows nothing.
fn with_metadata(pack: &Pack, metadata: &InstanceMetadata) -> Pack {
    let own = |known: &Option<SharedString>, said: &Option<String>| {
        known.clone().or_else(|| said.clone().map(Into::into))
    };
    // Only a pack of the launcher's has a game.
    let is_known = pack.minecraft.is_some() && !metadata.map;
    Pack {
        name: match (&metadata.name, is_known) {
            (Some(name), false) => name.clone().into(),
            _ => pack.name.clone(),
        },
        version: own(&pack.version, &metadata.version),
        minecraft: match metadata.map {
            true => metadata.minecraft_version.clone().map(Into::into),
            false => own(&pack.minecraft, &metadata.minecraft_version),
        },
        loader: own(&pack.loader, &metadata.loader),
        map: metadata.map,
        missing_mods: metadata.zip.map(|zip| zip.missing_mods),
        ..pack.clone()
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        io::{BufRead, BufReader, Write},
        net::TcpListener,
        path::Path,
        thread,
    };

    use moru_core::archive::{Archive, NewMember, write_zip};
    use moru_launcher::{
        CancellationToken, Config, Languages, LoaderKind, LoaderVersion, Sources, Speech, Version,
        Whose,
    };
    use translator::{Environment, FolderPurpose, PreviousPreview, Shell, ToolPickKind};
    use url::Url;

    use super::*;
    use crate::{ground::threads, showing::ByMod, workbench::shell::Window};

    fn offer(preset: data::Preset) -> Offer {
        Offer {
            preset,
            crew: Vec::new(),
            custom_roles: false,
            minutes: None,
            cost: data::Cost {
                payer: say::payer("ollama", &[]),
                usd: None,
                cap: None,
                share: None,
                unpriced: None,
            },
            model: "a".into(),
            reads: data::Reads::Odd,
            slow: None,
            blind: false,
        }
    }

    #[test]
    fn changing_care_or_an_unchanged_value_keeps_the_quotes_already_shown() {
        let settings = translator::Settings {
            translation: translator::TranslationDefaults {
                batch_size: 2,
                reuse_previous: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let changes =
            |patch: serde_json::Value| changes_price(patch.as_object().unwrap(), &settings);
        assert!(!changes(json!({ "preset": "best" })));
        assert!(!changes(json!({ "translation": { "auto_resume": false } })));
        assert!(!changes(
            json!({ "translation": { "batch_size": settings.translation.batch_size } })
        ));
        assert!(!changes(json!({ "auto_upload": true, "notify": false })));
        assert!(changes(json!({ "translation": { "batch_size": 1 } })));
        assert!(changes(
            json!({ "translation": { "reuse_previous": false } })
        ));
        assert!(changes(json!({ "terms_model": "ollama/another" })));
    }

    #[test]
    fn what_the_last_one_left_out_is_wanted_the_next_time() {
        let mods = ["create".to_owned(), "farmersdelight".to_owned()];
        let usual = |last: &Scope| usual_scope(mods.iter(), &["Create".to_owned()], last);
        let quests_only = Scope {
            kinds: [TextKind::Language, TextKind::Pictures].into(),
            ..Scope::default()
        };
        let next = usual(&quests_only);
        assert!(!next.within(&quests_only));
        assert_eq!(next.mods, ["create".to_owned()].into());
        // Pictures were not wanted, and nobody has said that they are now.
        assert_eq!(next.kinds, [TextKind::Pictures].into());
        // Such a one is through with all that there is.
        for whole in [Scope::default(), next.clone()] {
            assert!(usual(&whole).within(&whole));
        }
    }

    #[test]
    fn nothing_is_left_out_that_the_translation_in_the_game_has() {
        let out = |mods: &[&str], purposes: &[Purpose]| Scope {
            mods: mods.iter().map(|&id| id.to_owned()).collect(),
            purposes: purposes.iter().copied().collect(),
            ..Scope::default()
        };
        let usual = out(&["jei"], &[]);
        let chosen = out(
            &["jei", "create", "botania"],
            &[Purpose::Quests, Purpose::Menus],
        );
        // Nobody has the quests of that one yet, nor what it says of the mod.
        let in_game = out(&["botania"], &[Purpose::Quests]);
        let left = leave_in(chosen.clone(), &usual, Some(&in_game));
        assert_eq!(left, out(&["jei", "botania"], &[Purpose::Quests]));
        // What moru.gg has is for all of it.
        assert_eq!(leave_in(chosen, &usual, None), usual);
    }

    #[test]
    fn nothing_begins_at_a_price_that_nobody_has_read() {
        let cost = |usd: f64| data::Cost {
            payer: say::payer("google", &[]),
            usd: Some(data::Span(usd * 0.8, usd * 1.3)),
            cap: Some(usd * 2.),
            share: None,
            unpriced: None,
        };
        let offers = |usd: f64| {
            let slow = Some(Slow {
                minutes: None,
                cost: cost(usd / 2.),
            });
            let balanced = Offer {
                cost: cost(usd),
                slow,
                ..offer(data::Preset::Balanced)
            };
            let best = Offer {
                cost: cost(usd * 2.),
                ..offer(data::Preset::Best)
            };
            [balanced, best]
        };
        let (balanced, best) = (data::Preset::Balanced, data::Preset::Best);
        let begins = |usd, chosen, is_slow, agreed: data::Cost| {
            is_agreed(&offers(usd), chosen, is_slow, &agreed)
        };
        assert!(begins(10., balanced, false, cost(10.)));
        assert!(begins(10., balanced, true, cost(5.)));
        // What was chosen, how fast it is or what it costs has become another since.
        assert!(!begins(10., best, false, cost(10.)));
        assert!(!begins(10., balanced, true, cost(10.)));
        assert!(!begins(10.01, balanced, false, cost(10.)));
        assert!(!is_agreed(&[], balanced, false, &cost(10.)));
        // That no limit can be kept is something else than the one that was agreed to.
        let unpriced = data::Cost {
            unpriced: Some("a".into()),
            ..cost(10.)
        };
        assert!(!begins(10., balanced, false, unpriced));
    }

    /// The translator asks nobody anything here.
    struct Nobody;

    impl Shell for Nobody {
        fn pick_folder(&self, _: FolderPurpose, _: &str) -> Result<Option<PathBuf>, String> {
            Ok(None)
        }

        fn pick_tool_path(&self, _: ToolPickKind, _: &str) -> Result<Option<PathBuf>, String> {
            Ok(None)
        }

        fn confirm(&self, _: &str, _: &str) -> Result<bool, String> {
            Ok(false)
        }

        fn open_browser(&self, _: &Url) -> Result<(), String> {
            Ok(())
        }
    }

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn quests(title: &str, about: &str) -> String {
        format!(
            r#"{{ id: "0000000000000001", title: "{title}", quests: [{{ id: "0000000000000002", description: ["{about}"] }}] }}"#
        )
    }

    fn alone(root: &Path) -> Bench {
        asking(root, Arc::new(Nobody))
    }

    fn asking(root: &Path, shell: Arc<dyn Shell>) -> Bench {
        let place = Environment::Portable {
            fixture: root.to_owned(),
            model_origin: None,
            web_origin: None,
        };
        Bench::new(root.join("translations"), place, shell).unwrap()
    }

    /// A pack as the launcher counts it, which its page says, and as the translator finds it.
    async fn seen(launcher: &Launcher, bench: &Bench, pack: &Instance) -> (Speech, Found) {
        let languages = Languages {
            from: "en_us".to_owned(),
            to: "ko_kr".to_owned(),
        };
        let asked = Asked {
            folder: launcher.game_folder(pack),
            with: With::Found,
            wished: None,
            more: None,
            pictures: PathBuf::new(),
            pair: (languages.from.clone(), languages.to.clone()),
            asks_site: false,
            skips: Vec::new(),
            before: Vec::new(),
            takes_file: false,
            only_whole: false,
            of: Some((launcher.clone(), pack.clone())),
            offer: None,
        };
        let (sources, cancel) = (Sources::default(), CancellationToken::new());
        let speech = launcher.speech(pack, &languages, &sources, &cancel).await;
        let seen = see(bench, asked, unbounded_channel().0).await.unwrap();
        let There::Text(found) = seen.there else {
            panic!("there is text in it");
        };
        (speech.unwrap(), *found)
    }

    /// How many lines are left on the page, and how many somebody pays for.
    async fn left(launcher: &Launcher, bench: &Bench, pack: &Instance) -> (usize, usize) {
        let (speech, found) = seen(launcher, bench, pack).await;
        (speech.all().left(), found.scan.pending)
    }

    /// A mod with text in its code.
    const SAMPLE: &[u8] =
        include_bytes!("../../../../crates/moru-core/tests/fixtures/code/sample.jar");

    /// It has 망치 for the games that runs in.
    fn with_mangchi(root: &Path) -> Launcher {
        with_words(root, None)
    }

    /// The same with what moru.gg has for that at `words`.
    fn with_words(root: &Path, words: Option<String>) -> Launcher {
        let jar = root.join("mangchi-0.1.0.jar");
        write(&jar, "");
        let mangchi = moru_launcher::Mangchi {
            jar,
            files: None,
            fonts: None,
        };
        let config = Config {
            mangchi: Some(mangchi),
            words,
            ..Config::new(root, "test")
        };
        Launcher::new(config).unwrap()
    }

    /// moru.gg on this computer, which has a word for the sword of the mod `ours`. Says where.
    fn a_sword() -> String {
        const WORDS: &str = r#"{"lang":{"item.ours.sword":[["오래된 검"]]}}"#;
        const SHA256: &str = "62fcce7550333b665e5ca31f8e8d26fcb0e93085364aa54ead4567e465d3fa4d";
        let index = json!({"format": 1, "made": "2026-12-26T03:00:00Z", "packs": [], "modpacks": [],
            "files": {"ours": [SHA256, WORDS.len(), [0]]}});
        let socket = TcpListener::bind("127.0.0.1:0").unwrap();
        let words = format!("http://{}/words", socket.local_addr().unwrap());
        thread::spawn(move || {
            for stream in socket.incoming() {
                let mut stream = stream.unwrap();
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let asked = lines.next().unwrap().unwrap();
                lines.find(|line| line.as_ref().unwrap().is_empty());
                let (status, body) = match asked.split(' ').nth(1).unwrap() {
                    "/words/1.20.1/forge/ko_kr.json.gz" => (200, index.to_string()),
                    file if file.contains(SHA256) => (200, WORDS.to_owned()),
                    _ => (404, String::new()),
                };
                let size = body.len();
                let head = format!(
                    "HTTP/1.1 {status} x\r\ncontent-length: {size}\r\nconnection: close\r\n\r\n"
                );
                stream.write_all((head + &body).as_bytes()).unwrap();
            }
        });
        words
    }

    fn under(kind: LoaderKind, game: &str) -> Version {
        Version {
            game: game.to_owned(),
            loader: Some(LoaderVersion {
                kind,
                version: "47.4.0".to_owned(),
            }),
        }
    }

    /// A mod with a line the game asks for, a book in its `data`, and a page that its code opens in its own jar.
    fn tales() -> Vec<u8> {
        let reads = include_bytes!("../../../../crates/moru-core/tests/fixtures/code/reads.jar");
        let mut reads = Archive::from_bytes(reads.to_vec()).unwrap();
        let scroll = reads.read("reads/Scroll.class").unwrap().unwrap();
        let members: [(&str, &[u8]); 4] = [
            (
                "assets/tales/lang/en_us.json",
                br#"{"item.tales.lamp": "Old lamp"}"#,
            ),
            (
                "data/tales/patchouli_books/tales/en_us/entries/first.json",
                br#"{"name": "The first page", "pages": ["Once upon a time"]}"#,
            ),
            (
                "assets/reads/text/story_en_us.txt",
                b"The mill\nIt stands by the river.\n",
            ),
            ("reads/Scroll.class", &scroll),
        ];
        let members = members.map(|(name, data)| NewMember {
            name,
            data,
            deflate: false,
        });
        write_zip(&members).unwrap()
    }

    #[test]
    fn a_picked_part_has_as_many_lines_as_the_page_says() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let (launcher, bench) = (with_mangchi(&root), alone(&root));
        let english = json!({
            "item.ours.sword": "Old sword",
            "block.ours.forge": "Star forge",
            "gui.ours.title": "All weapons",
            "ours.book.first": "How to begin",
        });
        let english = english.to_string();
        let count = async |version: Version| {
            let pack = Instance::new("Ours", &version).unwrap();
            launcher.save(&pack).await.unwrap();
            let game = launcher.game_folder(&pack);
            fs::create_dir_all(game.join("mods")).unwrap();
            fs::write(game.join("mods/sample.jar"), SAMPLE).unwrap();
            write(&game.join("resourcepacks/ours/pack.mcmeta"), "{}");
            let words = game.join("resourcepacks/ours/assets/ours/lang/en_us.json");
            write(&words, &english);
            let chapter = game.join("config/ftbquests/quests/chapters/first.snbt");
            write(&chapter, &quests("The first day", "Wood comes first."));

            let (speech, found) = seen(&launcher, &bench, &pack).await;
            let lines = async |only: Only| {
                let scope = found.only(&only).unwrap();
                let (from, to) = ("en_us".to_owned(), "ko_kr".to_owned());
                bench.scope_price(from, to, scope).await.unwrap().pending
            };
            let (mut parts, mut all) = (BTreeSet::new(), 0);
            for speaker in &speech.speakers {
                let part = match &speaker.whose {
                    Whose::Mod(path) => Of::Mod(path.clone().into()),
                    Whose::Pack(path) => Of::Pack(path.clone().into()),
                    Whose::Itself => continue,
                };
                let left = speaker.all().left();
                let one = Only::Parts(BTreeSet::from([part.clone()]));
                assert_eq!(lines(one).await, left, "{part:?}");
                parts.insert(part);
                all += left;
            }
            assert_eq!(parts.len(), 2);
            assert_eq!(lines(Only::Parts(parts)).await, all);

            // And as many of each kind, of which a language file has several.
            let mut kinds: HashMap<Purpose, usize> = HashMap::new();
            for (purpose, lines) in speech.speakers.iter().flat_map(|speaker| &speaker.lines) {
                *kinds.entry(*purpose).or_default() += lines.left();
            }
            assert_eq!(kinds[&Purpose::Quests], 2);
            for (purpose, left) in &kinds {
                assert_eq!(lines(Only::Kind(*purpose)).await, *left, "{purpose:?}");
                let is_of = |file: &&data::ScopeFile| file.purpose == say::purpose(*purpose);
                let files = found.units.iter().flat_map(|unit| &unit.files);
                let shown = files.filter(is_of).map(|file| file.lines);
                assert_eq!(shown.sum::<usize>(), *left, "{purpose:?}");
            }
            kinds
        };
        threads().block_on(async {
            let mut kinds = count(under(LoaderKind::Forge, "1.20.1")).await;
            // Without a loader there is no 망치, and nobody would see what is in the code.
            let without = count(Version::vanilla("1.20.1")).await;
            assert!(kinds.remove(&Purpose::Code).unwrap() > 0);
            assert_eq!((kinds.len(), kinds), (4, without));
        });
    }

    /// What moru.gg has of a pack is no work, neither on the page nor among what one chooses from, until somebody wants
    /// that translated anew.
    #[test]
    fn what_there_is_already_is_no_work_unless_all_is_wanted_anew() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let launcher = Launcher::new(Config::new(&root, "test")).unwrap();
        let pack = Instance::new("Ours", &Version::vanilla("1.20.1")).unwrap();
        let game = launcher.game_folder(&pack);
        let chapter = game.join("config/ftbquests/quests/chapters/first.snbt");
        write(&chapter, &quests("The first day", "Wood comes first."));
        let words = game.join("kubejs/assets/ours/lang/en_us.json");
        write(&words, r#"{ "ours.sword": "Old sword" }"#);
        let bench = alone(&root);
        threads().block_on(async {
            let (_, mut found) = seen(&launcher, &bench, &pack).await;
            let shown = |found: &Found| {
                let files = found.units.iter().flat_map(|unit| &unit.files);
                files.map(|file| file.lines).sum::<usize>()
            };
            let counted = async || {
                let (from, to) = ("en_us".to_owned(), "ko_kr".to_owned());
                let scope = found.scan.scope.clone();
                let counted = bench.scope_preview(from, to, scope, None, None).await;
                counted.unwrap()
            };
            let (all, mut kept) = (counted().await, counted().await);
            let turned_off = counted().await;
            assert_eq!((all.pending, shown(&found)), (3, 3));

            // It has the quests, two of the three lines.
            let mut units = found.scan.units.clone();
            let files = units.iter_mut().flat_map(|unit| &mut unit.files);
            for file in files.filter(|file| file.kind == TextKind::Quests) {
                file.work.lines = 0;
                file.purposes.clear();
            }
            kept.previous = Some(PreviousPreview {
                reused: 2,
                translate: 1,
                sources: vec![previous::Taken {
                    kind: previous::Kind::Shared,
                    version: Some("1.0".to_owned()),
                    pack: Some("a-number".to_owned()),
                    rows: 2,
                }],
            });
            kept.units = units;
            found.recount(kept);
            assert_eq!((found.kept.lines, found.kept.was_part), (2, true));
            assert_eq!(shown(&found), 1);
            assert!(found.only(&Only::Kind(Purpose::Quests)).is_none());

            found.keep = Keep::Nothing;
            found.recount(all);
            assert_eq!((found.kept.lines, shown(&found)), (0, 3));
            assert!(found.only(&Only::Kind(Purpose::Quests)).is_some());

            // The same without a word of his, once the settings keep nothing.
            found.keep = Keep::Usual;
            found.recount(turned_off);
            assert_eq!((found.kept.lines, shown(&found)), (0, 3));
            assert!(found.only(&Only::Kind(Purpose::Quests)).is_some());
        });
    }

    #[test]
    fn a_translation_begins_with_as_many_lines_as_the_page_says_are_left() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let launcher = Launcher::new(Config::new(&root, "test")).unwrap();
        let pack = Instance::new("Ours", &Version::vanilla("1.20.1")).unwrap();
        let game = launcher.game_folder(&pack);
        let chapter = game.join("config/ftbquests/quests/chapters/first.snbt");
        write(&chapter, &quests("The first day", "Wood comes first."));
        let words = game.join("kubejs/assets/ours/lang");
        let english = json!({ "ours.sword": "Old sword", "ours.bow": "Long bow", "ours.of": "%s" });
        write(&words.join("en_us.json"), &english.to_string());
        let korean = json!({ "ours.sword": "오래된 검" });
        write(&words.join("ko_kr.json"), &korean.to_string());
        let bench = alone(&root);
        threads().block_on(async {
            assert_eq!(left(&launcher, &bench, &pack).await, (3, 3));
            // With its quests done the rest is still there to be translated.
            write(&chapter, &quests("첫째 날", "나무가 먼저예요."));
            assert_eq!(left(&launcher, &bench, &pack).await, (1, 1));
        });
    }

    /// The game can't read a Korean file that lacks a comma. The page says that its lines are left, and they come along with the
    /// rest. 망치 reads them as they are.
    #[test]
    fn lines_the_game_cannot_read_are_kept_and_not_there() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let launcher = with_mangchi(&root);
        let (shell, _asks) = Window::new(ByMod::new(launcher.clone()));
        let bench = asking(&root, Arc::new(shell));
        let members = [
            ("META-INF/mods.toml", "[[mods]]\nmodId=\"ours\"\n"),
            (
                "assets/ours/lang/en_us.json",
                r#"{"item.ours.sword": "Old sword", "item.ours.bow": "Long bow", "gui.ours.title": "All weapons"}"#,
            ),
            (
                "assets/ours/lang/ko_kr.json",
                "{\n\"item.ours.sword\": \"오래된 검\"\n\"item.ours.bow\": \"긴 활\"\n}",
            ),
        ];
        let members = members.map(|(name, data)| NewMember {
            name,
            data: data.as_bytes(),
            deflate: false,
        });
        let jar = write_zip(&members).unwrap();
        threads().block_on(async {
            for (name, there, mended) in [("With", 2, 0), ("Without", 0, 2)] {
                let mut pack = Instance::new(name, &under(LoaderKind::Forge, "1.20.1")).unwrap();
                pack.wants_mangchi = Some(mended == 0);
                launcher.save(&pack).await.unwrap();
                let mods = launcher.game_folder(&pack).join("mods");
                fs::create_dir_all(&mods).unwrap();
                fs::write(mods.join("ours.jar"), &jar).unwrap();
                let (speech, found) = seen(&launcher, &bench, &pack).await;
                let (page, scan) = (speech.all(), &found.scan);
                assert_eq!((page.own, page.left()), (there, 1 + mended));
                assert_eq!((scan.existing, scan.mended), (there, mended));
                assert_eq!(scan.pending, 1);
            }
        });
    }

    /// What 망치 has from moru.gg by itself is neither left on the page of a pack nor paid for, unless all is wanted anew.
    #[test]
    fn a_line_from_moru_gg_is_no_work_where_mangchi_shows_it() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let launcher = with_words(&root, Some(a_sword()));
        let (shell, _asks) = Window::new(ByMod::new(launcher.clone()));
        let bench = asking(&root, Arc::new(shell));
        threads().block_on(async {
            let mut pack = Instance::new("Ours", &under(LoaderKind::Forge, "1.20.1")).unwrap();
            pack.wants_mangchi = Some(true);
            launcher.save(&pack).await.unwrap();
            let words = json!({
                "item.ours.sword": "Old sword",
                "item.ours.bow": "Long bow",
                "gui.ours.title": "All weapons",
            });
            let members = [
                ("META-INF/mods.toml", "[[mods]]\nmodId=\"ours\"\n"),
                ("assets/ours/lang/en_us.json", &words.to_string()),
            ];
            let members = members.map(|(name, data)| NewMember {
                name,
                data: data.as_bytes(),
                deflate: false,
            });
            let mods = launcher.game_folder(&pack).join("mods");
            fs::create_dir_all(&mods).unwrap();
            fs::write(mods.join("ours.jar"), write_zip(&members).unwrap()).unwrap();

            let (speech, mut found) = seen(&launcher, &bench, &pack).await;
            let page = speech.all();
            assert_eq!((page.all, page.site, page.left()), (3, 1, 2));
            let start = |found: &Found| {
                let files = found.units.iter().flat_map(|unit| &unit.files);
                let of_mods = files.map(|file| file.lines).sum::<usize>();
                (found.scan.existing, found.scan.pending, of_mods)
            };
            assert_eq!(start(&found), (1, 2, 2));
            assert_eq!((found.scan.shown, found.shows_some), (1, true));
            let (from, to) = ("en_us".to_owned(), "ko_kr".to_owned());
            let scope = found.scan.scope.clone();
            let anew =
                bench.scope_preview_in(from, to, scope, Tone::default(), Keep::Nothing, None);
            found.recount(anew.await.unwrap());
            assert_eq!(start(&found), (0, 3, 3));
        });
    }

    #[test]
    fn what_only_mangchi_shows_is_translated_where_there_is_one_for_the_game() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let (launcher, bench) = (with_mangchi(&root), alone(&root));
        threads().block_on(async {
            let mut counts = Vec::new();
            for game in ["1.20.1", "1.15.2"] {
                let pack = Instance::new(game, &under(LoaderKind::Forge, game)).unwrap();
                launcher.save(&pack).await.unwrap();
                let mods = launcher.game_folder(&pack).join("mods");
                fs::create_dir_all(&mods).unwrap();
                fs::write(mods.join("sample.jar"), SAMPLE).unwrap();
                counts.push(left(&launcher, &bench, &pack).await);
            }
            let [(page, start), (old_page, old_start)] = counts[..] else {
                unreachable!()
            };
            assert_eq!((page, old_page), (start, old_start));
            assert!(page > old_page + 3, "{page} {old_page}");
        });
    }

    /// A `level.dat` that says 1.20.1 and nothing else.
    const LEVEL: &[u8] =
        b"\x1f\x8b\x08\x00\x00\x00\x00\x00\x02\xff\xe3\x62\x60\xe0\x62\x60\x71\x49\
        \x2c\x49\x64\x66\xe0\x06\x51\x61\xa9\x45\xc5\x99\xf9\x79\x0c\x0c\xbc\x9d\
        \xcc\x0c\xec\x65\x30\x9e\xd7\x5e\x2e\x06\x76\xa8\x1c\x07\x03\x8b\x5f\x62\
        \x6e\x2a\x03\x9b\xa1\x9e\x91\x81\x9e\x21\x03\x03\x03\x00\x2e\xd9\x74\x85\
        \x46\x00\x00\x00";

    /// A map that says one line itself, and has another in a resource pack.
    fn castle(root: &Path) -> PathBuf {
        let map = root.join("game/saves/Castle");
        write(
            &map.join("datapacks/story/data/story/functions/intro.mcfunction"),
            "tellraw @a {\"text\":\"Open the map\"}\ntellraw @a {\"translate\":\"story.compass\"}\n",
        );
        fs::write(map.join("level.dat"), LEVEL).unwrap();
        map
    }

    #[test]
    fn a_map_is_translated_only_while_its_translation_is_in_it() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let (map, bench) = (castle(&root), alone(&root));
        let stands = async |is_away: bool| {
            let before = Before {
                id: "one".to_owned(),
                modpack: map.to_string_lossy().into_owned(),
                version: None,
                is_taken: false,
                is_away,
                left: 0,
            };
            let asked = Asked {
                folder: map.clone(),
                with: With::Found,
                wished: None,
                more: None,
                pictures: root.join("drawn"),
                pair: ("en_us".to_owned(), "ko_kr".to_owned()),
                asks_site: false,
                skips: Vec::new(),
                before: vec![before],
                takes_file: false,
                only_whole: false,
                of: None,
                offer: None,
            };
            let seen = see(&bench, asked, unbounded_channel().0).await.unwrap();
            let There::Text(found) = seen.there else {
                panic!("there is text in it");
            };
            let is_translated = matches!(
                found.stands_before(),
                Some(Looked::Nothing {
                    why: Why::Translated,
                    ..
                })
            );
            (found.away().map(str::to_owned), is_translated)
        };
        threads().block_on(async {
            assert_eq!(stands(false).await, (None, true));
            // Somebody took it out again, or it went into a copy.
            assert_eq!(stands(true).await.0.as_deref(), Some("one"));
        });
    }

    #[test]
    fn a_map_is_read_with_the_pack_somebody_has_said() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let map = castle(&root);
        let pack = |folder: &Path| {
            write(
                &folder.join("pack.mcmeta"),
                r#"{"pack":{"pack_format":15,"description":""}}"#,
            );
            let lines = json!({ "story.compass": "Trail Compass", "story.key": "Iron Key" });
            write(
                &folder.join("assets/story/lang/en_us.json"),
                &lines.to_string(),
            );
        };
        let (own, other) = (root.join("game/resourcepacks/Castle"), root.join("Words"));
        pack(&own);
        let bench = alone(&root);
        let pictures = root.join("drawn");
        let looked_at = async |folder: &Path, with: With, wished: Option<MapWay>| {
            let asked = Asked {
                folder: folder.to_owned(),
                with,
                wished: wished.map(|way| Scope {
                    way,
                    ..Scope::default()
                }),
                more: None,
                pictures: pictures.clone(),
                pair: ("en_us".to_owned(), "ko_kr".to_owned()),
                asks_site: false,
                skips: Vec::new(),
                before: Vec::new(),
                takes_file: false,
                only_whole: false,
                of: None,
                offer: None,
            };
            let seen = see(&bench, asked, unbounded_channel().0).await.unwrap();
            let There::Text(found) = seen.there else {
                panic!("there is text in it");
            };
            let scan = &found.scan;
            let facts = maps::facts(scan.map.as_ref().unwrap(), scan, None, false);
            (
                seen.lies.unwrap().thing.form,
                scan.scope.way,
                With::of(scan),
                facts,
            )
        };
        threads().block_on(async {
            // The game has one for it.
            let (form, way, with, facts) = looked_at(&map, With::Found, None).await;
            assert_eq!(
                (form, way, with),
                (Form::Folder, MapWay::Overwrite, With::Found)
            );
            assert_eq!(facts.pack.unwrap().from, data::PackFrom::Installed);
            assert_eq!(facts.lines, (1, 2));
            let (_, way, ..) = looked_at(&map, With::Found, Some(MapWay::Pack)).await;
            assert_eq!(way, MapWay::Pack);

            // Somebody has taken that away, and so there is nothing for a resource pack to say.
            let (_, way, with, facts) = looked_at(&map, With::None, Some(MapWay::Pack)).await;
            assert_eq!((way, with), (MapWay::Overwrite, With::None));
            assert!(facts.pack.is_none());
            assert_eq!(facts.lines, (1, 0));

            pack(&other);
            let given = With::Given(other.clone());
            let (_, _, with, facts) = looked_at(&map, given.clone(), None).await;
            assert_eq!(
                (with, facts.pack.unwrap().from),
                (given, data::PackFrom::Given)
            );

            // Without its map all there can be is another resource pack.
            let (form, way, _, facts) = looked_at(&other, With::Found, None).await;
            assert_eq!((form, way), (Form::Pack, MapWay::Pack));
            assert!(facts.alone);
            assert_eq!(facts.lines, (0, 2));
        });
    }

    #[test]
    fn nobody_pays_for_what_only_mangchi_shows_under_a_loader_without_it() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let (launcher, bench) = (with_mangchi(&root), alone(&root));
        threads().block_on(async {
            for (kind, lines) in [(LoaderKind::Forge, 5), (LoaderKind::Fabric, 1)] {
                let pack = Instance::new(kind.name(), &under(kind, "1.16.5")).unwrap();
                launcher.save(&pack).await.unwrap();
                let mods = launcher.game_folder(&pack).join("mods");
                fs::create_dir_all(&mods).unwrap();
                fs::write(mods.join("tales.jar"), tales()).unwrap();
                let left = left(&launcher, &bench, &pack).await;
                assert_eq!(left, (lines, lines), "{}", kind.name());
            }
        });
    }

    #[test]
    fn no_better_way_is_chosen_than_somebody_wants() {
        use data::Preset::{Balanced, Best, Quick};
        for (offered, wanted, chosen) in [
            (&[Quick, Balanced, Best][..], Balanced, Balanced),
            (&[Quick, Best], Balanced, Quick),
            (&[Best], Balanced, Best),
            (&[], Balanced, Balanced),
        ] {
            let offers: Vec<_> = offered.iter().copied().map(offer).collect();
            assert_eq!(usual_preset(&offers, wanted), chosen, "{offered:?}");
        }
    }

    #[test]
    fn what_the_launcher_calls_a_pack_stays() {
        let known = Pack {
            name: "With friends".into(),
            minecraft: Some("1.21.1".into()),
            ..nameless("with-friends-ab2c")
        };
        let said = InstanceMetadata {
            name: Some("FTB Evolution".into()),
            version: Some("1.11.0".into()),
            ..InstanceMetadata::default()
        };
        let pack = with_metadata(&known, &said);
        assert_eq!(&*pack.name, "With friends");
        assert_eq!(pack.version.as_deref(), Some("1.11.0"));
        assert_eq!(
            &*with_metadata(&nameless("a/b"), &said).name,
            "FTB Evolution"
        );
    }
}
