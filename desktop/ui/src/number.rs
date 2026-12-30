//! Large numbers, written as people read them.

/// 「18,420」
pub fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (ix, digit) in digits.chars().enumerate() {
        if ix > 0 && (digits.len() - ix).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}

/// How many times something was downloaded, in a few letters: 「3.8억」, 「1,176만」 or 「11.8M」.
pub fn shortened(number: u64, korean: bool) -> String {
    // One figure behind the point while there are no more than three before it.
    let share = |of: u64| {
        let share = number as f64 / of as f64;
        match share < 999.95 {
            true => {
                let share = format!("{share:.1}");
                share.trim_end_matches(".0").to_owned()
            }
            false => grouped(share.round() as u64),
        }
    };
    // What would be rounded up to 「10,000만」 or 「1,000K」 has the next word already.
    match (korean, number) {
        (true, 99_995_000..) => format!("{}억", share(100_000_000)),
        (true, 10_000..) => format!("{}만", share(10_000)),
        (false, 999_950..) => format!("{}M", share(1_000_000)),
        (false, 10_000..) => format!("{}K", share(1_000)),
        _ => grouped(number),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn figures_stand_in_threes() {
        let written = [0, 999, 1_000, 18_420, 6_414_200].map(grouped);
        assert_eq!(written, ["0", "999", "1,000", "18,420", "6,414,200"]);
    }

    #[test]
    fn many_are_said_in_a_few_letters() {
        let korean = [9_999, 10_000, 183_000, 7_707_561, 20_474_404];
        let korean = korean.map(|number| shortened(number, true));
        assert_eq!(korean, ["9,999", "1만", "18.3만", "770.8만", "2,047만"]);
        let hundreds = [99_994_999, 99_999_999, 100_000_000, 380_000_000];
        let hundreds = hundreds.map(|number| shortened(number, true));
        assert_eq!(hundreds, ["9,999만", "1억", "1억", "3.8억"]);
        assert_eq!(shortened(1_200_000_000, true), "12억");
        let english = [9_999, 183_240, 7_707_561, 20_474_404, 380_000_000];
        let english = english.map(|number| shortened(number, false));
        assert_eq!(english, ["9,999", "183.2K", "7.7M", "20.5M", "380M"]);
        // Rounding doesn't go past a word.
        assert_eq!(shortened(9_999_999, true), "1,000만");
        assert_eq!(shortened(999_999, false), "1M");
    }
}
