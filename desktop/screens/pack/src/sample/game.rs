//! What the drawing has of the game and its worlds.

use gpui::SharedString;
use moru_frame::{Far, Now};

use super::{COBBLEVERSE, PROMINENCE, Sample, translation::change_translation};
use crate::data::{
    Act, Backup, Backups, Game, Gift, Given, Opens, Pack, Played, Screenshot, Trouble, Was, World,
    WorldWork,
};

fn photo(picture: &'static str, name: &'static str, date: &'static str) -> Screenshot {
    Screenshot {
        picture: picture.into(),
        name: Some(name.into()),
        date: date.into(),
    }
}

impl Sample {
    /// The pack of all pictures on this side, played for as long as its worlds were.
    pub fn played(&mut self) -> &mut Pack {
        let pack = self.pack_mut(PROMINENCE);
        pack.played_for = Some(61 * 60);
        pack.last_played = Some(Played::Ago(120));
        pack.translated = Some(38);
        pack.worlds[2].name = "Sunken Citadel".into();
        pack.servers.truncate(1);
        pack.servers[0].address = "moru.play".into();
        pack.screenshots = vec![
            photo(
                "art/prominence-2-moru-hero.webp",
                "대성당 입구",
                "2026-12-25",
            ),
            photo(
                "art/landscapes-reimagined-genesis-hero.webp",
                "마을 전경",
                "2026-12-22",
            ),
        ];
        pack
    }

    /// The one somebody has shared a translation of, as it is for whoever comes to play. `by_mod`: moru's own mod shows that.
    pub fn offered(&mut self, by_mod: bool) -> &mut Pack {
        let world = World {
            name: "첫 모험".into(),
            size_mb: 236,
            played: 860,
            last_played: Some(Played::Ago(26)),
            backups: 0,
            is_kept: false,
            ..self.pack_mut(PROMINENCE).worlds[0].clone()
        };
        let pack = self.pack_mut(COBBLEVERSE);
        pack.gift = Some(Gift::Offered(Given {
            by: None,
            version: pack.version.clone(),
            fits: true,
            lines: Some(40_446),
            works: None,
            by_mod,
        }));
        (pack.played_for, pack.last_played) = (Some(world.played), world.last_played);
        pack.worlds = vec![world];
        pack.screenshots = vec![
            photo(
                "art/cobbleverse-moru-hero.webp",
                "온천 오두막",
                "2026-12-25",
            ),
            photo("art/cobbleverse-scene.webp", "리그 경기장", "2026-12-23"),
        ];
        pack
    }

    /// Its mods load, which took 1:12 the last time.
    pub fn starting() -> Game {
        Game::Starting(Some(Far {
            percent: 57,
            since: Some((41, Some(72))),
            now: Some(Now::Loading(Some(302), 465)),
            ..Far::default()
        }))
    }

    /// Files come that it can't start without.
    pub fn getting() -> Game {
        Game::Starting(Some(Far {
            percent: 6,
            megabytes: Some((113, 1878)),
            speed: Some(9.8),
            left: Some(180),
            now: Some(Now::Java),
            since: None,
        }))
    }

    pub fn running() -> Game {
        Game::Running {
            since: "03:07".into(),
            memory: Some((6.8, 10)),
        }
    }

    pub fn crashed(trouble: Trouble) -> Game {
        Game::Crashed {
            trouble,
            log: include_str!("../../fixtures/crash.log").trim_end().into(),
            seeks: false,
        }
    }

    /// As many backups of a world, one every other day after the first three.
    pub fn backups(count: u32, version: &SharedString) -> Vec<Backup> {
        const FIRST: [(&str, u32, u32); 3] = [
            ("2026-12-26 16:30", 412, 2040),
            ("2026-12-22 21:08", 379, 1760),
            ("2026-12-16 10:45", 296, 1220),
        ];
        let backup = |ix: u32| {
            let last = FIRST.len() as u32 - 1;
            let (made, size, played) = FIRST[ix.min(last) as usize];
            let earlier = ix.saturating_sub(last);
            let made = match earlier * 2 {
                0 => made.into(),
                days @ ..16 => format!("2026-12-{:02} 10:45", 16 - days).into(),
                days @ ..46 => format!("2026-11-{:02} 10:45", 46 - days).into(),
                days => format!("2026-10-{:02} 10:45", 77 - days).into(),
            };
            Backup {
                id: format!("backup-{ix}").into(),
                made,
                size_mb: size * (30 - earlier) / 30,
                was: Some(Was {
                    played: played * (30 - earlier) / 30,
                    game: Some(version.clone()),
                    opens: Opens::AsItIs,
                }),
                is_now: false,
            }
        };
        (0..count).map(backup).collect()
    }

    pub fn not_a_world() -> WorldWork {
        WorldWork::NotAWorld {
            details: "archive: adventure-map-pack.zip (missing level.dat at root or 1st subfolder)"
                .into(),
        }
    }
}

pub(super) fn change_game(pack: &mut Pack, act: Act) -> Option<SharedString> {
    match act {
        Act::Play | Act::FixAndPlay => pack.game = Sample::starting(),
        Act::PlayIn(id) => {
            let worlds = pack.worlds.iter().map(|world| (&world.id, &world.name));
            let servers = pack.servers.iter().map(|server| (&server.id, &server.name));
            let mut places = worlds.chain(servers);
            let place = places.find(|(found, _)| **found == id);
            pack.place = place.map(|(_, name)| name.clone());
            pack.game = Sample::starting();
        }
        Act::StopGame | Act::ForceStop => (pack.game, pack.closing) = (Game::Off, None),
        Act::PlayOfficially => pack.game = Game::HandedOver,
        Act::GetLauncher | Act::SignIn | Act::OpenPage(_) => {}
        other => return change_worlds(pack, other),
    }
    None
}

fn change_worlds(pack: &mut Pack, act: Act) -> Option<SharedString> {
    let said = |words: &'static str| Some(SharedString::new_static(words));
    let place =
        |pack: &Pack, id: &SharedString| pack.worlds.iter().position(|world| world.id == *id);
    match act {
        Act::ImportWorld(path) => {
            let name = path.file_stem()?.to_string_lossy();
            pack.world_work = WorldWork::None;
            Some(format!("{name} 가져왔어요").into())
        }
        Act::TranslateMap(id) => {
            let world = &pack.worlds[place(pack, &id)?];
            Some(format!("{} 맵 번역 열기", world.name).into())
        }
        Act::BackUp(id) => {
            let world = &pack.worlds[place(pack, &id)?];
            pack.world_work = WorldWork::BackingUp {
                worlds: vec![world.name.clone()],
                done_mb: 0,
                total_mb: world.size_mb,
            };
            None
        }
        Act::StopBackup => {
            pack.world_work = WorldWork::None;
            None
        }
        Act::LookAtBackups(id) => {
            let world = &pack.worlds[place(pack, &id)?];
            let known = pack.backups.take().filter(|backups| backups.world == id);
            pack.backups = known.or(Some(Backups {
                world: id,
                all: Some(Sample::backups(world.backups, &pack.minecraft)),
            }));
            None
        }
        Act::Restore(id) => {
            let backups = pack.backups.as_ref()?;
            let backup = backups
                .all
                .as_ref()?
                .iter()
                .find(|backup| backup.id == id)?;
            let made = backup.made.clone();
            pack.world_work = WorldWork::Restoring {
                worlds: vec![pack.worlds[place(pack, &backups.world)?].name.clone()],
                made,
            };
            None
        }
        Act::DuplicateWorld(id) => {
            let mut world = pack.worlds[place(pack, &id)?].clone();
            let words = format!("{} 복사했어요", world.name).into();
            world.id = format!("{}-{}", world.id, pack.worlds.len()).into();
            world.name = format!("{} (복사본)", world.name).into();
            world.last_played = Some(Played::Ago(0));
            pack.worlds.push(world);
            Some(words)
        }
        Act::RemoveWorld(id) => {
            pack.removed_world = Some(pack.worlds.remove(place(pack, &id)?));
            None
        }
        Act::UndoRemoveWorld => {
            pack.worlds.push(pack.removed_world.take()?);
            said("월드를 되돌렸어요")
        }
        other => change_translation(pack, other),
    }
}
