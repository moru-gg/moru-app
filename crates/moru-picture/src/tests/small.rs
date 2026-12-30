//! Words nobody could read stay as they were.

use super::picture::*;
use super::{fonts, plain, set};
use crate::{Canvas, Face, Image, Outcome, redraw};

fn is_set(outcome: Outcome) -> bool {
    matches!(outcome, Outcome::Set { .. })
}

/// In pictures that get higher pixel by pixel: a syllable takes nine of them
/// and an empty one above and below. One less, and the old word stays.
#[test]
fn a_word_is_set_from_the_height_on_it_can_be_read_at() {
    for (face, coarse) in [(Face::Pixel, true), (Face::Sans, false)] {
        for high in 9..18 {
            let plate = Image::flat(60, high, BLUE);
            let one = words("HOTEL", 15.0, ((high - 7) / 2) as f32, 1.0, WHITE);
            let image = plate.clone().with(&[&one]);
            let mut read = reading(&image, &[&one]);
            read.pieces[0].face = face;
            let canvas = Canvas {
                coarse,
                ..plain(&image)
            };
            // The rows new letters are in.
            let rows = |text| {
                let (out, outcomes) = redraw(&canvas, &read, &[Some(text)], &mut fonts());
                if outcomes[0] == Outcome::Small {
                    assert!(out == image, "{face:?} {high}");
                    return None;
                }
                assert!(is_set(outcomes[0]), "{face:?} {high}: {outcomes:?}");
                let rows = out.unlike(&plate).map(|(_, y)| y);
                let ends = rows.fold((u32::MAX, 0), |(low, high), y| (low.min(y), high.max(y)));
                Some(ends.1 + 1 - ends.0)
            };
            let syllables = rows("나무");
            assert_eq!(syllables.is_some(), high >= 11, "{face:?} {high}");
            assert!(syllables.is_none_or(|rows| rows >= 9), "{syllables:?}");
            // Capitals of as many pixels as before can be read.
            assert!(rows("MOON").is_some(), "{face:?} {high}");
        }
    }
}

/// A wide picture of large squares was a small one, and is shown as small
/// again. Whoever wants to read a map goes up to it.
#[test]
fn letters_of_large_squares_are_as_high_as_they_are_shown() {
    let one = words("HOTEL", 40.0, 30.0, 4.0, WHITE);
    let nearest = |colour| colour;
    for (width, on_a_map, is_read) in [(1344, false, false), (420, false, true), (1344, true, true)]
    {
        let image = Image::textured(width, 90).with(&[&one]);
        let mut read = reading(&image, &[&one]);
        read.pieces[0].face = Face::Pixel;
        let canvas = Canvas {
            coarse: true,
            nearest: if on_a_map { Some(&nearest) } else { None },
            ..plain(&image)
        };
        let (out, outcomes) = redraw(&canvas, &read, &[Some("나무")], &mut fonts());
        assert_eq!(is_set(outcomes[0]), is_read, "{width}: {outcomes:?}");
        assert_eq!(out != image, is_read);
    }
}

/// Half a list in another language looks broken, so all of it stays when one
/// line would be too small. The heading and what stands beside it are set.
#[test]
fn a_list_too_small_to_be_read_stays_and_nothing_else() {
    let all = [
        words("HOTEL", 12.0, 5.0, 3.0, WHITE),
        words("THE MOON", 12.0, 35.0, 2.0, WHITE),
        words("HOTEL", 12.0, 54.0, 2.0, WHITE),
        words("LINE", 112.0, 44.0, 2.0, WHITE),
    ];
    let all: Vec<&Lettering> = all.iter().collect();
    let image = Image::textured(170, 75).with(&all);
    let read = reading(&image, &all);
    let (_, short) = set(&image, &read, &["나무"; 4]);
    assert!(short.iter().all(|outcome| is_set(*outcome)), "{short:?}");
    let long = "나무 다리 마을 나무 다리 마을 나무 다리";
    let (out, outcomes) = set(&image, &read, &["나무", "나무", long, "나무"]);
    assert_eq!(
        outcomes,
        [short[0], Outcome::Small, Outcome::Small, short[3]]
    );
    // Where the list ends to the right.
    let list = all[1].bounds()[2] as u32;
    assert!(!out.unlike(&image).any(|(x, y)| x <= list && y > 32));
}
