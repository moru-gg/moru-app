//! Which language a text is in, as far as its letters tell.

use std::sync::LazyLock;

use regex::Regex;

/// Everyday characters China simplified, each with the one it replaced, that
/// neither Japan nor Taiwan writes.
pub(crate) const SIMPLIFIED: &str = "们这说时过发对为东车门见长马鸟鱼龙风飞书买卖读语话请谁调谈论记计许设试该详误谢让认识讲经给还进远运选边达迁级红绿纸线组织终结绝统维缩总绕动务劳势励战戏观欢权难双变处备复头夺实宝审宽宾对导将尽层属岁岛币帐师带帮广库应庙开异弃张弹强归录彻径忆怀态总恋恶惊惯愿户执扩扫扬护报担拟拥择挂挡挥损换据掷摄数断无旧时显晓暂术机杀杂条来极构枪标树样桥检楼毁气没泪泽洁测济浓润涨渐温湾湿满灭灯灵灾炉点炼烂热爱爷牵犹独狱猎猫环现电画疗盐监盖盘矿码砖础确离种积称稳穷窃竞笔筑简类粮紧约纯纳纵纷纹练细绍绘络绩续缘网罗罚罢职联聪肃胜脏脑腾艺节苏药获虽虫补装览觉规视触订训议许诉证评词译诚询贝财责败货质贵费资赏赖赞赢赵跃践踪车轨转轮软轻载输辞辑适逻遗邮释针钉钟钢钥钱铁铜银链销锁锅错锻镇闪闭问间闻闹阅队阳阴阵际陆险随隐隶难雾静韩页顶项顺须顾顿预领频颗题颜额风饥饭饮饰饱馆驱驻骑验骨鲁鲜鸡鸣鹰麦黄齐齿龄";
pub(crate) const TRADITIONAL: &str = "們這說時過發對為東車門見長馬鳥魚龍風飛書買賣讀語話請誰調談論記計許設試該詳誤謝讓認識講經給還進遠運選邊達遷級紅綠紙線組織終結絕統維縮總繞動務勞勢勵戰戲觀歡權難雙變處備復頭奪實寶審寬賓導將盡層屬歲島幣帳師帶幫廣庫應廟開異棄張彈強歸錄徹徑憶懷態戀惡驚慣願戶執擴掃揚護報擔擬擁擇掛擋揮損換據擲攝數斷無舊顯曉暫術機殺雜條來極構槍標樹樣橋檢樓毀氣沒淚澤潔測濟濃潤漲漸溫灣濕滿滅燈靈災爐點煉爛熱愛爺牽猶獨獄獵貓環現電畫療鹽監蓋盤礦碼磚礎確離種積稱穩窮竊競筆築簡類糧緊約純納縱紛紋練細紹繪絡績續緣網羅罰罷職聯聰肅勝臟腦騰藝節蘇藥獲雖蟲補裝覽覺規視觸訂訓議訴證評詞譯誠詢貝財責敗貨質貴費資賞賴贊贏趙躍踐蹤軌轉輪軟輕載輸辭輯適邏遺郵釋針釘鐘鋼鑰錢鐵銅銀鏈銷鎖鍋錯鍛鎮閃閉問間聞鬧閱隊陽陰陣際陸險隨隱隸霧靜韓頁頂項順須顧頓預領頻顆題顏額飢飯飲飾飽館驅駐騎驗魯鮮雞鳴鷹麥黃齊齒齡";

/// The scripts that tell a language on sight. Latin tells nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Script {
    Hangul,
    Kana,
    Han,
    Cyrillic,
    Greek,
    Hebrew,
    Arabic,
    Thai,
    Devanagari,
    Armenian,
    Georgian,
    Tamil,
    Kannada,
    Lao,
    Gothic,
    /// One that no language of the game is written in.
    Other,
}

static LETTER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\p{L}").expect("letter pattern"));
static LATIN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\p{Latin}").expect("Latin pattern"));
static OTHER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[\p{L}--[\p{Latin}\p{Common}\p{Inherited}]]").expect("pattern of other scripts")
});

impl Script {
    /// By their names in Unicode. Kana first: Japanese has Han as well.
    const ALL: [(Self, &str); 15] = [
        (Self::Hangul, "Hangul"),
        (Self::Kana, "Katakana"),
        (Self::Han, "Han"),
        (Self::Cyrillic, "Cyrillic"),
        (Self::Greek, "Greek"),
        (Self::Hebrew, "Hebrew"),
        (Self::Arabic, "Arabic"),
        (Self::Thai, "Thai"),
        (Self::Devanagari, "Devanagari"),
        (Self::Armenian, "Armenian"),
        (Self::Georgian, "Georgian"),
        (Self::Tamil, "Tamil"),
        (Self::Kannada, "Kannada"),
        (Self::Lao, "Lao"),
        (Self::Gothic, "Gothic"),
    ];

    /// The one that tells the language of `locale`.
    pub(crate) fn of(locale: &str) -> Option<Self> {
        let names = names(&locale.to_ascii_lowercase())?;
        let mut all = Self::ALL.iter();
        all.find(|(_, name)| names.contains(name))
            .map(|(script, _)| *script)
    }

    /// Whether a language with the scripts `names` is written with it.
    pub(crate) fn is_of(self, names: &[&str]) -> bool {
        let mut all = Self::ALL.iter();
        all.any(|(script, name)| *script == self && names.contains(name))
    }

    pub(crate) fn of_char(c: char) -> Option<Self> {
        Some(match c {
            '\u{1100}'..='\u{11FF}'
            | '\u{3131}'..='\u{318E}'
            | '\u{A960}'..='\u{A97C}'
            | '\u{AC00}'..='\u{D7FB}'
            | '\u{FFA0}'..='\u{FFDC}' => Self::Hangul,
            // The long-vowel mark and the middle dot also decorate other text.
            '\u{3041}'..='\u{3096}'
            | '\u{309D}'..='\u{309F}'
            | '\u{30A1}'..='\u{30FA}'
            | '\u{30FD}'..='\u{30FF}'
            | '\u{31F0}'..='\u{31FF}'
            | '\u{FF66}'..='\u{FF6F}'
            | '\u{FF71}'..='\u{FF9D}' => Self::Kana,
            '\u{3005}'
            | '\u{3400}'..='\u{4DBF}'
            | '\u{4E00}'..='\u{9FFF}'
            | '\u{F900}'..='\u{FAFF}'
            | '\u{20000}'..='\u{323AF}' => Self::Han,
            // Bopomofo spells Chinese.
            '\u{3105}'..='\u{312F}' | '\u{31A0}'..='\u{31BF}' => Self::Han,
            '\u{0400}'..='\u{052F}'
            | '\u{1C80}'..='\u{1C8F}'
            | '\u{2DE0}'..='\u{2DFF}'
            | '\u{A640}'..='\u{A69F}' => Self::Cyrillic,
            '\u{0370}'..='\u{03FF}' | '\u{1F00}'..='\u{1FFF}' | '\u{2126}' => Self::Greek,
            '\u{0590}'..='\u{05FF}' | '\u{FB1D}'..='\u{FB4F}' => Self::Hebrew,
            '\u{0600}'..='\u{06FF}'
            | '\u{0750}'..='\u{077F}'
            | '\u{08A0}'..='\u{08FF}'
            | '\u{FB50}'..='\u{FDFF}'
            | '\u{FE70}'..='\u{FEFC}' => Self::Arabic,
            '\u{0E01}'..='\u{0E7F}' => Self::Thai,
            '\u{0E80}'..='\u{0EFF}' => Self::Lao,
            '\u{0900}'..='\u{097F}' | '\u{A8E0}'..='\u{A8FF}' => Self::Devanagari,
            '\u{0531}'..='\u{058F}' | '\u{FB13}'..='\u{FB17}' => Self::Armenian,
            '\u{10A0}'..='\u{10FF}' | '\u{1C90}'..='\u{1CBF}' | '\u{2D00}'..='\u{2D2F}' => {
                Self::Georgian
            }
            '\u{0B80}'..='\u{0BFF}' => Self::Tamil,
            '\u{0C80}'..='\u{0CFF}' => Self::Kannada,
            '\u{10330}'..='\u{1034F}' => Self::Gothic,
            '\0'..='\u{024F}' => return None,
            _ if c.is_alphabetic() && OTHER.is_match(c.encode_utf8(&mut [0; 4])) => Self::Other,
            _ => return None,
        })
    }
}

/// Whether `text` has a letter that `locale` is written in, as moru.gg asks.
pub fn has_letter_of(locale: &str, text: &str) -> bool {
    let Some(names) = names(locale) else {
        return LETTER.is_match(text);
    };
    let is_own = |c: char| Script::of_char(c).is_some_and(|script| script.is_of(names));
    names.contains(&"Latin") && LATIN.is_match(text) || text.chars().any(is_own)
}

/// The scripts a language of the game is written in, as Unicode names them: a
/// script subtag of its code decides, else the language. `None` when nobody
/// here knows, or any letter does.
pub(crate) fn names(lang: &str) -> Option<&'static [&'static str]> {
    match lang {
        "sr_cs" => return Some(&["Latin"]),
        "sr_sp" => return Some(&["Cyrillic"]),
        // Upside-down English is mostly symbols.
        "en_ud" => return None,
        _ => {}
    }
    let mut parts = lang.split('_');
    let language = parts.next().unwrap_or_default();
    parts
        .find_map(scripts_of_subtag)
        .or_else(|| scripts_of_language(language))
}

fn scripts_of_subtag(subtag: &str) -> Option<&'static [&'static str]> {
    Some(match subtag {
        "latn" => &["Latin"],
        "cyrl" => &["Cyrillic"],
        "arab" => &["Arabic"],
        "grek" => &["Greek"],
        "hebr" => &["Hebrew"],
        "deva" => &["Devanagari"],
        "taml" => &["Tamil"],
        "hans" | "hant" => &["Han"],
        "jpan" => &["Hiragana", "Katakana", "Han"],
        "kore" => &["Hangul"],
        _ => return None,
    })
}

fn scripts_of_language(language: &str) -> Option<&'static [&'static str]> {
    const LATIN: [&str; 89] = [
        "af", "ast", "az", "bar", "br", "brb", "bs", "ca", "cbk", "cs", "cy", "da", "de", "en",
        "enp", "enws", "eo", "es", "esan", "et", "eu", "fi", "fil", "fo", "fr", "fra", "fur", "fy",
        "ga", "gd", "gl", "go", "haw", "hn", "hr", "hu", "id", "ig", "io", "is", "isv", "it",
        "jbo", "jv", "ksh", "kw", "la", "lb", "li", "lmo", "lol", "lt", "lv", "ms", "mt", "nah",
        "nds", "nl", "nn", "no", "oc", "ovd", "pl", "pls", "pt", "qcb", "qid", "qya", "ro", "se",
        "sk", "sl", "so", "sq", "sv", "sxu", "szl", "tl", "tlh", "tok", "tr", "tzo", "uz", "val",
        "vec", "vi", "vp", "vro", "yo",
    ];
    const CYRILLIC: [&str; 15] = [
        "ru", "uk", "be", "bg", "mk", "kk", "ky", "mn", "tt", "ba", "sah", "cv", "hal", "ry", "rpr",
    ];
    if LATIN.contains(&language) {
        return Some(&["Latin"]);
    }
    if CYRILLIC.contains(&language) {
        return Some(&["Cyrillic"]);
    }
    Some(match language {
        "sr" => &["Cyrillic", "Latin"],
        "el" => &["Greek"],
        "he" | "yi" => &["Hebrew"],
        "ar" | "fa" => &["Arabic"],
        "zlm" => &["Arabic", "Latin"],
        "hi" => &["Devanagari"],
        "ta" => &["Tamil"],
        "kn" => &["Kannada"],
        "th" => &["Thai"],
        "lo" => &["Lao"],
        "ka" => &["Georgian"],
        "hy" => &["Armenian"],
        "got" => &["Gothic"],
        "zh" | "lzh" => &["Han"],
        "ja" => &["Hiragana", "Katakana", "Han"],
        "ko" => &["Hangul"],
        _ => return None,
    })
}

/// Whether the letters of `text` are those of the language of `locale` and
/// of no other that shares its script: Russian and Ukrainian share most of
/// theirs, and the two ways to write Chinese many characters. A text without
/// a telling letter tells nothing.
pub(crate) fn tells(locale: &str, text: &str) -> bool {
    let has = |letters: &str| {
        text.chars()
            .flat_map(char::to_lowercase)
            .any(|c| letters.contains(c))
    };
    let locale = locale.to_ascii_lowercase();
    match locale.split('_').next().unwrap_or_default() {
        "zh" if locale == "zh_cn" => has(SIMPLIFIED) && !has(TRADITIONAL),
        "zh" => has(TRADITIONAL) && !has(SIMPLIFIED),
        "ru" => has("ыэё") && !has("іїєґў"),
        "uk" => (has("їєґ") || has("і")) && !has("ыэёъў"),
        "be" => has("ў") || has("і") && has("ыэё"),
        "bg" => has("ъ") && !has("ыэёіїєґў"),
        "fa" => has("پچژگکی"),
        "ar" => !has("پچژگکی"),
        "ko" | "ja" | "el" | "he" | "th" | "hi" | "hy" | "ka" | "ta" | "kn" => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::{Script, names, tells};

    #[test]
    fn every_language_is_written_with_a_script_that_is_known() {
        let own = [
            ("ko_kr", "설정"),
            ("ja_jp", "設定する"),
            ("zh_tw", "設定ㄅ"),
            ("ru_ru", "Настройки"),
            ("sr_sp", "Подешавања"),
            ("el_gr", "Ρυθμίσεις ἀρχή"),
            ("he_il", "הגדרות"),
            ("fa_ir", "تنظیمات"),
            ("zlm_arab", "تتڤن"),
            ("th_th", "การตั้งค่า"),
            ("lo_la", "ການຕັ້ງຄ່າ"),
            ("hi_in", "सेटिंग"),
            ("hy_am", "Կարգավորումներ"),
            ("ka_ge", "პარამეტრები"),
            ("ta_in", "அமைப்புகள்"),
            ("kn_in", "ಸೆಟ್ಟಿಂಗ್ಗಳು"),
            ("got_de", "𐌲𐌿𐍄𐌹𐍃𐌺"),
        ];
        for (locale, text) in own {
            let names = names(locale).expect(locale);
            let mut letters = text.chars().filter(|c| c.is_alphabetic());
            assert!(
                letters.all(|c| Script::of_char(c).is_some_and(|script| script.is_of(names))),
                "{locale}"
            );
        }
        assert!(names("en_ud").is_none());
        assert!(
            "Größe, ñandú, tiếng Việt, ŝaŭmo, ＡＶＳＹＳ, ꜰᴏᴜɴᴅʀʏ, ℹ µ ー"
                .chars()
                .all(|c| Script::of_char(c).is_none())
        );
        assert!(Script::of_char('ꀀ') == Some(Script::Other));
    }

    #[test]
    fn languages_that_share_a_script_are_told_by_their_own_letters() {
        let chinese = [("zh_cn", "制作齿轮"), ("zh_tw", "製作齒輪")];
        let cyrillic = [
            ("ru_ru", "Добыть дерево"),
            ("uk_ua", "Здобудьте перший ключ і відчиніть браму"),
            ("be_by", "Знайдзіце першы ключ"),
            ("bg_bg", "Намери първия ключ"),
        ];
        let arabic = [("ar_sa", "افتح الباب"), ("fa_ir", "در را باز کنید")];
        for shared in [&chinese[..], &cyrillic, &arabic] {
            for (locale, text) in shared {
                let told: Vec<&str> = shared
                    .iter()
                    .map(|(other, _)| *other)
                    .filter(|other| tells(other, text))
                    .collect();
                assert_eq!(told, [*locale], "{text}");
            }
        }
        // Shared letters only.
        assert!(!tells("zh_cn", "石炭"));
        assert!(!tells("zh_tw", "石炭"));
        assert!(!tells("ru_ru", "Ключ"));
        assert!(!tells("uk_ua", "Ключ"));
    }
}
