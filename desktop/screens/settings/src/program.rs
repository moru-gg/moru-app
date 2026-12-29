//! 「일반」: what moru itself looks like and speaks, and which one it is.

use gpui::{App, ParentElement as _, Window};
use moru_frame::{
    AmongSettings, Language, say_it_is_kept,
    words::{self as common, language},
};
use moru_ui::{Colors as _, Icon, Tone, Type, one_of, set_tone, setting, settings, text, toggle};

use crate::{
    Cx, Settings, ask,
    data::{Act, Settings as Known},
    parts::small,
    with, words,
};

impl Settings {
    pub(crate) fn program(&self, known: &Known, cx: &mut Cx) -> AmongSettings {
        // Each in its own language, for who reads only that one.
        let languages = vec![
            (Language::Korean, "한국어".into()),
            (Language::English, "English".into()),
        ];
        let tones = vec![
            (Tone::Dark, words::DARK.say(cx)),
            (Tone::Light, words::LIGHT.say(cx)),
        ];
        let shell = self.shell.clone();
        let shine = move |tone: Tone, _: &mut Window, cx: &mut App| {
            set_tone(tone, cx);
            say_it_is_kept(&shell, cx);
        };
        let looks = vec![
            setting(words::LANGUAGE.say(cx))
                .what_for(words::LANGUAGE_FOR.say(cx))
                .control(one_of(
                    "language",
                    languages,
                    language(cx),
                    with(Act::SetLanguage, cx),
                    cx,
                )),
            setting(words::BRIGHTNESS.say(cx))
                .what_for(words::BRIGHTNESS_FOR.say(cx))
                .control(one_of("tone", tones, cx.tone(), shine, cx)),
        ];
        let program = &known.program;
        let notifications = setting(words::NOTIFY.say(cx));
        let notifications = match program.notifies {
            Some(on) => {
                let toggle = toggle("notifications", words::NOTIFY.say(cx), on)
                    .says(if on { words::ON } else { words::OFF }.say(cx));
                notifications.control(if known.advanced.saving {
                    toggle.still()
                } else {
                    toggle.on_click(ask(Act::Notify(!on), cx))
                })
            }
            None => notifications.control(text("…").style(Type::SMALL).color(cx.colors().fg_muted)),
        };
        let version = setting(words::VERSION.say(cx)).what_for(program.version.clone());
        let version = match &program.newest {
            Some(_) if program.is_renewing => version.control(
                small("renew", common::RENEWING.say(cx))
                    .busy(true)
                    .disabled(true),
            ),
            Some(newest) => version.control(
                small("renew", common::update_to(newest, cx)).on_click(ask(Act::Renew, cx)),
            ),
            None if program.is_newest => version.control(
                text(words::UP_TO_DATE.say(cx))
                    .style(Type::of(14., 430, 20.))
                    .color(cx.colors().fg_2),
            ),
            None => version,
        };
        let logs = (!program.logs.is_empty()).then(|| {
            setting(words::LOGS.say(cx))
                .what_for(program.logs.clone())
                .control(
                    small("open-logs", words::OPEN.say(cx))
                        .icon(Icon::Folder)
                        .on_click(ask(Act::OpenLogs, cx)),
                )
        });
        self.part(common::GENERAL.say(cx), words::AT_ONCE_KEPT.say(cx))
            .child(settings(looks))
            .child(settings(vec![notifications]))
            .child(settings([version].into_iter().chain(logs).collect()))
    }
}
