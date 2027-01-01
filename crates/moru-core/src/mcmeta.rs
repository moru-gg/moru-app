//! A resource pack's `pack.mcmeta`: the format of each release, and the
//! description. That is the default one, in the language the pack translates
//! into, or any other. Either has to fit into the two visual
//! lines the resource-pack screen shows. The screen drops the overflow from
//! the end, where the moru.gg link sits, so the description is trimmed from
//! the front instead.

#[cfg(feature = "native")]
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Value, json};

#[cfg(feature = "native")]
use crate::archive::Archive;
use crate::font::advance;
use crate::parsers::json::to_pretty;
use crate::text;

/// The client's wrap width.
pub const LINE_WIDTH: usize = 157;
/// The wrap width once the pack list shows a scrollbar (1.21.11+).
pub const SAFE_LINE_WIDTH: usize = 151;
pub const MAX_LINES: usize = 2;
const SECTION: char = '§';

/// Each language's own name and its "latest version at" label, the same
/// wording moru.gg uses for the packs it builds.
const LANGUAGES: [(&str, &str, &str); 18] = [
    ("en_us", "English", "Latest version at"),
    ("ko_kr", "한국어", "최신 버전은"),
    ("ja_jp", "日本語", "最新版は"),
    ("zh_cn", "简体中文", "最新版本见"),
    ("zh_tw", "繁體中文", "最新版本請見"),
    ("de_de", "Deutsch", "Neueste Version auf"),
    ("fr_fr", "Français", "Mises à jour sur"),
    ("es_es", "Español", "Última versión en"),
    ("pt_br", "Português", "Mais recente em"),
    ("it_it", "Italiano", "Ultima versione su"),
    ("ru_ru", "Русский", "Новые версии на"),
    ("uk_ua", "Українська", "Нові версії на"),
    ("pl_pl", "Polski", "Aktualizacje na"),
    ("tr_tr", "Türkçe", "En son sürüm:"),
    ("vi_vn", "Tiếng Việt", "Bản mới nhất tại"),
    ("th_th", "ไทย", "เวอร์ชันล่าสุดที่"),
    ("id_id", "Bahasa Indonesia", "Versi terbaru di"),
    ("nl_nl", "Nederlands", "Nieuwste versie op"),
];

/// A listed language's own name and "latest version at" label. Another
/// variant of a listed language (`es_mx`) borrows its wording.
fn wording(locale: &str) -> Option<(&'static str, &'static str)> {
    let language = locale.split('_').next().unwrap_or_default();
    LANGUAGES
        .iter()
        .find(|(code, ..)| *code == locale)
        .or_else(|| {
            LANGUAGES
                .iter()
                .find(|(code, ..)| code.split('_').next() == Some(language))
        })
        .map(|(_, name, latest)| (*name, *latest))
}

/// The target language's own name (`日本語` for `ja_jp`); `None` for a
/// locale moru has no wording for.
pub fn language_name(target_locale: &str) -> Option<&'static str> {
    wording(&target_locale.to_lowercase()).map(|(name, _)| name)
}

/// The description moru gives a pack: the target language's name (and the
/// modpack version when known), then where to find newer translations.
/// Any locale without wording gets the English label under its own code.
pub fn default_description(target_locale: &str, version: Option<&str>) -> String {
    let locale = target_locale.to_lowercase();
    let (name, latest) = wording(&locale).unwrap_or((locale.as_str(), LANGUAGES[0].2));
    let mut text = format!("§f{name}");
    if let Some(version) = version.map(str::trim).filter(|v| !v.is_empty()) {
        text.push_str(&format!(" §7· §f{version}"));
    }
    text.push_str(&format!("\n§7{latest} §amoru.gg"));
    text
}

/// Rendered width, `§x` formatting pairs skipped.
pub fn text_width(text: &str) -> usize {
    let chars: Vec<char> = text.chars().collect();
    let mut total = 0;
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == SECTION && index + 1 < chars.len() {
            index += 2;
            continue;
        }
        total += advance(chars[index]) as usize;
        index += 1;
    }
    total
}

/// The client's visual lines: explicit `\n` breaks and width wraps in one
/// list, wraps preferring the last space (consumed) and else mid-word.
pub fn visual_lines(text: &str, width: usize) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut lines = Vec::new();
    let mut current: Vec<char> = Vec::new();
    let mut current_width = 0;
    let mut break_at: Option<usize> = None;
    let mut index = 0;
    while index < chars.len() {
        let c = chars[index];
        if c == '\n' {
            lines.push(current.drain(..).collect());
            current_width = 0;
            break_at = None;
            index += 1;
            continue;
        }
        if c == SECTION && index + 1 < chars.len() {
            current.extend(&chars[index..index + 2]);
            index += 2;
            continue;
        }
        let advance = advance(c) as usize;
        if current_width + advance > width && !current.is_empty() {
            match break_at {
                Some(at) => {
                    lines.push(current[..at].iter().collect());
                    current = current[at + 1..].to_vec();
                }
                None => lines.push(current.drain(..).collect()),
            }
            current_width = text_width(&current.iter().collect::<String>());
            break_at = None;
            continue;
        }
        if c == ' ' {
            break_at = Some(current.len());
        }
        current.push(c);
        current_width += advance;
        index += 1;
    }
    lines.push(current.into_iter().collect());
    lines
}

pub fn fits(text: &str, width: usize, max_lines: usize) -> bool {
    visual_lines(text, width).len() <= max_lines
}

/// Drop leading space-separated tokens until the text fits; keep the last
/// token (the URL) when nothing else does. A fitting text is unchanged.
pub fn fit_description(text: &str) -> String {
    if fits(text, SAFE_LINE_WIDTH, MAX_LINES) {
        return text.to_owned();
    }
    let tokens: Vec<&str> = text.split(' ').collect();
    for start in 1..tokens.len() {
        let candidate = tokens[start..].join(" ");
        if fits(&candidate, SAFE_LINE_WIDTH, MAX_LINES) {
            return candidate;
        }
    }
    tokens.last().copied().unwrap_or("").to_owned()
}

pub const DEFAULT_PACK_FORMAT: u32 = 15;
/// From this format `pack.mcmeta` takes `min_format`/`max_format`
/// instead of `pack_format` (MC 1.21.9).
pub const MINOR_VERSION_ERA_FORMAT: u32 = 65;
/// From this format a pack can name a range beside its own one (MC 1.20.2).
const RANGE_ERA_FORMAT: u32 = 18;

/// First release using each resource-pack format, newest first.
const RESOURCE_PACK_FORMATS: &[(&[u32], u32)] = &[
    (&[26, 4], 104),
    (&[26, 3], 97),
    (&[26, 2], 88),
    (&[26, 1], 84),
    (&[1, 21, 11], 75),
    (&[1, 21, 9], 69),
    (&[1, 21, 7], 64),
    (&[1, 21, 6], 63),
    (&[1, 21, 5], 55),
    (&[1, 21, 4], 46),
    (&[1, 21, 2], 42),
    (&[1, 21], 34),
    (&[1, 20, 5], 32),
    (&[1, 20, 3], 22),
    (&[1, 20, 2], 18),
    (&[1, 20], 15),
    (&[1, 19, 4], 13),
    (&[1, 19, 3], 12),
    (&[1, 19], 9),
    (&[1, 18], 8),
    (&[1, 17], 7),
    (&[1, 16, 2], 6),
    (&[1, 15], 5),
    (&[1, 13], 4),
    (&[1, 11], 3),
    (&[1, 9], 2),
    (&[1, 6, 1], 1),
];

/// Whether a language is a file of lines for this version, `en_us.lang`. Since
/// 1.13 it is JSON, and the game reads none of the other kind.
pub(crate) fn reads_lang_files(version: &str) -> bool {
    let mut parts = version.split(['.', '-']);
    let mut part = || parts.next().and_then(|part| part.parse::<u32>().ok());
    (part().unwrap_or(0), part().unwrap_or(0)) < (1, 13)
}

/// A whole version string: `1.20.1`, `v26.1`.
static RELEASE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\Av?(\d{1,4}(?:\.\d+){0,3})\z").expect("release pattern compiles")
});

/// A `1.x(.y)` release inside a longer string (`Minecraft 1.11.2 Forge`),
/// not glued to other digits; the greedy runs never stop before a digit.
static EMBEDDED_RELEASE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:\A|\D)(1\.\d+(?:\.\d+)?)").expect("release pattern compiles"));

fn embedded_release(text: &str) -> Option<&str> {
    EMBEDDED_RELEASE_RE
        .captures(text)
        .and_then(|captures| captures.get(1))
        .map(|found| found.as_str())
}

fn release_tuple(mc_version: &str) -> Option<Vec<u64>> {
    let trimmed = mc_version.trim();
    let release = match RELEASE_RE.captures(trimmed) {
        Some(captures) => captures.get(1).expect("group 1").as_str(),
        None => embedded_release(trimmed)?,
    };
    // Saturating keeps the order: no real version part comes close.
    release
        .split('.')
        .map(|part| {
            part.chars().try_fold(0u64, |acc, c| {
                Some(
                    acc.saturating_mul(10)
                        .saturating_add(u64::from(text::digit_value(c)?)),
                )
            })
        })
        .collect()
}

/// The resource-pack format of a Minecraft version, or `fallback` when the
/// version is unknown or older than resource packs.
pub fn pack_format_for_minecraft_version(mc_version: Option<&str>, fallback: u32) -> u32 {
    let Some(release) = mc_version.and_then(release_tuple) else {
        return fallback;
    };
    RESOURCE_PACK_FORMATS
        .iter()
        .find(|(first, _)| {
            first
                .iter()
                .map(|&n| u64::from(n))
                .cmp(release.iter().copied())
                .is_le()
        })
        .map_or(fallback, |&(_, format)| format)
}

/// Whether the game certainly takes the resource pack at `pack`, a ZIP or a
/// folder, for one of its own version. False for what can't be told.
#[cfg(feature = "native")]
pub fn surely_fits(pack: &Path, minecraft: &str) -> bool {
    const NAME: &str = "pack.mcmeta";
    const LARGEST: u64 = 1024 * 1024;
    let metadata = if pack.is_dir() {
        std::fs::read(pack.join(NAME)).ok()
    } else {
        Archive::open(pack)
            .and_then(|mut zip| zip.read_capped(NAME, LARGEST))
            .ok()
            .flatten()
    };
    let fits = metadata.and_then(|metadata| is_within(&metadata, known_format(minecraft)?));
    fits.unwrap_or(false)
}

/// The resource-pack format of a release this list goes as far as.
fn known_format(minecraft: &str) -> Option<u32> {
    let release = release_tuple(minecraft)?;
    let newest = RESOURCE_PACK_FORMATS[0].0.iter().map(|&n| u64::from(n));
    // A third number only mends the release before it.
    if release.iter().copied().take(newest.len()).gt(newest) {
        return None;
    }
    let format = pack_format_for_minecraft_version(Some(minecraft), 0);
    (format > 0).then_some(format)
}

/// Whether a game that reads `format` is within what `pack.mcmeta` names. None
/// when that can't be told.
fn is_within(metadata: &[u8], format: u32) -> Option<bool> {
    let metadata: Value = serde_json::from_slice(metadata).ok()?;
    let pack = metadata.get("pack")?.as_object()?;
    // `forge:resource_pack_format`, which Forge goes by instead up to 1.20.1.
    if pack.keys().any(|key| key.starts_with("forge:")) {
        return None;
    }
    let game = u64::from(format);
    if format >= MINOR_VERSION_ERA_FORMAT {
        return is_within_minors(pack, game).then_some(true);
    }
    let own = pack.get("pack_format")?.as_u64()?;
    let range = match pack.get("supported_formats") {
        Some(range) if format >= RANGE_ERA_FORMAT => range_of(range)?,
        _ => own..=own,
    };
    // The game goes by the pack's own number when the range leaves it out.
    Some(if range.contains(&own) {
        range.contains(&game)
    } else {
        own == game
    })
}

/// The same since 1.21.9, and only when it is certain. What breaks one of these
/// rules is a pack for no version at all to the game.
fn is_within_minors(pack: &serde_json::Map<String, Value>, game: u64) -> bool {
    /// The last format without a minor number.
    const LAST: u64 = MINOR_VERSION_ERA_FORMAT as u64 - 1;
    let end = |key, minor| pack.get(key).and_then(|end| with_minor(end, minor));
    let (Some(from), Some(to)) = (end("min_format", 0), end("max_format", u64::MAX)) else {
        return false;
    };
    // The game's own minor number isn't known here, so it may not decide.
    if from > (game, 0) || to < (game, u64::MAX) {
        return false;
    }
    let (from, to) = (from.0, to.0);
    let own = pack.get("pack_format");
    let is_own_right = own
        .and_then(Value::as_u64)
        .is_some_and(|own| own >= 15 && (from..=to).contains(&own));
    match pack.get("supported_formats") {
        None => from > LAST && (own.is_none() || is_own_right),
        Some(range) => {
            from <= LAST
                && is_own_right
                && range_of(range)
                    .is_some_and(|range| *range.start() == from && [to, LAST].contains(range.end()))
        }
    }
}

/// `84`, `[84]` or `[84, 1]`, with `minor` where there is none.
fn with_minor(value: &Value, minor: u64) -> Option<(u64, u64)> {
    match value {
        Value::Array(parts) => match parts.as_slice() {
            [major] => Some((major.as_u64()?, minor)),
            [major, minor] => Some((major.as_u64()?, minor.as_u64()?)),
            _ => None,
        },
        _ => Some((value.as_u64()?, minor)),
    }
}

/// `18`, `[18, 34]` or `{"min_inclusive": 18, "max_inclusive": 34}`.
fn range_of(value: &Value) -> Option<std::ops::RangeInclusive<u64>> {
    let (from, to) = match value {
        Value::Array(ends) => match ends.as_slice() {
            [from, to] => (from, to),
            _ => return None,
        },
        Value::Object(ends) => (ends.get("min_inclusive")?, ends.get("max_inclusive")?),
        _ => (value, value),
    };
    Some(from.as_u64()?..=to.as_u64()?)
}

/// The first release that reads packs of `format`, or of the last one before
/// it that has a number of its own.
pub fn release_of_format(format: u64) -> Option<String> {
    let mut formats = RESOURCE_PACK_FORMATS.iter();
    let (release, _) = formats.find(|(_, of)| u64::from(*of) <= format)?;
    let numbers: Vec<String> = release.iter().map(ToString::to_string).collect();
    Some(numbers.join("."))
}

pub fn pack_metadata(pack_format: u32, description: &str) -> String {
    let format = json!(pack_format);
    let mut pack = serde_json::Map::new();
    if pack_format >= MINOR_VERSION_ERA_FORMAT {
        pack.insert("min_format".to_owned(), format.clone());
        pack.insert("max_format".to_owned(), format);
    } else {
        pack.insert("pack_format".to_owned(), format);
    }
    pack.insert(
        "description".to_owned(),
        Value::String(fit_description(description)),
    );
    to_pretty(&json!({"pack": pack}), 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pack_fits_the_game_by_what_it_says_of_itself() {
        let fits = |pack: &str, minecraft: &str| {
            let metadata = format!(r#"{{"pack":{{"description":"",{pack}}}}}"#);
            known_format(minecraft).and_then(|format| is_within(metadata.as_bytes(), format))
        };
        for (pack, minecraft, expected) in [
            (r#""pack_format":15"#, "1.20.1", Some(true)),
            (r#""pack_format":15"#, "1.21.1", Some(false)),
            (r#""pack_format":34"#, "1.20.1", Some(false)),
            // Before 1.20.2 the game doesn't look at a range.
            (
                r#""pack_format":15,"supported_formats":[15,34]"#,
                "1.21.1",
                Some(true),
            ),
            (
                r#""pack_format":18,"supported_formats":[15,34]"#,
                "1.20.1",
                Some(false),
            ),
            (
                r#""pack_format":18,"supported_formats":{"min_inclusive":18,"max_inclusive":32}"#,
                "1.20.4",
                Some(true),
            ),
            (
                r#""pack_format":34,"supported_formats":[15,32]"#,
                "1.20.4",
                Some(false),
            ),
            (r#""min_format":84,"max_format":84"#, "26.1.2", Some(true)),
            (r#""min_format":84,"max_format":84"#, "26.3", None),
            (r#""min_format":104,"max_format":104"#, "26.4.1", Some(true)),
            (r#""min_format":104,"max_format":104"#, "26.5", None),
            // Where a minor number decides, nobody knows the game's.
            (
                r#""min_format":[84,0],"max_format":88"#,
                "26.1.2",
                Some(true),
            ),
            (r#""min_format":[84,1],"max_format":88"#, "26.1.2", None),
            (
                r#""min_format":[80,1],"max_format":88"#,
                "26.1.2",
                Some(true),
            ),
            (r#""min_format":84,"max_format":[84,0]"#, "26.1.2", None),
            (
                r#""min_format":80,"max_format":[88,0]"#,
                "26.1.2",
                Some(true),
            ),
            // Since 1.21.9 the game takes these for packs of no version.
            (r#""pack_format":84"#, "26.1.2", None),
            (
                r#""pack_format":34,"supported_formats":[34,99]"#,
                "26.3",
                None,
            ),
            (r#""min_format":84"#, "26.1.2", None),
            (r#""min_format":88,"max_format":80"#, "26.1.2", None),
            (
                r#""min_format":84,"max_format":84,"supported_formats":84"#,
                "26.1.2",
                None,
            ),
            (
                r#""min_format":84,"max_format":84,"pack_format":84"#,
                "26.1.2",
                Some(true),
            ),
            (
                r#""min_format":84,"max_format":84,"pack_format":15"#,
                "26.1.2",
                None,
            ),
            (r#""min_format":34,"max_format":84"#, "26.1.2", None),
            (
                r#""min_format":34,"max_format":84,"supported_formats":[34,64]"#,
                "26.1.2",
                None,
            ),
            (
                r#""min_format":34,"max_format":84,"pack_format":34,"supported_formats":[34,64]"#,
                "26.1.2",
                Some(true),
            ),
            (
                r#""min_format":34,"max_format":84,"pack_format":34,"supported_formats":[34,84]"#,
                "26.1.2",
                Some(true),
            ),
            (
                r#""min_format":34,"max_format":84,"pack_format":34,"supported_formats":[34,70]"#,
                "26.1.2",
                None,
            ),
            (
                r#""min_format":34,"max_format":84,"pack_format":34,"supported_formats":[15,64]"#,
                "26.1.2",
                None,
            ),
            (
                r#""min_format":13,"max_format":84,"pack_format":13,"supported_formats":[13,64]"#,
                "26.1.2",
                None,
            ),
            (r#""min_format":34,"max_format":34"#, "1.21.1", None),
            (r#""pack_format":"15""#, "1.20.1", None),
            (
                r#""pack_format":15,"forge:resource_pack_format":34"#,
                "1.20.1",
                None,
            ),
            (r#""pack_format":15"#, "25w31a", None),
        ] {
            assert_eq!(fits(pack, minecraft), expected, "{pack} in {minecraft}");
        }
    }

    #[test]
    fn widths() {
        assert_eq!(text_width("모루"), 16);
        assert_eq!(text_width("—"), 9);
        assert_eq!(text_width("한"), 8);
        assert_eq!(text_width("漢"), 9);
        assert_eq!(text_width("§aab"), 12);
    }

    #[test]
    fn explicit_newline_does_not_reserve_a_line() {
        let text = format!("{}\nmoru.gg", "가".repeat(30));
        let lines = visual_lines(&text, SAFE_LINE_WIDTH);
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[2], "moru.gg");
        assert!(!fits(&text, SAFE_LINE_WIDTH, MAX_LINES));
    }

    #[test]
    fn wrapping_breaks_on_the_last_space_and_consumes_it() {
        let lines = visual_lines("aaaaaaaaaaaa bbbbbbbbbbbb", 100);
        assert_eq!(lines[0], "aaaaaaaaaaaa");
        assert!(lines[1].starts_with('b'));
        let lines = visual_lines(&"a".repeat(40), 60);
        assert!(lines.len() > 1 && lines.iter().all(|line| text_width(line) <= 60));
    }

    #[test]
    fn fitting_keeps_the_url() {
        let fitting = "v4.1.2 / §a모루§7로 번역됨 — §amoru.gg";
        assert_eq!(fit_description(fitting), fitting);
        let long = format!("{} §amoru.gg", "verylongversionprefix ".repeat(12));
        let fitted = fit_description(&long);
        assert!(fitted.ends_with("moru.gg"));
        assert!(fits(&fitted, SAFE_LINE_WIDTH, MAX_LINES));
    }

    #[test]
    fn every_link_line_fits_the_narrow_list() {
        for (code, _, latest) in LANGUAGES {
            let line = format!("§7{latest} §amoru.gg");
            let width = text_width(&line);
            assert!(width <= SAFE_LINE_WIDTH, "{code}: {line:?} is {width}px");
        }
    }

    #[test]
    fn default_description_speaks_the_target_language() {
        assert_eq!(
            default_description("ko_kr", Some("1.2.0")),
            "§f한국어 §7· §f1.2.0\n§7최신 버전은 §amoru.gg"
        );
        assert_eq!(
            default_description("ja_JP", None),
            "§f日本語\n§7最新版は §amoru.gg"
        );
        assert_eq!(
            default_description("es_mx", Some(" ")),
            "§fEspañol\n§7Última versión en §amoru.gg"
        );
        assert_eq!(
            default_description("eo_uy", None),
            "§feo_uy\n§7Latest version at §amoru.gg"
        );
        for (code, ..) in LANGUAGES {
            let text = default_description(code, Some("2.10.3"));
            assert_eq!(fit_description(&text), text, "{code} needs trimming");
        }
    }
}
