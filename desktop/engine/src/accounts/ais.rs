//! What translates here and what could: who runs each AI, how it is paid, and how it stands.

use gpui::{App, SharedString};
use moru_accounts::data::{Ai, AiKind, Connecting, Failed, Stands, Step, Why};
use translator::{AiConnection, AiKind as Pays, AiState};

use crate::{
    Engine,
    workbench::{Step as Going, ai_name, is_account, is_same, takes_code},
};

const CODEX: &str = "openai-codex";
const CHATGPT: &str = "chatgpt";
const CLAUDE_CODE: &str = "claude-code";
const CUSTOM: &str = "custom";

/// Where a ChatGPT account is told to take the codes one signs in with, as OpenAI's own help pages link to it.
pub(super) const CODE_SETTING: &str = "https://chatgpt.com/#settings/Security";

/// Whose keys can be entered here, in the order they are offered in.
const WITH_KEY: [WithKey; 5] = [
    WithKey {
        id: "google",
        maker: "Google",
        page: "https://aistudio.google.com/apikey",
    },
    WithKey {
        id: "anthropic",
        maker: "Anthropic",
        page: "https://console.anthropic.com/settings/keys",
    },
    WithKey {
        id: "openai",
        maker: "OpenAI",
        page: "https://platform.openai.com/api-keys",
    },
    WithKey {
        id: "openrouter",
        maker: "OpenRouter",
        page: "https://openrouter.ai/settings/keys",
    },
    WithKey {
        id: "deepseek",
        maker: "DeepSeek",
        page: "https://platform.deepseek.com/api_keys",
    },
];

struct WithKey {
    id: &'static str,
    maker: &'static str,
    /// Where one makes a key.
    page: &'static str,
}

/// Where a key of `ai` is made.
pub(super) fn key_page(ai: &str) -> Option<&'static str> {
    let known = WITH_KEY.iter().find(|known| known.id == ai)?;
    Some(known.page)
}

/// All there are to translate with, as every page has them.
pub(crate) fn ais(engine: &Engine) -> Vec<Ai> {
    let left = engine.settings.now().left_ais;
    let mut shown: Vec<_> = all(engine.ais(), engine.used_ai(), &left)
        .into_iter()
        .map(|ai| Ai {
            model: engine.model_of(&ai.id),
            ..ai
        })
        .collect();
    if let Some(settings) = engine.translator_settings() {
        let models = [
            &settings.translate_model,
            &settings.terms_model,
            &settings.pictures_model,
            &settings.review_model,
            &settings.review_merge_model,
        ];
        for model in models {
            let Some((id, model)) = model.split_once('/') else {
                continue;
            };
            if let Some(ai) = shown.iter_mut().find(|ai| ai.id == id) {
                if ai.stands == Stands::Ready && !left.iter().any(|left| is_same(left, id)) {
                    ai.stands = Stands::Connected;
                }
                continue;
            }
            let kind = if is_account(id) {
                AiKind::Plan
            } else if id == CUSTOM {
                AiKind::Server
            } else if matches!(
                id,
                "ollama" | "lm-studio" | "vllm" | "llama.cpp" | "litellm"
            ) {
                AiKind::Local
            } else {
                AiKind::Key
            };
            let found = engine.ais().iter().find(|ai| ai.provider == id);
            shown.push(Ai {
                id: id.to_owned().into(),
                name: name(id),
                maker: maker(id),
                kind,
                model: Some(model.to_owned().into()),
                stands: found.map_or(Stands::Away, |ai| stands(ai, engine.used_ai(), &left)),
                in_use: engine.used_ai() == Some(id),
                takes_code: takes_code(id),
                key_page: key_page(id).map(Into::into),
            });
        }
    }
    shown
}

pub(super) fn connecting(engine: &Engine) -> Option<Connecting> {
    let connecting = engine.connecting()?;
    Some(Connecting {
        id: connecting.ai.clone().into(),
        step: step(&connecting.step, connecting.with_code),
    })
}

fn step(now: &Going, with_code: bool) -> Step {
    match now {
        Going::Opening if with_code => Step::Code(None),
        Going::Opening | Going::Browser => Step::Browser,
        Going::Code { code, .. } => Step::Code(Some(code.clone().into())),
        Going::Checking => Step::Checking,
        Going::Failed(problem) => match &*problem.code {
            "key-refused" | "claude-token" => Step::Refused,
            "keychain" => Step::Unkept,
            code => Step::Failed(Failed {
                why: match code {
                    "signin-timed-out" => Why::TooLate,
                    "signin-denied" => Why::Denied,
                    _ => Why::Other,
                },
                with_code,
                details: problem.detail.clone(),
            }),
        },
    }
}

/// The subscriptions, then those that take a key, then what somebody runs himself. `left`: those that are signed in here
/// and that nobody wants.
fn all(found: &[AiConnection], used: Option<&str>, left: &[String]) -> Vec<Ai> {
    let known = |id: &str| found.iter().find(|ai| ai.provider == id);
    let new = |id: &str, kind| {
        let now = known(id);
        Ai {
            id: id.to_owned().into(),
            name: name(id),
            maker: maker(id),
            kind,
            model: None,
            stands: now.map_or(Stands::Away, |ai| stands(ai, used, left)),
            in_use: used == Some(id),
            takes_code: takes_code(id),
            key_page: key_page(id).map(Into::into),
        }
    };
    // Both of these are the same subscription: what is in use goes first, then what works, then what asks for less.
    let chatgpt = found.iter().filter(|ai| is_same(&ai.provider, CODEX));
    let rank = |ai: &&AiConnection| {
        let is_used = used == Some(&*ai.provider);
        (!is_used, ai.state != AiState::Ready, ai.provider != CODEX)
    };
    let chatgpt = chatgpt.min_by_key(rank);
    // Without its program there is nothing to sign in to.
    let claude = known(CLAUDE_CODE)
        .filter(|ai| ai.state != AiState::NotInstalled || used == Some(CLAUDE_CODE));
    let plans = chatgpt.into_iter().chain(claude).map(|ai| {
        // An organization may pay for each answer instead.
        let kind = match ai.kind {
            Pays::Key => AiKind::Key,
            _ => AiKind::Plan,
        };
        new(&ai.provider, kind)
    });
    let with_key = WITH_KEY.iter().map(|known| new(known.id, AiKind::Key));
    // Keys that were given to an earlier moru, which had more of these.
    let earlier = found.iter().filter(|ai| {
        let id = &*ai.provider;
        ai.kind == Pays::Key && !is_account(id) && id != CUSTOM && key_page(id).is_none()
    });
    let earlier = earlier.map(|ai| new(&ai.provider, AiKind::Key));
    let here = found.iter().filter(|ai| ai.kind == Pays::Local);
    let here = here.map(|ai| new(&ai.provider, AiKind::Local));
    plans
        .chain(with_key)
        .chain(earlier)
        .chain([new(CUSTOM, AiKind::Server)])
        .chain(here)
        .collect()
}

fn stands(ai: &AiConnection, used: Option<&str>, left: &[String]) -> Stands {
    let is_used = used == Some(&*ai.provider);
    match ai.state {
        AiState::Ready if is_used => Stands::Connected,
        AiState::Ready => match ai.kind {
            // Somebody has given it for this.
            Pays::Key => Stands::Connected,
            // As long as nothing translates, one that is signed in here is only a proposal.
            Pays::Plan
                if used.is_some() && !left.iter().any(|left| is_same(left, &ai.provider)) =>
            {
                Stands::Connected
            }
            Pays::Plan | Pays::Local => Stands::Ready,
        },
        AiState::SignedOut | AiState::Expired | AiState::NeedsConsent if is_used => {
            Stands::SignedOut
        }
        AiState::SignedOut | AiState::Expired | AiState::NeedsConsent => Stands::Away,
        // A server of one's own that is off is still there.
        _ if is_used || ai.provider == CUSTOM => Stands::Silent,
        _ => Stands::Away,
    }
}

/// As its row calls it, for what is said about it.
pub(crate) fn called(id: &str, cx: &App) -> SharedString {
    match id {
        CUSTOM => moru_accounts::SERVER.say(cx),
        id => name(id),
    }
}

/// As people call it, whoever's program or key leads to it.
fn name(id: &str) -> SharedString {
    match id {
        CODEX | CHATGPT => "ChatGPT".into(),
        CLAUDE_CODE | "anthropic" => "Claude".into(),
        id => ai_name(id),
    }
}

fn maker(id: &str) -> SharedString {
    match id {
        CODEX | CHATGPT => "OpenAI".into(),
        CLAUDE_CODE => "Anthropic".into(),
        id => {
            let known = WITH_KEY.iter().find(|known| known.id == id);
            known.map_or_else(|| ai_name(id), |known| known.maker.into())
        }
    }
}

#[cfg(test)]
mod tests {
    use moru_workbench::data::Problem;

    use super::*;

    const PLANS: [&str; 3] = [CODEX, CHATGPT, CLAUDE_CODE];
    const LOCALS: [&str; 2] = ["ollama", "lm-studio"];

    fn found(all: &[(&str, AiState)]) -> Vec<AiConnection> {
        let found = all.iter().map(|&(id, state)| AiConnection {
            provider: id.to_owned(),
            kind: match id {
                id if PLANS.contains(&id) => Pays::Plan,
                id if LOCALS.contains(&id) => Pays::Local,
                _ => Pays::Key,
            },
            state,
            account: None,
            detail: None,
            models: None,
        });
        found.collect()
    }

    /// How those stand that anybody has or could have at once.
    fn standing(
        now: &[(&str, AiState)],
        used: Option<&str>,
        left: &[&str],
    ) -> Vec<(String, Stands)> {
        let left: Vec<_> = left.iter().map(|&id| id.to_owned()).collect();
        let all = all(&found(now), used, &left).into_iter();
        let there = all.filter(|ai| ai.stands != Stands::Away);
        there.map(|ai| (ai.id.to_string(), ai.stands)).collect()
    }

    fn one(id: &str, stands: Stands) -> (String, Stands) {
        (id.to_owned(), stands)
    }

    #[test]
    fn a_code_is_waited_for_and_what_became_of_it_is_told_apart() {
        assert_eq!(step(&Going::Opening, true), Step::Code(None));
        assert_eq!(step(&Going::Opening, false), Step::Browser);
        for (code, wanted) in [
            ("signin-timed-out", Why::TooLate),
            ("signin-denied", Why::Denied),
            ("signin-network", Why::Other),
        ] {
            let problem = Problem {
                code: code.into(),
                detail: "why".into(),
            };
            let Step::Failed(failed) = step(&Going::Failed(problem), true) else {
                panic!("{code} is no end")
            };
            assert_eq!((failed.why, failed.with_code), (wanted, true));
        }
    }

    #[test]
    fn who_is_signed_in_here_is_proposed_until_something_translates() {
        let now = [
            (CODEX, AiState::Ready),
            (CLAUDE_CODE, AiState::Ready),
            ("ollama", AiState::Ready),
        ];
        let proposed = [CODEX, CLAUDE_CODE, "ollama"].map(|id| one(id, Stands::Ready));
        assert_eq!(standing(&now, None, &[]), proposed);
        let used = [
            one(CODEX, Stands::Connected),
            one(CLAUDE_CODE, Stands::Connected),
            one("ollama", Stands::Ready),
        ];
        assert_eq!(standing(&now, Some(CODEX), &[]), used);
        // Nobody wants Claude, and it stays signed in for other programs.
        let left = standing(&now, Some(CODEX), &[CLAUDE_CODE]);
        assert_eq!(left[1], one(CLAUDE_CODE, Stands::Ready));
    }

    #[test]
    fn one_subscription_is_there_once() {
        let count = |now: &[_], used| {
            let all = all(&found(now), used, &[]);
            let mut plans = all.into_iter().filter(|ai| ai.name == "ChatGPT");
            let first = plans.next().map(|ai| ai.id);
            assert!(plans.next().is_none());
            first.unwrap()
        };
        let nobody = [(CHATGPT, AiState::SignedOut), (CODEX, AiState::SignedOut)];
        assert_eq!(count(&nobody, None), CODEX);
        let one = [(CODEX, AiState::Expired), (CHATGPT, AiState::Ready)];
        assert_eq!(count(&one, None), CHATGPT);
        // What translates and doesn't work any more is what somebody has to be told of.
        assert_eq!(count(&one, Some(CODEX)), CODEX);
    }

    #[test]
    fn only_the_one_in_use_is_missed() {
        let now = [
            (CODEX, AiState::Expired),
            ("google", AiState::Ready),
            (CUSTOM, AiState::Offline),
            ("ollama", AiState::Offline),
        ];
        let key = one("google", Stands::Connected);
        let server = one(CUSTOM, Stands::Silent);
        assert_eq!(
            standing(&now, Some("google"), &[]),
            [key.clone(), server.clone()]
        );
        assert_eq!(
            standing(&now, Some(CODEX), &[]),
            [one(CODEX, Stands::SignedOut), key.clone(), server.clone()]
        );
        assert_eq!(
            standing(&now, Some("ollama"), &[]),
            [key, server, one("ollama", Stands::Silent)]
        );
    }

    #[test]
    fn claude_is_offered_where_its_program_is() {
        let has_claude = |state, used| {
            let all = all(&found(&[(CLAUDE_CODE, state)]), used, &[]);
            all.iter().any(|ai| ai.id == CLAUDE_CODE)
        };
        assert!(has_claude(AiState::SignedOut, None));
        assert!(!has_claude(AiState::NotInstalled, None));
        assert!(has_claude(AiState::NotInstalled, Some(CLAUDE_CODE)));
    }

    #[test]
    fn every_company_that_takes_a_key_has_a_name_and_a_page() {
        for known in WITH_KEY {
            assert_ne!(name(known.id), known.id);
            assert!(key_page(known.id).unwrap().starts_with("https://"));
        }
    }
}
