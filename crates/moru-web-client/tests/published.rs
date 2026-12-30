//! What the site says of a translation somebody opened, against a local
//! stand-in for moru.gg.

mod support;

use moru_web_client::{
    CancellationToken, Operation, Published, PublishedBy, PublishedKind, WebClient, WebError,
};
use serde_json::{Value, json};
use support::{FIRST, Server};

async fn asked(status: &str, body: Value) -> Result<Published, WebError> {
    let site = Server::bind().await;
    let client = WebClient::new(&site.origin(), "3.0.0", None).unwrap();
    let cancel = CancellationToken::new();
    let answer = async {
        let request = site.request().await;
        assert_eq!(request.method, "GET");
        assert_eq!(request.target, format!("/api/packs/{FIRST}"));
        request.reply(status, body).await;
    };
    tokio::join!(client.published(FIRST, &cancel), answer).0
}

#[tokio::test]
async fn a_translation_says_where_its_pack_can_be_had() {
    let body = json!({
        "id": FIRST, "kind": "modpack", "url": "https://moru.gg/ko/pack/1",
        "name": "Prominence™ II: Hasturian Era", "name_ko": null, "author": "ElocinDev",
        "icon": "https://example.com/i.png", "cover": null, "game_versions": ["1.20.1"],
        "loader": "fabric", "curseforge": { "project": 466901, "file": null },
        "modrinth": { "project": "EGs3lC8D" }, "ftb": null,
        "source_lang": "en_us", "target_lang": "ko_kr", "modpack_version": "4.3.0",
        "by": "hand", "uploader": "somebody", "updated_at": "2026-12-25T00:00:00Z",
        "entries": null, "downloads": 156,
        "reviews": { "count": 3, "works": 3, "stars": 5 },
        "files": [{ "kind": "resource_pack", "size": 12, "sha256": null },
                  { "kind": "overrides", "size": null, "sha256": null }],
        "something_new": { "of": "a later site" }
    });
    let Published::Here(pack) = asked("200 OK", body).await.unwrap() else {
        panic!("it is there");
    };
    assert_eq!(
        (pack.kind, pack.by),
        (PublishedKind::Modpack, PublishedBy::Hand)
    );
    assert_eq!(pack.modrinth.unwrap().project, "EGs3lC8D");
    assert_eq!(pack.curseforge.unwrap().file, None);
    assert_eq!(pack.reviews.unwrap().works, 3);
    assert_eq!(pack.files.len(), 2);
    assert_eq!(pack.files[0].size, Some(12));
}

#[tokio::test]
async fn no_such_number_taken_down_and_an_older_site_are_three_things() {
    assert_eq!(
        asked("404 Not Found", json!({})).await,
        Ok(Published::Unknown)
    );
    assert_eq!(asked("410 Gone", json!({})).await, Ok(Published::Gone));
    assert_eq!(
        asked("405 Method Not Allowed", json!({})).await,
        Err(WebError::NotOffered(Operation::ReadPack))
    );
    assert!(matches!(
        asked("503 Service Unavailable", json!({})).await,
        Err(WebError::Http { status: 503, .. })
    ));
}

#[tokio::test]
async fn curseforge_versions_are_known_without_a_key() {
    let site = Server::bind().await;
    let client = WebClient::new(&site.origin(), "3.0.0", None).unwrap();
    let cancel = CancellationToken::new();
    let answer = async {
        let request = site.request().await;
        assert_eq!(request.target, "/api/modpacks/466901/versions");
        let version = json!({
            "fileId": 10527489, "version": "4.3.0", "modVersion": "4.3.0",
            "fileName": "Prominence-II-Hasturian-Era-v4.3.0.zip", "fileDate": "2026-12-22T15:26:09Z",
            "releaseType": 1, "loader": "fabric", "minecraftVersions": ["1.20.1", "1.20"]
        });
        request
            .reply("200 OK", json!({ "versions": [version] }))
            .await;
    };
    let (all, ()) = tokio::join!(client.curseforge_versions(466901, &cancel), answer);
    let all = all.unwrap();
    assert_eq!(
        (all[0].file_id, all[0].version.as_str()),
        (10527489, "4.3.0")
    );
    assert_eq!(all[0].minecraft_versions[0], "1.20.1");
}
