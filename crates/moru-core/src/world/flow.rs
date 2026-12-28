//! A text component as a player reads it: its pieces in the order the game
//! shows them, and apart from them what is read on its own — the tooltip of
//! a word, the arguments of a translation.

use super::look::fonts::Draws;
use super::resources::Resources;
use super::sentence::Part;
use super::visit::{TOO_DEEP, id_of};
use crate::structured::datapack::component;
use crate::structured::datapack::node::Node;
use crate::structured::datapack::value::{Kind, Parse};

/// A piece, and the string its text is in or what the game fills in.
pub(super) struct Piece<N> {
    pub part: Part,
    pub node: N,
    /// The list it is in and its element there, when that is all the element
    /// has. Such pieces can change places: what they look like and what they
    /// do goes along, and what they inherit is the same everywhere in a list.
    pub place: Option<(N, N)>,
    /// What the font it is in makes of its text. Pictures are nothing to
    /// translate, and stand in a text like all the game puts there.
    pub draws: Draws,
}

/// What a text beside the message is to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Beside {
    /// It shows under the pointer.
    Hover,
    /// The game puts it into a translation of its own.
    Argument,
    /// It stands between the names a selector finds.
    Separator,
    /// Who wrote the book, below its title.
    Author,
}

impl<N> Piece<N> {
    /// Something only the game knows, which it puts there itself.
    fn value(node: N) -> Self {
        Piece {
            part: Part::Value,
            node,
            place: None,
            draws: Draws::Letter,
        }
    }
}

type Flow<N> = (Vec<Piece<N>>, Option<Beside>);

/// The message itself, then the texts beside it, of a component that has no
/// more than `room` others around the innermost. What becomes of its words is
/// up to the resource packs.
pub(super) fn read<N: Node>(
    component: N,
    room: usize,
    resources: &Resources,
) -> Parse<Vec<Flow<N>>> {
    let mut beside = vec![(component, None, None)];
    let mut flows = Vec::new();
    while let Some((next, kind, font)) = beside.get(flows.len()).cloned() {
        let mut flow = Vec::new();
        let around = (room, resources, font.as_deref());
        walk(next, around, &mut flow, &mut beside)?;
        flows.push((flow, kind));
    }
    Ok(flows)
}

/// Texts that are read later, and the font around them.
type Later<N> = Vec<(N, Option<Beside>, Option<String>)>;
/// How deep it still goes, the packs, and the font of what is around.
type Around<'a> = (usize, &'a Resources, Option<&'a str>);

fn walk<N: Node>(
    node: N,
    (room, resources, font): Around<'_>,
    flow: &mut Vec<Piece<N>>,
    beside: &mut Later<N>,
) -> Parse<()> {
    let inside = room.checked_sub(1).ok_or(TOO_DEEP)?;
    match node.kind() {
        Kind::String => push(node, None, (resources, font), flow),
        // The first one is what the others inherit from.
        Kind::List => walk_list(node, 1, (inside, resources, font), flow, beside),
        Kind::Object => {
            let parts = component::parts(node)?;
            let own = id_of(&parts.font)?;
            let font = own.as_deref().or(font);
            let [text] = node.fields(["text"])?;
            let filled = parts.filled || text.is_some_and(|text| text.kind() == Kind::Other);
            if let Some(text) = parts
                .text
                .map_or_else(|| said(node, resources), |text| Ok(Some(text)))?
            {
                push(text, event(node)?, (resources, font), flow)?;
            } else if filled {
                flow.push(Piece::value(node));
            }
            if let Some(extra) = parts.extra {
                walk_list(extra, 0, (inside, resources, font), flow, beside)?;
            }
            let font = || font.map(str::to_owned);
            if let Some(with) = parts.with {
                with.items(&mut |item| {
                    beside.push((item, Some(Beside::Argument), font()));
                    Ok(())
                })?;
            }
            let separator = parts.separator;
            beside.extend(separator.map(|text| (text, Some(Beside::Separator), font())));
            // A tooltip begins anew.
            let hover = parts.hover.into_iter().flatten();
            beside.extend(hover.map(|text| (text, Some(Beside::Hover), None)));
            Ok(())
        }
        // A number, or whatever a macro puts there.
        Kind::Other => {
            flow.push(Piece::value(node));
            Ok(())
        }
    }
}

/// The elements of a list, of which those from `free` on have places. When it
/// isn't the first either, that is what the others inherit from.
fn walk_list<N: Node>(
    list: N,
    free: usize,
    (room, resources, font): Around<'_>,
    flow: &mut Vec<Piece<N>>,
    beside: &mut Later<N>,
) -> Parse<()> {
    let mut index = 0;
    let mut first = None;
    list.elements(&mut |element, item| {
        let before = flow.len();
        let around = (room, resources, first.as_deref().or(font));
        walk(item, around, flow, beside)?;
        if let [piece] = &mut flow[before..] {
            piece.place = (index >= free).then_some((list, element));
        }
        if index < free {
            first = font_of(item)?;
        }
        index += 1;
        Ok(())
    })
}

/// The font a component says it is in.
fn font_of<N: Node>(node: N) -> Parse<Option<String>> {
    match node.kind() {
        Kind::Object => id_of(&node.fields(["font"])?[0]),
        Kind::List => {
            let mut first = None;
            node.items(&mut |item| {
                first = first.or(Some(item));
                Ok(())
            })?;
            first.map_or(Ok(None), font_of)
        }
        Kind::String | Kind::Other => Ok(None),
    }
}

/// A map can have its text where the key of a translation goes.
fn said<N: Node>(node: N, resources: &Resources) -> Parse<Option<N>> {
    let [translate] = node.fields(["translate"])?;
    let Some(key) = translate else {
        return Ok(None);
    };
    let text = key.string()?;
    let says = text.is_some_and(|text| resources.says(&text));
    Ok(says.then_some(key))
}

fn push<N: Node>(
    node: N,
    event: Option<&'static str>,
    (resources, font): (&Resources, Option<&str>),
    flow: &mut Vec<Piece<N>>,
) -> Parse<()> {
    if let Some(text) = node.string()?.map(|text| text.into_owned()) {
        let draws = match font {
            Some(font) => resources.fonts.draws(font, &text),
            None => Draws::Letter,
        };
        flow.push(Piece {
            part: match draws {
                Draws::Picture => Part::Value,
                _ => Part::Text { text, event },
            },
            node,
            place: None,
            draws,
        });
    }
    Ok(())
}

/// What the words of a component do besides being read. They have to stay on
/// the screen for it.
fn event<N: Node>(node: N) -> Parse<Option<&'static str>> {
    let [click, clicks, hover, hovers, inserts] = node.fields([
        "clickEvent",
        "click_event",
        "hoverEvent",
        "hover_event",
        "insertion",
    ])?;
    Ok(if click.or(clicks).or(inserts).is_some() {
        Some("click")
    } else {
        hover.or(hovers).map(|_| "hover")
    })
}
