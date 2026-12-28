//! How far somebody has got with the lines of each translation, for wherever all of them are listed.

use std::{
    collections::{BTreeSet, HashMap},
    mem,
};

use gpui::Context;
use moru_translate::{Scope, TextKind};
use moru_workbench::data::{self, Extent};
use translator::{Job, Now};

use super::{open::Keeping, say};
use crate::Engine;

impl Engine {
    /// Counts the lines of all that stand still. One whose lines can't be read has none that somebody changed.
    pub(super) fn count_lines(&mut self, cx: &mut Context<Self>) {
        let Some(bench) = self.bench() else { return };
        let translating = &mut self.translating;
        // What has changed meanwhile is counted with the next one.
        if mem::replace(&mut translating.counts_lines, Keeping::Again) != Keeping::Not {
            return;
        }
        translating.counts_lines = Keeping::Once;
        let jobs = translating.jobs.iter();
        let still = jobs.filter(|job| !matches!(job.now, Now::Running));
        let ids: Vec<_> = still.map(|job| job.id.clone()).collect();
        let asked = ids.clone();
        let count = async move || bench.headway(asked).await;
        self.work(count, cx, move |engine, counted, cx| {
            let mut counted: HashMap<_, _> = match counted {
                Ok(counted) => counted.into_iter().collect(),
                Err(error) => {
                    log::warn!("nobody counts the lines: {error}");
                    HashMap::new()
                }
            };
            let translating = &mut engine.translating;
            for id in ids {
                let headway = counted.remove(&id).unwrap_or_default();
                translating.headway.insert(id, headway);
            }
            if mem::take(&mut translating.counts_lines) == Keeping::Again {
                engine.count_lines(cx);
            }
            engine.show_translating(cx);
        });
    }

    pub(super) fn headway(&self, job: &str) -> Option<data::Headway> {
        let headway = self.translating.headway.get(job)?;
        Some(data::Headway {
            open: headway.open,
            by_hand: headway.by_hand,
            pictures: headway.pictures,
            has_places: headway.kinds.contains(&TextKind::World),
        })
    }

    /// What of its pack a job is of.
    pub(super) fn extent(&self, job: &Job) -> Extent {
        let translating = &self.translating;
        let headway = translating.headway.get(&job.id);
        let skips = &translating.settings.translation.skip_mods;
        extent(
            job.scope.as_ref(),
            skips,
            headway.map(|headway| &headway.kinds),
        )
    }
}

/// `skips`: the mods that stay out of every translation. `kinds`: what the text of its rows is for, once somebody has looked.
fn extent(scope: Option<&Scope>, skips: &[String], kinds: Option<&BTreeSet<TextKind>>) -> Extent {
    let Some(scope) = scope else {
        return Extent::All;
    };
    if !scope.files.is_empty() || scope.mods.iter().any(|id| !skips.contains(id)) {
        return Extent::Chosen;
    }
    // Those two stay out by themselves where nobody could read them or see them.
    let by_itself = |kind: &TextKind| matches!(kind, TextKind::Pictures | TextKind::Code);
    if scope.kinds.iter().all(by_itself) {
        return Extent::All;
    }
    let kinds = kinds.into_iter().flatten();
    Extent::Kinds(kinds.map(|kind| say::kind(*kind)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_stays_out_of_every_translation_was_not_chosen_for_this_one() {
        let skips = ["jade".to_owned()];
        let of = |change: &dyn Fn(&mut Scope)| {
            let mut scope = Scope::default();
            change(&mut scope);
            let kinds = [TextKind::Quests, TextKind::Books].into();
            extent(Some(&scope), &skips, Some(&kinds))
        };
        assert_eq!(extent(None, &skips, None), Extent::All);
        let usual = |scope: &mut Scope| {
            scope.mods.insert("jade".into());
            scope.kinds.extend([TextKind::Pictures, TextKind::Code]);
        };
        assert_eq!(of(&usual), Extent::All);
        let without_create = |scope: &mut Scope| {
            scope.mods.insert("create".into());
        };
        assert_eq!(of(&without_create), Extent::Chosen);
        let some_files = |scope: &mut Scope| {
            scope.files.insert("config/ftbquests/".into());
        };
        assert_eq!(of(&some_files), Extent::Chosen);
        let only_reading = |scope: &mut Scope| {
            usual(scope);
            scope.kinds.extend([TextKind::Language, TextKind::Menus]);
        };
        let kinds = vec![data::Kind::Quests, data::Kind::Books];
        assert_eq!(of(&only_reading), Extent::Kinds(kinds));
    }
}
