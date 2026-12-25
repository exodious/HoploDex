//! `services::document_types`: the one list, `classify`, and the
//! `list_document_types` command's op (007 FR-016, FR-017,
//! research.md §2).

use crate::support;

use std::time::{Duration, Instant};

use hoplodex_lib::commands::documents::ops as document_ops;
use hoplodex_lib::models::document_attachment::PreviewKind;
use hoplodex_lib::services::document_types::{self, Refusal, classify, from_recorded};
use serde_json::json;
use support::document_fixture;
use support::hostile_documents::{self as hostile, Refusal as Owed};

/// Every type of 007 research.md §2's table: a fixture, the name to give it, the
/// canonical MIME type and extension, and how it is previewed.
fn accepted_cases()
-> Vec<(&'static str, &'static str, &'static str, &'static str, Option<PreviewKind>)> {
    use PreviewKind::*;
    vec![
        ("three-pages.pdf", "receipt.pdf", "application/pdf", "pdf", Some(Pdf)),
        ("one-page.tif", "scan.tif", "image/tiff", "tif", Some(Tiff)),
        ("one-page.tif", "scan.tiff", "image/tiff", "tif", Some(Tiff)),
        (
            "sample.docx",
            "bill.docx",
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            "docx",
            None,
        ),
        ("sample.doc", "bill.doc", "application/msword", "doc", None),
        (
            "sample.xlsx",
            "log.xlsx",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            "xlsx",
            None,
        ),
        ("sample.xls", "log.xls", "application/vnd.ms-excel", "xls", None),
        ("sample.odt", "letter.odt", "application/vnd.oasis.opendocument.text", "odt", None),
        ("sample.ods", "log.ods", "application/vnd.oasis.opendocument.spreadsheet", "ods", None),
    ]
}

#[test]
fn accepts_every_type_from_the_fixtures_with_its_canonical_type() {
    for (fixture, name, mime, extension, preview) in accepted_cases() {
        let found = classify(name, &document_fixture(fixture))
            .unwrap_or_else(|e| panic!("{name} should be accepted: {e:?}"));
        assert_eq!(found.mime_type, mime, "{name}");
        assert_eq!(found.canonical_extension, extension, "{name}");
        assert_eq!(found.preview_kind, preview, "{name}");
    }
    let text = classify("note.txt", b"Bought at the range.\n").unwrap();
    assert_eq!((text.mime_type, text.preview_kind), ("text/plain", Some(PreviewKind::Text)));
    let csv = classify("rounds.csv", b"date,rounds\n2026-01-01,150\n").unwrap();
    assert_eq!((csv.mime_type, csv.preview_kind), ("text/csv", Some(PreviewKind::Text)));
    let rtf = classify("letter.rtf", b"{\\rtf1\\ansi Hello}").unwrap();
    assert_eq!((rtf.mime_type, rtf.preview_kind), ("application/rtf", None));
}

#[test]
fn compares_the_extension_without_regard_to_case() {
    assert_eq!(classify("RECEIPT.PDF", &document_fixture("three-pages.pdf")).unwrap().label, "PDF");
    assert_eq!(classify("Scan.Tiff", &document_fixture("one-page.tif")).unwrap().label, "TIFF");
    assert_eq!(classify("Bill.DocX", &document_fixture("sample.docx")).unwrap().label, "Word");
    assert_eq!(classify("NOTE.TXT", b"hello").unwrap().mime_type, "text/plain");
}

#[test]
fn a_damaged_pdf_or_tiff_that_keeps_its_signature_is_accepted() {
    // The viewer reports them in its own words (007 FR-006).
    for fixture in ["three-pages-truncated.pdf", "three-pages-bitflipped.pdf"] {
        assert!(classify("damaged.pdf", &document_fixture(fixture)).is_ok(), "{fixture}");
    }
    assert!(classify("locked.pdf", &document_fixture("password-protected.pdf")).is_ok());
    for tiff in hostile::hostile_tiffs() {
        assert!(classify(&tiff.name, &tiff.bytes).is_ok(), "{}", tiff.name);
    }
    assert!(classify("big.tif", &hostile::large_tiff(1_000_000).bytes).is_ok());
}

#[test]
fn the_pdf_signature_counts_within_the_first_1024_bytes_only() {
    let mut inside = vec![b' '; 1019];
    inside.extend_from_slice(b"%PDF-1.4");
    assert!(classify("a.pdf", &inside).is_ok(), "ends at byte 1024");

    let mut beyond = vec![b' '; 1020];
    beyond.extend_from_slice(b"%PDF-1.4");
    assert_eq!(classify("a.pdf", &beyond).unwrap_err().code(), "DOCUMENT_CONTENT_MISMATCH");
    assert!(classify("a.pdf", b"").is_err());
}

#[test]
fn every_tiff_byte_order_and_bigtiff_is_a_tiff() {
    for head in [b"II*\0", b"MM\0*", b"II+\0", b"MM\0+"] {
        let mut bytes = head.to_vec();
        bytes.extend_from_slice(&[0; 8]);
        assert!(classify("a.tif", &bytes).is_ok(), "{head:?}");
    }
    for head in [&b"II\0*"[..], b"MM*\0", b"II*"] {
        assert!(classify("a.tif", head).is_err(), "{head:?}");
    }
}

/// What an office suite writes passes the package checks, which crafted
/// packages fail on duplicate, equivalent or unlisted entries (007
/// research.md §2).
#[test]
fn accepts_what_libreoffice_writes() {
    for (fixture, extension) in [
        ("libreoffice.docx", "docx"),
        ("libreoffice.xlsx", "xlsx"),
        ("libreoffice.odt", "odt"),
        ("libreoffice.ods", "ods"),
    ] {
        let found = classify(fixture, &document_fixture(fixture))
            .unwrap_or_else(|e| panic!("{fixture} should be accepted: {e:?}"));
        assert_eq!(found.canonical_extension, extension, "{fixture}");
    }
}

#[test]
fn refuses_every_hostile_document_with_its_code() {
    let all = hostile::refused_documents();
    assert!(all.len() > 30, "the generators are all here");
    for hostile in all {
        let refusal = classify(&hostile.document.name, &hostile.document.bytes)
            .err()
            .unwrap_or_else(|| panic!("{} should be refused", hostile.document.name));
        assert_eq!(refusal.code(), hostile.refusal.code(), "{}", hostile.document.name);
        assert_eq!(
            matches!(refusal, Refusal::Photo { .. }),
            hostile.refusal == Owed::Photo,
            "{}: only .jpg, .jpeg and .png get the photo message",
            hostile.document.name
        );
    }
}

#[test]
fn the_photo_message_sends_the_user_to_photos_and_the_other_names_the_types() {
    let photo = classify("scan.jpg", &hostile::jpg().bytes).unwrap_err();
    assert_eq!(photo.message(), "scan.jpg is a photo. Add it under Photos instead.");

    let exe = classify("setup.exe", &hostile::exe().bytes).unwrap_err();
    for label in [
        "PDF",
        "TIFF",
        "Plain text",
        "CSV",
        "RTF",
        "Word",
        "Spreadsheet",
        "OpenDocument text",
        "OpenDocument spreadsheet",
    ] {
        assert!(exe.message().contains(label), "{label} in {}", exe.message());
    }
    assert!(exe.message().contains("setup.exe"));
}

#[test]
fn a_refusal_becomes_a_command_error_with_its_code_and_message() {
    let error: hoplodex_lib::commands::CommandError =
        classify("scan.png", &hostile::png().bytes).unwrap_err().into();
    assert_eq!(error.code, "DOCUMENT_TYPE_NOT_ALLOWED");
    assert_eq!(error.message, "scan.png is a photo. Add it under Photos instead.");

    let error: hoplodex_lib::commands::CommandError =
        classify("receipt.pdf", &hostile::html_named_pdf().bytes).unwrap_err().into();
    assert_eq!(error.code, "DOCUMENT_CONTENT_MISMATCH");
    assert!(error.message.contains("receipt.pdf"));
}

#[test]
fn hyperlinks_pictures_charts_and_rtf_fields_are_accepted() {
    for plain in
        [hostile::docx_with_hyperlink(), hostile::docx_with_chart_workbook(), hostile::plain_rtf()]
    {
        assert!(classify(&plain.name, &plain.bytes).is_ok(), "{}", plain.name);
    }
}

#[test]
fn a_package_whose_headers_differ_only_in_time_is_accepted() {
    let edited = hostile::docx_with_differing_times();
    assert!(classify(&edited.name, &edited.bytes).is_ok());
}

/// Some writers give Zip64 sizes in every local header, even for small parts.
/// They are compared like the others: accepted while they agree with the
/// central directory, refused once one doesn't.
#[test]
fn zip64_sizes_in_local_headers_are_compared() {
    use std::io::{Cursor, Read, Write};
    let mut sample = zip::ZipArchive::new(Cursor::new(document_fixture("sample.docx"))).unwrap();
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Stored)
        .large_file(true);
    for index in 0..sample.len() {
        let mut part = sample.by_index(index).unwrap();
        let mut content = Vec::new();
        part.read_to_end(&mut content).unwrap();
        writer.start_file(part.name().unwrap().into_owned(), options).unwrap();
        writer.write_all(&content).unwrap();
    }
    let mut bytes = writer.finish().unwrap().into_inner();
    assert_eq!(&bytes[18..26], &[0xFF; 8], "the first local header defers its sizes to Zip64");
    assert!(classify("zip64.docx", &bytes).is_ok());

    // The first entry's Zip64 extra field follows its name; its first value
    // is the uncompressed size.
    let extra = 30 + usize::from(u16::from_le_bytes([bytes[26], bytes[27]]));
    assert_eq!(&bytes[extra..extra + 2], &[1, 0], "a Zip64 extra field");
    bytes[extra + 4] ^= 1;
    assert_eq!(classify("zip64.docx", &bytes).unwrap_err().code(), "DOCUMENT_CONTENT_MISMATCH");
}

#[test]
fn an_embedded_object_or_outside_link_is_named_in_the_refusal() {
    let refused = classify("letter.rtf", &hostile::rtf_with_object().bytes).unwrap_err();
    assert_eq!(
        refused.message(),
        "letter.rtf isn't a real RTF document, or it holds macros, scripts, web page code, \
         embedded objects or links that load outside content, so it can't be kept as a document."
    );
}

#[test]
fn a_file_with_no_extension_is_not_allowed() {
    assert_eq!(classify("receipt", b"%PDF-1.4").unwrap_err().code(), "DOCUMENT_TYPE_NOT_ALLOWED");
    assert_eq!(classify("receipt.", b"%PDF-1.4").unwrap_err().code(), "DOCUMENT_TYPE_NOT_ALLOWED");
}

#[test]
fn only_the_last_extension_and_the_last_path_component_count() {
    assert!(classify("receipt.exe.pdf", &document_fixture("three-pages.pdf")).is_ok());
    assert!(classify("C:\\Users\\me\\receipt.pdf", &document_fixture("three-pages.pdf")).is_ok());
    assert!(classify("receipt.pdf.exe", &document_fixture("three-pages.pdf")).is_err());
}

#[test]
fn text_may_mention_markup_but_not_start_with_it() {
    assert!(classify("note.txt", b"Use <html> tags in the page.\n").is_ok());
    assert!(classify("note.txt", b"a < b and <svg is later\n").is_ok());
    assert!(classify("note.txt", b"< html>").is_ok(), "a space after < is not markup");
    assert!(classify("note.txt", b"<3 the range\n").is_ok());
    assert!(classify("empty.txt", b"").is_ok());
    assert!(classify("note.txt", b"   \n").is_ok());

    // Only the first 512 bytes count, after the whitespace.
    let mut late = vec![b'a'; 600];
    late.extend_from_slice(b"<html>");
    assert!(classify("note.txt", &late).is_ok());

    // A UTF-16 byte order mark does not hide it.
    let utf16: Vec<u8> = [0xFF, 0xFE]
        .into_iter()
        .chain("<html>".encode_utf16().flat_map(u16::to_le_bytes))
        .collect();
    assert_eq!(classify("note.txt", &utf16).unwrap_err().code(), "DOCUMENT_CONTENT_MISMATCH");
}

#[test]
fn a_zip_declaring_gigabytes_is_classified_from_its_directory() {
    let bomb = hostile::docx_declaring_gigabytes();
    crate::support::assert_budget(&bomb.name, Duration::from_millis(50), || {
        let started = Instant::now();
        let result = classify(&bomb.name, &bomb.bytes);
        let took = started.elapsed();
        assert!(result.is_ok(), "{result:?}");
        assert!(took < Duration::from_secs(30), "{}: {took:?}", bomb.name);
        took
    });
}

/// Refused, and quickly: what a hostile file costs before it is refused.
fn refused_within(document: &hostile::Generated, budget: Duration) {
    crate::support::assert_budget(&document.name, budget, || {
        let started = Instant::now();
        let result = classify(&document.name, &document.bytes);
        let took = started.elapsed();
        assert_eq!(result.unwrap_err().code(), "DOCUMENT_CONTENT_MISMATCH", "{}", document.name);
        assert!(took < Duration::from_secs(30), "{}: {took:?}", document.name);
        took
    });
}

/// A 1 MiB DOC whose DIFAT lists one sector as every FAT sector took 1 GiB
/// and 3 s before it was refused, and a 30 MiB one ended the app (code
/// scanning alert #92).
#[test]
fn a_doc_listing_one_fat_sector_over_and_over_is_refused_from_its_header() {
    let bomb = hostile::doc_listing_one_fat_sector_over_and_over(1 << 20);
    assert!(bomb.bytes.len() <= 1 << 20);
    refused_within(&bomb, Duration::from_millis(50));

    // A FAT sector listed twice is refused, though `cfb` would take it.
    let once = hostile::doc_with_a_free_fat_sector(false);
    assert_eq!(classify(&once.name, &once.bytes).unwrap().canonical_extension, "doc");
    let twice = hostile::doc_with_a_free_fat_sector(true);
    assert!(cfb::CompoundFile::open(std::io::Cursor::new(&twice.bytes)).is_ok());
    refused_within(&twice, Duration::from_millis(50));
}

/// A compound file's directory is read only up to 4,096 entries, and its
/// storages only 32 deep: a 30 MiB DOC of nested storages took 20 minutes
/// (code scanning alert #93).
#[test]
fn a_doc_is_judged_only_within_its_entry_and_depth_limits() {
    // The root, `WordDocument` and `ObjectPool`, then the storages.
    let at_limit = hostile::doc_with_storages(4096 - 3);
    crate::support::assert_budget(&at_limit.name, Duration::from_millis(100), || {
        let started = Instant::now();
        assert_eq!(classify(&at_limit.name, &at_limit.bytes).unwrap().canonical_extension, "doc");
        let took = started.elapsed();
        assert!(took < Duration::from_secs(30), "{}: {took:?}", at_limit.name);
        took
    });
    refused_within(&hostile::doc_with_storages(4096 - 2), Duration::from_millis(50));

    let deepest = hostile::doc_with_nested_storages("Nested", 32);
    assert_eq!(classify(&deepest.name, &deepest.bytes).unwrap().canonical_extension, "doc");
    refused_within(&hostile::doc_with_nested_storages("Nested", 33), Duration::from_millis(50));
    // A path drops `.` from its components, but not from the depth.
    refused_within(&hostile::doc_with_nested_storages(".", 33), Duration::from_millis(50));
}

/// An 8 MiB DOCX ending in 1,561 end-of-directory records, each with its
/// own Zip64 record, took seconds before it was refused (code scanning alert
/// #94). Sixteen end records in the last 64 KiB are allowed (a document's
/// charts each store a workbook, with its own end record), and where they
/// defer to Zip64, sixteen Zip64 records of at most 65,535 entries and a
/// kilobyte of extensible data.
#[test]
fn a_package_with_many_end_records_is_refused_from_its_tail() {
    refused_within(&hostile::docx_with_many_end_records(8 << 20, 1561), Duration::from_millis(50));

    let sixteen = hostile::docx_with_end_records_in_its_comment(15);
    assert_eq!(classify(&sixteen.name, &sixteen.bytes).unwrap().canonical_extension, "docx");
    refused_within(&hostile::docx_with_end_records_in_its_comment(16), Duration::from_millis(50));

    let zip64 = hostile::docx_in_zip64_form(15, 0xFFFF, 44 + 1024);
    assert_eq!(classify(&zip64.name, &zip64.bytes).unwrap().canonical_extension, "docx");
    refused_within(&hostile::docx_in_zip64_form(16, 0xFFFF, 44), Duration::from_millis(50));
    refused_within(&hostile::docx_in_zip64_form(1, 0x1_0000, 44), Duration::from_millis(50));
    // zip reads a Zip64 record's whole declared length for each end record it tries.
    refused_within(&hostile::docx_in_zip64_form(1, 0, 44 + 1025), Duration::from_millis(50));
    // Only where the locator points is looked at: elsewhere, those bytes are a part's.
    let stray = hostile::docx_in_zip64_form_with_a_stray_record();
    assert_eq!(classify(&stray.name, &stray.bytes).unwrap().canonical_extension, "docx");
}

#[test]
fn an_office_package_is_judged_by_its_main_part_and_its_parts() {
    let docx = document_fixture("sample.docx");
    // A Word package named as a spreadsheet, and the reverse.
    assert_eq!(classify("a.xlsx", &docx).unwrap_err().code(), "DOCUMENT_CONTENT_MISMATCH");
    assert_eq!(
        classify("a.docx", &document_fixture("sample.xlsx")).unwrap_err().code(),
        "DOCUMENT_CONTENT_MISMATCH"
    );
    // OpenDocument text named as a spreadsheet; compound file named as ZIP.
    assert!(classify("a.ods", &document_fixture("sample.odt")).is_err());
    assert!(classify("a.docx", &document_fixture("sample.doc")).is_err());
    assert!(classify("a.xls", &document_fixture("sample.doc")).is_err(), "no Workbook stream");
    assert!(classify("a.doc", &document_fixture("sample.xls")).is_err(), "no WordDocument stream");
    assert!(classify("a.rtf", &docx).is_err());
}

#[test]
fn the_list_is_in_table_order_with_its_labels_and_preview_kinds() {
    let all = document_types::all();
    let mut labels: Vec<&str> = Vec::new();
    for t in all {
        if labels.last() != Some(&t.label) {
            labels.push(t.label);
        }
    }
    assert_eq!(
        labels,
        [
            "PDF",
            "TIFF",
            "Plain text",
            "CSV",
            "RTF",
            "Word",
            "Spreadsheet",
            "OpenDocument text",
            "OpenDocument spreadsheet"
        ]
    );
    let extensions: Vec<&[&str]> = all.iter().map(|t| t.extensions).collect();
    assert_eq!(
        extensions,
        [
            &["pdf"][..],
            &["tif", "tiff"],
            &["txt"],
            &["csv"],
            &["rtf"],
            &["doc"],
            &["docx"],
            &["xls"],
            &["xlsx"],
            &["odt"],
            &["ods"]
        ]
    );
    let kinds: Vec<(&str, Option<PreviewKind>)> =
        all.iter().map(|t| (t.extensions[0], t.preview_kind)).collect();
    assert_eq!(
        kinds,
        [
            ("pdf", Some(PreviewKind::Pdf)),
            ("tif", Some(PreviewKind::Tiff)),
            ("txt", Some(PreviewKind::Text)),
            ("csv", Some(PreviewKind::Text)),
            ("rtf", None),
            ("doc", None),
            ("docx", None),
            ("xls", None),
            ("xlsx", None),
            ("odt", None),
            ("ods", None),
        ]
    );
}

#[test]
fn from_recorded_finds_each_canonical_type_and_nothing_else() {
    for t in document_types::all() {
        assert_eq!(from_recorded(t.mime_type), Some(t));
    }
    for other in ["image/jpeg", "image/png", "application/octet-stream", "", "APPLICATION/PDF"] {
        assert!(from_recorded(other).is_none(), "{other}");
    }
}

#[test]
fn list_document_types_gives_the_list_in_the_contracts_shape() {
    let listed = document_ops::list_document_types();
    assert_eq!(listed.len(), 11);
    let value = serde_json::to_value(listed).unwrap();
    assert_eq!(
        value[0],
        json!({
            "label": "PDF",
            "extensions": ["pdf"],
            "mimeType": "application/pdf",
            "previewKind": "pdf"
        })
    );
    assert_eq!(value[1]["extensions"], json!(["tif", "tiff"]));
    assert_eq!(value[1]["previewKind"], json!("tiff"));
    assert_eq!(value[4]["previewKind"], json!(null));
    assert_eq!(value[10]["label"], json!("OpenDocument spreadsheet"));
}

/// Writes the fuzz target's seed corpus (docs/development/testing.md) into
/// `HOPLODEX_FUZZ_CORPUS`: every fixture, every hostile document of 007
/// T004 and the bounded ones above at small sizes, and each type's bare
/// signature, each as its name, a NUL and its bytes.
#[test]
#[ignore = "run by hand to seed the fuzz corpus"]
fn writes_the_fuzz_seeds() {
    let Some(dir) = std::env::var_os("HOPLODEX_FUZZ_CORPUS").map(std::path::PathBuf::from) else {
        eprintln!("not run: this test writes the fuzz seeds only into HOPLODEX_FUZZ_CORPUS");
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    let mut seeds: Vec<(String, Vec<u8>)> = Vec::new();
    let fixtures =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/documents");
    for entry in std::fs::read_dir(fixtures).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        if !name.ends_with(".md") && !name.ends_with(".py") {
            seeds.push((name.clone(), document_fixture(&name)));
        }
    }
    let generated = hostile::refused_documents()
        .into_iter()
        .map(|h| h.document)
        .chain(hostile::hostile_tiffs())
        .chain([
            hostile::docx_with_hyperlink(),
            hostile::docx_with_chart_workbook(),
            hostile::plain_rtf(),
            hostile::docx_with_differing_times(),
            hostile::docx_declaring_gigabytes(),
            hostile::doc_listing_one_fat_sector_over_and_over(64 << 10),
            hostile::doc_with_a_free_fat_sector(false),
            hostile::doc_with_a_free_fat_sector(true),
            hostile::doc_with_storages(64),
            hostile::doc_with_nested_storages("Nested", 33),
            hostile::docx_with_many_end_records(96 << 10, 20),
            hostile::docx_with_end_records_in_its_comment(16),
            hostile::docx_in_zip64_form(2, 0xFFFF, 44 + 1024),
            hostile::docx_in_zip64_form_with_a_stray_record(),
        ]);
    seeds.extend(generated.map(|g| (g.name, g.bytes)));
    for (name, bytes) in [
        ("a.pdf", &b"%PDF-1.7\n"[..]),
        ("a.tif", b"II*\0"),
        ("a.tiff", b"MM\0+"),
        ("a.txt", b"\xFF\xFE<\0h\0t\0m\0l\0"),
        ("a.csv", b"\xEF\xBB\xBF date,rounds\n"),
        ("a.rtf", b"{\\rtf1\\ansi Hello}"),
        ("a.doc", b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1"),
        ("a.xls", b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1"),
        ("a.docx", b"PK\x03\x04"),
        ("a.xlsx", b"PK\x03\x04"),
        ("a.odt", b"PK\x03\x04"),
        ("a.ods", b"PK\x03\x04"),
    ] {
        seeds.push((name.to_owned(), bytes.to_vec()));
    }
    for (index, (name, bytes)) in seeds.into_iter().enumerate() {
        let mut input = name.into_bytes();
        input.push(0);
        input.extend(bytes);
        std::fs::write(dir.join(format!("seed-{index:03}")), input).unwrap();
    }
}
