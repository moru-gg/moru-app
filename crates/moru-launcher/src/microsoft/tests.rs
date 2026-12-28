use std::collections::HashMap;

use moru_login::device::Pacing;
use moru_login::pkce::challenge;
use moru_login::secret::MemoryBackend;
use reqwest::Url;
use serde_json::json;

use super::*;
use crate::account::Refusal;
use crate::fake::{Reply, Request, Site};
use crate::launcher::Config;

/// Microsoft, Xbox and Mojang in one, and what they think of everybody.
struct World {
    owns: &'static [&'static str],
    named: bool,
    approved: bool,
    /// Whether a sign-in from before is still good.
    trusted: bool,
    down: bool,
    /// For how many seconds a token for the game is good.
    lasts: u64,
    xbox: Option<u64>,
    /// How often a code is not entered yet.
    typing: u32,
    challenge: String,
    given: u32,
}

impl Default for World {
    fn default() -> Self {
        Self {
            owns: &["product_minecraft", "game_minecraft"],
            named: true,
            approved: true,
            trusted: true,
            down: false,
            lasts: 86_400,
            xbox: None,
            typing: 0,
            challenge: String::new(),
            given: 0,
        }
    }
}

fn answer(world: &mut World, request: &Request) -> Reply {
    let said = |status, body: serde_json::Value| Reply::new(status, body.to_string());
    if world.down {
        return Reply::new(503, "");
    }
    let sent: serde_json::Value = serde_json::from_str(&request.body).unwrap_or_default();
    match request.path.split('?').next().unwrap() {
        "/ms/devicecode" => said(
            200,
            json!({"user_code": "ABCD1234", "device_code": "steve", "expires_in": 900, "interval": 1,
                "verification_uri": "https://microsoft.com/link"}),
        ),
        "/ms/token" => {
            let form = form_urlencoded::parse(request.body.as_bytes()).into_owned();
            let form: HashMap<String, String> = form.collect();
            assert_eq!(form["client_id"], CLIENT);
            let refused = |why| said(400, json!({ "error": why }));
            let who = match form["grant_type"].as_str() {
                "authorization_code" => {
                    assert_eq!(challenge(&form["code_verifier"]), world.challenge);
                    assert!(form["redirect_uri"].starts_with("http://localhost:"));
                    form["code"].clone()
                }
                "refresh_token" if !world.trusted => return refused("invalid_grant"),
                "refresh_token" => {
                    let (who, count) = form["refresh_token"].split_once('/').unwrap();
                    assert_eq!(count, world.given.to_string(), "an old one");
                    who.to_owned()
                }
                _ if world.typing > 1 => {
                    world.typing -= 1;
                    return refused("authorization_pending");
                }
                _ if world.typing == 1 => {
                    world.typing = 0;
                    return refused("slow_down");
                }
                _ => form["device_code"].clone(),
            };
            world.given += 1;
            let refresh = format!("{who}/{}", world.given);
            said(200, json!({"access_token": who, "refresh_token": refresh}))
        }
        "/xbox" => {
            let ticket = sent["Properties"]["RpsTicket"].as_str().unwrap();
            let who = ticket.strip_prefix("d=").unwrap();
            said(
                200,
                json!({"Token": who, "DisplayClaims": {"xui": [{"uhs": "hash"}]}}),
            )
        }
        "/xsts" => match world.xbox {
            Some(number) => said(401, json!({"Identity": "0", "XErr": number, "Message": ""})),
            None => {
                let who = &sent["Properties"]["UserTokens"][0];
                said(
                    200,
                    json!({"Token": who, "DisplayClaims": {"xui": [{"uhs": "hash"}]}}),
                )
            }
        },
        "/mc/authentication/login_with_xbox" if !world.approved => said(
            403,
            json!({"error": "FORBIDDEN", "errorMessage": "Invalid app registration"}),
        ),
        "/mc/authentication/login_with_xbox" => {
            let identity = sent["identityToken"].as_str().unwrap();
            let who = identity.strip_prefix("XBL3.0 x=hash;").unwrap();
            // {"xuid":"25"}
            let token = format!("game.eyJ4dWlkIjoiMjUifQ.{who}");
            said(
                200,
                json!({"access_token": token, "expires_in": world.lasts}),
            )
        }
        "/mc/entitlements/license" => {
            let (_, id) = request.path.split_once("?requestId=").unwrap();
            let items = world.owns.iter().map(|name| json!({ "name": name }));
            let items: Vec<_> = items.collect();
            said(200, json!({"items": items, "requestId": id}))
        }
        "/mc/minecraft/profile" if world.named => {
            let who = request.header("authorization").unwrap();
            let who = who.rsplit('.').next().unwrap();
            let skin = "http://textures.minecraft.net/texture/abc";
            said(
                200,
                json!({"id": format!("{who:0>32}"), "name": who,
                    "skins": [{"state": "ACTIVE", "url": skin}]}),
            )
        }
        "/mc/minecraft/profile" => said(404, json!({"error": "NOT_FOUND"})),
        other => panic!("nobody asks for {other}"),
    }
}

struct Test {
    folder: tempfile::TempDir,
    site: Site,
    world: Arc<Mutex<World>>,
    secrets: MemoryBackend,
    cancel: CancellationToken,
}

impl Test {
    async fn new() -> Self {
        let world = Arc::new(Mutex::new(World::default()));
        let asked = world.clone();
        Self {
            folder: tempfile::tempdir().unwrap(),
            site: Site::new(move |request| answer(&mut asked.lock().unwrap(), request)).await,
            world,
            secrets: MemoryBackend::new(),
            cancel: CancellationToken::new(),
        }
    }

    fn world(&self) -> MutexGuard<'_, World> {
        self.world.lock().unwrap()
    }

    /// moru, started again.
    fn started(&self) -> Microsoft {
        self.with(Arc::new(self.secrets.clone()))
    }

    fn with(&self, secrets: Arc<dyn SecretBackend>) -> Microsoft {
        let launcher = Launcher::new(Config::new(self.folder.path(), "test")).unwrap();
        let at = Addresses {
            microsoft: self.site.url("/ms"),
            xbox: self.site.url("/xbox"),
            xsts: self.site.url("/xsts"),
            minecraft: self.site.url("/mc"),
        };
        let mut microsoft = Microsoft::new(&launcher, secrets, at);
        microsoft.web.pacing = Pacing {
            second: Duration::from_millis(1),
        };
        microsoft
    }

    /// A browser in which `who` says yes at once.
    fn browser(&self, who: &'static str) -> impl Fn(SignIn) -> bool + Send + Sync {
        let world = self.world.clone();
        move |step| {
            if let SignIn::Open(page) = step {
                let page: HashMap<_, _> = Url::parse(&page)
                    .unwrap()
                    .query_pairs()
                    .into_owned()
                    .collect();
                world.lock().unwrap().challenge = page["code_challenge"].clone();
                let back = format!(
                    "{}/?code={who}&state={}",
                    page["redirect_uri"], page["state"]
                );
                tokio::spawn(async move { reqwest::get(back).await.unwrap() });
            }
            true
        }
    }

    async fn sign_in(
        &self,
        microsoft: &Microsoft,
        who: &'static str,
    ) -> Result<Account, AccountError> {
        let browser = self.browser(who);
        let signed_in = microsoft.sign_in(Way::Browser, &browser, &self.cancel);
        let signed_in = tokio::time::timeout(Duration::from_secs(20), signed_in).await;
        signed_in.expect("it ends")
    }

    async fn player(&self, microsoft: &Microsoft) -> Result<Player, AccountError> {
        microsoft.player(None, &self.cancel).await
    }

    fn asked(&self, path: &str) -> usize {
        let asked = self.site.asked();
        asked
            .iter()
            .filter(|request| request.path.starts_with(path))
            .count()
    }

    fn nothing_is_kept(&self, microsoft: &Microsoft) {
        assert_eq!(microsoft.accounts(), []);
        assert_eq!(self.secrets.names(), [""; 0]);
        assert!(!self.folder.path().join(ACCOUNTS).exists());
    }
}

fn uuid(who: &str) -> String {
    format!("{who:0>32}")
}

fn names(microsoft: &Microsoft) -> Vec<String> {
    let all = microsoft.accounts().into_iter();
    all.map(|account| account.name).collect()
}

#[tokio::test]
async fn whoever_owns_the_game_signs_in_once_and_plays() {
    let test = Test::new().await;
    let microsoft = test.started();
    let account = test.sign_in(&microsoft, "steve").await.unwrap();
    assert_eq!(
        (account.name.as_str(), account.uuid),
        ("steve", uuid("steve"))
    );
    let skin = account.skin.unwrap();
    assert_eq!(skin, "https://textures.minecraft.net/texture/abc");

    let microsoft = test.started();
    let player = test.player(&microsoft).await.unwrap();
    assert_eq!(player.token, "game.eyJ4dWlkIjoiMjUifQ.steve");
    assert_eq!(
        (player.xuid.as_str(), player.client_id.as_str()),
        ("25", CLIENT)
    );
    // The token is still good, so nobody was asked.
    assert_eq!(test.asked("/ms/token"), 1);
    // It lies in the keychain and not on the disk.
    assert_eq!(test.secrets.names(), [entry(&uuid("steve"))]);
    let written = std::fs::read_to_string(test.folder.path().join(ACCOUNTS)).unwrap();
    assert!(
        !written.contains("eyJ4") && !written.contains("steve/1"),
        "{written}"
    );
}

#[tokio::test]
async fn whoever_does_not_own_the_game_is_not_kept() {
    let test = Test::new().await;
    let microsoft = test.started();
    test.world().named = false;
    assert_eq!(
        test.sign_in(&microsoft, "steve").await,
        Err(AccountError::NoName)
    );
    // A name is left from a Game Pass that has run out.
    test.world().named = true;
    for owns in [&[][..], &["product_minecraft_bedrock", "product_dungeons"]] {
        test.world().owns = owns;
        let signed_in = test.sign_in(&microsoft, "steve").await;
        assert_eq!(signed_in, Err(AccountError::NotOwned));
    }
    test.nothing_is_kept(&microsoft);
    assert_eq!(
        test.player(&microsoft).await.unwrap_err(),
        AccountError::NoAccount
    );
}

#[tokio::test]
async fn whoever_has_it_from_a_game_pass_plays() {
    let test = Test::new().await;
    let microsoft = test.started();
    test.world().owns = &["product_game_pass_pc"];
    test.sign_in(&microsoft, "steve").await.unwrap();
    assert_eq!(test.player(&microsoft).await.unwrap().name, "steve");
}

#[tokio::test]
async fn as_long_as_mojang_does_not_know_moru_it_says_so() {
    let test = Test::new().await;
    let microsoft = test.started();
    test.world().approved = false;
    assert_eq!(
        test.sign_in(&microsoft, "steve").await,
        Err(AccountError::NotYet)
    );
    test.nothing_is_kept(&microsoft);
}

#[tokio::test]
async fn a_token_that_ran_out_is_renewed_before_the_start() {
    let test = Test::new().await;
    let microsoft = test.started();
    test.world().lasts = 60;
    test.sign_in(&microsoft, "steve").await.unwrap();
    // The site takes only the newest one, so each was kept.
    test.player(&microsoft).await.unwrap();
    // Two starts at once have one new token between them.
    test.world().lasts = 86_400;
    let microsoft = test.started();
    let starts = futures_util::future::join(test.player(&microsoft), test.player(&microsoft));
    let (one, other) = starts.await;
    assert_eq!(one.unwrap().token, other.unwrap().token);
    assert_eq!(test.asked("/ms/token"), 3);
    // Every new token was one more question whether the game is his.
    assert_eq!(test.asked("/mc/entitlements/license"), 3);
}

#[tokio::test]
async fn a_renewal_that_is_refused_needs_the_person_again() {
    let test = Test::new().await;
    let microsoft = test.started();
    test.world().lasts = 0;
    test.sign_in(&microsoft, "steve").await.unwrap();
    test.world().trusted = false;
    assert_eq!(
        test.player(&microsoft).await.unwrap_err(),
        AccountError::SignInAgain
    );
    assert!(test.started().accounts()[0].sign_in_again);
    assert_eq!(test.secrets.names(), [""; 0]);
    assert_eq!(
        test.player(&microsoft).await.unwrap_err(),
        AccountError::SignInAgain
    );
    test.sign_in(&microsoft, "steve").await.unwrap();
    assert_eq!(names(&microsoft), ["steve"]);
    assert!(!microsoft.accounts()[0].sign_in_again);
}

#[tokio::test]
async fn without_the_network_plays_only_who_owned_the_game_the_last_time() {
    let test = Test::new().await;
    let microsoft = test.started();
    test.world().lasts = 0;
    test.sign_in(&microsoft, "steve").await.unwrap();
    test.world().down = true;
    assert_eq!(test.player(&microsoft).await.unwrap().name, "steve");
    // His Game Pass has run out since.
    (test.world().down, test.world().owns) = (false, &["product_dungeons"]);
    assert_eq!(
        test.player(&microsoft).await.unwrap_err(),
        AccountError::NotOwned
    );
    test.world().down = true;
    assert_eq!(
        test.player(&microsoft).await.unwrap_err(),
        AccountError::Offline
    );
}

#[tokio::test]
async fn a_browser_that_is_closed_does_not_hold_anybody_up() {
    let test = Test::new().await;
    let mut microsoft = test.started();
    let door = Mutex::new(String::new());
    let open = |step: SignIn| {
        if let SignIn::Open(page) = step {
            let page = Url::parse(&page).unwrap();
            let back = page.query_pairs().find(|(name, _)| name == "redirect_uri");
            *door.lock().unwrap() = back.unwrap().1.replace("http://localhost", "127.0.0.1");
        }
        true
    };
    let stop = async {
        while door.lock().unwrap().is_empty() {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        test.cancel.cancel();
    };
    let sign_in = microsoft.sign_in(Way::Browser, &open, &test.cancel);
    let (signed_in, ()) = futures_util::future::join(sign_in, stop).await;
    assert_eq!(signed_in, Err(AccountError::Cancelled));
    // Nobody listens there any more. A program that another test starts just
    // then has the door as well, until it has become itself.
    let door = door.into_inner().unwrap();
    let closed = async {
        while tokio::net::TcpStream::connect(&door).await.is_ok() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    let closed = tokio::time::timeout(Duration::from_secs(5), closed).await;
    assert!(closed.is_ok());

    microsoft.patience = Duration::from_millis(20);
    let cancel = CancellationToken::new();
    let sign_in = microsoft.sign_in(Way::Browser, &|_| true, &cancel);
    assert_eq!(sign_in.await, Err(AccountError::TooLate));
    test.nothing_is_kept(&microsoft);
}

#[tokio::test]
async fn where_no_browser_opens_a_code_does_it() {
    let test = Test::new().await;
    let microsoft = test.started();
    test.world().typing = 3;
    let seen = Mutex::new(Vec::new());
    let show = |step: SignIn| {
        let is_page = matches!(step, SignIn::Open(_));
        if !is_page {
            seen.lock().unwrap().push(step);
        }
        !is_page
    };
    let signed_in = microsoft.sign_in(Way::Browser, &show, &test.cancel).await;
    assert_eq!(signed_in.unwrap().name, "steve");
    let code = SignIn::Code {
        code: "ABCD1234".to_owned(),
        address: "https://microsoft.com/link".to_owned(),
        good_for: Duration::from_secs(900),
    };
    assert_eq!(*seen.lock().unwrap(), [code, SignIn::Checking]);
    assert_eq!(test.asked("/ms/token"), 4);
}

#[tokio::test]
async fn a_port_that_is_taken_is_nobodys_trouble() {
    let test = Test::new().await;
    let microsoft = test.started();
    // The first one waits at its port while the second signs in at another.
    let waiting = microsoft.sign_in(Way::Browser, &|_| true, &test.cancel);
    let other = async {
        let account = test.sign_in(&microsoft, "alex").await;
        test.cancel.cancel();
        account
    };
    let (waiting, account) = futures_util::future::join(waiting, other).await;
    assert_eq!(waiting, Err(AccountError::Cancelled));
    assert_eq!(account.unwrap().name, "alex");
}

#[tokio::test]
async fn several_accounts_play_in_turn_and_leave_nothing_behind() {
    let test = Test::new().await;
    let microsoft = test.started();
    test.sign_in(&microsoft, "steve").await.unwrap();
    test.sign_in(&microsoft, "alex").await.unwrap();
    assert_eq!(names(&microsoft), ["alex", "steve"]);
    let steve = uuid("steve");
    let player = microsoft.player(Some(&steve), &test.cancel).await.unwrap();
    assert_eq!(player.name, "steve");
    assert_eq!(names(&test.started()), ["steve", "alex"]);
    microsoft.prefer(&uuid("alex")).await.unwrap();
    assert_eq!(test.player(&microsoft).await.unwrap().name, "alex");

    microsoft.sign_out(&uuid("alex")).await.unwrap();
    assert_eq!(names(&test.started()), ["steve"]);
    assert_eq!(test.secrets.names(), [entry(&steve)]);
    assert_eq!(test.player(&microsoft).await.unwrap().name, "steve");
    microsoft.sign_out(&steve).await.unwrap();
    assert_eq!(test.secrets.names(), [""; 0]);
    assert_eq!(
        test.player(&microsoft).await.unwrap_err(),
        AccountError::NoAccount
    );
}

#[tokio::test]
async fn what_xbox_says_in_numbers_has_a_meaning() {
    let test = Test::new().await;
    let microsoft = test.started();
    for (number, why) in [
        (2_148_916_238_u64, Refusal::Child),
        (2_148_916_233, Refusal::NoXbox),
        (2_148_916_237, Refusal::Age),
        (7, Refusal::Other),
    ] {
        test.world().xbox = Some(number);
        let refused = AccountError::Refused {
            why,
            code: number.to_string(),
        };
        assert_eq!(test.sign_in(&microsoft, "steve").await, Err(refused));
    }
    test.nothing_is_kept(&microsoft);
}

/// One that the person does not unlock.
struct Locked;

impl SecretBackend for Locked {
    fn get(&self, _: &str) -> Result<Option<String>, String> {
        Err("locked".to_owned())
    }

    fn set(&self, _: &str, _: &str) -> Result<(), String> {
        Err("locked".to_owned())
    }

    fn delete(&self, _: &str) -> Result<(), String> {
        Err("locked".to_owned())
    }
}

#[tokio::test]
async fn without_a_keychain_nobody_is_sent_to_the_browser() {
    let test = Test::new().await;
    let microsoft = test.with(Arc::new(Locked));
    let show = |step: SignIn| panic!("{step:?}");
    let signed_in = microsoft.sign_in(Way::Browser, &show, &test.cancel).await;
    let reason = "locked".to_owned();
    assert_eq!(signed_in, Err(AccountError::Unkept { reason }));
}

#[test]
fn the_page_asks_for_no_more_than_the_game_needs() {
    let web = Web::new(Addresses::default(), reqwest::Client::new());
    let page = Url::parse(&web.page("http://localhost:5", "state", "challenge")).unwrap();
    assert_eq!(page.host_str(), Some("login.microsoftonline.com"));
    assert_eq!(page.path(), "/consumers/oauth2/v2.0/authorize");
    let asked: HashMap<_, _> = page.query_pairs().into_owned().collect();
    assert_eq!(asked["scope"], "XboxLive.signin offline_access");
    assert_eq!(asked["code_challenge_method"], "S256");
    assert_eq!(asked["redirect_uri"], "http://localhost:5");
}
