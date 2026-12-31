//! The design's own data, and what its buttons do to it.

mod game;
mod settings;
mod translation;

use std::{path::PathBuf, sync::Arc};

use gpui::SharedString;
use moru_frame::{Both, Far, NoCurseForge, Now, Site};
use serde::Deserialize;

use self::{game::change_game, settings::Written};
use crate::{
    data::{
        Act, Added, Backdrop, Behind, Can, Checking, Choices, Content, Counted as Lines, Game, Kin,
        Kind, Offer, Offers, Pack, Planned, Played, Players, Recent, Server, Source, Speech, State,
        Versions, Work,
    },
    versions::sample::Sample as VersionSample,
};

/// The packs its pictures are of.
pub const PROMINENCE: &str = "prominence-2";
pub const CRAFT: &str = "craft-to-exile-2";
pub const BETTER: &str = "bmc4";
pub const FABULOUS: &str = "fabulously-optimized";
/// Those whose numbers are a real pack's.
pub const HASTURIAN: &str = "prominence-2-fabric";
pub const COBBLEVERSE: &str = "cobbleverse";
pub const ATM10: &str = "all-the-mods-10";
pub const BACKROOMS: &str = "backroomsff";

#[derive(Clone, Deserialize)]
struct AllOffers {
    mods: Vec<Offer>,
    shaders: Vec<Offer>,
    resource_packs: Vec<Offer>,
    data_packs: Vec<Offer>,
}

/// What is in a pack. The design has one list for all of them, and only says of each how many mods there are.
#[derive(Deserialize)]
struct Contents {
    mods: Vec<Content>,
    shaders: Vec<Content>,
    resource_packs: Vec<Content>,
    data_packs: Vec<Content>,
}

impl Contents {
    fn put_into(&self, pack: &mut Pack, mod_count: usize) {
        let more = self.mods.iter().map(|content| Content {
            id: format!("{}-2", content.id).into(),
            ..content.clone()
        });
        let mods = self.mods.iter().cloned().chain(more);
        pack.mods = Arc::new(mods.take(mod_count).collect());
        pack.shaders = Arc::new(self.shaders.clone());
        pack.resource_packs = Arc::new(self.resource_packs.clone());
        pack.data_packs = Arc::new(self.data_packs.clone());
    }
}

#[derive(Deserialize)]
struct Counted {
    mod_count: usize,
    settings: Written,
    #[serde(flatten)]
    pack: Pack,
}

pub struct Sample {
    packs: Vec<Arc<Pack>>,
    offers: AllOffers,
    /// Where it is looked for, once CurseForge is open.
    site: Option<Site>,
    /// Why CurseForge gives nothing.
    why: Option<NoCurseForge>,
    /// What is looked for to add.
    words: String,
    choices: Arc<Choices>,
    pub versions: VersionSample,
}

fn read<T: serde::de::DeserializeOwned>(json: &str) -> T {
    serde_json::from_str(json).expect("the sample data fits")
}

impl Default for Sample {
    fn default() -> Self {
        let contents: Contents = read(include_str!("../fixtures/content.json"));
        let packs: Vec<Counted> = read(include_str!("../fixtures/packs.json"));
        let packs = packs.into_iter().map(
            |Counted {
                 mod_count,
                 settings,
                 mut pack,
             }| {
                pack.settings = settings.into();
                contents.put_into(&mut pack, mod_count);
                let guessed = pack.numbers.zip(pack.percent());
                pack.lines = pack.lines.or(guessed.map(|(numbers, percent)| {
                    let left = numbers.lines_left;
                    let all = left * 100 / u32::from(100 - percent.min(99));
                    Lines {
                        done: all - left,
                        all,
                    }
                }));
                let pictures = [
                    (Behind::Auto, pack.art.clone()),
                    (
                        Behind::Menu,
                        pack.screenshots.get(1).map(|one| one.picture.clone()),
                    ),
                    (
                        Behind::Screenshot,
                        pack.screenshots.first().map(|one| one.picture.clone()),
                    ),
                ];
                let pictures = pictures.into_iter().filter_map(|(what, picture)| {
                    Some(Backdrop {
                        is_on: what == Behind::Auto,
                        what,
                        picture: picture?,
                    })
                });
                pack.backdrops = pictures.collect();
                if &*pack.id == CRAFT {
                    pack.game = Game::Running {
                        since: "01:14".into(),
                        memory: Some((4.8, 10)),
                    };
                    pack.checking = Some(Checking {
                        done: 18,
                        total: 32,
                        fixed: 14,
                        doubtful: 3,
                    });
                }
                Arc::new(pack)
            },
        );
        Self {
            packs: packs.collect(),
            offers: read(include_str!("../fixtures/offers.json")),
            site: None,
            why: None,
            words: String::new(),
            choices: Arc::new(read(include_str!("../fixtures/choices.json"))),
            versions: VersionSample::default(),
        }
    }
}

impl Sample {
    /// Its place; a pack the design doesn't have is shown as its first one.
    fn place(&self, id: &str) -> usize {
        self.packs
            .iter()
            .position(|pack| &*pack.id == id)
            .unwrap_or(0)
    }

    pub fn pack_mut(&mut self, id: &str) -> &mut Pack {
        let place = self.place(id);
        Arc::make_mut(&mut self.packs[place])
    }

    /// Two people play here.
    pub fn sign_in(&mut self) {
        let accounts = [("anvil", "AnvilWalker"), ("dalbit", "dalbit_kr")];
        let accounts = accounts.map(|(id, name)| (id.into(), name.into()));
        Arc::make_mut(&mut self.choices).accounts = accounts.into();
    }

    /// CurseForge is open, and more is looked for there. `why`: it gives nothing.
    pub fn open_curseforge(&mut self, why: Option<NoCurseForge>) {
        (self.site, self.why) = (Some(Site::CurseForge), why);
    }

    pub fn empty(&mut self) {
        for kind in Kind::ALL {
            self.pack_mut(CRAFT).content_mut(kind).clear();
        }
    }

    pub fn make_mine(&mut self, id: &str) {
        for content in self.pack_mut(CRAFT).content_mut(Kind::Mods) {
            content.mine |= &*content.id == id;
        }
    }

    /// A pack as somebody else made it, with a few mods of one's own in it and one that was updated alone.
    pub fn with_my_mods(&mut self) {
        let mut mods = drawn().fixed;
        let rest = self.pack(CRAFT).mods.clone();
        mods.extend(
            rest.iter()
                .cycle()
                .take(641 - mods.len())
                .enumerate()
                .map(|(ix, content)| Content {
                    id: format!("{}-{ix}", content.id).into(),
                    enabled: true,
                    update: None,
                    mine: false,
                    problem: None,
                    ..content.clone()
                }),
        );
        self.pack_mut(PROMINENCE).mods = Arc::new(mods);
    }

    /// A pack somebody put together, which has no picture.
    pub fn own(&mut self) {
        let pack = self.pack_mut(PROMINENCE);
        pack.own = true;
        pack.name = "우리 반 1.21.1 야생 서버팩".into();
        pack.local_name = None;
        pack.loader_version = "0.16.10".into();
        pack.minecraft = "1.21.1".into();
        (pack.art, pack.icon, pack.newer) = (None, None, None);
        pack.translations.clear();
        pack.chosen = None;
        pack.played_for = Some(400);
        let server = Server {
            id: "s-class".into(),
            name: "우리 반 서버".into(),
            address: "class.moru.play".into(),
            players: Some(Players(4, 20)),
            last_played: Some(Played::Ago(26 * 60)),
            is_asked: false,
        };
        pack.recent = vec![Recent {
            id: server.id.clone(),
            name: server.name.clone(),
            kind: Kin::Server {
                players: server.players,
            },
            last_played: Played::Ago(26 * 60),
        }];
        pack.servers = vec![server];
        pack.worlds.clear();
        pack.screenshots.clear();
        pack.mods = Arc::new(drawn().own);
    }

    pub fn updating() -> Work {
        Work::Updating {
            done: 2,
            total: 4,
            name: "Farmer's Delight".into(),
            from: "1.20.1-1.3.4".into(),
            to: "1.20.1-1.3.6".into(),
            percent: 54,
        }
    }

    pub fn updated(&mut self) {
        let pack = self.pack_mut(CRAFT);
        for content in pack.content_mut(Kind::Mods) {
            if let Some(update) = content.update.take() {
                content.version = update;
            }
        }
        pack.work = Work::Updated(
            [
                "Farmer's Delight 1.3.4 → 1.3.6",
                "EMI 1.1.24 → 1.1.25",
                "Xaero's Minimap 26.5.0 → 26.6.1",
                "Embeddium 0.3.31 → 0.3.32",
            ]
            .map(SharedString::new_static)
            .to_vec(),
        );
    }

    pub fn failed() -> Work {
        Work::Failed {
            name: "Create".into(),
            version: "0.5.1.j".into(),
            details: "HTTP 503 cdn.modrinth.com/data/LNytGWDc/versions/0.5.1.j/create-1.20.1-0.5.1.j.jar\n기존 버전(0.5.1.f)은 그대로 유지했어요.".into(),
        }
    }

    pub fn added() -> Added {
        Added {
            name: "Iron's Spells 'n Spellbooks".into(),
            with: vec!["Geckolib".into(), "Caelus API".into()],
            translated: Some(96),
            untranslated: Some(("entityculling".into(), "Entity Culling".into())),
        }
    }

    pub fn coming() -> Far {
        Far {
            percent: 59,
            megabytes: Some((1115, 1878)),
            speed: Some(9.4),
            left: Some(82),
            now: Some(Now::Mods(213, 458)),
            since: None,
        }
    }

    fn offers_mut(&mut self, kind: Kind) -> &mut Vec<Offer> {
        match kind {
            Kind::Mods => &mut self.offers.mods,
            Kind::Shaders => &mut self.offers.shaders,
            Kind::ResourcePacks => &mut self.offers.resource_packs,
            Kind::DataPacks => &mut self.offers.data_packs,
        }
    }

    fn add(&mut self, id: &str, kind: Kind, offer: &str) -> Option<SharedString> {
        let offer = self
            .offers_mut(kind)
            .iter_mut()
            .find(|found| &*found.id == offer && !found.installed)?;
        offer.installed = true;
        let offer = offer.clone();
        let words = match offer.needs.len() {
            0 => format!("{} 더했어요", offer.name),
            needs => format!("{} + 필요한 모드 {needs}개 더했어요", offer.name),
        };
        let pack = self.pack_mut(id);
        if let (Kind::Mods, Some(Speech::Translated(translated))) = (kind, offer.speech) {
            pack.added = Some(Added {
                name: offer.name.clone(),
                with: offer.needs,
                translated: Some(translated),
                untranslated: None,
            });
        }
        let content = Content {
            version: offer.version,
            author: Both {
                ko: offer.author.clone(),
                en: offer.author,
            },
            size_kb: offer.size_kb,
            speech: offer.speech,
            icon: offer.icon,
            ..content(offer.id, offer.name)
        };
        pack.content_mut(kind).insert(0, content);
        Some(words.into())
    }
}

/// The packs of the drawing that is about the pack's own mods and other people's.
#[derive(Deserialize)]
struct Drawn {
    fixed: Vec<Content>,
    own: Vec<Content>,
}

fn drawn() -> Drawn {
    read(include_str!("../fixtures/mine.json"))
}

/// Something new in a pack, of which only the name is known.
fn content(id: SharedString, name: SharedString) -> Content {
    Content {
        id,
        name,
        version: SharedString::default(),
        author: Both::default(),
        size_kb: 0,
        enabled: true,
        speech: Some(Speech::Untranslated),
        icon: None,
        needed_by: Vec::new(),
        update: None,
        comes_with: None,
        mine: true,
        by_moru: false,
        pack_version: None,
        problem: None,
        note: None,
        has_things: false,
    }
}

fn add_files(pack: &mut Pack, kind: Kind, files: Vec<PathBuf>) -> Option<SharedString> {
    let added: Vec<_> = files
        .iter()
        .filter(|file| kind.takes(file))
        .filter_map(|file| {
            let name = SharedString::new(file.file_stem()?.to_string_lossy());
            let size = std::fs::metadata(file).map_or(0, |file| file.len());
            Some(Content {
                size_kb: size.div_ceil(1024) as u32,
                ..content(name.clone(), name)
            })
        })
        .collect();
    let words = match (added.as_slice(), kind) {
        ([], Kind::Mods) => ".jar나 .zip만 더할 수 있어요".into(),
        ([], _) => ".zip만 더할 수 있어요".into(),
        ([one], _) => format!("{} 더했어요", one.name).into(),
        (more, _) => format!("{}개 더했어요", more.len()).into(),
    };
    pack.content_mut(kind).splice(0..0, added);
    Some(words)
}

/// What is done to a pack's own content.
fn change_content(pack: &mut Pack, act: Act) -> Option<SharedString> {
    match act {
        Act::Enable(kind, ids, on) => {
            let content = pack.content_mut(kind);
            if kind == Kind::Shaders && on {
                // One shader at a time.
                content.iter_mut().for_each(|shader| shader.enabled = false);
            }
            content
                .iter_mut()
                .filter(|content| ids.contains(&content.id))
                .for_each(|content| content.enabled = on);
            match (ids.as_slice(), on) {
                ([_], true) => None,
                ([id], false) => {
                    let content = content.iter().find(|content| content.id == *id)?;
                    Some(format!("{} 껐어요", content.name).into())
                }
                (_, true) => Some("고른 모드를 켰어요".into()),
                (_, false) => Some("고른 모드를 껐어요".into()),
            }
        }
        Act::Remove(kind, ids) => {
            let content = pack.content_mut(kind);
            let name = content
                .iter()
                .find(|content| ids.contains(&content.id))
                .map(|content| content.name.clone());
            content.retain(|content| !ids.contains(&content.id));
            match (ids.len(), name) {
                (1, Some(name)) => Some(format!("{name} 지웠어요").into()),
                _ => Some("고른 모드를 지웠어요".into()),
            }
        }
        Act::Move(id, up) => {
            let packs = pack.content_mut(Kind::ResourcePacks);
            let from = packs.iter().position(|content| content.id == id)?;
            let to = if up { from.checked_sub(1)? } else { from + 1 };
            if to < packs.len() {
                packs.swap(from, to);
            }
            None
        }
        Act::AddFiles(kind, files) => add_files(pack, kind, files),
        Act::TranslateMod(id) => {
            let content = pack.mods.iter().find(|content| content.id == id)?;
            Some(format!("{} AI 번역 열기", content.name).into())
        }
        Act::Update(id) => {
            let own = pack.own;
            let content = Kind::ALL
                .iter()
                .position(|kind| pack.content(*kind).iter().any(|content| content.id == id))
                .map(|kind| pack.content_mut(Kind::ALL[kind]))?;
            let content = content.iter_mut().find(|content| content.id == id)?;
            let before = std::mem::replace(&mut content.version, content.update.take()?);
            content.comes_with = None;
            if own || content.mine {
                return Some(format!("{} 업데이트 끝", content.name).into());
            }
            content.pack_version.get_or_insert(before);
            Some("따로 업데이트했어요 (되돌리기 가능)".into())
        }
        Act::BackToPack(id) => {
            let mods = pack.content_mut(Kind::Mods);
            let content = mods.iter_mut().find(|content| content.id == id)?;
            content.version = content.pack_version.take()?;
            Some(format!("{} 팩 버전으로 되돌렸어요", content.name).into())
        }
        Act::UpdateAll => {
            pack.work = Sample::updating();
            None
        }
        Act::KeepMods => {
            pack.work = Work::None;
            None
        }
        Act::CancelUpdate => {
            pack.work = Work::None;
            None
        }
        Act::UndoUpdate => {
            pack.work = Work::None;
            Some("업데이트를 되돌렸어요".into())
        }
        Act::DismissAdded => {
            pack.added = None;
            None
        }
        other => change_pack(pack, other),
    }
}

/// What is done with the pack as a whole.
fn change_pack(pack: &mut Pack, act: Act) -> Option<SharedString> {
    let said = |words: &'static str| Some(SharedString::new_static(words));
    match act {
        Act::Duplicate => said("팩을 복제했어요 (월드 제외)"),
        Act::OpenFolder(folder) => Some(format!("{} 폴더를 열었어요", folder.name()).into()),
        other => change_game(pack, other),
    }
}

impl Source for Sample {
    fn pack(&self, id: &str) -> Arc<Pack> {
        self.packs[self.place(id)].clone()
    }

    fn offers(&self, _: &str, kind: Kind) -> Arc<Offers> {
        let all = match kind {
            Kind::Mods => &self.offers.mods,
            Kind::Shaders => &self.offers.shaders,
            Kind::ResourcePacks => &self.offers.resource_packs,
            Kind::DataPacks => &self.offers.data_packs,
        };
        let has = |name: &str| name.to_lowercase().contains(&self.words);
        let site = self.site.unwrap_or_default();
        let why = self.why.filter(|_| site == Site::CurseForge);
        let found = all
            .iter()
            .filter(|offer| why.is_none() && (has(&offer.name) || has(&offer.author)));
        Arc::new(Offers {
            site,
            has_choice: self.site.is_some(),
            list: found.cloned().collect(),
            state: why.map_or(State::Here, |_| State::Failed),
            why,
        })
    }

    fn choices(&self, _: &str) -> Arc<Choices> {
        self.choices.clone()
    }

    fn can(&self) -> Can {
        Can {
            choose: true,
            check: true,
            translate: true,
            translate_mod: true,
            translate_map: true,
            make_shortcut: true,
        }
    }

    fn versions(&self, id: &str) -> Arc<Versions> {
        Arc::new(self.versions.versions(&self.pack(id)))
    }

    fn plan(&self, id: &str, version: &str) -> Planned {
        if let Some(far) = &self.versions.looking {
            return Planned::Looking(far.clone());
        }
        let plan = self.versions.plan(&self.pack(id), version);
        plan.map_or_else(Planned::default, |plan| Planned::Here(Arc::new(plan)))
    }

    fn act(&mut self, id: &str, act: Act) -> Option<SharedString> {
        match act {
            Act::Add(kind, offer) => self.add(id, kind, &offer),
            Act::FindOffers(_, words) => {
                self.words = words.trim().to_lowercase();
                None
            }
            Act::FindOn(site, _, words) => {
                (self.site, self.words) = (Some(site), words.trim().to_lowercase());
                None
            }
            Act::FindVersions
            | Act::LookIntoVersion(_)
            | Act::PlanVersion(_)
            | Act::StopPlanning
            | Act::ChangeVersion { .. }
            | Act::CancelChange
            | Act::RetryChange
            | Act::TakeBackChange(_)
            | Act::EndChange
            | Act::LookAtFile(_)
            | Act::ForgetFile
            | Act::InstallFile => {
                let place = self.place(id);
                self.versions
                    .act(Arc::make_mut(&mut self.packs[place]), act)
            }
            other => change_content(self.pack_mut(id), other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropped_files_are_added_by_their_names() {
        let mut sample = Sample::default();
        let files = |names: &[&str]| names.iter().map(PathBuf::from).collect();
        let act = Act::AddFiles(
            Kind::Mods,
            files(&["/tmp/jei-1.20.1.jar", "/tmp/notes.txt"]),
        );
        let said = sample.act(CRAFT, act).unwrap();
        assert_eq!(said, "jei-1.20.1 더했어요");
        assert_eq!(sample.pack(CRAFT).mods[0].name, "jei-1.20.1");
        assert_eq!(sample.pack(CRAFT).mods.len(), 399);

        let before = sample.pack(CRAFT).shaders.len();
        let act = Act::AddFiles(Kind::Shaders, files(&["/tmp/jei-1.20.1.jar"]));
        assert_eq!(sample.act(CRAFT, act).unwrap(), ".zip만 더할 수 있어요");
        assert_eq!(sample.pack(CRAFT).shaders.len(), before);
    }

    #[test]
    fn a_mod_updated_alone_goes_back_to_what_the_pack_has() {
        let mut sample = Sample::default();
        sample.with_my_mods();
        let content = |sample: &Sample, id: &str| {
            let pack = sample.pack(PROMINENCE);
            let content = pack.mods.iter().find(|content| content.id == id).unwrap();
            (content.version.clone(), content.pack_version.clone())
        };
        sample.act(PROMINENCE, Act::Update("emi".into()));
        assert_eq!(
            content(&sample, "emi"),
            ("1.1.18".into(), Some("1.1.12".into()))
        );
        sample.act(PROMINENCE, Act::BackToPack("emi".into()));
        assert_eq!(content(&sample, "emi"), ("1.1.12".into(), None));
        // What the person added has nothing to go back to.
        sample.act(PROMINENCE, Act::Update("iris".into()));
        assert_eq!(content(&sample, "iris"), ("1.7.5".into(), None));
    }

    #[test]
    fn a_world_thrown_away_comes_back() {
        let mut sample = Sample::default();
        let world = sample.pack(PROMINENCE).worlds[1].clone();
        sample.act(PROMINENCE, Act::RemoveWorld(world.id.clone()));
        assert!(!sample.pack(PROMINENCE).worlds.contains(&world));
        sample.act(PROMINENCE, Act::UndoRemoveWorld);
        assert!(sample.pack(PROMINENCE).worlds.contains(&world));
        assert_eq!(sample.pack(PROMINENCE).removed_world, None);
    }
}
