//! The choices of Rotate and Flip, the same for every kind of file that has them.

use crate::Offer;

/// "Left 180°" and "Right 180°" give the same result; both are offered.
pub(crate) fn rotate() -> Offer {
    Offer::tool("rotate", "Rotate", "RefreshCw").options(&[
        ("l90", "Left 90°", "RotateCcw"),
        ("r90", "Right 90°", "RotateCw"),
        ("l180", "Left 180°", "IterationCcw"),
        ("r180", "Right 180°", "IterationCw"),
    ])
}

/// Horizontal swaps left and right.
pub(crate) fn flip() -> Offer {
    Offer::tool("flip", "Flip", "FlipHorizontal2").options(&[
        ("h", "Horizontal", "FlipHorizontal2"),
        ("v", "Vertical", "FlipVertical2"),
    ])
}
