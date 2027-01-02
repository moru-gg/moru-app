//! The screen with all settings: what it shows, and what is done on it.

use std::{
    collections::BTreeMap,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock},
};

use gpui::{App, Context, Entity, SharedString};
use moru_core::scanner::normalize_mod_id;
use moru_frame::{
    Desk, Language, Section, is_korean,
    starting::{Rule, Way, Ways},
    words::language,
};
use moru_launcher::{Error, Instance, JAVAS, Limits, Theirs};
use moru_settings::data::{
    self, Act, Also, Budget, Care, Computer, Elsewhere, Files, Game, Here, Java, Moving, Names,
    Ours, Own, OwnMemory, Program, Room, Settings, Source, Speech, Translating, Tried, Use,
};
use moru_translate::{
    Preset,
    prompt::{SpeechLevel, TermStyle},
};
use moru_workbench::{figures, words::LANGUAGES_OF_THE_GAME};
use serde_json::{Value, json};
use translator::MAX_BUDGET_USD;

use super::{
    javas::{self, called, number_for, version_of},
    ways::{frame_of, kept_variables, named, shown_variables, window_of},
};
use crate::{
    Ask, Changed, Engine, Progress, Shows, connect, log_files, show_folder, words,
    workbench::ai_name,
};

const MB: u64 = 1 << 20;

pub fn settings(engine: &Entity<Engine>, cx: &mut App) -> Entity<Desk<dyn Source>> {
    let of = &[
        Changed::Settings,
        Changed::Packs,
        Changed::Games,
        Changed::Work,
        Changed::Elsewhere,
        Changed::Newest,
        Changed::Accounts,
    ];
    connect::<dyn Source, _>(engine, cx, of, shown, |shows, ask| {
        Box::new(Shown { shows, ask })
    })
}

struct Shown {
    shows: Shows<Settings>,
    ask: Ask,
}

impl Source for Shown {
    fn settings(&self) -> Arc<Settings> {
        self.shows.now()
    }

    fn act(&mut self, act: Act) -> Option<SharedString> {
        self.ask
            .of(move |engine, cx| engine.act_on_settings(act, cx));
        None
    }
}

fn shown(engine: &Engine, cx: &App) -> Settings {
    Settings {
        game: game(engine, cx),
        java: java(engine, cx),
        shows_all: engine.settings.now().shows_all,
        translating: translating(engine, cx),
        advanced: super::advanced::shown(engine),
        files: files(engine),
        program: program(engine),
    }
}

fn game(engine: &Engine, cx: &App) -> Game {
    let defaults = engine.defaults();
    let packs = engine.packs().iter();
    let own = packs.filter_map(|pack| own(&pack.record, pack.look.icon.as_ref()));
    Game {
        memory: defaults.memory_mb,
        least_memory: defaults.least_memory_mb,
        automatic: engine.automatic_memory(),
        computer: engine.computer().map(|computer| Computer {
            memory: computer.memory_mb,
            spare: computer.spare_mb,
        }),
        ways: Ways {
            window: Rule::of_all(frame_of(defaults.window)),
            java_args: Rule::of_all(line_of(&defaults.java_args).into()),
            before: Rule::of_all(defaults.before.clone().into()),
            after: Rule::of_all(defaults.after.clone().into()),
            variables: Rule::of_all(shown_variables(&defaults.variables)),
            args_trouble: engine.args_trouble(),
            is_official: engine.who_plays(None).is_none(),
            is_of_pack: false,
        },
        closes_moru: !engine.keeps_window(),
        puts_mangchi: engine.puts_unasked(cx),
        own: own.collect(),
    }
}

/// None for a pack that goes by what all packs do.
fn own(record: &Instance, icon: Option<&SharedString>) -> Option<Own> {
    let all = [
        (record.window.is_some(), Also::Window),
        (record.java.is_some(), Also::Java),
        (record.own_java_args.is_some(), Also::Arguments),
        (record.before.is_some(), Also::Before),
        (record.after.is_some(), Also::After),
        (record.variables.is_some(), Also::Variables),
    ];
    let others = all.into_iter();
    let others: Vec<_> = others
        .filter_map(|(is_own, what)| is_own.then_some(what))
        .collect();
    let by_mods = record.memory_by_mods.then_some(OwnMemory::ByMods);
    let memory = record.memory_mb.map(OwnMemory::Megabytes).or(by_mods);
    (!others.is_empty() || memory.is_some()).then(|| Own {
        id: record.id.clone().into(),
        name: record.name.clone().into(),
        icon: icon.cloned(),
        memory,
        others,
    })
}

fn java(engine: &Engine, cx: &App) -> Java {
    let defaults = engine.defaults();
    let uses = JAVAS.iter().map(|(number, first, last)| {
        let chosen = defaults.javas.get(number);
        let is_here = chosen.is_some_and(|program| {
            engine.java_at(program).is_some() || engine.is_unnamed_java(program)
        });
        let unnamed = engine.unnamed_javas(*number).map(|program| Here {
            program: program.to_string_lossy().into_owned().into(),
            name: named(program),
            is_used: chosen.is_some_and(|chosen| chosen == program),
            is_narrow: false,
            is_pointed_out: false,
            tried: tried(engine, program, cx),
        });
        let others = engine
            .found_javas()
            .filter(|java| number_for(java.major) == Some(*number))
            .map(|java| Here {
                program: java.program.to_string_lossy().into_owned().into(),
                name: called(java),
                is_used: chosen == Some(&java.program),
                is_narrow: java.is_32_bit,
                is_pointed_out: engine.is_pointed_out(&java.program),
                tried: tried(engine, &java.program, cx),
            });
        Use {
            number: *number,
            versions: ((*first).into(), (*last).into()),
            ours: ours(engine, *number, cx),
            uses_ours: !is_here,
            others: others.chain(unnamed).collect(),
            is_gone: chosen.is_some() && !is_here && engine.knows_javas(),
        }
    });
    Java {
        uses: uses.collect(),
        is_looking: engine.is_looking_for_javas(),
    }
}

fn ours(engine: &Engine, number: u32, cx: &App) -> Ours {
    if let Some(job) = engine.coming_java(number)
        && matches!(job.progress, Progress::Waiting | Progress::Active)
    {
        return Ours::Coming(job.far.percent);
    }
    let mut runtimes = engine.runtimes().iter();
    match runtimes.find(|runtime| runtime.java.major == number) {
        Some(runtime) => Ours::Here {
            program: runtime.java.program.to_string_lossy().into_owned().into(),
            version: version_of(&runtime.java.version).into(),
            tried: tried(engine, &runtime.java.program, cx),
        },
        None => Ours::Not,
    }
}

fn tried(engine: &Engine, program: &Path, cx: &App) -> Option<Tried> {
    Some(match engine.tried_java(program)? {
        javas::Tried::Now => Tried::Now,
        javas::Tried::Runs(took) => Tried::Runs(*took),
        javas::Tried::Fails(error) => Tried::Fails(match &**error {
            Error::JavaRefused { said } => said.clone().into(),
            error => words::why(error, cx),
        }),
    })
}

/// Only this one has more than one way to speak to somebody.
const KOREAN: &str = "ko_kr";

fn translating(engine: &Engine, cx: &App) -> Option<Translating> {
    let now = engine.translator_settings()?;
    // Nobody has said it yet: then it is what the program speaks.
    let into = match (now.target.as_str(), is_korean(cx)) {
        ("", true) => KOREAN,
        ("", false) => "en_us",
        (into, _) => into,
    };
    let languages = LANGUAGES_OF_THE_GAME.iter();
    let ways = &now.translation;
    let ai = engine.used_ai();
    Some(Translating {
        into: languages.clone().position(|(code, _)| *code == into),
        languages: languages.map(|(_, name)| (*name).into()).collect(),
        ai: ai.map(|ai| engine.model_of(ai).unwrap_or_else(|| ai_name(ai))),
        care: match now.preset {
            Preset::Quick => Care::Fast,
            Preset::Balanced => Care::Even,
            Preset::Best => Care::Best,
        },
        speech: (into == KOREAN).then_some(match ways.speech_level {
            SpeechLevel::Auto => Speech::Automatic,
            SpeechLevel::Polite => Speech::Polite,
            SpeechLevel::Banmal => Speech::Casual,
            SpeechLevel::Hage => Speech::Familiar,
        }),
        names: match ways.term_style {
            TermStyle::Auto => Names::Automatic,
            TermStyle::Translate => Names::Meaning,
            TermStyle::Transliterate => Names::Sound,
        },
        budget: budget(ways.budget_usd, language(cx)),
        looks_first: now.check_existing,
        puts_in: now.auto_apply,
        goes_on: ways.auto_resume,
        shares: now.auto_upload,
        is_named: engine.site_account().is_some(),
        share_mods: now.share_mods,
        propose_terms: now.propose_terms,
        report_errors: now.report_errors,
        report_untranslatable: now.report_untranslatable,
        skips: ways.skip_mods.iter().map(|id| id.clone().into()).collect(),
    })
}

/// Said and set in the money that prices are said in, and kept in what they are paid in.
fn budget(usd: Option<f64>, language: Language) -> Budget {
    let most = figures::typed(MAX_BUDGET_USD, language);
    let (least, first) = match language {
        Language::Korean => (100, 5_000),
        Language::English => (1, 5),
    };
    Budget {
        limit: usd.map(|usd| figures::typed(usd, language)),
        bounds: (least, most),
        first,
    }
}

fn shown_path(path: &Path) -> SharedString {
    path.to_string_lossy().into_owned().into()
}

/// The folders other launchers have their packs in, and those somebody has pointed out.
fn elsewhere(found: &[Arc<Theirs>], pointed_out: &[PathBuf]) -> Vec<Elsewhere> {
    let mut all: BTreeMap<(&str, &Path), usize> = BTreeMap::new();
    for theirs in found {
        let home = theirs.place.home.as_path();
        let folder = home.parent().unwrap_or(home);
        *all.entry((theirs.place.launcher.name(), folder))
            .or_default() += 1;
    }
    let mut empty: Vec<_> = pointed_out.iter().collect();
    let mut shown: Vec<_> = all
        .into_iter()
        .map(|((name, folder), packs)| {
            // The deepest one is what it was found by.
            let by = pointed_out.iter().filter(|one| folder.starts_with(one));
            let by = by.max_by_key(|one| one.components().count());
            empty.retain(|one| Some(*one) != by);
            Elsewhere {
                name: name.to_owned().into(),
                packs,
                folder: shown_path(folder),
                pointed_out: by.map(|folder| shown_path(folder)),
            }
        })
        .collect();
    shown.extend(empty.into_iter().map(|folder| Elsewhere {
        folder: shown_path(folder),
        pointed_out: Some(shown_path(folder)),
        ..Elsewhere::default()
    }));
    shown
}

fn files(engine: &Engine) -> Files {
    let kept = engine.settings.now();
    Files {
        translations: engine.bench().map(|_| {
            shown_path(&crate::workbench::data_folder(
                engine.launcher.first_root(),
                engine.launcher.root(),
            ))
        }),
        folder: shown_path(engine.launcher.root()),
        room: engine.usage().and_then(|usage| {
            let usage = usage.as_ref().ok()?;
            Some(Room {
                packs: usage.packs,
                shared: usage.shared,
                spare: usage.spare,
                free: usage.free,
            })
        }),
        is_locked: engine.usage().is_some_and(|usage| {
            matches!(
                usage.as_ref().err().map(|error| &**error),
                Some(Error::File { error, .. }) if matches!(
                    error.kind(),
                    ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem
                )
            )
        }),
        is_freeing: engine.is_freeing(),
        moving: engine.moving().map(|moving| Moving {
            to: shown_path(&moving.to),
            done: moving.done.map(|done| done as u8),
        }),
        not_moved: engine.not_moved().cloned(),
        trash: engine.trash(),
        launchers: elsewhere(engine.elsewhere(), &kept.folders).into(),
        limits: data::Limits {
            speed: kept.limits.bytes_a_second.map(|bytes| (bytes / MB) as u32),
            at_once: kept.limits.at_once,
        },
    }
}

/// Where this moru writes down what it does. It stays there as long as it runs.
static LOG: LazyLock<Option<PathBuf>> = LazyLock::new(|| log_files().find(|log| log.is_file()));

fn program(engine: &Engine) -> Program {
    let newest = engine.newest();
    Program {
        version: crate::this_moru(),
        notifies: engine.translator_settings().map(|settings| settings.notify),
        logs: LOG.as_deref().map(shown_path).unwrap_or_default(),
        newest: newest.map(|newest| newest.version.clone()),
        is_newest: engine.is_newest(),
        is_renewing: newest.is_some_and(|newest| newest.is_on),
    }
}

/// How arguments are typed in one line: what has a space in it stands in quotes.
pub(crate) fn line_of(arguments: &[String]) -> String {
    let quoted = arguments.iter().map(|argument| {
        match argument.is_empty() || argument.contains([' ', '"']) {
            true => format!("\"{}\"", argument.replace('"', "\\\"")),
            false => argument.clone(),
        }
    });
    quoted.collect::<Vec<_>>().join(" ")
}

/// And back.
pub(crate) fn arguments_of(line: &str) -> Vec<String> {
    let (mut all, mut now, mut is_quoted) = (Vec::new(), None::<String>, false);
    let mut letters = line.chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            '\\' if letters.peek() == Some(&'"') => {
                letters.next();
                now.get_or_insert_default().push('"');
            }
            '"' => {
                is_quoted = !is_quoted;
                now.get_or_insert_default();
            }
            letter if letter.is_whitespace() && !is_quoted => all.extend(now.take()),
            letter => now.get_or_insert_default().push(letter),
        }
    }
    all.extend(now);
    all
}

impl Engine {
    fn act_on_settings(&mut self, act: Act, cx: &mut Context<Self>) {
        match act {
            Act::Look(Section::Game | Section::Mend(_)) => {
                let packs = self.packs().iter().map(|pack| pack.record.id.clone());
                self.look_into_ways(packs.collect(), cx);
            }
            Act::Look(Section::Java) => self.look_for_javas(false, cx),
            Act::Look(Section::Files) => {
                self.count_room(cx);
                self.look_into_trash(cx);
            }
            Act::Look(Section::Translating | Section::Ais | Section::Program) => {}

            Act::SetMemory(mb) => self.change_defaults(|all| all.memory_mb = mb, cx),
            Act::SetLeastMemory(mb) => self.change_defaults(|all| all.least_memory_mb = mb, cx),
            Act::Start(way) => self.start_all(way, cx),
            Act::CloseMoru(closes) => self.keep_window(!closes, cx),
            Act::PutMangchi(unasked) => self.put_unasked(unasked, cx),
            Act::ShowAll(all) => {
                self.settings.change(|settings| settings.shows_all = all);
                cx.emit(Changed::Settings);
            }

            Act::UseJava(number, program) => self.change_defaults(
                |all| {
                    match program {
                        Some(program) => all.javas.insert(number, PathBuf::from(&*program)),
                        None => all.javas.remove(&number),
                    };
                },
                cx,
            ),
            Act::PointOutJava(file) => self.point_out_java(file, cx),
            Act::ForgetJava(program) => self.forget_java((*program).as_ref(), cx),
            Act::LookForJavas => self.count_javas(cx),
            Act::TryJava(program) => self.try_java(PathBuf::from(&*program), cx),
            Act::GetJava(number) => self.get_java(number, cx),
            Act::StopGettingJava(number) => {
                if let Some(id) = self.coming_java(number).map(|job| job.id) {
                    self.give_up(id, cx);
                }
            }
            Act::RemoveJava(program) => self.remove_java(PathBuf::from(&*program), cx),

            Act::TranslateInto(at) => {
                if let Some((code, _)) = LANGUAGES_OF_THE_GAME.get(at) {
                    self.patch(json!({ "target": code }), cx);
                }
            }
            Act::TranslateWith(care) => {
                let preset = match care {
                    Care::Fast => Preset::Quick,
                    Care::Even => Preset::Balanced,
                    Care::Best => Preset::Best,
                };
                self.patch(json!({ "preset": preset }), cx);
            }
            Act::Speak(speech) => {
                let level = match speech {
                    Speech::Automatic => SpeechLevel::Auto,
                    Speech::Polite => SpeechLevel::Polite,
                    Speech::Casual => SpeechLevel::Banmal,
                    Speech::Familiar => SpeechLevel::Hage,
                };
                self.patch_translation("speech_level", json!(level), cx);
            }
            Act::WriteNames(names) => {
                let style = match names {
                    Names::Automatic => TermStyle::Auto,
                    Names::Meaning => TermStyle::Translate,
                    Names::Sound => TermStyle::Transliterate,
                };
                self.patch_translation("term_style", json!(style), cx);
            }
            Act::SetBudget(typed) => {
                let language = language(cx);
                let usd = typed.map(|typed| figures::limit(typed, language).min(MAX_BUDGET_USD));
                self.patch_translation("budget_usd", json!(usd), cx);
            }
            Act::GoOn(on) => self.patch_translation("auto_resume", json!(on), cx),
            Act::LookFirst(on) => self.patch(json!({ "check_existing": on }), cx),
            Act::PutIn(on) => self.patch(json!({ "auto_apply": on }), cx),
            Act::Share(on) => self.patch(json!({ "auto_upload": on }), cx),
            Act::ShareMods(on) => self.patch(json!({ "share_mods": on }), cx),
            Act::ProposeTerms(on) => self.patch(json!({ "propose_terms": on }), cx),
            Act::ReportErrors(on) => self.patch(json!({ "report_errors": on }), cx),
            Act::ReportUntranslatable(on) => self.patch(json!({ "report_untranslatable": on }), cx),
            Act::LookAdvanced => self.look_at_roles(cx),
            Act::ReconnectModel(model) => self.reconnect_model(model.to_string(), cx),
            Act::SetRole(role, model) => self.set_role(role, model, cx),
            Act::SetRoleEffort(role, effort) => self.set_role_effort(role, effort, cx),
            Act::SetFallbacks(role, models) => self.set_fallbacks(role, models, cx),
            Act::ResetRoles => self.reset_roles(cx),
            Act::Tune(change) => self.tune_translation(change, cx),
            Act::ResetTuning => self.reset_tuning(cx),
            Act::Skip(id) => {
                let same = normalize_mod_id(&id);
                self.change_skips(
                    |all| {
                        if !all.iter().any(|one| normalize_mod_id(one) == same) {
                            all.push(id.into());
                        }
                    },
                    cx,
                );
            }
            Act::SkipNoMore(id) => self.change_skips(|all| all.retain(|one| *one != *id), cx),

            Act::OpenFolder => show_folder(self.launcher.root(), cx),
            Act::OpenTranslations => {
                let (first, now) = (self.launcher.first_root(), self.launcher.root());
                show_folder(&crate::workbench::data_folder(first, now), cx)
            }
            Act::OpenThere(folder) => show_folder((*folder).as_ref(), cx),
            Act::OpenLogs => {
                if let Some(log) = &*LOG {
                    cx.reveal_path(log);
                }
            }
            Act::MoveFolder(to) => self.move_folder(to, cx),
            Act::StopMoving => self.stop_moving(),
            Act::FreeUp => self.make_room(cx),
            Act::BringBack(id) => self.have_back(&id, cx),
            Act::EmptyTrash => self.empty_trash(cx),
            Act::LookIn(folder) => self.look_in(folder, cx),
            Act::ForgetFolder(folder) => self.forget_folder((*folder).as_ref(), cx),
            Act::SetSpeed(megabytes) => {
                let bytes = megabytes.map(|megabytes| u64::from(megabytes) * MB);
                self.limit(|limits| limits.bytes_a_second = bytes, cx);
            }
            Act::SetAtOnce(count) => self.limit(|limits| limits.at_once = count, cx),

            Act::SetLanguage(language) => self.speak(language, cx),
            Act::Notify(on) => self.patch(json!({ "notify": on }), cx),
            Act::Renew => self.renew(cx),
        }
    }

    /// Has all packs started like this that have nothing of their own.
    fn start_all(&mut self, way: Way, cx: &mut Context<Self>) {
        match way {
            Way::Window(frame) => {
                let window = window_of(frame.unwrap_or_default());
                self.change_defaults(|all| all.window = window, cx)
            }
            Way::JavaArgs(line) => self.set_java_args(arguments_of(&line.unwrap_or_default()), cx),
            Way::Before(line) => {
                let line = line.unwrap_or_default();
                self.change_defaults(|all| all.before = line.into(), cx)
            }
            Way::After(line) => {
                let line = line.unwrap_or_default();
                self.change_defaults(|all| all.after = line.into(), cx)
            }
            Way::Variables(all) => {
                let variables = kept_variables(&all.unwrap_or_default());
                self.change_defaults(|all| all.variables = variables, cx)
            }
        }
    }

    fn patch_translation(&mut self, name: &str, value: Value, cx: &mut Context<Self>) {
        self.patch(json!({ "translation": { name: value } }), cx);
    }

    fn change_skips(&mut self, change: impl FnOnce(&mut Vec<String>), cx: &mut Context<Self>) {
        let Some(now) = self.translator_settings() else {
            return;
        };
        let mut all = now.translation.skip_mods.clone();
        change(&mut all);
        self.patch_translation("skip_mods", json!(all), cx);
    }

    /// For what is on its way as well.
    fn limit(&mut self, change: impl FnOnce(&mut Limits), cx: &mut Context<Self>) {
        self.settings
            .change(|settings| change(&mut settings.limits));
        self.launcher.limit(self.settings.now().limits);
        cx.emit(Changed::Settings);
    }

    /// Everything that has been said already is said in this language from now on.
    fn speak(&mut self, language: Language, cx: &mut Context<Self>) {
        let code = match language {
            Language::Korean => "ko",
            Language::English => "en",
        };
        self.settings
            .change(|settings| settings.language = Some(code.to_owned()));
        moru_frame::words::init(language, cx);
        self.patch(json!({ "ui_locale": code }), cx);
        for changed in Changed::ALL {
            cx.emit(changed);
        }
        self.say(moru_frame::words::KEPT.say(cx), cx);
        cx.refresh_windows();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_are_typed_as_in_a_shell() {
        let all = arguments_of(r#"-Xss2M  -Dname="two words" -Dq=\"a ""#);
        assert_eq!(all, ["-Xss2M", "-Dname=two words", "-Dq=\"a", ""]);
        assert_eq!(arguments_of("  "), Vec::<String>::new());
        for all in [
            vec!["-Dname=two words", "-Dq=\"a", ""],
            vec!["-Xmx2G"],
            vec![],
        ] {
            let all: Vec<_> = all.into_iter().map(str::to_owned).collect();
            assert_eq!(arguments_of(&line_of(&all)), all);
        }
    }

    #[test]
    fn only_packs_with_settings_of_their_own_are_named() {
        let plain = Instance::new("Plain", &moru_launcher::Version::vanilla("1.21.1")).unwrap();
        assert_eq!(own(&plain, None), None);
        let mut with = plain;
        with.memory_mb = Some(8192);
        with.window = Some(moru_launcher::Window::Full);
        with.before = Some(String::new());
        let named = own(&with, None).unwrap();
        assert_eq!(named.memory, Some(OwnMemory::Megabytes(8192)));
        assert_eq!(named.others, [Also::Window, Also::Before]);
        // As much as its mods need is something of its own as well, where all others get a number.
        (with.memory_mb, with.memory_by_mods) = (None, true);
        assert_eq!(own(&with, None).unwrap().memory, Some(OwnMemory::ByMods));
    }

    #[test]
    fn a_limit_is_kept_in_dollars_and_said_as_it_was_typed() {
        for language in [Language::Korean, Language::English] {
            let shown = budget(None, language);
            let (least, most) = shown.bounds;
            for typed in [least, shown.first, most] {
                let usd = figures::limit(typed, language).min(MAX_BUDGET_USD);
                assert!((0.01..=MAX_BUDGET_USD).contains(&usd));
                assert_eq!(budget(Some(usd), language).limit, Some(typed));
            }
        }
    }
}
