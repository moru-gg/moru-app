//! Why a game does not start or stopped, read out of what it said. Many of
//! these leave the game standing there with an error of its own, so the log
//! is read while it runs.

use std::path::{Path, PathBuf};

use crate::loader::LoaderKind;

use super::log::Line;

/// The Java that a class file of version 52 needs is 8, and so on.
const CLASS_FILE_OF_JAVA_0: u32 = 44;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// So many MB were too few.
    Memory {
        had_mb: u32,
    },
    /// The computer does not have so many.
    TooMuchMemory {
        had_mb: u32,
    },
    MissingMods(Vec<MissingMod>),
    /// The same mod in several files.
    TwiceTheSame {
        id: String,
        files: Vec<String>,
    },
    /// It cannot be opened: get it once more.
    BrokenFile {
        path: PathBuf,
    },
    /// A mod for another loader. The game starts without it.
    WrongLoader {
        path: PathBuf,
        loader: Option<LoaderKind>,
    },
    WrongJava {
        needs: Option<u32>,
    },
    /// Java does not start with the arguments the person gave it.
    Refused {
        said: String,
    },
    /// The person's own command before the start ended badly.
    Command {
        said: String,
    },
    /// The driver, where it can be told.
    Graphics {
        driver: Option<String>,
    },
    /// What the game itself suspects.
    Mod {
        id: String,
    },
    /// It ended badly, and nothing it said is known here.
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingMod {
    pub id: String,
    /// What it is called, where the pack has it and only not on:
    /// [`Launcher::name_missing`](crate::Launcher::name_missing).
    pub name: Option<String>,
    pub needed_by: Vec<String>,
    /// What it has to be, in the loader's words: `[4.4,)`, `>=0.6.0`, or `*`
    /// for any.
    pub range: String,
    /// The version that is there and is not that.
    pub has: Option<String>,
}

impl MissingMod {
    pub fn called(&self) -> &str {
        self.name.as_deref().unwrap_or(&self.id)
    }
}

impl Trouble {
    /// Whether the game goes on without what is wrong.
    pub fn is_harmless(&self) -> bool {
        matches!(self, Self::WrongLoader { .. })
    }

    /// Whether a loader that has said this goes no further: it stands there
    /// with a window of its own until somebody closes it.
    pub(super) fn ends_a_start(&self) -> bool {
        matches!(
            self,
            Self::MissingMods(_) | Self::TwiceTheSame { .. } | Self::Mod { .. }
        )
    }
}

/// Reads along.
pub(crate) struct Watcher {
    pub memory_mb: u32,
    missing: Vec<MissingMod>,
    /// Which mod needs which, as Fabric worked it out.
    reasons: Vec<MissingMod>,
    /// Fabric has said what would help. It says it again for the person.
    is_solved: bool,
}

impl Watcher {
    pub(crate) fn new(memory_mb: u32) -> Self {
        Self {
            memory_mb,
            missing: Vec::new(),
            reasons: Vec::new(),
            is_solved: false,
        }
    }

    pub(crate) fn hear(&mut self, line: &Line) -> Option<Trouble> {
        let text = line.text.as_str();
        self.memory(text)
            .or_else(|| java(text))
            .or_else(|| self.fabric(text))
            .or_else(|| self.missing(text))
            .or_else(|| twice(text))
            .or_else(|| file(text))
            .or_else(|| graphics(text))
    }

    fn memory(&self, text: &str) -> Option<Trouble> {
        let had_mb = self.memory_mb;
        if text.contains("java.lang.OutOfMemoryError") {
            // Threads and the like are not helped by a larger heap.
            let is_heap = !text.contains("unable to create") && !text.contains("Direct buffer");
            return is_heap.then_some(Trouble::Memory { had_mb });
        }
        let is_too_much = [
            "There is insufficient memory for the Java Runtime Environment",
            "Could not reserve enough space for",
            "Invalid maximum heap size",
            "exceeds the maximum representable size",
        ];
        let is_too_much = is_too_much.iter().any(|words| text.contains(words));
        is_too_much.then_some(Trouble::TooMuchMemory { had_mb })
    }

    /// The person hears from Fabric in his own language. Before that it writes
    /// down for itself why it stopped and what would help, the same in all:
    ///
    /// ```text
    /// Reason: [HARD_DEP a 1 {depends b @ [>=2]}, HARD_DEP a 1 {depends d @ [*]}]
    /// Fix: add [add:b 2 ([[2,∞)])], remove [c 1], replace [[d 1] -> add:d 2 ([[2,∞)])]
    /// ```
    fn fabric(&mut self, text: &str) -> Option<Trouble> {
        if let Some((_, reasons)) = text.split_once("eason: [") {
            self.reasons.extend(fabric_reasons(reasons));
            return None;
        }
        let (_, fix) = text.split_once("Fix: add [")?;
        let (add, fix) = fix.split_once("], remove [")?;
        let (remove, replace) = fix.split_once("], replace [")?;
        self.is_solved = true;
        let mut wanted: Vec<(&str, Option<&str>)> = Vec::new();
        wanted.extend(add.split("add:").skip(1).map(|new| (new, None)));
        let mut rest = replace;
        while let Some((old, new)) = rest.split_once("] -> add:") {
            let old = old.rsplit_once('[').map_or(old, |(_, old)| old);
            let old = old.split(", ").next().and_then(|old| old.split_once(' '));
            wanted.push((new, old.map(|(_, version)| version)));
            rest = new;
        }
        self.missing.clear();
        for (new, has) in wanted {
            let id = new.split(' ').next().unwrap_or(new);
            let mut found = MissingMod {
                id: id.to_owned(),
                name: None,
                needed_by: Vec::new(),
                range: between(new, " ([", "])").unwrap_or_default().to_owned(),
                has: has.map(str::to_owned),
            };
            for reason in self.reasons.iter().filter(|reason| reason.id == id) {
                found.range.clone_from(&reason.range);
                for by in &reason.needed_by {
                    if !found.needed_by.contains(by) {
                        found.needed_by.push(by.clone());
                    }
                }
            }
            self.missing.push(found);
        }
        if !self.missing.is_empty() {
            return Some(Trouble::MissingMods(self.missing.clone()));
        }
        // What fits nowhere: made for another game, or not for another mod.
        let id = remove.split(' ').next().filter(|id| !id.is_empty())?;
        Some(Trouble::Mod { id: id.to_owned() })
    }

    fn missing(&mut self, text: &str) -> Option<Trouble> {
        let of_fabric = |line| fabric_missing(line).filter(|_| !self.is_solved);
        let mut found: Vec<MissingMod> = text
            .lines()
            .filter_map(|line| forge_missing(line).or_else(|| of_fabric(line)))
            .collect();
        found.extend(old_forge_missing(text));
        if found.is_empty() {
            return None;
        }
        for found in found {
            match self.missing.iter_mut().find(|known| known.id == found.id) {
                Some(known) => {
                    for by in found.needed_by {
                        if !known.needed_by.contains(&by) {
                            known.needed_by.push(by);
                        }
                    }
                }
                None => self.missing.push(found),
            }
        }
        Some(Trouble::MissingMods(self.missing.clone()))
    }
}

/// The word between `before` and `after`.
fn between<'t>(text: &'t str, before: &str, after: &str) -> Option<&'t str> {
    let (_, rest) = text.split_once(before)?;
    Some(rest.split_once(after)?.0)
}

fn java(text: &str) -> Option<Trouble> {
    let class_file = between(text, "Unsupported major.minor version ", ".")
        .or_else(|| between(text, "(class file version ", "."));
    if let Some(version) = class_file {
        let version = version.trim().parse::<u32>().ok();
        let needs = version.and_then(|version| version.checked_sub(CLASS_FILE_OF_JAVA_0));
        return Some(Trouble::WrongJava { needs });
    }
    // What only an older Java than the one it runs on can do.
    let is_too_new =
        text.contains("AppClassLoader cannot be cast to class java.net.URLClassLoader");
    if is_too_new {
        return Some(Trouble::WrongJava { needs: Some(8) });
    }
    let is_wrong = text.starts_with("Unrecognized VM option");
    is_wrong.then_some(Trouble::WrongJava { needs: None })
}

/// `Mod ID: 'geckolib', Requested by: 'a', Expected range: '[4.4,)', Actual version: '[MISSING]'`
fn forge_missing(line: &str) -> Option<MissingMod> {
    let value = |name: &str| between(line, &format!("{name}: '"), "'");
    let has = value("Actual version")?;
    Some(MissingMod {
        id: value("Mod ID")?.to_owned(),
        name: None,
        needed_by: vec![value("Requested by")?.to_owned()],
        range: value("Expected range")?.to_owned(),
        has: (has != "[MISSING]").then(|| has.to_owned()),
    })
}

/// `- Mod 'Sodium Extra' (sodium-extra) 0.6.0 requires version 0.6.0 or later of sodium, which is missing!`
fn fabric_missing(line: &str) -> Option<MissingMod> {
    let line = line.trim_start().strip_prefix("- ")?;
    let (by, rest) = line.split_once(" requires ")?;
    let by = by
        .split_once(" (")
        .and_then(|(_, rest)| rest.split_once(')'));
    let (what, has) = if let Some((what, _)) = rest.split_once(", which is missing") {
        (what, None)
    } else {
        let (what, has) = rest.split_once(", but only the wrong version is present: ")?;
        (what, Some(has.trim_end_matches('!').to_owned()))
    };
    let (range, id) = what.rsplit_once(" of ")?;
    // `mod 'Fabric API' (fabric-api)` when it is one the loader knows.
    let id = between(id, "(", ")").unwrap_or(id).trim();
    Some(MissingMod {
        id: id.to_owned(),
        name: None,
        needed_by: by.map(|(id, _)| id.to_owned()).into_iter().collect(),
        range: range.to_owned(),
        has,
    })
}

/// `HARD_DEP pingwheel 1.12.2 {depends fabric-api @ [*]}, …`: what needs
/// something, and what.
fn fabric_reasons(text: &str) -> Vec<MissingMod> {
    let of_one = |(before, wanted): (&str, &str)| {
        let (id, range) = wanted.split_once(" @ [")?;
        let by = before.rsplit(", ").next()?.split(' ').nth(1)?;
        Some(MissingMod {
            id: id.to_owned(),
            name: None,
            needed_by: vec![by.to_owned()],
            range: range.to_owned(),
            has: None,
        })
    };
    let mut all = Vec::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once(" {depends ") {
        let Some((wanted, next)) = after.split_once("]}") else {
            break;
        };
        all.extend(of_one((before, wanted)));
        rest = next;
    }
    all
}

/// Until 1.12.2: `MissingModsException: Mod jeresources (Just Enough
/// Resources) requires [jei@[4.12,), forge@[14.23,)]`.
fn old_forge_missing(text: &str) -> Vec<MissingMod> {
    let of_line = |line: &str| -> Option<Vec<MissingMod>> {
        let (_, rest) = line.split_once("MissingModsException: Mod ")?;
        let (by, wanted) = rest.split_once(" requires [")?;
        let by = by.split(' ').next()?;
        let wanted = wanted.strip_suffix(']').unwrap_or(wanted);
        let mods = wanted.split(", ").filter_map(|wanted| {
            let (id, range) = wanted.split_once('@')?;
            Some(MissingMod {
                id: id.to_owned(),
                name: None,
                needed_by: vec![by.to_owned()],
                range: range.to_owned(),
                has: None,
            })
        });
        Some(mods.collect())
    };
    text.lines().filter_map(of_line).flatten().collect()
}

/// `Mod ID: 'create' from mod files: create-1.jar, create-2.jar`
fn twice(text: &str) -> Option<Trouble> {
    let line = text
        .lines()
        .find(|line| line.contains("' from mod files: "))?;
    let (_, files) = line.split_once("' from mod files: ")?;
    Some(Trouble::TwiceTheSame {
        id: between(line, "Mod ID: '", "'")?.to_owned(),
        files: files
            .split(", ")
            .map(|file| file.trim().to_owned())
            .collect(),
    })
}

fn file(text: &str) -> Option<Trouble> {
    let broken = text.lines().find_map(|line| {
        let path = between(line, "Error analyzing [", "]: ")
            .or_else(|| between(line, "Failed to read ", ": java.util.zip.ZipException"))?;
        Some(PathBuf::from(path))
    });
    if let Some(path) = broken {
        return Some(Trouble::BrokenFile { path });
    }
    let line = text
        .lines()
        .find(|line| line.ends_with("and cannot be loaded"))?;
    let (path, rest) = line.split_once("File ")?.1.split_once(" is a ")?;
    Some(Trouble::WrongLoader {
        path: Path::new(path).to_owned(),
        loader: rest.split(' ').next().and_then(LoaderKind::parse),
    })
}

fn graphics(text: &str) -> Option<Trouble> {
    let is_no_window = [
        "Pixel format not accelerated",
        "The driver does not appear to support OpenGL",
        "GLFW error 65542",
        "GLFW error 65543",
        "Failed to find a suitable pixel format",
    ];
    let is_no_window = is_no_window.iter().any(|words| text.contains(words));
    is_no_window.then_some(Trouble::Graphics { driver: None })
}

/// What Java wrote down when it broke: a driver is the most common reason.
pub(crate) fn from_java_report(report: &str) -> Option<Trouble> {
    let mut lines = report.lines();
    lines.find(|line| line.starts_with("# Problematic frame:"))?;
    let library = between(lines.next()?, "[", "+")?;
    let is_driver = [
        "ig",
        "atio",
        "ati",
        "amd",
        "nvoglv",
        "nvwgf",
        "libgl",
        "libnvidia",
        "iris",
        "radeon",
    ];
    let name = library.to_ascii_lowercase();
    is_driver
        .iter()
        .any(|start| name.starts_with(start))
        .then(|| Trouble::Graphics {
            driver: Some(library.to_owned()),
        })
}

/// The game's own report: newer loaders name the mod they suspect.
pub(crate) fn from_crash_report(report: &str, memory_mb: u32) -> Option<Trouble> {
    let mut watcher = Watcher::new(memory_mb);
    let known = report.lines().take(80).find_map(|line| {
        watcher.hear(&Line {
            at: None,
            level: None,
            thread: String::new(),
            logger: String::new(),
            text: line.to_owned(),
        })
    });
    known.or_else(|| {
        let mut lines = report.lines().map(str::trim);
        let suspected = lines.find_map(|line| {
            line.strip_prefix("Suspected Mods:")
                .or_else(|| line.strip_prefix("Suspected Mod:"))
        })?;
        // On the same line, or one below it: `Create (create), Version: 6.0`.
        let suspected = if suspected.trim().is_empty() {
            lines.next()?
        } else {
            suspected
        };
        let id = between(suspected, "(", ")")?;
        (id != "minecraft").then(|| Trouble::Mod { id: id.to_owned() })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hear(text: &str) -> Option<Trouble> {
        Watcher::new(4096).hear(&Line {
            at: None,
            level: None,
            thread: String::new(),
            logger: String::new(),
            text: text.to_owned(),
        })
    }

    fn missing(id: &str, by: &str, range: &str, has: Option<&str>) -> MissingMod {
        MissingMod {
            id: id.to_owned(),
            name: None,
            needed_by: vec![by.to_owned()],
            range: range.to_owned(),
            has: has.map(str::to_owned),
        }
    }

    fn hear_all<const N: usize>(texts: [&str; N]) -> Option<Trouble> {
        let mut watcher = Watcher::new(4096);
        let line = |text: &str| Line {
            at: None,
            level: None,
            thread: String::new(),
            logger: String::new(),
            text: text.to_owned(),
        };
        let heard = texts.iter().filter_map(|text| watcher.hear(&line(text)));
        heard.last()
    }

    #[test]
    fn fabric_is_understood_in_every_language() {
        let reason = "Immediate reason: [HARD_DEP_NO_CANDIDATE pingwheel 1.12.2 {depends fabric-api @ [*]}, ROOT_FORCELOAD_SINGLE pingwheel 1.12.2]\n";
        let again = "Reason: [HARD_DEP pingwheel 1.12.2 {depends fabric-api @ [*]}]\n";
        let fix = "Fix: add [add:fabric-api 1 ([(-∞,∞)])], remove [], replace []\n";
        let needed = missing("fabric-api", "pingwheel", "*", None);
        let needed = Some(Trouble::MissingMods(vec![needed]));
        let korean = "Incompatible mods found!\n문제 해결을 위해 다음 방법을 시도해보세요:\n\t - fabric-api(아무 버전)을 설치하세요.\n상세 정보:\n\t - 모드 'Ping Wheel' (pingwheel)(1.12.2 버전)은 fabric-api(아무 버전)이 필요하지만, 해당 모드가 빠져 있습니다!";
        assert_eq!(hear_all([reason, again, fix, korean]), needed);
        let english = "\t - Mod 'Ping Wheel' (pingwheel) 1.12.2 requires any version of fabric-api, which is missing!";
        assert_eq!(hear_all([reason, again, fix, english]), needed);

        let reason = "Reason: [HARD_DEP extra 0.6.0 {depends sodium @ [>=0.6 <0.7 || 0.8.x]}, HARD_DEP b 1 {depends sodium @ [>=0.6 <0.7 || 0.8.x]}, HARD_DEP b 1 {depends extra @ [*]}]";
        let fix = "Fix: add [add:cloth-config 11.0 ([[11.0,∞)])], remove [c 1], replace [[sodium 0.5.3] -> add:sodium 0.6 ([[0.6,0.7), [0.8,0.9-)]), [old 1, older 2] -> add:new 3 ([[3,∞)])]";
        let mut sodium = missing("sodium", "extra", ">=0.6 <0.7 || 0.8.x", Some("0.5.3"));
        sodium.needed_by.push("b".to_owned());
        let unexplained = |id: &str, range: &str, has: Option<&str>| MissingMod {
            needed_by: Vec::new(),
            ..missing(id, "", range, has)
        };
        assert_eq!(
            hear_all([reason, fix]),
            Some(Trouble::MissingMods(vec![
                unexplained("cloth-config", "[11.0,∞)", None),
                sodium,
                unexplained("new", "[3,∞)", Some("1")),
            ]))
        );
        let reason = "Immediate reason: [HARD_DEP_INCOMPATIBLE_PRESELECTED late 2.0 {depends minecraft @ [1.21.x]}, ROOT_FORCELOAD_SINGLE late 2.0]";
        let fix = "Fix: add [], remove [late 2.0], replace []";
        let wrong = "\t - Mod 'Late' (late) 2.0 requires version 1.21.x of 'Minecraft' (minecraft), but only the wrong version is present: 1.20.1!";
        let late = Trouble::Mod {
            id: "late".to_owned(),
        };
        assert_eq!(hear_all([reason, fix, wrong]), Some(late));
    }

    #[test]
    fn a_missing_mod_is_named_whatever_the_loader() {
        let forge = "Missing or unsupported mandatory dependencies:\n\tMod ID: 'geckolib', \
                     Requested by: 'morutest', Expected range: '[4.4,)', Actual version: '[MISSING]'";
        assert_eq!(
            hear(forge),
            Some(Trouble::MissingMods(vec![missing(
                "geckolib", "morutest", "[4.4,)", None
            )]))
        );
        let fabric = "Incompatible mods found!\nnet.fabricmc.loader.impl.FormattedException: Some\n\
                      \t - Install sodium, version 0.6.0 or later.\nMore details:\n\
                      \t - Mod 'Sodium Extra' (sodium-extra) 0.6.0+mc1.21.1 requires version 0.6.0 or later of sodium, which is missing!\n\
                      \t - Mod 'A' (a) 1 requires any version of mod 'Fabric API' (fabric-api), but only the wrong version is present: 0.1.0!";
        assert_eq!(
            hear(fabric),
            Some(Trouble::MissingMods(vec![
                missing("sodium", "sodium-extra", "version 0.6.0 or later", None),
                missing("fabric-api", "a", "any version", Some("0.1.0")),
            ]))
        );
        let old = "net.minecraftforge.fml.common.MissingModsException: Mod jeresources (Just Enough Resources) requires [jei@[4.12,), forge@[14.23,)]";
        assert_eq!(
            hear(old),
            Some(Trouble::MissingMods(vec![
                missing("jei", "jeresources", "[4.12,)", None),
                missing("forge", "jeresources", "[14.23,)", None),
            ]))
        );
    }

    #[test]
    fn java_says_which_one_it_should_have_been() {
        let needs = |needs| Some(Trouble::WrongJava { needs });
        assert_eq!(
            hear("Caused by: a: Unsupported major.minor version 65.0"),
            needs(Some(21))
        );
        assert_eq!(
            hear(
                "a/b has been compiled by a more recent version of the Java Runtime (class file version 69.0), this version"
            ),
            needs(Some(25))
        );
        assert_eq!(
            hear("Unrecognized VM option 'UseCompactObjectHeaders'"),
            needs(None)
        );
        assert_eq!(
            hear(
                "class jdk.internal.loader.ClassLoaders$AppClassLoader cannot be cast to class java.net.URLClassLoader (x)"
            ),
            needs(Some(8))
        );
    }

    #[test]
    fn too_little_and_too_much_memory_are_two_things() {
        assert_eq!(
            hear("java.lang.OutOfMemoryError: Java heap space"),
            Some(Trouble::Memory { had_mb: 4096 })
        );
        assert_eq!(
            hear("java.lang.OutOfMemoryError: unable to create native thread"),
            None
        );
        assert_eq!(
            hear("# There is insufficient memory for the Java Runtime Environment to continue."),
            Some(Trouble::TooMuchMemory { had_mb: 4096 })
        );
    }

    #[test]
    fn a_file_that_is_broken_or_for_another_loader_is_named() {
        assert_eq!(
            hear(
                "Caused by: java.lang.RuntimeException: Error analyzing [/packs/a [1]/mods/b.jar]: java.util.zip.ZipException: zip END header not found"
            ),
            Some(Trouble::BrokenFile {
                path: "/packs/a [1]/mods/b.jar".into()
            })
        );
        let wrong = hear("Skipping jar. File mods/lithium-fabric-0.15.3.jar is a Fabric mod and cannot be loaded").unwrap();
        assert!(wrong.is_harmless());
        assert_eq!(
            wrong,
            Trouble::WrongLoader {
                path: "mods/lithium-fabric-0.15.3.jar".into(),
                loader: Some(LoaderKind::Fabric)
            }
        );
    }

    #[test]
    fn reports_name_a_driver_or_a_mod() {
        let java = "#\n# A fatal error has been detected\n# Problematic frame:\n# C  [ig9icd64.dll+0x1234]\n#";
        assert_eq!(
            from_java_report(java),
            Some(Trouble::Graphics {
                driver: Some("ig9icd64.dll".to_owned())
            })
        );
        assert_eq!(
            from_java_report("# Problematic frame:\n# V  [jvm.dll+0x1]"),
            None
        );
        let crash = "---- Minecraft Crash Report ----\nDescription: Ticking\n\tSuspected Mods:\n\t\tCreate (create), Version: 6.0.4\n";
        assert_eq!(
            from_crash_report(crash, 4096),
            Some(Trouble::Mod {
                id: "create".to_owned()
            })
        );
    }
}
