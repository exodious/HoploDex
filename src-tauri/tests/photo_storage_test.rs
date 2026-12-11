//! What a database stores of an added photo (040 US1 to US5): the two answers it asks
//! for, the details saved inside photos, smaller copies, and videos, which are
//! never stored. Run against a real temporary SQLCipher database. Every
//! fixture is built here, so each thing a photo can carry has a marker the
//! stored bytes are searched for.

use std::io::Cursor;

use crate::support;

use hoplodex_lib::commands::databases::ops as database_ops;
use hoplodex_lib::commands::firearms::ops as firearm_ops;
use hoplodex_lib::commands::photos::ops as photo_ops;
use hoplodex_lib::models::database::PhotoSettingsInput;
use hoplodex_lib::models::record::RecordRef;
use hoplodex_lib::services::machine_settings::MachineSettings;
use hoplodex_lib::services::sandbox::Reach;
use hoplodex_lib::session::{OpenDatabase, Session};
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::metadata::Orientation;
use image::{ImageDecoder, ImageEncoder, ImageReader, Rgb, RgbImage, Rgba, RgbaImage};
use serde_json::{Value, json};
use support::TestDb;
use tempfile::TempDir;

/// 1.5 MiB.
const SIZE_LIMIT: usize = 1_572_864;

const SIZES: [&str; 2] = ["full", "smaller"];
const DETAILS: [&str; 3] = ["keep", "remove_location", "remove"];

// ---------------------------------------------------------------------------
// What a photo carries
// ---------------------------------------------------------------------------

const MAKE: &str = "TESTMAKE-CAMERA";
const MODEL: &str = "TESTMODEL-X";
const SERIAL: &str = "TESTSERIAL";
const TAKEN: &str = "2031:05:06 07:08:09";
const COMMENT: &str = "TESTCOMMENT";
const PREVIEW: &str = "TESTPREVIEW";
const ICC: &str = "TESTICCPROFILE";
const GAIN_MAP: &str = "TESTGAINMAP";
const DEPTH_MAP: &str = "TESTDEPTHMAP";
const VIDEO: &str = "TESTVIDEOPAYLOAD";
const XMP_LATITUDE: &str = "47,36.20575N";
const XMP_LONGITUDE: &str = "122,19.12757W";
/// The start of every place name a fixture carries, in XMP, IPTC and PNG text.
const CITY: &str = "TESTCITY";
/// The captions in the camera data, XMP and IPTC.
const CAPTIONS: [&str; 3] = ["TESTCAPTION-EXIF", "TESTCAPTION-XMP", "TESTCAPTION-IPTC"];
const LATITUDE: [(u32, u32); 3] = [(47, 1), (36, 1), (123_457, 10_000)];
const LONGITUDE: [(u32, u32); 3] = [(122, 1), (19, 1), (765_431, 10_000)];

fn rationals(values: [(u32, u32); 3]) -> Vec<u8> {
    values.iter().flat_map(|(n, d)| [n.to_be_bytes(), d.to_be_bytes()]).flatten().collect()
}

fn has(bytes: &[u8], needle: impl AsRef<[u8]>) -> bool {
    let needle = needle.as_ref();
    bytes.windows(needle.len()).any(|window| window == needle)
}

/// Every way a fixture says where it was taken.
fn location_markers() -> Vec<Vec<u8>> {
    vec![
        rationals(LATITUDE),
        rationals(LONGITUDE),
        XMP_LATITUDE.into(),
        XMP_LONGITUDE.into(),
        CITY.into(),
    ]
}

fn assert_no_location(bytes: &[u8], name: &str) {
    for marker in location_markers() {
        assert!(!has(bytes, &marker), "{name}: {:?} stored", String::from_utf8_lossy(&marker));
    }
}

fn assert_no_details(bytes: &[u8], name: &str) {
    assert_no_location(bytes, name);
    for marker in [MAKE, MODEL, SERIAL, TAKEN, COMMENT, PREVIEW, GAIN_MAP, DEPTH_MAP, "TESTCAPTION"]
    {
        assert!(!has(bytes, marker), "{name}: {marker} stored");
    }
    assert!(!has(bytes, "ns.adobe.com/xap"), "{name}: XMP stored");
}

// ---------------------------------------------------------------------------
// Pictures
// ---------------------------------------------------------------------------

/// Deterministic noise, which compresses badly.
fn noise(width: u32, height: u32) -> RgbImage {
    let mut state = 0x2545_F491_u32;
    RgbImage::from_fn(width, height, |_, _| {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        let [r, g, b, _] = state.to_le_bytes();
        Rgb([r, g, b])
    })
}

/// Noise that is red on the left half and blue on the right.
fn red_then_blue(width: u32, height: u32) -> RgbImage {
    let mut image = noise(width, height);
    for (x, _, pixel) in image.enumerate_pixels_mut() {
        let green = pixel[1];
        *pixel = if x < width / 2 { Rgb([230, green, 20]) } else { Rgb([20, green, 230]) };
    }
    image
}

fn jpeg(image: &RgbImage, quality: u8) -> Vec<u8> {
    let mut bytes = Vec::new();
    JpegEncoder::new_with_quality(&mut bytes, quality).encode_image(image).unwrap();
    bytes
}

fn png(image: &RgbImage) -> Vec<u8> {
    let mut bytes = Vec::new();
    PngEncoder::new(&mut bytes)
        .write_image(image, image.width(), image.height(), image::ExtendedColorType::Rgb8)
        .unwrap();
    bytes
}

/// The stored pixels, before any rotation the file asks for.
fn pixels(file: &[u8]) -> RgbImage {
    image::load_from_memory(file).expect("a readable picture").to_rgb8()
}

fn orientation(file: &[u8]) -> Orientation {
    ImageReader::new(Cursor::new(file))
        .with_guessed_format()
        .unwrap()
        .into_decoder()
        .unwrap()
        .orientation()
        .unwrap()
}

fn is_red(pixel: &Rgb<u8>) -> bool {
    pixel[0] > 150 && pixel[2] < 100
}

fn is_blue(pixel: &Rgb<u8>) -> bool {
    pixel[2] > 150 && pixel[0] < 100
}

// ---------------------------------------------------------------------------
// Camera data (EXIF), written by hand
// ---------------------------------------------------------------------------

enum Tag {
    Ascii(&'static str),
    Short(u16),
    Long(u32),
    Bytes([u8; 4]),
    Rationals([(u32, u32); 3]),
}

/// One image file directory at offset `at` of the big-endian TIFF, with what
/// doesn't fit in an entry after it.
fn ifd(entries: &[(u16, Tag)], at: usize, next: usize) -> Vec<u8> {
    let data_at = at + 2 + entries.len() * 12 + 4;
    let mut head = (entries.len() as u16).to_be_bytes().to_vec();
    let mut data = Vec::new();
    for (tag, value) in entries {
        let (kind, count, mut bytes) = match value {
            Tag::Ascii(text) => (2_u16, text.len() + 1, [text.as_bytes(), &[0]].concat()),
            Tag::Short(n) => (3, 1, n.to_be_bytes().to_vec()),
            Tag::Long(n) => (4, 1, n.to_be_bytes().to_vec()),
            Tag::Bytes(b) => (1, 4, b.to_vec()),
            Tag::Rationals(r) => (5, 3, rationals(*r)),
        };
        head.extend(tag.to_be_bytes());
        head.extend(kind.to_be_bytes());
        head.extend((count as u32).to_be_bytes());
        if bytes.len() <= 4 {
            bytes.resize(4, 0);
            head.extend(bytes);
        } else {
            head.extend(((data_at + data.len()) as u32).to_be_bytes());
            data.extend(bytes);
        }
    }
    head.extend((next as u32).to_be_bytes());
    head.extend(data);
    head
}

/// Camera data with a caption, make, model, serial number, date, the rotation
/// `orientation`, a location and an embedded preview.
fn camera_data(orientation: u16, preview: &[u8]) -> Vec<u8> {
    let ifd0 = |exif: usize, gps: usize, next: usize| {
        ifd(
            &[
                (0x010E, Tag::Ascii(CAPTIONS[0])),
                (0x010F, Tag::Ascii(MAKE)),
                (0x0110, Tag::Ascii(MODEL)),
                (0x0112, Tag::Short(orientation)),
                (0x0132, Tag::Ascii(TAKEN)),
                (0x8769, Tag::Long(exif as u32)),
                (0x8825, Tag::Long(gps as u32)),
            ],
            8,
            next,
        )
    };
    let exif_at = 8 + ifd0(0, 0, 0).len();
    let exif = ifd(&[(0x9003, Tag::Ascii(TAKEN)), (0xA431, Tag::Ascii(SERIAL))], exif_at, 0);
    let gps_at = exif_at + exif.len();
    let gps = ifd(
        &[
            (0x0000, Tag::Bytes([2, 3, 0, 0])),
            (0x0001, Tag::Ascii("N")),
            (0x0002, Tag::Rationals(LATITUDE)),
            (0x0003, Tag::Ascii("W")),
            (0x0004, Tag::Rationals(LONGITUDE)),
        ],
        gps_at,
        0,
    );
    let ifd1_at = gps_at + gps.len();
    let ifd1 = |preview_at: usize| {
        ifd(
            &[(0x0201, Tag::Long(preview_at as u32)), (0x0202, Tag::Long(preview.len() as u32))],
            ifd1_at,
            0,
        )
    };
    let preview_at = ifd1_at + ifd1(0).len();
    [
        b"MM\0*\0\0\0\x08".to_vec(),
        ifd0(exif_at, gps_at, ifd1_at),
        exif,
        gps,
        ifd1(preview_at),
        preview.to_vec(),
    ]
    .concat()
}

// ---------------------------------------------------------------------------
// JPEG segments, further still pictures and videos
// ---------------------------------------------------------------------------

fn segment(marker: u8, payload: &[u8]) -> Vec<u8> {
    let length = u16::try_from(payload.len() + 2).unwrap().to_be_bytes();
    [&[0xFF, marker, length[0], length[1]], payload].concat()
}

/// `jpeg` with `segments` right after its start marker.
fn with_segments(jpeg: &[u8], segments: &[Vec<u8>]) -> Vec<u8> {
    [&jpeg[..2], &segments.concat(), &jpeg[2..]].concat()
}

fn exif_segment(tiff: &[u8]) -> Vec<u8> {
    segment(0xE1, &[b"Exif\0\0".as_slice(), tiff].concat())
}

/// An XMP packet with a location, a city and a caption, plus `note` as further
/// attributes and `items` as the directory of what follows the picture.
fn xmp(city_suffix: &str, note: &str, items: &str) -> String {
    format!(
        concat!(
            r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">"#,
            r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">"#,
            r#"<rdf:Description rdf:about="" "#,
            r#"xmlns:exif="http://ns.adobe.com/exif/1.0/" "#,
            r#"xmlns:photoshop="http://ns.adobe.com/photoshop/1.0/" "#,
            r#"xmlns:dc="http://purl.org/dc/elements/1.1/" "#,
            r#"xmlns:GCamera="http://ns.google.com/photos/1.0/camera/" "#,
            r#"xmlns:Container="http://ns.google.com/photos/1.0/container/" "#,
            r#"xmlns:Item="http://ns.google.com/photos/1.0/container/item/" "#,
            r#"exif:GPSLatitude="{latitude}" exif:GPSLongitude="{longitude}" "#,
            r#"photoshop:City="{city}-{suffix}"{note}>"#,
            r#"<dc:description><rdf:Alt><rdf:li xml:lang="x-default">{caption}</rdf:li>"#,
            r#"</rdf:Alt></dc:description>{items}"#,
            r#"</rdf:Description></rdf:RDF></x:xmpmeta>"#,
        ),
        latitude = XMP_LATITUDE,
        longitude = XMP_LONGITUDE,
        city = CITY,
        suffix = city_suffix,
        note = note,
        caption = CAPTIONS[1],
        items = items,
    )
}

fn xmp_segment(packet: &str) -> Vec<u8> {
    segment(0xE1, &[b"http://ns.adobe.com/xap/1.0/\0".as_slice(), packet.as_bytes()].concat())
}

/// IPTC data with a caption and a city.
fn iptc_segment() -> Vec<u8> {
    let city = format!("{CITY}-IPTC");
    let mut data = Vec::new();
    for (dataset, text) in [(0x78_u8, CAPTIONS[2]), (0x5A, city.as_str())] {
        data.extend([0x1C, 0x02, dataset]);
        data.extend((text.len() as u16).to_be_bytes());
        data.extend(text.as_bytes());
    }
    let size = (data.len() as u32).to_be_bytes();
    if data.len() % 2 == 1 {
        data.push(0);
    }
    segment(0xED, &[b"Photoshop 3.0\x008BIM\x04\x04\0\0".as_slice(), &size, &data].concat())
}

/// A further still picture, as a gain map or a depth map is: a small JPEG with
/// its own camera data, location included, and `marker`.
fn further_still(marker: &str) -> Vec<u8> {
    with_segments(
        &jpeg(&noise(16, 16), 90),
        &[exif_segment(&camera_data(1, b"")), segment(0xFE, marker.as_bytes())],
    )
}

/// What a rich JPEG carries beyond its picture and metadata.
#[derive(Default)]
struct Extras {
    /// Whether a gain map and a depth map follow the picture, listed in a
    /// multi-picture segment.
    stills: bool,
    /// XMP attributes saying a video follows, and its directory entry.
    video_note: String,
    video_item: String,
}

/// `base` carrying camera data (location, date, camera, caption, preview), XMP,
/// a colour profile, IPTC, a comment and what `extras` says.
fn rich_jpeg(base: &[u8], orientation: u16, extras: &Extras) -> Vec<u8> {
    let preview = with_segments(&jpeg(&noise(8, 8), 80), &[segment(0xFE, PREVIEW.as_bytes())]);
    let stills: Vec<Vec<u8>> = if extras.stills {
        vec![further_still(GAIN_MAP), further_still(DEPTH_MAP)]
    } else {
        Vec::new()
    };
    let items: String = stills
        .iter()
        .zip(["GainMap", "Depth"])
        .map(|(still, semantic)| {
            format!(
                r#"<rdf:li><Container:Item Item:Semantic="{semantic}" Item:Mime="image/jpeg" Item:Length="{}"/></rdf:li>"#,
                still.len()
            )
        })
        .collect();
    let directory = format!(
        r#"<Container:Directory><rdf:Seq><rdf:li><Container:Item Item:Semantic="Primary" Item:Mime="image/jpeg"/></rdf:li>{items}{}</rdf:Seq></Container:Directory>"#,
        extras.video_item
    );
    let before = [
        exif_segment(&camera_data(orientation, &preview)),
        xmp_segment(&xmp("XMP", &extras.video_note, &directory)),
        segment(0xE2, &[b"ICC_PROFILE\0\x01\x01".as_slice(), ICC.as_bytes()].concat()),
    ];
    let after = [iptc_segment(), segment(0xFE, COMMENT.as_bytes())];
    if stills.is_empty() {
        return with_segments(base, &[before.concat(), after.concat()]);
    }

    // The multi-picture segment (CIPA DC-007): each picture's size and its
    // offset from this segment's own TIFF header.
    let count = stills.len() + 1;
    let mp_length = 4 + 4 + 50 + 16 * count; // marker and length, "MPF\0", TIFF
    let before_length: usize = before.iter().map(Vec::len).sum();
    let primary_length = base.len() + before_length + mp_length + after.concat().len();
    let tiff_at = 2 + before_length + 8;
    let mut mp = b"MPF\0MM\0*\0\0\0\x08".to_vec();
    mp.extend(3_u16.to_be_bytes());
    for (tag, kind, length, value) in [
        (0xB000_u16, 7_u16, 4_u32, u32::from_be_bytes(*b"0100")),
        (0xB001, 4, 1, count as u32),
        (0xB002, 7, 16 * count as u32, 50),
    ] {
        mp.extend(tag.to_be_bytes());
        mp.extend(kind.to_be_bytes());
        mp.extend(length.to_be_bytes());
        mp.extend(value.to_be_bytes());
    }
    mp.extend(0_u32.to_be_bytes());
    let mut at = primary_length;
    for (index, length) in
        std::iter::once(primary_length).chain(stills.iter().map(Vec::len)).enumerate()
    {
        let attribute: u32 = if index == 0 { 0x2003_0000 } else { 0 };
        let offset = if index == 0 { 0 } else { at - tiff_at };
        mp.extend(attribute.to_be_bytes());
        mp.extend((length as u32).to_be_bytes());
        mp.extend((offset as u32).to_be_bytes());
        mp.extend(0_u32.to_be_bytes());
        if index > 0 {
            at += length;
        }
    }
    let primary = with_segments(base, &[before.concat(), segment(0xE2, &mp), after.concat()]);
    assert_eq!(primary.len(), primary_length);
    [primary, stills.concat()].concat()
}

/// A stand-in for an MP4 video, holding bytes that look like a picture, with
/// `extra` bytes of filler.
fn video(extra: usize) -> Vec<u8> {
    let payload =
        [VIDEO.as_bytes(), b"\xFF\xD8\xFF\xE0\xFF\xD9", VIDEO.as_bytes(), &vec![0x5A; extra]]
            .concat();
    [
        b"\0\0\0\x18ftypmp42\0\0\0\0mp42isom".as_slice(),
        &(payload.len() as u32 + 8).to_be_bytes(),
        b"mdat",
        &payload,
    ]
    .concat()
}

// ---------------------------------------------------------------------------
// PNG chunks
// ---------------------------------------------------------------------------

fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut body = kind.to_vec();
    body.extend(data);
    let mut crc = u32::MAX;
    for &byte in &body {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & 0_u32.wrapping_sub(crc & 1));
        }
    }
    [(data.len() as u32).to_be_bytes().to_vec(), body, (!crc).to_be_bytes().to_vec()].concat()
}

/// `data` as a zlib stream of one uncompressed block, so a marker in it can be
/// searched for.
fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let (mut a, mut b) = (1_u32, 0_u32);
    for &byte in data {
        a = (a + u32::from(byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    let length = u16::try_from(data.len()).unwrap();
    [
        &[0x78, 0x01, 0x01],
        length.to_le_bytes().as_slice(),
        (!length).to_le_bytes().as_slice(),
        data,
        ((b << 16) | a).to_be_bytes().as_slice(),
    ]
    .concat()
}

/// `base` carrying a colour profile, camera data, a comment, XMP, compressed
/// XMP and a time stamp.
fn rich_png(base: &[u8], orientation: u16) -> Vec<u8> {
    let chunks = [
        chunk(b"iCCP", &[ICC.as_bytes(), &[0, 0], &zlib_stored(b"a profile")].concat()),
        chunk(b"eXIf", &camera_data(orientation, b"")),
        chunk(b"tEXt", &[b"Comment\0".as_slice(), COMMENT.as_bytes()].concat()),
        chunk(
            b"iTXt",
            &[b"XML:com.adobe.xmp\0\0\0\0\0".as_slice(), xmp("ITXT", "", "").as_bytes()].concat(),
        ),
        chunk(
            b"zTXt",
            &[b"XML:com.adobe.xmp\0\0".as_slice(), &zlib_stored(xmp("ZTXT", "", "").as_bytes())]
                .concat(),
        ),
        chunk(b"tIME", &[0x07, 0xEF, 5, 6, 7, 8, 9]),
    ];
    // The signature and the header chunk are the first 33 bytes.
    [&base[..33], &chunks.concat(), &base[33..]].concat()
}

// ---------------------------------------------------------------------------
// The database
// ---------------------------------------------------------------------------

fn new_firearm(db: &TestDb, serial: &str) -> RecordRef {
    let input = support::firearm("Glock", "19", serial);
    RecordRef::Firearm(firearm_ops::create_firearm(&db.conn, &input, false, None).unwrap().id)
}

fn answer(db: &TestDb, size: Option<&str>, details: Option<&str>) {
    db.conn
        .execute(
            "UPDATE collection_settings SET photo_size = ?1, photo_details = ?2",
            (size, details),
        )
        .unwrap();
}

/// A database with one firearm and these answers.
fn answered(size: &str, details: &str) -> (TestDb, RecordRef) {
    let db = TestDb::new();
    let owner = new_firearm(&db, "PS-1");
    answer(&db, Some(size), Some(details));
    (db, owner)
}

fn original(db: &TestDb, id: i64) -> Vec<u8> {
    photo_ops::get_photo(&db.conn, id).unwrap().original_bytes
}

/// What a database with these answers stores of `file`.
fn stored(size: &str, details: &str, file: &[u8]) -> Vec<u8> {
    let (db, owner) = answered(size, details);
    let photo = photo_ops::add_photo(&db.conn, owner, file, "photo.jpg").unwrap();
    original(&db, photo.id)
}

fn thumbnail_pixels(db: &TestDb, id: i64) -> RgbImage {
    pixels(&photo_ops::get_photo_thumbnail(&db.conn, id).unwrap())
}

fn photo_count(db: &TestDb) -> i64 {
    db.conn.query_row("SELECT COUNT(*) FROM photos", [], |row| row.get(0)).unwrap()
}

// ---------------------------------------------------------------------------
// The two answers
// ---------------------------------------------------------------------------

/// 040 US1-1, FR-001.
#[test]
fn a_photo_is_refused_until_both_questions_are_answered() {
    let db = TestDb::new();
    let owner = new_firearm(&db, "PS-1");
    let file = jpeg(&noise(8, 8), 90);

    for (size, details) in [(None, None), (Some("full"), None), (None, Some("keep"))] {
        answer(&db, size, details);
        let err = photo_ops::add_photo(&db.conn, owner, &file, "a.jpg").unwrap_err();
        assert_eq!(err.code, "PHOTO_STORAGE_UNDECIDED", "{size:?} {details:?}");
        assert_eq!(
            err.details.as_deref(),
            Some(&json!({ "size": size, "details": details, "hasPhotos": false })),
        );
        assert_eq!(photo_count(&db), 0);
    }

    answer(&db, Some("full"), Some("keep"));
    photo_ops::add_photo(&db.conn, owner, &file, "a.jpg").unwrap();
    assert_eq!(photo_count(&db), 1);
}

/// 040 US1-4, FR-005.
#[test]
fn the_refusal_says_the_database_already_has_photos() {
    let (db, owner) = answered("full", "keep");
    photo_ops::add_photo(&db.conn, owner, &jpeg(&noise(8, 8), 90), "a.jpg").unwrap();
    let other = new_firearm(&db, "PS-2");
    answer(&db, None, None);

    // Another record's photo counts: the answers are the database's.
    let err = photo_ops::add_photo(&db.conn, other, &jpeg(&noise(8, 8), 90), "b.jpg").unwrap_err();
    assert_eq!(err.code, "PHOTO_STORAGE_UNDECIDED");
    assert_eq!(err.details.unwrap()["hasPhotos"], Value::Bool(true));
}

/// 040 US1-5, US5-3, FR-008.
#[test]
fn changing_or_answering_leaves_stored_photos_byte_for_byte() {
    let (db, owner) = answered("full", "keep");
    let files =
        [rich_jpeg(&jpeg(&noise(16, 16), 90), 6, &Extras::default()), jpeg(&noise(3300, 200), 95)];
    let ids: Vec<i64> = files
        .iter()
        .map(|file| photo_ops::add_photo(&db.conn, owner, file, "a.jpg").unwrap().id)
        .collect();

    let path = db.path();
    let (conn, dir) = db.into_parts();
    let machine_dir = TempDir::new().unwrap();
    let machine = MachineSettings::load(machine_dir.path()).unwrap();
    let session = Session::default();
    session.install(OpenDatabase::new(conn, &path).unwrap());
    let id = session.current_id();
    let save = |input: Value| {
        let input: PhotoSettingsInput = serde_json::from_value(input).unwrap();
        let settings = database_ops::update_photo_settings(&session, id, &machine, &input).unwrap();
        serde_json::to_value(settings).unwrap()["photos"].clone()
    };

    let both = json!({ "size": "smaller", "details": "removeLocation" });
    assert_eq!(save(both.clone()), both);
    // `null` leaves that answer as it was.
    assert_eq!(
        save(json!({ "size": "full", "details": null })),
        json!({ "size": "full", "details": "removeLocation" }),
    );
    // Answering again on a database that has photos.
    let conn = session.take(id).expect("still open").conn;
    conn.execute("UPDATE collection_settings SET photo_size = NULL, photo_details = NULL", [])
        .unwrap();
    session.install(OpenDatabase::new(conn, &path).unwrap());
    let id = session.current_id();
    let input: PhotoSettingsInput =
        serde_json::from_value(json!({ "size": "smaller", "details": "remove" })).unwrap();
    database_ops::update_photo_settings(&session, id, &machine, &input).unwrap();

    let conn = session.take(id).expect("still open").conn;
    for (photo, file) in ids.iter().zip(&files) {
        assert_eq!(&photo_ops::get_photo(&conn, *photo).unwrap().original_bytes, file);
    }
    // The answers are in the database file itself.
    drop(conn);
    let reopened = support::peek(&path);
    let answers: (String, String) = reopened
        .query_row("SELECT photo_size, photo_details FROM collection_settings", [], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .unwrap();
    assert_eq!(answers, ("smaller".into(), "remove".into()));
    drop(dir);
}

/// 040 US1-2, FR-001.
#[test]
fn a_dropped_photo_refused_as_undecided_is_added_once_after_the_answer() {
    let db = TestDb::new();
    let owner = new_firearm(&db, "PS-1");
    answer(&db, None, None);
    let file = db.dir().join("dropped.jpg");
    std::fs::write(&file, jpeg(&noise(8, 8), 90)).unwrap();

    let path = db.path();
    let (conn, _dir) = db.into_parts();
    let machine_dir = TempDir::new().unwrap();
    let machine = MachineSettings::load(machine_dir.path()).unwrap();
    let session = Session::default();
    session.install(OpenDatabase::new(conn, &path).unwrap());
    let id = session.current_id();
    session.record_drop(vec![file.clone()]);
    let add = || photo_ops::add_dropped_photo(&session, id, owner, &file, &Reach::Unconfined);

    assert_eq!(add().unwrap_err().code, "PHOTO_STORAGE_UNDECIDED");
    let input: PhotoSettingsInput =
        serde_json::from_value(json!({ "size": "full", "details": "keep" })).unwrap();
    database_ops::update_photo_settings(&session, id, &machine, &input).unwrap();
    add().unwrap();
    assert_eq!(add().unwrap_err().code, "VALIDATION_ERROR");

    let conn = session.take(id).expect("still open").conn;
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM photos", [], |row| row.get(0)).unwrap();
    assert_eq!(count, 1);
}

// ---------------------------------------------------------------------------
// The details saved inside photos
// ---------------------------------------------------------------------------

/// 040 US3-1, FR-018.
#[test]
fn full_size_keep_all_stores_the_file_byte_for_byte() {
    let base = jpeg(&noise(16, 16), 90);
    let stills = Extras { stills: true, ..Extras::default() };
    for file in [
        base.clone(),
        rich_jpeg(&base, 6, &Extras::default()),
        rich_jpeg(&base, 6, &stills),
        rich_png(&png(&noise(16, 16)), 6),
    ] {
        assert_eq!(stored("full", "keep", &file), file);
    }
}

/// 040 US3-2, FR-015, FR-016, SC-002.
#[test]
fn remove_all_stores_no_details_and_leaves_the_pixels() {
    let extras = Extras { stills: true, ..Extras::default() };
    let jpeg_file = rich_jpeg(&jpeg(&noise(16, 16), 90), 6, &extras);
    let png_file = rich_png(&png(&noise(16, 16)), 6);
    for size in SIZES {
        for (name, file) in [("JPEG", &jpeg_file), ("PNG", &png_file)] {
            // Data appended after the picture is not kept either.
            let appended = [file.as_slice(), b"TESTTRAILER"].concat();
            let out = stored(size, "remove", &appended);
            let name = format!("{name}, {size}");
            assert_no_details(&out, &name);
            assert!(!has(&out, "TESTTRAILER"), "{name}");
            assert_eq!(pixels(&out), pixels(file), "{name}");
            assert!(has(&out, ICC), "{name}: the colour profile stays");
            assert_eq!(orientation(&out), Orientation::Rotate90, "{name}");
        }
    }
}

/// 040 US3-3, FR-017, SC-002.
#[test]
fn remove_location_only_stores_no_location_and_keeps_the_rest() {
    let extras = Extras { stills: true, ..Extras::default() };
    let jpeg_file = rich_jpeg(&jpeg(&noise(16, 16), 90), 6, &extras);
    for size in SIZES {
        let out = stored(size, "remove_location", &jpeg_file);
        assert_no_location(&out, size);
        for kept in [MAKE, MODEL, SERIAL, TAKEN, COMMENT, PREVIEW, ICC, GAIN_MAP, DEPTH_MAP] {
            assert!(has(&out, kept), "{size}: {kept} was removed");
        }
        for caption in CAPTIONS {
            assert!(has(&out, caption), "{size}: {caption} was removed");
        }
        assert_eq!(pixels(&out), pixels(&jpeg_file), "{size}");
        assert_eq!(orientation(&out), Orientation::Rotate90, "{size}");

        let png_file = rich_png(&png(&noise(16, 16)), 6);
        let out = stored(size, "remove_location", &png_file);
        assert_no_location(&out, size);
        for kept in [MAKE, TAKEN, COMMENT, ICC, CAPTIONS[0], CAPTIONS[1], "tIME"] {
            assert!(has(&out, kept), "{size} PNG: {kept} was removed");
        }
        assert_eq!(pixels(&out), pixels(&png_file), "{size}");
        assert_eq!(orientation(&out), Orientation::Rotate90, "{size}");
    }
}

/// 040 US3-5, FR-020.
#[test]
fn a_photo_whose_location_cannot_be_removed_is_refused() {
    // The camera data points to a location outside itself, so where the
    // location lies can't be known.
    let tiff = [
        b"MM\0*\0\0\0\x08".to_vec(),
        ifd(&[(0x8825, Tag::Long(0xFFFF_0000))], 8, 0),
        rationals(LATITUDE),
    ]
    .concat();
    let file = with_segments(&jpeg(&noise(8, 8), 90), &[exif_segment(&tiff)]);
    let (db, owner) = answered("full", "remove_location");

    let err = photo_ops::add_photo(&db.conn, owner, &file, "a.jpg").unwrap_err();
    assert_eq!(err.code, "VALIDATION_ERROR");
    assert_eq!(photo_count(&db), 0);
}

// ---------------------------------------------------------------------------
// Videos inside photos
// ---------------------------------------------------------------------------

/// Each way a video is known to be appended to a photo, by name.
fn photos_with_a_video(extra: usize) -> Vec<(&'static str, Vec<u8>, Vec<u8>)> {
    let base = jpeg(&noise(16, 16), 90);
    let clip = video(extra);
    let flagged = Extras {
        stills: true,
        video_note: r#" GCamera:MotionPhoto="1" GCamera:MotionPhotoVersion="1""#.into(),
        video_item: format!(
            r#"<rdf:li><Container:Item Item:Semantic="MotionPhoto" Item:Mime="video/mp4" Item:Length="{}"/></rdf:li>"#,
            clip.len()
        ),
    };
    let flagged = rich_jpeg(&base, 1, &flagged);
    let older = rich_jpeg(
        &base,
        1,
        &Extras {
            video_note: format!(
                r#" GCamera:MicroVideo="1" GCamera:MicroVideoOffset="{}""#,
                clip.len()
            ),
            ..Extras::default()
        },
    );
    let plain = rich_jpeg(&base, 1, &Extras::default());
    let png_file = rich_png(&png(&noise(16, 16)), 1);
    let with = |still: &[u8], tail: &[u8]| [still, tail].concat();
    let trailer = [b"MotionPhoto_Data".as_slice(), &clip, b"SEFH\0\0\0\0SEFT"].concat();
    // The name, the still alone, and the file with the video.
    vec![
        ("noted, after a gain map", flagged.clone(), with(&flagged, &clip)),
        ("noted the older way", older.clone(), with(&older, &clip)),
        ("in a trailer", plain.clone(), with(&plain, &trailer)),
        ("not noted", plain.clone(), with(&plain, &clip)),
        ("after a PNG's end", png_file.clone(), with(&png_file, &clip)),
    ]
}

/// 040 US4-1, US4-3, FR-009, FR-010, SC-001.
#[test]
fn no_video_is_stored_under_any_answer() {
    for (name, still, file) in photos_with_a_video(0) {
        for size in SIZES {
            for details in DETAILS {
                let out = stored(size, details, &file);
                let name = format!("{name}, {size}, {details}");
                for gone in
                    [VIDEO, "ftyp", "MotionPhoto_Data", r#"MotionPhoto="1""#, r#"MicroVideo="1""#]
                {
                    assert!(!has(&out, gone), "{name}: {gone} stored");
                }
                assert_eq!(pixels(&out), pixels(&still), "{name}");
                assert_eq!(
                    has(&out, GAIN_MAP),
                    has(&still, GAIN_MAP) && details != "remove",
                    "{name}: the gain map"
                );
                if details != "keep" {
                    assert_no_location(&out, &name);
                }
            }
        }
    }
}

/// 040 US4-1, FR-009.
#[test]
fn keep_all_stores_the_still_unchanged_when_nothing_notes_the_video() {
    for (name, still, file) in photos_with_a_video(0) {
        if !name.starts_with("noted") {
            assert_eq!(stored("full", "keep", &file), still, "{name}");
        }
    }
}

/// 040 US4-2, FR-012.
#[test]
fn a_video_does_not_make_a_small_still_be_re_compressed() {
    // The file is over 1.5 MiB only because of the video.
    for (name, still, file) in photos_with_a_video(2 * 1024 * 1024) {
        assert!(file.len() > SIZE_LIMIT && still.len() < SIZE_LIMIT);
        let out = stored("smaller", "keep", &file);
        assert!(!has(&out, VIDEO), "{name}");
        assert!(out.len() <= still.len(), "{name}");
        assert_eq!(pixels(&out), pixels(&still), "{name}");
    }
}

// ---------------------------------------------------------------------------
// Photo size
// ---------------------------------------------------------------------------

/// 040 US2-2, FR-012.
#[test]
fn smaller_copies_keeps_a_photo_within_both_limits() {
    for file in [jpeg(&noise(3200, 8), 95), png(&noise(8, 3200))] {
        assert_eq!(stored("smaller", "keep", &file), file);
    }
}

/// 040 US2-3, FR-013.
#[test]
fn smaller_copies_resizes_a_photo_over_3200_px() {
    for (file, expected) in
        [(jpeg(&noise(3201, 100), 95), (3200, 100)), (png(&noise(100, 3201)), (100, 3200))]
    {
        let (db, owner) = answered("smaller", "keep");
        let photo = photo_ops::add_photo(&db.conn, owner, &file, "a.jpg").unwrap();
        let out = original(&db, photo.id);
        assert!(out.starts_with(b"\xFF\xD8\xFF"));
        assert_eq!(photo.mime_type, "image/jpeg");
        assert_eq!(pixels(&out).dimensions(), expected);
        assert!(out.len() < file.len());
        // No row holds the original.
        let originals: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM photos WHERE original_bytes = ?1", [&file], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(originals, 0);
    }
}

/// `jpeg` made exactly `length` bytes long with comments.
fn padded(jpeg: &[u8], length: usize) -> Vec<u8> {
    let mut comments = Vec::new();
    let mut left = length - jpeg.len();
    while left > 0 {
        let size = match left {
            0..=65_537 => left,
            65_538..=65_540 => 60_000,
            _ => 65_537,
        };
        comments.push(segment(0xFE, &vec![b'.'; size - 4]));
        left -= size;
    }
    let padded = with_segments(jpeg, &comments);
    assert_eq!(padded.len(), length);
    padded
}

/// 040 US2-2, US2-3, FR-012.
#[test]
fn the_size_limit_is_exactly_1_5_mib() {
    let base = jpeg(&noise(64, 64), 100);

    let at = padded(&base, SIZE_LIMIT);
    assert_eq!(stored("smaller", "keep", &at), at);

    let over = padded(&base, SIZE_LIMIT + 1);
    let out = stored("smaller", "keep", &over);
    assert!(out.len() < SIZE_LIMIT / 2);
    assert_eq!(pixels(&out).dimensions(), (64, 64));
}

/// 040 US2-3, FR-013.
#[test]
fn smaller_copies_re_saves_a_png_over_1_5_mib_at_its_pixel_size() {
    let file = png(&noise(800, 800));
    assert!(file.len() > SIZE_LIMIT);
    let (db, owner) = answered("smaller", "keep");

    let photo = photo_ops::add_photo(&db.conn, owner, &file, "a.png").unwrap();
    let out = original(&db, photo.id);
    assert_eq!(photo.mime_type, "image/jpeg");
    assert!(out.starts_with(b"\xFF\xD8\xFF"));
    assert!(out.len() < file.len());
    assert_eq!(pixels(&out).dimensions(), (800, 800));
}

/// 040 US2-1, FR-011.
#[test]
fn full_size_keeps_the_pixels_of_a_photo_over_both_limits() {
    let file = jpeg(&noise(3300, 600), 100);
    assert!(file.len() > SIZE_LIMIT);
    assert_eq!(stored("full", "keep", &file), file);
}

/// 040 US2-3, US2-5, FR-013, FR-021.
#[test]
fn a_smaller_copy_and_its_thumbnail_are_upright() {
    // Taken with the camera turned: the file's left is the picture's top.
    let file = rich_jpeg(&jpeg(&red_then_blue(3300, 100), 100), 6, &Extras::default());
    let (db, owner) = answered("smaller", "keep");

    let photo = photo_ops::add_photo(&db.conn, owner, &file, "a.jpg").unwrap();
    let out = original(&db, photo.id);
    let copy = pixels(&out);
    let (width, height) = copy.dimensions();
    assert_eq!(height, 3200);
    assert!((96..=98).contains(&width), "{width}");
    assert_eq!(orientation(&out), Orientation::NoTransforms);
    assert!(is_red(copy.get_pixel(width / 2, 200)));
    assert!(is_blue(copy.get_pixel(width / 2, height - 200)));

    let thumbnail = thumbnail_pixels(&db, photo.id);
    let (width, height) = thumbnail.dimensions();
    assert!(height > width);
    assert!(is_red(thumbnail.get_pixel(width / 2, height / 8)));
}

/// 040 US2-5, FR-021.
#[test]
fn a_full_size_photos_thumbnail_is_upright() {
    let file = rich_jpeg(&jpeg(&red_then_blue(300, 100), 95), 6, &Extras::default());
    let (db, owner) = answered("full", "keep");

    let photo = photo_ops::add_photo(&db.conn, owner, &file, "a.jpg").unwrap();
    let thumbnail = thumbnail_pixels(&db, photo.id);
    let (width, height) = thumbnail.dimensions();
    assert!(height > width);
    assert!(is_red(thumbnail.get_pixel(width / 2, height / 8)));
    assert!(is_blue(thumbnail.get_pixel(width / 2, height * 7 / 8)));
}

/// 040 US3-4, FR-016 to FR-019.
#[test]
fn a_smaller_copy_carries_what_the_details_answer_keeps() {
    let extras = Extras { stills: true, ..Extras::default() };
    let file = rich_jpeg(&jpeg(&noise(3300, 100), 98), 6, &extras);

    for details in DETAILS {
        let out = stored("smaller", details, &file);
        assert_eq!(pixels(&out).dimensions().1, 3200, "{details}");
        assert!(has(&out, ICC), "{details}: the colour profile stays");
        assert_eq!(orientation(&out), Orientation::NoTransforms, "{details}");
        // Never a gain map or a depth map.
        assert!(!has(&out, GAIN_MAP) && !has(&out, DEPTH_MAP), "{details}");
        match details {
            "remove" => assert_no_details(&out, details),
            _ => {
                for kept in [MAKE, MODEL, TAKEN].iter().chain(&CAPTIONS) {
                    assert!(has(&out, kept), "{details}: {kept} was not carried");
                }
                if details == "remove_location" {
                    assert_no_location(&out, details);
                } else {
                    assert!(has(&out, rationals(LATITUDE)) && has(&out, XMP_LATITUDE));
                }
            }
        }
    }
}

/// 040 US2-3, FR-013.
#[test]
fn a_smaller_copy_puts_transparency_on_white() {
    let colour = noise(3300, 20);
    let image = RgbaImage::from_fn(3300, 20, |x, y| {
        let Rgb([r, g, b]) = *colour.get_pixel(x, y);
        Rgba([r, g, b, if x < 1650 { 0 } else { 255 }])
    });
    let mut file = Vec::new();
    PngEncoder::new(&mut file)
        .write_image(&image, 3300, 20, image::ExtendedColorType::Rgba8)
        .unwrap();

    let out = stored("smaller", "keep", &file);
    assert!(pixels(&out).get_pixel(100, 5).0.iter().all(|&channel| channel > 240));
}

/// 040 US2-4, FR-013.
#[test]
fn a_copy_that_would_not_be_smaller_is_not_stored() {
    // Over 3200 px, but saved so coarsely that a copy would be larger.
    let file = rich_jpeg(&jpeg(&noise(3201, 400), 5), 1, &Extras::default());

    assert_eq!(stored("smaller", "keep", &file), file);

    let out = stored("smaller", "remove", &file);
    assert_no_details(&out, "remove");
    assert_eq!(pixels(&out), pixels(&file));
}

/// 040 SC-006.
#[test]
fn malformed_and_over_pixel_photos_are_still_refused() {
    let mut huge = jpeg(&noise(16, 16), 90);
    let frame = huge.windows(2).position(|w| w == [0xFF, 0xC0]).unwrap();
    huge[frame + 7..frame + 9].copy_from_slice(&16_385_u16.to_be_bytes());
    let malformed = b"\xFF\xD8\xFF\xE1\xFF\xFFnot a photo".to_vec();

    for size in SIZES {
        for details in DETAILS {
            let (db, owner) = answered(size, details);
            for file in [&huge, &malformed] {
                let err = photo_ops::add_photo(&db.conn, owner, file, "a.jpg").unwrap_err();
                assert_eq!(err.code, "VALIDATION_ERROR", "{size} {details}");
            }
            assert_eq!(photo_count(&db), 0);
        }
    }
}
