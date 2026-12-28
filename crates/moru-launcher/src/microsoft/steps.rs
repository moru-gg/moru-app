//! The way from a person's yes at Microsoft to a token for the game: through
//! Xbox, which knows him by another name, to Mojang, which knows what he owns.

use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use moru_login::device::{Pacing, PollOutcome, poll_device_code};
use moru_login::pkce::hex_state;
use reqwest::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE};
use reqwest::{Client, RequestBuilder};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Account, SignIn};
use crate::account::{AccountError, Refusal};
use crate::time;

/// What Microsoft knows moru by. Everybody may know it.
pub(super) const CLIENT: &str = "8c0c2297-508e-4b9b-a116-133fbd369342";
const SCOPE: &str = "XboxLive.signin offline_access";
/// As the shop calls the game, bought or in a Game Pass.
const GAME: [&str; 4] = [
    "product_minecraft",
    "game_minecraft",
    "product_game_pass_pc",
    "product_game_pass_ultimate",
];
const PATIENCE: Duration = Duration::from_secs(30);

pub(super) struct Addresses {
    pub(super) microsoft: String,
    pub(super) xbox: String,
    pub(super) xsts: String,
    pub(super) minecraft: String,
}

impl Default for Addresses {
    fn default() -> Self {
        Self {
            microsoft: "https://login.microsoftonline.com/consumers/oauth2/v2.0".to_owned(),
            xbox: "https://user.auth.xboxlive.com/user/authenticate".to_owned(),
            xsts: "https://xsts.auth.xboxlive.com/xsts/authorize".to_owned(),
            minecraft: "https://api.minecraftservices.com".to_owned(),
        }
    }
}

/// What Microsoft gives for a person's yes.
pub(super) struct Tokens {
    access: String,
    /// For the next time, without him.
    pub(super) refresh: String,
}

/// What the keychain has of an account.
#[derive(Clone, Deserialize, Serialize)]
pub(super) struct Kept {
    pub(super) refresh: String,
    /// The game's. None after Mojang said that the account does not own it.
    pub(super) token: String,
    /// When that runs out, in milliseconds.
    pub(super) until: u64,
    pub(super) xuid: String,
}

struct Answer {
    status: u16,
    body: Value,
}

impl Answer {
    fn text(&self, name: &str) -> Option<&str> {
        self.body[name].as_str().filter(|text| !text.is_empty())
    }

    fn refused(&self) -> AccountError {
        let said = self.text("error").or_else(|| self.text("errorMessage"));
        AccountError::Refused {
            why: Refusal::Other,
            code: said.map_or_else(|| self.status.to_string(), str::to_owned),
        }
    }

    fn tokens(&self) -> Result<Tokens, AccountError> {
        if let Some(access) = self.text("access_token") {
            return Ok(Tokens {
                access: access.to_owned(),
                refresh: self.text("refresh_token").unwrap_or_default().to_owned(),
            });
        }
        Err(match self.text("error") {
            Some("invalid_grant" | "interaction_required") => AccountError::SignInAgain,
            _ => self.refused(),
        })
    }
}

/// Somebody, as Xbox calls him.
struct User {
    token: String,
    hash: String,
}

pub(super) struct Web {
    at: Addresses,
    http: Client,
    pub(super) pacing: Pacing,
}

impl Web {
    pub(super) fn new(at: Addresses, http: Client) -> Self {
        Self {
            at,
            http,
            pacing: Pacing::default(),
        }
    }

    /// Where the person says yes, for a browser that goes `back` then.
    pub(super) fn page(&self, back: &str, state: &str, challenge: &str) -> String {
        let query = form_urlencoded::Serializer::new(String::new())
            .extend_pairs([
                ("client_id", CLIENT),
                ("response_type", "code"),
                ("redirect_uri", back),
                ("scope", SCOPE),
                ("state", state),
                ("code_challenge", challenge),
                ("code_challenge_method", "S256"),
                // The browser may be signed in with somebody else's.
                ("prompt", "select_account"),
            ])
            .finish();
        format!("{}/authorize?{query}", self.at.microsoft)
    }

    pub(super) async fn tokens(&self, fields: &[(&str, &str)]) -> Result<Tokens, AccountError> {
        self.form("token", fields).await?.tokens()
    }

    /// What was good the last time, for new ones.
    pub(super) async fn again(&self, refresh: &str) -> Result<Tokens, AccountError> {
        let fields = [("grant_type", "refresh_token"), ("refresh_token", refresh)];
        let mut tokens = self.tokens(&fields).await?;
        if tokens.refresh.is_empty() {
            refresh.clone_into(&mut tokens.refresh);
        }
        Ok(tokens)
    }

    pub(super) async fn through_code(
        &self,
        show: &(dyn Fn(SignIn) -> bool + Send + Sync),
    ) -> Result<Tokens, AccountError> {
        let answer = self.form("devicecode", &[]).await?;
        let asked = (answer.text("user_code"), answer.text("verification_uri"));
        let (Some(code), Some(address)) = asked else {
            return Err(answer.refused());
        };
        let good_for = answer.body["expires_in"].as_u64().unwrap_or(900);
        show(SignIn::Code {
            code: code.to_owned(),
            address: address.to_owned(),
            good_for: Duration::from_secs(good_for),
        });
        let device = answer.text("device_code").unwrap_or_default();
        let poll = || async move {
            let fields = [
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ("device_code", device),
            ];
            let answer = match self.form("token", &fields).await {
                Ok(answer) => answer,
                Err(AccountError::TooOften) => return PollOutcome::SlowDown { retry_after: None },
                // The person may still be typing: a connection that breaks
                // ends nothing.
                Err(_) => return PollOutcome::Pending,
            };
            match answer.text("error") {
                Some("authorization_pending") => PollOutcome::Pending,
                Some("slow_down") => PollOutcome::SlowDown { retry_after: None },
                Some("expired_token") => PollOutcome::Failed(AccountError::TooLate),
                Some("authorization_declined" | "access_denied") => {
                    PollOutcome::Failed(AccountError::Cancelled)
                }
                _ => match answer.tokens() {
                    Ok(tokens) => PollOutcome::Complete(tokens),
                    Err(error) => PollOutcome::Failed(error),
                },
            }
        };
        let every = answer.body["interval"].as_f64();
        poll_device_code(self.pacing, every, Some(good_for as f64), poll).await
    }

    /// Everything after Microsoft, up to who he is in the game.
    pub(super) async fn game(&self, tokens: Tokens) -> Result<(Account, Kept), AccountError> {
        let user = json!({
            "Properties": {
                "AuthMethod": "RPS",
                "SiteName": "user.auth.xboxlive.com",
                "RpsTicket": format!("d={}", tokens.access),
            },
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT",
        });
        let user = self.xbox(&self.at.xbox, &user).await?;
        let user = json!({
            "Properties": {"SandboxId": "RETAIL", "UserTokens": [user.token]},
            "RelyingParty": "rp://api.minecraftservices.com/",
            "TokenType": "JWT",
        });
        let user = self.xbox(&self.at.xsts, &user).await?;
        let body = json!({"identityToken": format!("XBL3.0 x={};{}", user.hash, user.token)});
        let address = format!("{}/authentication/login_with_xbox", self.at.minecraft);
        let answer = self.json(&address, &body).await?;
        let Some(token) = answer.text("access_token") else {
            return Err(match answer.status {
                403 if answer.text("error") == Some("ACCOUNT_SUSPENDED") => AccountError::Refused {
                    why: Refusal::Suspended,
                    code: "ACCOUNT_SUSPENDED".to_owned(),
                },
                403 => AccountError::NotYet,
                // Whoever asks too often gets an answer with nothing in it.
                200 => AccountError::TooOften,
                _ => answer.refused(),
            });
        };
        let lasts = answer.body["expires_in"].as_u64().unwrap_or(0);
        let kept = Kept {
            refresh: tokens.refresh,
            until: time::now() + lasts * 1000,
            xuid: xuid(token),
            token: token.to_owned(),
        };
        Ok((self.owner(token).await?, kept))
    }

    /// Whoever `token` is, if the game is his. A name in the game says
    /// nothing about that: it stays when a Game Pass has run out.
    async fn owner(&self, token: &str) -> Result<Account, AccountError> {
        // `entitlements/mcstore` leaves out what comes with a Game Pass.
        let license = format!("entitlements/license?requestId={}", hex_state());
        let (owned, profile) = futures_util::future::join(
            self.mojang(&license, token),
            self.mojang("minecraft/profile", token),
        )
        .await;
        let (owned, profile) = (owned?, profile?);
        if owned.status != 200 {
            return Err(owned.refused());
        }
        let items = owned.body["items"].as_array();
        let mut items = items.into_iter().flatten();
        let is_game = |item: &Value| {
            item["name"]
                .as_str()
                .is_some_and(|name| GAME.contains(&name))
        };
        if !items.any(is_game) {
            return Err(AccountError::NotOwned);
        }
        if let (Some(uuid), Some(name)) = (profile.text("id"), profile.text("name")) {
            let skins = profile.body["skins"].as_array();
            let mut skins = skins.into_iter().flatten();
            let skin = skins.find(|skin| skin["state"] == "ACTIVE");
            let skin = skin.and_then(|skin| skin["url"].as_str());
            return Ok(Account {
                uuid: uuid.to_owned(),
                name: name.to_owned(),
                skin: skin.map(|url| url.replacen("http://", "https://", 1)),
                sign_in_again: false,
            });
        }
        Err(match profile.status {
            404 => AccountError::NoName,
            _ => profile.refused(),
        })
    }

    async fn xbox(&self, address: &str, body: &Value) -> Result<User, AccountError> {
        let answer = self.json(address, body).await?;
        let hash = answer.body["DisplayClaims"]["xui"][0]["uhs"].as_str();
        if let (Some(token), Some(hash)) = (answer.text("Token"), hash) {
            return Ok(User {
                token: token.to_owned(),
                hash: hash.to_owned(),
            });
        }
        let number = answer.body["XErr"].as_u64();
        Err(AccountError::Refused {
            why: match number {
                Some(2_148_916_227) => Refusal::Banned,
                Some(2_148_916_229) => Refusal::Guardian,
                Some(2_148_916_233) => Refusal::NoXbox,
                Some(2_148_916_234) => Refusal::Terms,
                Some(2_148_916_235) => Refusal::Country,
                Some(2_148_916_236 | 2_148_916_237) => Refusal::Age,
                Some(2_148_916_238) => Refusal::Child,
                _ => Refusal::Other,
            },
            code: number.unwrap_or(answer.status.into()).to_string(),
        })
    }

    async fn form(&self, name: &str, fields: &[(&str, &str)]) -> Result<Answer, AccountError> {
        let body = form_urlencoded::Serializer::new(String::new())
            .extend_pairs([("client_id", CLIENT), ("scope", SCOPE)])
            .extend_pairs(fields)
            .finish();
        let request = self.http.post(format!("{}/{name}", self.at.microsoft));
        let kind = "application/x-www-form-urlencoded";
        ask(request.header(CONTENT_TYPE, kind).body(body)).await
    }

    async fn json(&self, address: &str, body: &Value) -> Result<Answer, AccountError> {
        let request = self.http.post(address);
        let request = request.header(CONTENT_TYPE, "application/json");
        ask(request.body(body.to_string())).await
    }

    async fn mojang(&self, path: &str, token: &str) -> Result<Answer, AccountError> {
        let request = self.http.get(format!("{}/{path}", self.at.minecraft));
        ask(request.header(AUTHORIZATION, format!("Bearer {token}"))).await
    }
}

async fn ask(request: RequestBuilder) -> Result<Answer, AccountError> {
    let request = request.header(ACCEPT, "application/json").timeout(PATIENCE);
    let response = request.send().await.map_err(|_| AccountError::Offline)?;
    let status = response.status().as_u16();
    let body = response.bytes().await.map_err(|_| AccountError::Offline)?;
    match status {
        429 => Err(AccountError::TooOften),
        // A site that is down is as good as none.
        500..=599 => Err(AccountError::Offline),
        _ => Ok(Answer {
            status,
            body: serde_json::from_slice(&body).unwrap_or_default(),
        }),
    }
}

/// Whom Xbox knows as the one the token is for. It says so itself.
fn xuid(token: &str) -> String {
    let claims = token.split('.').nth(1);
    let claims = claims.and_then(|claims| URL_SAFE_NO_PAD.decode(claims).ok());
    let claims = claims.and_then(|claims| serde_json::from_slice::<Value>(&claims).ok());
    let xuid = claims.as_ref().and_then(|claims| claims["xuid"].as_str());
    xuid.unwrap_or_default().to_owned()
}

impl From<moru_login::Error> for AccountError {
    fn from(error: moru_login::Error) -> Self {
        match error {
            moru_login::Error::Denied(_) => Self::Cancelled,
            moru_login::Error::Timeout(_) => Self::TooLate,
            other => Self::Refused {
                why: Refusal::Other,
                code: other.to_string(),
            },
        }
    }
}
