#[test]
fn fb2_never_panics_on_junk() {
    let mut seed = 0x1234_5678u32;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed
    };
    let samples: &[&[u8]] = &[
        b"<?xml version=\"1.0\"?><FictionBook><body><section><p>",
        b"\xff\xfe\x00broken",
        b"<FictionBook>",
        b"<FictionBook><description><title>x</title></description><body><section>",
    ];
    for s in samples {
        let _ = texet_document_formats::parse(s, texet_document_formats::Format::Fb2);
    }
    for _ in 0..2000 {
        let n = (next() % 400) as usize;
        let mut buf = vec![0u8; n];
        for b in buf.iter_mut() {
            *b = (next() % 256) as u8;
        }
        let _ = texet_document_formats::parse(&buf, texet_document_formats::Format::Fb2);
        let _ = texet_document_formats::parse(&buf, texet_document_formats::Format::Epub);
    }
}
