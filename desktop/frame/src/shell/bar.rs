//! The bar at the top: which side one is on, where one can go there, and what is on its way.

use gpui::{
    App, Bounds, ClickEvent, Context, Corners, Div, EventEmitter, Hsla, InteractiveElement,
    IntoElement, ParentElement, SharedString, Stateful, StatefulInteractiveElement, Styled, Window,
    accesskit::{Role, Toggled},
    canvas, div, fill, point,
    prelude::FluentBuilder,
    px, relative,
};
use moru_ui::{
    Colors, Icon, Room, Tone, Touch, Type, art, clear, covers, icon, picture, pressable, set_tone,
    shadow, text,
};

use super::{
    Shell, margin_of_packs,
    place::{AREAS, Place, Side},
};
use crate::{
    Going, Section,
    words::{self, Word},
};

/// With the line at its lower edge.
pub(super) const HEIGHT: f32 = 52.;

/// What can be pressed, and what is only said.
const LETTERS: Type = Type {
    tabular: true,
    ..Type::of(13., 550, 22.)
};
const NOTE: Type = Type {
    tabular: true,
    ..Type::of(13., 500, 18.)
};

/// What the bar at the top says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bar {
    pub offline: bool,
    /// None as long as nothing is being fetched or started.
    pub on_its_way: Option<OnItsWay>,
    /// How the translations stand that aren't through. None without any.
    pub translates: Option<Going>,
    pub account: Option<Account>,
    pub newest: Option<Newest>,
}

/// All that is being fetched or started, in a few words.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OnItsWay {
    /// 「받는 중 2개」, 「인터넷 대기 중」
    pub says: SharedString,
    /// Where there is no room for that.
    pub count: usize,
    /// Empty while nothing comes.
    pub speed: SharedString,
    /// How far all of it is together.
    pub percent: u8,
    /// Games start, and nothing else.
    pub is_start: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Account {
    pub name: SharedString,
    /// None as long as it isn't here.
    pub head: Option<SharedString>,
}

/// A newer moru, which is here and can take this one's place.
#[derive(Clone, Debug, PartialEq)]
pub struct Newest {
    pub version: SharedString,
    /// It does so just now.
    pub is_on: bool,
}

/// Somebody wants the newer moru.
#[derive(Clone, Copy, Debug)]
pub struct Renew;

impl EventEmitter<Renew> for Shell {}

type Press = fn(&mut Shell, &mut Window, &mut Context<Shell>);

/// What there is no room for. The words of the places in the bar are never among it.
#[derive(Clone, Copy)]
struct Space {
    is_narrow: bool,
    /// The places have no icons.
    is_bare: bool,
    has_speed: bool,
    /// Of what is on its way only how many there are.
    is_counted: bool,
}

impl Space {
    fn of(bar: &Bar, window: &Window) -> Self {
        let width = f32::from(window.viewport_size().width);
        let is_narrow = Room::of(window).is_compact();
        let comes = bar.on_its_way.is_some();
        let both = comes && bar.newest.is_some();
        Self {
            is_narrow,
            is_bare: is_narrow && (comes || bar.offline || bar.newest.is_some())
                || both && width < 1280.,
            has_speed: !is_narrow && !(both && width < 1280.),
            is_counted: bar.offline || both && width <= 1140.,
        }
    }
}

impl Shell {
    pub(super) fn draw_bar(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let space = Space::of(&self.bar, window);
        // Whoever is asked the first questions can't go anywhere else yet.
        let has_begun = !matches!(self.place, Place::First(_));
        let brand = brand(has_begun, window, cx);
        let ways = has_begun.then(|| {
            let sides = self.draw_sides(window, cx).into_any_element();
            [sides, self.draw_areas(space, window, cx).into_any_element()]
        });
        let tools = self.draw_tools(has_begun, space, window, cx);
        let width = f32::from(window.viewport_size().width);
        let (margin, gap) = match space.is_narrow {
            true => (18., 8.),
            // It begins and ends where the packs do, and stays there on every other screen.
            false => (margin_of_packs(width), 18.),
        };
        let p = cx.colors();
        div()
            .h(px(HEIGHT))
            .bg(p.bg)
            // The place one is at is marked on this line, so it comes first.
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(px(1.))
                    .bg(p.line_soft),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(gap))
                    .h(px(HEIGHT - 1.))
                    .px(px(margin))
                    .child(brand)
                    .children(ways.into_iter().flatten())
                    .child(tools),
            )
    }

    fn draw_sides(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let sides = [
            (Side::Play, "side-play", words::PLAY),
            (Side::Translate, "side-translate", words::TRANSLATE),
        ];
        let sides = sides.map(|(side, id, word)| {
            let is_on = self.side == side;
            let touch = Touch::on(id, window, cx);
            let p = cx.colors();
            let (ground, color) = match is_on {
                true => (p.cream, p.on_cream),
                false => (
                    touch.shade(clear(), p.surface_2),
                    touch.shade(p.fg_muted, p.fg),
                ),
            };
            let words = word.say(cx);
            pressable(id, words.clone(), &touch, cx)
                .aria_toggled(match is_on {
                    true => Toggled::True,
                    false => Toggled::False,
                })
                .on_click(cx.listener(move |shell, _, window, cx| shell.turn(side, window, cx)))
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .h(px(25.))
                .min_w(px(62.))
                .px(px(13.))
                .rounded_full()
                .bg(ground)
                .child(
                    text(words)
                        .style(LETTERS)
                        .weight(if is_on { 680 } else { 550 })
                        .color(color),
                )
                .children(touch.ring(12.5, cx))
        });
        let p = cx.colors();
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(33.))
            .px(px(3.))
            .rounded_full()
            .bg(p.bg_deep)
            .border_1()
            .border_color(p.line)
            .children(sides)
    }

    fn draw_areas(
        &self,
        space: Space,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let here = self.area();
        let areas = AREAS.into_iter().filter(|(place, ..)| {
            let is_here = place.side().is_none_or(|side| side == self.side);
            is_here && self.router.has(place)
        });
        let areas: Vec<_> = areas
            .map(|area| {
                let is_on = here.as_ref() == Some(&area.0);
                self.draw_area(area, is_on, space, window, cx)
            })
            .collect();
        div()
            .flex()
            .items_center()
            .h_full()
            .gap(px(2.))
            .child(
                div()
                    .w(px(1.))
                    .h(px(17.))
                    .mr(px(if space.is_narrow { 4. } else { 10. }))
                    .bg(cx.colors().line),
            )
            .children(areas)
    }

    fn draw_area(
        &self,
        (place, mark, word): (Place, Icon, Word),
        is_on: bool,
        space: Space,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let id = SharedString::from(format!("to-{place:?}"));
        let touch = Touch::on(id.clone(), window, cx);
        let words = word.say(cx);
        let p = cx.colors();
        let color = match is_on {
            true => p.fg,
            false => touch.shade(p.fg_muted, p.fg),
        };
        let translates = self.bar.translates.filter(|_| place == Place::Jobs);
        let light = translates.map(|going| match going {
            Going::Running | Going::Placing => p.ok,
            Going::Waiting(_) | Going::Paused => p.fg_muted,
            Going::Needs(_) => p.warn,
        });
        pressable(id, words.clone(), &touch, cx)
            .aria_selected(is_on)
            .on_click(
                cx.listener(move |shell, _, window, cx| shell.visit(place.clone(), window, cx)),
            )
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(7.))
            .h_full()
            .px(px(if space.is_narrow { 6. } else { 12. }))
            .bg(touch.shade(clear(), p.surface_2))
            .when(!space.is_bare, |area| area.child(icon(mark, 14., color)))
            .child(
                text(words)
                    .style(LETTERS)
                    .weight(if is_on { 640 } else { 550 })
                    .color(color),
            )
            .children(light.map(|light| div().flex_none().size(px(6.)).rounded_full().bg(light)))
            .when(is_on, |area| {
                area.child(
                    div()
                        .absolute()
                        .left(px(10.))
                        .right(px(10.))
                        .bottom(px(-1.))
                        .h(px(2.))
                        .bg(p.cream),
                )
            })
            .children(touch.ring_inside(4., cx))
    }

    fn draw_tools(
        &self,
        has_begun: bool,
        space: Space,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let coming = self.bar.on_its_way.as_ref().filter(|_| has_begun);
        let coming = coming.map(|coming| {
            let show = |shell: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                shell.show_downloads(!shell.shows_downloads, window, cx)
            };
            on_its_way(coming, space, window, cx).on_click(press(show, cx))
        });
        let newest = self.bar.newest.as_ref().filter(|_| has_begun);
        let newest = newest.map(|newest| match newest.is_on {
            true => updating(cx).into_any_element(),
            false => {
                let renew = press(|_, _, cx| cx.emit(Renew), cx);
                let update = update(&newest.version, space, window, cx);
                update.on_click(renew).into_any_element()
            }
        });
        let own = has_begun.then(|| {
            let account = self.router.knows().then(|| {
                let account = self.bar.account.as_ref();
                let show = |shell: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                    shell.go(Place::Accounts, window, cx)
                };
                face(account, window, cx).on_click(press(show, cx))
            });
            // The same button leads out of them again.
            let turn =
                |shell: &mut Self, window: &mut Window, cx: &mut Context<Self>| match shell.place {
                    Place::Accounts | Place::Settings(_) => shell.back(window, cx),
                    _ => shell.go(Place::Settings(Section::default()), window, cx),
                };
            let settings = square("settings", words::SETTINGS, Icon::Settings, window, cx);
            [account, Some(settings.on_click(press(turn, cx)))]
        });
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .ml_auto()
            .when(self.bar.offline, |tools| tools.child(offline(cx)))
            .children(coming)
            .children(newest)
            .children(own.into_iter().flatten().flatten())
            .child(tone(window, cx))
    }
}

fn press(
    press: Press,
    cx: &Context<Shell>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(move |shell, _, window, cx| press(shell, window, cx))
}

fn brand(
    leads_home: bool,
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> impl IntoElement + use<> {
    let p = cx.colors();
    let (mark, letters) = (p.cream, p.fg);
    let draw = move |brand: Stateful<Div>| {
        brand
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(7.))
            .h(px(32.))
            .child(icon(Icon::Anvil, 0., mark).w(px(20.)).h(px(15.)))
            .child(
                text("moru")
                    .style(Type::of(16., 760, 22.))
                    .tracking(-0.03)
                    .color(letters),
            )
    };
    if !leads_home {
        return draw(div().id("brand"));
    }
    let touch = Touch::on("brand", window, cx);
    let home =
        cx.listener(|shell, _: &ClickEvent, window, cx| shell.visit(Place::Home, window, cx));
    draw(pressable("brand", "moru", &touch, cx).on_click(home)).children(touch.ring(6., cx))
}

/// There is nothing to be done about it here.
fn offline(cx: &App) -> impl IntoElement + use<> {
    let color = cx.colors().fg_muted;
    let words = words::NO_NETWORK.say(cx);
    div()
        .id("offline")
        .role(Role::Status)
        .aria_label(words.clone())
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.))
        .h(px(32.))
        .px(px(4.))
        .child(icon(Icon::WifiOff, 16., color))
        .child(text(words).style(NOTE).color(color))
}

fn chip(cx: &App) -> impl Fn(Stateful<Div>) -> Stateful<Div> + use<> {
    let edge = cx.colors().line;
    move |chip| {
        chip.relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .h(px(32.))
            .rounded(px(6.))
            .border_1()
            .border_color(edge)
    }
}

fn on_its_way(coming: &OnItsWay, space: Space, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    let touch = Touch::on("downloads", window, cx);
    let p = cx.colors();
    let mark = match coming.is_start {
        true => Icon::Play,
        false => Icon::Download,
    };
    let words = match space.is_counted {
        true => coming.count.to_string().into(),
        false => coming.says.clone(),
    };
    let has_speed = space.has_speed && !space.is_counted && !coming.speed.is_empty();
    chip(cx)(pressable("downloads", coming.says.clone(), &touch, cx))
        .px(px(if space.is_narrow { 7. } else { 9. }))
        .bg(touch.shade(p.surface, p.surface_2))
        .child(icon(mark, 16., p.ok))
        .child(text(words).style(LETTERS).color(p.fg))
        .when(has_speed, |chip| {
            chip.child(
                div()
                    .flex_none()
                    .pl(px(7.))
                    .border_l_1()
                    .border_color(p.line_strong)
                    .child(text(coming.speed.clone()).style(LETTERS).color(p.fg_2)),
            )
        })
        .child(
            // Inside the round corners, which the box doesn't cut off by itself.
            div()
                .absolute()
                .left(px(1.5))
                .right(px(1.5))
                .bottom_0()
                .h(px(2.))
                .rounded_b(px(1.))
                .bg(p.line)
                .child(
                    div()
                        .h_full()
                        .w(relative(f32::from(coming.percent.min(100)) / 100.))
                        .rounded_bl(px(1.))
                        .bg(p.sage),
                ),
        )
        .children(touch.ring(6., cx))
}

/// What comes of it is said below as soon as somebody is at it. In a narrow window that is all it says.
fn update(version: &str, space: Space, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    let touch = Touch::on("renew", window, cx);
    let p = cx.colors();
    let what_comes = words::update_and_restart(version, cx);
    let hint = (touch.over > 0. || touch.ringed).then(|| {
        div()
            .absolute()
            .top(px(37.))
            .right_0()
            .px(px(10.))
            .py(px(6.))
            .rounded(px(6.))
            .bg(p.surface)
            .border_1()
            .border_color(p.line_strong)
            .shadow(shadow(p))
            .children(covers())
            .child(text(what_comes.clone()).style(NOTE).color(p.fg))
    });
    chip(cx)(pressable("renew", what_comes.clone(), &touch, cx))
        .bg(touch.shade(p.surface, p.surface_2))
        .border_color(touch.shade(p.line, p.line_strong))
        .child(icon(Icon::CircleArrowUp, 16., p.ok))
        .map(|chip| match space.is_narrow {
            true => chip.w(px(32.)),
            false => {
                let color = touch.shade(p.fg_2, p.fg);
                let label = text(words::update_to(version, cx)).style(LETTERS);
                chip.px(px(9.)).child(label.color(color))
            }
        })
        .children(hint)
        .children(touch.ring(6., cx))
}

/// It takes this one's place, and nothing can be pressed about that any more.
fn updating(cx: &App) -> impl IntoElement + use<> {
    let p = cx.colors();
    let words = words::RENEWING.say(cx);
    chip(cx)(div().id("renew"))
        .role(Role::Status)
        .aria_label(words.clone())
        .px(px(9.))
        .bg(p.surface)
        .child(icon(Icon::Refresh, 16., p.fg_muted))
        .child(text(words).style(NOTE).color(p.fg_muted))
}

fn square(
    id: &'static str,
    name: Word,
    mark: Icon,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let touch = Touch::on(id, window, cx);
    let p = cx.colors();
    let color = touch.shade(p.fg_2, p.fg);
    pressable(id, name.say(cx), &touch, cx)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(32.))
        .rounded(px(6.))
        .bg(touch.shade(clear(), p.surface_2))
        .child(icon(mark, 16., color))
        .children(touch.ring(6., cx))
}

fn tone(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let (mark, other) = match cx.tone() {
        Tone::Dark => (Icon::Sun, Tone::Light),
        Tone::Light => (Icon::Moon, Tone::Dark),
    };
    square("tone", words::BRIGHTNESS, mark, window, cx)
        .on_click(move |_, _, cx| set_tone(other, cx))
}

/// Who plays.
fn face(account: Option<&Account>, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    let touch = Touch::on("account", window, cx);
    let name = words::ACCOUNT.say(cx);
    let name = match account {
        Some(account) => format!("{name}, {}", account.name).into(),
        None => name,
    };
    let p = cx.colors();
    let head = account.and_then(|account| account.head.clone());
    pressable("account", name, &touch, cx)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(32.))
        .rounded(px(6.))
        .bg(touch.shade(p.surface, p.surface_2))
        .border_1()
        .border_color(p.line)
        .child(match head {
            Some(head) => picture(head)
                .pixelated()
                .round(3.)
                .size(px(20.))
                .flex_none()
                .into_any_element(),
            None => anybody(cx).into_any_element(),
        })
        .children(touch.ring(6., cx))
}

/// The face of whoever has none here, of 8 by 8 pixels as every head in the game is.
fn anybody(cx: &App) -> impl IntoElement + use<> {
    let p = cx.colors();
    let (skin, hair, mouth) = (p.cream, p.on_cream, p.warn);
    // From the left, from the top, wide, high.
    let pixels: [((f32, f32, f32, f32), Hsla); 10] = [
        ((0., 2., 8., 6.), skin),
        ((0., 0., 8., 2.), hair),
        ((0., 2., 1., 2.), hair),
        ((7., 2., 1., 2.), hair),
        ((2., 6., 4., 2.), hair),
        ((1., 4., 2., 1.), art::fg()),
        ((5., 4., 2., 1.), art::fg()),
        ((2., 4., 1., 1.), p.sage),
        ((5., 4., 1., 1.), p.sage),
        ((3., 5., 2., 1.), mouth),
    ];
    canvas(
        |_, _, _| {},
        move |face, (), window, _| {
            let scale = window.scale_factor();
            // Every one of them begins and ends with a pixel of the screen.
            let at = |pixels: f32| {
                let along = f32::from(face.size.width) * pixels / 8.;
                px((along * scale).round() / scale)
            };
            for (ix, ((left, top, wide, high), color)) in pixels.into_iter().enumerate() {
                let place = Bounds::from_corners(
                    face.origin + point(at(left), at(top)),
                    face.origin + point(at(left + wide), at(top + high)),
                );
                let round = match ix {
                    0 => Corners {
                        bottom_left: px(3.),
                        bottom_right: px(3.),
                        ..Corners::default()
                    },
                    1 => Corners {
                        top_left: px(3.),
                        top_right: px(3.),
                        ..Corners::default()
                    },
                    _ => Corners::default(),
                };
                window.paint_quad(fill(place, color).corner_radii(round));
            }
        },
    )
    .flex_none()
    .size(px(20.))
}

#[cfg(feature = "sample")]
impl Bar {
    /// As the design has it on most of its screens.
    pub fn sample() -> Self {
        Self::default()
    }

    /// With something being fetched.
    pub fn fetching(says: &'static str, count: usize, speed: &'static str, percent: u8) -> Self {
        Self {
            on_its_way: Some(OnItsWay {
                says: says.into(),
                count,
                speed: speed.into(),
                percent,
                is_start: false,
            }),
            ..Self::default()
        }
    }
}
