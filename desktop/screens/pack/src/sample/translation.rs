//! What becomes of a pack's translation when somebody presses something.

use gpui::SharedString;
use moru_frame::Going;

use super::settings::change_settings;
use crate::data::{Act, ByName, Gift, Pack};

pub(super) fn change_translation(pack: &mut Pack, act: Act) -> Option<SharedString> {
    match act {
        Act::FindByName => {
            pack.by_name = Some(ByName::Asking);
            None
        }
        Act::Apply => {
            if let Some(Gift::Offered(given) | Gift::Failed { given, .. }) = &pack.gift {
                pack.gift = Some(Gift::In {
                    given: given.clone(),
                    is_new: true,
                    lines: Some(31_204),
                    before: Some(12),
                    after: Some(96),
                });
            }
            None
        }
        Act::TakeOut => {
            if let Some(Gift::In { given, .. }) = &pack.gift {
                pack.gift = Some(Gift::Offered(given.clone()));
            }
            None
        }
        Act::PauseTranslating => {
            if let Some(under_way) = &mut pack.translating {
                under_way.now = Going::Paused;
            }
            None
        }
        Act::GoOnTranslating => {
            if let Some(under_way) = &mut pack.translating {
                under_way.now = Going::Running;
            }
            None
        }
        Act::SignInAgain | Act::GoOnWith(_) => {
            if let Some(under_way) = &mut pack.translating {
                under_way.now = Going::Running;
            }
            None
        }
        Act::ShowResult => None,
        Act::PutIntoWorlds => {
            pack.has_new_worlds = false;
            None
        }
        Act::Choose(id) => {
            pack.chosen = Some(id);
            change_translation(pack, Act::Apply)
        }
        Act::SideBySide(on) => {
            pack.side_by_side = Some(on);
            None
        }
        other => change_settings(pack, other),
    }
}
