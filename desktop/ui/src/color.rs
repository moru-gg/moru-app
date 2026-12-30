//! The colours, under the names the design's tokens have (`design/tokens.css`), in dark and light.

use std::sync::LazyLock;

use gpui::{App, Global, Hsla, Rgba, Subscription, WindowAppearance};

/// Every colour a screen may use. A role, not a hue: a screen names what it means.
#[derive(Clone, Debug, PartialEq)]
pub struct Palette {
    pub bg_deep: Hsla,
    pub bg: Hsla,
    pub surface: Hsla,
    pub surface_2: Hsla,
    pub surface_3: Hsla,

    pub line_soft: Hsla,
    pub line: Hsla,
    pub line_strong: Hsla,

    pub fg: Hsla,
    pub fg_2: Hsla,
    pub fg_muted: Hsla,
    pub fg_subtle: Hsla,
    /// Icons and rules only, never text.
    pub fg_faint: Hsla,

    pub cream: Hsla,
    pub cream_strong: Hsla,
    pub cream_soft: Hsla,
    pub on_cream: Hsla,
    /// The one call to action of a view.
    pub sage: Hsla,
    pub sage_strong: Hsla,
    pub sage_soft: Hsla,
    pub on_sage: Hsla,

    pub ok: Hsla,
    pub warn: Hsla,
    pub danger: Hsla,
    pub info: Hsla,
    pub star: Hsla,
    pub warn_soft: Hsla,
    pub danger_soft: Hsla,
    pub info_soft: Hsla,

    /// Edges of the soft buttons, and what they become under the pointer.
    pub danger_edge: Hsla,
    pub danger_hover: Hsla,
    pub warn_edge: Hsla,
    pub warn_hover: Hsla,

    /// Edges of the notices.
    pub notice_danger: Hsla,
    pub notice_warn: Hsla,
    pub notice_ok: Hsla,
    pub notice_info: Hsla,

    pub scrim: Hsla,
    pub shadow: Hsla,
    pub shadow_ring: Hsla,
}

/// What lies on artwork is the same in both themes, as the artwork is.
pub mod art {
    use super::{hex, hexa};
    use gpui::Hsla;

    pub fn fg() -> Hsla {
        hex(0xf5f2ea)
    }
    pub fn muted() -> Hsla {
        hex(0xd7d2c6)
    }
    pub fn button() -> Hsla {
        hexa(0x1a1917, 0.78)
    }
    pub fn button_hover() -> Hsla {
        hexa(0x262421, 0.92)
    }
    pub fn button_edge() -> Hsla {
        hexa(0xffffff, 0.2)
    }
    pub fn button_edge_hover() -> Hsla {
        hexa(0xffffff, 0.34)
    }
}

pub fn hex(rgb: u32) -> Hsla {
    gpui::rgb(rgb).into()
}

pub fn hexa(rgb: u32, alpha: f32) -> Hsla {
    Hsla {
        a: alpha,
        ..hex(rgb)
    }
}

/// CSS's `color-mix(in srgb, over share, under)`, which is also what a colour is on its way from `under` to `over`.
pub fn mix(over: Hsla, share: f32, under: Hsla) -> Hsla {
    if share <= 0. || over == under {
        return under;
    }
    if share >= 1. {
        return over;
    }
    let (over, under) = (Rgba::from(over), Rgba::from(under));
    let a = over.a * share + under.a * (1. - share);
    // By how much of each colour there is, so that what comes out of nothing has its own hue from the start.
    let blend = |of: fn(&Rgba) -> f32| {
        (of(&over) * over.a * share + of(&under) * under.a * (1. - share)) / a
    };
    Rgba {
        r: blend(|c| c.r),
        g: blend(|c| c.g),
        b: blend(|c| c.b),
        a,
    }
    .into()
}

pub fn clear() -> Hsla {
    gpui::transparent_black()
}

impl Palette {
    pub fn dark() -> Self {
        let (surface, line) = (hex(0x2a2925), hex(0x45433c));
        let (ok, warn, danger, info) = (hex(0xa6c875), hex(0xe3b86a), hex(0xe3876f), hex(0x93b4d6));
        Self {
            bg_deep: hex(0x1a1917),
            bg: hex(0x201f1c),
            surface,
            surface_2: hex(0x34332e),
            surface_3: hex(0x3d3b36),
            line_soft: hex(0x34332e),
            line,
            line_strong: hex(0x57554f),
            fg: hex(0xf3f0e7),
            fg_2: hex(0xcec9bb),
            fg_muted: hex(0xaaa69b),
            fg_subtle: hex(0x97948a),
            fg_faint: hex(0x66645c),
            cream: hex(0xded5bd),
            cream_strong: hex(0xece4cf),
            cream_soft: hex(0x3a3830),
            on_cream: hex(0x201f1c),
            sage: hex(0xa6c875),
            sage_strong: hex(0xb9d88d),
            sage_soft: hex(0x2f3826),
            on_sage: hex(0x1b2410),
            ok,
            warn,
            danger,
            info,
            star: hex(0xe9c46a),
            warn_soft: mix(warn, 0.12, surface),
            danger_soft: mix(danger, 0.12, surface),
            info_soft: mix(info, 0.12, surface),
            danger_edge: mix(danger, 0.32, line),
            danger_hover: mix(danger, 0.2, surface),
            warn_edge: mix(warn, 0.34, line),
            warn_hover: mix(warn, 0.2, surface),
            notice_danger: mix(danger, 0.4, line),
            notice_warn: mix(warn, 0.4, line),
            notice_ok: mix(ok, 0.4, line),
            notice_info: mix(info, 0.4, line),
            scrim: hexa(0x141311, 0.78),
            shadow: hexa(0x000000, 0.72),
            shadow_ring: hexa(0xffffff, 0.05),
        }
    }

    pub fn light() -> Self {
        let (surface, line) = (hex(0xfdfcf9), hex(0xd4cfc0));
        let (ok, warn, danger, info) = (hex(0x3e691c), hex(0x945f0a), hex(0xb53b29), hex(0x295c91));
        Self {
            bg_deep: hex(0xede9df),
            bg: hex(0xf6f4ed),
            surface,
            surface_2: hex(0xf0ede3),
            surface_3: hex(0xe5e1d5),
            line_soft: hex(0xe6e2d6),
            line,
            line_strong: hex(0xb6b0a0),
            fg: hex(0x1d1c19),
            fg_2: hex(0x434139),
            fg_muted: hex(0x605d53),
            fg_subtle: hex(0x6d695e),
            fg_faint: hex(0xa6a092),
            cream: hex(0x4b4231),
            cream_strong: hex(0x373023),
            cream_soft: hex(0xeae4d6),
            on_cream: hex(0xfaf8f2),
            sage: hex(0x4a7324),
            sage_strong: hex(0x3d601d),
            sage_soft: hex(0xe6f0db),
            on_sage: hex(0xfbfcf9),
            ok,
            warn,
            danger,
            info,
            star: hex(0x9f6d0d),
            warn_soft: hex(0xf7eedc),
            danger_soft: hex(0xf7e8e5),
            info_soft: hex(0xe6eff7),
            danger_edge: mix(danger, 0.32, line),
            danger_hover: mix(danger, 0.2, surface),
            warn_edge: mix(warn, 0.34, line),
            warn_hover: mix(warn, 0.2, surface),
            notice_danger: mix(danger, 0.4, line),
            notice_warn: mix(warn, 0.4, line),
            notice_ok: mix(ok, 0.4, line),
            notice_info: mix(info, 0.4, line),
            scrim: hexa(0x1d1c19, 0.42),
            shadow: hexa(0x1d1c19, 0.2),
            shadow_ring: hexa(0x1d1c19, 0.08),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Dark,
    Light,
}

static DARK: LazyLock<Palette> = LazyLock::new(Palette::dark);
static LIGHT: LazyLock<Palette> = LazyLock::new(Palette::light);

/// The theme the program is in; every screen reads it through [`Colors::colors`].
struct Theme(Tone);

impl Global for Theme {}

pub(crate) fn init(tone: Tone, cx: &mut App) {
    cx.set_global(Theme(tone));
    // The title that Windows and macOS put above the window goes with it, whatever the rest of the system looks like.
    cx.set_window_appearance(Some(match tone {
        Tone::Dark => WindowAppearance::Dark,
        Tone::Light => WindowAppearance::Light,
    }));
}

pub trait Colors {
    fn colors(&self) -> &'static Palette;
    fn tone(&self) -> Tone;
}

impl Colors for App {
    fn colors(&self) -> &'static Palette {
        match self.tone() {
            Tone::Dark => &DARK,
            Tone::Light => &LIGHT,
        }
    }

    fn tone(&self) -> Tone {
        self.global::<Theme>().0
    }
}

/// Calls `then` with the tone whenever it is another one.
pub fn on_tone(cx: &mut App, then: impl Fn(Tone, &mut App) + 'static) -> Subscription {
    cx.observe_global::<Theme>(move |cx| then(cx.tone(), cx))
}

pub fn set_tone(tone: Tone, cx: &mut App) {
    if cx.tone() != tone {
        init(tone, cx);
        cx.refresh_windows();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(color: Hsla) -> [u8; 3] {
        let c = Rgba::from(color);
        [c.r, c.g, c.b].map(|c| (c * 255.).round() as u8)
    }

    /// The mixes the design writes down as numbers.
    #[test]
    fn mixes_are_the_designs() {
        let dark = Palette::dark();
        assert_eq!(bytes(dark.warn_soft), [0x40, 0x3a, 0x2d]);
        assert_eq!(bytes(dark.danger_soft), [0x40, 0x34, 0x2e]);
        assert_eq!(bytes(dark.danger_edge), [0x78, 0x59, 0x4c]);
        assert_eq!(bytes(dark.warn_hover), [0x4f, 0x46, 0x33]);
        assert_eq!(bytes(dark.notice_info), [0x64, 0x70, 0x7a]);
        let light = Palette::light();
        assert_eq!(bytes(light.danger_edge), [0xca, 0xa0, 0x90]);
        assert_eq!(bytes(light.warn_hover), [0xe8, 0xdd, 0xc9]);
    }
}
