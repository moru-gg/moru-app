use serde_json::Value;

use super::closed;
use crate::output::RowRule;

/// moru.gg mends what it already has, and its tests read the same list.
#[test]
fn marks_close_the_way_the_site_closes_them() {
    let cases: Value =
        serde_json::from_str(include_str!("../../../../../contracts/text-cases.json")).unwrap();
    for case in cases["marks"].as_array().unwrap() {
        let (text, right) = (case["text"].as_str().unwrap(), &case["closed"]);
        let mended = closed(text).unwrap_or_else(|| text.to_owned());
        assert_eq!(mended, right.as_str().unwrap(), "{text}");
        assert_eq!(closed(&mended), None, "{text}");
    }
}

#[test]
fn a_page_is_mended_with_its_links_as_tags_and_a_tooltip_is_left_alone() {
    let page = "assets/ae2/ae2guide/items.md";
    let lang = "assets/create/lang/en_us.json";
    let repaired = |path: &str, key: &str, text: &str| {
        RowRule::of(path).repair(key, "source", text).into_owned()
    };
    assert_eq!(
        repaired(
            page,
            "text.1",
            "**<md-link to=\"a.md\">운석</md-link>**을 보세요"
        ),
        "<md-link to=\"a.md\">**운석**</md-link>을 보세요"
    );
    assert_eq!(
        repaired(
            page,
            "text.2",
            "**<md-keep raw=\"`E`\"/>**를 누르고\n**켜기 (E)**를 누르세요"
        ),
        "**<md-keep raw=\"`E`\"/>를** 누르고\n**켜기** (E)를 누르세요"
    );
    let book = "[#](8B0000)*공허 (無)*[#]()의 것";
    assert_eq!(
        repaired(lang, "book.occultism.spirits.text", "*공허 (밤)*의 것"),
        "*공허* (밤)의 것"
    );
    assert_eq!(repaired(lang, "book.occultism.spirits.text", book), book);
    // Create colours the words between underscores by itself.
    let tooltip = "_회전력(SU)_을 전달합니다";
    assert_eq!(repaired(lang, "create.tooltip.shaft", tooltip), tooltip);
}
