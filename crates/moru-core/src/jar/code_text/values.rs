//! What the code puts into the lines of a language file: `%s left` with a
//! number, `%s is sold out` with the name of an item.

use std::borrow::Cow;
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::placeholder;

/// What stands for a `%s` in the game.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineValue {
    Number,
    /// The name of an item, and so on for the others.
    Item,
    Block,
    Entity,
    Player,
    /// Where something is: coordinates, a dimension.
    Place,
    /// A key of the keyboard: `Left Shift`.
    Key,
    /// A text that nothing more is known of: a name, or a number that is
    /// written out already.
    Text,
    /// Only how what comes behind it looks: a colour.
    Style,
    /// One of a few texts that the code chooses from: `["", "s"]`.
    OneOf(Vec<String>),
    #[default]
    Unknown,
}

impl LineValue {
    /// Whether it is said as it is, and no number or colour.
    fn is_text(&self) -> bool {
        !matches!(
            self,
            LineValue::Number | LineValue::Style | LineValue::Unknown
        )
    }

    pub fn one_of(texts: Vec<String>) -> Self {
        let is_color = |text: &String| {
            let mut letters = text.chars();
            while let Some(letter) = letters.next() {
                if letter != '§' || letters.next().is_none() {
                    return false;
                }
            }
            true
        };
        if texts.iter().all(String::is_empty) {
            LineValue::Unknown
        } else if texts.iter().all(is_color) {
            LineValue::Style
        } else {
            LineValue::OneOf(texts)
        }
    }
}

/// What the game puts at the tokens a model sees in `text`, by the places of
/// `values`: `{{ARG1}} is a number, {{ARG2}} is a player's name`.
pub fn values_note(text: &str, values: &[LineValue]) -> Option<String> {
    let text = placeholder::shield(text);
    let mut told: Vec<String> = Vec::new();
    for one in text.placeholders.iter().rev() {
        let value = one
            .place()
            .and_then(|place| values.get(place.checked_sub(1)?));
        let Some(what) = value.and_then(value_name) else {
            continue;
        };
        let what = format!("{} is {what}", one.token);
        // `%d` says so itself.
        let is_said = value == Some(&LineValue::Number) && !one.original.ends_with('s');
        if !is_said && !told.contains(&what) {
            told.push(what);
        }
    }
    (!told.is_empty()).then(|| told.join(", "))
}

fn value_name(value: &LineValue) -> Option<Cow<'static, str>> {
    Some(Cow::Borrowed(match value {
        LineValue::Number => "a number",
        LineValue::Item => "an item's name",
        LineValue::Block => "a block's name",
        LineValue::Entity => "a mob's name",
        LineValue::Player => "a player's name",
        LineValue::Place => "coordinates or a dimension",
        LineValue::Key => "a key to press",
        LineValue::Text => "a name or another text",
        LineValue::Style => "the colour of what follows it",
        LineValue::OneOf(texts) => {
            let texts = texts.iter().map(|text| match &*placeholder::plain(text) {
                "" => "nothing".to_owned(),
                text => format!("\"{text}\""),
            });
            return Some(Cow::Owned(texts.collect::<Vec<_>>().join(" or ")));
        }
        LineValue::Unknown => return None,
    }))
}

/// What a value of this type is, whatever gives it.
pub fn of(desc: &str) -> Option<LineValue> {
    Some(match desc {
        "I" | "J" | "F" | "D" | "S" | "B" => LineValue::Number,
        "Ljava/lang/Integer;" | "Ljava/lang/Long;" | "Ljava/lang/Float;" | "Ljava/lang/Double;" => {
            LineValue::Number
        }
        "Z" => LineValue::OneOf(vec!["true".to_owned(), "false".to_owned()]),
        _ => return None,
    })
}

/// What the places of a text that the code formats say of its values: `%d` is
/// a number, whatever that is.
pub fn read(text: &str, values: &mut [LineValue]) {
    static PLACE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"%(?:(\d+)\$)?[-+#0,( ]*\d*(?:\.\d+)?([a-zA-Z%])")
            .expect("place pattern compiles")
    });
    if text.contains('\u{1}') {
        return;
    }
    let mut next = 0;
    for place in PLACE.captures_iter(text).filter(|place| &place[2] != "%") {
        let at = match place
            .get(1)
            .and_then(|at| at.as_str().parse::<usize>().ok())
        {
            Some(at) => at.saturating_sub(1),
            None => {
                next += 1;
                next - 1
            }
        };
        if let Some(value) = values.get_mut(at)
            && matches!(&place[2], "d" | "f" | "x" | "X" | "e" | "g" | "o")
        {
            *value = LineValue::Number;
        }
    }
}

/// What a call gives, as far as its name says.
pub fn given(owner: &str, name: &str, desc: &str) -> LineValue {
    let class = owner.rsplit(['/', '$']).next().unwrap_or(owner);
    let gives = desc.rsplit(')').next().unwrap_or(desc);
    let is_number = matches!(
        (owner, name),
        (
            "java/lang/Integer"
                | "java/lang/Long"
                | "java/lang/Float"
                | "java/lang/Double"
                | "java/lang/Short"
                | "java/lang/Byte",
            "valueOf" | "toString"
        ) | ("java/lang/String", "valueOf")
            | (
                "java/text/DecimalFormat" | "java/text/NumberFormat",
                "format"
            )
    );
    if is_number {
        let of = desc.trim_start_matches('(').as_bytes().first();
        return match of {
            Some(b'I' | b'J' | b'F' | b'D' | b'S' | b'B') => LineValue::Number,
            // `Integer.valueOf("5")` is one too.
            _ if gives == "Ljava/lang/String;" => LineValue::Text,
            _ => LineValue::Number,
        };
    }
    let is_text = gives == "Ljava/lang/String;"
        || gives.contains("Component")
        || matches!(
            gives,
            "Lnet/minecraft/class_2561;" | "Lnet/minecraft/class_5250;"
        );
    if !is_text {
        return LineValue::Unknown;
    }
    let is_of_player = matches!(
        class,
        "Player"
            | "ServerPlayer"
            | "LocalPlayer"
            | "AbstractClientPlayer"
            | "PlayerEntity"
            | "ServerPlayerEntity"
            | "ClientPlayerEntity"
            | "EntityPlayer"
            | "EntityPlayerMP"
            | "EntityPlayerSP"
            | "GameProfile"
            | "class_1657"
            | "class_3222"
            | "class_746"
    );
    // A chest that opens has a name by the same method.
    let is_of_entity = matches!(
        class,
        "Entity"
            | "LivingEntity"
            | "Mob"
            | "PathfinderMob"
            | "Animal"
            | "TamableAnimal"
            | "EntityLivingBase"
            | "EntityLiving"
            | "EntityCreature"
            | "class_1297"
            | "class_1309"
            | "class_1308"
            | "class_1314"
            | "class_1429"
            | "class_1321"
    );
    match (class, name) {
        // ItemStack.getHoverName, getDisplayName and getItemName
        (_, "m_41786_" | "method_7964" | "func_200301_q" | "func_82833_r" | "m_41611_")
        | (_, "method_7954" | "func_151000_E")
        | ("ItemStack", "getHoverName" | "getDisplayName" | "getItemName" | "getTextComponent")
        // Item.getName and getDescription
        | (_, "m_7626_" | "m_41466_" | "method_7864" | "method_7848" | "func_200295_i" | "func_200296_o")
        | ("Item", "getName" | "getDescription") => LineValue::Item,
        // Block.getName, getLocalizedName
        (_, "m_49954_" | "method_9518" | "func_235333_g_" | "func_149732_F")
        | ("Block", "getName" | "getLocalizedName") => LineValue::Block,
        // Entity.getName and getDisplayName
        (_, "m_7755_" | "method_5477" | "func_200200_C_" | "func_70005_c_" | "getName")
        | (_, "m_5446_" | "method_5476" | "func_145748_c_" | "getDisplayName")
            if is_of_player || is_of_entity =>
        {
            if is_of_player { LineValue::Player } else { LineValue::Entity }
        }
        // EntityType.getDescription
        (_, "m_20676_" | "method_5897" | "func_212546_e") | ("EntityType", "getDescription") => {
            LineValue::Entity
        }
        // KeyMapping.getTranslatedKeyMessage, GameSettings.getKeyDisplayString
        (_, "m_90863_" | "method_16007" | "func_238171_j_" | "func_74298_c")
        | ("KeyMapping", "getTranslatedKeyMessage")
        // Component.keybind
        | (_, "m_237117_" | "method_43472")
        | ("Component", "keybind") => LineValue::Key,
        // Vec3i.toShortString
        (_, "m_123344_" | "method_23854" | "func_229422_x_")
        | ("BlockPos" | "Vec3i", "toShortString") => LineValue::Place,
        _ => LineValue::Text,
    }
}

/// Whether a call gives what it is called on, only looking different, or as a
/// plain text.
pub fn stays(name: &str) -> bool {
    matches!(
        name,
        "getString"
            | "getFormattedText"
            | "getUnformattedText"
            | "func_150254_d"
            | "func_150260_c"
            | "copy"
            | "plainCopy"
            | "withStyle"
            | "m_6881_"
            | "m_6879_"
            | "m_130940_"
            | "m_130948_"
            | "m_130944_"
            | "m_130938_"
            | "method_27661"
            | "method_27662"
            | "method_27692"
            | "method_10862"
            | "method_27694"
            | "method_27695"
            | "func_230532_e_"
            | "func_240699_a_"
            | "func_230530_a_"
            | "func_240700_a_"
            | "func_150255_a"
    )
}

/// The values of one line, as two places in the code put them in. Where they
/// put in different things nobody knows.
pub fn both(known: &mut Vec<LineValue>, other: Vec<LineValue>) {
    for (at, value) in other.into_iter().enumerate() {
        match known.get_mut(at) {
            Some(known) if *known != value => {
                *known = match known.is_text() && value.is_text() {
                    true => LineValue::Text,
                    false => LineValue::Unknown,
                }
            }
            Some(_) => {}
            None => known.push(value),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_call_gives_is_told_by_its_name() {
        for (owner, name, desc, is) in [
            (
                "java/lang/Integer",
                "valueOf",
                "(I)Ljava/lang/Integer;",
                LineValue::Number,
            ),
            (
                "java/lang/String",
                "valueOf",
                "(D)Ljava/lang/String;",
                LineValue::Number,
            ),
            (
                "java/lang/String",
                "valueOf",
                "(Ljava/lang/Object;)Ljava/lang/String;",
                LineValue::Text,
            ),
            (
                "net/minecraft/item/ItemStack",
                "func_82833_r",
                "()Ljava/lang/String;",
                LineValue::Item,
            ),
            (
                "net/minecraft/class_1799",
                "method_7964",
                "()Lnet/minecraft/class_2561;",
                LineValue::Item,
            ),
            (
                "net/minecraft/class_1657",
                "method_5477",
                "()Lnet/minecraft/class_2561;",
                LineValue::Player,
            ),
            (
                "net/minecraft/class_1309",
                "method_5477",
                "()Lnet/minecraft/class_2561;",
                LineValue::Entity,
            ),
            (
                "net/minecraft/world/MenuProvider",
                "m_5446_",
                "()Lnet/minecraft/network/chat/Component;",
                LineValue::Text,
            ),
            (
                "sample/Shop",
                "getName",
                "()Ljava/lang/String;",
                LineValue::Text,
            ),
        ] {
            assert_eq!(given(owner, name, desc), is, "{owner}.{name}{desc}");
        }
    }

    #[test]
    fn a_line_with_different_values_is_not_known() {
        let mut known = vec![LineValue::Item, LineValue::Number];
        both(
            &mut known,
            vec![LineValue::Item, LineValue::Player, LineValue::Key],
        );
        assert_eq!(known, [LineValue::Item, LineValue::Unknown, LineValue::Key]);
    }
}
