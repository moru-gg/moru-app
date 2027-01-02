//! What a maker writes about a version, taken apart into headings and lines. Modrinth has Markdown, CurseForge HTML, and
//! people write either as they like.

use moru_pack::data::Note;

/// More than anybody reads in a pane, and in one line of it.
const LINES: usize = 200;
const LETTERS: usize = 2000;

/// Headings with what stands under them. What comes before the first heading has none.
pub(super) fn notes(text: &str) -> Vec<Note> {
    let text = without_tags(text);
    let mut notes: Vec<(String, Vec<String>)> = Vec::new();
    let mut is_code = false;
    for line in text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .take(LINES)
    {
        let line = line.trim();
        let cut = line.char_indices().nth(LETTERS);
        let line = cut.map_or(line, |(end, _)| &line[..end]);
        if line.starts_with("```") {
            is_code = !is_code;
            continue;
        }
        if let Some(title) = heading(line).filter(|_| !is_code) {
            notes.push((plain(title), Vec::new()));
            continue;
        }
        let mut line = plain(item(line));
        // Rules and what is left of a table's frame.
        if !line.chars().any(char::is_alphanumeric) {
            continue;
        }
        line.extend(cut.map(|_| '…'));
        match notes.last_mut() {
            Some((_, lines)) => lines.push(line),
            None => notes.push((String::new(), vec![line])),
        }
    }
    notes.retain(|(title, lines)| !title.is_empty() || !lines.is_empty());
    let note = |(title, lines): (String, Vec<String>)| Note {
        title: title.into(),
        lines: lines.into_iter().map(Into::into).collect(),
    };
    notes.into_iter().map(note).collect()
}

/// `## Added`, or a line that is all bold.
fn heading(line: &str) -> Option<&str> {
    let title = line.trim_start_matches('#');
    if title.len() < line.len() && title.starts_with(' ') {
        return Some(title.trim().trim_end_matches('#').trim());
    }
    let bold = line.strip_prefix("**")?.strip_suffix("**")?;
    (!bold.contains("**")).then(|| bold.trim_end_matches(':'))
}

/// A line without the mark of the list it is in.
fn item(line: &str) -> &str {
    let line = line.trim_start_matches(['>', ' ']);
    for mark in ["- [ ] ", "- [x] ", "- ", "* ", "+ ", "• "] {
        if let Some(rest) = line.strip_prefix(mark) {
            return rest;
        }
    }
    let number = line.trim_start_matches(|letter: char| letter.is_ascii_digit());
    match number.strip_prefix(". ") {
        Some(rest) if number.len() < line.len() => rest,
        _ => line,
    }
}

/// Without emphasis, pictures and the addresses of links.
fn plain(line: &str) -> String {
    let mut plain = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(letter) = rest.chars().next() {
        if letter == '!' && rest[1..].starts_with('[') {
            // A picture says nothing in a line of text.
            if let Some((_, after)) = link(&rest[1..]) {
                rest = after;
                continue;
            }
        }
        if letter == '['
            && let Some((words, after)) = link(rest)
        {
            plain.push_str(&self::plain(words));
            rest = after;
            continue;
        }
        if letter == '\\' && rest.len() > 1 {
            rest = &rest[1..];
            let next = rest.chars().next().unwrap_or_default();
            plain.push(next);
            rest = &rest[next.len_utf8()..];
            continue;
        }
        if !matches!(letter, '*' | '`' | '~') {
            plain.push(letter);
        }
        rest = &rest[letter.len_utf8()..];
    }
    let plain = plain.trim();
    // `_so_` too, but not in the middle of a file's name.
    let plain = plain
        .split(' ')
        .map(|word| word.trim_matches('_'))
        .collect::<Vec<_>>();
    plain.join(" ")
}

/// `[words](address)` and what comes after it.
fn link(text: &str) -> Option<(&str, &str)> {
    let mut depth = 0_u32;
    let end = text.char_indices().find_map(|(at, letter)| {
        match letter {
            '[' => depth += 1,
            ']' => depth -= 1,
            _ => {}
        }
        (depth == 0).then_some(at)
    })?;
    let address = text[end + 1..].strip_prefix('(')?;
    let close = address.find(')')?;
    Some((&text[1..end], &address[close + 1..]))
}

/// HTML as text: what stands in tags of its own gets lines of its own.
fn without_tags(text: &str) -> String {
    if !text.contains('<') && !text.contains('&') {
        return text.to_owned();
    }
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        plain.push_str(&rest[..at]);
        let tag = &rest[at + 1..];
        let is_tag = tag.starts_with(|letter: char| {
            letter.is_ascii_alphabetic() || matches!(letter, '/' | '!')
        });
        if !is_tag {
            plain.push('<');
            rest = tag;
            continue;
        }
        // Without an end there are no more of them.
        let Some(end) = tag.find('>') else {
            rest = &rest[at..];
            break;
        };
        let name = tag[..end].trim_start_matches('/');
        let name = name
            .split(|letter: char| !letter.is_ascii_alphanumeric())
            .next();
        let is_end = tag.starts_with('/');
        match name.unwrap_or_default().to_ascii_lowercase().as_str() {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" if !is_end => plain.push_str("\n# "),
            "li" if !is_end => plain.push_str("\n- "),
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "li" | "p" | "br" | "div" | "ul" | "ol"
            | "tr" | "details" | "summary" => plain.push('\n'),
            _ => {}
        }
        rest = &tag[end + 1..];
    }
    plain.push_str(rest);
    for (name, letter) in [
        ("&nbsp;", " "),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#39;", "'"),
        ("&amp;", "&"),
    ] {
        if plain.contains(name) {
            plain = plain.replace(name, letter);
        }
    }
    plain
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Vec<(String, Vec<String>)> {
        notes(text)
            .into_iter()
            .map(|note| {
                let lines = note.lines.iter().map(ToString::to_string).collect();
                (note.title.to_string(), lines)
            })
            .collect()
    }

    fn note(title: &str, lines: &[&str]) -> (String, Vec<String>) {
        (
            title.to_owned(),
            lines.iter().map(ToString::to_string).collect(),
        )
    }

    #[test]
    fn markdown_becomes_headings_and_lines() {
        let text = "This is the release for **1.21.1**!\r\n\r\n---\r\n### Added\r\n\
            - [Sodium](https://modrinth.com/mod/sodium) `0.6.5`\r\n* _Iris_ (by @coderbot)\r\n\
            **Removed:**\r\n1. my_mod.jar\r\n![banner](https://cdn/x.png)\r\n\
            - [ ] a [link [in] brackets](http://x) stays\r\n";
        assert_eq!(
            read(text),
            [
                note("", &["This is the release for 1.21.1!"]),
                note("Added", &["Sodium 0.6.5", "Iris (by @coderbot)"]),
                note("Removed", &["my_mod.jar", "a link [in] brackets stays"]),
            ]
        );
    }

    #[test]
    fn html_reads_the_same() {
        let text = "<h2 class=\"x\">Fixed</h2><ul><li><p>Crash &amp; burn</p></li><li>A &lt; B</li></ul><hr/><p>Bye</p>";
        assert_eq!(
            read(text),
            [note("Fixed", &["Crash & burn", "A < B", "Bye"])]
        );
    }

    #[test]
    fn what_only_looks_like_it_stays_as_it_is() {
        assert_eq!(
            read("#1 fix\nx < y && y > z\n[no link]\n\\*star\\*\n안녕 <3"),
            [note(
                "",
                &["#1 fix", "x < y && y > z", "[no link]", "*star*", "안녕 <3"]
            )]
        );
        assert!(read("").is_empty() && read("\n---\n***\n").is_empty());
    }

    /// A program may have written it, and a window waits until it is read.
    #[test]
    fn a_line_is_read_as_far_as_anybody_would() {
        let whole = "a".repeat(LETTERS);
        assert_eq!(read(&whole), [note("", &[&whole])]);
        assert_eq!(
            read(&format!("{whole}b\nc")),
            [note("", &[&format!("{whole}…"), "c"])]
        );

        let links = [("[", "](a)"), ("![", "](a)"), ("[", "")];
        for (begin, end) in links {
            let line = format!("{}x{}", begin.repeat(20_000), end.repeat(20_000));
            assert_eq!(
                read(&format!("{line}\n- Fixed a crash")),
                [note("", &["Fixed a crash"])]
            );
        }
        assert_eq!(
            read("a <b without an end"),
            [note("", &["a <b without an end"])]
        );
        let tags = "<a".repeat(100_000);
        assert_eq!(
            read(&tags),
            [note("", &[&format!("{}…", &tags[..LETTERS])])]
        );
    }
}
