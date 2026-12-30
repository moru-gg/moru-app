//! The design's own data, and what its buttons do to it.

use std::sync::Arc;

use gpui::SharedString;

use crate::data::{
    Accounts, Act, Ai, AiKind, Connecting, Failed, Refusal, SignIn, Source, Stands, Step, Why,
};

/// What somebody types on the page of ChatGPT or of Microsoft.
const CODE: &str = "W7K4-9P2M";

pub struct Sample(Arc<Accounts>);

fn all() -> Accounts {
    serde_json::from_str(include_str!("../fixtures/accounts.json"))
        .unwrap_or_else(|error| panic!("accounts.json: {error}"))
}

impl Default for Sample {
    fn default() -> Self {
        Self(Arc::new(all()))
    }
}

impl Sample {
    pub fn change(&mut self, change: impl FnOnce(&mut Accounts)) {
        change(Arc::make_mut(&mut self.0));
    }

    /// As it is before anybody has signed in to play.
    pub fn sign_out(&mut self) {
        self.change(|accounts| {
            accounts.players.clear();
            accounts.officially = true;
        });
    }

    /// One of the AIs stands like this.
    pub fn stand(&mut self, id: &str, stands: Stands) {
        self.change(|accounts| {
            let ai = accounts.ais.iter_mut().find(|ai| ai.id == id);
            ai.unwrap_or_else(|| panic!("there is no {id}")).stands = stands;
        });
    }

    /// A subscription and a key are connected, and the subscription translates.
    pub fn connect(&mut self) {
        self.stand("chatgpt", Stands::Connected);
        self.stand("google", Stands::Connected);
        self.act(Act::Translate("chatgpt".into()));
    }

    pub fn connecting(&mut self, id: &str, step: Step) {
        let id = SharedString::from(id.to_owned());
        self.change(|accounts| accounts.connecting = Some(Connecting { id, step }));
    }

    /// Signing in with a code has come to nothing.
    pub fn code_failed(why: Why) -> Step {
        let details = match why {
            Why::TooLate => {
                "signin-timed-out: ChatGPT (Codex) 로그인 시간이 지났어요. 다시 시도해 주세요."
            }
            Why::Denied => {
                "signin-denied: ChatGPT (Codex) 로그인을 완료하지 않았어요. 다시 로그인할 수 있어요."
            }
            Why::Other => {
                "signin-network: ChatGPT에 연결하지 못했어요. 인터넷 연결을 확인하고 다시 시도해 주세요."
            }
        };
        Step::Failed(Failed {
            why,
            with_code: true,
            details: details.into(),
        })
    }

    pub fn chatgpt_code() -> Step {
        Step::Code(Some(CODE.into()))
    }

    pub fn code() -> SignIn {
        SignIn::Code {
            code: CODE.into(),
            address: "https://www.microsoft.com/link".into(),
        }
    }

    pub fn refusal() -> SignIn {
        SignIn::Refused {
            why: Refusal::Minor,
            details: "XSTS 2148916238".into(),
        }
    }
}

/// None is the official launcher.
fn use_player(accounts: &mut Accounts, id: Option<SharedString>) {
    accounts.officially = id.is_none();
    for player in &mut accounts.players {
        player.in_use = Some(&player.id) == id.as_ref();
    }
}

impl Source for Sample {
    fn accounts(&self) -> Arc<Accounts> {
        self.0.clone()
    }

    fn act(&mut self, act: Act) -> Option<SharedString> {
        self.change(|accounts| match act {
            Act::SignIn(_) | Act::SignInWithCode => accounts.sign_in = Self::code(),
            Act::CancelSignIn => accounts.sign_in = SignIn::None,
            Act::Use(id) => use_player(accounts, Some(id)),
            Act::PlayOfficially => use_player(accounts, None),
            Act::SignOut(id) => {
                accounts.players.retain(|player| player.id != id);
                let mut players = accounts.players.iter();
                let next = players.find(|player| player.signed_out.is_none());
                let next = next.map(|player| player.id.clone());
                use_player(accounts, next);
            }
            Act::ConnectMoru => accounts.joins_moru = true,
            Act::CancelMoru => accounts.joins_moru = false,
            Act::LeaveMoru => accounts.moru = None,
            Act::Connect(id) => {
                accounts.connecting = Some(Connecting {
                    id,
                    step: Step::Browser,
                })
            }
            Act::ConnectWithCode => {
                if let Some(connecting) = &mut accounts.connecting {
                    connecting.step = Self::chatgpt_code();
                }
            }
            Act::ConnectInBrowser => {
                if let Some(connecting) = &mut accounts.connecting {
                    connecting.step = Step::Browser;
                }
            }
            Act::GiveKey(id, _) | Act::Translate(id) => {
                accounts.connecting = None;
                for ai in &mut accounts.ais {
                    ai.in_use = ai.id == id;
                    if ai.in_use {
                        ai.stands = Stands::Connected;
                    }
                }
            }
            Act::GiveRoleKey(id, _) => {
                accounts.connecting = None;
                if let Some(ai) = accounts.ais.iter_mut().find(|ai| ai.id == id) {
                    ai.stands = Stands::Connected;
                }
            }
            Act::OpenedRole(_) => accounts.reconnect = None,
            Act::CancelConnecting => accounts.connecting = None,
            Act::Disconnect(id) => {
                if let Some(ai) = accounts.ais.iter_mut().find(|ai| ai.id == id) {
                    ai.stands = match ai.kind {
                        AiKind::Local => Stands::Ready,
                        _ => Stands::Away,
                    };
                    ai.in_use = false;
                }
                // Whatever is still connected goes on, a subscription before a key.
                let connected = |ai: &&mut Ai| ai.stands == Stands::Connected;
                let is_used = accounts.ais.iter().any(|ai| ai.in_use);
                let next = accounts.ais.iter_mut().filter(connected);
                let next = next.min_by_key(|ai| ai.kind != AiKind::Plan);
                if let Some(ai) = next.filter(|_| !is_used) {
                    ai.in_use = true;
                }
            }
            Act::LookAgain => accounts.offline = false,
            Act::OpenLink
            | Act::OpenFamily
            | Act::OpenPage
            | Act::OpenCodeSetting
            | Act::MakeKey(_) => {}
        });
        None
    }
}
