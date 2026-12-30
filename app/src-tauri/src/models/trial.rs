//! What is asked before a key or a server takes the place of the one that
//! works, and how one that was forgotten comes back. Only lists are asked for,
//! which cost nothing.

use std::time::Duration;

use reqwest::{Client, RequestBuilder, StatusCode};

use super::{CUSTOM, custom, custom_base, in_use, valid_key};
use crate::signin::{Cause, Problem};
use crate::{Settings, Workbench};

#[cfg(test)]
mod tests;

const PATIENCE: Duration = Duration::from_secs(15);

/// A key or a server that was forgotten, for as long as somebody may want it
/// back. It is written nowhere.
#[derive(Clone)]
pub struct Forgotten {
    provider: String,
    key: Option<String>,
    /// The address of a server of the person's own.
    server: String,
    /// The model of it that translated, empty where moru had chosen it. None
    /// if something else did.
    model: Option<String>,
}

impl Workbench {
    /// Forgets the key of `provider`, or the person's own server with its key.
    /// Whoever gave him the key may never show it again, so for a moment it can
    /// come back with [`Workbench::give_key_back`].
    pub async fn forget_key(&self, provider: String) -> Result<Forgotten, String> {
        let settings = self.settings();
        let forgotten = Forgotten {
            key: self.lookup_provider_key(&provider).await?,
            model: (in_use(&settings) == provider).then_some(settings.translate_model),
            server: settings.custom_server,
            provider,
        };
        self.put_key(&forgotten.provider, String::new(), String::new())
            .await?;
        Ok(forgotten)
    }

    /// Takes it back as it was. It worked before, so nobody is asked.
    pub async fn give_key_back(&self, forgotten: Forgotten) -> Result<Settings, String> {
        let Forgotten {
            provider,
            key,
            server,
            model,
        } = forgotten;
        self.put_key(&provider, key.unwrap_or_default(), server)
            .await?;
        match model {
            Some(model) => self.save_settings(self.settings_on(&provider, model)).await,
            None => Ok(self.settings()),
        }
    }

    async fn put_key(&self, provider: &str, key: String, server: String) -> Result<(), String> {
        match provider == CUSTOM {
            true => self.set_custom_server(server, Some(key)).await.map(drop),
            false => self.set_provider_key(provider.to_owned(), key).await,
        }
    }

    /// Saves a key of `provider` once that has taken it.
    pub async fn connect_key(&self, provider: String, key: String) -> Result<(), String> {
        let key = key.trim().to_owned();
        if !valid_key(&key) {
            return Err(refused("This is no API key."));
        }
        if let Some(list) = list_of(&self.0.model_transport, &provider, &key) {
            taken(&provider, list).await?;
        }
        self.set_provider_key(provider, key).await
    }

    /// New translations use `model` of a server of the person's own, once that
    /// has it.
    pub async fn connect_server(
        &self,
        url: String,
        key: String,
        model: String,
    ) -> Result<Settings, String> {
        self.reconnect_server(url, key, model.clone()).await?;
        self.save_settings(self.settings_on(CUSTOM, format!("{CUSTOM}/{}", model.trim())))
            .await
    }

    /// Checks and restores the server without replacing a role's model.
    pub async fn reconnect_server(
        &self,
        url: String,
        key: String,
        model: String,
    ) -> Result<(), String> {
        let base = self.reachable(custom_base(&url)?)?;
        let is_same = self.settings().custom_server == base.as_str().trim_end_matches('/');
        let (typed, saved) = (key.trim(), self.custom_key().await?);
        let (sent, saves) = match (typed.is_empty(), saved) {
            (false, _) => (Some(typed.to_owned()), Some(typed.to_owned())),
            (true, Some(saved)) if is_same => (Some(saved), None),
            // A key goes to no other server than the one it was given for.
            (true, Some(_)) => (None, Some(String::new())),
            (true, None) => (None, None),
        };
        let served = custom::served(self, &base, sent.as_deref()).await?;
        let model = model.trim();
        if !served.iter().any(|id| id == model) {
            return Err(format!(
                "model-unknown: This server has no model called {model}."
            ));
        }
        self.set_custom_server(url, saves).await.map(drop)
    }

    /// New translations have no AI until one is chosen.
    pub async fn use_no_ai(&self) -> Result<Settings, String> {
        self.save_settings(self.settings_on("", String::new()))
            .await
    }
}

fn refused(why: &str) -> String {
    format!("key-refused: {why}")
}

/// A list that only a key of `provider` gets. None where nobody knows one.
fn list_of(http: &Client, provider: &str, key: &str) -> Option<RequestBuilder> {
    Some(match provider {
        "google" => http
            .get("https://generativelanguage.googleapis.com/v1beta/models?pageSize=1")
            .header("x-goog-api-key", key),
        "anthropic" => http
            .get("https://api.anthropic.com/v1/models?limit=1")
            .header("x-api-key", key)
            .header("anthropic-version", "2023-06-01"),
        "openai" => http
            .get("https://api.openai.com/v1/models")
            .bearer_auth(key),
        // Its list of models is open to everybody.
        "openrouter" => http
            .get("https://openrouter.ai/api/v1/key")
            .bearer_auth(key),
        "deepseek" => http.get("https://api.deepseek.com/models").bearer_auth(key),
        _ => return None,
    })
}

async fn taken(provider: &str, list: RequestBuilder) -> Result<(), String> {
    let answer = list.timeout(PATIENCE).send().await.map_err(|error| {
        String::from(Problem {
            cause: Cause::Network,
            text: error.without_url().to_string().into(),
        })
    })?;
    let status = answer.status();
    if is_refusal(provider, status) {
        Err(refused(&format!("{provider} answered {status}.")))
    } else if status.is_server_error() {
        // It says nothing about the key.
        Err(format!("provider-silent: {provider} answered {status}."))
    } else {
        Ok(())
    }
}

fn is_refusal(provider: &str, status: StatusCode) -> bool {
    match status {
        StatusCode::UNAUTHORIZED => true,
        // Google calls a key it doesn't know a bad request, and one of a project without Gemini forbidden.
        StatusCode::BAD_REQUEST => provider == "google",
        // OpenAI has keys that may write and not list.
        StatusCode::FORBIDDEN => provider != "openai",
        _ => false,
    }
}
