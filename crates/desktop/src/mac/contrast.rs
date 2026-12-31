//! The wheel's colours: its own, or the system's when "Increase contrast" is on.

use objc2::rc::autoreleasepool;
use objc2::{class, msg_send};
use whirl_app::look::{Rgba, rgb};
use whirl_render::Colours;

use super::sys::Id;

/// A colour of the system as the appearance now has it, in sRGB.
fn solid(colour: Id) -> Rgba {
    // SAFETY: a named colour of AppKit, turned into sRGB, which has these three parts; nil
    // answers 0.
    let [r, g, b] = unsafe {
        let space: Id = msg_send![class!(NSColorSpace), sRGBColorSpace];
        let colour: Id = msg_send![colour, colorUsingColorSpace: space];
        if colour.is_null() {
            [0.0f64; 3]
        } else {
            [
                msg_send![colour, redComponent],
                msg_send![colour, greenComponent],
                msg_send![colour, blueComponent],
            ]
        }
    };
    let byte = |part: f64| (part.clamp(0.0, 1.0) * 255.0).round() as u32;
    rgb(byte(r) << 16 | byte(g) << 8 | byte(b))
}

/// Read at each draw, so that a change of the setting shows with the next one.
pub fn colours() -> Colours {
    autoreleasepool(|_| {
        // SAFETY: reads a setting and named colours.
        unsafe {
            let workspace: Id = msg_send![class!(NSWorkspace), sharedWorkspace];
            let more: bool = msg_send![workspace, accessibilityDisplayShouldIncreaseContrast];
            if !more {
                return Colours::slate();
            }
            let colour = class!(NSColor);
            Colours::contrasting(
                solid(msg_send![colour, windowBackgroundColor]),
                solid(msg_send![colour, textColor]),
                solid(msg_send![colour, systemGrayColor]),
                solid(msg_send![colour, selectedContentBackgroundColor]),
                solid(msg_send![colour, alternateSelectedControlTextColor]),
            )
        }
    })
}
