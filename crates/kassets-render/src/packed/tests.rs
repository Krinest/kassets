use super::*;

/// The file of a picture whose pixels are all different.
fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().unwrap();
    let rgba: Vec<u8> = (0..width * height * 4)
        .map(|at| (at ^ (at >> 7)) as u8)
        .collect();
    writer.write_image_data(&rgba).unwrap();
    writer.finish().unwrap();
    bytes
}

#[test]
fn pixels_that_were_let_go_come_back_the_same() {
    let bytes = Arc::new(png(200, 90));
    let header = pixels::header(&bytes, false).unwrap();
    let packed = |(kind, longest): (Kind, u32)| {
        let file = InFile {
            bytes: bytes.clone(),
            header,
            longest,
        };
        let rgba = pixels::decode(&bytes, &header).unwrap();
        Packed::of(file, rgba, kind)
    };
    let kinds = [
        (Kind::Plain, u32::MAX),
        (Kind::Color, u32::MAX),
        (Kind::ColorAndOpacity, 64),
    ];
    let pictures = kinds.map(packed);
    assert_eq!((pictures[0].width, pictures[0].height), (200, 90));
    assert_eq!((pictures[2].width, pictures[2].height), (50, 22));
    assert_eq!(pictures[0].first_level(100), (1, (100, 45)));
    let before = pictures.each_ref().map(|picture| picture.there().unwrap());

    // One of them is still there.
    for picture in &pictures[1..] {
        assert!(picture.decoded() > 0);
        assert!(picture.let_go().is_some() && picture.let_go().is_none());
        assert_eq!(picture.decoded(), 0);
        assert_eq!(picture.packed(), bytes.len() as u64);
    }
    let again = pixels_of(&pictures.each_ref(), &|| true);
    let again = again.unwrap_or_else(|_| panic!("they are not decoded"));
    assert_eq!(again.len(), before.len());
    for (again, before) in again.iter().zip(&before) {
        assert_eq!(again.kind, before.kind);
        assert_eq!((again.width, again.height), (before.width, before.height));
        assert!(again.levels == before.levels, "{:?}", again.kind);
    }
    // They are for the card.
    assert_eq!(pictures[1].decoded(), 0);
}

#[test]
fn a_picture_without_a_file_stays() {
    let picture = Packed::made(Pixels::checker());
    assert!(picture.let_go().is_none());
    assert!(picture.decoded() > 0 && picture.packed() == 0);
}
