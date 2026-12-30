//! What this program asks CurseForge by itself, to hold what the launcher does
//! against it.

use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;
use std::time::Duration;

use reqwest::header::HeaderValue;
use serde_json::{Value, json};

pub(crate) type Asked = BTreeMap<(String, u16), u32>;

/// What this program asks by itself, to hold what the launcher does against
/// what CurseForge says.
pub(crate) struct Api {
    pub(crate) http: reqwest::Client,
    pub(crate) origin: String,
    key: HeaderValue,
    pub(crate) asked: Mutex<Asked>,
    /// The numbers of the files it has said something about, by their names.
    names: Mutex<HashMap<String, u32>>,
}

impl Api {
    pub(crate) fn new(origin: &str, key: &str) -> Result<Self, String> {
        let bad = |what: &str| format!("the {what} cannot be used");
        let mut key = HeaderValue::from_str(key).map_err(|_| bad("key"))?;
        key.set_sensitive(true);
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::none())
            .build();
        Ok(Self {
            http: http.map_err(|_| bad("network"))?,
            origin: origin.to_owned(),
            key,
            asked: Mutex::default(),
            names: Mutex::default(),
        })
    }

    fn counts(&self, url: &str, status: u16) {
        let mut asked = self.asked.lock().unwrap();
        *asked.entry((host_of(url), status)).or_default() += 1;
    }

    pub(crate) async fn ask(
        &self,
        path: &str,
        question: Option<Value>,
    ) -> Result<(u16, Value), String> {
        let url = format!("{}/{path}", self.origin);
        let request = match question {
            Some(question) => self
                .http
                .post(&url)
                .header("content-type", "application/json")
                .body(question.to_string()),
            None => self.http.get(&url),
        };
        let answer = request.header("x-api-key", self.key.clone()).send().await;
        let status = answer.as_ref().map_or(0, |answer| answer.status().as_u16());
        self.counts(&self.origin, status);
        let body = match answer {
            Ok(answer) => answer.bytes().await.unwrap_or_default(),
            Err(_) => return Err("nobody answered".to_owned()),
        };
        Ok((status, serde_json::from_slice(&body).unwrap_or(Value::Null)))
    }

    /// What it says of these files.
    pub(crate) async fn files(&self, ids: &[u32]) -> Result<Vec<Listed>, String> {
        let question = json!({ "fileIds": ids });
        let (status, answer) = self.ask("mods/files", Some(question)).await?;
        let Some(all) = answer["data"].as_array().filter(|_| status == 200) else {
            return Err(format!("the list of files was answered with {status}"));
        };
        let all: Vec<_> = all.iter().map(Listed::read).collect();
        let names = all.iter().map(|file| (file.name.clone(), file.id));
        self.names.lock().unwrap().extend(names);
        Ok(all)
    }

    /// What it calls these files, which are not to be named here.
    pub(crate) fn numbers(&self, names: &[String]) -> String {
        let known = self.names.lock().unwrap();
        counted(names.iter().map(|name| match known.get(name) {
            Some(id) => format!("file {id}"),
            None => "of an unknown number".to_owned(),
        }))
    }

    /// What there is at the address made of a file's numbers, by the statuses
    /// on the way there. Nobody is shown the key.
    pub(crate) async fn made_address(&self, file: &Listed) -> String {
        let files = match host_of(&self.origin).as_str() {
            "api.curseforge.com" => "https://edge.forgecdn.net/files".to_owned(),
            _ => format!("{}/files", self.origin),
        };
        let name: String = file
            .name
            .bytes()
            .map(|byte| format!("%{byte:02X}"))
            .collect();
        let mut url = format!("{files}/{}/{}/{name}", file.id / 1000, file.id % 1000);
        let mut said = Vec::new();
        for _ in 0..5 {
            let answer = self.http.head(&url).send().await;
            let status = answer.as_ref().map_or(0, |answer| answer.status().as_u16());
            self.counts(&url, status);
            said.push(status.to_string());
            let next = answer.ok().and_then(|answer| {
                let next = answer.headers().get("location")?.to_str().ok()?;
                next.starts_with("http").then(|| next.to_owned())
            });
            match next {
                Some(next) => url = next,
                None => break,
            }
        }
        said.join(", then ")
    }
}

/// A file as CurseForge lists it.
pub(crate) struct Listed {
    pub(crate) id: u32,
    pub(crate) project: u32,
    pub(crate) name: String,
    pub(crate) bytes: u64,
    pub(crate) sha1: Option<String>,
    has_other_sum: bool,
    /// The host of its address, when it gives one.
    pub(crate) host: Option<String>,
}

impl Listed {
    pub(crate) fn read(file: &Value) -> Self {
        let number = |name: &str| file[name].as_u64().unwrap_or(0);
        let hashes = file["hashes"].as_array().into_iter().flatten();
        let hash = |algo: u64| {
            let mut hashes = hashes.clone().filter(|hash| hash["algo"] == algo);
            hashes.find_map(|hash| Some(hash["value"].as_str()?.to_ascii_lowercase()))
        };
        Self {
            id: number("id") as u32,
            project: number("modId") as u32,
            name: file["fileName"].as_str().unwrap_or_default().to_owned(),
            bytes: number("fileLength"),
            sha1: hash(1),
            has_other_sum: hash(2).is_some() || file["fileFingerprint"].as_u64().is_some(),
            host: file["downloadUrl"].as_str().map(host_of),
        }
    }
}

pub(crate) fn host_of(url: &str) -> String {
    let site = url.split_once("://").map_or(url, |(_, rest)| rest);
    site.split('/').next().unwrap_or_default().to_owned()
}

/// Whether CurseForge has its files there: it is none of the hosts for all else.
pub(crate) fn is_for_files(host: &str, origin: &str) -> bool {
    let others = [
        "modrinth.com",
        "mojang.com",
        "minecraft.net",
        "fabricmc.net",
    ];
    host != host_of(origin) && !others.iter().any(|other| host.ends_with(other))
}

/// How often each of these is there, as `3 a, 1 b`.
pub(crate) fn counted<T: Ord + std::fmt::Display>(all: impl IntoIterator<Item = T>) -> String {
    let mut counts: BTreeMap<T, u32> = BTreeMap::new();
    for one in all {
        *counts.entry(one).or_default() += 1;
    }
    let counts: Vec<_> = counts.iter().map(|(one, n)| format!("{n} {one}")).collect();
    if counts.is_empty() {
        "none".to_owned()
    } else {
        counts.join(", ")
    }
}

/// What CurseForge lists of some files, for whoever wrote what reads it.
pub(crate) fn about(listed: &[Listed]) -> String {
    let without = listed.iter().filter(|file| file.sha1.is_none());
    let (sums, others) = (
        without.clone().count(),
        without.filter(|file| file.has_other_sum).count(),
    );
    let hosts = listed.iter().map(|file| match &file.host {
        Some(host) => format!("at {host}"),
        None => "without a downloadUrl".to_owned(),
    });
    format!(
        "{}; {sums} without a SHA-1, {others} of those with another sum",
        counted(hosts)
    )
}

pub(crate) fn requests(asked: &Asked) -> String {
    let all = asked.iter().map(|((host, status), count)| match status {
        0 => format!("{host} no answer x{count}"),
        status => format!("{host} {status} x{count}"),
    });
    let all: Vec<_> = all.collect();
    if all.is_empty() {
        "nothing".to_owned()
    } else {
        all.join(", ")
    }
}
