//! A pack as a card: its picture, its name and one line about it; under the pointer also what can be done with it.

use gpui::{
    AnyElement, App, ClickEvent, Div, Entity, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Pixels, RenderOnce, SharedString, Size, StatefulInteractiveElement, Styled,
    Window, accesskit::Role, div, prelude::FluentBuilder, px, relative, size,
};
use moru_frame::Now;
use moru_ui::{
    Colors, Icon, Picture, Ready, Touch, Type, art, icon, picture, pressable, scrim_bottom, text,
};

use crate::{
    Home,
    data::{Face, Library, Pack, State},
    grid::Look,
    menu::At,
    status::{Deed, Status, Tone, deeds},
    words,
};

const RADIUS: f32 = 8.;
/// Between the edge of a cover and what lies on it.
pub const INSET: f32 = 6.;
/// How wide and how high 「···」 is.
pub const MORE: (f32, f32) = (26., 24.);
/// How high an icon is at most that has too few pixels for a whole cover.
const EMBLEM: u32 = 96;
/// Less wide than this, a cover has room for the words on it and for nothing beside them.
const SLIM: f32 = 158.;

/// How it stands with a card besides what its pack is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Held {
    Alone,
    /// The pointer or the keyboard is there: what can be done with it is seen.
    Shown,
    /// Its menu says what can be done with it.
    Opened,
}

/// What is different on a card while somebody looks at it, or because he does.
#[derive(Clone, Copy)]
pub struct Seen<'f> {
    pub face: Option<&'f Face>,
    pub held: Held,
}

pub fn card(
    home: &Entity<Home>,
    pack: &Pack,
    library: &Library,
    seen: Seen,
    look: &Look,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let Seen { face, held } = seen;
    let mut status = Status::of(pack, library, cx);
    if look.width < SLIM && status.deed == Some(Deed::PutFree) && !moru_frame::is_korean(cx) {
        status.icon = None;
    }
    let (over, opens, asks) = (home.clone(), home.clone(), home.clone());
    let key = pack.key().clone();
    let (of_open, of_menu) = (key.clone(), key.clone());
    let p = cx.colors();
    div()
        .id(key.clone())
        .role(Role::ListBoxOption)
        .aria_label(words::describe(pack, &status.words))
        .aria_selected(held != Held::Alone)
        .cursor_pointer()
        .on_hover(move |is_over, _, cx| {
            over.update(cx, |home, cx| home.point_at(&key, *is_over, cx))
        })
        .on_click(move |_, window, cx| {
            opens.update(cx, |home, cx| {
                home.does(&of_open, Deed::Details, window, cx)
            })
        })
        .on_mouse_down(MouseButton::Right, move |press, window, cx| {
            cx.stop_propagation();
            let at = press.position;
            asks.update(cx, |home, cx| {
                home.show_menu(&of_menu, At::Pointer(at), window, cx)
            })
        })
        .flex()
        .flex_col()
        .size_full()
        .child(cover(home, pack, face, held, look, window, cx))
        .child(
            div().mt(px(7.)).child(
                text(pack.name.clone())
                    .style(Type {
                        tracking: -0.015,
                        ..Type::of(15., 600, Look::NAME)
                    })
                    .lines(2)
                    .color(p.fg),
            ),
        )
        .child(
            div()
                .mt(px(2.))
                .flex()
                .h(px(Look::LINE))
                .child(beneath(home, pack, status)),
        )
}

/// The one line under its name, which can be pressed where there is something to do about it.
fn beneath(home: &Entity<Home>, pack: &Pack, status: Status) -> impl IntoElement + use<> {
    let act = status.deed.map(|deed| {
        let (home, key) = (home.clone(), pack.key().clone());
        let act = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            home.update(cx, |home, cx| home.does(&key, deed, window, cx))
        };
        (Box::new(act) as Click, deed == Deed::PutFree)
    });
    Beneath { status, act }
}

type Click = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
struct Beneath {
    status: Status,
    /// What a press does, and whether it looks as if it could be pressed even when nobody is there.
    act: Option<(Click, bool)>,
}

impl RenderOnce for Beneath {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.colors();
        let Status {
            words,
            icon: mark,
            tone,
            ..
        } = self.status;
        let (color, weight) = match tone {
            Tone::Quiet => (p.fg_muted, 480),
            Tone::Good => (p.ok, 620),
            Tone::Resting => (p.cream, 480),
            Tone::Bad => (p.warn, 480),
        };
        let line = div()
            .flex()
            .items_center()
            .min_w_0()
            .max_w_full()
            .gap(px(5.))
            .children(mark.map(|mark| icon(mark, 14., color)));
        let said = text(words.clone())
            .style(Type::of(13., weight, 18.))
            .tabular()
            .ellipsis()
            .color(color);
        let Some((click, is_marked)) = self.act else {
            return line.child(said).into_any_element();
        };
        let touch = Touch::on("status", window, cx).passed();
        let underline = match (touch.over > 0., is_marked) {
            (true, _) => Some(color),
            (false, true) => Some(p.line_strong),
            (false, false) => None,
        };
        pressable("status", words, &touch, cx)
            .min_w_0()
            .max_w_full()
            .on_click(move |event, window, cx| {
                cx.stop_propagation();
                click(event, window, cx)
            })
            .child(
                line.child(
                    div()
                        .relative()
                        .min_w_0()
                        .child(said)
                        .children(underline.map(|color| {
                            let line = div().absolute().left_0().right_0().bottom(px(1.));
                            line.h(px(1.)).bg(color)
                        })),
                ),
            )
            .into_any_element()
    }
}

impl Face {
    /// Its picture, where it has one that isn't a scene.
    fn icon(&self, made: Size<Pixels>) -> Option<Picture> {
        match self {
            Self::Icon(path) => Some(picture(path.clone()).grounded(EMBLEM).made_for(made)),
            Self::Scene(_) | Self::Name => None,
        }
    }

    /// Whether its picture was deleted since, or isn't one.
    fn is_missing(&self, made: Size<Pixels>, window: &Window, cx: &mut App) -> bool {
        match self {
            Self::Scene(scene) => scene.is_missing(made, window, cx),
            Self::Icon(_) => self
                .icon(made)
                .is_some_and(|icon| icon.ready(made, window, cx) == Ready::Never),
            Self::Name => false,
        }
    }

    fn draw(self, pack: &Pack, made: Size<Pixels>, window: &Window, cx: &App) -> AnyElement {
        match &self {
            Self::Scene(scene) => scene.cover(RADIUS, made, 1., window, cx),
            Self::Icon(_) => div()
                .size_full()
                .children(self.icon(made).map(|icon| icon.round(RADIUS).size_full()))
                .into_any_element(),
            Self::Name => plain(pack, made, cx),
        }
    }
}

fn cover(
    home: &Entity<Home>,
    pack: &Pack,
    face: Option<&Face>,
    held: Held,
    look: &Look,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let made = size(px(look.width), px(look.cover));
    let mut faces = face.cloned().into_iter().chain(pack.faces());
    let face = faces.find(|face| !face.is_missing(made, window, cx));
    let art = face.map(|face| face.draw(pack, made, window, cx));
    let p = cx.colors();
    let line = p.line_soft;
    let far = match &pack.state {
        State::Updating { far, .. } => match far.now {
            Some(Now::Queued | Now::Paused | Now::Done) => None,
            _ => Some(far.percent),
        },
        _ => None,
    };
    let is_held = held != Held::Alone;
    div()
        .relative()
        .flex_none()
        .w_full()
        .h(px(look.cover))
        .rounded(px(RADIUS))
        .bg(p.surface)
        .children(art.map(|art| div().absolute().inset_0().child(art)))
        // Bright and dark pictures end somewhere.
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(RADIUS))
                .border_1()
                .border_color(line),
        )
        .when(is_held, |cover| {
            let is_slim = look.width < SLIM;
            cover.child(scrim_bottom().round(RADIUS)).child(
                div()
                    .absolute()
                    .top(px(INSET))
                    .left(px(INSET))
                    // Beside it is 「···」.
                    .max_w(px(look.width - 44.))
                    .px(px(if is_slim { 4. } else { 7. }))
                    .rounded(px(6.))
                    .bg(p.scrim)
                    .child(
                        text(words::DETAILS.say(cx))
                            .style(Type::of(13., 550, 24.))
                            .ellipsis()
                            .color(art::fg()),
                    ),
            )
        })
        .when(is_held, |cover| cover.child(more(home, pack)))
        .when(held == Held::Shown, |cover| {
            cover.child(both(home, pack, look, cx))
        })
        .children(far.map(|percent| progress(percent, cx)))
        .when(is_held, |cover| {
            cover.child(
                div()
                    .absolute()
                    .inset(px(-4.))
                    .rounded(px(RADIUS + 4.))
                    .border_2()
                    .border_color(p.cream),
            )
        })
}

/// The first letters of the first two words of a name, or the first three of a single one: 「ST」 for Stone to Steel 2.
fn initials(name: &str) -> String {
    let mut words = name
        .split(|letter: char| !letter.is_alphanumeric())
        .filter(|word| !word.is_empty());
    let first = words.next().unwrap_or(name);
    let letters: String = match words.next() {
        Some(second) => [first, second]
            .iter()
            .flat_map(|word| word.chars().next())
            .collect(),
        None => first.chars().take(3).collect(),
    };
    letters.to_uppercase()
}

/// What stands for a pack without a picture, in one of three quiet colours that is always the same for it.
fn plain(pack: &Pack, made: Size<Pixels>, cx: &App) -> AnyElement {
    let p = cx.colors();
    let looks = [
        (p.cream_soft, p.cream_strong),
        (p.sage_soft, p.ok),
        (p.surface_2, p.fg_2),
    ];
    let first = pack.name.chars().next().map_or(0, u32::from) as usize;
    let (ground, ink) = looks[first % looks.len()];
    let size = (f32::from(made.width) * 0.18).clamp(24., 72.);
    div()
        .flex()
        .items_center()
        .justify_center()
        .size_full()
        .rounded(px(RADIUS))
        .bg(ground)
        .child(
            text(initials(&pack.name))
                .style(Type {
                    tracking: -0.04,
                    ..Type::of(size, 700, size * 1.2)
                })
                .color(ink),
        )
        .into_any_element()
}

/// How far what is on its way is, along the lower edge and into its corners.
fn progress(percent: u8, cx: &App) -> Div {
    let p = cx.colors();
    // Higher than what is seen of it, so that its corners are the cover's.
    let bar = |share: f32| {
        div()
            .absolute()
            .left_0()
            .bottom_0()
            .h(px(RADIUS * 2.))
            .w(relative(share))
            .rounded_bl(px(RADIUS))
    };
    div()
        .absolute()
        .left_0()
        .right_0()
        .bottom_0()
        .h(px(4.))
        .overflow_hidden()
        .child(bar(1.).rounded_br(px(RADIUS)).bg(p.surface_3))
        .child(bar(f32::from(percent) / 100.).bg(p.sage))
}

/// How the buttons on a cover are. They grow with it.
#[derive(Clone, Copy)]
struct Buttons {
    inset: f32,
    height: f32,
    /// Between the two, and between an icon and its words.
    gap: f32,
    style: Type,
    /// None where the words need all the room.
    icon: Option<f32>,
    pad: f32,
}

impl Buttons {
    fn on(cover: f32) -> Self {
        let of = |inset, height, gap, style, icon, pad| Self {
            inset,
            height,
            gap,
            style: Type {
                tracking: -0.025,
                ..style
            },
            icon,
            pad,
        };
        let small = Type::of(13., 620, 16.);
        match cover {
            ..SLIM => of(INSET, 29., 4., small, None, 2.),
            ..200. => of(INSET, 29., 4., small, None, 3.),
            ..280. => of(8., 34., 6., small, Some(15.), 3.),
            _ => of(12., 38., 8., Type::of(15., 620, 18.), Some(16.), 3.),
        }
    }
}

/// The two things that can be done with it, side by side. Playing always stands at the left.
fn both(home: &Entity<Home>, pack: &Pack, look: &Look, cx: &App) -> impl IntoElement + use<> {
    let [first, other] = deeds(pack, look.side);
    let act = |deed: Deed| {
        let (home, key) = (home.clone(), pack.key().clone());
        Box::new(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            home.update(cx, |home, cx| home.does(&key, deed, window, cx))
        })
    };
    let look_of = Buttons::on(look.width);
    let button = |deed: Deed, is_play: bool, is_first: bool| OnCover {
        look: look_of,
        // What is said of a translation is longer.
        share: if is_play || look_of.icon.is_some() {
            1.
        } else {
            1.28
        },
        id: if is_play { "play" } else { "translate" },
        label: match deed {
            // Beside the other there is no room for more.
            Deed::Details | Deed::Start | Deed::Downloads if is_play => {
                moru_frame::words::DETAILS.say(cx)
            }
            deed => deed.label(cx),
        },
        icon: match is_play {
            true => Icon::Play,
            false => Icon::Languages,
        },
        is_first,
        click: act(deed),
    };
    let (play, translate) = match look.side {
        moru_frame::Side::Play => (button(first, true, true), button(other, false, false)),
        moru_frame::Side::Translate => (button(other, true, false), button(first, false, true)),
    };
    div()
        .absolute()
        .left(px(look_of.inset))
        .right(px(look_of.inset))
        .bottom(px(look_of.inset))
        .flex()
        .gap(px(look_of.gap))
        .child(play)
        .child(translate)
}

/// A button on a cover. The tab key passes it by: the keyboard has keys for them, and there are two on every card.
#[derive(IntoElement)]
struct OnCover {
    id: &'static str,
    look: Buttons,
    share: f32,
    label: SharedString,
    icon: Icon,
    is_first: bool,
    click: Click,
}

impl RenderOnce for OnCover {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let touch = Touch::on(self.id, window, cx).passed();
        let p = cx.colors();
        let (ground, over, color) = match self.is_first {
            true => (p.sage, p.sage_strong, p.on_sage),
            // What is cream in the dark is a dark brown in the light, which vanishes on a picture.
            false if cx.tone() == moru_ui::Tone::Light => (p.cream_soft, art::fg(), p.fg),
            false => (p.cream, p.cream_strong, p.on_cream),
        };
        pressable(self.id, self.label.clone(), &touch, cx)
            .flex()
            .flex_grow(self.share)
            .min_w_0()
            .items_center()
            .justify_center()
            .gap(px(self.look.gap))
            .h(px(self.look.height))
            .px(px(self.look.pad))
            .rounded(px(6.))
            .bg(touch.shade(ground, over))
            .children(self.look.icon.map(|side| icon(self.icon, side, color)))
            .child(
                text(self.label)
                    .style(self.look.style)
                    .ellipsis()
                    .color(color),
            )
            .on_click(move |event, window, cx| {
                cx.stop_propagation();
                (self.click)(event, window, cx)
            })
    }
}

/// 「···」, for whoever doesn't look for a menu behind the other button of the mouse.
fn more(home: &Entity<Home>, pack: &Pack) -> impl IntoElement + use<> {
    let (home, key) = (home.clone(), pack.key().clone());
    More(Box::new(move |_, window, cx| {
        home.update(cx, |home, cx| home.show_more(&key, window, cx))
    }))
}

#[derive(IntoElement)]
struct More(Click);

impl RenderOnce for More {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let touch = Touch::on("more", window, cx).passed();
        let p = cx.colors();
        pressable("more", words::MORE.say(cx), &touch, cx)
            .absolute()
            .top(px(INSET))
            .right(px(INSET))
            .flex()
            .items_center()
            .justify_center()
            .w(px(MORE.0))
            .h(px(MORE.1))
            .rounded(px(6.))
            .bg(touch.shade(p.scrim, p.surface_2))
            .border_1()
            .border_color(p.line_strong)
            .child(icon(Icon::More, 16., art::fg()))
            .on_click(move |event, window, cx| {
                cx.stop_propagation();
                (self.0)(event, window, cx)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_gives_its_first_letters() {
        let names = [
            ("Stone to Steel 2-1.2.2", "ST"),
            ("A.K", "AK"),
            ("OWL", "OWL"),
            ("bee3", "BEE"),
            ("[FTB] skies", "FS"),
            ("우리 마을", "우마"),
            ("™", "™"),
        ];
        for (name, letters) in names {
            assert_eq!(initials(name), letters);
        }
    }
}
