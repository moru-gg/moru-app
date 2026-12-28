//! Pictures of what screens are put together from, each as a screen would use it.

use gpui::{
    AnyElement, App, AppContext as _, Context, Div, Entity, InteractiveElement as _, IntoElement,
    ParentElement, Render, ScrollHandle, SharedString, Styled, Window, div, point,
    prelude::FluentBuilder, px,
};
use moru_frame::{
    Place,
    shots::{Shot, shot},
};
use moru_ui::{
    Colors, Drawer, Field, Icon, Item, Menu, PickRow, Type, asking, blank, button, checkbox, chip,
    choice, choices, crumb, decided, decisions, dialog, drawer, icon, icon_button, one_of, page,
    pick_row, question, range, reading, saying, select, setting, settings, single, stuck, text,
    toast, toggle,
};

#[derive(Clone, Copy, Default, PartialEq)]
enum Shows {
    #[default]
    Buttons,
    Controls,
    Decided,
    Choices,
    Tight,
    Stuck,
    Blank,
    Nothing,
    Reading,
    Lines,
    Rows,
    Drawer,
    Toast,
}

struct Parts {
    shows: Shows,
    scroll: ScrollHandle,
    field: Entity<Field>,
    key: Entity<Field>,
    menu: Option<Entity<Menu>>,
}

type Cx<'a> = Context<'a, Parts>;

fn heading(words: &'static str) -> impl IntoElement {
    text(words).style(Type::of(16., 640, 22.))
}

fn line() -> Div {
    div().flex().flex_wrap().items_center().gap(px(10.))
}

fn picture(cx: &App) -> Div {
    let p = cx.colors();
    div().size(px(28.)).rounded(px(6.)).bg(p.sage_soft)
}

fn pack(cx: &App) -> impl IntoElement + use<> {
    crumb("back", "Prominence II: Hasturian Era")
        .mark(picture(cx))
        .note("v4.3.0")
        .beside(
            button("languages", "영어 → 한국어")
                .link()
                .after(Icon::Sliders),
        )
}

fn buttons(cx: &App) -> AnyElement {
    let kinds = |id: &'static str| {
        line()
            .child(
                button((id, 0usize), "번역하기")
                    .primary()
                    .icon(Icon::Languages),
            )
            .child(button((id, 1usize), "플레이").cream().icon(Icon::Play))
            .child(button((id, 2usize), "모두 멈추기"))
            .child(button((id, 3usize), "나중에").ghost())
            .child(
                button((id, 4usize), "모드팩 지우기")
                    .danger()
                    .icon(Icon::Trash),
            )
    };
    let off = |id: &'static str| {
        line()
            .child(button((id, 0usize), "번역하기").primary().disabled(true))
            .child(button((id, 1usize), "플레이").cream().disabled(true))
            .child(button((id, 2usize), "모두 멈추기").disabled(true))
            .child(button((id, 3usize), "나중에").ghost().disabled(true))
    };
    let sizes = line()
        .child(button("link", "자세히").link().after(Icon::ChevronDown))
        .child(button("small", "표에서 고치기").small())
        .child(button("in-row", "시간과 비용 보기").in_row().primary())
        .child(button("medium", "계속하기"))
        .child(
            button("tall", "다시 확인하기")
                .tall(43.)
                .icon(Icon::Refresh),
        )
        .child(button("large", "번역 파일 저장").large())
        .child(icon_button("close", Icon::X, "닫기"))
        .child(icon_button("more", Icon::More, "더 보기").small());
    let icons = [
        Icon::BrokenFile,
        Icon::ChevronUp,
        Icon::Coffee,
        Icon::Disk,
        Icon::External,
        Icon::Memory,
        Icon::Monitor,
        Icon::Wallet,
    ];
    let color = cx.colors().fg_2;
    div()
        .flex()
        .flex_col()
        .gap(px(18.))
        .child(heading("단추"))
        .child(kinds("kinds"))
        .child(off("off"))
        .child(sizes)
        .child(button("submit", "번역 시작하기").submit())
        .child(line().children(icons.map(|mark| icon(mark, 24., color))))
        .into_any_element()
}

fn controls(parts: &Parts, cx: &App) -> AnyElement {
    let marks = [2, 4, 6, 8, 10, 12, 16, 20, 24, 28, 32];
    let marks = marks.map(|mark: u32| (mark, SharedString::from(format!("{mark}GB로 바꾸기"))));
    let memory = |id: &'static str| {
        range(id, "게임에 쓸 램", 8, (1, 32, 1))
            .wide()
            .enough(12)
            .marks(marks.to_vec())
            .says("12GB까지 넉넉해요", "이 컴퓨터 32GB")
    };
    let by = |id, on: bool, cx: &App| {
        let choices = vec![(false, "자동".into()), (true, "직접".into())];
        one_of(id, choices, on, |_, _, _| {}, cx)
    };
    let rows = vec![
        setting("게임에 쓸 램")
            .what_for("모드 수에 맞춰 게임을 켤 때마다 정해요")
            .control(by("automatic", false, cx))
            .below(memory("memory").by_itself(6, 10)),
        setting("게임에 쓸 램")
            .control(by("by-hand", true, cx))
            .below(memory("own")),
        setting("게임을 켜면 모루 창 숨기기")
            .what_for("창을 숨겨도 번역과 받기는 계속돼요")
            .control(toggle("hides", "게임을 켜면 모루 창 숨기기", true).says("켜짐")),
        setting("이미 있는 번역 찾기")
            .control(toggle("finds", "이미 있는 번역 찾기", false).says("꺼짐")),
        setting("번역할 언어").control(select(
            "into",
            "번역할 언어",
            vec!["한국어".into(), "日本語".into(), "简体中文".into()],
            Some(0),
        )),
        setting("API 키").control(div().w(px(260.)).child(parts.key.clone())),
    ];
    div()
        .flex()
        .flex_col()
        .gap(px(14.))
        .max_w(px(880.))
        .child(settings(rows))
        .child(
            line()
                .child(chip("all", "모두", true).count("30"))
                .child(chip("groups", "친구들이랑", false).count("4"))
                .child(checkbox("small", "작은 체크", true))
                .child(checkbox("empty", "빈 체크", false))
                .child(checkbox("large", "큰 체크", true).large())
                .child(checkbox("large-empty", "빈 큰 체크", false).large())
                .child(div().w(px(220.)).child(parts.field.clone())),
        )
        .into_any_element()
}

fn decided_page(parts: &Parts, window: &Window, cx: &App) -> AnyElement {
    let rows = vec![
        decided("what", "번역할 내용", "그림 속 글자까지 전부").on_click(|_, _, _| {}),
        decided("care", "꼼꼼함", "알맞게")
            .note("이름을 통일하고 모든 줄을 다시 봐요")
            .praise("추천")
            .on_click(|_, _, _| {}),
        decided("ai", "번역할 AI", "Gemini 3.5 Flash Lite").note("쓴 만큼 Google에 직접 내요"),
    ];
    single("decided", &parts.scroll)
        .child(pack(cx))
        .child(question("남은 47,692줄을 번역할까요?", window))
        .child(saying("이미 한국어인 29,863줄은 그대로 둬요", window, cx))
        .child(decisions(rows))
        .child(
            div()
                .mt(px(24.))
                .child(button("begin", "번역 시작하기").submit()),
        )
        .into_any_element()
}

fn choices_page(parts: &Parts, window: &Window, cx: &App) -> AnyElement {
    let all = vec![
        choice("fast", "빠르게", false)
            .note("Gemini 3.5 Flash Lite로 번역하고 어색한 줄만 다시 봐요")
            .price("약 11,000~18,000원", "약 29분~1시간 25분"),
        choice("well", "알맞게", true)
            .praise("추천")
            .note(
                "Gemini 3.5 Flash Lite로 번역해요. Gemini 3.8 Flash로 이름을 정하고 모든 줄을 다시 봐요.",
            )
            .price("약 19,000~31,000원", "약 35분~1시간 45분"),
        choice("best", "가장 좋게", false)
            .note("연결한 AI로는 고를 수 없어요")
            .disabled(true),
    ];
    single("choices", &parts.scroll)
        .most(684.)
        .child(pack(cx))
        .child(question("얼마나 꼼꼼하게 번역할까요?", window))
        .child(choices(all, window))
        .into_any_element()
}

fn tight_page(parts: &Parts, window: &Window, cx: &App) -> AnyElement {
    let names = [
        "ChatGPT 구독",
        "Claude 구독",
        "Google Gemini API 키",
        "Ollama",
    ];
    let all = names.into_iter().enumerate().map(|(ix, name)| {
        choice(("ai", ix), name, ix == 0)
            .note("GPT-6 Luna")
            .price("추가 요금 없음", "약 35분~1시간 45분")
            .tight()
    });
    single("tight", &parts.scroll)
        .most(684.)
        .child(pack(cx))
        .child(question("어떤 AI로 번역할까요?", window))
        .child(choices(all.collect(), window))
        .into_any_element()
}

fn rows(cx: &App) -> AnyElement {
    let p = cx.colors();
    let mods = [
        ("Chipped", "Acacia Barrel", "7,258줄", false),
        ("Simply Swords", "The Devourer", "2,703줄", true),
        (
            "Applied Energistics 2",
            "Crystal Resonance Generator",
            "2,242줄",
            true,
        ),
        (
            "Prominent",
            "Great Juggernaut's Chestplate",
            "1,438줄",
            false,
        ),
    ];
    let rows = mods
        .into_iter()
        .enumerate()
        .map(|(ix, (name, says, left, on))| {
            let row: PickRow = pick_row(("mod", ix), name, on).on_pick(|_, _, _| {});
            row.child(
                div()
                    .w(px(220.))
                    .child(text(name).style(Type::of(14., 530, 20.)).ellipsis()),
            )
            .child(
                div().flex_1().min_w_0().child(
                    text(says)
                        .style(Type::of(14., 400, 20.))
                        .ellipsis()
                        .color(p.fg_2),
                ),
            )
            .child(text(left).style(Type::of(14., 630, 20.)).tabular())
        });
    div()
        .flex()
        .flex_col()
        .child(heading("모드 2개 선택"))
        .children(rows)
        .into_any_element()
}

fn shared(parts: &Parts, cx: &App) -> Drawer {
    let p = cx.colors();
    drawer("shared", 500., parts.shows == Shows::Drawer)
        .on_close(|_, _, _| {})
        .titled("맞는 번역 3개", "닫기")
        .child(
            text("올린 사람과 원문 버전이 다른 번역이에요")
                .wrap()
                .color(p.fg_2),
        )
        .foot(button("undo", "되돌리기"))
        .foot(button("put", "이 번역 넣기").primary())
}

impl Render for Parts {
    fn render(&mut self, window: &mut Window, cx: &mut Cx) -> impl IntoElement {
        let on_page = |inside: AnyElement, scroll: &ScrollHandle| {
            page("parts", scroll).child(inside).into_any_element()
        };
        let on_single = |inside: AnyElement, scroll: &ScrollHandle| {
            let single = single("alone", scroll).most(560.);
            single.child(inside).into_any_element()
        };
        let broken = || {
            stuck(
                "read",
                Icon::Book,
                "Prominence II에서 모드팩 정보를 읽지 못했어요",
            )
            .says("게임 파일과 월드는 바뀌지 않았어요")
            .raw_cause("자세히", "manifest.json: expected value at line 1 column 1")
            .action(button("again", "다시 읽기").primary().icon(Icon::Refresh))
        };
        let inside = match self.shows {
            Shows::Buttons => on_page(buttons(cx), &self.scroll),
            Shows::Controls => on_page(controls(self, cx), &self.scroll),
            Shows::Decided => decided_page(self, window, cx),
            Shows::Choices => choices_page(self, window, cx),
            Shows::Tight => tight_page(self, window, cx),
            Shows::Stuck => on_single(
                broken()
                    .adds("보내기를 누르기 전에는 아무것도 보내지 않아요")
                    .action(button("mine", "내 모드팩 보기").icon(Icon::Grid))
                    .into_any_element(),
                &self.scroll,
            ),
            Shows::Blank => on_single(
                blank("jobs", Icon::Languages, "아직 번역한 것이 없어요")
                    .says("모드팩을 고르면 바로 시작할 수 있어요")
                    .action(button("pick", "모드팩 고르기").primary())
                    .into_any_element(),
                &self.scroll,
            ),
            Shows::Nothing => on_page(
                blank("nothing", Icon::Search, "‘cobbl’에 맞는 이름이 없어요")
                    .in_middle()
                    .action(button("clear", "찾기 지우기").icon(Icon::X))
                    .into_any_element(),
                &self.scroll,
            ),
            Shows::Reading => on_page(
                reading("home", "모드팩을 읽고 있어요")
                    .action(button("later", "나중에 할게요").ghost())
                    .into_any_element(),
                &self.scroll,
            ),
            Shows::Lines => on_page(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .child(broken().in_line())
                    .into_any_element(),
                &self.scroll,
            ),
            Shows::Rows | Shows::Drawer | Shows::Toast => on_page(rows(cx), &self.scroll),
        };
        div()
            .id("parts-place")
            .relative()
            .size_full()
            .child(inside)
            .child(shared(self, cx))
            .children(self.menu.clone())
            .when(self.shows == Shows::Toast, |place| {
                place.child(toast("목록에서 작업 기록을 지웠어요").undo("되돌리기", |_, _, _| {}))
            })
    }
}

fn state(name: &'static str, shows: Shows) -> Shot<()> {
    shot(name, Place::Home).then(move |parts: &mut Parts, _, cx: &mut Cx| {
        parts.shows = shows;
        cx.notify();
    })
}

/// What can be done with a card, and where the pointer goes in it.
fn menu(name: &'static str, keys: &'static [&'static str]) -> Shot<()> {
    let opened = state(name, Shows::Rows).then(|parts: &mut Parts, window, cx: &mut Cx| {
        let act = |_: &mut Window, _: &mut App| {};
        let field = cx.new(|cx| Field::new("group", "묶음 이름", window, cx).sunk());
        let groups = vec![
            Item::new("친구들이랑", act).checked(true),
            Item::new("언젠가", act).checked(false),
            Item::new("묶음에서 빼기", act).icon(Icon::Minus),
            Item::line(),
            Item::more(
                "새 묶음 만들기",
                vec![Item::form("묶음 이름", field, "만들기", act)],
            )
            .icon(Icon::Plus),
        ];
        let items = vec![
            Item::new("번역하기", act).icon(Icon::Languages).first(),
            Item::new("플레이", act).icon(Icon::Play),
            Item::new("자세히 보기", act).icon(Icon::Eye),
            Item::line(),
            Item::new("게임 폴더 열기", act).icon(Icon::Folder),
            Item::more("묶음 바꾸기", groups).icon(Icon::Layers),
            Item::new("게임에 쓸 램", act)
                .icon(Icon::Memory)
                .value("자동 10GB"),
            Item::new("Translate it into another language instead", act).icon(Icon::Globe),
            Item::line(),
            Item::new("월드 빼고 복제하기", act)
                .icon(Icon::Copy)
                .disabled(true),
            Item::new("모드팩 지우기", act).icon(Icon::Trash).danger(),
            Item::says("Modrinth App에서 지워 주세요").icon(Icon::Info),
        ];
        parts.menu = Some(Menu::open(point(px(300.), px(90.)), items, window, cx));
        cx.notify();
    });
    keys.iter().fold(opened, |shot, key| {
        shot.act(move |_, window, cx| {
            let key = gpui::Keystroke::parse(key).expect("it is a key");
            window.defer(cx, move |window, cx| {
                window.dispatch_keystroke(key, cx);
            });
        })
    })
}

fn all() -> Vec<Shot<()>> {
    vec![
        state("buttons", Shows::Buttons),
        state("controls", Shows::Controls),
        state("decided", Shows::Decided),
        state("choices", Shows::Choices),
        state("choices-tight", Shows::Tight),
        state("stuck", Shows::Stuck),
        state("blank", Shows::Blank),
        state("nothing", Shows::Nothing),
        state("reading", Shows::Reading).after(1500),
        state("stuck-line", Shows::Lines),
        state("rows", Shows::Rows),
        state("drawer", Shows::Drawer),
        state("toast", Shows::Toast),
        menu("menu", &[]),
        menu(
            "menu-beside",
            &["down", "down", "down", "down", "down", "right"],
        ),
        menu(
            "menu-form",
            &[
                "down", "down", "down", "down", "down", "right", "end", "right",
            ],
        ),
        state("dialog", Shows::Rows).act(|shell, window, cx| {
            let question = asking(cx, |_, _| {
                dialog("trash", "Backrooms: Found Footage을 휴지통으로 옮길까요?")
                    .says("이 모드팩의 월드도 함께 휴지통으로 가요")
                    .answer(button("trash", "휴지통으로 옮기기").icon(Icon::Trash))
                    .answer(button("leave", "닫기").first())
                    .on_close("닫기", |_, _, _| {})
            });
            shell.ask(Some(question.into()), window, cx);
        }),
    ]
}

fn main() -> anyhow::Result<()> {
    moru_frame::shots::main(all(), |(), _, _, window, cx| {
        cx.new(|cx| Parts {
            shows: Shows::default(),
            scroll: ScrollHandle::new(),
            field: cx.new(|cx| Field::new("search", "모드팩 찾기", window, cx).search()),
            key: cx.new(|cx| Field::new("key", "키를 붙여 넣으세요", window, cx).sunk()),
            menu: None,
        })
        .into()
    })
}
