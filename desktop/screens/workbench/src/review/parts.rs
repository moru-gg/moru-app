//! What more than one view of the lines is made of.

use gpui::{AnyElement, App, Div, Hsla, IntoElement, ParentElement, SharedString, Styled, div, px};
use moru_ui::{Colors, Icon, Mood, Type, icon, icon_button, spinner, text};

use super::{
    Cx, Reviewing,
    text::{changed, marks, message, reasons, shown},
    words as say,
};
use crate::{
    data::review::{Refused, Review, Row, RowId, RowStatus},
    parts::{self, told, told_title},
};

/// A line of the pack: what must stay as it is stands out from the words around it.
pub fn marked(words: &SharedString, style: Type, color: Hsla, cx: &App) -> AnyElement {
    let found = marks(words);
    if found.is_empty() {
        return text(words.clone())
            .style(style)
            .wrap()
            .color(color)
            .into_any_element();
    }
    let p = cx.colors();
    let word = |part: &str| {
        text(part.to_owned())
            .style(style)
            .color(color)
            .into_any_element()
    };
    let mark = |part: &str| {
        let letters = Type {
            size: 11.,
            leading: style.leading,
            ..Type::KEY
        };
        div()
            .flex_none()
            .px(px(5.))
            .rounded(px(4.))
            .bg(p.cream_soft)
            .child(text(part.to_owned()).style(letters).color(p.cream))
            .into_any_element()
    };
    // Each word is an element of its own, so that a line breaks between them.
    let mut lines = vec![Vec::new()];
    let put = |part: &str, lines: &mut Vec<Vec<AnyElement>>| {
        for (ix, line) in part.split('\n').enumerate() {
            if ix > 0 {
                lines.push(Vec::new())
            }
            let last = lines.last_mut().expect("there is a line");
            last.extend(line.split_inclusive(' ').map(word));
        }
    };
    let mut at = 0;
    for range in found {
        put(&words[at..range.start], &mut lines);
        let last = lines.last_mut().expect("there is a line");
        last.push(mark(&words[range.clone()]));
        at = range.end;
    }
    put(&words[at..], &mut lines);
    let least = px(style.size * style.leading);
    div()
        .flex()
        .flex_col()
        .children(lines.into_iter().map(|line| {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .min_h(least)
                .children(line)
        }))
        .into_any_element()
}

/// What a line of the list is about, for `text` and what stands in for it.
pub fn translation(row: &Row) -> SharedString {
    shown(row).unwrap_or(SharedString::new_static("—"))
}

/// The mood of a line that wants to be looked at.
pub fn mood(status: RowStatus) -> Mood {
    match status {
        RowStatus::Failed => Mood::Danger,
        RowStatus::Warning => Mood::Warn,
        _ => Mood::Plain,
    }
}

pub fn status_icon(row: &Row, size: f32, cx: &App) -> Option<AnyElement> {
    let p = cx.colors();
    let mark = match row.status {
        RowStatus::Failed => icon(Icon::CircleX, size, p.danger),
        RowStatus::Warning => icon(Icon::Alert, size, p.warn),
        _ if row.reviewed => icon(Icon::Check, size, p.ok),
        _ if row.is_left_drawn() => icon(Icon::Image, size, p.fg_muted),
        _ => return None,
    };
    Some(mark.into_any_element())
}

/// What has a line translated once more. `is_long`: it has no room where it stands.
pub fn again(row: &Row, is_long: bool) -> moru_frame::Word {
    match is_long {
        _ if row.is_left_drawn() => say::TRANSLATE_ANYWAY,
        true => say::RETRANSLATE_SHORTER,
        false => say::RETRANSLATE,
    }
}

/// All that speaks against a line.
pub fn against(row: &Row, cx: &App) -> Vec<SharedString> {
    let fallback = say::state(row).say(cx);
    reasons(&row.messages, &row.source, fallback, cx)
}

/// What speaks against words that were to be saved.
pub fn refusals(refused: &Refused, source: &str, cx: &App) -> Vec<SharedString> {
    let mut lines: Vec<SharedString> = Vec::new();
    for raw in &refused.messages {
        let line = message(raw, source, cx).unwrap_or_else(|| raw.clone());
        if !lines.contains(&line) {
            lines.push(line)
        }
    }
    if lines.is_empty() {
        lines.push(say::NOT_SAVED.say(cx))
    }
    lines
}

/// A small line of an icon and words on a ground of its mood.
pub fn strip(
    mood: Mood,
    mark: Icon,
    words: impl IntoIterator<Item = SharedString>,
    cx: &App,
) -> Div {
    let p = cx.colors();
    let color = mood.color(p);
    div()
        .flex()
        .items_start()
        .gap(px(6.))
        .px(px(10.))
        .py(px(7.))
        .rounded(px(6.))
        .bg(mood.ground(p))
        .child(div().flex_none().mt(px(2.)).child(icon(mark, 14., color)))
        .child(
            div().flex().flex_col().flex_1().min_w_0().children(
                words
                    .into_iter()
                    .map(|words| text(words).style(Type::NOTE).wrap().color(color)),
            ),
        )
}

/// What went wrong with the last thing that was asked for.
pub fn trouble(screen: &Reviewing, review: &Review, cx: &mut Cx) -> Option<AnyElement> {
    let problem = review.problem.as_ref()?;
    let mut body = vec![told_title(say::NOT_DONE.say(cx))];
    body.extend(message(problem, "", cx).map(|words| parts::told_more(words, cx)));
    body.extend(parts::raw("problem", problem, screen, cx));
    Some(told(Mood::Danger, Icon::Alert, body, cx).into_any_element())
}

pub fn doing(words: SharedString, cx: &App) -> AnyElement {
    let color = cx.colors().fg_muted;
    div()
        .flex()
        .items_center()
        .gap(px(7.))
        .child(spinner(13., color, cx))
        .child(text(words).size(12.5).tabular().color(color))
        .into_any_element()
}

/// What translating these again comes to, for right beside what does it.
pub fn price(review: &Review, rows: &[RowId], cx: &App) -> Option<AnyElement> {
    let (of, asked) = review.price.as_ref()?;
    if of != rows {
        return None;
    }
    let p = cx.colors();
    let (words, color) = match (&asked.cost, &asked.problem) {
        (Some(cost), _) => (parts::price_note(cost, cx), p.fg_muted),
        (None, Some(_)) => (say::PRICE_FAILED.say(cx), p.warn),
        (None, None) => return None,
    };
    Some(
        text(words)
            .style(Type::NOTE)
            .tabular()
            .color(color)
            .into_any_element(),
    )
}

/// How something was and how it is now, with what changed standing out.
pub struct Diff<'a> {
    pub before: Option<&'a str>,
    pub after: &'a str,
    /// What was looked for and what took its place, where that is all that changed.
    pub swap: Option<(&'a str, &'a str)>,
    /// One under the other, not side by side.
    pub stacked: bool,
}

/// `(words, whether they are other words than before)`
type Pieces = Vec<(String, bool)>;

fn compared(diff: &Diff) -> (Pieces, Pieces) {
    let before = diff.before.unwrap_or_default();
    if let Some((find, with)) = diff.swap.filter(|(find, _)| !find.is_empty())
        && before.contains(find)
        && before.replace(find, with) == diff.after
    {
        let swapped = |with: &str| {
            let mut pieces = Pieces::new();
            for (ix, part) in before.split(find).enumerate() {
                if ix > 0 {
                    pieces.push((with.to_owned(), true))
                }
                pieces.push((part.to_owned(), false))
            }
            pieces
        };
        return (swapped(find), swapped(with));
    }
    let (start, end) = changed(before, diff.after);
    let cut = |words: &str| {
        let to = words.len() - end;
        vec![
            (words[..start].to_owned(), false),
            (words[start..to].to_owned(), true),
            (words[to..].to_owned(), false),
        ]
    };
    match diff.before {
        Some(before) => (cut(before), cut(diff.after)),
        None => (vec![("—".to_owned(), false)], cut(diff.after)),
    }
}

pub fn difference(diff: Diff, cx: &App) -> Div {
    let p = cx.colors();
    let (before, after) = compared(&diff);
    let side = |pieces: Pieces, ground: Hsla, color: Hsla, other: Hsla, weight: u16| {
        let words = pieces
            .into_iter()
            .filter(|(words, _)| !words.is_empty())
            .fold(text("").style(Type::NOTE), |line, (words, new)| {
                line.span(words, new.then_some(weight), new.then_some(other))
            });
        div()
            .min_w_0()
            .px(px(8.))
            .py(px(3.))
            .rounded(px(6.))
            .bg(ground)
            .child(words.wrap().color(color))
    };
    let before = side(before, p.danger_soft, p.fg_2, p.danger, 400);
    let after = side(after, p.sage_soft, p.fg, p.ok, 600);
    match diff.stacked {
        true => div()
            .flex()
            .flex_col()
            .gap(px(1.))
            .child(before)
            .child(after),
        false => div()
            .flex()
            .gap(px(6.))
            .child(before.flex_1())
            .child(after.flex_1()),
    }
}

/// The name of a line, and what it would be called to a screen reader.
pub fn key_name(key: &SharedString, color: Hsla) -> impl IntoElement + use<> {
    text(key.clone()).style(Type::KEY).ellipsis().color(color)
}

/// Takes back what was saved last, and reads the lines again: at the end of every row of tools.
pub fn back_and_again(review: &Review, cx: &mut Cx) -> Vec<AnyElement> {
    let busy = review.busy.is_some();
    let back = super::last_batch(review).map(|_| {
        moru_ui::button("take-back", moru_frame::words::UNDO.say(cx))
            .ghost()
            .small()
            .icon(Icon::Undo)
            .keys("Ctrl+Z")
            .disabled(busy)
            .on_click(cx.listener(|review, _, _, cx| review.take_back(cx)))
            .into_any_element()
    });
    let again = icon_button("read-again", Icon::Refresh, say::READ_AGAIN.say(cx))
        .disabled(busy)
        .on_click(cx.listener(|review, _, _, cx| review.read_again(cx)))
        .into_any_element();
    back.into_iter().chain([again]).collect()
}

/// What there is to choose from in a view, what to look for, and what takes back.
pub fn toolbar(
    chips: impl IntoIterator<Item = moru_ui::Chip>,
    search: &gpui::Entity<moru_ui::Field>,
    review: &Review,
    cx: &mut Cx,
) -> Div {
    let last = back_and_again(review, cx);
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(8.))
        .child(div().flex().gap(px(4.)).children(chips))
        .child(
            div()
                .flex_1()
                .flex_basis(px(200.))
                .min_w(px(140.))
                .child(search.clone()),
        )
        .children(last)
}

/// Where there would be something.
pub fn nothing(mark: Icon, words: SharedString, cx: &App) -> Div {
    let p = cx.colors();
    moru_ui::plate(cx)
        .flex()
        .flex_col()
        .items_center()
        .gap(px(8.))
        .px(px(20.))
        .py(px(44.))
        .child(icon(mark, 22., p.fg_subtle))
        .child(text(words).size(12.5).color(p.fg_muted))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(pieces: Pieces) -> String {
        pieces
            .into_iter()
            .map(|(words, new)| if new { format!("[{words}]") } else { words })
            .collect()
    }

    #[test]
    fn only_what_changed_stands_out() {
        let diff = |before, after, swap| {
            let (before, after) = compared(&Diff {
                before,
                after,
                swap,
                stacked: false,
            });
            (told(before), told(after))
        };
        assert_eq!(
            diff(Some("유물 검과 검"), "유물 칼과 칼", Some(("검", "칼"))),
            ("유물 [검]과 [검]".into(), "유물 [칼]과 [칼]".into())
        );
        assert_eq!(
            diff(Some("유물 검 하나"), "유물 큰칼 하나", None),
            ("유물 [검] 하나".into(), "유물 [큰칼] 하나".into())
        );
        assert_eq!(diff(None, "새 글", None), ("—".into(), "[새 글]".into()));
    }
}
