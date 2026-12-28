//! Changes to the pages and objects of a PDF.

use lopdf::{Dictionary, Document, LoadOptions, Object, ObjectId, Stream, dictionary};

use crate::{Error, Limits};

pub fn broken<E>(_: E) -> Error {
    Error::new("This PDF is damaged or not supported")
}

/// Opens a PDF within the limits. One with a password is refused; no password is tried.
pub fn open(file: &[u8], limits: &Limits) -> Result<Document, Error> {
    let protected = || Error::new("This PDF is protected with a password");
    let options = LoadOptions {
        max_decompressed_size: Some(limits.unpacked.min(256 << 20) as usize),
        ..LoadOptions::default()
    };
    let doc = match Document::load_mem_with_options(file, options) {
        Ok(doc) => doc,
        Err(_) if file.windows(8).any(|w| w == b"/Encrypt") => return Err(protected()),
        Err(error) => return Err(broken(error)),
    };
    if doc.is_encrypted() || doc.was_encrypted() {
        return Err(protected());
    }
    let pages = doc.get_pages().len();
    if pages == 0 {
        return Err(broken(()));
    }
    if pages > limits.pages as usize {
        return Err(Error::new("This PDF has too many pages"));
    }
    Ok(doc)
}

pub fn save(mut doc: Document) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    doc.save_modern(&mut out).map_err(broken)?;
    Ok(out)
}

pub fn page_ids(doc: &Document) -> Vec<ObjectId> {
    doc.get_pages().into_values().collect()
}

/// A page attribute, which may be set on a node above the page.
pub fn inherited(doc: &Document, page: ObjectId, key: &[u8]) -> Option<Object> {
    let mut node = doc.get_dictionary(page).ok()?;
    for _ in 0..64 {
        if let Ok(value) = node.get(key) {
            return Some(value.clone());
        }
        node = doc
            .get_dictionary(node.get(b"Parent").ok()?.as_reference().ok()?)
            .ok()?;
    }
    None
}

const INHERITED: [&[u8]; 4] = [b"Resources", b"MediaBox", b"CropBox", b"Rotate"];

/// Writes inherited attributes onto each page, so it can move to another tree.
fn pin(doc: &mut Document, pages: &[ObjectId]) {
    for &id in pages {
        let values: Vec<_> = INHERITED
            .iter()
            .filter_map(|&key| Some((key, inherited(doc, id, key)?)))
            .collect();
        if let Ok(page) = doc.get_dictionary_mut(id) {
            for (key, value) in values {
                page.set(key, value);
            }
        }
    }
}

/// Makes the document hold exactly these pages in this order. A page may be named twice.
pub fn arrange(doc: &mut Document, pages: &[ObjectId]) -> Result<(), Error> {
    pin(doc, pages);
    let root = doc.new_object_id();
    let mut kids = Vec::with_capacity(pages.len());
    let mut used = std::collections::HashSet::new();
    for &id in pages {
        let mut page = doc.get_dictionary(id).map_err(broken)?.clone();
        page.set("Parent", root);
        let id = if used.insert(id) {
            doc.objects.insert(id, page.into());
            id
        } else {
            doc.add_object(page)
        };
        kids.push(Object::Reference(id));
    }
    let count = kids.len() as i64;
    doc.objects.insert(
        root,
        dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count }.into(),
    );
    let catalog = doc.catalog_mut().map_err(broken)?;
    catalog.set("Pages", root);
    // These point at pages by reference and would keep removed ones alive.
    for key in [
        b"Outlines".as_slice(),
        b"OpenAction",
        b"PageLabels",
        b"Dests",
        b"Names",
    ] {
        catalog.remove(key);
    }
    doc.prune_objects();
    Ok(())
}

pub fn merge(mut documents: Vec<Document>) -> Result<Document, Error> {
    let mut all = documents.remove(0);
    let mut pages = page_ids(&all);
    pin(&mut all, &pages);
    for mut next in documents {
        next.renumber_objects_with(all.max_id + 1);
        let more = page_ids(&next);
        pin(&mut next, &more);
        all.max_id = next.max_id;
        all.objects.extend(next.objects);
        pages.extend(more);
    }
    arrange(&mut all, &pages)?;
    Ok(all)
}

/// Turns every page by `degrees`, a multiple of 90.
pub fn rotate(doc: &mut Document, degrees: i64) {
    for id in page_ids(doc) {
        let now = inherited(doc, id, b"Rotate")
            .and_then(|r| r.as_i64().ok())
            .unwrap_or(0);
        if let Ok(page) = doc.get_dictionary_mut(id) {
            page.set("Rotate", (now + degrees).rem_euclid(360));
        }
    }
}

fn scrub(object: &mut Object, depth: u32) {
    match object {
        Object::Dictionary(d) => scrub_dictionary(d, depth),
        Object::Stream(s) => scrub_dictionary(&mut s.dict, depth),
        Object::Array(a) if depth < 64 => a.iter_mut().for_each(|o| scrub(o, depth + 1)),
        _ => {}
    }
}

fn scrub_dictionary(d: &mut Dictionary, depth: u32) {
    let name = |d: &Dictionary, key: &[u8]| {
        d.get(key)
            .and_then(Object::as_name)
            .ok()
            .map(<[u8]>::to_vec)
    };
    let action = name(d, b"S");
    let active = matches!(
        action.as_deref(),
        Some(b"JavaScript" | b"Launch" | b"SubmitForm" | b"ImportData")
    );
    if active || name(d, b"Subtype").as_deref() == Some(b"FileAttachment") {
        *d = Dictionary::new();
        return;
    }
    for key in [
        b"AA".as_slice(),
        b"JS",
        b"JavaScript",
        b"EmbeddedFiles",
        b"AF",
        b"OpenAction",
        b"Metadata",
        b"PieceInfo",
        b"XFA",
    ] {
        d.remove(key);
    }
    if depth < 64 {
        for (_, value) in d.iter_mut() {
            scrub(value, depth + 1);
        }
    }
}

/// Removes document information, XMP, scripts, launch actions and attached files.
pub fn clean(doc: &mut Document) {
    doc.trailer.remove(b"Info");
    for object in doc.objects.values_mut() {
        scrub(object, 0);
    }
    doc.prune_objects();
}

/// Makes pages look grey by laying a colourless layer in "Saturation" blend mode over each.
/// ponytail: the colour data stays in the file; rewrite colour operators if that must go.
pub fn greyscale(doc: &mut Document) -> Result<(), Error> {
    let state = doc.add_object(dictionary! { "Type" => "ExtGState", "BM" => "Saturation" });
    for id in page_ids(doc) {
        pin(doc, &[id]);
        let mut resources = match inherited(doc, id, b"Resources") {
            Some(object) => doc
                .dereference(&object)
                .and_then(|(_, o)| o.as_dict())
                .map_err(broken)?
                .clone(),
            None => Dictionary::new(),
        };
        let mut states = resources
            .get(b"ExtGState")
            .and_then(|o| doc.dereference(o))
            .and_then(|(_, o)| o.as_dict())
            .cloned()
            .unwrap_or_default();
        states.set("WhirlGrey", state);
        resources.set("ExtGState", states);
        // White paper first: over nothing, the grey layer itself would show.
        let mut content = b"q 1 g -20000 -20000 40000 40000 re f Q q\n".to_vec();
        content.extend(doc.get_page_content(id));
        content.extend_from_slice(b"\nQ q /WhirlGrey gs 0 g -20000 -20000 40000 40000 re f Q\n");
        let content = doc.add_object(Stream::new(Dictionary::new(), content));
        let page = doc.get_dictionary_mut(id).map_err(broken)?;
        page.set("Resources", resources);
        page.set("Contents", content);
    }
    Ok(())
}

/// Two or four pages on each sheet of A4. Links and form fields are left behind.
pub fn n_up(doc: &mut Document, each: usize) -> Result<(), Error> {
    let pages = page_ids(doc);
    let mut forms = Vec::new();
    for &id in &pages {
        let number = |o: &Object| o.as_float().unwrap_or(0.0);
        let media = inherited(doc, id, b"MediaBox").ok_or_else(|| broken(()))?;
        let media = doc.dereference(&media).map_err(broken)?.1;
        let b: Vec<f32> = media
            .as_array()
            .map_err(broken)?
            .iter()
            .map(number)
            .collect();
        let [x0, y0, x1, y1] = b[..] else {
            return Err(broken(()));
        };
        let (x0, x1, y0, y1) = (x0.min(x1), x0.max(x1), y0.min(y1), y0.max(y1));
        let turn = inherited(doc, id, b"Rotate")
            .and_then(|r| r.as_i64().ok())
            .unwrap_or(0)
            .rem_euclid(360);
        // The matrix turns the page as `Rotate` would and puts its lower left corner at 0, 0.
        let (matrix, w, h) = match turn {
            90 => ([0.0, -1.0, 1.0, 0.0, -y0, x1], y1 - y0, x1 - x0),
            180 => ([-1.0, 0.0, 0.0, -1.0, x1, y1], x1 - x0, y1 - y0),
            270 => ([0.0, 1.0, -1.0, 0.0, y1, -x0], y1 - y0, x1 - x0),
            _ => ([1.0, 0.0, 0.0, 1.0, -x0, -y0], x1 - x0, y1 - y0),
        };
        if w <= 0.0 || h <= 0.0 {
            return Err(broken(()));
        }
        let resources =
            inherited(doc, id, b"Resources").unwrap_or_else(|| Dictionary::new().into());
        let form = Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Form",
                "BBox" => vec![x0.into(), y0.into(), x1.into(), y1.into()],
                "Matrix" => matrix.iter().map(|&v| Object::Real(v)).collect::<Vec<_>>(),
                "Resources" => resources,
            },
            doc.get_page_content(id),
        );
        forms.push((doc.add_object(form), w, h));
    }
    let (sheet_w, sheet_h, columns, rows) = if each == 4 {
        (595.0f32, 842.0f32, 2, 2)
    } else {
        (842.0, 595.0, 2, 1)
    };
    let (cell_w, cell_h) = (sheet_w / columns as f32, sheet_h / rows as f32);
    let mut sheets = Vec::new();
    for group in forms.chunks(columns * rows) {
        let mut content = String::new();
        let mut xobjects = Dictionary::new();
        for (i, &(form, w, h)) in group.iter().enumerate() {
            let scale = (cell_w / w).min(cell_h / h);
            let x = (i % columns) as f32 * cell_w + (cell_w - w * scale) / 2.0;
            let y = sheet_h - (i / columns + 1) as f32 * cell_h + (cell_h - h * scale) / 2.0;
            content.push_str(&format!(
                "q {scale:.4} 0 0 {scale:.4} {x:.2} {y:.2} cm /P{i} Do Q\n"
            ));
            xobjects.set(format!("P{i}"), form);
        }
        let content = doc.add_object(Stream::new(Dictionary::new(), content.into_bytes()));
        sheets.push(doc.add_object(dictionary! {
            "Type" => "Page",
            "MediaBox" => vec![0.into(), 0.into(), sheet_w.into(), sheet_h.into()],
            "Resources" => dictionary! { "XObject" => xobjects },
            "Contents" => content,
        }));
    }
    arrange(doc, &sheets)
}

/// A new, smaller JPEG for an image of the PDF: (width, height, file).
pub type Shrink<'a> = dyn FnMut(&[u8]) -> Option<(u32, u32, Vec<u8>)> + 'a;

/// Recompresses the JPEG pictures and compresses every other stream.
pub fn compress(doc: &mut Document, shrink: &mut Shrink) {
    for object in doc.objects.values_mut() {
        let Object::Stream(stream) = object else {
            continue;
        };
        let is = |key: &[u8], value: &[u8]| {
            stream.dict.get(key).and_then(Object::as_name).ok() == Some(value)
        };
        let jpeg = stream
            .filters()
            .is_ok_and(|f| f.len() == 1 && f[0] == b"DCTDecode");
        // Masks, inverted and CMYK pictures are left as they are.
        let cmyk = crate::picture::meta::jpeg(&stream.content).is_none_or(|j| j.components == 4);
        if is(b"Subtype", b"Image") && jpeg && !stream.dict.has(b"Decode") && !cmyk {
            if let Some((w, h, file)) = shrink(&stream.content)
                && file.len() < stream.content.len()
            {
                stream.dict.set("Width", i64::from(w));
                stream.dict.set("Height", i64::from(h));
                stream.dict.set("ColorSpace", "DeviceRGB");
                stream.dict.set("BitsPerComponent", 8);
                stream.set_content(file);
            }
        } else if !stream.dict.has(b"Filter") {
            let _ = stream.compress();
        }
    }
    doc.prune_objects();
}
