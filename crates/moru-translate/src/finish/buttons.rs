//! Buttons that say more than they have room for.

use std::collections::HashMap;

use moru_core::quality;
use moru_core::scene::Scene;

use super::Placed;
use super::sheet::Sheet;
use crate::context::is_button;

/// Those buttons, and what to say of each.
pub fn too_full(scenes: &[Scene], placed: &[Placed], sheet: &Sheet<'_>) -> HashMap<usize, String> {
    let locale = &sheet.pair.target;
    let mut found = HashMap::new();
    for Placed { scene, rows } in placed {
        let notes = &scenes[*scene].notes;
        for &(row, at) in rows {
            let source = sheet.rows[row].at.source;
            if !notes.get(at).is_some_and(|note| is_button(note)) || source.contains('\n') {
                continue;
            }
            let Some(text) = sheet.rows[row].delivered() else {
                continue;
            };
            let (takes, room) = (
                quality::letters(locale, text),
                quality::room(locale, source),
            );
            if takes > room {
                let said =
                    format!("Maybe too long for its button: {takes} letters, room for {room}");
                found.insert(row, said);
            }
        }
    }
    found
}
