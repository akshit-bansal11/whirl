//! Which video encoders this system has. Every offer and every choice of an encoder asks here.

/// Codec and the name `whirl-media` has for its encoder.
pub(super) type Encoders = &'static [(&'static str, &'static str)];

pub(super) const WINDOWS: Encoders = &[
    ("h264", "h264_mf"),
    ("hevc", "hevc_mf"),
    ("av1", "av1_mf"),
    ("vp9", "libvpx-vp9"),
    ("mpeg4", "mpeg4"),
];
/// VideoToolbox. There is no AV1 encoder.
pub(super) const MAC: Encoders = &[
    ("h264", "h264_videotoolbox"),
    ("hevc", "hevc_videotoolbox"),
    ("vp9", "libvpx-vp9"),
    ("mpeg4", "mpeg4"),
];
pub(super) const LINUX: Encoders = &[("vp9", "libvpx-vp9"), ("mpeg4", "mpeg4")];
/// With Cisco's OpenH264 library.
const LINUX_H264: Encoders = &[
    ("h264", "libopenh264"),
    ("vp9", "libvpx-vp9"),
    ("mpeg4", "mpeg4"),
];

/// Becomes true when Cisco's OpenH264 library is present and glibc is 2.34 or newer. Neither is
/// looked for yet, so Linux makes no H.264.
fn openh264() -> bool {
    false
}

/// The encoders of this system.
pub(super) fn here() -> Encoders {
    if cfg!(windows) {
        WINDOWS
    } else if cfg!(target_os = "macos") {
        MAC
    } else if openh264() {
        LINUX_H264
    } else {
        LINUX
    }
}

pub(super) fn name_of(encoders: Encoders, codec: &str) -> Option<&'static str> {
    encoders
        .iter()
        .find_map(|&(c, name)| (c == codec).then_some(name))
}
