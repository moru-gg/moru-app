//! Looking at the pack: what is in it, and whether there is anything to translate at all.

use gpui::{
    AnyElement, Context, Div, IntoElement, ParentElement, SharedString, Styled, Window, div,
    prelude::FluentBuilder, px,
};
use moru_frame::words as common;
use moru_ui::{
    Breadth, Button, Colors, Icon, Single, Type, button, decided, decisions, icon, is_short, plate,
    progress, question, saying, settings, single, stuck, text, waits,
};

use crate::{
    Workbench, bar,
    data::{Act, Check, Looked, MapWay, Pack, Problem, SharedMap, Why},
    figures::count,
    parts,
    start::details,
    words,
};

type Cx<'a> = Context<'a, Workbench>;

pub fn view(screen: &Workbench, check: &Check, window: &mut Window, cx: &mut Cx) -> AnyElement {
    let pack = &check.pack;
    let most = Breadth::Question
        .of(window)
        .map_or(620., |(_, width)| width);
    let page = single("check", &screen.scroll).most(most);
    let page = match &check.looked {
        Looked::Languages | Looked::File { .. } => page.child(bar::line(pack, window, cx)),
        _ => {
            let languages = bar::languages(&check.source, &check.target, cx)
                .on_click(cx.listener(|screen, _, _, cx| screen.open_details(true, cx)));
            page.child(bar::line(pack, window, cx).beside(languages))
        }
    };
    let page = match &check.looked {
        Looked::Checking { done, total } => checking(page, pack.map, *done, *total, window, cx),
        Looked::Languages => {
            let pair = details::languages(&check.source, &check.target, cx);
            page.child(question(words::LANGUAGES.say(cx), window))
                .child(div().mt(px(24.)).child(settings(pair.into())))
        }
        Looked::File {
            file,
            mods,
            comes,
            problem,
            ..
        } => {
            let page = page
                .child(question(words::WITH_MODS.say(cx), window))
                .child(saying(
                    words::counted(words::WITHOUT_MODS, "n", *mods, cx),
                    window,
                    cx,
                ))
                .child(identity(file, window, cx))
                .children(problem.as_ref().map(|problem| trouble(problem, cx)));
            // What the mods are may have to be asked for first.
            let comes = comes.or(screen.installs().then_some(0));
            page.child(install(*mods, comes, cx))
        }
        Looked::SharedMap {
            shared,
            taking,
            problem,
        } => shared_map(page, shared, *taking, problem.as_ref(), window, cx),
        Looked::Nothing { why, job } => {
            let title = match why {
                Why::Translated | Why::Existing | Why::Shown => {
                    let to = words::game_language(&check.target, cx);
                    words::fill(words::ALL_THERE, &[("to", &to)], cx)
                }
                Why::Left(left) => words::lists::stayed(*left, &check.source, cx),
                Why::Empty => words::NO_TEXT.say(cx),
            };
            let back = way_back(pack, cx);
            let row = parts::actions().mt(px(if is_short(window) { 18. } else { 30. }));
            let row = match job {
                Some(job) => {
                    let id = job.clone();
                    let open = button("open", words::SEE_RESULT.say(cx)).primary();
                    let open =
                        open.on_click(cx.listener(move |screen, _, window, cx| {
                            screen.open_job(&id, window, cx)
                        }));
                    row.child(open.large()).child(back.large())
                }
                // A map without a line may keep them in its resource pack.
                None if pack.map && *why == Why::Empty => {
                    let choose = button("map-pack", words::PACK_PICK_BUTTON.say(cx))
                        .primary()
                        .large()
                        .icon(Icon::Package)
                        .on_click(
                            cx.listener(|screen, _, window, cx| screen.turn_pack_menu(window, cx)),
                        );
                    let menu = parts::pack_menu(screen, window, cx).child(choose);
                    row.child(menu).child(back.large())
                }
                None => {
                    let anew = || {
                        let anew = button("anew", words::ALL_ANEW.say(cx)).icon(Icon::Refresh);
                        anew.on_click(
                            cx.listener(|screen, _, _, cx| screen.act(Act::TranslateAnyway, cx)),
                        )
                    };
                    let anew = (*why == Why::Shown).then(anew);
                    row.child(back.primary().large())
                        .children(anew.map(|anew| anew.large()))
                }
            };
            page.child(question(title, window)).child(row)
        }
        Looked::Failed { problem } => {
            let again = button("again", words::CHECK_AGAIN.say(cx))
                .primary()
                .on_click(cx.listener(|screen, _, _, cx| screen.act(Act::CheckAgain, cx)));
            let failed = stuck("failed", Icon::BrokenFile, words::CHECK_FAILED.say(cx))
                .says(words::problem(problem, cx))
                .action(again)
                .action(way_back(pack, cx));
            page.child(match problem.detail.is_empty() {
                true => failed,
                false => failed.raw_cause(common::DETAILS.say(cx), problem.detail.clone()),
            })
        }
    };
    page.into_any_element()
}

fn checking(
    page: Single,
    is_map: bool,
    done: usize,
    total: Option<usize>,
    window: &Window,
    cx: &mut Cx,
) -> Single {
    let p = cx.colors();
    let title = match is_map {
        true => words::CHECKING_MAP,
        false => words::CHECKING,
    };
    let along = match total {
        Some(total) => words::fill(
            words::CHECKED_OF,
            &[("done", &count(done)), ("total", &count(total))],
            cx,
        ),
        None => words::counted(words::CHECKED, "done", done, cx),
    };
    page.child(question(title.say(cx), window))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .mt(px(if is_short(window) { 10. } else { 18. }))
                .child(waits("looks").at_once())
                .when(done > 0, |line| {
                    let along = text(along).style(Type::of(15., 400, 24.));
                    line.child(along.tabular().color(p.fg_2))
                }),
        )
        .children(total.map(|total| {
            let part = done as f32 / total.max(1) as f32;
            progress(part, p.sage, cx).h(px(4.)).mt(px(14.))
        }))
}

fn trouble(problem: &Problem, cx: &Cx) -> Div {
    let line = stuck("trouble", Icon::Alert, words::problem(problem, cx)).in_line();
    let line = match problem.detail.is_empty() {
        true => line,
        false => line.raw_cause(common::DETAILS.say(cx), problem.detail.clone()),
    };
    div().mt(px(14.)).child(line)
}

fn way_back(pack: &Pack, cx: &mut Cx) -> Button {
    let map = pack.map;
    button("way-back", words::way_back(pack).say(cx))
        .on_click(cx.listener(move |screen, _, window, cx| screen.go_back(map, window, cx)))
}

// --- The file of a modpack that isn't here ---

/// The file, and what there is to translate in it alone.
fn identity(file: &SharedString, window: &Window, cx: &Cx) -> Div {
    let p = cx.colors();
    plate(cx)
        .border_color(p.line)
        .flex()
        .items_center()
        .gap(px(14.))
        .mt(px(if is_short(window) { 14. } else { 24. }))
        .px(px(18.))
        .py(px(16.))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(36.))
                .rounded(px(6.))
                .bg(p.bg_deep)
                .child(icon(Icon::Package, 17., p.cream)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .gap(px(3.))
                .child(
                    text(file.clone())
                        .style(Type::of(15., 630, 22.))
                        .ellipsis()
                        .color(p.fg),
                )
                .child(
                    text(words::ONLY_ITS_TEXT.say(cx))
                        .style(Type::of(14., 500, 18.))
                        .wrap()
                        .color(p.fg_muted),
                ),
        )
}

/// Its mods come first, or what it has is translated without them.
fn install(mods: usize, comes: Option<u8>, cx: &mut Cx) -> Div {
    let column = div().flex().flex_col().gap(px(10.)).mt(px(30.));
    let said = |words: SharedString| {
        text(words)
            .style(Type::of(15., 400, 22.))
            .tabular()
            .wrap()
            .centered()
            .color(cx.colors().fg_2)
    };
    if let Some(percent) = comes {
        let coming = words::counted(words::MODS_COME, "n", mods, cx);
        let part = f32::from(percent) / 100.;
        return column
            .child(said(format!("{coming} ({percent}%)").into()))
            .child(progress(part, cx.colors().sage, cx).h(px(4.)));
    }
    let later = said(words::PRICE_LATER.say(cx));
    let whole = button("install", words::INSTALL_FIRST.say(cx))
        .icon(Icon::Download)
        .submit()
        .on_click(cx.listener(|screen, _, _, cx| screen.install(cx)));
    let alone = button("file-only", words::ONLY_THE_FILE.say(cx))
        .ghost()
        .on_click(cx.listener(|screen, _, _, cx| screen.act(Act::TranslateFile, cx)));
    column
        .child(later)
        .child(whole)
        .child(div().flex().justify_center().child(alone))
}

// --- A map's translation on moru.gg ---

fn shared_map(
    page: Single,
    shared: &SharedMap,
    taking: bool,
    problem: Option<&Problem>,
    window: &Window,
    cx: &mut Cx,
) -> Single {
    let as_pack = shared.way == Some(MapWay::Pack);
    let left = shared.of - shared.lines;
    let title = match shared.exact {
        true => words::SHARED_MAP,
        false => words::SHARED_MAP_PART,
    };
    let version = shared.version.as_ref();
    let who = [Some(&shared.name), version, shared.author.as_ref()];
    let who: Vec<&str> = who.into_iter().flatten().map(|part| &**part).collect();
    let fits = format!("{} / {}", count(shared.lines), count(shared.of));
    let (name, number) = match left {
        0 => (words::DOWNLOADS, shared.downloads),
        left => (words::LINES_LEFT, left),
    };
    let page = page
        .child(question(title.say(cx), window))
        .child(saying(who.join(" / "), window, cx))
        .child(decisions(vec![
            decided("fits", words::SHARED_MAP_FIT.say(cx), fits),
            decided("other", name.say(cx), count(number)),
        ]))
        .children(problem.map(|problem| trouble(problem, cx)));
    let column = div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .mt(px(if is_short(window) { 18. } else { 30. }));
    if taking {
        let word = match as_pack {
            true => words::MAKING_PACK,
            false => words::MAKING_COPY,
        };
        let busy = button("take", word.say(cx)).submit().busy(true);
        return page.child(column.child(busy.disabled(true)));
    }
    let word = match (left, as_pack) {
        (0, true) => words::TAKE_PACK,
        (0, false) => words::TAKE_COPY,
        _ => words::TAKE_PART,
    };
    let take = button("take", word.say(cx))
        .icon(Icon::Download)
        .on_click(cx.listener(|screen, _, _, cx| screen.act(Act::TakeShared, cx)));
    let anew = button("anyway", words::TRANSLATE_ANYWAY.say(cx))
        .ghost()
        .on_click(cx.listener(|screen, _, _, cx| screen.act(Act::TranslateAnyway, cx)));
    let anew = div().flex().justify_center().child(anew);
    if left == 0 {
        return page.child(column.child(take.submit()).child(anew));
    }
    let rest = button("rest", words::counted(words::TRANSLATE_REST, "n", left, cx))
        .on_click(cx.listener(|screen, _, _, cx| screen.act(Act::TranslateRest, cx)));
    // Where most of it is there already, having it now is worth more than the rest.
    let column = match shared.lines * 5 >= shared.of * 4 {
        true => column.child(take.submit()).child(rest.wide().tall(46.)),
        false => column.child(rest.submit()).child(take.wide().tall(46.)),
    };
    page.child(column.child(anew))
}
