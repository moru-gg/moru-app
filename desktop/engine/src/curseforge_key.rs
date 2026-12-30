//! moru's key for CurseForge. Only a program that was built with it opens CurseForge.

mod mask;

use std::hint::black_box;

use mask::masked;

/// As build.rs has written it down.
const MASKED: Option<&[u8]> = include!(concat!(env!("OUT_DIR"), "/curseforge_key.rs"));

/// Whether there is one, for those who only want to say so.
pub fn has_curseforge_key() -> bool {
    MASKED.is_some()
}

pub(crate) fn curseforge_key() -> Option<String> {
    // The compiler would work it out, and the program would have it as it is.
    let key = masked(black_box(MASKED?));
    Some(String::from_utf8(key).expect("build.rs has read it as text"))
}

#[cfg(test)]
mod tests {
    use super::masked;

    #[test]
    fn a_key_comes_back_as_it_was_and_nothing_of_it_is_in_the_program() {
        for key in ["$2a$10$abcdefghijklmnopqrstuv", "k", &"a".repeat(300)] {
            let hidden = masked(key.as_bytes());
            assert_eq!(masked(&hidden), key.as_bytes());
            let shown = String::from_utf8_lossy(&hidden).into_owned();
            let part = &key[..key.len().min(4)];
            assert!(!shown.contains(part), "{part} in {shown:?}");
        }
    }
}
