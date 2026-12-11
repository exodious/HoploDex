//! What rewriting a picked photo does with unusual files (040 FR-013, FR-017,
//! FR-018, FR-023).

use std::io::Cursor;

use crate::support;

use hoplodex_lib::commands::firearms::ops as firearm_ops;
use hoplodex_lib::commands::photos::ops as photo_ops;
use hoplodex_lib::models::record::RecordRef;
use image::codecs::jpeg::JpegEncoder;
use image::{ColorType, ExtendedColorType, ImageDecoder, ImageEncoder, ImageReader, Rgb, RgbImage};
use support::TestDb;

/// What a database with these answers stores of `file`.
fn stored(size: &str, details: &str, file: &[u8]) -> Vec<u8> {
    let db = TestDb::new();
    let input = support::firearm("Glock", "19", "PR-1");
    let owner =
        RecordRef::Firearm(firearm_ops::create_firearm(&db.conn, &input, false, None).unwrap().id);
    db.conn
        .execute(
            "UPDATE collection_settings SET photo_size = ?1, photo_details = ?2",
            (size, details),
        )
        .unwrap();
    let photo = photo_ops::add_photo(&db.conn, owner, file, "photo.jpg").unwrap();
    photo_ops::get_photo(&db.conn, photo.id).unwrap().original_bytes
}

fn noise(width: u32, height: u32) -> RgbImage {
    let mut state = 7_u32;
    RgbImage::from_fn(width, height, |_, _| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let [r, g, b, _] = state.to_le_bytes();
        Rgb([r, g, b])
    })
}

fn count(bytes: &[u8], needle: &[u8]) -> usize {
    bytes.windows(needle.len()).filter(|w| *w == needle).count()
}

/// A PNG wider than a smaller copy, with 300 compressed XMP blocks that inflate
/// to 600 KiB each, between two compressed captions.
fn png_of_long_text() -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, 3300, 40);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    let mut text = |keyword: &str, value: String| {
        let chunk = png::text_metadata::ZTXtChunk::new(keyword, value);
        writer.write_text_chunk(&chunk).unwrap();
    };
    text("Author", "EARLYCAPTION".into());
    for _ in 0..300 {
        text("XML:com.adobe.xmp", " ".repeat(600 * 1024));
    }
    text("Title", "LATECAPTION".into());
    writer.write_image_data(noise(3300, 40).as_raw()).unwrap();
    writer.finish().unwrap();
    out
}

/// 040 FR-023.
#[test]
fn compressed_png_text_past_the_budget_is_removed() {
    let file = png_of_long_text();
    assert_eq!(count(&file, b"zTXt"), 302);

    // The first caption and the first block fit; no later block does.
    let kept = stored("full", "remove_location", &file);
    assert_eq!(count(&kept, b"zTXt"), 3, "two captions and the one block that fits");
    assert_eq!(count(&kept, b"XML:com.adobe.xmp"), 1);

    let copy = stored("smaller", "keep", &file);
    assert_eq!(count(&copy, b"EARLYCAPTION"), 1);
    assert_eq!(count(&copy, b"LATECAPTION"), 0);

    assert_eq!(stored("full", "keep", &file), file);
}

/// A JPEG whose multi-picture index (CIPA DC-007) lists one further picture
/// where there is none.
fn jpeg_with_a_stale_index() -> Vec<u8> {
    let mut mp = b"MPF\0MM\0*\0\0\0\x08\0\x01".to_vec();
    mp.extend([0xB0, 0x02, 0, 7, 0, 0, 0, 32, 0, 0, 0, 26]);
    mp.extend([0; 4]);
    mp.extend([0; 16]);
    for word in [0_u32, 5_000, 900_000, 0] {
        mp.extend(word.to_be_bytes());
    }
    let mut plain = Vec::new();
    JpegEncoder::new(&mut plain).encode_image(&noise(16, 16)).unwrap();
    let length = u16::try_from(mp.len() + 2).unwrap().to_be_bytes();
    [&plain[..2], &[0xFF, 0xE2], &length, &mp, &plain[2..]].concat()
}

/// 040 FR-018.
#[test]
fn keep_all_leaves_an_index_that_points_nowhere_as_it_is() {
    let file = jpeg_with_a_stale_index();
    assert_eq!(stored("full", "keep", &file), file);
}

/// 040 FR-013: a gray profile stays on a gray picture.
#[test]
fn a_smaller_copy_of_a_gray_photo_is_gray() {
    let gray = image::DynamicImage::ImageRgb8(noise(3300, 40)).into_luma8();
    let profile = b"0123456789abcdefGRAYrest".to_vec();
    let mut file = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut file, 100);
    encoder.set_icc_profile(profile.clone()).unwrap();
    encoder.write_image(gray.as_raw(), 3300, 40, ExtendedColorType::L8).unwrap();

    let copy = stored("smaller", "keep", &file);
    let mut decoder =
        ImageReader::new(Cursor::new(&copy)).with_guessed_format().unwrap().into_decoder().unwrap();
    assert_eq!(decoder.dimensions().0, 3200);
    assert_eq!(decoder.color_type(), ColorType::L8);
    assert_eq!(decoder.icc_profile().unwrap(), Some(profile));
}

/// 040 FR-018.
#[test]
fn a_smaller_copy_carries_a_jpegs_comments_in_one_block() {
    let comment = |text: &[u8]| {
        let length = u16::try_from(text.len() + 2).unwrap().to_be_bytes();
        [&[0xFF, 0xFE][..], &length, text].concat()
    };
    let mut plain = Vec::new();
    JpegEncoder::new_with_quality(&mut plain, 100).encode_image(&noise(3300, 40)).unwrap();
    let long = [b'x'; 65_533];
    let file = [&plain[..2], &comment(b"FIRSTCOMMENT"), &comment(&long), &plain[2..]].concat();
    // Both, the second cut where one block is full.
    let mut joined = [&b"FIRSTCOMMENT\n"[..], &long].concat();
    joined.truncate(65_533);

    for details in ["keep", "remove_location"] {
        let copy = stored("smaller", details, &file);
        assert!(copy.len() < file.len(), "{details}");
        assert_eq!(count(&copy, &[0xFF, 0xFE]), 1, "{details}");
        assert_eq!(count(&copy, &comment(&joined)), 1, "{details}");
    }
    assert_eq!(count(&stored("smaller", "remove", &file), &[0xFF, 0xFE]), 0);
}

fn segment(marker: u8, payload: &[u8]) -> Vec<u8> {
    let length = u16::try_from(payload.len() + 2).unwrap().to_be_bytes();
    [&[0xFF, marker][..], &length, payload].concat()
}

/// Camera data whose embedded preview, of `segments`, is said to be `length`
/// long.
fn camera_data_with_preview(segments: &[u8], length: u32) -> Vec<u8> {
    // An empty first directory, then the preview's, with its offset and length.
    let mut tiff = b"MM\0*\0\0\0\x08\0\0\0\0\0\x0E\0\x02".to_vec();
    for (tag, value) in [(0x0201_u16, 44_u32), (0x0202, length)] {
        tiff.extend(tag.to_be_bytes());
        tiff.extend([0, 4, 0, 0, 0, 1]);
        tiff.extend(value.to_be_bytes());
    }
    tiff.extend([0; 4]);
    tiff.extend([&[0xFF, 0xD8][..], segments, &[0xFF, 0xD9]].concat());
    tiff
}

/// Camera data whose embedded preview says it is far longer than what is there,
/// the preview holding its own XMP location.
fn jpeg_with_an_overlong_preview() -> Vec<u8> {
    let packet = b"http://ns.adobe.com/xap/1.0/\0<x:xmpmeta xmlns:x=\"adobe:ns:meta/\" \
        xmlns:exif=\"http://ns.adobe.com/exif/1.0/\" exif:GPSLatitude=\"PREVIEWPLACE\"/>";
    let tiff = camera_data_with_preview(&segment(0xE1, packet), 100_000);
    let mut plain = Vec::new();
    JpegEncoder::new_with_quality(&mut plain, 100).encode_image(&noise(3300, 40)).unwrap();
    let exif = segment(0xE1, &[&b"Exif\0\0"[..], &tiff].concat());
    [&plain[..2], &exif, &plain[2..]].concat()
}

/// 040 SC-002.
#[test]
fn a_preview_longer_than_it_says_still_loses_its_location() {
    let file = jpeg_with_an_overlong_preview();
    assert_eq!(count(&file, b"PREVIEWPLACE"), 1);
    for size in ["full", "smaller"] {
        let kept = stored(size, "remove_location", &file);
        assert_eq!(count(&kept, b"PREVIEWPLACE"), 0, "{size}");
    }
}

/// 040 FR-017, SC-002: a preview's IPTC and extended XMP, in camera data held
/// directly, in a Photoshop resource or in a PNG's hex profile.
#[test]
fn a_previews_iptc_and_extended_xmp_lose_their_location() {
    // A Photoshop block holding one resource.
    let photoshop = |id: u16, data: &[u8]| {
        let length = u32::try_from(data.len()).unwrap().to_be_bytes();
        let pad = &[0][..data.len() % 2];
        [b"Photoshop 3.0\x008BIM", &id.to_be_bytes()[..], &[0, 0], &length, data, pad].concat()
    };
    let iptc = photoshop(0x0404, b"\x1c\x02\x5a\0\x09IPTCPLACE");
    let packet = b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\" \
        xmlns:exif=\"http://ns.adobe.com/exif/1.0/\" exif:GPSLatitude=\"EXTENDEDPLACE\"/>";
    let length = u32::try_from(packet.len()).unwrap().to_be_bytes();
    let extended =
        [&b"http://ns.adobe.com/xmp/extension/\0"[..], &[b'A'; 32], &length, &[0; 4], packet]
            .concat();
    let preview = [segment(0xED, &iptc), segment(0xE1, &extended)].concat();
    let tiff = camera_data_with_preview(&preview, u32::try_from(preview.len() + 4).unwrap());
    let exif = [&b"Exif\0\0"[..], &tiff].concat();

    let mut plain = Vec::new();
    JpegEncoder::new(&mut plain).encode_image(&noise(16, 16)).unwrap();
    let jpeg = |inserted: Vec<u8>| [&plain[..2], &inserted, &plain[2..]].concat();
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let profile = format!("Raw profile type exif\0\nexif\n{}\n{}\n", exif.len(), hex(&exif));

    for (file, in_hex) in [
        (jpeg(segment(0xE1, &exif)), false),
        (jpeg(segment(0xED, &photoshop(0x0422, &tiff))), false),
        (png_with_chunk(*b"tEXt", profile.as_bytes()), true),
    ] {
        let kept = stored("full", "remove_location", &file);
        for place in ["IPTCPLACE", "EXTENDEDPLACE"] {
            let needle = if in_hex { hex(place.as_bytes()) } else { place.into() };
            assert_eq!(count(&file, needle.as_bytes()), 1, "{place}");
            assert_eq!(count(&kept, needle.as_bytes()), 0, "{place}");
        }
    }
}

/// 040 FR-013, FR-021: over 64 megapixels the pixels are decoded from a copy
/// without the camera data and the profile, which still apply.
#[test]
fn a_very_large_baseline_jpeg_is_stored_upright_with_its_profile() {
    let profile = b"0123456789abcdefGRAYrest".to_vec();
    let mut plain = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut plain, 100);
    encoder.set_icc_profile(profile.clone()).unwrap();
    encoder.write_image(&vec![128; 16_000 * 4_200], 16_000, 4_200, ExtendedColorType::L8).unwrap();
    // Camera data holding only orientation 6: turn a quarter clockwise.
    let exif =
        b"\xFF\xE1\0\x22Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
    let file = [&plain[..2], exif, &plain[2..]].concat();

    let db = TestDb::new();
    let input = support::firearm("Glock", "19", "PR-2");
    let owner =
        RecordRef::Firearm(firearm_ops::create_firearm(&db.conn, &input, false, None).unwrap().id);
    db.conn
        .execute(
            "UPDATE collection_settings SET photo_size = 'smaller', photo_details = 'keep'",
            [],
        )
        .unwrap();
    let photo = photo_ops::add_photo(&db.conn, owner, &file, "large.jpg").unwrap();

    let copy = photo_ops::get_photo(&db.conn, photo.id).unwrap().original_bytes;
    let mut decoder =
        ImageReader::new(Cursor::new(&copy)).with_guessed_format().unwrap().into_decoder().unwrap();
    assert_eq!(decoder.dimensions(), (840, 3200));
    assert_eq!(decoder.icc_profile().unwrap(), Some(profile));
    let thumbnail =
        image::load_from_memory(&photo_ops::get_photo_thumbnail(&db.conn, photo.id).unwrap())
            .unwrap();
    assert!(thumbnail.height() > thumbnail.width());
}

/// A small PNG with one more chunk.
fn png_with_chunk(kind: [u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, 8, 8);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_chunk(png::chunk::ChunkType(kind), data).unwrap();
    writer.write_image_data(noise(8, 8).as_raw()).unwrap();
    writer.finish().unwrap();
    out
}

/// Camera data whose directory at 8, or whose location directory, has 100
/// values that are all the same 1000 bytes.
fn camera_data_with_shared_values(in_location_directory: bool) -> Vec<u8> {
    let entry = |tag: u16, kind: u16, count: u32, value: u32| {
        let mut out = [tag.to_be_bytes(), kind.to_be_bytes()].concat();
        out.extend(count.to_be_bytes());
        out.extend(value.to_be_bytes());
        out
    };
    let mut tiff = b"MM\0*\0\0\0\x08".to_vec();
    let mut tag = 700;
    if in_location_directory {
        tiff.extend([0, 1]);
        tiff.extend(entry(0x8825, 4, 1, 26));
        tiff.extend([0; 4]);
        tag = 2;
    }
    let value = u32::try_from(tiff.len() + 2 + 100 * 12 + 4).unwrap();
    tiff.extend(100_u16.to_be_bytes());
    for _ in 0..100 {
        tiff.extend(entry(tag, 1, 1000, value));
    }
    tiff.extend([0; 4]);
    tiff.extend([b' '; 1000]);
    tiff
}

/// 040 FR-024.
#[test]
fn camera_data_pointing_at_the_same_bytes_over_and_over_is_refused() {
    for in_location_directory in [false, true] {
        let file = png_with_chunk(*b"eXIf", &camera_data_with_shared_values(in_location_directory));
        let db = TestDb::new();
        let input = support::firearm("Glock", "19", "PR-3");
        let owner = RecordRef::Firearm(
            firearm_ops::create_firearm(&db.conn, &input, false, None).unwrap().id,
        );
        db.conn
            .execute(
                "UPDATE collection_settings
                 SET photo_size = 'full', photo_details = 'remove_location'",
                [],
            )
            .unwrap();
        let refused = photo_ops::add_photo(&db.conn, owner, &file, "photo.png").unwrap_err();
        assert_eq!(
            refused.message,
            "photo.png: HoploDex couldn't remove the details saved inside this photo, so it wasn't added.",
            "{in_location_directory}"
        );
    }
}

/// 040 FR-017, SC-002.
#[test]
fn content_credentials_are_removed_with_the_location() {
    // A JUMBF box in APP11: identifier, instance, sequence, length and type.
    let boxed = b"JP\0\x01\0\0\0\x01\0\0\0\x14jumbCREDENTIALPLACE";
    let mut plain = Vec::new();
    JpegEncoder::new(&mut plain).encode_image(&noise(16, 16)).unwrap();
    let length = u16::try_from(boxed.len() + 2).unwrap().to_be_bytes();
    let jpeg = [&plain[..2], &[0xFF, 0xEB], &length, boxed, &plain[2..]].concat();
    let png = png_with_chunk(*b"caBX", b"CREDENTIALPLACE");

    for file in [jpeg, png] {
        assert_eq!(count(&file, b"CREDENTIALPLACE"), 1);
        let kept = stored("full", "remove_location", &file);
        assert_eq!(count(&kept, b"CREDENTIALPLACE"), 0);
        assert_eq!(count(&kept, b"jumb") + count(&kept, b"caBX"), 0);
        assert_eq!(
            image::load_from_memory(&kept).unwrap().to_rgb8(),
            image::load_from_memory(&file).unwrap().to_rgb8()
        );
        assert_eq!(stored("full", "keep", &file), file);
    }
}

/// A packet can declare a namespace, or name an element, in megabytes and then
/// refer to it hundreds of thousands of times.
#[test]
fn long_xmp_names_are_not_copied_each_time_they_apply() {
    let long = "n".repeat(4 * 1024 * 1024);
    let many = |one: &str| one.repeat(800_000);
    let item = "http://ns.google.com/photos/1.0/container/item/";
    for packet in [
        format!("<a xmlns=\"{long}\">{}</a>", many("<b/>")),
        format!("<i:{long} xmlns:i=\"{item}\">{}</i:{long}>", many("x<b/>")),
    ] {
        let text = [b"XML:com.adobe.xmp\0".as_slice(), packet.as_bytes()].concat();
        let file = png_with_chunk(*b"tEXt", &text);
        let started = std::time::Instant::now();
        assert_eq!(stored("full", "keep", &file), file);
        let took = started.elapsed();
        assert!(took.as_secs() < 30, "{took:?}");
    }
}

/// Camera data of `count` empty directories, each leading to the next.
fn camera_data_of_directories(count: u32) -> Vec<u8> {
    let mut tiff = b"MM\0*\0\0\0\x08".to_vec();
    for directory in 1..=count {
        let next = if directory == count { 0 } else { 8 + 6 * directory };
        tiff.extend([0, 0]);
        tiff.extend(next.to_be_bytes());
    }
    tiff
}

/// 040 FR-020: a ninth directory could hold a location that isn't read.
#[test]
fn more_than_eight_camera_data_directories_are_refused_under_remove_location() {
    let eight = png_with_chunk(*b"eXIf", &camera_data_of_directories(8));
    stored("full", "remove_location", &eight);
    let nine = png_with_chunk(*b"eXIf", &camera_data_of_directories(9));
    assert_eq!(stored("full", "keep", &nine), nine);

    let db = TestDb::new();
    let input = support::firearm("Glock", "19", "PR-9");
    let owner =
        RecordRef::Firearm(firearm_ops::create_firearm(&db.conn, &input, false, None).unwrap().id);
    db.conn
        .execute(
            "UPDATE collection_settings SET photo_size = 'full', photo_details = 'remove_location'",
            [],
        )
        .unwrap();
    let refused = photo_ops::add_photo(&db.conn, owner, &nine, "photo.png").unwrap_err();
    assert_eq!(
        refused.message,
        "photo.png: HoploDex couldn't remove the details saved inside this photo, so it wasn't added."
    );
}
