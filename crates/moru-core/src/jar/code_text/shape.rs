//! What a text looks like: something to read, or a name for the program.

use std::sync::LazyLock;

use regex::Regex;

/// Two letters in a row, in any script.
pub fn has_word(text: &str) -> bool {
    let mut after_letter = false;
    text.chars().any(|c| {
        let is_word = after_letter && c.is_alphabetic();
        after_letter = c.is_alphabetic();
        is_word
    })
}

/// Whether there is no space in it.
pub fn is_single(text: &str) -> bool {
    !text.trim().contains(char::is_whitespace)
}

/// Whether a text without a space is a word as somebody writes one, such as
/// `Unknown` or `Resetting...`, and not `PlayerEvents` or `Thigh_R`.
pub fn is_word(text: &str) -> bool {
    let word = text.trim_matches(|c: char| !c.is_alphanumeric());
    let mut letters = word.chars();
    let starts = letters
        .next()
        .is_some_and(|c| c.is_uppercase() || c.is_alphabetic() && !c.is_ascii());
    starts
        && letters.clone().next().is_some()
        && letters.all(|c| c.is_lowercase() || c.is_alphabetic() && !c.is_ascii())
}

/// Colours, and the places for values, which hold letters nobody reads. The
/// One Probe has keys as `{*key*}` and styles as `{=style=}`.
static NO_WORDS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"§.|%(?:\d+\$)?[-+#0,( ]*\d*(?:\.\d+)?[a-zA-Z%]|\{(?:\w*|\*[^*{}]*\*|=[^={}]*=)\}|\\u[0-9a-fA-F]{4}|\x01",
    )
    .expect("place pattern compiles")
});

/// What only a program reads, however it is written.
static CODE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?x)
        ^(?:
            [\#@]?[a-z0-9_.\-]+:[a-z0-9_./\-\x01%]+         # an ID
          | [\w$\-%]+(?:\.[\w$\-\x01%]+)+[.:]?           # a name with dots
          | [\w./\\\-%\x01]*[/\\.][\w\-%\x01]+\.[a-z0-9]{2,6} # a file
          | [\w\-%.\x01]+\.(?:json5?|png|toml|txt|nbt|ogg|class|java|zip|jar|lang|properties|cfg|md|ya?ml|xml|mca|dat|snbt|js)
          | (?i:https?|file|jar|mailto|jdbc):\S*
          | www\.\S+
          | [\w<>$]*\(\S*\)(?:[BCDFIJSZV]|\[*L\S+;)         # a method
          | L[\w/$]+;
          | [\w$]+(?:/[\w$]+){2,}                          # a class
          | !?/[a-z]\S*(?:\s.*)?                           # a command
          | [a-z]+(?:[A-Z][a-z0-9]*)+                      # camelCase
          | [a-z0-9]+(?:[_\-][a-z0-9\x01]+)+               # snake_case
          | [A-Z][A-Z0-9]*(?:_[A-Z0-9]+)+                  # A_CONSTANT
          | [\w%\x01.\-\[\]\#]*_[\w%\x01.\-\[\]\#]*          # Kit_%s, [#random_uuid]
          | \W*[A-Za-z]\w*(?:[\[({]\w+=|=\{)[\s\S]*         # what an object says of itself
          | [a-z]\w*(?:\.[a-z]\w*){2,}\s*=.*               # a key and what is behind it
          | [\w\-%\x01]*\*?\.[a-z0-9]{2,5}                 # files of a kind
          | [IVXLCDM]{1,6}                                 # a Roman number
          | st|nd|rd|th                                    # behind a number
          | [\#0-9A-Fa-f\x01x]*[\#0-9\x01][\#0-9A-Fa-f\x01x]* # a number, a colour
          | [A-F]+|[A-F][a-f]|[a-f]{1,2}|[a-f]{6}|[a-f]{8}      # and one without digits
          | (?:q|query|v|variable|t|temp|c|context|math)\.\w.*  # MoLang
          | (?:[^\s=,]+|\w+=[^\s,]+)(?:\ \w+=[^\s,]+)+          # properties
          | (?:\w+:[\w.\-]+[,;]\s?)+\w+:[\w.\-]+              # what a setting is made of
        )$",
    )
    .expect("code pattern compiles")
});

/// Whether there is something to translate in a text the code shows.
pub fn is_translatable(text: &str) -> bool {
    let text = text.trim();
    (!CODE.is_match(text) || explains(text)) && has_word(&NO_WORDS.replace_all(text, " "))
}

/// What programs call something: `greed_seal_discount`, `magicShield`,
/// `sample:shield`, `fireball`.
pub fn is_id(text: &str) -> bool {
    let is_between = |b: u8| matches!(b, b'_' | b'.' | b'/' | b':' | b'-');
    let bytes = text.as_bytes();
    let ends = |b: Option<&u8>| b.is_some_and(|&b| b.is_ascii_alphanumeric());
    (3..=60).contains(&bytes.len())
        && bytes[0].is_ascii_lowercase()
        && !text.contains("//")
        && ends(bytes.last())
        && bytes
            .iter()
            .all(|&b| b.is_ascii_alphanumeric() || is_between(b))
}

/// The same for the name of a constant: `GREED_SEAL`.
pub fn is_constant(text: &str) -> bool {
    let mut letters = text.bytes();
    (3..=60).contains(&text.len())
        && letters
            .next()
            .is_some_and(|letter| letter.is_ascii_uppercase())
        && letters.all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}

/// Whether a line is only what somebody types: `/cu help`, also where the name
/// of the command is a value.
pub fn is_command(line: &str) -> bool {
    static COMMAND: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^/[a-z\x01].*$").expect("command pattern compiles"));
    let line = NO_COLOURS.replace_all(line, "");
    let line = line.trim();
    COMMAND.is_match(line) && !explains(line)
}

static NO_COLOURS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("§.").expect("colour pattern compiles"));

/// A line of help that begins with its command: `/cu log: post links to logs`,
/// `/cu log posts a link to each of the logs`.
fn explains(text: &str) -> bool {
    const SENTENCE: usize = 6;
    let said = text.split_once(": ").or_else(|| text.split_once(" - "));
    let is_word = |word: &&str| {
        let word = word.trim_end_matches(['.', ',', '!', '?']);
        !word.is_empty() && word.chars().all(char::is_alphabetic)
    };
    text.starts_with('/')
        && (said.is_some_and(|(_, said)| said.trim().contains(' '))
            || text.split_whitespace().filter(is_word).count() >= SENTENCE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_is_told_from_a_name() {
        for name in [
            "PlayerEvents",
            "Thigh_R",
            "id",
            "UNKNOWN",
            "Phase1",
            "a.b",
            "x",
        ] {
            assert!(!is_word(name), "{name}");
        }
        for word in ["Unknown", "Resetting...", "[Socket]", "속도", " Close "] {
            assert!(is_word(word) && is_single(word), "{word}");
        }
        assert!(!is_single("Two words"));
    }

    #[test]
    fn what_somebody_types_is_told_from_what_it_does() {
        for command in [
            "/\u{1} help",
            "§a/cu <player> [duration]",
            " /spark profiler open",
        ] {
            assert!(is_command(command), "{command:?}");
        }
        for line in [
            "§a/cu log§7 - post links to logs",
            "\u{1}/\u{1} players sleep",
            "/cu log: post links\nto logs",
            "/\u{1} list will show you a list of all types.",
            "Use /cu help",
        ] {
            assert!(!is_command(line), "{line:?}");
        }
    }

    #[test]
    fn only_words_are_translated() {
        for code in [
            "§a%s",
            "%d%%",
            "{0}",
            "{*tooltip.lootr.chest*}",
            "block.create.shaft",
            "net/minecraft/world/Level",
            "r.%d.%d.mca",
            "XIV",
            "#FF00AA",
            "ffccee",
            "q.bedrock_stateful('cufant', 'cry')",
            "v.pokemon.max_hp * 0.33",
            "Bulbasaur level=10",
            "species=\"\u{1}\" level=\u{1} shiny=yes",
            "FFEEDD",
            "FE",
            "/dh help",
            "https://moru.gg/a",
            "epicDrop",
            "armor_negation",
            "DAMAGE_LAYERS",
            "Multiplayer_\u{1}",
            "[#random_uuid]",
            "Request[state={}, key={}]",
            "  Tiles={",
            "gui.config.name.general => \u{1}",
            "Name:generic.armor, Amount:0.2, Operation:1",
            "*.png",
            "%s.csh",
            "Lcom/foo/Bar;",
            "config/create.toml",
            "0x1F",
            "minecraft:stone",
            "gui.%s.tab",
            "getName()Ljava/lang/String;",
            "nd",
        ] {
            assert!(!is_translatable(code), "{code}");
        }
        for text in [
            "/cu log: post links to logs",
            "Speed: \u{1}",
            "Speed:",
            "Quit",
            "startup",
            "Add",
            "Axe",
            "Facade",
            "B=bold, I=italic",
            "v. good",
            "dead",
            "Run '/dh help' for more",
            "e.g. a pump",
            "§aOn",
            "Eff: %s%%",
            "{=ok=}Ready",
            "Are you sure?",
            "AE2 configuration reloaded",
            "No Train with id \u{1}[...] was found",
        ] {
            assert!(is_translatable(text), "{text}");
        }
    }
}
