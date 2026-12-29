//! The person's Microsoft accounts: signing in to them, and a good token for
//! every start. Tokens lie in the system's keychain and nowhere else; the file
//! beside the packs has names in it.

mod steps;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use moru_login::callback::CallbackServer;
use moru_login::pkce::{Pkce, hex_state};
use moru_login::secret::SecretBackend;
use serde::{Deserialize, Serialize};

use crate::account::{AccountError, Accounts, Later, Player};
use crate::download::worker;
use crate::{CancellationToken, Launcher, files, time};
use steps::{CLIENT, Kept, Tokens, Web};

/// In the folder that moru is told of, wherever the packs are.
pub(crate) const ACCOUNTS: &str = "accounts.json";
/// How long the browser is waited for.
const PATIENCE: Duration = Duration::from_secs(10 * 60);
/// A large pack takes a while until it shows its token to anybody.
const MARGIN: u64 = 15 * 60 * 1000;

/// One that owned the game when moru last asked.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Account {
    /// Without dashes.
    pub uuid: String,
    pub name: String,
    /// Where the picture of its skin is.
    pub skin: Option<String>,
    /// Microsoft wants to see the person again before the next start.
    #[serde(default)]
    pub sign_in_again: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// In the browser, which comes back by itself. Where that cannot be it
    /// goes on with a code.
    Browser,
    /// With a code to enter on any device.
    Code,
}

/// What there is to do while somebody signs in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SignIn {
    /// Open this in the browser.
    Open(String),
    /// Show this code, and the address to enter it at.
    Code {
        code: String,
        address: String,
        good_for: Duration,
    },
    /// The person is through. moru asks whether the game is his.
    Checking,
}

/// All accounts of this computer, for as long as moru runs.
pub struct Microsoft {
    web: Web,
    secrets: Arc<dyn SecretBackend>,
    file: PathBuf,
    /// Who was picked last is first, and plays when nobody is named.
    all: Mutex<Vec<Account>>,
    /// Two starts at once need one new token between them.
    turn: tokio::sync::Mutex<()>,
    patience: Duration,
}

impl Launcher {
    /// The accounts people signed in with here. One of these is enough.
    pub fn microsoft(&self) -> Microsoft {
        let inner = &self.0;
        let file = inner.first.join(ACCOUNTS);
        Microsoft {
            web: Web::new(inner.sites.sign_in.clone(), inner.downloads.clone()),
            secrets: inner.secrets.clone(),
            // Without it everybody signs in once more.
            all: Mutex::new(files::read_json(&file).unwrap_or_default()),
            file,
            turn: tokio::sync::Mutex::new(()),
            patience: PATIENCE,
        }
    }
}

/// The name of an account in the keychain.
fn entry(uuid: &str) -> String {
    format!("minecraft:{uuid}")
}

/// Signs everybody out who plays from `root`, and opens nothing else: for
/// whoever takes moru off this computer. Nobody would find the tokens later.
pub fn sign_out_all(root: &Path, secrets: &dyn SecretBackend) -> Result<(), AccountError> {
    let file = root.join(ACCOUNTS);
    let mut all: Vec<Account> = files::read_json(&file).unwrap_or_default();
    if all.is_empty() {
        return Ok(());
    }
    let mut stays = None;
    all.retain(|account| match secrets.delete(&entry(&account.uuid)) {
        Ok(()) => false,
        Err(reason) => {
            stays = Some(reason);
            true
        }
    });
    let written = files::write_json(&file, &all).map_err(|error| error.to_string());
    match stays.map_or(written, Err) {
        Ok(()) => Ok(()),
        Err(reason) => Err(AccountError::Unkept { reason }),
    }
}

impl Microsoft {
    /// Who plays when nobody is named is first.
    pub fn accounts(&self) -> Vec<Account> {
        self.all().clone()
    }

    /// Has `uuid` play when nobody is named.
    pub async fn prefer(&self, uuid: &str) -> Result<(), AccountError> {
        self.change(|all| {
            if let Some(at) = all.iter().position(|account| account.uuid == uuid) {
                all[..=at].rotate_right(1);
            }
        })
        .await
    }

    /// Signs somebody in, and keeps him if he owns the game. `show` answers
    /// whether it could: without a browser this goes on with a code.
    pub async fn sign_in(
        &self,
        way: Way,
        show: &(dyn Fn(SignIn) -> bool + Send + Sync),
        cancel: &CancellationToken,
    ) -> Result<Account, AccountError> {
        let work = async {
            // Better to know now than when the person is back.
            self.secret(|secrets| secrets.get(&entry(""))).await?;
            let through = match way {
                Way::Browser => self.through_browser(show).await?,
                Way::Code => None,
            };
            let tokens = match through {
                Some(tokens) => tokens,
                None => self.web.through_code(show).await?,
            };
            show(SignIn::Checking);
            self.web.game(tokens).await
        };
        let (account, kept) = unless(cancel, work).await?;
        let _turn = self.turn.lock().await;
        let is_known = self.all().iter().any(|other| other.uuid == account.uuid);
        let kept = async {
            self.keep(&account.uuid, kept).await?;
            let list = |all: &mut Vec<Account>| {
                all.retain(|other| other.uuid != account.uuid);
                all.insert(0, account.clone());
            };
            self.change(list).await
        };
        if let Err(error) = kept.await {
            if !is_known {
                // Nobody would know of the token.
                let _ = self.forget(&account.uuid).await;
            }
            return Err(error);
        }
        Ok(account)
    }

    /// Takes the account and its token off this computer.
    pub async fn sign_out(&self, uuid: &str) -> Result<(), AccountError> {
        let _turn = self.turn.lock().await;
        self.forget(uuid).await?;
        self.change(|all| all.retain(|account| account.uuid != uuid))
            .await
    }

    /// None when no browser can come back here.
    async fn through_browser(
        &self,
        show: &(dyn Fn(SignIn) -> bool + Send + Sync),
    ) -> Result<Option<Tokens>, AccountError> {
        let state = hex_state();
        let Ok(mut door) = CallbackServer::bind("localhost", 0, "/", &state, true).await else {
            return Ok(None);
        };
        let pair = Pkce::generate();
        let back = format!("http://localhost:{}", door.port());
        if !show(SignIn::Open(self.web.page(&back, &state, &pair.challenge))) {
            return Ok(None);
        }
        let came = door.wait(&state, None, self.patience).await?;
        let fields = [
            ("grant_type", "authorization_code"),
            ("code", &came.code),
            ("redirect_uri", &back),
            ("code_verifier", &pair.verifier),
        ];
        Ok(Some(self.web.tokens(&fields).await?))
    }

    async fn ready(&self, wanted: Option<&str>) -> Result<Player, AccountError> {
        let _turn = self.turn.lock().await;
        let account = {
            let all = self.all();
            let found = all.iter().find(|account| Some(&*account.uuid) == wanted);
            // A pack may still name one that has signed out since.
            found.or_else(|| all.first()).cloned()
        };
        let mut account = account.ok_or(AccountError::NoAccount)?;
        let name = entry(&account.uuid);
        let kept = self.secret(move |secrets| secrets.get(&name)).await?;
        let kept = kept.and_then(|kept| serde_json::from_str::<Kept>(&kept).ok());
        let Some(mut kept) = kept else {
            self.lost(&account.uuid).await?;
            return Err(AccountError::SignInAgain);
        };
        if kept.until < time::now() + MARGIN {
            match self.renew(&account.uuid, &mut kept).await {
                Ok(now) => account = now,
                // He owned the game when he was last asked: he plays alone.
                Err(AccountError::Offline | AccountError::TooOften) if !kept.token.is_empty() => {}
                Err(error) => {
                    if error == AccountError::SignInAgain {
                        self.lost(&account.uuid).await?;
                    }
                    return Err(error);
                }
            }
        }
        Ok(Player {
            name: account.name,
            uuid: account.uuid,
            token: kept.token,
            xuid: kept.xuid,
            client_id: CLIENT.to_owned(),
        })
    }

    /// A new token for the game, and with it the question whether the account
    /// still owns it.
    async fn renew(&self, uuid: &str, kept: &mut Kept) -> Result<Account, AccountError> {
        let tokens = self.web.again(&kept.refresh).await?;
        // The one before may be good for nothing now, whatever comes next.
        kept.refresh.clone_from(&tokens.refresh);
        self.keep(uuid, kept.clone()).await?;
        match self.web.game(tokens).await {
            Ok((account, now)) => {
                *kept = now;
                self.keep(uuid, kept.clone()).await?;
                let all = |all: &mut Vec<Account>| {
                    let mut all = all.iter_mut();
                    if let Some(old) = all.find(|old| old.uuid == account.uuid) {
                        old.clone_from(&account);
                    }
                };
                self.change(all).await?;
                Ok(account)
            }
            Err(error) => {
                if matches!(error, AccountError::NotOwned | AccountError::NoName) {
                    kept.token.clear();
                    self.keep(uuid, kept.clone()).await?;
                }
                Err(error)
            }
        }
    }

    /// A sign-in that is good for nothing any more goes, the name stays.
    async fn lost(&self, uuid: &str) -> Result<(), AccountError> {
        self.forget(uuid).await?;
        self.change(|all| {
            let mut all = all.iter_mut();
            if let Some(account) = all.find(|account| account.uuid == uuid) {
                account.sign_in_again = true;
            }
        })
        .await
    }

    async fn keep(&self, uuid: &str, kept: Kept) -> Result<(), AccountError> {
        let name = entry(uuid);
        self.secret(move |secrets| {
            let kept = serde_json::to_string(&kept).map_err(|error| error.to_string())?;
            secrets.set(&name, &kept)
        })
        .await
    }

    async fn forget(&self, uuid: &str) -> Result<(), AccountError> {
        let name = entry(uuid);
        self.secret(move |secrets| secrets.delete(&name)).await
    }

    /// The system may ask the person before it opens its keychain.
    async fn secret<T: Send + 'static>(
        &self,
        work: impl FnOnce(&dyn SecretBackend) -> Result<T, String> + Send + 'static,
    ) -> Result<T, AccountError> {
        let secrets = self.secrets.clone();
        let done = worker(move || work(&*secrets)).await;
        done.map_err(|reason| AccountError::Unkept { reason })
    }

    fn all(&self) -> MutexGuard<'_, Vec<Account>> {
        self.all.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn change(&self, how: impl FnOnce(&mut Vec<Account>)) -> Result<(), AccountError> {
        let now = {
            let mut all = self.all();
            let before = all.clone();
            how(&mut all);
            if *all == before {
                return Ok(());
            }
            all.clone()
        };
        let file = self.file.clone();
        let written = worker(move || files::write_json(&file, &now)).await;
        written.map_err(|error| AccountError::Unkept {
            reason: error.to_string(),
        })
    }
}

impl Accounts for Microsoft {
    fn player<'a>(
        &'a self,
        account: Option<&'a str>,
        cancel: &'a CancellationToken,
    ) -> Later<'a, Result<Player, AccountError>> {
        Box::pin(unless(cancel, self.ready(account)))
    }
}

async fn unless<T>(
    cancel: &CancellationToken,
    work: impl Future<Output = Result<T, AccountError>>,
) -> Result<T, AccountError> {
    tokio::select! {
        biased;
        () = cancel.cancelled() => Err(AccountError::Cancelled),
        done = work => done,
    }
}
