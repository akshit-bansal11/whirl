//! Changes to the pages and objects of a PDF.

use std::collections::{HashMap, HashSet};

use lopdf::content::Content;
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

/// Resources named by drawing commands: (category, name).
type Used = Vec<(&'static [u8], Vec<u8>)>;

fn unreadable<E>(_: E) -> Error {
    Error::new("A page of this PDF cannot be read, so other pages cannot be taken out safely")
}

/// Adds what the drawing commands ask for. Colour spaces hold no page content and all stay.
fn names(content: &[u8], used: &mut Used) -> Result<(), Error> {
    for operation in Content::decode_strict(content)
        .map_err(unreadable)?
        .operations
    {
        let (category, at): (&'static [u8], usize) = match operation.operator.as_str() {
            "Do" => (b"XObject", 0),
            "gs" => (b"ExtGState", 0),
            "sh" => (b"Shading", 0),
            "Tf" => (b"Font", 0),
            "scn" | "SCN" => (b"Pattern", operation.operands.len().saturating_sub(1)),
            "BDC" | "DP" => (b"Properties", 1),
            _ => continue,
        };
        if let Some(Ok(name)) = operation.operands.get(at).map(Object::as_name) {
            used.push((category, name.to_vec()));
        }
    }
    Ok(())
}

/// Cuts the resources of kept pages, and of all they draw, down to what is asked for, so that
/// what only removed pages show does not stay in the file.
struct Pruner<'a> {
    doc: &'a mut Document,
    budget: usize,
    done: HashSet<ObjectId>,
}

impl Pruner<'_> {
    fn page(&mut self, id: ObjectId) -> Result<(), Error> {
        let mut used = Used::new();
        names(&content(self.doc, id, &mut self.budget)?, &mut used)?;
        let page = self.doc.get_dictionary(id).map_err(broken)?;
        for annotation in array(self.doc, page.get(b"Annots").ok()) {
            let annotation = dictionary_of(self.doc, Some(&annotation));
            let shown = dictionary_of(self.doc, annotation.get(b"AP").ok());
            for (_, look) in shown.iter() {
                match self.doc.dereference(look) {
                    Ok((Some(id), Object::Stream(_))) => self.form(id, &mut used, 0)?,
                    Ok((_, Object::Dictionary(states))) => {
                        let states: Vec<ObjectId> = states
                            .iter()
                            .filter_map(|(_, s)| s.as_reference().ok())
                            .collect();
                        for state in states {
                            self.form(state, &mut used, 0)?;
                        }
                    }
                    _ => {}
                }
            }
        }
        let all = dictionary_of(self.doc, inherited(self.doc, id, b"Resources").as_ref());
        let own = self.trim(&all, used, 0)?;
        self.doc
            .get_dictionary_mut(id)
            .map_err(broken)?
            .set("Resources", own);
        Ok(())
    }

    /// A new dictionary with the used entries of `all`; `all` itself may be shared and stays.
    fn trim(&mut self, all: &Dictionary, mut used: Used, depth: u32) -> Result<Dictionary, Error> {
        let mut own = Dictionary::new();
        for key in [b"ProcSet".as_slice(), b"ColorSpace"] {
            if let Ok(value) = all.get(key) {
                own.set(key, value.clone());
            }
        }
        let mut kept: HashMap<&[u8], Dictionary> = HashMap::new();
        let mut next = 0;
        // What is drawn without resources of its own adds to `used` while this runs.
        while let Some((category, name)) = used.get(next).cloned() {
            next += 1;
            if kept.get(category).is_some_and(|d| d.has(&name)) {
                continue;
            }
            let entries = dictionary_of(self.doc, all.get(category).ok());
            let Ok(mut entry) = entries.get(&name).cloned() else {
                continue;
            };
            match category {
                b"XObject" | b"Pattern" => self.drawn(&entry, &mut used, depth)?,
                b"ExtGState" => self.soft_mask(&entry, &mut used, depth)?,
                b"Font" => self.type3(&mut entry, &mut used, depth)?,
                _ => {}
            }
            kept.entry(category).or_default().set(name, entry);
        }
        for (category, entries) in kept {
            if category != b"ColorSpace" {
                own.set(category, entries);
            }
        }
        Ok(own)
    }

    /// A form or a tiling pattern. Pictures and shading patterns draw no commands.
    fn drawn(&mut self, entry: &Object, used: &mut Used, depth: u32) -> Result<(), Error> {
        match self.doc.dereference(entry) {
            Ok((Some(id), Object::Stream(s)))
                if s.dict.has(b"PatternType")
                    || s.dict.get(b"Subtype").and_then(Object::as_name).ok() == Some(b"Form") =>
            {
                self.form(id, used, depth)
            }
            Ok((_, Object::Dictionary(d))) => match d.get(b"ExtGState").cloned() {
                Ok(state) => self.soft_mask(&state, used, depth),
                Err(_) => Ok(()),
            },
            _ => Ok(()),
        }
    }

    fn soft_mask(&mut self, state: &Object, used: &mut Used, depth: u32) -> Result<(), Error> {
        let state = dictionary_of(self.doc, Some(state));
        let mask = dictionary_of(self.doc, state.get(b"SMask").ok());
        match mask.get(b"G").and_then(Object::as_reference) {
            Ok(group) => self.form(group, used, depth),
            Err(_) => Ok(()),
        }
    }

    fn unpacked(&mut self, stream: ObjectId) -> Result<Vec<u8>, Error> {
        let content = self
            .doc
            .get_object(stream)
            .and_then(Object::as_stream)
            .and_then(|s| s.decompressed_content_with_limit(self.budget))
            .map_err(unreadable)?;
        self.budget = self.budget.saturating_sub(content.len());
        Ok(content)
    }

    /// Commands kept in a stream. With resources of its own they are trimmed, the same way for
    /// every page that draws it; without, its names are looked up where it is drawn.
    fn form(&mut self, id: ObjectId, used: &mut Used, depth: u32) -> Result<(), Error> {
        if depth > 16 {
            return Err(unreadable(()));
        }
        let Ok(stream) = self.doc.get_object(id).and_then(Object::as_stream) else {
            return Ok(());
        };
        let Ok(resources) = stream.dict.get(b"Resources").cloned() else {
            return names(&self.unpacked(id)?, used);
        };
        if !self.done.insert(id) {
            return Ok(());
        }
        let mut inner = Used::new();
        names(&self.unpacked(id)?, &mut inner)?;
        let all = dictionary_of(self.doc, Some(&resources));
        let own = self.trim(&all, inner, depth + 1)?;
        if let Ok(stream) = self.doc.get_object_mut(id).and_then(Object::as_stream_mut) {
            stream.dict.set("Resources", own);
        }
        Ok(())
    }

    /// The letters of a Type3 font are drawn by commands too.
    fn type3(&mut self, entry: &mut Object, used: &mut Used, depth: u32) -> Result<(), Error> {
        let mut font = dictionary_of(self.doc, Some(entry));
        if font.get(b"Subtype").and_then(Object::as_name).ok() != Some(b"Type3") {
            return Ok(());
        }
        if depth > 16 {
            return Err(unreadable(()));
        }
        let mut inner = Used::new();
        for (_, letter) in dictionary_of(self.doc, font.get(b"CharProcs").ok()).iter() {
            let id = letter.as_reference().map_err(unreadable)?;
            names(&self.unpacked(id)?, &mut inner)?;
        }
        let Ok(resources) = font.get(b"Resources").cloned() else {
            used.append(&mut inner);
            return Ok(());
        };
        let all = dictionary_of(self.doc, Some(&resources));
        font.set("Resources", self.trim(&all, inner, depth + 1)?);
        match entry.as_reference() {
            Ok(id) => {
                self.doc.objects.insert(id, font.into());
            }
            Err(_) => *entry = font.into(),
        }
        Ok(())
    }
}

/// Makes the document hold exactly these pages in this order. A page may be named twice.
/// When pages go, up to `unpacked` bytes of commands are read to find what the others use.
pub fn arrange(doc: &mut Document, pages: &[ObjectId], unpacked: usize) -> Result<(), Error> {
    if page_ids(doc).iter().any(|id| !pages.contains(id)) {
        pin(doc, pages);
        let mut pruner = Pruner {
            doc: &mut *doc,
            budget: unpacked,
            done: HashSet::new(),
        };
        for &id in pages.iter().collect::<HashSet<_>>() {
            pruner.page(id)?;
        }
    }
    lay(doc, pages)
}

/// Puts these pages, and no others, into a new page tree.
fn lay(doc: &mut Document, pages: &[ObjectId]) -> Result<(), Error> {
    let kept: HashSet<ObjectId> = pages.iter().copied().collect();
    let gone: HashSet<ObjectId> = page_ids(doc)
        .into_iter()
        .filter(|id| !kept.contains(id))
        .collect();
    pin(doc, pages);
    let root = doc.new_object_id();
    let mut kids = Vec::with_capacity(pages.len());
    let mut used = std::collections::HashSet::new();
    for &id in pages {
        let mut page = doc.get_dictionary(id).map_err(broken)?.clone();
        page.set("Parent", root);
        page.remove(b"B");
        page.remove(b"StructParents");
        for key in [b"AF".as_slice(), b"Metadata", b"PieceInfo"] {
            page.remove(key);
        }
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
        b"StructTreeRoot",
        b"MarkInfo",
        b"Threads",
        b"AF",
        b"Metadata",
        b"PieceInfo",
        b"Collection",
    ] {
        catalog.remove(key);
    }
    prune_form(doc, pages)?;
    // Links and anything else that still points at a removed page would carry it along.
    doc.objects.retain(|id, _| !gone.contains(id));
    for object in doc.objects.values_mut() {
        forget(object, &gone, 0);
    }
    doc.prune_objects();
    Ok(())
}

fn forget(object: &mut Object, gone: &HashSet<ObjectId>, depth: u32) {
    if depth > 64 {
        return;
    }
    match object {
        Object::Reference(id) if gone.contains(id) => *object = Object::Null,
        Object::Array(a) => a.iter_mut().for_each(|o| forget(o, gone, depth + 1)),
        Object::Dictionary(d) => d.iter_mut().for_each(|(_, o)| forget(o, gone, depth + 1)),
        Object::Stream(s) => s
            .dict
            .iter_mut()
            .for_each(|(_, o)| forget(o, gone, depth + 1)),
        _ => {}
    }
}

fn array(doc: &Document, object: Option<&Object>) -> Vec<Object> {
    object
        .and_then(|o| doc.dereference(o).ok())
        .and_then(|(_, o)| o.as_array().ok())
        .cloned()
        .unwrap_or_default()
}

/// Whether a form field, or one below it, is shown on a kept page. Drops the others.
fn keep_field(doc: &mut Document, id: ObjectId, shown: &HashSet<ObjectId>, depth: u32) -> bool {
    let kids = doc
        .get_dictionary(id)
        .ok()
        .map(|d| array(doc, d.get(b"Kids").ok()))
        .unwrap_or_default();
    if kids.is_empty() || depth > 32 {
        return shown.contains(&id);
    }
    let kids: Vec<Object> = kids
        .into_iter()
        .filter(|k| {
            k.as_reference()
                .is_ok_and(|k| keep_field(doc, k, shown, depth + 1))
        })
        .collect();
    let any = !kids.is_empty();
    if let Ok(field) = doc.get_dictionary_mut(id) {
        field.set("Kids", kids);
    }
    any || shown.contains(&id)
}

/// Form fields keep what was typed into them, so those of removed pages go.
fn prune_form(doc: &mut Document, pages: &[ObjectId]) -> Result<(), Error> {
    let Some(mut form) = doc
        .catalog()
        .ok()
        .and_then(|c| c.get(b"AcroForm").ok())
        .and_then(|o| doc.dereference(o).ok())
        .and_then(|(_, o)| o.as_dict().ok())
        .cloned()
    else {
        return Ok(());
    };
    let shown: HashSet<ObjectId> = pages
        .iter()
        .filter_map(|&id| doc.get_dictionary(id).ok())
        .flat_map(|page| array(doc, page.get(b"Annots").ok()))
        .filter_map(|a| a.as_reference().ok())
        .collect();
    let fields: Vec<Object> = array(doc, form.get(b"Fields").ok())
        .into_iter()
        .filter(|f| {
            f.as_reference()
                .is_ok_and(|f| keep_field(doc, f, &shown, 0))
        })
        .collect();
    let catalog = doc.catalog_mut().map_err(broken)?;
    if fields.is_empty() {
        catalog.remove(b"AcroForm");
    } else {
        form.remove(b"CO");
        form.remove(b"XFA");
        // The default resources are for typing; pictures there may be those of removed pages.
        let mut defaults = dictionary_of(doc, form.get(b"DR").ok());
        for key in [b"XObject".as_slice(), b"Pattern", b"Shading"] {
            defaults.remove(key);
        }
        form.set("DR", defaults);
        form.set("Fields", fields);
        catalog.set("AcroForm", form);
    }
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
    lay(&mut all, &pages)?;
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

fn scrub(object: &mut Object, names: &Names, depth: u32) {
    match object {
        Object::Dictionary(d) => scrub_dictionary(d, names, depth),
        Object::Stream(s) => scrub_dictionary(&mut s.dict, names, depth),
        Object::Array(a) if depth < 64 => a.iter_mut().for_each(|o| scrub(o, names, depth + 1)),
        _ => {}
    }
}

/// Names that are objects of their own, so that `/S 5 0 R` is seen as well as `/S /Launch`.
type Names = HashMap<ObjectId, Vec<u8>>;

fn scrub_dictionary(d: &mut Dictionary, names: &Names, depth: u32) {
    let name = |d: &Dictionary, key: &[u8]| match d.get(key) {
        Ok(Object::Name(n)) => Some(n.clone()),
        Ok(Object::Reference(id)) => names.get(id).cloned(),
        _ => None,
    };
    let active = matches!(
        name(d, b"S").as_deref(),
        Some(b"JavaScript" | b"Launch" | b"SubmitForm" | b"ImportData")
    );
    if active
        || matches!(
            name(d, b"Subtype").as_deref(),
            Some(b"FileAttachment" | b"RichMedia")
        )
    {
        *d = Dictionary::new();
        return;
    }
    for key in [
        b"AA".as_slice(),
        b"JS",
        b"JavaScript",
        b"EmbeddedFiles",
        b"EF",
        b"AF",
        b"OpenAction",
        b"Metadata",
        b"PieceInfo",
        b"Thumb",
        b"RichMediaContent",
        b"RichMediaSettings",
        b"XFA",
    ] {
        d.remove(key);
    }
    if depth < 64 {
        for (_, value) in d.iter_mut() {
            scrub(value, names, depth + 1);
        }
    }
}

/// The names of the filters of a stream, also when given by reference. `None` if unreadable.
fn filters(doc: &Document, dict: &Dictionary) -> Option<Vec<Vec<u8>>> {
    let Ok(filter) = dict.get(b"Filter") else {
        return Some(Vec::new());
    };
    match doc.dereference(filter).ok()?.1 {
        Object::Name(name) => Some(vec![name.clone()]),
        Object::Array(a) => a
            .iter()
            .map(|o| Some(doc.dereference(o).ok()?.1.as_name().ok()?.to_vec()))
            .collect(),
        _ => None,
    }
}

/// The JPEG file in a stream, with the filters around it taken off.
fn unwrapped(content: &[u8], around: &[Vec<u8>]) -> Option<Vec<u8>> {
    if around.is_empty() {
        return Some(content.to_vec());
    }
    let names: Vec<Object> = around.iter().map(|n| Object::Name(n.clone())).collect();
    Stream::new(dictionary! { "Filter" => names }, content.to_vec())
        .decompressed_content_with_limit(64 << 20)
        .ok()
}

/// Takes the information out of the JPEG pictures. False if some picture could not be cleaned.
fn clean_pictures(doc: &mut Document) -> bool {
    let streams: Vec<_> = doc
        .objects
        .iter()
        .filter_map(|(&id, o)| Some((id, filters(doc, &o.as_stream().ok()?.dict))))
        .collect();
    let mut all = true;
    for (id, chain) in streams {
        let Some(chain) = chain else {
            all = false;
            continue;
        };
        // JPEG 2000 holds information of its own, which is not taken apart here.
        if chain.iter().any(|f| f == b"JPXDecode") {
            all = false;
        }
        if !chain.iter().any(|f| f == b"DCTDecode") {
            continue;
        }
        let Ok(stream) = doc.get_object_mut(id).and_then(Object::as_stream_mut) else {
            continue;
        };
        let clean = match chain.split_last() {
            Some((last, around)) if last == b"DCTDecode" => unwrapped(&stream.content, around)
                .and_then(|file| crate::picture::meta::strip_jpeg(&file)),
            _ => None,
        };
        match clean {
            Some(clean) => {
                stream.dict.remove(b"DecodeParms");
                stream.dict.set("Filter", "DCTDecode");
                stream.set_content(clean);
            }
            None => all = false,
        }
    }
    all
}

/// Removes document information, XMP, scripts, launch actions and attached files.
/// False if some picture may still hold information.
pub fn clean(doc: &mut Document) -> bool {
    doc.trailer.remove(b"Info");
    let names: Names = doc
        .objects
        .iter()
        .filter_map(|(&id, o)| Some((id, o.as_name().ok()?.to_vec())))
        .collect();
    for object in doc.objects.values_mut() {
        scrub(object, &names, 0);
    }
    let all = clean_pictures(doc);
    doc.prune_objects();
    all
}

/// The content of a page, unpacked within what is left of the job's budget.
pub fn content(doc: &Document, page: ObjectId, budget: &mut usize) -> Result<Vec<u8>, Error> {
    let too_large = || Error::new("This PDF unpacks to more than can be handled");
    let content = doc
        .get_page_content_with_limit(page, *budget)
        .map_err(|_| too_large())?;
    *budget = budget.checked_sub(content.len()).ok_or_else(too_large)?;
    Ok(content)
}

/// A copy of a dictionary that may be given by reference; empty when there is none.
fn dictionary_of(doc: &Document, object: Option<&Object>) -> Dictionary {
    object
        .and_then(|o| doc.dereference(o).ok())
        .and_then(|(_, o)| o.as_dict().ok())
        .cloned()
        .unwrap_or_default()
}

fn numbers(doc: &Document, object: Option<&Object>) -> Vec<f32> {
    array(doc, object)
        .iter()
        .map(|o| {
            doc.dereference(o)
                .ok()
                .and_then(|(_, o)| o.as_float().ok())
                .unwrap_or(0.0)
        })
        .collect()
}

/// The form an annotation shows and the matrix that puts it on the page: (id, [a, d, e, f]).
fn appearance(doc: &Document, annotation: &Dictionary) -> Option<(ObjectId, [f32; 4])> {
    // Hidden and not-for-viewing annotations are not drawn.
    let flags = annotation.get(b"F").and_then(Object::as_i64).unwrap_or(0);
    if flags & (2 | 32) != 0 {
        return None;
    }
    let shown = dictionary_of(doc, annotation.get(b"AP").ok());
    let mut normal = shown.get(b"N").ok()?;
    let (mut id, mut object) = doc.dereference(normal).ok()?;
    if let Object::Dictionary(states) = object {
        normal = states
            .get(annotation.get(b"AS").ok()?.as_name().ok()?)
            .ok()?;
        (id, object) = doc.dereference(normal).ok()?;
    }
    let form = &object.as_stream().ok()?.dict;
    let [x0, y0, x1, y1] = numbers(doc, form.get(b"BBox").ok())[..] else {
        return None;
    };
    let [a, b, c, d, e, f] = match numbers(doc, form.get(b"Matrix").ok())[..] {
        [a, b, c, d, e, f] => [a, b, c, d, e, f],
        _ => [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
    };
    let corners = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)]
        .map(|(x, y)| (a * x + c * y + e, b * x + d * y + f));
    let xs = corners.map(|p| p.0);
    let ys = corners.map(|p| p.1);
    let low = |v: [f32; 4]| v.into_iter().fold(f32::MAX, f32::min);
    let high = |v: [f32; 4]| v.into_iter().fold(f32::MIN, f32::max);
    let [rx0, ry0, rx1, ry1] = numbers(doc, annotation.get(b"Rect").ok())[..] else {
        return None;
    };
    let (w, h) = (high(xs) - low(xs), high(ys) - low(ys));
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let (sx, sy) = ((rx1 - rx0).abs() / w, (ry1 - ry0).abs() / h);
    let matrix = [
        sx,
        sy,
        rx0.min(rx1) - low(xs) * sx,
        ry0.min(ry1) - low(ys) * sy,
    ];
    Some((id?, matrix))
}

/// Draws what highlights, notes and filled form fields show into the page itself.
pub fn flatten(doc: &mut Document, budget: &mut usize) -> Result<(), Error> {
    for id in page_ids(doc) {
        let annotations = array(
            doc,
            doc.get_dictionary(id).map_err(broken)?.get(b"Annots").ok(),
        );
        let mut kept = Vec::new();
        let mut drawn = Vec::new();
        for annotation in annotations {
            let dictionary = dictionary_of(doc, Some(&annotation));
            match appearance(doc, &dictionary) {
                Some(form) => drawn.push(form),
                None => kept.push(annotation),
            }
        }
        if drawn.is_empty() {
            continue;
        }
        pin(doc, &[id]);
        let mut resources = dictionary_of(doc, inherited(doc, id, b"Resources").as_ref());
        let mut xobjects = dictionary_of(doc, resources.get(b"XObject").ok());
        let mut page_content = b"q\n".to_vec();
        page_content.extend(content(doc, id, budget)?);
        page_content.extend_from_slice(b"\nQ\n");
        for (i, (form, [a, d, e, f])) in drawn.into_iter().enumerate() {
            if let Ok(stream) = doc.get_object_mut(form).and_then(Object::as_stream_mut) {
                stream.dict.set("Type", "XObject");
                stream.dict.set("Subtype", "Form");
            }
            xobjects.set(format!("WhirlA{i}"), form);
            page_content
                .extend(format!("q {a:.4} 0 0 {d:.4} {e:.2} {f:.2} cm /WhirlA{i} Do Q\n").bytes());
        }
        resources.set("XObject", xobjects);
        let stream = doc.add_object(Stream::new(Dictionary::new(), page_content));
        let page = doc.get_dictionary_mut(id).map_err(broken)?;
        page.set("Resources", resources);
        page.set("Contents", stream);
        page.set("Annots", kept);
    }
    Ok(())
}

/// Makes pages look grey by laying a colourless layer in "Saturation" blend mode over each.
/// ponytail: the colour data stays in the file; rewrite colour operators if that must go.
pub fn greyscale(doc: &mut Document, budget: &mut usize) -> Result<(), Error> {
    flatten(doc, budget)?;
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
        content.extend(self::content(doc, id, budget)?);
        content.extend_from_slice(b"\nQ q /WhirlGrey gs 0 g -20000 -20000 40000 40000 re f Q\n");
        let content = doc.add_object(Stream::new(Dictionary::new(), content));
        let page = doc.get_dictionary_mut(id).map_err(broken)?;
        page.set("Resources", resources);
        page.set("Contents", content);
    }
    Ok(())
}

/// Two or four pages on each sheet of A4. Links and form fields are left behind.
pub fn n_up(doc: &mut Document, each: usize, budget: &mut usize) -> Result<(), Error> {
    flatten(doc, budget)?;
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
            content(doc, id, budget)?,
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
    lay(doc, &sheets)
}

/// A new, smaller JPEG for an image of the PDF: (width, height, file).
pub type Shrink<'a> = dyn FnMut(&[u8]) -> Option<(u32, u32, Vec<u8>)> + 'a;

/// Recompresses the JPEG pictures and compresses every other stream.
pub fn compress(doc: &mut Document, shrink: &mut Shrink) {
    // Masks are tied to their picture by size and meaning, so they are not touched.
    let masks: HashSet<ObjectId> = doc
        .objects
        .values()
        .filter_map(|o| match o {
            Object::Dictionary(d) => Some(d),
            Object::Stream(s) => Some(&s.dict),
            _ => None,
        })
        .flat_map(|d| [b"SMask".as_slice(), b"Mask"].map(|k| d.get(k).ok()?.as_reference().ok()))
        .flatten()
        .collect();
    // Only grey and RGB can be written back as they were meant.
    let plain: HashSet<ObjectId> = doc
        .objects
        .iter()
        .filter_map(|(&id, o)| {
            let space = o.as_stream().ok()?.dict.get(b"ColorSpace").ok()?;
            let plain = match doc.dereference(space).ok()?.1 {
                Object::Name(n) => n == b"DeviceGray" || n == b"DeviceRGB",
                Object::Array(a) => {
                    a.first()?.as_name().ok()? == b"ICCBased"
                        && matches!(
                            doc.dereference(a.get(1)?)
                                .ok()?
                                .1
                                .as_stream()
                                .ok()?
                                .dict
                                .get(b"N")
                                .ok()?
                                .as_i64()
                                .ok()?,
                            1 | 3
                        )
                }
                _ => false,
            };
            plain.then_some(id)
        })
        .collect();
    for (id, object) in &mut doc.objects {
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
        if is(b"Subtype", b"Image")
            && jpeg
            && !stream.dict.has(b"Decode")
            && !cmyk
            && plain.contains(id)
            && !masks.contains(id)
        {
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
