//! A moru that a test has for itself. Where it asks and which launchers it finds is settled when the program starts, which is
//! why such a test is started anew, with a folder of its own.

use std::{
    env,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::Duration,
};

use gpui::{TestAppContext, TestBackgroundExecutorExt as _};

/// Where a test that was started so finds its folder.
const FOLDER: &str = "APART_TEST_FOLDER";

/// Starts the test with this name, which is ignored otherwise. `site` stands in for moru.gg.
pub fn start(test: &str, folder: &Path, site: &str) {
    assert!(command(test, folder, site).status().unwrap().success());
}

/// The same for whoever wants to see to it himself.
pub fn command(test: &str, folder: &Path, site: &str) -> Command {
    let mut command = Command::new(env::current_exe().unwrap());
    command
        .args(["--exact", test, "--ignored", "--nocapture"])
        .env(FOLDER, folder)
        .env("MORU_SITE", site)
        .env("HOME", folder)
        .env("USERPROFILE", folder)
        .env("APPDATA", folder)
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CODEX_HOME")
        .env_remove("GEMINI_CLI_HOME");
    command
}

/// Its folder. None in one that nobody has started so.
pub fn folder(cx: &TestAppContext) -> Option<PathBuf> {
    // The engine has threads of its own.
    cx.executor().allow_parking();
    env::var_os(FOLDER).map(PathBuf::from)
}

/// Lets everything go on that is under way, on other threads as well. Its clocks are half a second further then.
pub fn go_on(cx: &TestAppContext) {
    cx.run_until_parked();
    thread::sleep(Duration::from_millis(20));
    cx.advance_clock(Duration::from_millis(500));
}

pub fn until(cx: &TestAppContext, is_so: impl Fn() -> bool) -> Result<(), ()> {
    for _ in 0..1000 {
        if is_so() {
            return Ok(());
        }
        go_on(cx);
    }
    Err(())
}
