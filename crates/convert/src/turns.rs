//! The choices of Rotate and Flip, the same for every kind of file that has them.

use crate::Offer;

/// "Left 180°" and "Right 180°" give the same result; both are offered.
pub(crate) fn rotate() -> Offer {
    Offer::tool("rotate", "Rotate", "lib:rotate-screen").options(&[
        ("l90", "Left 90°", "lib:rotate-ccw"),
        ("r90", "Right 90°", "lib:rotate-cw"),
        ("l180", "Left 180°", "lib:iteration-ccw"),
        ("r180", "Right 180°", "lib:iteration-cw"),
    ])
}

/// Horizontal swaps left and right.
pub(crate) fn flip() -> Offer {
    Offer::tool("flip", "Flip", "lib:flip-horizontal").options(&[
        ("h", "Horizontal", "lib:flip-horizontal"),
        ("v", "Vertical", "lib:flip-vertical"),
    ])
}
