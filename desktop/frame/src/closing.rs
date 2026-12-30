//! A game that somebody wants closed. It saves first, for as long as it needs, and nobody but the person ends it before that.

/// How far that is, as long as the game is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closing {
    /// It was asked, and may be saving.
    Asked,
    /// It is still there after a while: it saves for long, or doesn't answer.
    Stays,
}
