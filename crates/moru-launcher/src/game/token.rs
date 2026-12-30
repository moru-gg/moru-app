//! What a player gets into servers with. It is good for a day, and every
//! launcher hands it over as an argument: old games, loaders and Java itself
//! write it down, and people post those files when something went wrong.

use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::bytes::Regex;

use crate::time::millis;

/// Behind the words it is written down with, and wherever something looks like
/// one of Mojang's: two objects of JSON in base64, and a signature that may be
/// cut off.
static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
    let token = r"(?-u)(?:token:|--accessToken,? )([\w.-]+)|(eyJ[\w-]*\.eyJ[\w.-]*)";
    Regex::new(token).expect("it is a regular expression")
});

/// How much of a file is looked through in one go.
const PIECE: usize = 1024 * 1024;
/// None of them is longer.
const LONGEST: usize = 16 * 1024;
/// So much earlier than it was, in milliseconds, a disk may say that a file
/// was written.
const COARSE: u64 = 2_000;

/// Where they are. All of them lie before `until`, with what comes before them.
fn tokens(said: &[u8], until: usize) -> impl Iterator<Item = Range<usize>> {
    let found = TOKEN.captures_iter(said);
    let found =
        found.filter_map(|found| Some((found.get(0)?.start(), found.iter().flatten().last()?)));
    found
        .take_while(move |(start, _)| *start < until)
        .map(|(_, token)| token.range())
}

/// The same words without one.
pub(super) fn hide(mut text: String) -> String {
    let found: Vec<_> = tokens(text.as_bytes(), text.len()).collect();
    for token in found.into_iter().rev() {
        text.replace_range(token, "…");
    }
    text
}

/// Takes them out of everything that was written down about a game since it
/// began. It may still be writing.
pub(super) fn conceal(log: &Path, game: &Path, pid: u32, since: u64) {
    let is_new = |path: &PathBuf| {
        let written = path.metadata().and_then(|found| found.modified());
        written.is_ok_and(|at| millis(at) + COARSE >= since)
    };
    let folders = ["logs", "crash-reports"].map(|folder| fs::read_dir(game.join(folder)));
    let theirs = folders.into_iter().flatten().flatten().flatten();
    let theirs = theirs.map(|entry| entry.path()).filter(|path| {
        // Those of other days are packed.
        path.extension().is_some_and(|kind| kind != "gz")
    });
    let ours = [log.to_owned(), game.join(java_report(pid))];
    for path in ours.into_iter().chain(theirs).filter(is_new) {
        // One that somebody keeps shut meanwhile has its turn again when the
        // game has ended.
        let _ = conceal_in(&path);
    }
}

/// What Java calls its own report when it ends in the middle of something.
pub(super) fn java_report(pid: u32) -> String {
    format!("hs_err_pid{pid}.log")
}

/// Everything else in the file stays where it is, for whoever writes on.
fn conceal_in(path: &Path) -> io::Result<()> {
    let mut file = File::options().read(true).write(true).open(path)?;
    let (mut at, mut said) = (0, Vec::with_capacity(PIECE + LONGEST));
    loop {
        said.clear();
        file.seek(SeekFrom::Start(at))?;
        (&mut file)
            .take((PIECE + LONGEST) as u64)
            .read_to_end(&mut said)?;
        let is_last = said.len() < PIECE + LONGEST;
        // One that begins behind that comes whole with the next piece.
        let until = if is_last { said.len() } else { PIECE };
        for token in tokens(&said, until) {
            file.seek(SeekFrom::Start(at + token.start as u64))?;
            file.write_all(&vec![b'*'; token.len()])?;
        }
        if is_last {
            return Ok(());
        }
        at += PIECE as u64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake;

    #[test]
    fn a_token_is_never_shown() {
        for (said, shown) in [
            (
                "(Session ID is token:0a1b:0123)",
                "(Session ID is token:…:0123)",
            ),
            (
                "[--accessToken, 0a1b, --clientId, ]",
                "[--accessToken, …, --clientId, ]",
            ),
            (
                "Main --accessToken 0a1b --width 1",
                "Main --accessToken … --width 1",
            ),
            ("no Discord token: none", "no Discord token: none"),
        ] {
            assert_eq!(hide(said.to_owned()), shown);
        }
        let token = fake::token("c2ln-_");
        for said in [
            r#"{"accessToken":"IT"}"#,
            "Bearer IT",
            "인증 IT, IT",
            "token:IT:1",
        ] {
            assert_eq!(hide(said.replace("IT", &token)), said.replace("IT", "…"));
        }
        // Java cuts what is too long for it.
        let signature = token.rfind('.').unwrap();
        for cut in [signature - 2, signature, signature + 2] {
            assert_eq!(hide(token[..cut].to_owned()), "…");
        }
        // Skins come as an object of JSON as well.
        let skin = token.split('.').next().unwrap();
        assert_eq!(hide(skin.to_owned()), skin);
    }

    #[test]
    fn it_goes_out_of_a_file_of_any_length_and_nothing_else_moves() {
        let folder = tempfile::tempdir().unwrap();
        let log = folder.path().join("log.txt");
        let token = fake::token(&"c".repeat(LONGEST / 2));
        for before in [
            0,
            PIECE - 20,
            PIECE - 4,
            PIECE,
            PIECE + LONGEST - 4,
            3 * PIECE,
        ] {
            let written = |token: &str| {
                let before = "말 ".repeat(before / 4);
                format!("{before} token:{token}: and so on")
            };
            fs::write(&log, written(&token)).unwrap();
            conceal(&log, folder.path(), 1, 0);
            let left = fs::read_to_string(&log).unwrap();
            let same = written(&"*".repeat(token.len()));
            assert!(left == same, "after {before}");
        }
    }
}
