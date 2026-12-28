//! The icons, drawn in the colour of what they stand in.

use gpui::{
    App, Hsla, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Svg, Window, div, px,
    svg,
};

use crate::text::{Baseline, Type, line_height};

macro_rules! icons {
    ($($name:ident = $file:literal,)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Icon { $($name,)* }

        impl Icon {
            pub(crate) const ALL: &[Self] = &[$(Self::$name,)*];

            pub(crate) fn path(self) -> &'static str {
                match self { $(Self::$name => concat!("icons/", $file, ".svg"),)* }
            }

            pub(crate) fn bytes(self) -> &'static [u8] {
                match self { $(Self::$name => include_bytes!(concat!("../icons/", $file, ".svg")),)* }
            }
        }
    };
}

icons! {
    Alert = "alert",
    Anvil = "anvil",
    Archive = "archive",
    ArrowDown = "arrow-down",
    ArrowLeft = "arrow-left",
    ArrowRight = "arrow-right",
    ArrowUp = "arrow-up",
    ArrowUpRight = "arrow-up-right",
    Book = "book",
    BrokenFile = "broken-file",
    Caret = "caret",
    Check = "check",
    ChevronDown = "chevron-down",
    ChevronLeft = "chevron-left",
    ChevronRight = "chevron-right",
    ChevronUp = "chevron-up",
    CircleArrowUp = "circle-arrow-up",
    CircleCheck = "circle-check",
    CircleX = "circle-x",
    Clock = "clock",
    Code = "code",
    Coffee = "coffee",
    Compass = "compass",
    Copy = "copy",
    Cpu = "cpu",
    Database = "database",
    Disk = "disk",
    Download = "download",
    External = "external",
    Eye = "eye",
    Flag = "flag",
    Folder = "folder",
    FolderImport = "folder-import",
    Fork = "fork",
    Globe = "globe",
    Hammer = "hammer",
    Grid = "grid",
    Grip = "grip",
    History = "history",
    Image = "image",
    ImageOff = "image-off",
    Info = "info",
    Jobs = "jobs",
    Key = "key",
    Languages = "languages",
    Layers = "layers",
    Library = "library",
    Link = "link",
    Log = "log",
    Map = "map",
    MapPin = "map-pin",
    Memory = "memory",
    Merge = "merge",
    Message = "message",
    Minus = "minus",
    Monitor = "monitor",
    MonitorCheck = "monitor-check",
    Moon = "moon",
    More = "more",
    Package = "package",
    Pause = "pause",
    Pencil = "pencil",
    Play = "play",
    Plus = "plus",
    Refresh = "refresh",
    Rise = "rise",
    Search = "search",
    SearchCheck = "search-check",
    Settings = "settings",
    Shield = "shield",
    Skip = "skip",
    Sliders = "sliders",
    Sign = "sign",
    SignHanging = "sign-hanging",
    Sort = "sort",
    SortList = "sort-list",
    Sparkles = "sparkles",
    Spinner = "spinner",
    Square = "square",
    Star = "star",
    Sun = "sun",
    Terminal = "terminal",
    Trash = "trash",
    Undo = "undo",
    Upload = "upload",
    User = "user",
    Wallet = "wallet",
    Ward = "ward",
    Wifi = "wifi",
    WifiOff = "wifi-off",
    Wrench = "wrench",
    X = "x",
    Zip = "zip",
    Zoom = "zoom",
}

/// An icon as wide and high as `size`.
pub fn icon(icon: Icon, size: f32, color: Hsla) -> impl IntoElement + Styled {
    drawing(icon).size(px(size)).text_color(color)
}

/// An icon that stands in a line of text as a letter does: on its baseline, not halfway up.
#[derive(IntoElement)]
pub struct LineIcon {
    icon: Icon,
    size: f32,
    color: Hsla,
    style: Type,
}

pub fn line_icon(icon: Icon, size: f32, color: Hsla, style: Type) -> LineIcon {
    LineIcon {
        icon,
        size,
        color,
        style,
    }
}

impl RenderOnce for LineIcon {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        let above = Baseline::of(&self.style, window).above(window);
        let below = line_height(&self.style) - above;
        div()
            .flex()
            .flex_none()
            .items_end()
            .h(above.max(px(self.size)) + below)
            .pb(below)
            .child(icon(self.icon, self.size, self.color))
    }
}

pub(crate) fn drawing(icon: Icon) -> Svg {
    svg()
        .path(SharedString::new_static(icon.path()))
        .flex_none()
}
