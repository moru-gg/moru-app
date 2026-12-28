//! A version as its maker writes it down: what it is made of and how it
//! starts. Mojang's file has the game, a loader's file what goes over it.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::platform::Platform;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct VersionFile {
    pub id: String,
    pub main_class: Option<String>,
    /// Since 1.13.
    pub arguments: Option<Arguments>,
    /// Until 1.12.2, one line.
    pub minecraft_arguments: Option<String>,
    pub asset_index: Option<AssetIndex>,
    pub downloads: BTreeMap<String, Remote>,
    pub java_version: Option<JavaVersion>,
    pub libraries: Vec<Library>,
    /// An empty one in a loader's file means that the loader has its own.
    pub logging: Option<BTreeMap<String, Logging>>,
    #[serde(rename = "type")]
    pub kind: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "kebab-case", default)]
pub(crate) struct Arguments {
    pub game: Vec<Argument>,
    pub jvm: Vec<Argument>,
    /// Memory and garbage collector as Mojang would have them, since 26.1.
    pub default_user_jvm: Vec<Argument>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub(crate) enum Argument {
    Plain(String),
    Ruled {
        #[serde(default)]
        rules: Vec<Rule>,
        value: Words,
    },
}

#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub(crate) enum Words {
    One(String),
    Many(Vec<String>),
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Rule {
    action: Action,
    os: Option<RuleOs>,
    features: Option<BTreeMap<String, bool>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Action {
    Allow,
    Disallow,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RuleOs {
    name: Option<String>,
    arch: Option<String>,
    /// A regular expression.
    version: Option<String>,
    version_range: Option<VersionRange>,
}

#[derive(Clone, Debug, Deserialize)]
struct VersionRange {
    min: Option<String>,
    /// The first that no longer fits.
    max: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AssetIndex {
    pub id: String,
    pub sha1: String,
    pub size: u64,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct JavaVersion {
    pub component: String,
    pub major_version: u32,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Logging {
    pub argument: String,
    pub file: Remote,
}

/// A file in the network, as far as its list describes it.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct Remote {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sha1: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// Empty for what an installer brings along or makes.
    pub url: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct Library {
    pub name: String,
    pub downloads: Option<LibraryDownloads>,
    /// The Maven repository it is in, where there are no `downloads`.
    pub url: Option<String>,
    pub sha1: Option<String>,
    pub size: Option<u64>,
    /// Forge's until 1.12.2: of the jar, then of a packed form of it.
    pub checksums: Vec<String>,
    /// Forge's word on whether the client needs it.
    pub clientreq: Option<bool>,
    /// By operating system, the classifier of its natives.
    pub natives: Option<BTreeMap<String, String>>,
    pub rules: Vec<Rule>,
    pub extract: Option<Extract>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct LibraryDownloads {
    pub artifact: Option<Remote>,
    pub classifiers: BTreeMap<String, Remote>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct Extract {
    pub exclude: Vec<String>,
}

impl VersionFile {
    /// The Java it runs on. Mojang says so for every version by now, but
    /// others that make version files do not.
    pub(crate) fn java(&self) -> JavaVersion {
        self.java_version.clone().unwrap_or_else(|| JavaVersion {
            component: "jre-legacy".to_owned(),
            major_version: 8,
        })
    }

    /// Whether the game has `feature`, one of those its arguments ask about.
    pub(crate) fn knows(&self, feature: &str) -> bool {
        let game = self.arguments.iter().flat_map(|all| &all.game);
        game.filter_map(|argument| match argument {
            Argument::Plain(_) => None,
            Argument::Ruled { rules, .. } => Some(rules),
        })
        .flatten()
        .filter_map(|rule| rule.features.as_ref())
        .any(|features| features.contains_key(feature))
    }
}

impl Library {
    pub(crate) fn is_for(&self, platform: &Platform) -> bool {
        self.clientreq != Some(false) && allowed(&self.rules, platform, &[])
    }

    /// The jar that goes on the class path; none where there are only natives.
    pub(crate) fn has_jar(&self) -> bool {
        match &self.downloads {
            Some(downloads) => downloads.artifact.is_some(),
            None => self.natives.is_none(),
        }
    }

    pub(crate) fn natives_for(&self, platform: &Platform) -> Option<String> {
        let classifier = self.natives.as_ref()?.get(platform.os_name())?;
        Some(classifier.replace("${arch}", platform.bits()))
    }
}

/// Without rules everybody is allowed; of the rules that fit, the last one
/// decides.
pub(crate) fn allowed(rules: &[Rule], platform: &Platform, features: &[&str]) -> bool {
    let mut fitting = rules.iter().rev();
    rules.is_empty()
        || fitting
            .find(|rule| rule.fits(platform, features))
            .is_some_and(|rule| rule.action == Action::Allow)
}

impl Rule {
    fn fits(&self, platform: &Platform, features: &[&str]) -> bool {
        self.os.as_ref().is_none_or(|os| os.fits(platform))
            && self.features.as_ref().is_none_or(|wanted| {
                let mut wanted = wanted.iter();
                wanted.all(|(name, on)| features.contains(&name.as_str()) == *on)
            })
    }
}

impl RuleOs {
    fn fits(&self, platform: &Platform) -> bool {
        let version = platform.windows.as_deref();
        let is_name = |name: &String| name == platform.os_name();
        let is_version = |pattern: &String| {
            version.is_some_and(|version| {
                regex::Regex::new(pattern).is_ok_and(|pattern| pattern.is_match(version))
            })
        };
        // A Windows that does not say how old it is counts as a new one.
        let is_between = |range: &VersionRange| {
            range.min.as_ref().is_none_or(|min| {
                version.is_none_or(|version| compare(version, min) != Ordering::Less)
            }) && range.max.as_ref().is_none_or(|max| {
                version.is_some_and(|version| compare(version, max) == Ordering::Less)
            })
        };
        self.name.as_ref().is_none_or(is_name)
            && self.arch.as_ref().is_none_or(|arch| platform.is_arch(arch))
            && self.version.as_ref().is_none_or(is_version)
            && self.version_range.as_ref().is_none_or(is_between)
    }
}

/// The words of `arguments` that are for this computer and these features.
pub(crate) fn words<'a>(
    arguments: &'a [Argument],
    platform: &'a Platform,
    features: &'a [&str],
) -> impl Iterator<Item = &'a str> {
    arguments
        .iter()
        .flat_map(move |argument| match argument {
            Argument::Plain(word) => std::slice::from_ref(word),
            Argument::Ruled { rules, value } if allowed(rules, platform, features) => match value {
                Words::One(word) => std::slice::from_ref(word),
                Words::Many(words) => words,
            },
            Argument::Ruled { .. } => &[],
        })
        .map(String::as_str)
}

/// `group:artifact:version[:classifier][@extension]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Maven<'n> {
    pub group: &'n str,
    pub artifact: &'n str,
    pub version: &'n str,
    pub classifier: Option<&'n str>,
    pub extension: &'n str,
}

impl<'n> Maven<'n> {
    pub(crate) fn parse(name: &'n str) -> Option<Self> {
        let (name, extension) = name.split_once('@').unwrap_or((name, "jar"));
        let mut parts = name.split(':');
        let (group, artifact, version) = (parts.next()?, parts.next()?, parts.next()?);
        let classifier = parts.next();
        let mut all = [group, artifact, version, extension]
            .into_iter()
            .chain(classifier);
        let is_plain = |part: &str| !part.is_empty() && !part.contains(['/', '\\']) && part != "..";
        (all.all(is_plain) && parts.next().is_none()).then_some(Self {
            group,
            artifact,
            version,
            classifier,
            extension,
        })
    }

    /// Where it is in a repository, and in the store.
    pub(crate) fn path(&self) -> String {
        let Self {
            artifact,
            version,
            extension,
            ..
        } = self;
        let group = self.group.replace('.', "/");
        match self.classifier {
            Some(classifier) => {
                format!(
                    "{group}/{artifact}/{version}/{artifact}-{version}-{classifier}.{extension}"
                )
            }
            None => format!("{group}/{artifact}/{version}/{artifact}-{version}.{extension}"),
        }
    }

    /// The same library in another version has the same one.
    pub(crate) fn key(&self) -> (&'n str, &'n str, Option<&'n str>) {
        (self.group, self.artifact, self.classifier)
    }
}

/// Whether `version` is in `range`, in Fabric's words (`>=1.21 <1.22`,
/// `~1.21.1`, `1.21.x`, several with `||` between them) or in Maven's
/// (`[1.21,1.22)`), as Forge has them. None for what is neither.
pub(crate) fn is_within(version: &str, range: &str) -> Option<bool> {
    let range = range.trim();
    if range.is_empty() || range == "*" {
        return Some(true);
    }
    if range.starts_with(['[', '(']) {
        return is_between(version, range);
    }
    let mut fits = false;
    for all in range.split("||") {
        let mut both = true;
        for one in all.split_whitespace() {
            both &= is_one(version, one)?;
        }
        fits |= both;
    }
    Some(fits)
}

fn is_between(version: &str, range: &str) -> Option<bool> {
    let mut rest = range;
    while !rest.is_empty() {
        let end = rest.find([']', ')'])?;
        let (from_open, inner, to_open) = (
            rest.starts_with('('),
            rest.get(1..end)?,
            rest[end..].starts_with(')'),
        );
        let (from, to) = inner.split_once(',').unwrap_or((inner, inner));
        let (from, to) = (from.trim(), to.trim());
        let is_over = from.is_empty()
            || match compare(version, from) {
                Ordering::Less => false,
                Ordering::Equal => !from_open,
                Ordering::Greater => true,
            };
        let is_under = to.is_empty()
            || match compare(version, to) {
                Ordering::Less => true,
                Ordering::Equal => !to_open,
                Ordering::Greater => false,
            };
        if is_over && is_under {
            return Some(true);
        }
        rest = rest[end + 1..].trim_start_matches([',', ' ']);
    }
    Some(false)
}

fn is_one(version: &str, wanted: &str) -> Option<bool> {
    let signs = [">=", "<=", ">", "<", "=", "~", "^"];
    let sign = signs.into_iter().find(|sign| wanted.starts_with(sign));
    let number = &wanted[sign.map_or(0, str::len)..];
    // `1.21-` is the first version before 1.21, which a release never is.
    let number = number.trim_end_matches('-');
    if !number.starts_with(|letter: char| letter.is_ascii_digit()) {
        return (number == "*").then_some(true);
    }
    // The first so many parts are the same.
    let begins = |parts: usize| {
        let mut both = version.split('.').zip(number.split('.')).take(parts);
        version.split('.').count() >= parts && both.all(|(left, right)| left == right)
    };
    let order = compare(version, number);
    Some(match sign {
        Some(">=") => order.is_ge(),
        Some("<=") => order.is_le(),
        Some(">") => order.is_gt(),
        Some("<") => order.is_lt(),
        Some("~") => order.is_ge() && begins(2),
        Some("^") => order.is_ge() && begins(1),
        _ => match number.strip_suffix(".x").or(number.strip_suffix(".*")) {
            Some(number) => begins(number.split('.').count()),
            None => order.is_eq(),
        },
    })
}

/// Which of two versions is the newer one: by their numbers, and of two with
/// the same numbers the one without a word behind it (`-beta`, `-rc.1`).
pub(crate) fn compare(left: &str, right: &str) -> Ordering {
    fn split(version: &str) -> (&str, Option<&str>) {
        let version = version.split('+').next().unwrap_or(version);
        match version.split_once('-') {
            Some((numbers, word)) => (numbers, Some(word)),
            None => (version, None),
        }
    }
    fn parts(text: &str) -> impl Iterator<Item = Result<u64, &str>> {
        text.split(['.', '-'])
            .map(|part| part.parse().map_err(|_| part))
    }
    /// Missing numbers are zeros, and a word comes before a number.
    fn by_parts(left: &str, right: &str) -> Ordering {
        let (mut left, mut right) = (parts(left), parts(right));
        loop {
            let (one, other) = match (left.next(), right.next()) {
                (None, None) => return Ordering::Equal,
                (one, other) => (one.unwrap_or(Ok(0)), other.unwrap_or(Ok(0))),
            };
            let order = match (one, other) {
                (Ok(one), Ok(other)) => one.cmp(&other),
                (Err(one), Err(other)) => one.cmp(other),
                (Ok(_), Err(_)) => Ordering::Greater,
                (Err(_), Ok(_)) => Ordering::Less,
            };
            if order != Ordering::Equal {
                return order;
            }
        }
    }
    let ((left, left_word), (right, right_word)) = (split(left), split(right));
    by_parts(left, right).then_with(|| match (left_word, right_word) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(left), Some(right)) => by_parts(left, right),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::platform::{Arch, Os};

    fn platform(os: Os, arch: Arch, windows: Option<&str>) -> Platform {
        Platform {
            os,
            arch,
            windows: windows.map(str::to_owned),
        }
    }

    fn shown(arguments: &[Argument], platform: &Platform, features: &[&str]) -> String {
        words(arguments, platform, features)
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn a_range_is_read_in_the_words_of_every_loader() {
        for (range, yes, no) in [
            (">=1.21 <1.21.2", "1.21.1", "1.21.4"),
            ("1.21.x", "1.21.11", "1.20.1"),
            ("~1.21.1", "1.21.11", "1.22"),
            (">=1.20.5- || 1.19.2", "1.19.2", "1.20.1"),
            ("1.21.1", "1.21.1", "1.21"),
            ("[1.20.1]", "1.20.1", "1.20.2"),
            ("[1.20,1.21)", "1.20.6", "1.21"),
            ("(,1.19],[1.21,)", "26.4.1", "1.20.1"),
            ("[1.12.2,)", "1.16.5", "1.7.10"),
        ] {
            assert_eq!(is_within(yes, range), Some(true), "{yes} in {range}");
            assert_eq!(is_within(no, range), Some(false), "{no} in {range}");
        }
        assert_eq!(is_within("1.21.1", "*"), Some(true));
        assert_eq!(is_within("1.21.1", "${minecraft_version}"), None);
        assert_eq!(is_within("1.21.1", "[1.21"), None);
    }

    #[test]
    fn the_last_rule_that_fits_decides() {
        let rules: Vec<Rule> = serde_json::from_value(json!([
            {"action": "allow"},
            {"action": "disallow", "os": {"name": "osx"}},
        ]))
        .unwrap();
        assert!(allowed(&rules, &platform(Os::Linux, Arch::X64, None), &[]));
        assert!(!allowed(&rules, &platform(Os::Mac, Arch::Arm64, None), &[]));
    }

    #[test]
    fn arguments_are_for_the_computer_and_for_what_was_asked() {
        let arguments: Arguments = serde_json::from_value(json!({
            "default-user-jvm": [
                {"value": ["-XX:MaxRAMPercentage=25"]},
                {"rules": [
                    {"action": "allow", "os": {"name": "linux"}},
                    {"action": "allow", "os": {"name": "windows", "versionRange": {"min": "10.0.17134"}}},
                ], "value": ["-XX:+UseZGC"]},
                {"rules": [
                    {"action": "allow", "os": {"name": "windows", "versionRange": {"max": "10.0.17134"}}},
                ], "value": ["-XX:+UseG1GC"]},
            ],
            "jvm": [
                {"rules": [{"action": "allow", "os": {"name": "windows", "version": "^10\\."}}],
                 "value": ["-Dos.name=Windows 10"]},
                {"rules": [{"action": "allow", "os": {"arch": "x86"}}], "value": "-Xss1M"},
                "-cp",
            ],
            "game": [
                "--username",
                {"rules": [{"action": "allow", "features": {"is_demo_user": true}}], "value": "--demo"},
                {"rules": [{"action": "allow", "features": {"has_custom_resolution": true}}],
                 "value": ["--width", "${resolution_width}"]},
            ],
        }))
        .unwrap();
        let new = platform(Os::Windows, Arch::X64, Some("10.0.26100"));
        let old = platform(Os::Windows, Arch::X64, Some("10.0.10240"));
        let mac = platform(Os::Mac, Arch::Arm64, None);
        let memory = &arguments.default_user_jvm;
        assert_eq!(
            shown(memory, &new, &[]),
            "-XX:MaxRAMPercentage=25 -XX:+UseZGC"
        );
        assert_eq!(
            shown(memory, &old, &[]),
            "-XX:MaxRAMPercentage=25 -XX:+UseG1GC"
        );
        assert_eq!(shown(memory, &mac, &[]), "-XX:MaxRAMPercentage=25");
        assert_eq!(
            shown(&arguments.jvm, &new, &[]),
            "-Dos.name=Windows 10 -Xss1M -cp"
        );
        assert_eq!(shown(&arguments.jvm, &mac, &[]), "-cp");
        let wide = ["has_custom_resolution"];
        assert_eq!(
            shown(&arguments.game, &new, &wide),
            "--username --width ${resolution_width}"
        );
    }

    #[test]
    fn maven_names_are_paths_and_never_leave_the_folder() {
        let path = |name| Maven::parse(name).map(|name| name.path());
        assert_eq!(
            path("net.minecraft:client:1.20.1-20230612.114412:mappings@txt").as_deref(),
            Some(
                "net/minecraft/client/1.20.1-20230612.114412/client-1.20.1-20230612.114412-mappings.txt"
            )
        );
        assert_eq!(
            path("org.ow2.asm:asm:9.9.1").as_deref(),
            Some("org/ow2/asm/asm/9.9.1/asm-9.9.1.jar")
        );
        assert_eq!(path("a:..:1"), None);
        assert_eq!(path("a:b/../../c:1"), None);
        assert_eq!(path("a:b"), None);
    }

    #[test]
    fn versions_are_compared_by_their_numbers() {
        let mut versions = [
            "0.20.0-beta.9",
            "0.9.3",
            "0.30.2",
            "0.20.0-beta.10",
            "0.20.0",
            "0.20.0-rc.1",
            "0.20",
        ];
        versions.sort_by(|left, right| compare(left, right));
        assert_eq!(
            versions,
            [
                "0.9.3",
                "0.20.0-beta.9",
                "0.20.0-beta.10",
                "0.20.0-rc.1",
                "0.20.0",
                "0.20",
                "0.30.2",
            ]
        );
    }
}
