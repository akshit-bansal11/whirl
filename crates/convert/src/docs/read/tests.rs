use super::*;
use crate::docs::write;

#[test]
fn every_copy_of_a_picture_counts() {
    let book = format!(
        "<FictionBook><body><section>{}</section></body><binary id=\"p\">{}</binary></FictionBook>",
        "<image href=\"#p\"/>".repeat(10),
        base64::encode(&[7; 300])
    );
    assert!(fb2_within(book.as_bytes(), 3000).is_ok());
    assert!(fb2_within(book.as_bytes(), 2999).is_err());
    let pictures = HashMap::from([("p".to_string(), vec![7; 300])]);
    let mut html = "cid:p ".repeat(10);
    assert!(inline_cids(&mut html.clone(), &pictures, 3999).is_err());
    assert!(inline_cids(&mut html, &pictures, 4000).is_ok());
}

#[test]
fn rtf_reads_the_code_pages_it_names() {
    for (source, wanted) in [
        (&b"{\\rtf1\\ansi\\ansicpg1251 \\'cf\\'f0}"[..], "Пр"),
        (
            &b"{\\rtf1\\ansi\\ansicpg1252\\deff0{\\fonttbl{\\f0 A;}{\\f1\\fcharset161 B;}{\\f2\\fcharset128 C;}}\\'e9 \\f1 \\'e1 \\f2 \\'82\\'a0\\plain  \\'e9}"[..],
            "é α あ é",
        ),
    ] {
        let text = write::txt(&rtf(source).expect("rtf"));
        assert_eq!(text.trim(), wanted);
    }
}
