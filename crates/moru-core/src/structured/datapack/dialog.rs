//! A dialog: a window with text, things to fill in and buttons, which the game
//! has since Java 1.21.6. What a button does stays as it is, and so does an
//! option without a text of its own: a command gets it.
//! https://minecraft.wiki/w/Dialog

use super::command::SourceMap;
use super::loot::Loot;
use super::value::{Kind, Parse, Value};

impl<E> Loot<'_, E>
where
    E: FnMut(&str, &str, Value<'_>, SourceMap<'_>),
{
    pub(super) fn dialog(&mut self, dialog: Value<'_>, map: SourceMap<'_>) -> Parse<()> {
        // Every one has both. A mod may keep something else in such a folder.
        let [Some(_), Some(_)] = dialog.fields(["type", "title"])? else {
            return Ok(());
        };
        dialog.members(|key, value| {
            let key = key.as_ref();
            match key {
                "title" | "external_title" => self.field(key, |loot| loot.emit(value, map)),
                "body" => self.each(key, value, |loot, told| loot.told(told, map)),
                "inputs" => self.each(key, value, |loot, input| loot.asked(input, map)),
                "actions" => self.each(key, value, |loot, button| loot.button(button, map)),
                "action" | "yes" | "no" | "exit_action" => {
                    self.field(key, |loot| loot.button(value, map))
                }
                // The others are IDs.
                "dialogs" => self.each(key, value, |loot, dialog| loot.dialog(dialog, map)),
                _ => Ok(()),
            }
        })
    }

    /// A paragraph, or an item with one beside it.
    fn told(&mut self, told: Value<'_>, map: SourceMap<'_>) -> Parse<()> {
        told.members(|key, value| match key.as_ref() {
            "contents" => self.field("contents", |loot| loot.emit(value, map)),
            "description" => {
                let [contents] = value.fields(["contents"])?;
                let text = contents.unwrap_or(value);
                self.field("description", |loot| loot.emit(text, map))
            }
            "item" => self.field("item", |loot| loot.item(value, map)),
            _ => Ok(()),
        })
    }

    fn asked(&mut self, input: Value<'_>, map: SourceMap<'_>) -> Parse<()> {
        input.members(|key, value| match key.as_ref() {
            "label" => self.field("label", |loot| loot.emit(value, map)),
            "options" => self.each("options", value, |loot, option| {
                match option.fields(["display"])? {
                    [Some(display)] => loot.field("display", |loot| loot.emit(display, map)),
                    _ => Ok(()),
                }
            }),
            _ => Ok(()),
        })
    }

    fn button(&mut self, button: Value<'_>, map: SourceMap<'_>) -> Parse<()> {
        button.members(|key, value| {
            let key = key.as_ref();
            match key {
                "label" | "tooltip" => self.field(key, |loot| loot.emit(value, map)),
                // It can open another one that is written right there.
                "action" => match value.fields(["dialog"])? {
                    [Some(dialog)] => self.field("dialog", |loot| loot.dialog(dialog, map)),
                    _ => Ok(()),
                },
                _ => Ok(()),
            }
        })
    }

    /// The elements of a list, or the one thing that is there instead.
    fn each(
        &mut self,
        key: &str,
        value: Value<'_>,
        mut read: impl FnMut(&mut Self, Value<'_>) -> Parse<()>,
    ) -> Parse<()> {
        self.field(key, |loot| match value.kind {
            Kind::List => loot.list(value, read),
            _ => loot.field("0", |loot| read(loot, value)),
        })
    }
}
