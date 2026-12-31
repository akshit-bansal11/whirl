//! Every conversion through the public `run`, reopened by a second reader.

use std::io::Cursor;
use std::path::Path;

use super::img::Img;
use super::{icons, meta, png_of};
use crate::testing::Bench;

fn sample() -> Img {
    let mut img = Img::new(40, 20, [200, 30, 30, 255]);
    for y in 5..15 {
        for x in 10..30 {
            img.put(x, y, [30, 30, 200, 255]);
        }
    }
    img
}

fn png() -> Vec<u8> {
    png_of(&sample(), &[]).expect("sample PNG")
}

/// Width and height as read by a reader that did not write the file.
fn dimensions(path: &Path) -> (u32, u32) {
    let file = std::fs::read(path).expect("output");
    match path.extension().and_then(|e| e.to_str()) {
        Some("png") => {
            let reader = png::Decoder::new(Cursor::new(&file[..]))
                .read_info()
                .expect("PNG");
            (reader.info().width, reader.info().height)
        }
        Some("jpg") => {
            let j = meta::jpeg(&file).expect("JPG");
            (j.w, j.h)
        }
        Some("webp") => image_webp::WebPDecoder::new(Cursor::new(&file[..]))
            .expect("WEBP")
            .dimensions(),
        Some("gif") => {
            let reader = gif::DecodeOptions::new().read_info(&file[..]).expect("GIF");
            (reader.width().into(), reader.height().into())
        }
        Some("bmp") => {
            let n = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().expect("BMP"));
            // A negative height is a BMP stored from the top down.
            (n(18), n(22).cast_signed().unsigned_abs())
        }
        _ => {
            let (img, _) = super::system::decode(&file, true, 1 << 24).expect("picture");
            (img.w, img.h)
        }
    }
}

#[test]
fn every_format() {
    let bench = Bench::new(&[("a.png", &png())]);
    for to in ["jpg", "webp", "gif", "bmp", "tiff"] {
        let out = bench.run(to, None).expect(to);
        assert_eq!(dimensions(&out[0]), (40, 20), "{to}");
    }
    let ico = bench.run("ico", None).expect("ico");
    assert_eq!(dimensions(&ico[0]), (256, 256));
    let icns = bench.run("icns", None).expect("icns");
    let file = std::fs::read(&icns[0]).expect("icns");
    assert!(icons::icns_largest_png(&file).is_some());
}

#[test]
fn every_tool() {
    let bench = Bench::new(&[("a.png", &png())]);
    for (to, option, size) in [
        ("resize", "half", (20, 10)),
        ("resize", "double", (80, 40)),
        ("rotate", "r90", (20, 40)),
        ("rotate", "l180", (40, 20)),
        ("flip", "h", (40, 20)),
        ("grey", "", (40, 20)),
        ("trim", "", (20, 10)),
        ("clean", "", (40, 20)),
        ("compress", "kb200", (40, 20)),
    ] {
        let option = (!option.is_empty()).then_some(option);
        let out = bench.run(to, option).expect(to);
        assert_eq!(dimensions(&out[0]), size, "{to} {option:?}");
    }
}

#[test]
fn join_and_read_back_each_kind() {
    let bench = Bench::new(&[("a.png", &png()), ("b.png", &png())]);
    for (option, size) in [("down", (40, 40)), ("right", (80, 20)), ("long", (40, 40))] {
        let out = bench.run("join", Some(option)).expect(option);
        assert_eq!(dimensions(&out[0]), size);
    }
    for to in ["jpg", "webp", "gif", "bmp", "tiff", "ico", "icns"] {
        let made = bench.run(to, None).expect(to);
        let file = std::fs::read(&made[0]).expect("output");
        let again = Bench::new(&[(&format!("x.{to}"), &file)]);
        again.run("png", None).expect(to);
    }
}

#[test]
fn metadata_is_removed_without_recompressing() {
    let bench = Bench::new(&[("a.png", &png())]);
    let jpg = std::fs::read(&bench.run("jpg", None).expect("jpg")[0]).expect("jpg");
    let mut tagged = jpg[..2].to_vec();
    tagged.extend(*b"\xff\xfe\0\x08secret");
    tagged.extend_from_slice(&jpg[2..]);
    let bench = Bench::new(&[("a.jpg", &tagged)]);
    let out = bench.run("clean", None).expect("clean");
    let out = std::fs::read(&out[0]).expect("output");
    // ImageIO writes a little EXIF of its own, which goes too.
    assert_eq!(Some(out), meta::strip_jpeg(&jpg));
}

#[test]
fn broken_files_are_refused() {
    for name in ["a.png", "a.jpg", "a.gif", "a.icns", "a.svg", "a.webp"] {
        let bench = Bench::new(&[(name, b"not a picture")]);
        assert!(bench.run("bmp", None).is_err(), "{name}");
    }
}

/// A picture with many colours, like a photograph.
fn photo() -> Img {
    let mut img = Img::new(320, 240, [0, 0, 0, 255]);
    let mut seed = 1u32;
    for y in 0..240 {
        for x in 0..320 {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let noise = (seed >> 16) % 12;
            let r = (x * 255 / 320 + noise).min(255) as u8;
            let g = (y * 255 / 240 + noise).min(255) as u8;
            let b = ((x + y) * 255 / 560 + noise).min(255) as u8;
            img.put(x, y, [r, g, b, 255]);
        }
    }
    img
}

#[test]
fn lossy_webp_is_smaller_than_jpg() {
    let file = png_of(&photo(), &[]).expect("PNG");
    let mut bench = Bench::new(&[("p.png", &file)]);
    bench.values.insert("jpg.quality".into(), 85.into());
    let length = |to: &str, option: Option<&str>| {
        let out = bench.run(to, option).expect(to);
        assert_eq!(dimensions(&out[0]), (320, 240));
        std::fs::metadata(&out[0]).expect("output").len()
    };
    let jpg = length("jpg", None);
    let webp = length("webp", None);
    let lossless = length("webp", Some("lossless"));
    assert!(webp < jpg, "WEBP {webp}, JPG {jpg}");
    assert!(webp < lossless);
}

#[test]
fn jpeg_2000_tga_and_qoi_go_out_and_come_back() {
    let bench = Bench::new(&[("a.png", &png())]);
    for to in ["jp2", "tga", "qoi"] {
        let made = bench.run(to, None).expect(to);
        let file = std::fs::read(&made[0]).expect("output");
        let again = Bench::new(&[(&format!("x.{to}"), &file)]);
        let out = again.run("png", None).expect(to);
        assert_eq!(dimensions(&out[0]), (40, 20), "{to}");
    }
}

/// A 4 by 2 file of each kind that nothing here can write, made by hand.
fn rare_samples() -> Vec<(&'static str, Vec<u8>)> {
    let rgb = [200u8, 40, 40].repeat(8);
    let text = |head: &str, data: &[u8]| [head.as_bytes(), data].concat();

    let mut psd = b"8BPS\0\x01\0\0\0\0\0\0\0\x03\0\0\0\x02\0\0\0\x04\0\x08\0\x03".to_vec();
    psd.extend([0; 14]);
    psd.extend([120; 24]);

    let mut pcx = vec![0u8; 128];
    pcx[..4].copy_from_slice(&[10, 5, 1, 8]);
    pcx[8] = 3;
    pcx[10] = 1;
    pcx[65] = 3;
    pcx[66] = 4;
    // Two rows of three planes, each a run of four equal bytes.
    for _ in 0..2 {
        for value in [200, 40, 40] {
            pcx.extend([0xc4, value]);
        }
    }

    let mut dds = b"DDS ".to_vec();
    for v in [124, 0x100f, 2, 4, 16, 0, 0] {
        dds.extend(u32::to_le_bytes(v));
    }
    dds.extend([0; 44]);
    for v in [
        32,
        0x41,
        0,
        32,
        0x00ff_0000,
        0x0000_ff00,
        0x0000_00ff,
        0xff00_0000,
    ] {
        dds.extend(u32::to_le_bytes(v));
    }
    for v in [0x1000, 0, 0, 0, 0] {
        dds.extend(u32::to_le_bytes(v));
    }
    dds.extend([40, 40, 200, 255].repeat(8));

    let mut hdr = b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 2 +X 4\n".to_vec();
    hdr.extend([200, 40, 40, 128].repeat(8));

    let mut dpx = vec![0u8; 2048];
    dpx[..4].copy_from_slice(b"SDPX");
    dpx[4..8].copy_from_slice(&2048u32.to_be_bytes());
    dpx[8..12].copy_from_slice(b"V1.0");
    dpx[16..20].copy_from_slice(&2072u32.to_be_bytes());
    dpx[660..664].copy_from_slice(&u32::MAX.to_be_bytes());
    dpx[771] = 1;
    dpx[772..776].copy_from_slice(&4u32.to_be_bytes());
    dpx[776..780].copy_from_slice(&2u32.to_be_bytes());
    dpx[800] = 50;
    dpx[801] = 2;
    dpx[802] = 2;
    dpx[803] = 8;
    dpx[808..812].copy_from_slice(&2048u32.to_be_bytes());
    dpx.extend(&rgb);

    let mut exr = vec![0x76, 0x2f, 0x31, 0x01, 2, 0, 0, 0];
    let attribute = |exr: &mut Vec<u8>, name: &str, kind: &str, value: &[u8]| {
        exr.extend(name.bytes().chain([0]).chain(kind.bytes()).chain([0]));
        exr.extend((value.len() as u32).to_le_bytes());
        exr.extend_from_slice(value);
    };
    let mut channels = Vec::new();
    for name in *b"BGR" {
        // Half floats, sampled at every pixel.
        channels.extend([name, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0]);
    }
    channels.push(0);
    let window: Vec<u8> = [0i32, 0, 3, 1]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    attribute(&mut exr, "channels", "chlist", &channels);
    attribute(&mut exr, "compression", "compression", &[0]);
    attribute(&mut exr, "dataWindow", "box2i", &window);
    attribute(&mut exr, "displayWindow", "box2i", &window);
    attribute(&mut exr, "lineOrder", "lineOrder", &[0]);
    attribute(&mut exr, "pixelAspectRatio", "float", &1f32.to_le_bytes());
    attribute(&mut exr, "screenWindowCenter", "v2f", &[0; 8]);
    attribute(&mut exr, "screenWindowWidth", "float", &1f32.to_le_bytes());
    exr.push(0);
    let first = exr.len() as u64 + 16;
    for y in 0..2u64 {
        exr.extend((first + y * 32).to_le_bytes());
    }
    for y in 0..2u32 {
        exr.extend(y.to_le_bytes());
        exr.extend(24u32.to_le_bytes());
        exr.extend([0x00, 0x38].repeat(12));
    }

    vec![
        ("psd", psd),
        ("pcx", pcx),
        ("dds", dds),
        ("hdr", hdr),
        ("dpx", dpx),
        ("exr", exr),
        ("ppm", text("P6\n4 2\n255\n", &rgb)),
        ("pgm", text("P5\n4 2\n255\n", &[90; 8])),
        ("pbm", text("P4\n4 2\n", &[0xa0, 0x50])),
        ("pnm", text("P6\n4 2\n255\n", &rgb)),
    ]
}

#[test]
fn rare_formats_come_in() {
    let mut failed = Vec::new();
    for (ext, file) in rare_samples() {
        let bench = Bench::new(&[(&format!("a.{ext}"), &file)]);
        match bench.run("png", None) {
            Ok(out) => assert_eq!(dimensions(&out[0]), (4, 2), "{ext}"),
            Err(error) => failed.push((ext, error.0)),
        }
    }
    assert!(failed.is_empty(), "{failed:?}");
}

#[cfg(windows)]
#[test]
fn what_windows_itself_writes_comes_back() {
    use super::system::{Format, Options, encode};
    for (ext, format) in [("jxr", Format::Jxr), ("dds", Format::Dds)] {
        let options = Options {
            format,
            quality: 90,
            tiff: 0,
            dpi: 0.0,
            icc: &[],
            metadata: None,
        };
        let file = encode(&sample(), &options).expect(ext);
        let bench = Bench::new(&[(&format!("a.{ext}"), &file)]);
        let out = bench.run("png", None).expect(ext);
        assert_eq!(dimensions(&out[0]), (40, 20), "{ext}");
    }
}

#[test]
fn a_cursor_comes_in() {
    let mut cur = icons::ico(&[(
        32,
        super::icon_png(&Img::new(32, 32, [1, 2, 3, 255])).expect("PNG"),
    )]);
    // Type 2, and the hotspot where an icon has planes and bits.
    cur[2] = 2;
    cur[10..14].copy_from_slice(&[5, 0, 7, 0]);
    let bench = Bench::new(&[("a.cur", &cur)]);
    let out = bench.run("png", None).expect("cur");
    assert_eq!(dimensions(&out[0]), (32, 32));
}

#[cfg(windows)]
#[test]
fn a_missing_codec_is_named_and_leaves_nothing() {
    for (name, codec) in [
        ("a.heic", "HEVC"),
        ("a.avif", "AV1"),
        ("a.cr2", "Raw Image Extension"),
    ] {
        let bench = Bench::new(&[(name, b"not a picture")]);
        let error = bench.run("png", None).expect_err(name);
        assert!(error.0.contains(codec), "{name}: {}", error.0);
        assert_eq!(std::fs::read_dir(&bench.out).expect("folder").count(), 0);
    }
}

#[test]
fn a_disguised_file_is_refused() {
    let playlists: [&[u8]; 3] = [
        b"ffconcat version 1.0\nfile other.png\n",
        b"#EXTM3U\n#EXTINF:1,\nother.mp4\n",
        b"\0\0\0\x20ftypisom\0\0\x02\0isomiso2avc1mp41\0\0\0\x08free",
    ];
    for content in playlists {
        for name in ["a.psd", "a.dds", "a.tga"] {
            let bench = Bench::new(&[(name, content)]);
            assert!(bench.run("png", None).is_err(), "{name}");
            assert_eq!(std::fs::read_dir(&bench.out).expect("folder").count(), 0);
        }
    }
}

#[test]
fn a_percent_in_a_name_is_only_a_letter() {
    let tga = |colour: [u8; 4]| {
        let png = png_of(&Img::new(4, 2, colour), &[]).expect("PNG");
        let bench = Bench::new(&[("a.png", &png)]);
        std::fs::read(&bench.run("tga", None).expect("tga")[0]).expect("output")
    };
    let (red, blue) = (tga([255, 0, 0, 255]), tga([0, 0, 255, 255]));
    let bench = Bench::new(&[("100%03d.tga", &red), ("100001.tga", &blue)]);
    let out = bench.run("png", None).expect("png");
    for (path, colour) in out.iter().zip([[255, 0, 0, 255], [0, 0, 255, 255]]) {
        let file = std::fs::read(path).expect("output");
        let (img, _) = super::system::decode(&file, false, 100).expect("PNG");
        assert_eq!(img.get(0, 0), colour, "{}", path.display());
    }
}

#[test]
fn an_opaque_square_makes_icons_windows_opens() {
    let png = png_of(&Img::new(64, 64, [9, 9, 9, 255]), &[]).expect("PNG");
    let bench = Bench::new(&[("a.png", &png)]);
    for to in ["ico", "icns"] {
        let made = bench.run(to, None).expect(to);
        let file = std::fs::read(&made[0]).expect("output");
        let again = Bench::new(&[(&format!("x.{to}"), &file)]);
        again.run("png", None).expect(to);
    }
}

#[test]
fn a_moving_jxl_keeps_its_frames() {
    let file: &[u8] = include_bytes!("testdata/animation_spline.jxl");
    let bench = Bench::new(&[("a.jxl", file)]);
    let out = bench.run("gif", None).expect("gif");
    let out = std::fs::read(&out[0]).expect("output");
    let frames = super::anim::read_gif(&out, 1 << 24).expect("GIF");
    assert!(frames.len() > 1);
    bench.run("jpg", None).expect("jpg");
}

/// A TIFF of two grey pages, one pixel each.
#[cfg(windows)]
fn two_page_tiff() -> Vec<u8> {
    let mut out = b"II*\0\x08\0\0\0".to_vec();
    const ENTRIES: usize = 9;
    const SIZE: usize = 2 + ENTRIES * 12 + 4;
    for page in 0..2 {
        let data = 8 + 2 * SIZE + page;
        let next = if page == 0 { 8 + SIZE } else { 0 };
        out.extend((ENTRIES as u16).to_le_bytes());
        for (tag, value) in [
            (256u16, 1u32),
            (257, 1),
            (258, 8),
            (259, 1),
            (262, 1),
            (273, data as u32),
            (277, 1),
            (278, 1),
            (279, 1),
        ] {
            out.extend(tag.to_le_bytes());
            out.extend(4u16.to_le_bytes());
            out.extend(1u32.to_le_bytes());
            out.extend(value.to_le_bytes());
        }
        out.extend((next as u32).to_le_bytes());
    }
    out.extend([10, 200]);
    out
}

#[cfg(windows)]
#[test]
fn every_page_of_a_tiff() {
    let bench = Bench::new(&[("a.tiff", &two_page_tiff())]);
    assert_eq!(bench.run("png", None).expect("png").len(), 2);
    let pdf = bench.run("pdf", None).expect("pdf");
    let doc = lopdf::Document::load(&pdf[0]).expect("PDF");
    assert_eq!(doc.get_pages().len(), 2);
    for tool in ["grey", "clean", "trim"] {
        assert!(bench.run(tool, None).is_err(), "{tool}");
    }
}

#[test]
fn animations_are_never_cut_down_without_a_word() {
    let frames: Vec<super::anim::Frame> = [[255, 0, 0, 255], [0, 0, 255, 255]]
        .map(|c| super::anim::Frame {
            img: Img::new(8, 8, c),
            delay_ms: 100,
        })
        .into();
    let apng = super::anim::write_apng(&frames).expect("APNG");
    let bench = Bench::new(&[("a.png", &apng)]);
    for to in ["jpg", "bmp", "pdf", "trim", "compress"] {
        assert!(bench.run(to, None).is_err(), "{to}");
    }
    let webp = bench.run("webp", None).expect("webp");
    let webp = std::fs::read(&webp[0]).expect("output");
    let bench = Bench::new(&[("a.webp", &webp)]);
    let gif = bench.run("gif", None).expect("gif");
    let gif = std::fs::read(&gif[0]).expect("output");
    assert_eq!(super::anim::read_gif(&gif, 100).expect("GIF").len(), 2);
    assert!(bench.run("jpg", None).is_err());
    let offers = super::offers(&[crate::Kind::new("gif")], 1);
    let jpg = offers.iter().find(|o| o.id == "jpg").expect("JPG");
    assert_eq!(jpg.options[0].label, "First frame");
}

#[test]
fn remove_info_drops_what_follows_a_jpg() {
    let png = png();
    let bench = Bench::new(&[("a.png", &png)]);
    let jpg = std::fs::read(&bench.run("jpg", None).expect("jpg")[0]).expect("jpg");
    let mut tagged = jpg;
    tagged.extend(*b"PLANTEDMARK");
    let bench = Bench::new(&[("a.jpg", &tagged)]);
    let out = bench.run("clean", None).expect("clean");
    let out = std::fs::read(&out[0]).expect("output");
    assert!(!out.windows(11).any(|w| w == b"PLANTEDMARK"));
}
