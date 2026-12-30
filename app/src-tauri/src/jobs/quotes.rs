//! What a run may cost, how long it takes and who pays, for the button that
//! starts it. The run holds to the same figures ([`super::budget`]).

use moru_translate::budget::Work;
use moru_translate::previous::Previous;
use moru_translate::prompt::style_directives;
use moru_translate::{Stage, TmMemory};

use super::budget::{Before, Chains, Member};
use super::order::RunCrew;
use super::*;
use crate::locations::identity;
use crate::models::{AiConnection, AiState};
use crate::models::{free_api, in_use, is_local_provider, plan::is_plan};

/// Who pays for a run's calls.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Pays {
    /// This computer or a free route.
    Nothing,
    /// A subscription's quota.
    Plan,
    Money,
}

/// What a button that starts a run says about it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Quote {
    /// Lines that still get a translation, and how many of them the memory
    /// has: those cost nothing.
    pub lines: usize,
    pub remembered: usize,
    pub pays: Pays,
    /// What going on from here likely costs.
    pub expected_usd: Option<f64>,
    /// The cap a click on it approves, over everything the job spends:
    /// `spent_usd` is in it.
    pub cap_usd: Option<f64>,
    pub spent_usd: f64,
    /// A model it may call whose price nobody knows: no figure and no cap
    /// hold for the total.
    pub unpriced: Option<String>,
    /// As expected, and under a provider that slows it down; none for one in
    /// batches, which takes as long as the provider likes.
    pub minutes: Option<(f64, f64)>,
    /// About how many seconds each part of it takes; none where `minutes` is
    /// none.
    pub parts: Vec<(Stage, f64)>,
    /// More than a chat may spend unseen: the person sees it on a button
    /// first.
    pub asks_first: bool,
    /// One of its models sees. Without one the pictures stay as they are.
    pub sees: bool,
}

/// One preset as the start screen offers it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Offer {
    pub preset: Preset,
    #[serde(flatten)]
    pub crew: RunCrew,
    pub efforts: RunEfforts,
    /// A model that reads pictures surer than the crew's.
    pub better_reader: Option<String>,
    pub quote: Quote,
    /// In batches at the batch price, where the translator's route has them.
    pub slow: Option<Quote>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct RunEfforts {
    translate: Option<moru_llm::Effort>,
    terms: Option<moru_llm::Effort>,
    pictures: Option<moru_llm::Effort>,
    review: Option<moru_llm::Effort>,
    merge: Option<moru_llm::Effort>,
}

impl RunEfforts {
    fn of(options: &JobOptions) -> Self {
        let translate = options.reasoning_effort;
        let terms = if options.terms_model.is_some() {
            options.terms_effort
        } else {
            translate
        };
        let pictures = if options.pictures_model.is_some() {
            options.pictures_effort
        } else {
            terms
        };
        let review = if options.review_model.is_some() {
            options.review_effort
        } else {
            translate
        };
        let merge = if options.merge_model.is_some() {
            options.merge_effort
        } else {
            review
        };
        Self {
            translate,
            terms,
            pictures,
            review,
            merge,
        }
    }

    pub fn get(&self, role: moru_translate::budget::Role) -> Option<moru_llm::Effort> {
        use moru_translate::budget::Role;
        match role {
            Role::Translate => self.translate,
            Role::Terms => self.terms,
            Role::Pictures => self.pictures,
            Role::Review => self.review,
            Role::Merge => self.merge,
        }
    }
}

/// Another AI that could translate the pack on the start page, with what that
/// takes in each way it can.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AiOffers {
    pub provider: String,
    pub offers: Vec<Offer>,
}

/// What is left of a job, and what the AI in use now would take for it.
/// Without one there are only the lines.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Rest {
    pub lines: usize,
    /// Those nobody has looked at, which may have words.
    pub pictures: usize,
    pub offers: Vec<Offer>,
}

/// Another AI that can go on with a job, and what is left at its price.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct JobAi {
    #[serde(flatten)]
    pub ai: AiConnection,
    pub crew: RunCrew,
    pub quote: Quote,
}

impl Workbench {
    /// The crew of `preset` with the models `settings` name, or the ones of
    /// the AI they name.
    pub fn run_crew(&self, settings: &Settings, preset: Preset) -> Option<RunCrew> {
        let pair = self.model_pair(in_use(settings));
        RunCrew::of(settings, pair.as_ref(), preset)
    }

    /// What translating a scanned pack comes to with each preset, without the
    /// rows an earlier translation keeps. Two that would run the same way are
    /// offered once, as the first of them.
    pub(super) fn offers(&self, scanned: &Scanned) -> Vec<Offer> {
        self.offers_with(scanned, &scanned.tone.over(self.settings()))
    }

    /// The same with the AI and the tone of `settings`.
    fn offers_with(&self, scanned: &Scanned, settings: &Settings) -> Vec<Offer> {
        let Scanned { scan, pair, .. } = scanned;
        let previous = scanned.kept();
        let limit = settings.translation.budget_usd;
        let memory = self.remembered(scanned, settings);
        let mut work = Work::of(
            &scan.files,
            &scan.scenes,
            pair,
            memory.as_ref(),
            |file, key, text| {
                previous.is_some_and(|previous| previous.get(file, key, text).is_some())
            },
        );
        let mut offers: Vec<Offer> = Vec::new();
        for preset in Preset::ALL {
            let Some(crew) = self.run_crew(settings, preset) else {
                continue;
            };
            if offers.iter().any(|offer| offer.crew == crew) {
                continue;
            }
            work.pictures = self.unread(None, &crew.pictures, scan);
            let mut options = crew.options(settings, Some(false));
            let quote = |options: &JobOptions| {
                let chains = self.chains(&crew.translate, options).ok()?;
                (chains.slow == options.slow)
                    .then(|| chains.quote(&work, options, limit, &Before::default()))
            };
            let Some(streamed) = quote(&options) else {
                continue;
            };
            offers.push(Offer {
                preset,
                efforts: RunEfforts::of(&options),
                quote: streamed,
                slow: {
                    options.slow = true;
                    quote(&options)
                },
                better_reader: self.better_reader(&crew.pictures),
                crew,
            });
        }
        offers
    }

    /// What the selected pack comes to with each of these AIs instead, as it
    /// is counted on the start page. One without a model for it is left out.
    pub async fn offers_of(
        &self,
        source: String,
        target: String,
        providers: Vec<String>,
    ) -> Result<Vec<AiOffers>, String> {
        let pair = pair(source, target)?;
        let selection = self.selection()?;
        let this = self.clone();
        blocking(move || {
            let mut kept = lock(&this.0.scanned);
            let scanned = this.scanned(&mut kept, selection.source(), &pair)?;
            let quoted = providers.into_iter().filter_map(|provider| {
                let settings = this.settings_with(&provider).ok()?;
                let offers = this.offers_with(scanned, &scanned.tone.over(settings));
                (!offers.is_empty()).then_some(AiOffers { provider, offers })
            });
            Ok(quoted.collect())
        })
        .await
    }

    /// What going on with a job costs from here: the lines its journal, its
    /// review and an earlier version leave, under `scope` when it is given.
    /// With `review` it is one that finished, read over by today's reviewers.
    pub async fn job_quote(
        &self,
        id: String,
        scope: Option<Scope>,
        review: bool,
    ) -> Result<Quote, String> {
        let this = self.clone();
        blocking(move || {
            let mut job = this.open_job(&id)?;
            if let Some(scope) = scope {
                job.record.options.scope = Some(scope.normalized());
            }
            if review {
                this.review_with(&this.settings(), None, &mut job.record)?;
            }
            let scan = this.scan_job(&job, job.record.options.scope.as_ref())?;
            this.quote_rest(&job, &scan, review || reads_again(&job))
        })
        .await
    }

    /// Who else on this computer can go on with a job that stopped. Nobody
    /// while the provider still works on batches it was sent: their answers
    /// are paid for.
    pub async fn job_ais(&self, id: String) -> Result<Vec<JobAi>, String> {
        let mut ready = self.ai_connections().await?;
        let this = self.clone();
        blocking(move || {
            let job = this.open_job(&id)?;
            let its_own = |ai: &AiConnection| {
                let model = job.record.model.split_once('/');
                model.is_some_and(|(provider, _)| provider == ai.provider)
            };
            ready.retain(|ai| ai.state == AiState::Ready && ai.models.is_some() && !its_own(ai));
            if ready.is_empty() || !job.checkpoint.open_remote().map_err(detail)?.is_empty() {
                return Ok(Vec::new());
            }
            let scan = this.scan_job(&job, job.record.options.scope.as_ref())?;
            let mut work = this.work_left(&job, &scan, reads_again(&job))?;
            let limit = this.settings().translation.budget_usd;
            let before = Before::of(&job);
            let quoted = ready.into_iter().filter_map(|ai| {
                let mut record = job.record.clone();
                this.hand_over(&mut record, &ai.provider, None).ok()?;
                let chains = this.chains(&record.model, &record.options).ok()?;
                work.pictures = this.unread(Some(&job), record.pictures_reader(), &scan);
                Some(JobAi {
                    crew: RunCrew::of_job(&record),
                    quote: chains.quote(&work, &record.options, limit, &before),
                    ai,
                })
            });
            Ok(quoted.collect())
        })
        .await
    }

    /// What is left of a job, for each way to translate it with the AI that
    /// is in use now. [`Workbench::resume_job`] goes on with it like that
    /// once its order names that AI and the preset. `way`: of a map that is to
    /// come out another way than it did, which its order names then, too.
    pub async fn rest_offers(&self, id: String, way: Option<MapWay>) -> Result<Rest, String> {
        let this = self.clone();
        blocking(move || {
            let mut job = this.open_job(&id)?;
            if let Some(way) = way {
                job.record.options.scope.get_or_insert_default().way = way;
            }
            let scan = this.scan_job(&job, job.record.options.scope.as_ref())?;
            let mut work = this.work_left(&job, &scan, reads_again(&job))?;
            let settings = this.settings();
            let limit = settings.translation.budget_usd;
            let before = Before::of(&job);
            let mut offers: Vec<Offer> = Vec::new();
            for preset in Preset::ALL {
                let mut record = job.record.clone();
                let handed = this.hand_over(&mut record, in_use(&settings), Some(preset));
                let crew = RunCrew::of_job(&record);
                if handed.is_err() || offers.iter().any(|offer| offer.crew == crew) {
                    continue;
                }
                let chains = this.chains(&record.model, &record.options)?;
                work.pictures = this.unread(Some(&job), record.pictures_reader(), &scan);
                offers.push(Offer {
                    preset,
                    efforts: RunEfforts::of(&record.options),
                    better_reader: this.better_reader(&crew.pictures),
                    crew,
                    quote: chains.quote(&work, &record.options, limit, &before),
                    slow: None,
                });
            }
            let (lines, pictures) = (work.rows + work.remembered, work.pictures);
            Ok(Rest {
                lines,
                pictures,
                offers,
            })
        })
        .await
    }

    /// `record` with `provider`'s models for all that is left. The person's
    /// own models are for the AI they use, and another one has its pair.
    pub(super) fn hand_over(
        &self,
        record: &mut JobRecord,
        provider: &str,
        preset: Option<Preset>,
    ) -> Result<(), String> {
        let mut settings = self.settings();
        if in_use(&settings) != provider {
            settings = self.settings_with(provider)?;
        }
        self.run_crew(&settings, preset.unwrap_or(settings.preset))
            .ok_or("ai-unknown: This AI lists no model for a translation.")?
            .take_over(&settings, record);
        Ok(())
    }

    /// What is left of `job` in `scan`, and what it asks. `again`: its
    /// reviewers read all of it once more.
    pub(super) fn quote_rest(
        &self,
        job: &JobDir,
        scan: &Scan,
        again: bool,
    ) -> Result<Quote, String> {
        let options = &job.record.options;
        let chains = self.chains(&job.record.model, options)?;
        let mut work = self.work_left(job, scan, again)?;
        work.pictures = self.unread(Some(job), job.record.pictures_reader(), scan);
        let limit = self.settings().translation.budget_usd;
        Ok(chains.quote(&work, options, limit, &Before::of(job)))
    }

    /// What is left of `job` in `scan`, without its pictures.
    pub(super) fn work_left(&self, job: &JobDir, scan: &Scan, again: bool) -> Result<Work, String> {
        let kept = self.kept_of(job, scan)?;
        let installed = installed(scan, kept.as_ref());
        let names = installed.as_deref().unwrap_or(&scan.files);
        let pack = identity::called(Path::new(&job.record.modpack));
        let names = names.iter().chain(&scan.left);
        let memory = moru_runtime::job_memory(&self.0.data, job, pack.as_deref(), names)?;
        let (files, scenes) = (&scan.files, &scan.scenes);
        let left = Work::left_beside(kept.as_ref(), job, files, scenes, memory.as_ref(), again);
        left.map_err(detail)
    }

    /// The memory as a run over a scanned pack would ask it. Unreadable, it
    /// answers nothing: the run says why.
    fn remembered(&self, scanned: &Scanned, settings: &Settings) -> Option<TmMemory> {
        let Scanned { scan, pair, .. } = scanned;
        let options = &settings.translation;
        if options.no_tm {
            return None;
        }
        let installed = installed(scan, scanned.kept());
        let names = installed.as_deref().unwrap_or(&scan.files);
        let style = style_directives(&pair.target, options.speech_level, options.term_style);
        moru_runtime::pack_memory(
            &self.0.data,
            pair,
            identity::called(&scanned.folder).as_deref(),
            scan.version.as_deref(),
            &style,
            names.iter().chain(&scan.left),
        )
        .map_err(|error| moru_core::warn!("a quote without the memory: {error}"))
        .ok()
        .flatten()
    }

    /// Pictures of `scan` that `reader`, a model, would have to look at.
    pub(super) fn unread(&self, job: Option<&JobDir>, reader: &str, scan: &Scan) -> usize {
        let store = moru_runtime::pictures::readings_dir(&self.0.data, reader);
        moru_translate::pictures::unread(job, &scan.pictures, Some(&store))
    }
}

/// The files of `scan` with what an earlier version keeps installed, as a run
/// sees them: their names bind the other lines.
pub(super) fn installed(scan: &Scan, previous: Option<&Previous>) -> Option<Vec<LaneFile>> {
    let previous = previous.filter(|previous| previous.reused() > 0)?;
    Some(previous.as_installed(&scan.files))
}

pub(super) fn pays_for(model: &moru_llm::Model) -> Pays {
    if is_local_provider(&model.provider) || free_api(model) {
        Pays::Nothing
    } else if is_plan(model) {
        Pays::Plan
    } else {
        Pays::Money
    }
}

/// `models` as one chain, each at the reasoning level `settings` gives it.
pub(super) fn chain_of(models: Vec<moru_llm::Model>, settings: &Settings) -> Chains {
    let members = models
        .into_iter()
        .map(|model| -> Member {
            let id = format!("{}/{}", model.provider, model.id);
            let effort = settings.model_efforts.get(&id).copied();
            (model, effort)
        })
        .collect();
    Chains::of_one(members)
}
