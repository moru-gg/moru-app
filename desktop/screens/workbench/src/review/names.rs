//! Names that were translated in more than one way: 「Better Blockz」 at the head of a hundred lines.

use std::{collections::HashMap, ops::Range};

use gpui::SharedString;

use crate::data::review::{Row, RowId, RowStatus};

pub struct Variant {
    pub head: SharedString,
    pub rows: usize,
}

struct Member {
    row: usize,
    head: SharedString,
    /// Where it is in the translation, so that nothing else of that changes.
    at: Range<usize>,
}

/// The head of a label, such as `Better Blockz` in `Better Blockz: Luxe Gold`, and what became of it.
pub struct Name {
    pub source: SharedString,
    /// The most frequent first.
    pub variants: Vec<Variant>,
    members: Vec<Member>,
}

impl Name {
    pub fn rows(&self) -> usize {
        self.members.len()
    }

    /// What gives every other line of it this head.
    pub fn unified(&self, head: &str, rows: &[Row]) -> Vec<(RowId, SharedString)> {
        self.members
            .iter()
            .filter(|member| member.head != *head)
            .filter_map(|member| {
                let row = rows.get(member.row)?;
                let mut text = row.text.as_ref()?.to_string();
                text.replace_range(member.at.clone(), head);
                Some((row.id.clone(), text.into()))
            })
            .collect()
    }
}

/// Swapping a head must never drop a placeholder, a format code or a line break.
fn is_risky(head: &str) -> bool {
    let codes = head.as_bytes().windows(2).any(|pair| {
        pair[0] == b'&' && (pair[1].is_ascii_hexdigit() || b"klmnorKLMNOR".contains(&pair[1]))
    });
    codes || head.contains(|letter: char| letter.is_control() || "%{}§$\\:：".contains(letter))
}

/// What stands before the first colon near the start, and how many letters and words it has.
fn head(text: &str) -> Option<(Range<usize>, usize, usize)> {
    // Heads are short; a long quest text needn't be read whole.
    let near = text.char_indices().nth(96).map_or(text.len(), |(ix, _)| ix);
    let near = &text[..near];
    let end = match (near.find(": "), near.find('：')) {
        (Some(one), Some(other)) => one.min(other),
        (one, other) => one.or(other)?,
    };
    let raw = &text[..end];
    let head = raw.trim();
    if head.is_empty() || is_risky(head) {
        return None;
    }
    let start = raw.len() - raw.trim_start().len();
    Some((
        start..start + head.len(),
        head.chars().count(),
        head.split_whitespace().count(),
    ))
}

/// The heads that became more than one thing, the most widespread first.
pub fn uneven(rows: &[Row]) -> Vec<Name> {
    struct Found {
        source: SharedString,
        variants: Vec<Variant>,
        members: Vec<Member>,
    }
    let mut at: HashMap<String, usize> = HashMap::new();
    let mut all: Vec<Found> = Vec::new();
    for (ix, row) in rows.iter().enumerate() {
        // What was skipped keeps its source on purpose.
        let Some(text) = row
            .text
            .as_ref()
            .filter(|_| !matches!(row.status, RowStatus::Skipped | RowStatus::Pending))
        else {
            continue;
        };
        let Some((source, letters, words)) = head(&row.source) else {
            continue;
        };
        let begins = row.source[source.clone()]
            .chars()
            .next()
            .is_some_and(|letter| letter.is_uppercase() || letter.is_numeric());
        if source.start > 0 || !begins || !(2..=40).contains(&letters) || words > 4 {
            continue;
        }
        // A much longer one is a sentence that happens to have a colon.
        let Some((target, letters, words)) = head(text) else {
            continue;
        };
        if letters > 40 || words > 6 {
            continue;
        }
        let source = &row.source[source];
        let key: String = source
            .chars()
            .filter(|letter| letter.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect();
        let found = *at.entry(key).or_insert_with(|| {
            all.push(Found {
                source: source.to_owned().into(),
                variants: Vec::new(),
                members: Vec::new(),
            });
            all.len() - 1
        });
        let found = &mut all[found];
        let head = &text[target.clone()];
        let head = match found.variants.iter_mut().find(|known| known.head == *head) {
            Some(known) => {
                known.rows += 1;
                known.head.clone()
            }
            None => {
                let head = SharedString::from(head.to_owned());
                found.variants.push(Variant {
                    head: head.clone(),
                    rows: 1,
                });
                head
            }
        };
        found.members.push(Member {
            row: ix,
            head,
            at: target,
        });
    }
    let mut names: Vec<_> = all
        .into_iter()
        .filter(|found| found.variants.len() > 1)
        .map(|mut found| {
            found
                .variants
                .sort_by_key(|known| std::cmp::Reverse(known.rows));
            Name {
                source: found.source,
                variants: found.variants,
                members: found.members,
            }
        })
        .collect();
    names.sort_by_key(|name| std::cmp::Reverse(name.rows()));
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(key: &str, source: &str, text: &str) -> Row {
        Row {
            id: RowId {
                file: "a".into(),
                key: key.to_owned().into(),
            },
            source: source.to_owned().into(),
            text: Some(text.to_owned().into()),
            status: RowStatus::Passed,
            messages: Vec::new(),
            revision: 0,
            reviewed: false,
            changed: false,
            corrected: None,
            drawn: false,
        }
    }

    #[test]
    fn a_name_with_two_translations_gets_one() {
        let rows = [
            row("1", "Better Blockz: Luxe Gold", "더 나은 블록: 럭스 골드"),
            row("2", "Better Blockz: Oak", "베터 블록즈: 참나무"),
            row("3", "Better blockz: Stone", " 베터 블록즈: 돌"),
            row("4", "Better Blockz: §aGrass", "베터 §a블록즈: 풀"),
            row("5", "note: nothing", "주의: 아무것도"),
            row("6", "Create: Gears", "크리에이트: 톱니"),
        ];
        let names = uneven(&rows);
        assert_eq!(names.len(), 1);
        let name = &names[0];
        let variants: Vec<_> = name.variants.iter().map(|v| (&*v.head, v.rows)).collect();
        assert_eq!(variants, [("베터 블록즈", 2), ("더 나은 블록", 1)]);
        assert_eq!(
            name.unified("베터 블록즈", &rows),
            [(rows[0].id.clone(), "베터 블록즈: 럭스 골드".into())]
        );
        let back = name.unified("더 나은 블록", &rows);
        assert_eq!(back[1].1, " 더 나은 블록: 돌");
    }
}
