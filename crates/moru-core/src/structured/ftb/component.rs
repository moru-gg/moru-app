use super::{BorrowedText, MAX_DEPTH, Picks, Splice, segment_key};
use serde::Deserialize;
use serde_json::value::RawValue;
use std::borrow::Cow;

pub(super) fn parse(text: &str) -> Option<&RawValue> {
    let text = text.trim();
    let bytes = text.as_bytes();
    if !matches!(
        (bytes.first(), bytes.last()),
        (Some(b'{'), Some(b'}')) | (Some(b'['), Some(b']'))
    ) {
        return None;
    }
    // FTB markup such as {@pagebreak} looks like JSON but is plain text.
    serde_json::from_str(text).ok()
}

// Raw slices keep event payloads immutable, including key order, whitespace,
// and number spellings. The descendant component fields are `extra` and what
// shows under the mouse.
#[derive(Deserialize)]
struct Slots<'a> {
    #[serde(borrow)]
    text: Option<&'a RawValue>,
    #[serde(borrow)]
    extra: Option<&'a RawValue>,
    #[serde(borrow, alias = "hoverEvent")]
    hover_event: Option<&'a RawValue>,
}

#[derive(Deserialize)]
struct Hover<'a> {
    #[serde(borrow)]
    action: Option<&'a RawValue>,
    #[serde(borrow)]
    contents: Option<&'a RawValue>,
    #[serde(borrow)]
    value: Option<&'a RawValue>,
}

/// Where a text of a component is: among those it reads as, or the ones under
/// the mouse, each counted by itself.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Segment {
    Shown(usize),
    Hover(usize),
}

pub(super) fn visit<'a>(
    component: &'a RawValue,
    mut visit: impl FnMut(Segment, Cow<'a, str>, &'a str),
) -> Result<(), String> {
    let (mut shown, mut hover) = (0, 0);
    walk(component.get(), 0, false, &mut |text, raw, is_hover| {
        if text.trim().is_empty() {
            return;
        }
        if is_hover {
            visit(Segment::Hover(hover), text, raw);
            hover += 1;
        } else {
            visit(Segment::Shown(shown), text, raw);
            shown += 1;
        }
    })
}

fn walk<'a>(
    raw: &'a str,
    depth: usize,
    is_hover: bool,
    visit: &mut impl FnMut(Cow<'a, str>, &'a str, bool),
) -> Result<(), String> {
    if depth > MAX_DEPTH {
        return Err("FTB Quests embedded component exceeds 64 levels".into());
    }
    match raw.as_bytes().first() {
        Some(b'[') => {
            let items: Vec<&RawValue> = decode(raw)?;
            for item in items {
                walk(item.get(), depth + 1, is_hover, visit)?;
            }
        }
        Some(b'{') => {
            let slots: Slots<'_> = decode(raw)?;
            if let Some(text) = slots.text.filter(|value| value.get().starts_with('"')) {
                walk(text.get(), depth + 1, is_hover, visit)?;
            }
            if let Some(extra) = slots.extra.filter(|value| value.get().starts_with('[')) {
                walk(extra.get(), depth + 1, is_hover, visit)?;
            }
            let event = slots.hover_event;
            if let Some(event) = event.filter(|value| value.get().starts_with('{')) {
                let hover: Hover<'_> = decode(event.get())?;
                let is_text = hover
                    .action
                    .is_some_and(|action| action.get() == r#""show_text""#);
                if let Some(text) = hover.contents.or(hover.value).filter(|_| is_text) {
                    walk(text.get(), depth + 1, true, visit)?;
                }
            }
        }
        Some(b'"') => {
            let BorrowedText(value) = decode(raw)?;
            visit(value, raw, is_hover);
        }
        _ => {}
    }
    Ok(())
}

fn decode<'a, T: Deserialize<'a>>(text: &'a str) -> Result<T, String> {
    serde_json::from_str(text).map_err(|_| "invalid FTB Quests embedded component".into())
}

pub(super) fn apply(
    text: &str,
    component: &RawValue,
    key: &str,
    picks: &mut Picks<'_>,
) -> Result<Option<String>, String> {
    let mut edits = Vec::new();
    visit(component, |index, value, raw| {
        if let Some(change) = picks.take(&segment_key(key, index), &value) {
            let start = raw.as_ptr().addr() - text.as_ptr().addr();
            edits.push((start..start + raw.len(), change));
        }
    })?;
    // Text precedes extra in the legacy segment order, regardless of their
    // storage order. Apply in byte order, not segment-number order.
    edits.sort_unstable_by_key(|(span, _)| span.start);
    let mut output = Splice::new(text.as_bytes());
    for (span, value) in edits {
        serde_json::to_writer(output.replace(span), value)
            .map_err(|error| format!("could not encode FTB Quests component segment: {error}"))?;
    }
    output
        .finish()
        .map(String::from_utf8)
        .transpose()
        .map_err(|error| error.to_string())
}
