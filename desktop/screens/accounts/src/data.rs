//! What the screen wants to know, and what can be asked for on it.

use std::sync::Arc;

use gpui::SharedString;
use serde::Deserialize;

pub trait Source: 'static {
    fn accounts(&self) -> Arc<Accounts>;

    /// Does it, or begins to; the words are for the person.
    fn act(&mut self, act: Act) -> Option<SharedString>;
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Accounts {
    /// Who can play.
    pub players: Vec<Player>,
    /// The official launcher starts the game. It does as long as nobody can play here, too.
    pub officially: bool,
    #[serde(skip)]
    pub sign_in: SignIn,
    /// How often somebody got through that since the program began.
    #[serde(skip)]
    pub signed_in: usize,
    /// How often he didn't while a pack waited that nobody could play. Its page says why, and has another way.
    #[serde(skip)]
    pub turned_back: usize,
    /// Who shares translations.
    pub moru: Option<Member>,
    /// The page that connects moru.gg is open in the browser.
    #[serde(skip)]
    pub joins_moru: bool,
    /// What can translate, connected or not, in the order it is offered in.
    pub ais: Vec<Ai>,
    /// Nobody knows yet how they stand.
    #[serde(skip)]
    pub looking: bool,
    /// The one of them that is being connected.
    #[serde(skip)]
    pub connecting: Option<Connecting>,
    /// There is no network, so nobody can say whether they still take what they were given.
    #[serde(skip)]
    pub offline: bool,
    /// Whether what most people never need is unfolded in the settings.
    #[serde(skip)]
    pub for_experts: bool,
    #[serde(skip)]
    pub reconnect: Option<Reconnect>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Reconnect {
    pub model: SharedString,
    pub name: SharedString,
    pub address: Option<SharedString>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Player {
    pub id: SharedString,
    pub name: SharedString,
    /// The picture of its face. None as long as it isn't here.
    pub head: Option<SharedString>,
    /// Whether packs start with it that have none of their own.
    pub in_use: bool,
    /// Why Microsoft wants it to sign in again. It can be played without a network as long as it is signed in.
    #[serde(default)]
    pub signed_out: Option<SharedString>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum SignIn {
    #[default]
    None,
    /// The page it happens on is open in the browser, which comes back by itself.
    Browser,
    /// Waits until this code has been entered in a browser.
    Code {
        code: SharedString,
        /// The page it is entered at.
        address: SharedString,
    },
    /// Somebody is through, and it is looked whether the game is his.
    Checking,
    Refused {
        why: Refusal,
        details: SharedString,
    },
}

/// Why an account can't play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// It is a child's, and nobody in its family has allowed it.
    Minor,
    /// Minecraft was never bought with it.
    NoGame,
    /// It has the game, and no name in it yet.
    NoName,
    /// Its owner has to prove his age.
    Age,
    /// A parent doesn't let it play with others.
    Guardian,
    NoXbox,
    /// Xbox has terms it hasn't agreed to.
    Terms,
    /// There is no Xbox where it is from.
    Country,
    /// Banned from Xbox.
    Banned,
    /// Banned from Minecraft.
    Suspended,
    TooOften,
    TooLate,
    /// The system has no place for secrets, or doesn't open it.
    Unkept,
    Offline,
    Broken,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Member {
    pub handle: SharedString,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ai {
    pub id: SharedString,
    /// What people call it: 「ChatGPT」, 「Google Gemini」.
    pub name: SharedString,
    /// Who runs it, and is paid for it.
    pub maker: SharedString,
    pub kind: AiKind,
    /// The model it translates with, as far as that is known.
    #[serde(default)]
    pub model: Option<SharedString>,
    #[serde(default)]
    pub stands: Stands,
    /// New translations are made with it.
    #[serde(default)]
    pub in_use: bool,
    /// Whether one can sign in to it with a code too, for a browser that doesn't come back here.
    #[serde(default)]
    pub takes_code: bool,
    #[serde(default)]
    pub key_page: Option<SharedString>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AiKind {
    /// Somebody pays for it by the month anyway, and signs in.
    Plan,
    /// It takes a key, and is paid by what is used.
    Key,
    /// A server of one's own choice, by its address. Nobody here knows what it costs.
    Server,
    /// It runs on this computer.
    Local,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Stands {
    /// Nobody has connected it.
    #[default]
    Away,
    /// It could translate right away, but nobody has said that it should: somebody is signed in to it on this computer, or
    /// it runs here.
    Ready,
    Connected,
    /// It was connected, and wants somebody to sign in again.
    SignedOut,
    /// It was connected, and doesn't answer now.
    Silent,
}

impl Ai {
    /// Whether somebody has connected it, however it stands now.
    pub fn is_connected(&self) -> bool {
        !matches!(self.stands, Stands::Away | Stands::Ready)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Connecting {
    pub id: SharedString,
    pub step: Step,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// Its page is open in the browser.
    Browser,
    /// Its page wants a code, in whatever browser. None while that is on its way.
    Code(Option<SharedString>),
    /// It is asked whether it translates.
    Checking,
    /// It doesn't know the key.
    Refused,
    /// This computer doesn't keep the key: what it keeps such things in is locked, or it has none.
    Unkept,
    Failed(Failed),
}

/// How connecting it came to nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct Failed {
    pub why: Why,
    /// Somebody was to sign in with a code.
    pub with_code: bool,
    /// The raw reason.
    pub details: SharedString,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Nobody has finished signing in for as long as that can wait.
    TooLate,
    /// Its page has turned it down.
    Denied,
    Other,
}

/// What connects an AI that nobody signs in to.
#[derive(Clone, Debug, PartialEq)]
pub struct Given {
    pub key: SharedString,
    /// For a server of one's own choice: its address, and which of its models translates.
    pub server: Option<(SharedString, SharedString)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// With Microsoft; for one that was signed out by its id.
    SignIn(Option<SharedString>),
    /// Goes on with a code, for a browser that isn't on this computer.
    SignInWithCode,
    CancelSignIn,
    /// The page where the code is entered.
    OpenLink,
    /// The page where a family allows its children to play.
    OpenFamily,
    Use(SharedString),
    SignOut(SharedString),
    /// From now on the official launcher starts the packs.
    PlayOfficially,
    ConnectMoru,
    CancelMoru,
    LeaveMoru,
    /// Signs in to it in the browser.
    Connect(SharedString),
    /// Goes on with a code, for a browser that doesn't come back, or with another one.
    ConnectWithCode,
    /// Goes on without one after all.
    ConnectInBrowser,
    /// Where an account is told to take such codes.
    OpenCodeSetting,
    /// The page one signs in on, once more.
    OpenPage,
    /// The page its keys are made on.
    MakeKey(SharedString),
    GiveKey(SharedString, Given),
    GiveRoleKey(SharedString, Given),
    OpenedRole(SharedString),
    CancelConnecting,
    /// New translations are made with it.
    Translate(SharedString),
    Disconnect(SharedString),
    /// Whether there is a network by now, and what the AIs say.
    LookAgain,
}
