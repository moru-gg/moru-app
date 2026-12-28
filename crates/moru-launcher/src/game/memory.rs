//! How much memory a pack gets when nobody says: as much as so many mods
//! need, and never so much that the rest of the computer has none.

/// For up to so many mods, so many MB.
const STEPS: [(usize, u32); 5] = [
    (20, 3072),
    (80, 4096),
    (150, 6144),
    (300, 8192),
    (usize::MAX, 10240),
];
/// More than this only makes Java's pauses longer.
const MOST: u32 = 12288;
const LEAST: u32 = 2048;

/// `advised` is what the pack's maker says; the computer has the last word.
pub(crate) fn enough(mods: usize, advised: Option<u32>, computer_mb: u64) -> u32 {
    let step = STEPS.iter().find(|(most, _)| mods <= *most);
    let wanted = advised.unwrap_or_else(|| step.map_or(MOST, |(_, mb)| *mb));
    wanted.min(most(computer_mb)).max(LEAST)
}

/// What a computer can spare: half of what it has.
pub(crate) fn most(computer_mb: u64) -> u32 {
    let half = u32::try_from(computer_mb / 2).unwrap_or(u32::MAX);
    // Computers say a little less than what is on their box.
    half.div_ceil(512).saturating_mul(512).clamp(LEAST, MOST)
}

/// After a pack ran out of `had_mb`; none when the computer has no more.
pub(crate) fn more(had_mb: u32, computer_mb: u64) -> Option<u32> {
    let next = STEPS
        .iter()
        .map(|(_, mb)| *mb)
        .chain([MOST])
        .find(|mb| *mb > had_mb)?;
    let next = next.min(most(computer_mb));
    (next > had_mb).then_some(next)
}

/// After the computer did not have `had_mb`; none when it is little already.
pub(crate) fn less(had_mb: u32, computer_mb: u64) -> Option<u32> {
    let next = STEPS.iter().rev().map(|(_, mb)| *mb).chain([LEAST]);
    let next = next.min_by_key(|mb| (*mb >= had_mb, u32::MAX - mb))?;
    let next = next.min(most(computer_mb));
    (next < had_mb).then_some(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1024;

    #[test]
    fn memory_goes_by_the_mods_and_leaves_some_for_the_rest() {
        assert_eq!(enough(0, None, 32 * GB), 3072);
        assert_eq!(enough(398, None, 32 * GB), 10240);
        assert_eq!(enough(398, None, 16 * GB), 8192);
        // 7.8 GB, as Windows shows a computer with 8.
        assert_eq!(enough(398, None, 7987), 4096);
        assert_eq!(enough(40, Some(6656), 32 * GB), 6656);
        assert_eq!(enough(40, Some(16384), 32 * GB), 12288);
        assert_eq!(enough(5, None, 2 * GB), 2048);
    }

    #[test]
    fn who_ran_out_gets_the_next_step_while_there_is_one() {
        assert_eq!(more(6144, 32 * GB), Some(8192));
        assert_eq!(more(10240, 32 * GB), Some(12288));
        assert_eq!(more(12288, 64 * GB), None);
        assert_eq!(more(8192, 16 * GB), None);
        assert_eq!(more(6144, 16 * GB), Some(8192));
    }

    #[test]
    fn who_does_not_have_as_much_gets_the_step_before() {
        assert_eq!(less(8192, 32 * GB), Some(6144));
        assert_eq!(less(9000, 32 * GB), Some(8192));
        assert_eq!(less(8192, 8 * GB), Some(4096));
        assert_eq!(less(3072, 4 * GB), Some(2048));
        assert_eq!(less(2048, 4 * GB), None);
    }
}
