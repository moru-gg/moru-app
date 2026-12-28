//! Pages of a book that say again what the page before has just said.

use std::collections::HashMap;

use moru_core::scene::{Scene, SceneKind};

use super::Placed;
use super::sheet::Sheet;

/// Words at a page's end and at the next one's beginning that are compared.
const TAIL: usize = 5;
const HEAD: usize = 4;
/// Words of the next page among which the last two of a page are looked for.
const NEAR: usize = 14;
/// Characters that both have, where a language writes no spaces.
const RUN: std::ops::RangeInclusive<usize> = 4..=20;

/// The pages that begin with what the page before ends with, though their
/// sources don't, and what to say of them: half a sentence translated twice.
pub fn repeats(scenes: &[Scene], placed: &[Placed], sheet: &Sheet<'_>) -> HashMap<usize, String> {
    let mut found = HashMap::new();
    for Placed { scene, rows } in placed {
        let scene = &scenes[*scene];
        if scene.kind != SceneKind::Book {
            continue;
        }
        let is_page = |at: usize| {
            scene
                .notes
                .get(at)
                .is_some_and(|note| note.starts_with("page "))
        };
        for pair in rows.windows(2) {
            let [(before, one), (page, other)] = *pair else {
                continue;
            };
            if other != one + 1 || !is_page(one) || !is_page(other) {
                continue;
            }
            let sources = [before, page].map(|row| sheet.rows[row].at.source);
            let [Some(said), Some(text)] = [before, page].map(|row| sheet.rows[row].delivered())
            else {
                continue;
            };
            if goes_on(sources[0]) && again(said, text) && !again(sources[0], sources[1]) {
                let end: Vec<&str> = said.split_whitespace().collect();
                let end = end[end.len().saturating_sub(TAIL)..].join(" ");
                found.insert(
                    page,
                    format!(
                        "Maybe says again what the page before ends with (`…{end}`): of a \
                         sentence that runs over the end of a page, each page has its own half"
                    ),
                );
            }
        }
    }
    found
}

/// Whether a page ends inside a sentence.
fn goes_on(source: &str) -> bool {
    let last = source.trim_end().chars().next_back();
    last.is_some_and(|c| c.is_alphanumeric() || matches!(c, ',' | ';' | '、' | '，'))
}

fn again(before: &str, page: &str) -> bool {
    fn words<'t>(words: impl Iterator<Item = &'t str>, most: usize) -> Vec<&'t str> {
        words
            .map(|word| word.trim_matches(|c: char| !c.is_alphanumeric()))
            .filter(|word| !word.is_empty())
            .take(most)
            .collect()
    }
    // The last word first.
    let tail = words(before.split_whitespace().rev(), TAIL);
    let near = words(page.split_whitespace(), NEAR);
    let head = &near[..near.len().min(HEAD)];
    let (Some(last), Some(first)) = (tail.first(), head.first()) else {
        return false;
    };
    let shared = head
        .iter()
        .filter(|word| tail.iter().any(|other| same(word, other)));
    if shared.count() >= 2
        || tail.iter().take(3).any(|word| same(word, first))
        || head.iter().take(3).any(|word| same(word, last))
        || tail.get(1).is_some_and(|before| {
            near.windows(2)
                .any(|two| same(two[0], before) && same(two[1], last))
        })
    {
        return true;
    }
    let end: Vec<char> = before.trim_end().chars().rev().take(*RUN.end()).collect();
    let start: Vec<char> = page.trim_start().chars().take(*RUN.end()).collect();
    RUN.take_while(|&run| run <= end.len().min(start.len()))
        .any(|run| end[..run].iter().rev().eq(&start[..run]))
}

/// Whether two words are one, whatever particle a Korean one has.
fn same(one: &str, other: &str) -> bool {
    let hangul = |c: char| ('가'..='힣').contains(&c);
    let (short, long) = if one.len() <= other.len() {
        (one, other)
    } else {
        (other, one)
    };
    let length = short.chars().count();
    if short.chars().any(hangul) {
        let rest = long.strip_prefix(short);
        return length > 1 && rest.is_some_and(|rest| rest.chars().count() <= 3);
    }
    length > 3 && short.to_lowercase() == long.to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_that_begins_with_the_end_of_the_one_before_is_noticed() {
        for (before, page) in [
            (
                "처음에는 투영된 위상들의",
                "위상들의 의식과 나눈 회담이 몹시 불만스러웠다.",
            ),
            (
                "오늘 이곳을 떠날 때는 무덤 제단 앞 석탄불 위의",
                "무덤 제단 앞 숯불 위의 이단자들.",
            ),
            (
                "드레마리의 건강과",
                "드레마리의 편의, 행복에 크게 기여했네.",
            ),
            ("그림자 한 줄기만이 보였다", "보였다. 그러더니 그 그림자가"),
            (
                "네 주요 도시에 있는 교구와 테이룬 수도원을",
                "우뚝 솟은 신록 산맥의 테이룬 수도원을 찾아다녔다.",
            ),
            ("he saw the gates of the city", "the city gates were open."),
            ("彼は古い城の大きな門を", "大きな門を開けた。"),
        ] {
            assert!(again(before, page), "{before} | {page}");
        }
        for (before, page) in [
            (
                "경작지가 언덕 너머로 넓게",
                "펼쳐져 있다. 그 너머로는 숲이다.",
            ),
            ("그가 문을 열고", "안으로 들어섰다."),
            ("the king of the north", "of whom nobody spoke"),
            ("彼は古い城の門を", "静かに開けた。"),
        ] {
            assert!(!again(before, page), "{before} | {page}");
        }
        assert!(goes_on("the meeting I did have with the projected "));
        assert!(!goes_on("It was over.”"));
    }
}
