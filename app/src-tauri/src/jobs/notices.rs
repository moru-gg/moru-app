//! The two things a person is told of while they look elsewhere, once each:
//! a translation is done, or it waits for something only they can do.

use super::after::{AfterView, Hold, StepView};
use super::keeper::Need;
use super::*;
use crate::maps::goes_into_world;
use crate::prompts::Lang;

impl Workbench {
    /// The name a person knows the job by.
    fn known_as(&self, job: &JobDir) -> String {
        let place = self.job_locations(job);
        place
            .display_name
            .or_else(|| place.instance.and_then(|instance| instance.name))
            .or_else(|| {
                let folder = Path::new(&job.record.modpack).file_name()?;
                Some(folder.to_string_lossy().into_owned())
            })
            .unwrap_or_default()
    }

    fn notify(&self, job: &JobDir, title: &str, body: String) {
        if !self.settings().notify {
            return;
        }
        let body = [self.known_as(job), body]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        self.0.shell.notify(title, &body, &job.record.id);
    }

    /// What the tray icon's menu offers: the window back, and an end.
    pub fn tray_words(&self) -> [&'static str; 2] {
        let lang = Lang::of(&self.settings().ui_locale);
        [
            ["열기", "Open", "開く", "打开"],
            ["끝내기", "Quit", "終了", "退出"],
        ]
        .map(|words| lang.pick(words))
    }

    /// The window closed while `id` goes on. Said the first time only, where
    /// the person looks now.
    pub fn tell_background(&self, id: &str) {
        if lock(&self.0.preferences).told_background {
            return;
        }
        let told = self.change_preferences(|saved| {
            saved.told_background = true;
            Ok(())
        });
        if let Err(error) = told {
            moru_core::warn!("that jobs go on without the window is told again: {error}");
        }
        let lang = Lang::of(&self.settings().ui_locale);
        let title = lang.pick([
            "창을 닫아도 번역은 계속돼요",
            "Translation continues with the window closed",
            "ウィンドウを閉じても翻訳は続きます",
            "关闭窗口后翻译仍在继续",
        ]);
        let place = if cfg!(target_os = "macos") {
            [
                "메뉴 막대에서 모루를 다시 열거나 끝낼 수 있어요",
                "You can reopen or quit moru from the menu bar",
                "メニューバーの moru · 開く · 終了",
                "菜单栏中的 moru · 打开 · 退出",
            ]
        } else {
            [
                "작업 표시줄 오른쪽 아래에서 모루를 다시 열거나 끝낼 수 있어요",
                "You can reopen or quit moru from the system tray",
                "通知領域の moru · 開く · 終了",
                "通知区域中的 moru · 打开 · 退出",
            ]
        };
        self.0.shell.notify(title, lang.pick(place), id);
    }

    pub(super) fn notify_finished(&self, job: &JobDir, after: &AfterView) {
        let lang = Lang::of(&self.settings().ui_locale);
        let map = job.record.options.map;
        let map = map.then(|| goes_into_world(&job.record.options));
        let title = lang.pick([
            "번역이 끝났어요",
            "Translation complete",
            "翻訳が終わりました",
            "翻译完成",
        ]);
        let facts = [placed(lang, &after.place, map), shared(lang, after)];
        let body = facts.into_iter().flatten().collect::<Vec<_>>().join(" · ");
        self.notify(job, title, body);
    }

    pub(super) fn notify_need(&self, job: &JobDir, what: Need) {
        let lang = Lang::of(&self.settings().ui_locale);
        let title = lang.pick([
            "번역이 멈췄어요",
            "Translation paused",
            "翻訳が止まりました",
            "翻译已停止",
        ]);
        self.notify(job, title, lang.pick(need(what)).to_owned());
    }
}

/// What became of the game or of the map, when it was asked for: of a map
/// `Some(true)` when it is changed itself.
fn placed(lang: Lang, step: &StepView, map: Option<bool>) -> Option<&'static str> {
    let words = match (step.state, step.hold) {
        ("off", _) => return None,
        ("done", _) if map == Some(true) => [
            "맵에 넣었어요",
            "We added the translation to your map",
            "マップに適用済み",
            "已放入地图",
        ],
        ("done", _) if map == Some(false) => [
            "맵 번역을 저장했어요",
            "We saved the map translation",
            "翻訳版を保存",
            "已保存译本",
        ],
        ("done", _) => [
            "게임에 넣었어요",
            "We added the translation to your game",
            "ゲームに適用済み",
            "已放入游戏",
        ],
        ("waiting", Some(Hold::Game)) => [
            "게임을 끄면 번역을 넣을게요",
            "We’ll add the translation when you close the game",
            "ゲームを閉じると適用",
            "关闭游戏后放入",
        ],
        ("waiting", Some(Hold::World)) => [
            "월드를 닫으면 번역을 넣을게요",
            "We’ll add the translation when you close the world",
            "ワールドを閉じると適用",
            "关闭世界后放入",
        ],
        ("waiting", Some(Hold::GameUnsure)) => [
            "게임이 꺼져 있는지 확인해 주세요",
            "Check if Minecraft is closed",
            "ゲームを閉じたか確認",
            "请确认已关闭游戏",
        ],
        ("waiting", Some(Hold::Folder)) => [
            "모드팩 폴더를 찾지 못했어요",
            "We couldn’t find the modpack folder",
            "ゲームフォルダーなし",
            "找不到游戏文件夹",
        ],
        _ => [
            "번역을 게임에 넣지 못했어요",
            "We couldn’t add the translation to your game",
            "ゲームに適用できず",
            "未能放入游戏",
        ],
    };
    Some(lang.pick(words))
}

fn shared(lang: Lang, after: &AfterView) -> Option<&'static str> {
    let words = match (after.share.state, after.share.hold) {
        // Whoever has them go up by themselves would think that it did.
        ("off", _) if after.asks_first => [
            "moru.gg에는 아직 올리지 않았어요",
            "The translation isn’t on moru.gg yet",
            "まだ共有していません",
            "尚未分享",
        ],
        ("off", _) => return None,
        ("done", _) => [
            "moru.gg에 올렸어요",
            "We uploaded the translation to moru.gg",
            "共有済み",
            "已分享",
        ],
        ("waiting", Some(Hold::Name)) => [
            "moru.gg에 올릴 때 쓸 이름을 정해 주세요",
            "Choose a name for your upload to moru.gg",
            "共有には名前が必要",
            "分享需要名称",
        ],
        ("waiting", _) => [
            "moru.gg에 다시 올려 볼게요",
            "We’ll try uploading to moru.gg again",
            "接続後に共有",
            "联网后分享",
        ],
        _ => [
            "moru.gg에 못 올렸어요",
            "We couldn’t upload to moru.gg",
            "共有できず",
            "未能分享",
        ],
    };
    Some(lang.pick(words))
}

fn need(what: Need) -> [&'static str; 4] {
    match what {
        Need::Approval => [
            "이어서 번역하려면 예상 비용을 확인해 주세요",
            "Check the estimated cost to resume translation",
            "続けるには金額を確認",
            "继续前请确认费用",
        ],
        Need::Budget => [
            "정한 금액을 다 썼어요",
            "You’ve reached your spending limit",
            "上限額に到達",
            "已达花费上限",
        ],
        Need::Credit => [
            "AI에 충전한 돈을 다 썼어요",
            "Your AI balance has run out",
            "AI アカウントの残高不足",
            "AI 账户余额不足",
        ],
        Need::SignIn => [
            "AI 로그인이나 API 키를 확인해 주세요",
            "Check your AI sign-in or API key",
            "AI に再ログインしてください",
            "请重新登录 AI",
        ],
        Need::Model => [
            "다른 AI를 고르면 이어서 번역해요",
            "Choose another AI to resume translation",
            "AI モデルを選び直してください",
            "请重新选择 AI 模型",
        ],
        Need::Folder => [
            "모드팩 폴더를 찾지 못했어요",
            "We couldn’t find the modpack folder",
            "Modpack フォルダーなし",
            "找不到整合包文件夹",
        ],
        Need::MapPack => [
            "맵에 쓸 리소스팩을 다시 골라 주세요",
            "Choose the map’s resource pack again",
            "マップのリソースパックなし",
            "找不到地图的资源包",
        ],
        Need::Version => [
            "모드팩 버전이 바뀌었어요",
            "The modpack version changed",
            "Modpack のバージョンが変わりました",
            "整合包版本已变",
        ],
        Need::Nothing => [
            "더 번역할 줄이 없어요",
            "There’s nothing left to translate",
            "翻訳する文がありません",
            "没有可翻译的内容",
        ],
        Need::Batch => [
            "AI가 이번엔 반값 번역을 거절했어요",
            "The AI declined this half-price request",
            "AI がバッチを拒否",
            "AI 拒绝了批量请求",
        ],
        Need::Disk => [
            "저장 공간이 모자라요",
            "Your disk is full",
            "ディスクに保存できず",
            "无法写入磁盘",
        ],
        Need::Trouble => [
            "같은 오류가 계속 나요",
            "The same error keeps coming up",
            "何度も失敗しました",
            "多次失败",
        ],
    }
}
