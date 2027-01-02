use super::*;

/// Read first: the names a drawing uses most, and the default ones for serif, sans-serif and
/// monospace.
#[cfg(windows)]
const FIRST_FONTS: [&str; 16] = [
    "arial.ttf",
    "arialbd.ttf",
    "ariali.ttf",
    "arialbi.ttf",
    "times.ttf",
    "timesbd.ttf",
    "timesi.ttf",
    "timesbi.ttf",
    "cour.ttf",
    "courbd.ttf",
    "couri.ttf",
    "courbi.ttf",
    "segoeui.ttf",
    "segoeuib.ttf",
    "segoeuii.ttf",
    "segoeuiz.ttf",
];

/// More of either than this and every font is read rather than compared.
#[cfg(windows)]
const MAX_NAMES: usize = 64;
#[cfg(windows)]
const MAX_LETTERS: usize = 4096;
#[cfg(windows)]
const FIRST_FAMILIES: [PCWSTR; 4] = [
    w!("Arial"),
    w!("Times New Roman"),
    w!("Courier New"),
    w!("Segoe UI"),
];

#[cfg(not(windows))]
pub fn load_fonts(options: &mut usvg::Options, _: &usvg::roxmltree::Document) {
    crate::picture::svg::system_fonts(options.fontdb_mut());
}

/// The fonts `document` needs: the first ones, and every font of the PC, which takes seconds when
/// cold, only if it names another or has a letter they lack.
#[cfg(windows)]
pub fn load_fonts(options: &mut usvg::Options, document: &usvg::roxmltree::Document) {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let folder = std::path::Path::new(&root).join("Fonts");
    for name in FIRST_FONTS {
        // One that is not there is made up for by reading them all.
        let _ = options.fontdb_mut().load_font_file(folder.join(name));
    }
    let enough = Wanted::of(document).is_some_and(|wanted| {
        wanted.names.iter().all(|name| {
            let query = usvg::fontdb::Query {
                families: &[usvg::fontdb::Family::Name(name)],
                ..Default::default()
            };
            options.fontdb.query(&query).is_some()
        }) && !lacks_a_letter(&wanted.letters).unwrap_or(true)
    });
    if !enough {
        options.fontdb_mut().load_system_fonts();
    }
}

#[cfg(windows)]
/// The families a drawing names and the letters it writes.
#[derive(Default)]
struct Wanted {
    names: BTreeSet<String>,
    letters: BTreeSet<char>,
}

#[cfg(windows)]
impl Wanted {
    /// Reads `document` once, without drawing it. `None` when there is too much to compare, or
    /// a `font` shorthand, which is not taken apart.
    fn of(document: &usvg::roxmltree::Document) -> Option<Wanted> {
        let mut wanted = Wanted::default();
        for node in document.descendants() {
            if node.is_element() {
                if let Some(list) = node.attribute("font-family") {
                    wanted.families(list)?;
                }
                if node.attribute("font").is_some() {
                    return None;
                }
                if let Some(style) = node.attribute("style") {
                    wanted.css(style)?;
                }
                continue;
            }
            let Some(text) = node.text().filter(|_| node.is_text()) else {
                continue;
            };
            match node.parent().map(|parent| parent.tag_name().name()) {
                Some("style") => wanted.css(text)?,
                Some("title" | "desc" | "metadata") => {}
                _ => {
                    for letter in text.chars() {
                        if !letter.is_whitespace() && !letter.is_control() {
                            wanted.letters.insert(letter);
                        }
                        if wanted.letters.len() > MAX_LETTERS {
                            return None;
                        }
                    }
                }
            }
        }
        Some(wanted)
    }

    /// The declarations of a style, or of a sheet of them.
    fn css(&mut self, text: &str) -> Option<()> {
        for declaration in text.split([';', '{', '}']) {
            let Some((key, value)) = declaration.split_once(':') else {
                continue;
            };
            let key = key.trim().to_ascii_lowercase();
            if key.ends_with("font-family") {
                self.families(value)?;
            } else if key.ends_with("font") {
                return None;
            }
        }
        Some(())
    }

    /// A list as in `font-family`. The names that the first fonts stand in for are left out.
    fn families(&mut self, list: &str) -> Option<()> {
        for name in list.split(',') {
            let name = name.split('!').next().unwrap_or_default();
            let name = name.trim().trim_matches(['"', '\'']).trim();
            let generic = [
                "serif",
                "sans-serif",
                "monospace",
                "inherit",
                "initial",
                "unset",
            ];
            if !name.is_empty() && !generic.iter().any(|g| name.eq_ignore_ascii_case(g)) {
                self.names.insert(name.to_owned());
            }
            if self.names.len() > MAX_NAMES {
                return None;
            }
        }
        Some(())
    }
}

#[cfg(windows)]
/// Whether one of `letters` is in none of the first families.
fn lacks_a_letter(letters: &BTreeSet<char>) -> windows::core::Result<bool> {
    // SAFETY: plain COM calls with valid out pointers and constant names.
    unsafe {
        let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let mut collection = None;
        factory.GetSystemFontCollection(&mut collection, false)?;
        let Some(collection) = collection else {
            return Ok(true);
        };
        let mut fonts = Vec::new();
        for family in FIRST_FAMILIES {
            let (mut index, mut exists) = (0, Default::default());
            collection.FindFamilyName(family, &mut index, &mut exists)?;
            if exists.as_bool() {
                fonts.push(collection.GetFontFamily(index)?.GetFirstMatchingFont(
                    DWRITE_FONT_WEIGHT_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    DWRITE_FONT_STYLE_NORMAL,
                )?);
            }
        }
        for &letter in letters {
            let mut found = false;
            for font in &fonts {
                found = found || font.HasCharacter(u32::from(letter))?.as_bool();
            }
            if !found {
                return Ok(true);
            }
        }
    }
    Ok(false)
}
