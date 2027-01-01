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
pub(super) const LINUX_H264: Encoders = &[
    ("h264", "libopenh264"),
    ("vp9", "libvpx-vp9"),
    ("mpeg4", "mpeg4"),
];

/// What a person is told where H.264 is one download away.
pub(super) const GET_H264: &str = "Download H.264 on the Add-ons page";

/// Whether H.264 could be made here but Cisco's library has not been downloaded.
pub(super) fn can_get_h264() -> bool {
    whirl_core::addons::h264_possible() && crate::addon::openh264().is_none()
}

/// The encoders of this system.
pub(super) fn here() -> Encoders {
    if cfg!(windows) {
        WINDOWS
    } else if cfg!(target_os = "macos") {
        MAC
    } else if crate::addon::openh264().is_some() {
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
