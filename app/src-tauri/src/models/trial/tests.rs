use std::path::PathBuf;
use std::sync::Arc;

use serde_json::json;
use url::Url;

use super::*;
use crate::models::transport;
use crate::signin::fake::{Fake, Reply};
use crate::{Environment, FolderPurpose, Shell, ToolPickKind};

struct NoShell;

impl Shell for NoShell {
    fn pick_folder(&self, _: FolderPurpose, _: &str) -> Result<Option<PathBuf>, String> {
        Ok(None)
    }
    fn pick_tool_path(&self, _: ToolPickKind, _: &str) -> Result<Option<PathBuf>, String> {
        Ok(None)
    }
    fn confirm(&self, _: &str, _: &str) -> Result<bool, String> {
        Ok(false)
    }
    fn open_browser(&self, _: &Url) -> Result<(), String> {
        Ok(())
    }
}

#[tokio::test]
async fn a_company_says_whether_it_takes_a_key() {
    let server = Fake::start(|request| {
        let status = request.path.trim_start_matches('/').parse().unwrap();
        Reply::json(status, json!({}))
    })
    .await;
    let http = transport().unwrap();
    let asked = async |provider: &str, status: u16| {
        let list = http.get(format!("{}/{status}", server.origin));
        match taken(provider, list).await {
            Ok(()) => "taken",
            Err(error) if error.starts_with("key-refused: ") => "refused",
            Err(error) if error.starts_with("provider-silent: ") => "silent",
            Err(error) => panic!("{error}"),
        }
    };
    assert_eq!(asked("google", 200).await, "taken");
    assert_eq!(asked("google", 400).await, "refused");
    assert_eq!(asked("deepseek", 401).await, "refused");
    assert_eq!(asked("anthropic", 403).await, "refused");
    // A key that may only write still translates, and so does one that has asked too often.
    assert_eq!(asked("openai", 403).await, "taken");
    assert_eq!(asked("openrouter", 429).await, "taken");
    assert_eq!(asked("openai", 503).await, "silent");
}

#[tokio::test]
async fn nobody_is_asked_about_what_is_no_key() {
    let dir = tempfile::tempdir().unwrap();
    let refused = workbench(dir.path())
        .connect_key("openai".into(), "한글".into())
        .await;
    assert!(refused.unwrap_err().starts_with("key-refused: "));
}

#[tokio::test]
async fn a_server_takes_over_once_it_has_the_model() {
    let server =
        Fake::start(|_| Reply::json(200, json!({"data": [{"id": "a"}, {"id": "b"}]}))).await;
    let dir = tempfile::tempdir().unwrap();
    let wb = workbench(dir.path());
    let address = format!("{}/v1/", server.origin);
    let missed = wb
        .connect_server(address.clone(), String::new(), "c".into())
        .await;
    assert!(missed.unwrap_err().starts_with("model-unknown: "));
    assert_eq!(wb.settings().custom_server, "");
    let used = wb
        .connect_server(address, String::new(), " b ".into())
        .await
        .unwrap();
    assert_eq!(used.custom_server, format!("{}/v1", server.origin));
    assert_eq!(used.translate_model, "custom/b");
    assert_eq!(used.ai, CUSTOM);
    let none = wb.use_no_ai().await.unwrap();
    assert_eq!((&*none.ai, &*none.translate_model), ("", ""));
}

#[tokio::test]
async fn reconnecting_a_roles_server_keeps_the_translator_and_every_role_choice() {
    let server = Fake::start(|_| Reply::json(200, json!({"data": [{"id": "reader"}]}))).await;
    let dir = tempfile::tempdir().unwrap();
    let wb = workbench(dir.path());
    wb.change_settings(|settings| {
        settings.ai = "openai-codex".into();
        settings.translate_model = "ollama/translator".into();
        settings.terms_model = "custom/reader".into();
        settings.pictures_model = "ollama/pictures".into();
        settings
            .role_efforts
            .insert(moru_translate::budget::Role::Terms, None);
    })
    .unwrap();
    let before = wb.settings();
    wb.reconnect_server(
        format!("{}/v1", server.origin),
        String::new(),
        "reader".into(),
    )
    .await
    .unwrap();
    let saved = wb.settings();
    assert_eq!(saved.ai, before.ai);
    assert_eq!(saved.translate_model, before.translate_model);
    assert_eq!(saved.terms_model, before.terms_model);
    assert_eq!(saved.pictures_model, before.pictures_model);
    assert_eq!(saved.role_efforts, before.role_efforts);
    assert_eq!(saved.custom_server, format!("{}/v1", server.origin));
}

fn workbench(root: &std::path::Path) -> Workbench {
    Workbench::new(
        root.join("data"),
        Environment::Portable {
            fixture: root.to_path_buf(),
            model_origin: None,
            web_origin: None,
        },
        Arc::new(NoShell),
    )
    .unwrap()
}
