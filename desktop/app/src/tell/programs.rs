//! Where a program of the system's shows the box: `osascript` on a Mac, and on Linux what the desktop has.

use std::process::{Child, Command};

use crate::alone::Question;

/// A question on the screen. It is gone with this.
pub struct Asked(Child);

impl Question for Asked {
    fn answer(&mut self) -> Option<bool> {
        let ended = self.0.try_wait().ok().flatten();
        ended.map(|ended| ended.success())
    }
}

impl Drop for Asked {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

#[cfg(target_os = "macos")]
fn alert(script: &str, words: &[&str]) -> Command {
    let mut alert = Command::new("osascript");
    alert.args(["-e", script]).args(words);
    alert
}

#[cfg(target_os = "macos")]
pub fn show(words: &str, why: &str) {
    const ALERT: &str =
        "on run said\ndisplay alert (item 1 of said) message (item 2 of said) as critical\nend run";
    alert(ALERT, &[words, why]).status().ok();
}

#[cfg(target_os = "macos")]
pub fn ask(words: &str, yes: &str, no: &str) -> Option<Asked> {
    // To cancel is an error there, so only the other button is a success.
    const ALERT: &str = "on run said\n\
        display alert (item 1 of said) as warning buttons {item 3 of said, item 2 of said} default button 1 cancel button 1\n\
        end run";
    alert(ALERT, &[words, yes, no]).spawn().ok().map(Asked)
}

/// Without any of them the terminal has it.
#[cfg(target_os = "linux")]
pub fn show(words: &str, why: &str) {
    let both = format!("{words}\n\n{why}");
    let ways = [
        ("zenity", ["--error", "--no-markup", "--text", &both]),
        ("kdialog", ["--title", crate::NAME, "--error", &both]),
    ];
    for (program, arguments) in ways {
        let shown = Command::new(program).args(arguments).status();
        if shown.is_ok() {
            return;
        }
    }
}

#[cfg(target_os = "linux")]
pub fn ask(words: &str, yes: &str, no: &str) -> Option<Asked> {
    let mut zenity = Command::new("zenity");
    zenity
        .args(["--question", "--no-markup", "--no-wrap", "--default-cancel"])
        .args(["--title", crate::NAME, "--text", words])
        .args(["--ok-label", yes, "--cancel-label", no]);
    let mut kdialog = Command::new("kdialog");
    kdialog
        .args(["--title", crate::NAME, "--warningyesno", words])
        .args(["--yes-label", yes, "--no-label", no]);
    let mut ways = [zenity, kdialog].into_iter();
    ways.find_map(|mut way| way.spawn().ok()).map(Asked)
}
