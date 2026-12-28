//! Money, time and counts the way a person says them.

use std::time::{Duration, SystemTime};

use moru_frame::Language;

use crate::data::Span;

/// Providers bill in US dollars. A person reads their own currency first, which is only ever an estimate: the rate is the
/// one of December 2026, and the dollars beside it are exact.
const WON: f64 = 1340.;
/// The bill comes later, at the rate of that day and with the tax on it.
const MARGIN: f64 = 1.2;

/// 14,431
pub fn count(number: usize) -> String {
    let digits = number.to_string();
    let mut words = String::with_capacity(digits.len() + digits.len() / 3);
    for (ix, digit) in digits.char_indices() {
        if ix > 0 && (digits.len() - ix).is_multiple_of(3) {
            words.push(',');
        }
        words.push(digit);
    }
    words
}

fn decimal(value: f64, digits: usize) -> String {
    // 0.015 is a hair less than that in binary, and goes up all the same.
    let words = format!("{:.digits$}", value * (1. + 1e-12));
    match words.split_once('.') {
        Some((whole, rest)) => format!("{}.{rest}", count(whole.parse().unwrap_or(0))),
        None => count(words.parse().unwrap_or(0)),
    }
}

/// US dollars to the cent, or as far as a smaller amount goes.
pub fn dollars(value: f64) -> String {
    let digits = match value > 0. && value < 0.01 {
        true => (1. - value.log10().floor()).min(6.) as usize,
        false => 2,
    };
    format!("${}", decimal(value, digits))
}

/// Two amounts as one: `$0.24–0.31`.
pub fn exact(Span(low, high): Span) -> String {
    let (low, high) = (dollars(low), dollars(high));
    match low == high {
        true => high,
        false => format!("{low}–{}", &high[1..]),
    }
}

/// About how much that is in the reader's own currency.
pub fn about(Span(low, high): Span, language: Language) -> String {
    let (rate, coin, to) = match language {
        Language::Korean => (WON, 1., "~"),
        Language::English => (1., 0.01, "–"),
    };
    let coins = |words: String| match language {
        Language::Korean => format!("{words}원"),
        Language::English => format!("${words}"),
    };
    // Two figures say enough, and nothing is said of less than the smallest coin.
    let figure = |value: f64| {
        let step = f64::max(coin, 10f64.powf(value.log10().floor() - 1.));
        let digits = if coin < 1. && value < 10. { 2 } else { 0 };
        decimal((value / step).round() * step, digits)
    };
    if high <= 0. {
        return coins("0".into());
    }
    if high * rate < coin {
        let least = coins(coin.to_string());
        return match language {
            Language::Korean => format!("{least} 미만"),
            Language::English => format!("under {least}"),
        };
    }
    let (from, until) = (figure(f64::max(low * rate, coin)), figure(high * rate));
    let words = coins(match from == until {
        true => until,
        false => format!("{from}{to}{until}"),
    });
    roughly(&words, language)
}

/// How much of the reader's own currency has to be there for a dollar.
fn for_a_dollar(language: Language) -> f64 {
    match language {
        Language::Korean => WON * MARGIN,
        Language::English => 1.,
    }
}

/// The limit somebody sets in the currency he reads, in dollars. [`at_most`] says it as he did.
pub fn limit(typed: u32, language: Language) -> f64 {
    f64::from(typed) / for_a_dollar(language)
}

/// And as it was typed.
pub fn typed(limit: f64, language: Language) -> u32 {
    (limit * for_a_dollar(language)).round() as u32
}

/// The most it can come to, in the reader's own currency: rather more than less.
pub fn at_most(usd: f64, language: Language) -> String {
    let (value, coin) = match language {
        Language::Korean => (usd * WON * MARGIN, 10.),
        Language::English => (usd, 0.01),
    };
    let step = f64::max(coin, 10f64.powf(value.max(coin).log10().floor() - 1.));
    // What is a hair more than a whole step in binary isn't one more.
    let value = (value / step - 1e-9).ceil().max(1.) * step;
    match language {
        Language::Korean => format!("{}원", decimal(value, 0)),
        Language::English => format!("${}", decimal(value, if value < 10. { 2 } else { 0 })),
    }
}

fn roughly(words: &str, language: Language) -> String {
    match language {
        Language::Korean => format!("약 {words}"),
        Language::English => format!("About {words}"),
    }
}

/// How long something takes: whole minutes, five at a time from half an hour, then half hours.
pub fn duration(Span(low, high): Span, language: Language) -> String {
    let whole = |value: f64| {
        let step = match value {
            value if value < 30. => 1.,
            value if value < 120. => 5.,
            _ => 30.,
        };
        f64::max(1., (value / step).round() * step) as usize
    };
    let (low, high) = (whole(low), whole(high));
    let (hour, minute, to) = match language {
        Language::Korean => ("시간", "분", "~"),
        Language::English => (" hr", " min", "–"),
    };
    let single = |value: usize| match (value / 60, value % 60) {
        (0, minutes) => format!("{minutes}{minute}"),
        (hours, 0) => format!("{hours}{hour}"),
        (hours, minutes) => format!("{hours}{hour} {minutes}{minute}"),
    };
    // Two of one unit name it once.
    let words = if low == high {
        single(high)
    } else if high < 60 {
        format!("{low}{to}{high}{minute}")
    } else if low.is_multiple_of(60) && high.is_multiple_of(60) {
        format!("{}{to}{}{hour}", low / 60, high / 60)
    } else {
        format!("{}{to}{}", single(low), single(high))
    };
    roughly(&words, language)
}

/// How long it has taken so far, as exactly as anybody wants to know it: `50초`, `1분 40초`, `12분`.
pub fn took(time: Duration, language: Language) -> String {
    let seconds = time.as_secs();
    let (minutes, rest) = (seconds / 60, seconds % 60 / 10 * 10);
    let (minute, second) = match language {
        Language::Korean => ("분", "초"),
        Language::English => (" min", " sec"),
    };
    match (minutes, rest) {
        (0, rest) => format!("{rest}{second}"),
        (minutes @ 1..10, rest @ 1..) => format!("{minutes}{minute} {rest}{second}"),
        (minutes, _) => format!("{minutes}{minute}"),
    }
}

/// How long ago that was.
pub fn ago(then: SystemTime, now: SystemTime, language: Language) -> String {
    let minutes = now
        .duration_since(then)
        .unwrap_or(Duration::ZERO)
        .as_secs_f64()
        / 60.;
    let (minutes, hours) = (minutes.round() as u64, (minutes / 60.).round() as u64);
    match (language, minutes, hours) {
        (Language::Korean, 0, _) => "방금".into(),
        (Language::English, 0, _) => "just now".into(),
        (Language::Korean, 1..60, _) => format!("{minutes}분 전"),
        (Language::English, 1..60, _) => format!("{minutes}m ago"),
        (Language::Korean, _, 0..24) => format!("{hours}시간 전"),
        (Language::English, _, 0..24) => format!("{hours}h ago"),
        (Language::Korean, ..) => format!("{}일 전", (hours as f64 / 24.).round()),
        (Language::English, ..) => format!("{}d ago", (hours as f64 / 24.).round()),
    }
}

/// `1.8MB`, as many bytes as a file has or a disk has room for.
pub fn bytes(number: u64, language: Language) -> String {
    let (unit, of) = match number {
        0..1_000 => ("B", 1.),
        1_000..1_000_000 => ("kB", 1e3),
        1_000_000..1_000_000_000 => ("MB", 1e6),
        _ => ("GB", 1e9),
    };
    let value = (number as f64 / of * 10.).round() / 10.;
    let value = match value.fract() == 0. {
        true => count(value as usize),
        false => decimal(value, 1),
    };
    match language {
        Language::Korean => format!("{value}{unit}"),
        Language::English => format!("{value} {unit}"),
    }
}

/// How long it has been running, as a clock says it: `1:05`.
pub fn clock(since: SystemTime, now: SystemTime) -> String {
    let seconds = now
        .duration_since(since)
        .unwrap_or(Duration::ZERO)
        .as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    match hours {
        0 => format!("{minutes}:{seconds:02}"),
        _ => format!("{hours}:{minutes:02}:{seconds:02}"),
    }
}

/// About how much was paid by now, in the reader's own currency. That was counted, so three figures of it are said in won.
pub fn paid(usd: f64, language: Language) -> String {
    let won = usd * WON;
    if language == Language::English || won < 100. {
        return about(Span(usd, usd), language);
    }
    let step = 10f64.powf(won.log10().floor() - 2.);
    let won = decimal((won / step).round() * step, 0);
    roughly(&format!("{won}원"), language)
}

/// So many minutes, which are counted down: `18분`, `2시간 10분`.
pub fn whole_time(minutes: u32, language: Language) -> String {
    let (hour, minute) = match language {
        Language::Korean => ("시간", "분"),
        Language::English => (" hr", " min"),
    };
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes}{minute}"),
        (hours, 0) => format!("{hours}{hour}"),
        (hours, minutes) => format!("{hours}{hour} {minutes}{minute}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Language::{English, Korean};

    #[test]
    fn money_is_said_in_two_figures() {
        for (low, high, korean, english, dollars) in [
            (0.09, 0.12, "약 120~160원", "About $0.09–0.12", "$0.09–0.12"),
            (
                0.82,
                1.05,
                "약 1,100~1,400원",
                "About $0.82–1.10",
                "$0.82–1.05",
            ),
            (0.005, 0.008, "약 7~11원", "under $0.01", "$0.0050–0.0080"),
            (0.015, 0.02, "약 20~27원", "About $0.02", "$0.02"),
            (0.1, 0.1, "약 130원", "About $0.10", "$0.10"),
            (0., 0., "0원", "$0", "$0.00"),
            (
                0.0001,
                0.0002,
                "1원 미만",
                "under $0.01",
                "$0.00010–0.00020",
            ),
            (0.001, 0.01, "약 1~13원", "About $0.01", "$0.0010–0.01"),
            (
                12.4,
                15.9,
                "약 17,000~21,000원",
                "About $12–16",
                "$12.40–15.90",
            ),
        ] {
            let span = Span(low, high);
            assert_eq!(about(span, Korean), korean);
            assert_eq!(about(span, English), english);
            assert_eq!(exact(span), dollars);
        }
        assert_eq!(super::dollars(1234.5), "$1,234.50");
        assert_eq!(super::dollars(0.0099), "$0.0099");
    }

    #[test]
    fn the_most_is_never_less_than_the_bill() {
        for (usd, korean, english) in [
            (0.0009, "10원", "$0.01"),
            (0.31, "500원", "$0.31"),
            (0.9, "1,500원", "$0.90"),
            (2., "3,300원", "$2.00"),
            (12.4, "20,000원", "$13"),
            // 5,000 won and 10,000 won, as a job keeps to them: in whole cents, and never more.
            (3.1, "5,000원", "$3.10"),
            (6.21, "10,000원", "$6.30"),
        ] {
            assert_eq!(at_most(usd, Korean), korean);
            assert_eq!(at_most(usd, English), english);
        }
    }

    #[test]
    fn a_limit_comes_back_as_it_was_typed() {
        for language in [Korean, English] {
            for number in [1, 7, 999, 1_000, 12_345, 1_608_000] {
                assert_eq!(typed(limit(number, language), language), number);
            }
        }
    }

    #[test]
    fn time_is_said_in_steps() {
        for (low, high, korean, english) in [
            (9., 14., "약 9~14분", "About 9–14 min"),
            (60., 90., "약 1시간~1시간 30분", "About 1 hr–1 hr 30 min"),
            (60., 180., "약 1~3시간", "About 1–3 hr"),
            (180., 180., "약 3시간", "About 3 hr"),
            (35., 130., "약 35분~2시간", "About 35 min–2 hr"),
            (0.4, 0.6, "약 1분", "About 1 min"),
            (61., 61., "약 1시간", "About 1 hr"),
            (95., 95., "약 1시간 35분", "About 1 hr 35 min"),
        ] {
            assert_eq!(duration(Span(low, high), Korean), korean);
            assert_eq!(duration(Span(low, high), English), english);
        }
    }

    #[test]
    fn what_takes_long_is_counted_in_tens_of_seconds() {
        for (seconds, korean, english) in [
            (37, "30초", "30 sec"),
            (60, "1분", "1 min"),
            (109, "1분 40초", "1 min 40 sec"),
            (725, "12분", "12 min"),
        ] {
            let time = Duration::from_secs(seconds);
            assert_eq!(took(time, Korean), korean);
            assert_eq!(took(time, English), english);
        }
    }

    #[test]
    fn a_file_is_as_large_as_a_person_says() {
        assert_eq!(bytes(512, Korean), "512B");
        assert_eq!(bytes(58_500, Korean), "58.5kB");
        assert_eq!(bytes(2_000_000, English), "2 MB");
        assert_eq!(bytes(1_140_000_000, English), "1.1 GB");
    }

    #[test]
    fn what_was_paid_is_said_in_three_figures_of_won() {
        for (usd, korean, english) in [
            (18.36, "약 24,600원", "About $18"),
            (1.194, "약 1,600원", "About $1.20"),
            (0.03, "약 40원", "About $0.03"),
            (0., "0원", "$0"),
        ] {
            assert_eq!(paid(usd, Korean), korean);
            assert_eq!(paid(usd, English), english);
        }
    }

    #[test]
    fn minutes_are_counted_down_as_they_are() {
        for (minutes, korean, english) in [
            (18, "18분", "18 min"),
            (120, "2시간", "2 hr"),
            (130, "2시간 10분", "2 hr 10 min"),
        ] {
            assert_eq!(whole_time(minutes, Korean), korean);
            assert_eq!(whole_time(minutes, English), english);
        }
    }

    #[test]
    fn long_ago_is_said_in_days() {
        let now = SystemTime::now();
        let before = |minutes: u64| ago(now - Duration::from_secs(minutes * 60), now, Korean);
        assert_eq!(before(0), "방금");
        assert_eq!(before(4), "4분 전");
        assert_eq!(before(90), "2시간 전");
        assert_eq!(before(3 * 24 * 60), "3일 전");
        assert_eq!(clock(now - Duration::from_secs(65), now), "1:05");
    }
}
