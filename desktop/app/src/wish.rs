//! What the program was started for: by hand, by a shortcut to a pack, or by a link on moru.gg. The link is a stranger's words, and
//! Windows puts them into the command line as they are. So only the first argument says what is wanted, and nothing may follow
//! a link.

use std::{ffi::OsString, fmt};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Wish {
    /// To see moru.
    #[default]
    See,
    /// This pack, by its id.
    Play(String),
    /// What this address stands for. It may be no link at all; then the screen for links says so.
    Open(String),
}

impl Wish {
    /// `moru --play <id>`, `moru --open moru://…`
    pub fn of(arguments: impl IntoIterator<Item = OsString>) -> Self {
        let mut arguments = arguments.into_iter();
        let first = arguments.next().unwrap_or_default();
        let second = arguments.next();
        let is_all = arguments.next().is_none();
        let text = |text: OsString| text.into_string().unwrap_or_default();
        match (first.to_str(), second) {
            (Some("--play"), Some(id)) if is_all => Self::Play(text(id)),
            (Some("--open"), Some(address)) if is_all => Self::Open(text(address)),
            (Some("--open"), Some(_)) => Self::Open(String::new()),
            _ => Self::See,
        }
    }

    /// What another moru that was started has sent.
    pub fn heard(message: &str) -> Self {
        match message.split_once(' ') {
            Some(("play", id)) => Self::Play(id.to_owned()),
            Some(("open", address)) => Self::Open(address.to_owned()),
            _ => Self::See,
        }
    }
}

/// As it is sent to the moru that is there already.
impl fmt::Display for Wish {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::See => Ok(()),
            Self::Play(id) => write!(f, "play {id}"),
            Self::Open(address) => write!(f, "open {address}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn started(line: &str) -> Wish {
        Wish::of(line.split_whitespace().map(OsString::from))
    }

    #[test]
    fn a_link_can_only_open() {
        let link = "moru://pack/ftb/130";
        assert_eq!(started(""), Wish::See);
        assert_eq!(started("--play one"), Wish::Play("one".into()));
        assert_eq!(started(&format!("--open {link}")), Wish::Open(link.into()));
        // What a link with quotes in it becomes on Windows.
        for more in ["--play one", "--check", "x"] {
            let wish = started(&format!("--open {link} {more}"));
            assert_eq!(wish, Wish::Open(String::new()), "{more}");
        }
        for nothing in ["--open", "--play", "one --play two", "--play one two"] {
            assert_eq!(started(nothing), Wish::See, "{nothing}");
        }
    }

    #[test]
    fn the_other_one_hears_what_was_meant() {
        let all = [
            Wish::See,
            Wish::Play("pack-b8gu".into()),
            Wish::Open("moru://pack/ftb/130".into()),
        ];
        for wish in all {
            assert_eq!(Wish::heard(&wish.to_string()), wish);
        }
    }
}
