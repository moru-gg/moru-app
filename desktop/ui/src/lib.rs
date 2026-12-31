//! What every screen of moru is made of: colours, type, buttons, choices, notices, long lists, tables, the text field,
//! pictures, drawers and movement. A screen puts these together and draws nothing of its own that another could need.

mod assets;
mod badge;
mod blank;
mod busy;
mod button;
mod choice;
mod choose;
mod color;
mod dialog;
mod drawer;
mod field;
mod fit;
mod form;
mod glide;
mod glow;
mod hold;
mod icon;
mod mark;
mod menu;
#[cfg(feature = "shots")]
mod mistakes;
mod motion;
mod native;
mod number;
mod page;
mod picks;
mod picture;
mod range;
mod rows;
mod select;
mod setting;
mod shade;
mod single;
mod spinner;
#[cfg(feature = "shots")]
mod standing;
mod stepper;
mod sticky;
mod table;
mod text;
mod touch;
mod waits;
mod wheel;

pub use assets::{Assets, Files};
pub use badge::{Badge, badge};
pub use blank::{Blank, blank, reading, stuck};
pub use busy::{Busy, busy};
pub use button::{Button, IconButton, Kind, button, icon_button};
pub use choice::{
    Checkbox, Chip, Side, SwitchTab, Tab, Toggle, checkbox, chip, side, sides, switch, switch_tab,
    tab, toggle,
};
pub use choose::{Choice, Decided, Decisions, choice, choices, decided, decisions, praise};
pub use color::{Colors, Palette, Tone, art, clear, hex, hexa, mix, on_tone, set_tone};
pub use dialog::{Asking, Dialog, asking, dialog};
pub use drawer::{Drawer, Toast, covers, drawer, shadow, toast};
pub use field::{Field, FieldEvent};
pub use fit::{Fitted, fitted};
pub use form::{
    Boxed, Fact, Form, Outcome, Tick, Way, box_title, boxed, fact, facts, form, how_many, outcome,
    page_button, page_main, tick, way, ways,
};
pub use glide::Glide;
pub use glow::{Glow, glow};
pub use hold::{Leave, focus_next, focus_previous};
pub use icon::{Icon, LineIcon, icon, line_icon};
pub use mark::{Mood, Notice, Pill, dot, game_chip, notice, pill, plate, progress};
pub use menu::{Closed, Item, Menu, MenuButton, menu_button};
#[cfg(feature = "shots")]
pub use mistakes::{begin_frame, mistakes};
pub use motion::{BASE, Curve, FADE, FAST, Moving, SNAP, Turn, ZOOM, appearing, turning};
pub use native::keep_keys_in_order;
#[cfg(feature = "proof")]
pub use native::take_keys_out_of_order;
pub use number::{grouped, shortened};
pub use page::{
    Bars, Breadth, Margins, Page, RAIL, Room, Scroll, come_into_sight, is_short, page, scroll,
};
pub use picks::{PickRow, pick_row};
pub use picture::{
    Finish, Picture, Ready, are_pictures_coming, keep_copies, letting_pictures_go,
    moru_is_in_front, picture,
};
pub use range::{Range, range};
pub use rows::{Rows, rows};
pub use select::{Select, select};
pub use setting::{Setting, Unfolding, heading, one_of, setting, settings, trouble, unfolding};
pub use shade::{Shade, scrim_bottom, scrim_side, shade_down, shade_right};
pub use single::{Crumb, Single, crumb, question, saying, single};
pub use spinner::spinner;
#[cfg(feature = "shots")]
pub use standing::{Between, Stands, standing};
pub use stepper::{Stepper, stepper};
pub use sticky::{Sticky, sticky};
pub use table::{Column, Row, Table, Width, column, row, table};
pub use text::{Family, Text, Type, line_height, text};
pub use touch::{Touch, pressable};
pub use waits::{Waits, waits};
pub use wheel::{Gliding, gliding};

use gpui::{App, Result};

/// Makes fonts, colours, pictures and keys ready. Before the first window.
pub fn init(tone: Tone, cx: &mut App) -> Result<()> {
    cx.text_system().add_fonts(assets::fonts())?;
    cx.set_reduce_motion(native::wants_stillness());
    color::init(tone, cx);
    picture::init(cx);
    field::init(cx);
    menu::init(cx);
    range::init(cx);
    select::init(cx);
    stepper::init(cx);
    Ok(())
}
