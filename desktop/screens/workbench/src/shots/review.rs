//! Going over the lines.

use std::{sync::Arc, time::SystemTime};

use gpui::{Context, Window};
use moru_frame::{
    Place,
    shots::{Shot, shot},
};

use super::place;
use crate::{
    Workbench,
    data::review::{Busy, Change, Draft, MapWaits, Refused, Retranslating, RowStatus},
    review::{Reviewing, View, poses::Looks, side::Shows, tools::Doing},
    sample::Sample,
};

/// Going over these lines, then something done with them.
fn lines(name: &'static str, lines: &'static str) -> Shot<Sample> {
    shot(name, place())
        .data(move |sample: &mut Sample| sample.go_over(lines))
        .then(|screen: &mut Workbench, window, cx| screen.open_review(window, cx))
}

/// Something done on the lines that are gone over.
fn on_lines(
    act: impl Fn(&mut Reviewing, &mut Window, &mut Context<Reviewing>) + 'static,
) -> impl Fn(&mut Workbench, &mut Window, &mut Context<Workbench>) + 'static {
    move |screen, window, cx| {
        let review = screen.reviewing();
        review.update(cx, |review, cx| act(review, window, cx))
    }
}

/// What the tools and the side of the review come to, and what goes wrong there.
fn over_many_lines() -> Vec<Shot<Sample>> {
    let choice = |name| lines(name, "pack").then(on_lines(Reviewing::pose_choice));
    let again = |review: &mut Reviewing, window: &mut Window, cx: &mut Context<Reviewing>| {
        review.pose_tool(Doing::Again, window, cx)
    };
    let many = |name| {
        shot(name, place())
            .data(|sample: &mut Sample| sample.go_over_many(1_200))
            .then(|screen: &mut Workbench, window, cx| screen.open_review(window, cx))
    };
    let beside = |name, shows: Shows| {
        match shows {
            Shows::Fixes => many(name),
            _ => lines(name, "pack"),
        }
        .then(on_lines(move |review, window, cx| {
            review.pose_beside(shows, window, cx)
        }))
    };
    let running = |sample: &mut Sample| {
        let review = sample.review();
        review.busy = Some(Busy::Retranslating);
        review.retranslating = Some(Retranslating {
            done: Some(12),
            rows: 40,
            began: SystemTime::now() - std::time::Duration::from_secs(65),
            stopping: false,
            switched: Some("Claude Sonnet 4.5".into()),
        });
    };
    let answered = |sample: &mut Sample| {
        let review = sample.review();
        let row = |ix: usize| review.rows[ix].clone();
        let change = |ix: usize, after: &str, issues: Vec<(&'static str, bool)>| Change {
            id: row(ix).id,
            before: row(ix).text,
            after: after.to_owned().into(),
            issues: issues
                .into_iter()
                .map(|(why, blocks)| (why.into(), blocks))
                .collect(),
        };
        let draft = Draft {
            changes: vec![
                change(
                    1,
                    "창백한 검을 깨우려면 잔불 코어를 %s에게 가져가세요.",
                    vec![],
                ),
                change(
                    3,
                    "감시자의 대검",
                    vec![(
                        "Translated another way elsewhere: '감시자의 클레이모어'",
                        false,
                    )],
                ),
            ],
            failures: vec![Refused {
                id: row(0).id,
                messages: vec!["no usable model answer".into()],
            }],
            switched: Some("Claude Sonnet 4.5".into()),
        };
        review.draft = Some(Arc::new(draft));
    };
    vec![
        lines("workbench-review-replace", "pack")
            .then(on_lines(|review, window, cx| {
                review.pose_tool(Doing::Replace, window, cx)
            }))
            .then(on_lines(|review, _, cx| {
                review.pose_words("유물 검", "고대 검", cx)
            })),
        lines("workbench-review-replace-draft", "pack")
            .then(on_lines(|review, window, cx| {
                review.pose_tool(Doing::Replace, window, cx)
            }))
            .then(on_lines(|review, _, cx| {
                review.pose_words("유물 검", "고대 검", cx)
            }))
            .then(on_lines(|review, _, cx| review.pose_prepared(cx))),
        lines("workbench-review-term", "pack")
            .then(on_lines(|review, window, cx| {
                review.pose_tool(Doing::Term, window, cx)
            }))
            .then(on_lines(|review, _, cx| {
                review.pose_words("잉걸불 핵", "잔불 코어", cx)
            })),
        many("workbench-review-unify").then(on_lines(|review, window, cx| {
            review.pose_tool(Doing::Unify, window, cx)
        })),
        choice("workbench-review-chosen"),
        choice("workbench-review-again").then(on_lines(again)),
        choice("workbench-review-again-running")
            .data(running)
            .then(on_lines(again)),
        lines("workbench-review-again-draft", "pack")
            .data(answered)
            .then(on_lines(|review, window, cx| {
                review.pose(View::All, None, window, cx)
            })),
        beside("workbench-review-fixes", Shows::Fixes),
        beside("workbench-review-history", Shows::History),
        lines("workbench-review-side", "pack").then(on_lines(|review, window, cx| {
            review.pose_beside(Shows::Terms, window, cx)
        })),
        lines("workbench-review-refused", "pack").then(on_lines(|review, window, cx| {
            review.pose_refused("잔불 코어를 가져가세요.", window, cx)
        })),
        lines("workbench-review-checked", "pack")
            .data(|sample: &mut Sample| {
                let review = sample.review();
                let rows = review.rows.iter().cloned().map(|mut row| {
                    (row.status, row.reviewed) = (RowStatus::Passed, true);
                    row.messages.clear();
                    row
                });
                review.rows = rows.collect();
            })
            .then(on_lines(|review, window, cx| {
                review.pose(View::One, None, window, cx)
            })),
        lines("workbench-review-reading", "pack").data(|sample: &mut Sample| {
            let review = sample.review();
            review.rows = Arc::new([]);
            review.busy = Some(Busy::Reading);
        }),
        lines("workbench-review-trouble", "pack").data(|sample: &mut Sample| {
            sample.review().problem =
                Some("jobs/hollow/state.json: No such file or directory (os error 2)".into())
        }),
        shot("workbench-looks", Place::Check),
        shot("workbench-looks-more", Place::Check)
            .then(|looks: &mut Looks, _, cx| looks.scroll_to(640., cx)),
        shot("workbench-looks-end", Place::Check)
            .then(|looks: &mut Looks, _, cx| looks.scroll_to(1_280., cx)),
    ]
}

pub(super) fn all() -> Vec<Shot<Sample>> {
    let mut shots = over_many_lines();
    let over = |name: &'static str, of: &'static str, view: View, open: Option<usize>| {
        lines(name, of).then(on_lines(move |review, window, cx| {
            review.pose(view, open, window, cx)
        }))
    };
    let map_waits = |name: &'static str, view: View, waits: MapWaits| {
        shot(name, place())
            .data(move |sample: &mut Sample| {
                sample.go_over("scenes");
                sample.review().map_waits = Some(waits);
            })
            .then(|screen: &mut Workbench, window, cx| screen.open_review(window, cx))
            .then(on_lines(move |review, window, cx| {
                review.pose(view, None, window, cx)
            }))
    };
    let read = MapWaits::Reading(Some(62));
    shots.extend([
        map_waits("workbench-review-map-reading", View::Scenes, read),
        map_waits(
            "workbench-review-map-waits",
            View::Scenes,
            MapWaits::OtherWork,
        ),
        map_waits("workbench-review-sign-reading", View::One, read),
        over("workbench-review-one", "pack", View::One, None),
        over("workbench-review-edit", "pack", View::One, None).then(on_lines(Reviewing::edit_one)),
        over("workbench-review-table", "pack", View::All, Some(1)),
        over("workbench-review-map", "scenes", View::Scenes, None),
        over("workbench-review-sign", "scenes", View::One, None),
        over("workbench-review-table-sign", "scenes", View::All, Some(0)),
        over(
            "workbench-review-table-hanging",
            "scenes",
            View::All,
            Some(2),
        ),
        over("workbench-review-table-page", "scenes", View::All, Some(3)),
        over(
            "workbench-review-table-places",
            "scenes",
            View::All,
            Some(4),
        ),
        over(
            "workbench-review-table-message",
            "scenes",
            View::All,
            Some(5),
        ),
        over("workbench-review-table-font", "scenes", View::All, Some(9)),
        over("workbench-review-table-boxes", "scenes", View::All, Some(9))
            .then(on_lines(|review, _, cx| review.pose_boxes(false, cx))),
        over("workbench-review-table-finder", "scenes", View::All, None)
            .then(on_lines(|review, _, cx| review.pose_boxes(false, cx))),
        lines("workbench-review-map-jump", "scenes").then(on_lines(|review, window, cx| {
            review.pose_scene(9, window, cx)
        })),
        lines("workbench-review-one-drawn", "scenes")
            .then(on_lines(|review, _, cx| review.pose_last(cx))),
        over(
            "workbench-review-table-compared",
            "scenes",
            View::All,
            Some(9),
        )
        .then(on_lines(|review, _, cx| review.pose_boxes(true, cx))),
        over(
            "workbench-review-table-drawn",
            "scenes",
            View::All,
            Some(13),
        ),
        over("workbench-review-picture", "map", View::One, None),
        over("workbench-review-pictures", "map", View::Pictures, None),
        over(
            "workbench-review-picture-states",
            "states",
            View::Pictures,
            None,
        ),
        over(
            "workbench-review-pack-pictures",
            "pictures",
            View::Pictures,
            None,
        ),
    ]);
    shots
}
