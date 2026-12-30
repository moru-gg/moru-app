//! A finished translation, what is asked before it is shared, and its files.

use moru_frame::shots::{Shot, shot};

use super::{place, state};
use crate::{Workbench, data::Problem, sample::Sample};

const STATES: &[&str] = &[
    "done",
    "done-left",
    "done-saved",
    "done-file",
    "done-not-in",
    "done-taken-out",
    "done-taken-out-kept",
    "done-mangchi",
    "done-mangchi-playing",
    "done-mangchi-restart",
    "done-mangchi-language",
    "done-mangchi-playing-language",
    // Rarer ones.
    "done-playing",
    "done-elsewhere",
    "done-edited",
    "done-unsure",
    "done-folder",
    "done-in-use",
    "done-not-in-other",
    "done-retrying",
    "done-unread",
    "done-older",
    "done-taken",
    "done-unshared",
    // Maps, as they are drawn.
    "done-map",
    "done-map-undo",
    "done-map-zip",
    "done-map-pack",
    "done-map-standalone",
    // And as they are when something else comes of them.
    "workbench-done-map-back",
    "workbench-done-map-restored",
    "workbench-done-map-backing",
    "workbench-done-map-open",
    "workbench-done-map-playing",
    "workbench-done-map-both",
    "workbench-done-map-pack-played",
    "workbench-done-map-copy",
    "workbench-done-map-failed",
    "workbench-done-pictures-unread",
    "workbench-done-pictures-blind",
];

/// Those in which moru.gg is what somebody looks at.
const SHARING: &[&str] = &[
    "done-asking",
    "done-asking-signed",
    "done-name",
    "done-sending",
    "done-waiting",
    "done-shared",
    "done-asking-joins",
    "done-asking-failed",
    "done-asking-based",
    "done-asking-supplement",
    "done-asking-part",
    "done-shared-edited",
];

pub(super) fn all() -> Vec<Shot<Sample>> {
    let mut shots: Vec<_> = STATES.iter().copied().map(state).collect();
    shots.extend(SHARING.iter().copied().map(|name| {
        let shot = match name {
            "done-waiting" => state(name).bar(|bar| bar.offline = true),
            _ => state(name),
        };
        shot.then(|screen: &mut Workbench, window, cx| screen.open_sharing(window, cx))
    }));
    let more = |name, of: &'static str| {
        shot(name, place())
            .data(move |sample: &mut Sample| sample.show(of))
            .then(|screen: &mut Workbench, _, cx| screen.show_more(cx))
    };
    let export = |name, of: &'static str| {
        shot(name, place())
            .data(move |sample: &mut Sample| sample.show(of))
            .then(|screen: &mut Workbench, _, cx| screen.open_export(cx))
    };
    let problem = |code: &str, detail: &str| Problem {
        code: code.to_owned().into(),
        detail: detail.to_owned().into(),
    };
    shots.extend([
        more("done-more", "done-left"),
        more("done-more-pricing", "done-left-pricing"),
        export("done-export", "done-left"),
        export("done-export-failed", "done").data(move |sample: &mut Sample| {
            let raw = "C:\\Program Files\\moru: access denied";
            sample.files().problem = Some(problem("export-denied", raw))
        }),
    ]);
    shots
}
