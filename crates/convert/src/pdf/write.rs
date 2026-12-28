//! A small PDF writer: one picture on each page.

use std::io::Write as _;

/// The pixels of a page picture.
pub enum Data {
    /// A whole JPEG file of 1 or 3 components, embedded as it is.
    Jpeg { file: Vec<u8>, components: u8 },
    /// Raw RGB, with the alpha channel when the picture has one.
    Rgb {
        rgb: Vec<u8>,
        alpha: Option<Vec<u8>>,
    },
}

pub struct Picture {
    pub w: u32,
    pub h: u32,
    pub data: Data,
    /// Colour profile, empty for none.
    pub icc: Vec<u8>,
    /// EXIF orientation: how the stored pixels are to be turned.
    pub orientation: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Paper {
    /// The page is as large as the picture at 96 DPI, plus the margin.
    #[default]
    Fit,
    A4,
    Letter,
}

/// Page size and the box of the picture, in points: (page w, page h, x, y, w, h).
fn layout(picture: &Picture, paper: Paper, margin: f32) -> (f32, f32, f32, f32, f32, f32) {
    let (mut w, mut h) = (picture.w as f32 * 0.75, picture.h as f32 * 0.75);
    if picture.orientation > 4 {
        std::mem::swap(&mut w, &mut h);
    }
    let (mut pw, mut ph): (f32, f32) = match paper {
        Paper::Fit => {
            return (w + 2.0 * margin, h + 2.0 * margin, margin, margin, w, h);
        }
        Paper::A4 => (595.0, 842.0),
        Paper::Letter => (612.0, 792.0),
    };
    if w > h {
        std::mem::swap(&mut pw, &mut ph);
    }
    let margin = margin.min(pw.min(ph) / 3.0);
    let scale = ((pw - 2.0 * margin) / w).min((ph - 2.0 * margin) / h);
    let (w, h) = (w * scale, h * scale);
    (pw, ph, (pw - w) / 2.0, (ph - h) / 2.0, w, h)
}

fn matrix(orientation: u8, x: f32, y: f32, w: f32, h: f32) -> [f32; 6] {
    match orientation {
        2 => [-w, 0.0, 0.0, h, x + w, y],
        3 => [-w, 0.0, 0.0, -h, x + w, y + h],
        4 => [w, 0.0, 0.0, -h, x, y + h],
        5 => [0.0, -h, -w, 0.0, x + w, y + h],
        6 => [0.0, -h, w, 0.0, x, y + h],
        7 => [0.0, h, w, 0.0, x, y],
        8 => [0.0, h, -w, 0.0, x + w, y],
        _ => [w, 0.0, 0.0, h, x, y],
    }
}

struct Out {
    bytes: Vec<u8>,
    offsets: Vec<usize>,
}

impl Out {
    fn begin(&mut self, id: usize) {
        self.offsets[id - 1] = self.bytes.len();
        let _ = writeln!(self.bytes, "{id} 0 obj");
    }

    fn object(&mut self, id: usize, body: &str) {
        self.begin(id);
        let _ = writeln!(self.bytes, "{body}\nendobj");
    }

    fn stream(&mut self, id: usize, dict: &str, data: &[u8]) {
        self.begin(id);
        let _ = write!(self.bytes, "<< {dict} /Length {} >>\nstream\n", data.len());
        self.bytes.extend_from_slice(data);
        self.bytes.extend_from_slice(b"\nendstream\nendobj\n");
    }
}

fn deflate(data: &[u8]) -> Vec<u8> {
    miniz_oxide::deflate::compress_to_vec_zlib(data, 6)
}

/// A whole PDF with one page for each picture.
pub fn pdf(pictures: &[Picture], paper: Paper, margin: f32) -> Vec<u8> {
    // Objects 1 and 2 are the catalog and page tree; each page then has five.
    const EACH: usize = 5;
    let count = 2 + EACH * pictures.len();
    let mut out = Out {
        bytes: b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n".to_vec(),
        offsets: vec![0; count],
    };
    let kids: Vec<String> = (0..pictures.len())
        .map(|i| format!("{} 0 R", 3 + EACH * i))
        .collect();
    out.object(1, "<< /Type /Catalog /Pages 2 0 R >>");
    out.object(
        2,
        &format!(
            "<< /Type /Pages /Count {} /Kids [{}] >>",
            pictures.len(),
            kids.join(" ")
        ),
    );
    for (i, p) in pictures.iter().enumerate() {
        let page = 3 + EACH * i;
        let (content, image, mask, profile) = (page + 1, page + 2, page + 3, page + 4);
        let (pw, ph, x, y, w, h) = layout(p, paper, margin);
        out.object(
            page,
            &format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {pw:.2} {ph:.2}] /Contents {content} 0 R /Resources << /XObject << /P {image} 0 R >> >> >>"
            ),
        );
        let m = matrix(p.orientation, x, y, w, h).map(|v| format!("{v:.2}"));
        out.stream(
            content,
            "",
            format!("q {} cm /P Do Q", m.join(" ")).as_bytes(),
        );

        let components = match &p.data {
            Data::Jpeg { components, .. } => *components,
            Data::Rgb { .. } => 3,
        };
        let device = if components == 1 {
            "/DeviceGray"
        } else {
            "/DeviceRGB"
        };
        let space = if p.icc.is_empty() {
            out.object(profile, "null");
            device.to_owned()
        } else {
            out.stream(
                profile,
                &format!("/N {components} /Alternate {device} /Filter /FlateDecode"),
                &deflate(&p.icc),
            );
            format!("[/ICCBased {profile} 0 R]")
        };
        let base = format!(
            "/Type /XObject /Subtype /Image /Width {} /Height {} /BitsPerComponent 8",
            p.w, p.h
        );
        match &p.data {
            Data::Jpeg { file, .. } => {
                out.object(mask, "null");
                out.stream(
                    image,
                    &format!("{base} /ColorSpace {space} /Filter /DCTDecode"),
                    file,
                );
            }
            Data::Rgb { rgb, alpha } => {
                let smask = match alpha {
                    Some(a) => {
                        out.stream(
                            mask,
                            &format!("{base} /ColorSpace /DeviceGray /Filter /FlateDecode"),
                            &deflate(a),
                        );
                        format!("/SMask {mask} 0 R")
                    }
                    None => {
                        out.object(mask, "null");
                        String::new()
                    }
                };
                out.stream(
                    image,
                    &format!("{base} /ColorSpace {space} /Filter /FlateDecode {smask}"),
                    &deflate(rgb),
                );
            }
        }
    }
    let xref = out.bytes.len();
    let _ = write!(out.bytes, "xref\n0 {}\n0000000000 65535 f \n", count + 1);
    for offset in &out.offsets {
        let _ = writeln!(out.bytes, "{offset:010} 00000 n ");
    }
    let _ = write!(
        out.bytes,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        count + 1
    );
    out.bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(orientation: u8) -> Picture {
        Picture {
            w: 40,
            h: 20,
            data: Data::Rgb {
                rgb: vec![10; 40 * 20 * 3],
                alpha: Some(vec![200; 40 * 20]),
            },
            icc: Vec::new(),
            orientation,
        }
    }

    #[test]
    fn a_second_reader_opens_it() {
        let file = pdf(&[picture(1), picture(6)], Paper::Fit, 10.0);
        let doc = lopdf::Document::load_mem(&file).unwrap();
        assert_eq!(doc.get_pages().len(), 2);
        assert_eq!(layout(&picture(6), Paper::Fit, 10.0).0, 35.0);
        let (pw, ph, ..) = layout(&picture(1), Paper::A4, 0.0);
        assert_eq!((pw, ph), (842.0, 595.0));
    }
}
