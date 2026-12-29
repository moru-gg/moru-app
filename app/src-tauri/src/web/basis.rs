//! Whose translation on moru.gg a finished one has taken lines over from. The
//! page it gets there can say so in its note, in the words that somebody has
//! read before it goes up.

use std::collections::BTreeMap;
use std::path::PathBuf;

use moru_translate::previous::Previous;
use moru_translate::review::{Review, ReviewFilter};
use moru_translate::{EntryStatus, JobDir};
use moru_web_client::{CancellationToken, CompatibleQuery, Published, PublishedPack, WebClient};

use crate::existing::is_spelled_like;
use crate::locations::identity::{pack_identity, version};
use crate::locations::{Notes, label};
use crate::{Workbench, blocking, detail};

/// Off, no page names the one it is based on, and nobody is asked about that.
const NAMES_BASIS: bool = true;
/// What the person left of the note, with the job.
const NOTE: &str = "page-note";
const NOTE_UNITS: usize = 1_000;
/// So many translations of one version are asked whose they are.
const PAGES_ASKED: usize = 10;

/// A translation on moru.gg that another one is based on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Basis {
    /// None for one that went up without an account.
    pub by: Option<String>,
    pub url: String,
    /// Whose pages there are for the version of the other one already.
    pages_of: Vec<Option<String>>,
}

impl Basis {
    /// Whether the page that `uploader` gets for the other one names this: it
    /// isn't their own, and no page of theirs is there, which would only have a
    /// new version, and has what they have written on it.
    pub fn is_named_by(&self, uploader: Option<&str>) -> bool {
        let is_own = |of: &Option<String>| of.as_deref() == uploader;
        let is_theirs = uploader.is_some() && is_own(&self.by);
        !is_theirs && !self.pages_of.iter().any(is_own)
    }
}

impl Workbench {
    /// The translation on moru.gg that most of the lines are from that the job
    /// `id` has taken over. `None` when nothing of one is in what would go up,
    /// or when it isn't there any more.
    pub async fn basis_of(&self, id: String) -> Result<Option<Basis>, String> {
        if !NAMES_BASIS {
            return Ok(None);
        }
        let job = self.fetch_job(id).await?;
        let (pack, target) = (
            PathBuf::from(&job.record.modpack),
            job.record.target.clone(),
        );
        let Some(number) = blocking(move || taken_from(&job)).await? else {
            return Ok(None);
        };
        let (web, cancel) = (self.web_client(None)?, CancellationToken::new());
        let base = web.published(&number, &cancel).await.map_err(detail)?;
        let Published::Here(base) = base else {
            return Ok(None);
        };
        let installed = blocking(move || Ok(pack_identity(&pack).version)).await?;
        let pages_of = pages_of(&web, &base, target, installed).await?;
        Ok(Some(Basis {
            by: base.uploader,
            url: base.url,
            pages_of,
        }))
    }

    /// Keep what the page of the job `id` on moru.gg is to say, for when it
    /// goes up the first time.
    pub async fn note_page(&self, id: String, note: String) -> Result<(), String> {
        let this = self.clone();
        blocking(move || {
            let job = this.open_job(&id)?;
            Notes::new(&this, &job)?.put(NOTE, label(&note, NOTE_UNITS))
        })
        .await
    }

    /// Whether the page that `job` gets would name another translation. One
    /// like that doesn't go up by itself, or nobody would have read its note.
    pub(crate) fn names_another(&self, job: &JobDir) -> bool {
        let has_page = matches!(self.receipt(job), Ok(Some(_)));
        NAMES_BASIS && !has_page && taken_from(job).is_ok_and(|pack| pack.is_some())
    }

    /// What somebody wants its page to say.
    pub(super) fn page_note(&self, job: &JobDir) -> Option<String> {
        let note = Notes::new(self, job).and_then(|notes| notes.get(NOTE));
        note.ok()?.flatten()
    }
}

/// The number of the translation that most of the lines of `job` are from that
/// stand as they were taken over.
fn taken_from(job: &JobDir) -> Result<Option<String>, String> {
    let Some(previous) = Previous::load(&job.dir).map_err(detail)? else {
        return Ok(None);
    };
    if previous.sources.iter().all(|source| source.pack.is_none()) {
        return Ok(None);
    }
    let mut lines: BTreeMap<&str, usize> = BTreeMap::new();
    let rows = Review::new(job).list(ReviewFilter::All).map_err(detail)?;
    let kept = rows
        .iter()
        .filter(|row| row.status == EntryStatus::Previous);
    for pack in kept.filter_map(|row| previous.pack_of(&row.id.file, &row.id.key)) {
        *lines.entry(pack).or_default() += 1;
    }
    let most = lines.into_iter().max_by_key(|(_, lines)| *lines);
    Ok(most.map(|(pack, _)| pack.to_owned()))
}

/// Who has a page for this version of the pack that `base` is of.
async fn pages_of(
    web: &WebClient,
    base: &PublishedPack,
    target: String,
    installed: Option<String>,
) -> Result<Vec<Option<String>>, String> {
    let Some(installed) = installed else {
        return Ok(Vec::new());
    };
    let number = base.curseforge.as_ref().map(|pack| pack.project);
    let query = CompatibleQuery {
        target_lang: target,
        modpack_name: number.is_none().then(|| base.name.clone()),
        curseforge_id: number,
        modpack_version: Some(installed.clone()),
        mc_version: None,
    };
    let cancel = CancellationToken::new();
    let found = web.compatible(&query, &cancel).await.map_err(detail)?;
    let is_same = |written: &str| {
        let written = version(Some(written));
        written.is_some_and(|version| is_spelled_like(&version, &installed))
    };
    let same = found.iter().filter(|pack| is_same(&pack.modpack_version));
    let mut pages = Vec::new();
    for pack in same.take(PAGES_ASKED) {
        let pack = web.published(&pack.pack_id, &cancel).await;
        if let Published::Here(pack) = pack.map_err(detail)? {
            pages.push(pack.uploader);
        }
    }
    Ok(pages)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nobody_names_himself_and_no_page_that_is_there_is_written_over() {
        let named = |name: &str| Some(name.to_owned());
        let basis = |by, pages_of| Basis {
            by,
            url: "https://moru.gg/ko/pack/1".into(),
            pages_of,
        };
        // Of an older version: nobody has a page for this one.
        let older = basis(named("ann"), Vec::new());
        assert!(older.is_named_by(Some("ben")) && older.is_named_by(None));
        assert!(!older.is_named_by(Some("ann")));
        // Of this version: the one who made it and whoever has one himself only bring it up to date.
        let same = basis(named("ann"), vec![named("ann"), named("cid")]);
        assert!(same.is_named_by(Some("ben")) && same.is_named_by(None));
        assert!(!same.is_named_by(Some("ann")) && !same.is_named_by(Some("cid")));
        // Without a name: all who have none share a page.
        let nameless = basis(None, vec![None]);
        assert!(nameless.is_named_by(Some("ben")) && !nameless.is_named_by(None));
        assert!(basis(None, Vec::new()).is_named_by(None));
    }
}
