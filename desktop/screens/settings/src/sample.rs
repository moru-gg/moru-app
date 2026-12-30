//! The design's data. What is done changes it at once.

use std::{sync::Arc, time::Duration};

use gpui::SharedString;
use moru_frame::{
    Both,
    starting::{Frame, Rule, Ways},
};

use crate::data::{
    Act, Also, Budget, Care, Computer, Elsewhere, Files, Game, Here, Java, Moving, Names, Ours,
    Own, OwnMemory, Program, Room, Settings, Source, Speech, Thing, Thrown, Translating, Trash,
    Tried, Use,
};

const GB: u32 = 1024;

pub struct Sample {
    settings: Arc<Settings>,
}

impl Default for Sample {
    fn default() -> Self {
        Self {
            settings: Arc::new(settings()),
        }
    }
}

fn both(ko: &'static str, en: &'static str) -> Both {
    Both {
        ko: ko.into(),
        en: en.into(),
    }
}

/// `5.1` of it, in bytes.
fn gigabytes(count: f64) -> u64 {
    (count * f64::from(1 << 30)) as u64
}

fn here(program: &'static str, name: &'static str) -> Here {
    Here {
        program: program.into(),
        name: name.into(),
        is_used: false,
        is_narrow: false,
        is_pointed_out: false,
        tried: None,
    }
}

fn ours(version: &'static str) -> Ours {
    Ours::Here {
        program: format!(r"C:\Users\Moru\moru\java\{version}\bin\javaw.exe").into(),
        version: version.into(),
        tried: None,
    }
}

const ADOPTIUM: &str = r"C:\Program Files\Eclipse Adoptium\jdk-21.0.4.7-hotspot\bin\javaw.exe";
const ORACLE: &str = r"C:\Program Files\Java\jre1.8.0_421\bin\javaw.exe";

fn java() -> Java {
    let of = |number, versions: (&'static str, &'static str), ours, others| Use {
        number,
        versions: (versions.0.into(), versions.1.into()),
        ours,
        uses_ours: true,
        others,
        is_gone: false,
    };
    let adoptium = here(ADOPTIUM, "Eclipse Adoptium 21.0.4");
    let gamma = here(
        r"C:\Users\Moru\curseforge\minecraft\Install\runtime\java-runtime-gamma\bin\javaw.exe",
        "Microsoft 17.0.15",
    );
    let oracle = Here {
        is_used: true,
        ..here(ORACLE, "Oracle 8u421")
    };
    let narrow = Here {
        is_narrow: true,
        ..here(
            r"C:\Program Files (x86)\Java\jre1.8.0_51\bin\javaw.exe",
            "Oracle 8u51",
        )
    };
    Java {
        uses: [
            of(25, ("26.1", ""), Ours::Not, Vec::new()),
            of(21, ("1.20.5", "1.21.11"), ours("21.0.13"), vec![adoptium]),
            of(17, ("1.18", "1.20.4"), ours("17.0.21"), vec![gamma]),
            of(16, ("1.17", "1.17.1"), Ours::Not, Vec::new()),
            Use {
                uses_ours: false,
                ..of(8, ("", "1.16.5"), Ours::Not, vec![oracle, narrow])
            },
        ]
        .into(),
        is_looking: false,
    }
}

fn elsewhere(name: &'static str, packs: usize, folder: &'static str) -> Elsewhere {
    Elsewhere {
        name: name.into(),
        packs,
        folder: folder.into(),
        pointed_out: None,
    }
}

fn trash() -> Trash {
    let of = |id: &'static str, name: &'static str, what, size, ago| Thrown {
        id: id.into(),
        name: name.into(),
        what,
        bytes: gigabytes(size),
        ago,
    };
    let world = |pack: &'static str, is_pack_here| Thing::World {
        pack: pack.into(),
        is_pack_here,
    };
    const DAY: u32 = 24 * 60;
    let craft = "Craft to Exile 2";
    let things = [
        of("1", "북쪽 마을", world("COBBLEVERSE", true), 0.2, 40),
        of("2", craft, Thing::Pack { worlds: 3 }, 1.9, DAY + 60),
        of("3", "하드코어 2회차", world(craft, false), 0.1, 3 * DAY),
        of(
            "5",
            "Prominence II",
            Thing::Translation { by_hand: 12 },
            0.01,
            5 * DAY,
        ),
        of(
            "4",
            "Fabulously Optimized",
            Thing::Pack { worlds: 0 },
            0.3,
            12 * DAY,
        ),
    ];
    Trash {
        things: things.into(),
        files: (14, gigabytes(0.1)),
        is_emptying: false,
    }
}

fn advanced() -> crate::data::Advanced {
    use crate::data::{Advanced, Assignment, Billing, Model, Role};
    let models: Arc<[Model]> = [
        (
            "openai-codex/gpt-6-luna",
            "GPT-6 Luna",
            "ChatGPT",
            Billing::Plan,
        ),
        (
            "openai-codex/gpt-6.1-terra",
            "GPT-6.1 Terra",
            "ChatGPT",
            Billing::Plan,
        ),
        (
            "openai/gpt-6.1-terra",
            "GPT-6.1 Terra",
            "OpenAI",
            Billing::Usage,
        ),
        (
            "google/gemini-3.8-flash",
            "Gemini 3.8 Flash",
            "Google Gemini",
            Billing::Usage,
        ),
    ]
    .map(|(id, name, ai, billing)| Model {
        id: id.into(),
        name: name.into(),
        ai: ai.into(),
        billing,
        connected: true,
        sees: true,
        efforts: ["low", "medium", "high"].map(Into::into).into(),
    })
    .into();
    let roles = Role::ALL
        .map(|role| Assignment {
            role,
            named: None,
            default: Some(models[usize::from(role != Role::Translate)].id.clone()),
            missing: false,
            effort: None,
            fallbacks: Vec::new(),
        })
        .into();
    Advanced {
        roles,
        models,
        ..Advanced::default()
    }
}

fn settings() -> Settings {
    Settings {
        game: Game {
            memory: None,
            least_memory: None,
            automatic: Some((6 * GB, 10 * GB)),
            computer: Some(Computer {
                memory: 32 * GB,
                spare: 12 * GB,
            }),
            ways: Ways {
                java_args: Rule::of_all("-XX:+UseZGC -XX:+ZGenerational".into()),
                variables: Rule::of_all(
                    [("__GL_THREADED_OPTIMIZATIONS".into(), "1".into())].into(),
                ),
                is_official: true,
                ..Ways::default()
            },
            closes_moru: true,
            puts_mangchi: Some(false),
            own: [Own {
                id: "prominence-2".into(),
                name: "Prominence II: Hasturian Era".into(),
                icon: Some("art/prominence-2-fabric-icon.webp".into()),
                memory: None,
                others: vec![Also::Window],
            }]
            .into(),
        },
        java: java(),
        shows_all: false,
        translating: Some(Translating {
            into: Some(0),
            languages: [
                both("한국어", "Korean"),
                both("영어", "English"),
                both("일본어", "Japanese"),
                both("중국어(간체)", "Simplified Chinese"),
            ]
            .into(),
            ai: Some("GPT-6 Luna".into()),
            care: Care::Even,
            speech: Some(Speech::Automatic),
            names: Names::Automatic,
            budget: Budget {
                limit: None,
                bounds: (100, 1_608_000),
                first: 5_000,
            },
            looks_first: true,
            puts_in: true,
            goes_on: true,
            shares: false,
            is_named: false,
            share_mods: true,
            propose_terms: true,
            report_errors: true,
            report_untranslatable: true,
            skips: Arc::default(),
        }),
        advanced: advanced(),
        files: Files {
            translations: Some(r"C:\Users\Moru\AppData\Local\gg.moru.app".into()),
            folder: r"C:\Users\Moru\moru".into(),
            room: Some(Room {
                packs: gigabytes(5.1),
                shared: gigabytes(3.9),
                spare: gigabytes(1.2),
                free: gigabytes(71.4),
            }),
            launchers: [
                elsewhere(
                    "CurseForge",
                    18,
                    r"C:\Users\Moru\curseforge\minecraft\Instances",
                ),
                elsewhere(
                    "Prism Launcher",
                    3,
                    r"C:\Users\Moru\AppData\Roaming\PrismLauncher\instances",
                ),
                elsewhere(
                    "Modrinth App",
                    6,
                    r"C:\Users\Moru\AppData\Roaming\ModrinthApp\profiles",
                ),
            ]
            .into(),
            trash: Some(trash()),
            ..Files::default()
        },
        program: Program {
            version: "3.0.0-beta.1".into(),
            notifies: Some(true),
            logs: r"C:\Users\Moru\moru\moru.log".into(),
            newest: Some("3.0.0-beta.2".into()),
            is_newest: false,
            is_renewing: false,
        },
    }
}

impl Sample {
    pub fn change(&mut self, change: impl FnOnce(&mut Settings)) {
        change(Arc::make_mut(&mut self.settings));
    }

    pub fn unfold(&mut self) {
        self.change(|settings| settings.shows_all = true);
    }

    /// Somebody has set everything that experts can set.
    pub fn set_all(&mut self) {
        self.unfold();
        self.change(|settings| {
            let game = &mut settings.game;
            game.memory = Some(16 * GB);
            game.ways.window.usual = Frame::Size(1600, 900);
            game.ways.before.usual = "git -C \"$INST_MC_DIR\" pull".into();
            game.ways.after.usual = r"robocopy saves D:\백업\saves /MIR".into();
            game.own = [
                Own {
                    memory: Some(OwnMemory::Megabytes(12 * GB)),
                    others: vec![Also::Window, Also::Arguments],
                    ..game.own[0].clone()
                },
                Own {
                    id: "cobbleverse".into(),
                    name: "COBBLEVERSE - Pokemon Adventure [Cobblemon]".into(),
                    icon: None,
                    memory: Some(OwnMemory::ByMods),
                    others: vec![Also::Java],
                },
            ]
            .into();
        });
    }

    /// The first with this program, whatever it is used for.
    fn at(&mut self, program: &str, change: impl FnOnce(&mut Option<Tried>)) {
        self.change(|settings| {
            for of in Arc::make_mut(&mut settings.java.uses) {
                let ours = match &mut of.ours {
                    Ours::Here { program, tried, .. } => Some((&*program, tried)),
                    _ => None,
                };
                let others = of.others.iter_mut();
                let others = others.map(|one| (&one.program, &mut one.tried));
                let mut all = ours.into_iter().chain(others);
                if let Some((_, tried)) = all.find(|(known, _)| **known == program) {
                    return change(tried);
                }
            }
        });
    }

    fn of(&mut self, number: u32, change: impl FnOnce(&mut Use)) {
        self.change(|settings| {
            let mut all = Arc::make_mut(&mut settings.java.uses).iter_mut();
            if let Some(of) = all.find(|of| of.number == number) {
                change(of);
            }
        });
    }

    /// One starts, another doesn't, and one is gone that was chosen.
    pub fn try_two(&mut self) {
        self.at(ADOPTIUM, |tried| {
            *tried = Some(Tried::Runs(Duration::from_millis(210)))
        });
        self.at(ORACLE, |tried| {
            *tried = Some(Tried::Fails("Unrecognized VM option 'UseZGC'".into()))
        });
        self.of(17, |of| of.is_gone = true);
    }
}

impl Source for Sample {
    fn settings(&self) -> Arc<Settings> {
        self.settings.clone()
    }

    fn act(&mut self, act: Act) -> Option<SharedString> {
        match act {
            Act::UseJava(number, program) => self.of(number, |of| {
                of.uses_ours = program.is_none();
                for one in &mut of.others {
                    one.is_used = Some(&one.program) == program.as_ref();
                }
            }),
            Act::TryJava(program) => self.at(&program, |tried| {
                *tried = Some(Tried::Runs(Duration::from_millis(210)));
            }),
            Act::GetJava(number) => self.of(number, |of| of.ours = Ours::Coming(54)),
            Act::StopGettingJava(number) => self.of(number, |of| of.ours = Ours::Not),
            Act::MoveFolder(to) => self.change(|settings| {
                settings.files.moving = Some(Moving {
                    to: to.to_string_lossy().into_owned().into(),
                    done: Some(62),
                });
            }),
            act => self.change(|settings| done(settings, act)),
        }
        None
    }
}

fn done(settings: &mut Settings, act: Act) {
    let (game, files) = (&mut settings.game, &mut settings.files);
    match act {
        Act::SetMemory(memory) => game.memory = memory,
        Act::SetLeastMemory(least) => game.least_memory = least,
        Act::Start(way) => game.ways.change(way),
        Act::CloseMoru(closes) => game.closes_moru = closes,
        Act::PutMangchi(unasked) => game.puts_mangchi = Some(unasked),
        Act::ShowAll(all) => settings.shows_all = all,
        Act::StopMoving => files.moving = None,
        Act::SetSpeed(speed) => files.limits.speed = speed,
        Act::SetAtOnce(count) => files.limits.at_once = count,
        Act::Notify(on) => settings.program.notifies = Some(on),
        Act::SetRole(role, model) => {
            let roles = Arc::make_mut(&mut settings.advanced.roles);
            if let Some(assignment) = roles.iter_mut().find(|assignment| assignment.role == role) {
                assignment.named = model;
                assignment.effort = None;
                assignment.fallbacks.clear();
                assignment.missing = false;
            }
        }
        Act::SetRoleEffort(role, effort) => {
            let roles = Arc::make_mut(&mut settings.advanced.roles);
            if let Some(assignment) = roles.iter_mut().find(|assignment| assignment.role == role) {
                assignment.effort = effort;
            }
        }
        Act::SetFallbacks(role, models) => {
            let roles = Arc::make_mut(&mut settings.advanced.roles);
            if let Some(assignment) = roles.iter_mut().find(|assignment| assignment.role == role) {
                assignment.fallbacks = models;
            }
        }
        Act::ResetRoles => {
            for assignment in Arc::make_mut(&mut settings.advanced.roles) {
                assignment.named = None;
                assignment.effort = None;
                assignment.fallbacks.clear();
                assignment.missing = false;
            }
        }
        Act::Tune(change) => settings.advanced.tuning.change(change),
        Act::ResetTuning => settings.advanced.tuning = crate::data::Tuning::default(),
        Act::FreeUp => {
            if let Some(room) = &mut files.room {
                (room.free, room.spare) = (room.free + room.spare, 0);
            }
        }
        Act::EmptyTrash => files.trash = Some(Trash::default()),
        Act::BringBack(id) => {
            if let Some(trash) = &mut files.trash {
                let left = trash.things.iter().filter(|one| one.id != id);
                trash.things = left.cloned().collect();
            }
        }
        act => {
            if let Some(translating) = &mut settings.translating {
                translate(translating, act);
            }
        }
    }
}

fn translate(now: &mut Translating, act: Act) {
    match act {
        Act::TranslateInto(into) => now.into = Some(into),
        Act::TranslateWith(care) => now.care = care,
        Act::Speak(speech) => now.speech = Some(speech),
        Act::WriteNames(names) => now.names = names,
        Act::SetBudget(limit) => now.budget.limit = limit,
        Act::LookFirst(on) => now.looks_first = on,
        Act::PutIn(on) => now.puts_in = on,
        Act::GoOn(on) => now.goes_on = on,
        Act::Share(on) => now.shares = on,
        Act::ShareMods(on) => now.share_mods = on,
        Act::ProposeTerms(on) => now.propose_terms = on,
        Act::ReportErrors(on) => now.report_errors = on,
        Act::ReportUntranslatable(on) => now.report_untranslatable = on,
        Act::Skip(id) => now.skips = now.skips.iter().cloned().chain([id]).collect(),
        Act::SkipNoMore(id) => {
            now.skips = now
                .skips
                .iter()
                .filter(|one| **one != id)
                .cloned()
                .collect()
        }
        // The others reach out of the program.
        _ => {}
    }
}
