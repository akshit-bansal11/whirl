//! The add-ons: optional tools the person can download. The one list of them, with every address
//! and checksum, and what of each is in the folder. The download itself is in the converter.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Whether the Add-ons page can be reached.
pub const PAGE: bool = true;

/// The only hosts anything is downloaded from, also after a redirect. The two after github.com
/// are where GitHub keeps the files of its releases, the fourth the files of a repository.
pub const HOSTS: &[&str] = &[
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
    "raw.githubusercontent.com",
    // Where Cisco has its OpenH264 library.
    "ciscobinary.openh264.org",
];

const PHOTO: AddOn = AddOn {
    id: "upscale-photo",
    group: Group::Upscaling,
    name: "Photo and drawings",
    help: "Two models: Photo and Drawings.",
    credit: "Real-ESRGAN, BSD-3, (c) 2021 Xintao Wang.",
    needs: Some("realesrgan"),
    files: &[Download {
        source: Source::Pinned {
            url: "https://github.com/xinntao/Real-ESRGAN/releases/download/v0.2.5.0/realesrgan-ncnn-vulkan-20220424-windows.zip",
            size: 45_474_481,
            sha256: sha256("abc02804e17982a3be33675e4d471e91ea374e65b70167abc09e31acb412802d"),
        },
        keep: Keep::Unzip(&[
            Member {
                path: "models/realesrgan-x4plus.bin",
                name: "realesrgan-x4plus.bin",
                size: 33_424_520,
                sha256: sha256("713ee713b0353afaa27976f0563a64a5043bd70b9bd8936c2e26e25ebcdbcddf"),
            },
            Member {
                path: "models/realesrgan-x4plus.param",
                name: "realesrgan-x4plus.param",
                size: 116_029,
                sha256: sha256("35330ececcea33b6c397a72548e788d5d53becee4734c50b7fada36e89f10a86"),
            },
            Member {
                path: "models/realesrgan-x4plus-anime.bin",
                name: "realesrgan-x4plus-anime.bin",
                size: 8_943_500,
                sha256: sha256("fe01c269cfd10cdef8e018ab66ebe750cf79c7af4d1f9c16c737e1295229bacc"),
            },
            Member {
                path: "models/realesrgan-x4plus-anime.param",
                name: "realesrgan-x4plus-anime.param",
                size: 30_290,
                sha256: sha256("2b8fb6e0ae4d2d85704ca08c119a2f5ea40add4f2ecd512eb7f4cd44b6127ed4"),
            },
        ]),
    }],
};

const FAST: AddOn = AddOn {
    id: "upscale-fast",
    group: Group::Upscaling,
    name: "Fast",
    help: "Small and quick.",
    credit: "Real-ESRGAN, BSD-3, (c) Xintao Wang.",
    needs: Some("realesrgan"),
    files: &[
        Download {
            source: Source::Pinned {
                url: "https://raw.githubusercontent.com/upscayl/custom-models/4b6d2cfa59c7442af115dfc6e50fd8d7d40b96ef/models/RealESRGAN_General_x4_v3.bin",
                size: 2_435_272,
                sha256: sha256("85ee266b632a765a725425ba6a5620c088c8aa2939a03063b2d83b3462724cc1"),
            },
            keep: Keep::File("RealESRGAN_General_x4_v3.bin"),
        },
        Download {
            source: Source::Pinned {
                url: "https://raw.githubusercontent.com/upscayl/custom-models/4b6d2cfa59c7442af115dfc6e50fd8d7d40b96ef/models/RealESRGAN_General_x4_v3.param",
                size: 5_019,
                sha256: sha256("22174924330297357434ad21ed0af7f4b820008d2a502b492754d130d4142714"),
            },
            keep: Keep::File("RealESRGAN_General_x4_v3.param"),
        },
    ],
};

const HIFI: AddOn = AddOn {
    id: "upscale-hifi",
    group: Group::Upscaling,
    name: "High Fidelity",
    help: "Keeps close to the original.",
    credit: "4xHFA2k by Philip Hofmann (Phhofm), CC BY 4.0, converted to ncnn.",
    needs: Some("realesrgan"),
    files: &[
        Download {
            source: Source::Pinned {
                url: "https://raw.githubusercontent.com/upscayl/custom-models/4b6d2cfa59c7442af115dfc6e50fd8d7d40b96ef/models/4xHFA2k.bin",
                size: 33_424_520,
                sha256: sha256("8a135402b4f39286121b76abb47601a6b7b7e8d4f3e999a5aaa45ed277824fb4"),
            },
            keep: Keep::File("4xHFA2k.bin"),
        },
        Download {
            source: Source::Pinned {
                url: "https://raw.githubusercontent.com/upscayl/custom-models/4b6d2cfa59c7442af115dfc6e50fd8d7d40b96ef/models/4xHFA2k.param",
                size: 108_039,
                sha256: sha256("4576ed5c2fc5fa250d3c3d585ef02248f26abdfc1867088078f501fe71e5d61e"),
            },
            keep: Keep::File("4xHFA2k.param"),
        },
    ],
};

/// Every add-on Whirl offers. A file name that a later version takes out must be added to
/// `sweep` and to the uninstaller: an old program or library left in the folder stops the use of
/// every add-on.
pub const ADDONS: &[AddOn] = &[
    AddOn {
        id: "realesrgan",
        group: Group::Shared,
        name: "Upscaling engine",
        help: "Runs the upscaling models.",
        credit: "Real-ESRGAN-ncnn-vulkan, MIT, (c) 2021 Xintao Wang, (c) 2019 nihui.",
        needs: None,
        files: &[Download {
            source: Source::Pinned {
                url: "https://github.com/xinntao/Real-ESRGAN-ncnn-vulkan/releases/download/v0.2.0/realesrgan-ncnn-vulkan-v0.2.0-windows.zip",
                size: 2_159_606,
                sha256: sha256("1bbbdb12d470af80b035c773682e144c6c2f6ece9210832a289af0a48ce3fa9a"),
            },
            keep: Keep::Unzip(&[
                Member {
                    path: "realesrgan-ncnn-vulkan-v0.2.0-windows/realesrgan-ncnn-vulkan.exe",
                    name: "realesrgan-ncnn-vulkan.exe",
                    size: 6_161_408,
                    sha256: sha256(
                        "07e49f7cbb4ede01ae4dd4c399d3a7e5846e3d2085c3128eff881e55cb7b1a0c",
                    ),
                },
                Member {
                    path: "realesrgan-ncnn-vulkan-v0.2.0-windows/vcomp140.dll",
                    name: "vcomp140.dll",
                    size: 182_704,
                    sha256: sha256(
                        "8f72ef2e483465444b2059fc6744d6cb22cd8d8a27f6fa56befd2a42dcd0f78b",
                    ),
                },
            ]),
        }],
    },
    PHOTO,
    FAST,
    HIFI,
    AddOn {
        id: VIDEO,
        group: Group::Video,
        name: "Download tools",
        help: "yt-dlp, always its newest release, and QuickJS-NG. Needed to download from a link.",
        credit: "yt-dlp, GPL-3.0-or-later. QuickJS-NG, MIT, Fabrice Bellard, Charlie Gordon, Ben Noordhuis and Saúl Ibarra Corretgé.",
        needs: None,
        files: &[
            Download {
                source: Source::Latest {
                    releases: "https://github.com/yt-dlp/yt-dlp/releases",
                    asset: "yt-dlp.exe",
                    most: 80 << 20,
                    about: 23_700_000,
                },
                keep: Keep::File("yt-dlp.exe"),
            },
            Download {
                source: Source::Pinned {
                    url: "https://github.com/quickjs-ng/quickjs/releases/download/v0.19.0/qjs-windows-x86_64.exe",
                    size: 1_979_896,
                    sha256: sha256(
                        "b1315b129faab4fd7fa466946289f33446917476e86cbb5ad523124318e6628c",
                    ),
                },
                keep: Keep::File("qjs.exe"),
            },
        ],
    },
];

/// The id of the video download tools.
pub const VIDEO: &str = "video";

/// Cisco's OpenH264 library for this processor: where it is, then the size and sum of the packed
/// file and of the library in it.
#[cfg(not(target_arch = "aarch64"))]
const CISCO: (&str, u64, &str, u64, &str) = (
    "https://ciscobinary.openh264.org/libopenh264-2.6.0-linux64.8.so.bz2",
    634_264,
    "27ab53323c110b76214c1c72222f459d17febbcd1e252136cadc292b0308d75b",
    1_731_128,
    "2f0cde7c6a6abcf5cae76942894ea42897fa677bce4ed6c91a24dd1b041d5f04",
);
#[cfg(target_arch = "aarch64")]
const CISCO: (&str, u64, &str, u64, &str) = (
    "https://ciscobinary.openh264.org/libopenh264-2.6.0-linux-arm64.8.so.bz2",
    619_371,
    "a78aea7970150f46bcd3bb7994c9e6dd90bd7a9ea785920f5a73f6964e3fcda7",
    1_492_120,
    "12e7b33623667cdab0e575170c147b1b36eadb77d0d2aa7ceb5afd3e58902140",
);

/// The id of the H.264 add-on of Linux.
pub const OPENH264: &str = "openh264";

const H264: AddOn = AddOn {
    id: OPENH264,
    group: Group::Codec,
    name: "H.264 video",
    help: "Makes H.264 video. OpenH264 Video Codec provided by Cisco Systems, Inc.",
    credit: "BSD licence; H.264 patent licence of Cisco, for personal and unpaid use. Download switches it on, Remove off.",
    needs: None,
    files: &[Download {
        source: Source::Pinned {
            url: CISCO.0,
            size: CISCO.1,
            sha256: sha256(CISCO.2),
        },
        keep: Keep::Bunzip2 {
            name: "libopenh264.so.8",
            size: CISCO.3,
            sha256: sha256(CISCO.4),
        },
    }],
};

/// yt-dlp and QuickJS-NG as their makers build them for this processor of Linux.
#[cfg(not(target_arch = "aarch64"))]
const TOOLS: (&str, u64, u64, &str, &str) = (
    "yt-dlp_linux",
    41_400_000,
    2_813_896,
    "https://github.com/quickjs-ng/quickjs/releases/download/v0.19.0/qjs-linux-x86_64",
    "a3ccc5e977de30b9441a9100fa07479f2e307330d9df6cd62dec0ea7e14393cb",
);
#[cfg(target_arch = "aarch64")]
const TOOLS: (&str, u64, u64, &str, &str) = (
    "yt-dlp_linux_aarch64",
    40_900_000,
    2_795_320,
    "https://github.com/quickjs-ng/quickjs/releases/download/v0.19.0/qjs-linux-aarch64",
    "c2169b136a273bd2663285eced4f6a192ed2d1786bc29e3e24b723dbd4ddbf12",
);

const LINUX_VIDEO: AddOn = AddOn {
    id: VIDEO,
    group: Group::Video,
    name: "Download tools",
    help: "yt-dlp, always its newest release, and QuickJS-NG. Needed to download from a link.",
    credit: "yt-dlp, GPL-3.0-or-later. QuickJS-NG, MIT, Fabrice Bellard, Charlie Gordon, Ben Noordhuis and Saúl Ibarra Corretgé.",
    needs: None,
    files: &[
        Download {
            source: Source::Latest {
                releases: "https://github.com/yt-dlp/yt-dlp/releases",
                asset: TOOLS.0,
                most: 80 << 20,
                about: TOOLS.1,
            },
            keep: Keep::File("yt-dlp"),
        },
        Download {
            source: Source::Pinned {
                url: TOOLS.3,
                size: TOOLS.2,
                sha256: sha256(TOOLS.4),
            },
            keep: Keep::File("qjs"),
        },
    ],
};

/// The maker of the upscaling engine builds it for x86-64 only.
#[cfg(not(target_arch = "aarch64"))]
const LINUX_ENGINE: AddOn = AddOn {
    id: "realesrgan",
    group: Group::Shared,
    name: "Upscaling engine",
    help: "Runs the upscaling models. Needs libvulkan.so.1 and libgomp.so.1 of your system.",
    credit: "Real-ESRGAN-ncnn-vulkan, MIT, (c) 2021 Xintao Wang, (c) 2019 nihui.",
    needs: None,
    files: &[Download {
        source: Source::Pinned {
            url: "https://github.com/xinntao/Real-ESRGAN-ncnn-vulkan/releases/download/v0.2.0/realesrgan-ncnn-vulkan-v0.2.0-ubuntu.zip",
            size: 3_654_741,
            sha256: sha256("d0e8e1cf954f5cde11be4745dd912cc3774bef36f71c5b1cb8f74c4112b6e919"),
        },
        keep: Keep::Unzip(&[Member {
            path: "realesrgan-ncnn-vulkan-v0.2.0-ubuntu/realesrgan-ncnn-vulkan",
            name: "realesrgan-ncnn-vulkan",
            size: 11_399_776,
            sha256: sha256("22c2296a39b40cc43ac92615c827ab6d4b60b7142e8cee59f718e3f8e2cdbda9"),
        }]),
    }],
};

/// Why a processor of Linux has no upscaling.
pub const NO_ENGINE: &str =
    "The maker of the upscaling engine offers no program for this processor (ARM64).";

/// In the place of the models: a row that says why there are none.
#[cfg(target_arch = "aarch64")]
const NO_UPSCALING: AddOn = AddOn {
    id: "upscaling",
    group: Group::Upscaling,
    name: "Upscaling",
    help: NO_ENGINE,
    credit: "",
    needs: None,
    files: &[],
};

macro_rules! linux {
    ($($more:expr),*) => {{
        #[cfg(not(target_arch = "aarch64"))]
        const LIST: &[AddOn] = &[LINUX_ENGINE, PHOTO, FAST, HIFI, LINUX_VIDEO, $($more),*];
        #[cfg(target_arch = "aarch64")]
        const LIST: &[AddOn] = &[NO_UPSCALING, LINUX_VIDEO, $($more),*];
        LIST
    }};
}

/// What Linux offers. Cisco's licence asks that the library comes from Cisco to the person's own
/// computer, that it can be switched on and off (Download and Remove), and that its sentence is
/// shown where that is done. Its whole text is in the notices and beside `whirl-media`.
pub const LINUX: &[AddOn] = linux!(H264);

/// The same where Cisco's library cannot be used.
const LINUX_OLD: &[AddOn] = linux!();

/// yt-dlp is one file for both processors of a Mac, QuickJS-NG one for each.
#[cfg(not(target_arch = "aarch64"))]
const MAC_QJS: (u64, &str, &str) = (
    1_236_048,
    "https://github.com/quickjs-ng/quickjs/releases/download/v0.19.0/qjs-darwin-x86_64",
    "e1238931b00aa6957cd47d87708d01004c316be42e35bc973e54b519f75ea0a1",
);
#[cfg(target_arch = "aarch64")]
const MAC_QJS: (u64, &str, &str) = (
    1_414_128,
    "https://github.com/quickjs-ng/quickjs/releases/download/v0.19.0/qjs-darwin-arm64",
    "7d5cb645b74e3c3f69b5b3b1c0467851d8d6e597c6edff12f60492a5af09e662",
);

/// What macOS offers. H.264 needs no add-on there.
pub const MAC: &[AddOn] = &[
    AddOn {
        id: "realesrgan",
        group: Group::Shared,
        name: "Upscaling engine",
        help: "Runs the upscaling models.",
        credit: "Real-ESRGAN-ncnn-vulkan, MIT, (c) 2021 Xintao Wang, (c) 2019 nihui.",
        needs: None,
        files: &[Download {
            source: Source::Pinned {
                url: "https://github.com/xinntao/Real-ESRGAN-ncnn-vulkan/releases/download/v0.2.0/realesrgan-ncnn-vulkan-v0.2.0-macos.zip",
                size: 8_532_236,
                sha256: sha256("f1cc31f13398126ddec25a186b9e50c7ab3e4f2bc011d0222331b43ce2037d3b"),
            },
            keep: Keep::Unzip(&[Member {
                path: "realesrgan-ncnn-vulkan-v0.2.0-macos/realesrgan-ncnn-vulkan",
                name: "realesrgan-ncnn-vulkan",
                size: 26_787_080,
                sha256: sha256("c1c35d92079085de96b9d547fd7e4464bc8a2e9ccf28d7b8c712d72ade91b7cc"),
            }]),
        }],
    },
    PHOTO,
    FAST,
    HIFI,
    AddOn {
        id: VIDEO,
        group: Group::Video,
        name: "Download tools",
        help: "yt-dlp, always its newest release, and QuickJS-NG. Needed to download from a link.",
        credit: "yt-dlp, GPL-3.0-or-later. QuickJS-NG, MIT, Fabrice Bellard, Charlie Gordon, Ben Noordhuis and Saúl Ibarra Corretgé.",
        needs: None,
        files: &[
            Download {
                source: Source::Latest {
                    releases: "https://github.com/yt-dlp/yt-dlp/releases",
                    asset: "yt-dlp_macos",
                    most: 80 << 20,
                    about: 37_900_000,
                },
                keep: Keep::File("yt-dlp"),
            },
            Download {
                source: Source::Pinned {
                    url: MAC_QJS.1,
                    size: MAC_QJS.0,
                    sha256: sha256(MAC_QJS.2),
                },
                keep: Keep::File("qjs"),
            },
        ],
    },
];

/// The add-ons this system offers.
pub fn here() -> &'static [AddOn] {
    if cfg!(windows) {
        ADDONS
    } else if cfg!(target_os = "macos") {
        MAC
    } else if !cfg!(target_os = "linux") {
        &[]
    } else if h264_possible() {
        LINUX
    } else {
        LINUX_OLD
    }
}

/// Whether Cisco's library can be used here: Linux with glibc 2.34 or newer. On an older one the
/// loader stops the whole program as soon as the library is named.
pub fn h264_possible() -> bool {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        unsafe extern "C" {
            fn gnu_get_libc_version() -> *const std::ffi::c_char;
        }
        // SAFETY: glibc returns a string of its own that stays.
        let version = unsafe { std::ffi::CStr::from_ptr(gnu_get_libc_version()) };
        let mut parts = version.to_str().unwrap_or("").split('.');
        let mut number = || {
            parts
                .next()
                .and_then(|p| p.parse::<u32>().ok())
                .unwrap_or(0)
        };
        (number(), number()) >= (2, 34)
    }
    #[cfg(not(all(target_os = "linux", target_env = "gnu")))]
    false
}

/// Where this user's add-ons are, as the app of each system has it.
pub fn folder() -> Option<PathBuf> {
    let var = |name| std::env::var_os(name).map(PathBuf::from);
    let rooted = |name| var(name).filter(|path: &PathBuf| path.has_root());
    let data = if cfg!(windows) {
        var("LOCALAPPDATA")?.join("Whirl")
    } else if cfg!(target_os = "macos") {
        rooted("HOME")?.join("Library/Application Support/Whirl")
    } else {
        rooted("XDG_DATA_HOME")
            .or_else(|| Some(rooted("HOME")?.join(".local/share")))?
            .join("whirl")
    };
    Some(data.join("addons"))
}

/// The end of a file that is still being downloaded.
pub const PART: &str = ".whirl-part";
/// The end of an installed file while it is being replaced or removed.
pub const OLD: &str = ".whirl-old";
/// Said when the folder, or a folder in it, only points elsewhere.
pub const LINKED: &str =
    "The add-ons folder is a link to another place. Delete the link and try again.";
/// The end of the record of an installed add-on, after its id.
pub const RECORD: &str = ".addon.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Upscaling,
    Video,
    /// What the converter can make only with it.
    Codec,
    /// What others need. Not a row of its own: it comes with the first and goes with the last.
    Shared,
}

pub struct AddOn {
    pub id: &'static str,
    pub group: Group,
    pub name: &'static str,
    /// One line of help.
    pub help: &'static str,
    /// Licence and whom to credit.
    pub credit: &'static str,
    /// The id of a shared add-on this one cannot work without.
    pub needs: Option<&'static str>,
    pub files: &'static [Download],
}

/// One file as it is downloaded.
pub struct Download {
    pub source: Source,
    pub keep: Keep,
}

pub enum Source {
    /// Built in: the address, the exact size and the SHA-256.
    Pinned {
        url: &'static str,
        size: u64,
        sha256: [u8; 32],
    },
    /// The newest of a project's releases, checked against the `SHA2-256SUMS` of that release.
    Latest {
        /// The address of its releases, without `/latest`.
        releases: &'static str,
        asset: &'static str,
        /// The most it may be.
        most: u64,
        /// What it is now, to show before the download.
        about: u64,
    },
}

/// What becomes of a download.
pub enum Keep {
    /// Kept as it is, under this name.
    File(&'static str),
    /// A bzip2 file of one file, which is kept under this name.
    Bunzip2 {
        name: &'static str,
        size: u64,
        sha256: [u8; 32],
    },
    /// A zip file, of which these members are kept.
    Unzip(&'static [Member]),
}

pub struct Member {
    /// Its path in the zip file.
    pub path: &'static str,
    pub name: &'static str,
    pub size: u64,
    pub sha256: [u8; 32],
}

/// A SHA-256 written in hex. In a constant, anything else does not compile.
pub const fn sha256(hex: &str) -> [u8; 32] {
    const fn digit(byte: u8) -> u8 {
        match byte {
            b'0'..=b'9' => byte - b'0',
            b'a'..=b'f' => byte - b'a' + 10,
            _ => panic!("not a lower case hex digit"),
        }
    }
    let hex = hex.as_bytes();
    assert!(hex.len() == 64, "a SHA-256 has 64 hex digits");
    let mut out = [0; 32];
    let mut i = 0;
    while i < 32 {
        out[i] = digit(hex[2 * i]) * 16 + digit(hex[2 * i + 1]);
        i += 1;
    }
    out
}

/// What the downloader says, one line of JSON each.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "lowercase")]
pub enum Line {
    Progress { done: u64, total: u64 },
    Done,
    Error { message: String },
}

/// What was installed, written last, so that an add-on with a record is a whole one.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct Record {
    /// The release it came from, for the newest of a project. Else empty.
    pub version: String,
    pub files: Vec<Installed>,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct Installed {
    pub name: String,
    pub size: u64,
    pub sha256: [u8; 32],
}

pub fn find<'a>(list: &'a [AddOn], id: &str) -> Option<&'a AddOn> {
    list.iter().find(|addon| addon.id == id)
}

impl AddOn {
    /// The names of the files it puts in the folder.
    pub fn names(&self) -> Vec<&'static str> {
        let mut names = Vec::new();
        for download in self.files {
            match (&download.keep, &download.source) {
                (Keep::File(name) | Keep::Bunzip2 { name, .. }, _) => names.push(*name),
                (Keep::Unzip(members), _) => names.extend(members.iter().map(|m| m.name)),
            }
        }
        names
    }

    /// How much is downloaded for it. Not exact for the newest of a project.
    pub fn size(&self) -> u64 {
        self.files
            .iter()
            .map(|download| match download.source {
                Source::Pinned { size, .. } => size,
                Source::Latest { about, .. } => about,
            })
            .sum()
    }

    /// Whether a newer one can come out.
    pub fn updates(&self) -> bool {
        self.files
            .iter()
            .any(|d| matches!(d.source, Source::Latest { .. }))
    }

    /// What its record must say, as far as that is built in. `None` for a file whose checksum
    /// only the release knows.
    fn expected(&self, name: &str) -> Option<(u64, [u8; 32])> {
        self.files.iter().find_map(|download| match &download.keep {
            Keep::File(file) if *file == name => match download.source {
                Source::Pinned { size, sha256, .. } => Some((size, sha256)),
                Source::Latest { .. } => None,
            },
            Keep::File(_) => None,
            Keep::Bunzip2 {
                name: file,
                size,
                sha256,
            } => (*file == name).then_some((*size, *sha256)),
            Keep::Unzip(members) => members
                .iter()
                .find(|m| m.name == name)
                .map(|m| (m.size, m.sha256)),
        })
    }

    /// The record of this add-on in `dir`, if it names exactly its files, with the built-in sizes
    /// and checksums where there are any. Reads no file but the record.
    pub fn record(&self, dir: &Path) -> Option<Record> {
        let text = fs::read(record_path(dir, self.id)).ok()?;
        let record: Record = serde_json::from_slice(&text).ok()?;
        let names = self.names();
        let fits = record.files.len() == names.len()
            && names.iter().all(|name| {
                record.files.iter().any(|f| {
                    f.name == *name
                        && self
                            .expected(name)
                            .is_none_or(|built| built == (f.size, f.sha256))
                })
            });
        fits.then_some(record)
    }
}

pub fn record_path(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}{RECORD}"))
}

/// The add-on's version if it and what it needs are all there, with the right sizes. Cheap: the
/// checksums are compared before it is used.
pub fn present(dir: &Path, list: &[AddOn], id: &str) -> Option<String> {
    let addon = find(list, id)?;
    let record = addon.record(dir)?;
    let whole = record.files.iter().all(|file| {
        fs::symlink_metadata(dir.join(&file.name))
            .is_ok_and(|m| m.is_file() && m.len() == file.size)
    });
    let needed = addon
        .needs
        .is_none_or(|id| present(dir, list, id).is_some());
    (whole && needed).then_some(record.version)
}

/// Whether `path` is a reparse point: a junction or a link to somewhere else.
fn is_link(path: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    // FILE_ATTRIBUTE_REPARSE_POINT
    #[cfg(windows)]
    let link = std::os::windows::fs::MetadataExt::file_attributes(&meta) & 0x400 != 0;
    #[cfg(not(windows))]
    let link = meta.is_symlink();
    link
}

/// Whether the folder, or a folder in it, is a link. Nothing is written or removed through one:
/// files of the same names could be anyone's.
pub fn linked(dir: &Path) -> bool {
    is_link(dir)
        || fs::read_dir(dir).is_ok_and(|entries| {
            entries.flatten().any(|e| {
                // A junction is not a folder to `file_type`, so ask for both.
                let path = e.path();
                is_link(&path) && path.is_dir()
            })
        })
}

/// Why nothing in the folder is used: it is a link, or it holds a program or library that is not
/// one of an add-on. A library beside a program is loaded by it.
pub fn stray(dir: &Path, list: &[AddOn]) -> Option<String> {
    if linked(dir) {
        return Some(LINKED.to_owned());
    }
    let known: Vec<&str> = list.iter().flat_map(AddOn::names).collect();
    fs::read_dir(dir).ok()?.flatten().find_map(|entry| {
        let name = entry.file_name().to_string_lossy().into_owned();
        let lower = name.to_ascii_lowercase();
        // A library of Linux or macOS too, but not one still being written.
        let library =
            (lower.ends_with(".so") || lower.contains(".so.") || lower.ends_with(".dylib"))
                && !name.ends_with(PART)
                && !name.ends_with(OLD);
        let code = [".exe", ".dll", ".com", ".bat", ".cmd"]
            .iter()
            .any(|end| lower.ends_with(end))
            || library;
        (code && !known.iter().any(|k| k.eq_ignore_ascii_case(&name))).then(|| {
            format!("The add-ons folder holds a file Whirl did not put there: {name}. Delete it.")
        })
    })
}

/// Changes of files that happen together. Unless they are kept, each is undone.
pub struct Swap {
    dir: PathBuf,
    /// Where each file is now, and where it was.
    moved: Vec<(PathBuf, PathBuf)>,
}

impl Swap {
    pub fn new(dir: &Path) -> Self {
        Self {
            dir: dir.to_owned(),
            moved: Vec::new(),
        }
    }

    fn step(&mut self, from: PathBuf, to: PathBuf) -> std::io::Result<()> {
        fs::rename(&from, &to)?;
        self.moved.push((to, from));
        Ok(())
    }

    /// Moves `name` out of the way, if it is there.
    pub fn aside(&mut self, name: &str) -> std::io::Result<()> {
        let path = self.dir.join(name);
        if fs::symlink_metadata(&path).is_err() {
            return Ok(());
        }
        let old = self.dir.join(format!("{name}{OLD}"));
        let _ = fs::remove_file(&old);
        self.step(path, old)
    }

    /// Gives the downloaded file of `name` its name.
    pub fn put(&mut self, name: &str) -> std::io::Result<()> {
        let part = self.dir.join(format!("{name}{PART}"));
        let path = self.dir.join(name);
        self.step(part, path)
    }

    /// The changes stay, and what was moved out of the way goes.
    pub fn keep(mut self) {
        for (now, _) in self.moved.drain(..) {
            if now.to_string_lossy().ends_with(OLD) {
                // One that cannot go now is swept later.
                let _ = fs::remove_file(now);
            }
        }
    }
}

impl Drop for Swap {
    fn drop(&mut self) {
        for (now, was) in self.moved.drain(..).rev() {
            let _ = fs::rename(now, was);
        }
    }
}

/// Removes an add-on, and the shared one it needs when nothing installed or in `wanted` needs it.
/// All of it or, when a file cannot be moved, nothing.
pub fn remove(dir: &Path, list: &[AddOn], id: &str, wanted: &[&str]) -> std::io::Result<()> {
    let Some(addon) = find(list, id) else {
        return Ok(());
    };
    if linked(dir) {
        return Err(std::io::Error::other(LINKED));
    }
    let mut names = addon.names();
    let mut records = vec![format!("{id}{RECORD}")];
    if let Some(needed) = addon.needs.and_then(|needed| find(list, needed)) {
        let used = list.iter().any(|other| {
            other.id != id
                && other.needs == Some(needed.id)
                && (wanted.contains(&other.id) || record_path(dir, other.id).exists())
        });
        if !used {
            names.extend(needed.names());
            records.push(format!("{}{RECORD}", needed.id));
        }
    }
    let mut swap = Swap::new(dir);
    // The records last.
    for name in names.into_iter().chain(records.iter().map(String::as_str)) {
        swap.aside(name)?;
    }
    swap.keep();
    Ok(())
}

/// Removes what a download or a removal that never ended left behind.
pub fn sweep(dir: &Path) {
    if linked(dir) {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.ends_with(PART) || name.ends_with(OLD) {
            // One that cannot go now goes the next time.
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// `bytes` in megabytes, without the unit.
pub fn megabytes(bytes: u64) -> String {
    let tenths = (bytes + 50_000) / 100_000;
    if tenths < 100 {
        format!("{}.{}", tenths / 10, tenths % 10)
    } else {
        ((bytes + 500_000) / 1_000_000).to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// TEST ENTRIES. No real address, size or checksum.
    const TEST_SUM: [u8; 32] =
        sha256("00000000000000000000000000000000000000000000000000000000000000ff");

    const fn pinned(url: &'static str, name: &'static str) -> Download {
        Download {
            source: Source::Pinned {
                url,
                size: 3,
                sha256: TEST_SUM,
            },
            keep: Keep::File(name),
        }
    }

    const fn entry(
        id: &'static str,
        needs: Option<&'static str>,
        files: &'static [Download],
    ) -> AddOn {
        AddOn {
            id,
            group: Group::Upscaling,
            name: id,
            help: "",
            credit: "",
            needs,
            files,
        }
    }

    const LIST: &[AddOn] = &[
        entry(
            "engine",
            None,
            &[pinned("https://github.com/e", "engine.exe")],
        ),
        entry(
            "a",
            Some("engine"),
            &[pinned("https://github.com/a", "a.bin")],
        ),
        entry(
            "b",
            Some("engine"),
            &[pinned("https://github.com/b", "b.bin")],
        ),
    ];

    #[test]
    fn a_library_nobody_put_there_stops_the_add_ons() {
        let dir = tempfile::tempdir().expect("folder");
        fs::write(dir.path().join("a.bin"), b"x").expect("file");
        fs::write(dir.path().join(format!("libx.so.8{PART}")), b"x").expect("half");
        assert_eq!(stray(dir.path(), LIST), None);
        fs::write(dir.path().join("libc.so.6"), b"x").expect("stranger");
        let why = stray(dir.path(), LIST).expect("refused");
        assert!(why.contains("libc.so.6"), "{why}");
        // The library of the H.264 add-on is one of its own.
        let own = tempfile::tempdir().expect("folder");
        fs::write(own.path().join("libopenh264.so.8"), b"x").expect("file");
        assert_eq!(stray(own.path(), LINUX), None);
    }

    fn install(dir: &Path, id: &str) {
        let addon = find(LIST, id).expect("entry");
        let files = addon
            .names()
            .into_iter()
            .map(|name| {
                fs::write(dir.join(name), b"abc").expect("file");
                Installed {
                    name: name.to_owned(),
                    size: 3,
                    sha256: TEST_SUM,
                }
            })
            .collect();
        let record = Record {
            version: String::new(),
            files,
        };
        let text = serde_json::to_vec(&record).expect("json");
        fs::write(record_path(dir, id), text).expect("record");
    }

    #[test]
    fn a_checksum_is_read_from_hex() {
        assert_eq!(TEST_SUM[31], 255);
        assert_eq!(TEST_SUM[0], 0);
    }

    #[test]
    fn the_list_is_safe_to_download_from() {
        let script = include_str!("../../../installer/whirl.nsi");
        let mut ids = Vec::new();
        let mut names = Vec::new();
        for addon in ADDONS {
            assert!(!ids.contains(&addon.id), "{} twice", addon.id);
            ids.push(addon.id);
            if let Some(needed) = addon.needs {
                assert!(find(ADDONS, needed).is_some(), "{needed} is not listed");
            }
            for download in addon.files {
                let url = match download.source {
                    Source::Pinned { url, size, .. } => {
                        assert!(size > 0, "{url}");
                        url
                    }
                    Source::Latest { releases, .. } => releases,
                };
                let host = url
                    .strip_prefix("https://")
                    .and_then(|u| u.split('/').next());
                assert!(host.is_some_and(|h| HOSTS.contains(&h)), "{url}");
            }
            for name in addon.names() {
                assert!(
                    !name.contains(['/', '\\', ':']) && !name.starts_with('.'),
                    "{name}"
                );
                assert!(!names.contains(&name), "{name} twice");
                names.push(name);
                // The uninstaller removes each file by its name.
                assert!(
                    script.contains(&format!("\"$INSTDIR\\addons\\{name}\"")),
                    "whirl.nsi does not remove {name}"
                );
            }
        }
    }

    #[test]
    fn the_lists_of_linux_and_macos_are_safe_to_download_from() {
        let all = [LINUX, MAC].into_iter();
        for (list, addon) in all.flat_map(|l| l.iter().map(move |a| (l, a))) {
            if let Some(needed) = addon.needs {
                assert!(find(list, needed).is_some(), "{needed} is not listed");
            }
            for download in addon.files {
                let url = match download.source {
                    Source::Pinned { url, .. } => url,
                    Source::Latest { releases, .. } => releases,
                };
                let host = url
                    .strip_prefix("https://")
                    .and_then(|u| u.split('/').next());
                assert!(host.is_some_and(|h| HOSTS.contains(&h)), "{url}");
            }
            for name in addon.names() {
                assert!(!name.contains(['/', '\\', ':']), "{name}");
            }
        }
    }

    #[test]
    fn only_a_whole_add_on_is_present() {
        let dir = tempfile::tempdir().expect("folder");
        let dir = dir.path();
        install(dir, "a");
        assert_eq!(present(dir, LIST, "a"), None, "without its engine");
        install(dir, "engine");
        assert_eq!(present(dir, LIST, "a"), Some(String::new()));
        fs::write(dir.join("a.bin"), b"ab").expect("cut");
        assert_eq!(present(dir, LIST, "a"), None, "a file cut short");
        fs::write(dir.join("a.bin"), b"abc").expect("back");
        fs::write(
            record_path(dir, "a"),
            br#"{"version":"","files":[{"name":"a.bin","size":3,"sha256":[0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}]}"#,
        )
        .expect("record");
        assert_eq!(
            present(dir, LIST, "a"),
            None,
            "a record of another checksum"
        );
    }

    #[test]
    fn the_engine_goes_with_the_last_model() {
        let dir = tempfile::tempdir().expect("folder");
        let dir = dir.path();
        for id in ["engine", "a", "b"] {
            install(dir, id);
        }
        remove(dir, LIST, "a", &[]).expect("a");
        assert!(dir.join("engine.exe").exists(), "b still needs it");
        assert!(!dir.join("a.bin").exists());
        remove(dir, LIST, "b", &["a"]).expect("b");
        assert!(dir.join("engine.exe").exists(), "a is waiting for it");
        remove(dir, LIST, "b", &[]).expect("again");
        assert!(!dir.join("engine.exe").exists());
        assert_eq!(fs::read_dir(dir).expect("folder").count(), 0);
    }

    #[test]
    fn leftovers_are_swept_and_nothing_else() {
        let dir = tempfile::tempdir().expect("folder");
        let dir = dir.path();
        for name in ["a.bin.whirl-part", "a.bin", "notes.txt"] {
            fs::write(dir.join(name), b"x").expect("file");
        }
        sweep(dir);
        assert!(!dir.join("a.bin.whirl-part").exists());
        assert!(dir.join("a.bin").exists() && dir.join("notes.txt").exists());
    }

    #[test]
    fn sizes_are_short() {
        assert_eq!(megabytes(2_400_000), "2.4");
        assert_eq!(megabytes(33_400_000), "33");
        assert_eq!(megabytes(0), "0.0");
    }
}

#[cfg(all(test, windows))]
mod windows_tests {
    use std::os::windows::fs::OpenOptionsExt;

    use super::*;

    const fn pinned(name: &'static str) -> Download {
        Download {
            source: Source::Pinned {
                url: "https://github.com/test-only",
                size: 1,
                sha256: [0; 32],
            },
            keep: Keep::File(name),
        }
    }

    /// TEST ENTRIES: one add-on of two files.
    const LIST: &[AddOn] = &[AddOn {
        id: "two",
        group: Group::Video,
        name: "two",
        help: "",
        credit: "",
        needs: None,
        files: &[pinned("first"), pinned("second")],
    }];

    fn files(dir: &Path) {
        for name in ["first", "second", "two.addon.json"] {
            fs::write(dir.join(name), b"x").expect("file");
        }
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .expect("folder")
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_locked_file_stops_the_removal_and_all_stays() {
        let dir = tempfile::tempdir().expect("folder");
        let dir = dir.path();
        files(dir);
        // Shared with nobody, as a tool that must not be touched.
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(dir.join("second"))
            .expect("open");
        assert!(remove(dir, LIST, "two", &[]).is_err());
        drop(held);
        assert_eq!(names(dir), ["first", "second", "two.addon.json"]);
        remove(dir, LIST, "two", &[]).expect("removed");
        assert!(names(dir).is_empty());
    }

    #[test]
    fn nothing_is_removed_or_swept_through_a_junction() {
        let dir = tempfile::tempdir().expect("folder");
        let real = dir.path().join("real");
        let link = dir.path().join("addons");
        fs::create_dir(&real).expect("folder");
        files(&real);
        fs::write(real.join(format!("third{PART}")), b"x").expect("file");
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args([&link, &real])
            .output()
            .expect("mklink");
        assert!(made.status.success(), "no junction");
        assert!(linked(&link));
        assert!(remove(&link, LIST, "two", &[]).is_err());
        sweep(&link);
        assert_eq!(names(&real).len(), 4);
        // And a junction inside the folder.
        assert!(linked(dir.path()));
        assert!(!linked(&real));
    }
}
