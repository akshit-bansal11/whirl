//! Reading and writing the ZIP packages that office and e-book files are made of.

use std::io::{Cursor, Read, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// The most one part may unpack to, and all parts of one file together.
const MAX_PART: u64 = 256 << 20;

pub struct Pack {
    zip: ZipArchive<Cursor<Vec<u8>>>,
    spent: u64,
}

impl Pack {
    pub fn open(bytes: Vec<u8>) -> Result<Self, String> {
        let zip = ZipArchive::new(Cursor::new(bytes)).map_err(|_| "the file is damaged")?;
        Ok(Self { zip, spent: 0 })
    }

    pub fn names(&self) -> Vec<String> {
        self.zip
            .file_names()
            .filter_map(Result::ok)
            .map(|n| n.into_owned())
            .collect()
    }

    /// Counts the bytes really unpacked, not the size the file claims.
    pub fn read(&mut self, name: &str) -> Result<Vec<u8>, String> {
        let part = self.zip.by_name(name).map_err(|_| "a part is missing")?;
        let mut out = Vec::new();
        let left = MAX_PART.saturating_sub(self.spent);
        part.take(left + 1)
            .read_to_end(&mut out)
            .map_err(|_| "the file is damaged")?;
        self.spent += out.len() as u64;
        if out.len() as u64 > left {
            return Err("the file unpacks to too much".into());
        }
        Ok(out)
    }

    pub fn xml(&mut self, name: &str) -> Result<super::xml::Elem, String> {
        super::xml::parse(&super::text::decode(&self.read(name)?))
    }
}

/// A package from its parts. `mimetype` is stored uncompressed, as ODF and EPUB ask.
pub fn pack(parts: &[(&str, &[u8])]) -> Result<Vec<u8>, String> {
    let fail = |_| "the file could not be written".to_string();
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in parts {
        let method = if *name == "mimetype" {
            CompressionMethod::Stored
        } else {
            CompressionMethod::Deflated
        };
        let options = SimpleFileOptions::default().compression_method(method);
        zip.start_file(*name, options).map_err(fail)?;
        zip.write_all(data)
            .map_err(|_| "the file could not be written")?;
    }
    Ok(zip.finish().map_err(fail)?.into_inner())
}
