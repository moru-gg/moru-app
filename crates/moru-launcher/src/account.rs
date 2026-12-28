//! Who plays. A start needs a name, an id and a token.

use std::fmt;
use std::pin::Pin;

use crate::CancellationToken;

/// Someone who owns the game, for one start.
#[derive(Clone)]
pub struct Player {
    pub name: String,
    /// Without dashes.
    pub uuid: String,
    pub token: String,
    /// The Xbox user, and the app that signed him in: the game reports
    /// both home since 1.18.
    pub xuid: String,
    pub client_id: String,
}

/// The token never gets into a log.
impl fmt::Debug for Player {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Player")
            .field("name", &self.name)
            .field("uuid", &self.uuid)
            .finish_non_exhaustive()
    }
}

/// Why there is no player.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountError {
    /// Nobody has signed in yet, or this account is gone.
    NoAccount,
    /// The sign-in is no longer good.
    SignInAgain,
    /// Mojang knows of no Minecraft that was bought with it or comes with its
    /// Game Pass. The official launcher may know better, and starts the pack.
    NotOwned,
    /// It owns the game and has no name in it yet. The official launcher asks
    /// for one.
    NoName,
    /// Mojang does not let moru sign people in yet. The official launcher
    /// starts the same pack.
    NotYet,
    /// Microsoft, Xbox or Mojang will not have the account, and the number
    /// they gave for it.
    Refused {
        why: Refusal,
        code: String,
    },
    /// Too many tries; one in a few minutes may do.
    TooOften,
    /// Nobody came back from the browser, or the code ran out.
    TooLate,
    /// The sign-in could not be kept: the system has no keychain, or will not
    /// open it.
    Unkept {
        reason: String,
    },
    Offline,
    Cancelled,
}

/// What stands between an account and the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Banned from Xbox.
    Banned,
    /// Banned from Minecraft.
    Suspended,
    /// A parent does not allow playing online.
    Guardian,
    /// It has no Xbox profile yet.
    NoXbox,
    /// Xbox has terms it has not agreed to.
    Terms,
    /// There is no Xbox where it is from.
    Country,
    /// Its owner has to prove his age.
    Age,
    /// A child's that is in no family. The official launcher takes it.
    Child,
    /// Nothing moru knows of. A wrong clock is one thing that does it.
    Other,
}

pub type Later<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Knows the accounts and has a good token for each when it is needed.
pub trait Accounts: Send + Sync {
    /// The player of `account`, or without one of the account used last.
    fn player<'a>(
        &'a self,
        account: Option<&'a str>,
        cancel: &'a CancellationToken,
    ) -> Later<'a, Result<Player, AccountError>>;
}

#[cfg(any(test, feature = "test-player"))]
impl Player {
    /// Somebody who has not signed in and gets into no server: for tests that
    /// start the game, on a computer without an account.
    pub fn for_tests(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            uuid: "0".repeat(32),
            token: "0".to_owned(),
            xuid: String::new(),
            client_id: String::new(),
        }
    }
}
