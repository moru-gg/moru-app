use std::{collections::BTreeSet, sync::Arc};

use gpui::{Context, SharedString};
use moru_frame::Both;
use moru_settings::data::{self, Assignment, Billing, Model, Role, Tune, Tuning};
use moru_translate::budget::Role as Work;
use serde_json::json;
use translator::{AiKind, AiState, Settings};

use crate::{Changed, Engine, accounts::called, workbench::is_same};

#[derive(Default)]
pub(crate) struct Advanced {
    pub(crate) wanted: bool,
    pub(crate) reconnect: Option<String>,
    pub(crate) saving: usize,
    pub(crate) problem: Option<Both>,
    pub(crate) cause: Option<SharedString>,
    loading: bool,
    turn: usize,
    models: Arc<[Model]>,
}

pub(crate) fn work(role: Role) -> Work {
    match role {
        Role::Translate => Work::Translate,
        Role::Terms => Work::Terms,
        Role::Pictures => Work::Pictures,
        Role::Review => Work::Review,
        Role::Merge => Work::Merge,
    }
}

fn field(role: Role) -> &'static str {
    match role {
        Role::Translate => "translate_model",
        Role::Terms => "terms_model",
        Role::Pictures => "pictures_model",
        Role::Review => "review_model",
        Role::Merge => "review_merge_model",
    }
}

fn named(settings: &Settings, role: Role) -> &str {
    match role {
        Role::Translate => &settings.translate_model,
        Role::Terms => &settings.terms_model,
        Role::Pictures => &settings.pictures_model,
        Role::Review => &settings.review_model,
        Role::Merge => &settings.review_merge_model,
    }
}

fn named_mut(settings: &mut Settings, role: Role) -> &mut String {
    match role {
        Role::Translate => &mut settings.translate_model,
        Role::Terms => &mut settings.terms_model,
        Role::Pictures => &mut settings.pictures_model,
        Role::Review => &mut settings.review_model,
        Role::Merge => &mut settings.review_merge_model,
    }
}

fn fallback_role(role: Role) -> Option<translator::Role> {
    use translator::Role as Saved;
    Some(match role {
        Role::Translate => Saved::TranslateModel,
        Role::Terms => Saved::TermsModel,
        Role::Pictures => return None,
        Role::Review => Saved::ReviewModel,
        Role::Merge => Saved::ReviewMergeModel,
    })
}

fn assignments(engine: &Engine, settings: &Settings) -> Arc<[Assignment]> {
    let Some(bench) = engine.bench() else {
        return Arc::default();
    };
    let crew = bench.run_crew(settings, settings.preset);
    let mut automatic = settings.clone();
    if automatic.ai.is_empty() {
        automatic.ai = settings
            .translate_model
            .split_once('/')
            .map_or("", |(provider, _)| provider)
            .to_owned();
    }
    Role::ALL
        .into_iter()
        .map(|role| {
            let own = std::mem::take(named_mut(&mut automatic, role));
            let default: Option<SharedString> = bench
                .run_crew(&automatic, settings.preset)
                .map(|crew| crew.model(work(role)).to_owned().into());
            *named_mut(&mut automatic, role) = own;
            let effort = crew
                .as_ref()
                .and_then(|crew| crew.effort(settings, work(role)));
            let fallbacks = fallback_role(role).and_then(|role| settings.fallbacks.get(&role));
            Assignment {
                role,
                named: (!named(settings, role).is_empty())
                    .then(|| named(settings, role).to_owned().into()),
                missing: match named(settings, role) {
                    "" => default
                        .as_ref()
                        .is_some_and(|id| engine.role_account_missing(id)),
                    id => engine.role_account_missing(id),
                },
                default,
                effort: effort.map(|effort| effort.as_str().into()),
                fallbacks: fallbacks
                    .into_iter()
                    .flatten()
                    .map(|id| id.clone().into())
                    .collect(),
            }
        })
        .collect()
}

pub(super) fn shown(engine: &Engine) -> data::Advanced {
    let now = &engine.advanced;
    let Some(settings) = engine.translator_settings() else {
        return data::Advanced::default();
    };
    let ways = &settings.translation;
    data::Advanced {
        roles: if now.wanted {
            assignments(engine, settings)
        } else {
            Arc::default()
        },
        models: now.models.clone(),
        loading: now.loading,
        saving: now.saving > 0,
        problem: now.problem.clone(),
        cause: now.cause.clone(),
        tuning: Tuning {
            concurrent: ways.max_concurrent,
            lines: ways.batch_size,
            characters: ways.max_batch_chars,
            repairs: ways.max_refine,
            names_first: ways.use_graph,
            memory: !ways.no_tm,
            terms_first: ways.curate_terms,
            term_questions: ways.term_questions,
            reuse: ways.reuse_previous,
            compact: settings.compact_short_batches,
        },
    }
}

impl Engine {
    pub(crate) fn role_account_missing(&self, model: &str) -> bool {
        let provider = model.split('/').next().unwrap_or_default();
        !provider.is_empty()
            && (self
                .settings
                .with(|settings| settings.left_ais.iter().any(|left| is_same(left, provider)))
                || !self
                    .ais()
                    .iter()
                    .any(|ai| ai.provider == provider && ai.state == AiState::Ready))
    }

    pub(crate) fn roles_need_refresh(&self, settings: &Settings) -> bool {
        let Some(before) = self.translator_settings() else {
            return false;
        };
        self.advanced.wanted
            && (before.ai != settings.ai
                || before.preset != settings.preset
                || Role::ALL
                    .into_iter()
                    .any(|role| named(before, role) != named(settings, role)))
    }

    pub(crate) fn look_at_roles(&mut self, cx: &mut Context<Self>) {
        self.advanced.wanted = true;
        let (Some(bench), Some(settings)) = (self.bench(), self.translator_settings()) else {
            return;
        };
        let roles = assignments(self, settings);
        let wanted: BTreeSet<String> = roles
            .iter()
            .flat_map(|role| {
                role.named
                    .iter()
                    .chain(role.default.iter())
                    .chain(&role.fallbacks)
                    .map(ToString::to_string)
            })
            .collect();
        let ready: Vec<_> = self
            .ais()
            .iter()
            .filter(|ai| {
                ai.state == AiState::Ready
                    && !self.role_account_missing(&format!("{}/", ai.provider))
            })
            .map(|ai| ai.provider.clone())
            .collect();
        self.advanced.turn += 1;
        let turn = self.advanced.turn;
        self.advanced.loading = true;
        self.advanced.problem = None;
        self.advanced.cause = None;
        cx.emit(Changed::Settings);
        self.work(
            async move || {
                let catalogs = futures_util::future::join_all(ready.into_iter().map(|provider| {
                    let bench = bench.clone();
                    async move { bench.model_catalog(provider, String::new()).await }
                }))
                .await;
                let mut rows = Vec::new();
                let mut failed = false;
                for catalog in catalogs {
                    match catalog {
                        Ok(catalog) => rows.extend(catalog),
                        Err(error) => {
                            log::warn!("the model list could not be read: {error}");
                            failed = true;
                        }
                    }
                }
                let details: Vec<_> = wanted
                    .into_iter()
                    .filter(|id| {
                        rows.iter()
                            .find(|row| row.id == *id)
                            .is_none_or(|row| id.starts_with("ollama/") && row.efforts.is_empty())
                    })
                    .collect();
                for ids in details.chunks(12) {
                    for fact in bench.model_facts(ids.to_vec()).await? {
                        if let Some(row) = rows.iter_mut().find(|row| row.id == fact.id) {
                            // Ollama lists names separately from its reasoning controls.
                            row.efforts = fact.efforts;
                        } else {
                            rows.push(fact);
                        }
                    }
                }
                Ok::<_, String>((rows, failed))
            },
            cx,
            move |engine, found, cx| {
                if engine.advanced.turn != turn {
                    return;
                }
                engine.advanced.loading = false;
                match found {
                    Ok((rows, failed)) => {
                        engine.advanced.models = rows
                            .into_iter()
                            .map(|row| {
                                let provider = row.id.split('/').next().unwrap_or_default();
                                let kind = engine
                                    .ais()
                                    .iter()
                                    .find(|ai| ai.provider == provider)
                                    .map(|ai| ai.kind);
                                let billing = match kind {
                                    Some(AiKind::Plan) => Billing::Plan,
                                    Some(AiKind::Key) => Billing::Usage,
                                    Some(AiKind::Local) => Billing::Local,
                                    _ if matches!(
                                        provider,
                                        "openai-codex" | "chatgpt" | "claude-code"
                                    ) =>
                                    {
                                        Billing::Plan
                                    }
                                    _ if matches!(
                                        provider,
                                        "ollama" | "lm-studio" | "vllm" | "llama.cpp" | "litellm"
                                    ) =>
                                    {
                                        Billing::Local
                                    }
                                    _ => Billing::Usage,
                                };
                                Model {
                                    ai: called(provider, cx),
                                    connected: !engine.role_account_missing(&row.id),
                                    id: row.id.into(),
                                    name: row.name.into(),
                                    billing,
                                    sees: row.sees == Some(true),
                                    efforts: row
                                        .efforts
                                        .into_iter()
                                        .map(|effort| effort.as_str().into())
                                        .collect(),
                                }
                            })
                            .collect();
                        if failed {
                            engine.advanced.problem = Some(list_failed());
                        }
                    }
                    Err(error) => {
                        log::warn!("the model list could not be read: {error}");
                        engine.advanced.problem = Some(list_failed());
                    }
                }
                cx.emit(Changed::Settings);
            },
        );
    }

    pub(crate) fn set_role(
        &mut self,
        role: Role,
        model: Option<SharedString>,
        cx: &mut Context<Self>,
    ) {
        let Some(settings) = self.translator_settings() else {
            return;
        };
        if model.as_deref().unwrap_or_default() == named(settings, role) {
            return;
        }
        let mut fallbacks = settings.fallbacks.clone();
        if let Some(role) = fallback_role(role) {
            fallbacks.remove(&role);
        }
        let mut efforts = settings.role_efforts.clone();
        efforts.remove(&work(role));
        let mut patch = json!({ field(role): model.as_deref().unwrap_or_default(), "fallbacks": fallbacks, "role_efforts": efforts });
        if role == Role::Translate {
            let mut seen = settings.seen.clone();
            seen.insert("model_roles".into());
            patch["seen"] = json!(seen);
        }
        if role == Role::Translate && model.is_none() && settings.ai.is_empty() {
            patch["ai"] = settings
                .translate_model
                .split_once('/')
                .map_or("", |(provider, _)| provider)
                .into();
        }
        self.patch(patch, cx);
    }

    pub(crate) fn set_role_effort(
        &mut self,
        role: Role,
        effort: Option<SharedString>,
        cx: &mut Context<Self>,
    ) {
        let Some(settings) = self.translator_settings() else {
            return;
        };
        let effort = match effort {
            Some(effort) => match effort.parse::<moru_llm::Effort>() {
                Ok(effort) => Some(effort),
                Err(_) => return,
            },
            None => None,
        };
        let mut efforts = settings.role_efforts.clone();
        efforts.insert(work(role), effort);
        self.patch(json!({ "role_efforts": efforts }), cx);
    }

    pub(crate) fn set_fallbacks(
        &mut self,
        role: Role,
        models: Vec<SharedString>,
        cx: &mut Context<Self>,
    ) {
        let (Some(settings), Some(saved)) = (self.translator_settings(), fallback_role(role))
        else {
            return;
        };
        let mut fallbacks = settings.fallbacks.clone();
        fallbacks.insert(saved, models.iter().map(ToString::to_string).collect());
        let mut patch = json!({ "fallbacks": fallbacks });
        if named(settings, role).is_empty() && !models.is_empty() {
            let Some(crew) = self
                .bench()
                .and_then(|bench| bench.run_crew(settings, settings.preset))
            else {
                return;
            };
            patch[field(role)] = crew.model(work(role)).into();
        }
        self.patch(patch, cx);
    }

    pub(crate) fn reset_roles(&mut self, cx: &mut Context<Self>) {
        let Some(settings) = self.translator_settings() else {
            return;
        };
        let mut fallbacks = settings.fallbacks.clone();
        let mut efforts = settings.role_efforts.clone();
        let mut patch = json!({});
        if settings.ai.is_empty() {
            patch["ai"] = settings
                .translate_model
                .split_once('/')
                .map_or("", |(provider, _)| provider)
                .into();
        }
        for role in Role::ALL {
            patch[field(role)] = "".into();
            efforts.insert(work(role), None);
            if let Some(role) = fallback_role(role) {
                fallbacks.remove(&role);
            }
        }
        patch["fallbacks"] = json!(fallbacks);
        patch["role_efforts"] = json!(efforts);
        self.patch(patch, cx);
    }

    pub(crate) fn tune_translation(&mut self, change: Tune, cx: &mut Context<Self>) {
        let (name, value) = match change {
            Tune::Concurrent(value) => ("max_concurrent", json!(value)),
            Tune::Lines(value) => ("batch_size", json!(value)),
            Tune::Characters(value) => ("max_batch_chars", json!(value)),
            Tune::Repairs(value) => ("max_refine", json!(value)),
            Tune::NamesFirst(value) => ("use_graph", json!(value)),
            Tune::Memory(value) => ("no_tm", json!(!value)),
            Tune::TermsFirst(value) => ("curate_terms", json!(value)),
            Tune::TermQuestions(value) => ("term_questions", json!(value)),
            Tune::Reuse(value) => ("reuse_previous", json!(value)),
            Tune::Compact(value) => {
                return self.patch(json!({ "compact_short_batches": value }), cx);
            }
        };
        self.patch(json!({ "translation": { name: value } }), cx);
    }

    pub(crate) fn reset_tuning(&mut self, cx: &mut Context<Self>) {
        let defaults = translator::TranslationDefaults::default();
        self.patch(
            json!({
                "compact_short_batches": true,
                "translation": {
                    "max_concurrent": defaults.max_concurrent,
                    "batch_size": defaults.batch_size,
                    "max_batch_chars": defaults.max_batch_chars,
                    "max_refine": defaults.max_refine,
                    "use_graph": defaults.use_graph,
                    "no_tm": defaults.no_tm,
                    "curate_terms": defaults.curate_terms,
                    "term_questions": defaults.term_questions,
                    "reuse_previous": defaults.reuse_previous,
                },
            }),
            cx,
        );
    }
}

fn list_failed() -> Both {
    Both {
        ko: "모델 목록을 가져오지 못했어요".into(),
        en: "Could not load the model list".into(),
    }
}
