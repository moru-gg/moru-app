//! What a person wants things to be called. moru.gg's words for them lie in
//! the same file, one row beside the other: the person's own go before them,
//! and theirs go for it again once the own one is gone.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use moru_core::glossary::store::read_document;
use moru_core::glossary::{GlossaryStore, LangPair, PackTerms, TermOrigin, TermRule};
use serde::Serialize;
use serde::de::IgnoredAny;

use crate::jobs::pair;
use crate::locations::identity;
use crate::toolbox::tool_data_scope;
use crate::{Lease, Workbench, blocking, detail};

#[cfg(test)]
mod tests;

/// The sync holds the file as long as it reads moru.gg, which it gives up
/// after ten seconds.
const PATIENCE: Duration = Duration::from_secs(12);
const SOON: Duration = Duration::from_millis(100);

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OwnTerm {
    pub source: String,
    pub target: String,
    /// The keys it only goes for. For everything where there are none.
    pub scope: Vec<String>,
    /// The one pack it goes for, by the name [`Workbench::packs_called`] has
    /// for it.
    pub pack: Option<String>,
    /// An earlier translation settled on it, and no person did.
    pub found: bool,
    /// What the game or moru.gg calls it, which goes for it again without
    /// this one.
    pub shared: Option<String>,
}

/// Two rows about the same say what one thing is called.
type About = (String, Vec<String>);

fn about(rule: &TermRule) -> About {
    let source = rule.source.trim().to_lowercase();
    (source, rule.key_scope.clone())
}

impl OwnTerm {
    fn rule(&self) -> TermRule {
        // What is for one pack somebody said so.
        let origin = match self.found && self.pack.is_none() {
            true => TermOrigin::Extracted,
            false => TermOrigin::Manual,
        };
        TermRule::new(self.source.trim(), self.target.trim(), origin).with_scope(&self.scope)
    }
}

impl Workbench {
    /// The person's own terms from `source` into `target`: those that are for
    /// one pack, those for all of them, and what was only found. The last one
    /// of each comes first.
    pub async fn own_terms(&self, source: String, target: String) -> Result<Vec<OwnTerm>, String> {
        let this = self.clone();
        blocking(move || Ok(Terms::read(this.glossary(), pair(source, target)?)?.own())).await
    }

    /// Have something called as `term` says from now on, in place of `was`.
    pub async fn set_term(
        &self,
        source: String,
        target: String,
        term: OwnTerm,
        was: Option<OwnTerm>,
    ) -> Result<Vec<OwnTerm>, String> {
        if term.source.trim().is_empty() || term.target.trim().is_empty() {
            return Err("A term needs both words.".into());
        }
        self.change_terms(source, target, move |terms| {
            let rule = term.rule();
            let now = about(&rule);
            terms.put(term.pack.as_deref(), rule);
            // First where it goes: whatever happens next, it is somewhere.
            terms.save(term.pack.as_deref())?;
            match was {
                Some(was) if was.pack != term.pack || about(&was.rule()) != now => {
                    terms.remove(&was)
                }
                _ => Ok(()),
            }
        })
        .await
    }

    /// Forget the person's own word for something.
    pub async fn drop_term(
        &self,
        source: String,
        target: String,
        term: OwnTerm,
    ) -> Result<Vec<OwnTerm>, String> {
        self.change_terms(source, target, move |terms| terms.remove(&term))
            .await
    }

    /// What the packs in these folders go by, for a term that is only for one
    /// of them.
    pub async fn packs_called(&self, folders: Vec<PathBuf>) -> Result<Vec<Option<String>>, String> {
        blocking(move || Ok(folders.iter().map(|pack| identity::called(pack)).collect())).await
    }

    async fn change_terms(
        &self,
        source: String,
        target: String,
        change: impl FnOnce(&mut Terms) -> Result<(), String> + Send + 'static,
    ) -> Result<Vec<OwnTerm>, String> {
        let pair = pair(source, target)?;
        let this = self.clone();
        blocking(move || {
            let _writer = this.write_terms()?;
            let mut terms = Terms::read(this.glossary(), pair)?;
            change(&mut terms)?;
            Ok(terms.own())
        })
        .await
    }

    /// The lock of everything that writes the glossary, once whoever has it is
    /// through.
    fn write_terms(&self) -> Result<Lease, String> {
        let until = Instant::now() + PATIENCE;
        loop {
            match tool_data_scope(self, &self.0.data) {
                Err(_) if Instant::now() < until => thread::sleep(SOON),
                lease => return lease,
            }
        }
    }

    fn glossary(&self) -> GlossaryStore {
        GlossaryStore::new(self.0.data.join("glossaries"))
    }
}

struct Terms {
    store: GlossaryStore,
    pair: LangPair,
    /// With the ones of moru.gg.
    rows: Vec<TermRule>,
    packs: PackTerms,
}

impl Terms {
    fn read(store: GlossaryStore, pair: LangPair) -> Result<Self, String> {
        readable(&store, &pair)?;
        Ok(Self {
            rows: store.load(&pair),
            packs: store.load_packs(&pair).map_err(detail)?,
            store,
            pair,
        })
    }

    fn save(&self, pack: Option<&str>) -> Result<(), String> {
        match pack {
            Some(_) => self.store.save_packs(&self.pair, &self.packs),
            None => self.store.save(&self.pair, &self.rows),
        }
        .map_err(detail)
    }

    fn put(&mut self, pack: Option<&str>, rule: TermRule) {
        let rows = match pack {
            Some(pack) => self.packs.entry(pack.to_owned()).or_default(),
            None => &mut self.rows,
        };
        let now = about(&rule);
        // The one beside it is moru.gg's, and stays for later.
        let is_it = |row: &TermRule| !row.origin.is_server_owned() && about(row) == now;
        let at = rows.iter().position(is_it);
        rows.retain(|row| !is_it(row));
        rows.insert(at.unwrap_or(rows.len()), rule);
    }

    fn remove(&mut self, term: &OwnTerm) -> Result<(), String> {
        let rows = match &term.pack {
            Some(pack) => self.packs.entry(pack.clone()).or_default(),
            None => &mut self.rows,
        };
        let gone = about(&term.rule());
        rows.retain(|row| row.origin.is_server_owned() || about(row) != gone);
        self.save(term.pack.as_deref())
    }

    fn own(&self) -> Vec<OwnTerm> {
        let mut shared: HashMap<About, &TermRule> = HashMap::new();
        for row in self.rows.iter().filter(|row| row.origin.is_server_owned()) {
            let best = shared.entry(about(row)).or_insert(row);
            if row.origin.precedence() > best.origin.precedence() {
                *best = row;
            }
        }
        let own = |pack: Option<&String>, row: &TermRule| OwnTerm {
            source: row.source.clone(),
            target: row.target.clone(),
            scope: row.key_scope.clone(),
            pack: pack.cloned(),
            found: row.origin == TermOrigin::Extracted,
            shared: shared.get(&about(row)).map(|row| row.target.clone()),
        };
        let mut terms = Vec::new();
        for (pack, rows) in &self.packs {
            terms.extend(rows.iter().rev().map(|row| own(Some(pack), row)));
        }
        // Earlier versions took the same word in other letters for another
        // one. What was said last is what it is called.
        let mut seen = HashSet::new();
        for origin in [TermOrigin::Manual, TermOrigin::Extracted] {
            let rows = self.rows.iter().rev().filter(|row| row.origin == origin);
            let rows = rows.filter(|row| seen.insert(about(row)));
            terms.extend(rows.map(|row| own(None, row)));
        }
        terms
    }
}

/// The store takes a file it can't read for an empty one, and what is saved
/// then would be all that is left of it.
fn readable(store: &GlossaryStore, pair: &LangPair) -> Result<(), String> {
    let path = store.path(pair).map_err(detail)?;
    match File::open(&path) {
        Ok(file) => match read_document::<IgnoredAny>(file, &|| false) {
            Ok(_) => Ok(()),
            Err(error) => Err(format!("{}: {error}", path.display())),
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(detail(error)),
    }
}
