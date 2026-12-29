//! Who translates: the AIs somebody is signed in to, has a key for, or runs on this computer.

use gpui::{Context, SharedString};
use moru_workbench::data::{Problem, SignIn};
use tokio::sync::mpsc::unbounded_channel;
use translator::{Account, AiConnection, AiKind, AiState, CodexStep, Forgotten, Job, Settings};
use uuid::Uuid;

use super::{
    Bench,
    say::{self, CLAUDE_CODE, LOCAL},
    working,
};
use crate::{Changed, Engine, accounts::called, words};

const CODEX: &str = "openai-codex";
const CHATGPT: &str = "chatgpt";
/// The code of a problem that is only the way to somebody.
const UNREACHABLE: &str = "signin-network";

/// An AI that is being connected.
pub(crate) struct Connecting {
    /// Its id, as it stands in the names of models.
    pub(crate) ai: String,
    pub(crate) step: Step,
    /// With a code, because somebody wants that or because the browser has no way back to here.
    pub(crate) with_code: bool,
    /// New translations are made with it from then on.
    uses: bool,
    /// What was opened for it in the browser.
    page: Option<String>,
    attempt: Uuid,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Step {
    Opening,
    /// Its page is open in the browser and waits for the person.
    Browser,
    /// The code is to be typed on that page, in any browser.
    Code {
        url: String,
        code: String,
    },
    /// It is looked which models there are.
    Checking,
    Failed(Problem),
}

impl Engine {
    /// What translates, once it is open.
    pub(crate) fn bench(&self) -> Option<Bench> {
        self.translating.bench.clone()
    }

    /// What translations go by. None as long as nothing can be translated.
    pub(crate) fn translator_settings(&self) -> Option<&translator::Settings> {
        let translating = &self.translating;
        translating.bench.as_ref().map(|_| &translating.settings)
    }

    pub(crate) fn ais(&self) -> &[AiConnection] {
        &self.translating.ais
    }

    /// Whether it is known how they stand. Without what translates nobody ever says.
    pub(crate) fn knows_ais(&self) -> bool {
        !self.translating.ais.is_empty() || self.translating.trouble.is_some()
    }

    pub(crate) fn connecting(&self) -> Option<&Connecting> {
        self.translating.connecting.as_ref()
    }

    /// The one that new translations are made with.
    pub(crate) fn used_ai(&self) -> Option<&str> {
        let settings = &self.translating.settings;
        // A model somebody named goes before the AI he chose.
        [
            say::provider(&settings.translate_model),
            settings.ai.as_str(),
        ]
        .into_iter()
        .find(|ai| !ai.is_empty())
    }

    /// The model an AI translates with, or would.
    pub(crate) fn model_of(&self, ai: &str) -> Option<SharedString> {
        let named = &self.translating.settings.translate_model;
        if say::provider(named) == ai {
            return Some(say::model(named));
        }
        let pair = self.translating.bench.as_ref()?.model_pair(ai)?;
        Some(say::model(&pair.fast))
    }

    pub(crate) fn site_account(&self) -> Option<&Account> {
        self.translating.account.as_ref()
    }

    pub(crate) fn set_site_account(&mut self, account: Option<Account>, cx: &mut Context<Self>) {
        self.translating.account = account;
        cx.emit(Changed::Accounts);
    }

    /// Looks which of them are ready.
    pub(crate) fn find_ais(&mut self, cx: &mut Context<Self>) {
        let Some(bench) = self.bench() else { return };
        self.work(
            async move || bench.ai_connections().await,
            cx,
            |engine, found, cx| match found {
                Ok(found) => engine.found_ais(found, cx),
                Err(error) => log::warn!("nobody knows which AIs there are: {error}"),
            },
        );
    }

    fn found_ais(&mut self, found: Vec<AiConnection>, cx: &mut Context<Self>) {
        // A key was given for nothing else. A subscription that is signed in on this computer is somebody's to offer.
        if self.used_ai().is_none() {
            let given =
                |ai: &&AiConnection| ai.kind == AiKind::Key && !say::is_account(&ai.provider);
            let mut given = found.iter().filter(given);
            let ready = given.find(|ai| ai.state == AiState::Ready && ai.models.is_some());
            if let Some(ready) = ready.map(|ai| ai.provider.clone()) {
                self.use_ai(&ready, cx);
            }
        }
        let changed = self.translating.ais != found;
        self.translating.ais = found;
        if changed && self.advanced.wanted {
            self.look_at_roles(cx);
        }
        cx.emit(Changed::Accounts);
        // Reconnecting a role can change who pays without changing the translator.
        if changed {
            self.count_again(cx);
        }
        self.show_translating(cx);
    }

    /// Signs in to one of them, or uses it where nobody has to.
    pub(crate) fn connect_ai(&mut self, ai: &str, cx: &mut Context<Self>) {
        let mut found = self.translating.ais.iter();
        let is_ready = found.any(|known| known.provider == ai && known.state == AiState::Ready);
        match is_ready || !say::is_account(ai) {
            true => {
                self.wants(ai);
                self.cancel_connecting(cx);
                self.use_ai(ai, cx)
            }
            false => self.sign_in(ai, true, cx),
        }
    }

    /// Restores a role's connection without changing any model assignment.
    pub(crate) fn reconnect_model(&mut self, model: String, cx: &mut Context<Self>) {
        let Some((provider, _)) = model.split_once('/') else {
            return;
        };
        let provider = provider.to_owned();
        self.advanced.reconnect = Some(model);
        if say::is_account(&provider) {
            self.sign_in(&provider, false, cx);
        } else if LOCAL.contains(&provider.as_str()) {
            self.wants(&provider);
            self.find_ais(cx);
            if self.advanced.wanted {
                self.look_at_roles(cx);
            }
        }
        cx.emit(Changed::Accounts);
    }

    /// Begins once more to sign in to the same one: with a code, for a browser that doesn't come back here, or without.
    pub(crate) fn sign_in_anew(&mut self, with_code: bool, cx: &mut Context<Self>) {
        if let Some(Connecting { ai, uses, .. }) = self.connecting()
            && takes_code(ai)
        {
            let (ai, uses) = (ai.clone(), *uses);
            self.sign_in_by(&ai, with_code, uses, cx);
        }
    }

    /// Shows the page once more that somebody signs in on.
    pub(crate) fn open_sign_in(&mut self, cx: &mut Context<Self>) {
        let Some(connecting) = self.connecting() else {
            return;
        };
        let page = match &connecting.step {
            Step::Code { url, .. } => Some(url),
            _ => connecting.page.as_ref(),
        };
        match page {
            Some(page) => cx.open_url(page),
            // Claude Code opens its page itself, and tells nobody which one.
            None => {
                let (ai, uses) = (connecting.ai.clone(), connecting.uses);
                self.sign_in(&ai, uses, cx)
            }
        }
    }

    pub(super) fn opened(&mut self, page: String) {
        if let Some(connecting) = &mut self.translating.connecting {
            connecting.page = Some(page);
        }
    }

    /// `uses`: new translations are made with it from then on.
    pub(super) fn sign_in(&mut self, ai: &str, uses: bool, cx: &mut Context<Self>) {
        self.sign_in_by(ai, false, uses, cx);
    }

    fn sign_in_by(&mut self, ai: &str, with_code: bool, uses: bool, cx: &mut Context<Self>) {
        let Some(bench) = self.bench() else { return };
        let before = self.translating.connecting.take();
        let attempt = self.begin_connecting(ai, Step::Opening, with_code, uses);
        self.connecting_changed(cx);
        let (tell, mut told) = unbounded_channel();
        cx.spawn(async move |engine, cx| {
            while let Some(step) = told.recv().await {
                let go = |engine: &mut Self, cx: &mut Context<Self>| {
                    if let Some(connecting) = engine.at(attempt) {
                        connecting.with_code |= matches!(step, Step::Code { .. });
                        connecting.step = step;
                        engine.connecting_changed(cx);
                    }
                };
                if engine.update(cx, go).is_err() {
                    break;
                }
            }
        })
        .detach();
        let id = ai.to_owned();
        let sign_in = async move || {
            // There is one attempt at a time.
            if let Some(before) = before {
                give_up(&bench, before).await;
            }
            match id.as_str() {
                CODEX => {
                    let step = move |step| {
                        let step = match step {
                            CodexStep::Browser => Step::Browser,
                            CodexStep::Device { url, code } => Step::Code { url, code },
                        };
                        tell.send(step).ok();
                    };
                    bench.codex_login(attempt, Some(with_code), step).await?;
                }
                CLAUDE_CODE => {
                    let step = move |_| {
                        tell.send(Step::Browser).ok();
                    };
                    bench.claude_login(attempt, step).await?;
                }
                _ => {
                    tell.send(Step::Browser).ok();
                    bench.chatgpt_login(attempt, None, None).await?;
                }
            }
            ready(&bench, &id, uses).await
        };
        self.work(sign_in, cx, move |engine, found, cx| {
            engine.connected(attempt, found, cx)
        });
    }

    /// Takes a key once its company has taken it, or a server of one's own with the model of it that translates.
    pub(crate) fn give_key(
        &mut self,
        ai: &str,
        key: String,
        server: Option<(String, String)>,
        uses: bool,
        cx: &mut Context<Self>,
    ) {
        self.cancel_connecting(cx);
        let Some(bench) = self.bench() else { return };
        let attempt = self.begin_connecting(ai, Step::Checking, false, uses);
        self.connecting_changed(cx);
        let id = ai.to_owned();
        let give = async move || {
            match server {
                Some((address, model)) if uses => {
                    bench.connect_server(address, key, model).await?;
                }
                Some((address, model)) => {
                    bench.reconnect_server(address, key, model).await?;
                }
                None => bench.connect_key(id.clone(), key).await?,
            }
            ready(&bench, &id, uses).await
        };
        self.work(give, cx, move |engine, found, cx| {
            engine.connected(attempt, found, cx)
        });
    }

    fn begin_connecting(&mut self, ai: &str, step: Step, with_code: bool, uses: bool) -> Uuid {
        let attempt = Uuid::new_v4();
        self.translating.connecting = Some(Connecting {
            ai: ai.to_owned(),
            step,
            with_code,
            uses,
            page: None,
            attempt,
        });
        attempt
    }

    /// The one that is being connected, if it is still this one.
    fn at(&mut self, attempt: Uuid) -> Option<&mut Connecting> {
        let connecting = self.translating.connecting.as_mut();
        connecting.filter(|connecting| connecting.attempt == attempt)
    }

    fn connecting_changed(&mut self, cx: &mut Context<Self>) {
        cx.emit(Changed::Accounts);
        self.show_translating(cx);
    }

    fn connected(
        &mut self,
        attempt: Uuid,
        found: Result<Vec<AiConnection>, String>,
        cx: &mut Context<Self>,
    ) {
        let Some(connecting) = self.at(attempt) else {
            return;
        };
        match found {
            Ok(found) => {
                let (ai, uses) = (connecting.ai.clone(), connecting.uses);
                self.translating.connecting = None;
                self.advanced.reconnect = None;
                self.wants(&ai);
                let jobs = self.translating.jobs.iter_mut();
                let each = jobs.map(|Job { crew, now, .. }| (say::provider(&crew.translate), now));
                working::goes_on_with(&ai, each);
                match uses {
                    // It is known who translates before it is known who is connected.
                    true => self.use_one_of(&ai, found, cx),
                    false => self.found_ais(found, cx),
                }
            }
            Err(error) => {
                let problem = say::problem(&error);
                let is_unreachable = problem.code == UNREACHABLE;
                connecting.step = Step::Failed(problem);
                if is_unreachable {
                    self.miss_network(cx);
                }
                self.connecting_changed(cx);
            }
        }
    }

    /// There is a network again: what had to wait for it goes on.
    pub(crate) fn translate_with_network(&mut self, cx: &mut Context<Self>) {
        let Some(bench) = self.bench() else { return };
        let jobs = self.translating.jobs.iter_mut();
        working::goes_on(jobs.map(|Job { now, .. }| (now.waits_for_network(), now)));
        self.show_translating(cx);
        self.look_at_sign_in(cx);
        self.work(
            async move || bench.network_is_back().await,
            cx,
            |_, told, _| {
                if let Err(error) = told {
                    log::warn!("the jobs don't know that the network is back: {error}");
                }
            },
        );
    }

    /// Somebody may have signed in, and the connection was gone before it was seen what that is good for.
    pub(super) fn look_at_sign_in(&mut self, cx: &mut Context<Self>) {
        let Some(bench) = self.bench() else { return };
        let unseen = self.connecting().filter(|connecting| {
            matches!(&connecting.step, Step::Failed(problem) if problem.code == UNREACHABLE)
        });
        let Some(Connecting {
            ai, attempt, uses, ..
        }) = unseen
        else {
            return;
        };
        let (ai, attempt, uses) = (ai.clone(), *attempt, *uses);
        let look = async move || ready(&bench, &ai, uses).await;
        self.work(look, cx, move |engine, found, cx| {
            if found.is_ok() {
                engine.connected(attempt, found, cx);
            }
        });
    }

    /// It may translate again after somebody has disconnected it.
    fn wants(&self, ai: &str) {
        self.settings
            .change(|settings| settings.left_ais.retain(|left| !is_same(left, ai)));
    }

    /// Makes new translations with it.
    pub(crate) fn use_ai(&mut self, ai: &str, cx: &mut Context<Self>) {
        let Some(bench) = self.bench() else { return };
        let ai = ai.to_owned();
        self.forget_price();
        self.work(async move || bench.use_ai(ai).await, cx, Self::has_chosen);
    }

    /// The same for one that has just come among them.
    fn use_one_of(&mut self, ai: &str, found: Vec<AiConnection>, cx: &mut Context<Self>) {
        let Some(bench) = self.bench() else { return };
        let ai = ai.to_owned();
        self.forget_price();
        self.work(
            async move || bench.use_ai(ai).await,
            cx,
            |engine, used, cx| {
                engine.translating.ais = found;
                engine.has_chosen(used, cx);
            },
        );
    }

    /// Signs out of an AI, or forgets its key. Something else translates from then on, if there is anything.
    pub(crate) fn leave_ai(&mut self, ai: String, cx: &mut Context<Self>) {
        self.cancel_connecting(cx);
        let Some(bench) = self.bench() else { return };
        self.settings
            .change(|settings| settings.left_ais.push(ai.clone()));
        if self.advanced.wanted {
            self.look_at_roles(cx);
        }
        let left = self.settings.now().left_ais;
        let is_used =
            self.used_ai() == Some(&*ai) && self.translating.settings.translate_model.is_empty();
        let next = is_used.then(|| next_after(&left, self.ais()));
        let leave = async move || {
            let forgotten = match &*ai {
                CODEX => bench.codex_logout().await.map(|_| None),
                CHATGPT => bench.chatgpt_logout().await.map(|_| None),
                // Claude Code has its own sign-in, which other programs use, and what runs on this computer has none.
                CLAUDE_CODE => Ok(None),
                id if LOCAL.contains(&id) => Ok(None),
                _ => bench.forget_key(ai.clone()).await.map(Some),
            };
            let forgotten = forgotten?;
            let settings = match next {
                Some(Some(next)) => Some(bench.use_ai(next).await?),
                Some(None) => Some(bench.use_no_ai().await?),
                None => None,
            };
            let found = bench.ai_connections().await?;
            Ok::<_, String>((ai, forgotten, settings, found))
        };
        self.work(leave, cx, |engine, left, cx| match left {
            Ok((ai, forgotten, settings, found)) => {
                if let Some(settings) = settings {
                    engine.has_chosen(Ok(settings), cx);
                }
                engine.found_ais(found, cx);
                let words = words::disconnected(&called(&ai, cx), cx);
                let Some(forgotten) = forgotten else {
                    return engine.say(words, cx);
                };
                let back = move |engine: &mut Self, cx: &mut Context<Self>| {
                    engine.have_ai_back(ai.clone(), forgotten.clone(), cx);
                };
                engine.say_with_undo(words, back, cx);
            }
            Err(error) => {
                log::warn!("this AI can't be left: {error}");
                engine.say(words::NOT_LEFT.say(cx), cx);
                engine.find_ais(cx);
            }
        });
    }

    /// Its key again, as nobody may be able to look that up. It translates again if it did.
    fn have_ai_back(&mut self, ai: String, forgotten: Forgotten, cx: &mut Context<Self>) {
        let Some(bench) = self.bench() else { return };
        self.wants(&ai);
        let remember = async move || {
            let settings = bench.give_key_back(forgotten).await?;
            Ok::<_, String>((settings, bench.ai_connections().await?))
        };
        self.work(remember, cx, move |engine, back, cx| match back {
            Ok((settings, found)) => {
                engine.has_chosen(Ok(settings), cx);
                engine.found_ais(found, cx);
                engine.say(words::connected_again(&called(&ai, cx), cx), cx);
            }
            Err(error) => {
                log::warn!("this AI can't be had back: {error}");
                engine.say(words::NOT_LEFT.say(cx), cx);
                engine.find_ais(cx);
            }
        });
    }

    fn has_chosen(&mut self, used: Result<Settings, String>, cx: &mut Context<Self>) {
        match used {
            Ok(settings) => {
                self.translating.settings = settings;
                if self.advanced.wanted {
                    self.look_at_roles(cx);
                }
                cx.emit(Changed::Accounts);
                // Another one costs something else.
                self.count_again(cx);
                self.show_translating(cx);
            }
            Err(error) => {
                log::warn!("this AI can't be used: {error}");
                self.say(say::NOT_USED.say(cx), cx);
                // The one before is in use as it was.
                self.count_again(cx);
                cx.emit(Changed::Accounts);
            }
        }
    }

    pub(crate) fn cancel_connecting(&mut self, cx: &mut Context<Self>) {
        let Some(connecting) = self.translating.connecting.take() else {
            return;
        };
        self.connecting_changed(cx);
        let Some(bench) = self.bench() else { return };
        let cancel = async move || give_up(&bench, connecting).await;
        self.work(cancel, cx, |_, (), _| {});
    }

    /// How it stands with signing in to the AI of a job.
    pub(super) fn signing_in(&self, ai: &str) -> Option<SignIn> {
        let connecting = self.connecting().filter(|connecting| connecting.ai == ai)?;
        Some(match &connecting.step {
            Step::Failed(problem) => SignIn::Failed {
                cause: match problem.code.strip_prefix("signin-") {
                    Some(cause) => cause.into(),
                    None => problem.code.clone(),
                },
                detail: problem.detail.clone(),
            },
            _ if connecting.with_code => SignIn::Code,
            _ => SignIn::Browser,
        })
    }
}

/// Whether one can sign in to it with a code.
pub(crate) fn takes_code(ai: &str) -> bool {
    ai == CODEX
}

/// Whether these are one AI: ChatGPT has two ways in, to the same subscription.
pub(crate) fn is_same(one: &str, other: &str) -> bool {
    let is_chatgpt = |id| matches!(id, CODEX | CHATGPT);
    one == other || (is_chatgpt(one) && is_chatgpt(other))
}

/// What translates once none of `left` shall: whatever is connected, a subscription before a key. What runs on this
/// computer is slow, and has to be asked for.
fn next_after(left: &[String], found: &[AiConnection]) -> Option<String> {
    let ready = found.iter().filter(|ai| {
        let is_ready = ai.state == AiState::Ready && ai.models.is_some();
        let is_left = left.iter().any(|left| is_same(left, &ai.provider));
        is_ready && !is_left && ai.kind != AiKind::Local
    });
    let next = ready.min_by_key(|ai| ai.kind != AiKind::Plan)?;
    Some(next.provider.clone())
}

async fn give_up(bench: &Bench, Connecting { ai, attempt, .. }: Connecting) {
    match ai.as_str() {
        CODEX => drop(bench.codex_cancel(attempt).await),
        CLAUDE_CODE => drop(bench.claude_cancel(attempt).await),
        CHATGPT => drop(bench.chatgpt_cancel(attempt).await),
        // Nothing goes on for a key.
        _ => {}
    }
}

/// All of them, once this one is ready to translate.
async fn ready(bench: &Bench, ai: &str, needs_pair: bool) -> Result<Vec<AiConnection>, String> {
    let found = bench.ai_connections().await?;
    let known = found.iter().find(|known| known.provider == ai);
    match known {
        Some(known) if known.state == AiState::Ready && (!needs_pair || known.models.is_some()) => {
            Ok(found)
        }
        Some(known) => Err(known
            .detail
            .clone()
            .unwrap_or_else(|| format!("ai-unknown: {:?}", known.state))),
        None => Err("ai-unknown: Nobody knows this AI.".to_owned()),
    }
}
