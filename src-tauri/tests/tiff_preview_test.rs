//! The TIFF preview against the real render helper (007 T032;
//! 007 research.md §11, §14, §20): `open_preview` starts `CARGO_BIN_EXE_hoplodex
//! --render-helper`, `render_preview_page` asks it for pages, and the
//! crafted TIFFs of 007 T004 fail cleanly. Real SQLCipher databases in temp
//! directories. How the preview ends at a lock, close, switch, sleep and
//! shutdown is lock_test.rs's (007 T036).
//!
//! Assumed API (007 T048, T049, T053, T054; shapes in
//! tests/support/preview_support.rs): `commands::preview::PreviewEnv {
//! helper_limits: HelperLimits, .. }` and `ops::{open_preview, close_preview,
//! render_preview_page(&Session, id, page, width_px) -> Result<Vec<u8>>}`;
//! `services::preview::HelperLimits { load, render }` (`Duration`s), whose
//! `Default` is the contract's 20 s and 10 s. Assumes preview ids count up
//! by one in a session, and that `close_preview(id)` ends a `Load` still
//! running for that id without waiting for the session's lock.

#[path = "support/preview_support.rs"]
mod preview_support;
mod support;

use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use hoplodex_lib::commands::preview::ops as preview;
use serde_json::Value;
use support::document_fixture;
use support::hostile_documents as hostile;
use tempfile::TempDir;

use preview_support::{Fixture, any_file_holds, assert_gone, png_size, wait_for_helper_child};
// Only the Unix-only kill test below waits for a helper by process id.
#[cfg(unix)]
use preview_support::wait_until_gone;

/// The tests of this file share one process, and several of them look at
/// every render helper that process has as a child (`helper_children`), so
/// they run one at a time.
fn serial() -> std::sync::MutexGuard<'static, ()> {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner())
}

fn code_of<T: std::fmt::Debug>(result: Result<T, hoplodex_lib::commands::CommandError>) -> String {
    result.unwrap_err().code
}

fn render(world: &Fixture, id: u64, page: u32, width: u32) -> Result<Vec<u8>, String> {
    preview::render_preview_page(&world.session, world.session.current_id(), id, page, width)
        .map_err(|e| e.code)
}

fn pages_of(info: &Value) -> Vec<(f64, f64)> {
    info["pages"]
        .as_array()
        .unwrap_or_else(|| panic!("no pages in {info}"))
        .iter()
        .map(|p| (p["width"].as_f64().unwrap(), p["height"].as_f64().unwrap()))
        .collect()
}

/// The first page's size in points as the TIFF's own tags give it: its
/// pixels over its DPI, or 200 DPI without the tags (007 research.md §11).
fn expected_first_page_points(tiff: &[u8]) -> (f64, f64) {
    let little = &tiff[..2] == b"II";
    let u16_at = |at: usize| {
        let b = [tiff[at], tiff[at + 1]];
        if little { u16::from_le_bytes(b) } else { u16::from_be_bytes(b) }
    };
    let u32_at = |at: usize| {
        let b = [tiff[at], tiff[at + 1], tiff[at + 2], tiff[at + 3]];
        if little { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }
    };
    let ifd = u32_at(4) as usize;
    let (mut width, mut height) = (0.0, 0.0);
    let (mut x_res, mut y_res, mut unit) = (None, None, 2u16);
    for i in 0..u16_at(ifd) as usize {
        let entry = ifd + 2 + 12 * i;
        let (tag, kind) = (u16_at(entry), u16_at(entry + 2));
        let value = if kind == 3 { u16_at(entry + 8) as u32 } else { u32_at(entry + 8) };
        let rational = |at: usize| u32_at(at) as f64 / u32_at(at + 4) as f64;
        match tag {
            256 => width = value as f64,
            257 => height = value as f64,
            282 => x_res = Some(rational(value as usize)),
            283 => y_res = Some(rational(value as usize)),
            296 => unit = value as u16,
            _ => {}
        }
    }
    let per_inch = |res: Option<f64>| match (res, unit) {
        (Some(r), 2) => r,
        (Some(r), 3) => r * 2.54,
        _ => 200.0,
    };
    (width * 72.0 / per_inch(x_res), height * 72.0 / per_inch(y_res))
}

/// Sets the compression tag of page `page` (0-based) of a little-endian TIFF
/// to a value no decoder knows, leaving every other page alone.
fn break_compression_of(tiff: &mut [u8], page: usize, value: u16) {
    let mut ifd = u32::from_le_bytes(tiff[4..8].try_into().unwrap()) as usize;
    for current in 0.. {
        let count = u16::from_le_bytes([tiff[ifd], tiff[ifd + 1]]) as usize;
        if current == page {
            for i in 0..count {
                let entry = ifd + 2 + 12 * i;
                if u16::from_le_bytes([tiff[entry], tiff[entry + 1]]) == 259 {
                    tiff[entry + 8..entry + 10].copy_from_slice(&value.to_le_bytes());
                    return;
                }
            }
            panic!("no compression tag on page {page}");
        }
        let next = ifd + 2 + 12 * count;
        ifd = u32::from_le_bytes(tiff[next..next + 4].try_into().unwrap()) as usize;
        assert_ne!(ifd, 0, "no page {page}");
    }
}

// --- Opening and rendering (007 US1-2, US1-3) -----------------------------------

#[test]
fn a_single_page_opens_with_its_size_in_points_at_its_dpi() {
    let _serial = serial();
    let world = Fixture::new();
    let bytes = document_fixture("one-page.tif");
    let (want_w, want_h) = expected_first_page_points(&bytes);
    let id = world.add("one-page.tif", &bytes);

    let info = world.open_ok(id);

    assert_eq!(info["kind"], "tiff");
    assert_eq!(info["documentId"], id);
    let pages = pages_of(&info);
    assert_eq!(pages.len(), 1);
    assert!((pages[0].0 - want_w).abs() < 0.5 && (pages[0].1 - want_h).abs() < 0.5, "{pages:?}");
    assert!(world.helper_pid().is_some_and(|pid| !preview_support::process_is_gone(pid)));
}

#[test]
fn without_dpi_tags_a_page_is_sized_at_200_dpi() {
    let _serial = serial();
    let world = Fixture::new();
    // 48 x 48 pixels and no resolution tags: 48 * 72 / 200 points.
    let id = world.add("scan.tif", &hostile::tiff(1).bytes);

    let pages = pages_of(&world.open_ok(id));

    assert_eq!(pages.len(), 1);
    assert!((pages[0].0 - 17.28).abs() < 0.01 && (pages[0].1 - 17.28).abs() < 0.01, "{pages:?}");
}

#[test]
fn four_pages_open_and_each_renders_to_the_width_asked() {
    let _serial = serial();
    let world = Fixture::new();
    let id = world.add("four-pages-mixed.tif", &document_fixture("four-pages-mixed.tif"));

    let info = world.open_ok(id);
    let preview_id = Fixture::id_of(&info);

    assert_eq!(pages_of(&info).len(), 4);
    let helper = world.helper_pid().unwrap();
    for page in 0..4 {
        let png =
            render(&world, preview_id, page, 100).unwrap_or_else(|e| panic!("page {page}: {e}"));
        let (width, height) = png_size(&png);
        assert_eq!(width, 100, "page {page}");
        assert!(height > 0);
    }
    assert_eq!(world.helper_pid(), Some(helper), "one helper for the whole preview");
}

/// The human-testing seed's scan (SOURCE.md): three US Letter pages at
/// 200 DPI, 1-bit CCITT G4, so the viewer shows a real-sized document and
/// not a thumbnail zoomed to fit.
#[test]
fn the_seeded_bill_of_sale_scan_is_three_letter_pages_at_200_dpi() {
    let _serial = serial();
    let world = Fixture::new();
    let id = world.add("bill-of-sale-scan.tif", &document_fixture("bill-of-sale-scan.tif"));

    let info = world.open_ok(id);

    assert_eq!(info["kind"], "tiff");
    let pages = pages_of(&info);
    assert_eq!(pages.len(), 3);
    for (n, (width, height)) in pages.iter().enumerate() {
        assert!((width - 612.0).abs() < 0.5 && (height - 792.0).abs() < 0.5, "page {n}: {pages:?}");
    }
    let png = render(&world, Fixture::id_of(&info), 0, 800).unwrap();
    let (width, height) = png_size(&png);
    assert_eq!(width, 800);
    assert!((1034..=1036).contains(&height), "800 px wide, so about 1035 high: {height}");
}

#[test]
fn a_page_with_an_unsupported_compression_fails_alone() {
    let _serial = serial();
    let world = Fixture::new();
    let mut tiff = hostile::tiff(3).bytes;
    break_compression_of(&mut tiff, 1, 9999);
    let preview_id = Fixture::id_of(&world.open_ok(world.add("mixed.tif", &tiff)));

    assert!(render(&world, preview_id, 0, 48).is_ok());
    assert_eq!(render(&world, preview_id, 1, 48).unwrap_err(), "PREVIEW_PAGE_FAILED");
    assert!(render(&world, preview_id, 2, 48).is_ok(), "the others still render");
    assert!(render(&world, preview_id, 0, 48).is_ok());
}

#[test]
fn an_unreadable_first_ifd_fails_the_open_as_damaged() {
    let _serial = serial();
    let world = Fixture::new();
    let mut past_the_end = hostile::tiff(1).bytes;
    past_the_end[4..8].copy_from_slice(&1_000_000u32.to_le_bytes());
    let header_only = b"II*\0\x08\0\0\0".to_vec();

    for (name, bytes) in [("past-the-end.tif", past_the_end), ("header-only.tif", header_only)] {
        let id = world.add(name, &bytes);

        assert_eq!(code_of(world.open(id)), "PREVIEW_DAMAGED", "{name}");

        assert_eq!(world.helper_pid(), None, "no preview is left open");
        assert!(
            world.session.read(world.session.current_id(), |_| Ok(())).is_ok(),
            "the session is usable"
        );
    }
}

#[test]
fn each_crafted_tiff_fails_cleanly_and_the_session_stays_usable() {
    let _serial = serial();
    let mut world = Fixture::new();
    // The 2^31-page chain and the 100,000 x 100,000 page have to stop at a
    // limit: keep the wait short.
    world.preview.env.helper_limits.load = Duration::from_secs(8);
    world.preview.env.helper_limits.render = Duration::from_secs(8);
    let good = world.add("good.tif", &document_fixture("one-page.tif"));

    for crafted in hostile::hostile_tiffs() {
        let id = world.add(&crafted.name, &crafted.bytes);
        // Each try opens the document again.
        support::assert_budget(&crafted.name, Duration::from_secs(40), || {
            let started = Instant::now();
            match world.open(id) {
                Err(e) => assert!(
                    ["PREVIEW_DAMAGED", "PREVIEW_FAILED"].contains(&e.code.as_str()),
                    "{}: {}",
                    crafted.name,
                    e.code
                ),
                Ok(info) => {
                    let preview_id = Fixture::id_of(&info);
                    for page in 0..pages_of(&info).len().min(3) as u32 {
                        if let Err(code) = render(&world, preview_id, page, 64) {
                            assert!(
                                ["PREVIEW_PAGE_FAILED", "PREVIEW_FAILED"].contains(&code.as_str()),
                                "{} page {page}: {code}",
                                crafted.name
                            );
                        }
                    }
                    world.close(preview_id);
                }
            }
            started.elapsed()
        });
        assert_eq!(world.helper_pid(), None, "{}", crafted.name);
        assert!(
            world.session.read(world.session.current_id(), |_| Ok(())).is_ok(),
            "{}: the session is usable",
            crafted.name
        );
        assert_eq!(
            world.open_ok(good)["kind"],
            "tiff",
            "{}: and so is the next preview",
            crafted.name
        );
    }
}

/// A one-page gray TIFF whose one strip is `jpeg` (compression 7), with
/// `tables` as its JPEGTables tag.
fn jpeg_tiff(width: u32, height: u32, jpeg: &[u8], tables: Option<[u8; 2]>) -> Vec<u8> {
    let mut entries: Vec<(u16, u16, u32, u32)> = vec![
        (256, 4, 1, width),
        (257, 4, 1, height),
        (258, 3, 1, 8),
        (259, 3, 1, 7),
        (262, 3, 1, 1),
        (273, 4, 1, 0),
        (277, 3, 1, 1),
        (278, 4, 1, height),
        (279, 4, 1, jpeg.len() as u32),
    ];
    if let Some([a, b]) = tables {
        entries.push((347, 7, 2, u32::from_le_bytes([a, b, 0, 0])));
    }
    entries[5].3 = 8 + 2 + entries.len() as u32 * 12 + 4;
    let mut tiff = b"II*\0\x08\0\0\0".to_vec();
    tiff.extend((entries.len() as u16).to_le_bytes());
    for (tag, kind, count, value) in entries {
        tiff.extend(tag.to_le_bytes());
        tiff.extend(kind.to_le_bytes());
        tiff.extend(count.to_le_bytes());
        tiff.extend(value.to_le_bytes());
    }
    tiff.extend([0; 4]);
    tiff.extend(jpeg);
    tiff
}

/// code scanning alert untrusted-images/cwe-835/src-tauri/src/models/photo.rs#generate_thumbnail,
/// the same decoder in the render helper: a JPEG strip that is little but
/// Extended XMP segments, which would take minutes to read, renders well
/// within the helper's 10 s.
#[test]
fn a_jpeg_page_full_of_extended_xmp_segments_renders() {
    let _serial = serial();
    let world = Fixture::new();
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new(&mut jpeg)
        .encode_image(&image::GrayImage::new(16, 16))
        .unwrap();
    let bytes = jpeg_tiff(16, 16, &support::full_of_extended_xmp(&jpeg, 16 << 20), None);
    let id = world.add("scan.tif", &bytes);
    let preview_id = Fixture::id_of(&world.open_ok(id));

    let png = render(&world, preview_id, 0, 16).expect("the page renders");
    assert_eq!(png_size(&png), (16, 16));
}

/// A JPEG strip is held to the 100 scans a JPEG photo is.
#[test]
fn a_jpeg_page_of_more_than_100_scans_fails_to_render() {
    let _serial = serial();
    let world = Fixture::new();
    for (name, scans, renders) in [("most.tif", 100, true), ("more.tif", 101, false)] {
        let id = world.add(name, &jpeg_tiff(8, 8, &support::jpeg_of_scans(1, scans), None));
        let preview_id = Fixture::id_of(&world.open_ok(id));
        assert_eq!(render(&world, preview_id, 0, 8).is_ok(), renders, "{scans} scans");
    }
}

/// With a JPEGTables tag the decoder is handed the strip from its third byte,
/// even when the tables are only the two bytes it drops, so the scans are
/// counted from there: read from the strip's first byte, the start of picture
/// takes the comment marker after it for a length, and ends at a scan and an
/// end of picture inside a comment.
#[test]
fn a_jpeg_page_with_two_byte_tables_hides_no_scans() {
    let _serial = serial();
    let world = Fixture::new();
    for (name, scans, renders) in [("few.tif", 3, true), ("many.tif", 101, false)] {
        // Two bytes the decoder never sees, then comments of 65,000 and 1,000.
        let mut strip = vec![0, 0, 0xFF, 0xD8, 0xFF, 0xFE, 0xFD, 0xE8];
        strip.resize(6 + 65_000, 0);
        strip.extend([0xFF, 0xFE, 0x03, 0xE8]);
        strip.resize(strip.len() + 998, 0);
        strip[65_538..65_544].copy_from_slice(&[0xFF, 0xDA, 0x00, 0x02, 0xFF, 0xD9]);
        strip.extend(&support::jpeg_of_scans(1, scans)[2..]);

        let id = world.add(name, &jpeg_tiff(8, 8, &strip, Some([0xFF, 0xD9])));
        let preview_id = Fixture::id_of(&world.open_ok(id));
        assert_eq!(render(&world, preview_id, 0, 8).is_ok(), renders, "{scans} scans");
    }
}

// --- Closing at once (007 spec.md Edge Cases, "A large document") --------------------

/// A valid TIFF of 4096 x 7680 pixels, made once: the largest a connection
/// reads (`db::MAX_VALUE_BYTES`, 31 MiB), just over the 30 MiB a new document may
/// be (001 FR-010, amended 2026-11-04), so it is stored as a database made before
/// that limit holds it.
fn large() -> &'static hostile::Generated {
    static LARGE: OnceLock<hostile::Generated> = OnceLock::new();
    LARGE.get_or_init(|| {
        let large = hostile::gray_tiff(LARGE_WIDTH, 30 * 1024 * 1024);
        assert!(large.bytes.len() <= hoplodex_lib::db::MAX_VALUE_BYTES as usize);
        large
    })
}

const LARGE_WIDTH: u32 = 4096;

#[test]
fn closing_during_the_load_of_a_large_tiff_is_prompt_and_kills_the_helper() {
    let _serial = serial();
    let world = Fixture::new();
    let large_id = world.add_stored(&large().name, &large().bytes);
    let text = world.add("note.txt", b"hello");
    // Each try opens the TIFF again and closes it while it loads.
    support::assert_budget("close_preview and the next read", Duration::from_millis(100), || {
        // Learn where the session's preview ids are, so the id of the next open
        // is known before `open_preview` returns it.
        let current = Fixture::id_of(&world.open_ok(text));
        world.close(current);
        let next = current + 1;

        let (opener, took) = {
            let (session, preview_env) = (world.session.clone(), &world.preview.env);
            std::thread::scope(|scope| {
                let opening = scope.spawn(|| {
                    preview::open_preview(&session, session.current_id(), preview_env, large_id)
                });
                let pid = wait_for_helper_child(Duration::from_secs(10));
                if pid.is_none() && cfg!(not(target_os = "linux")) {
                    std::thread::sleep(Duration::from_millis(20));
                }

                let started = Instant::now();
                preview::close_preview(&world.session, world.session.current_id(), next).unwrap();
                let closed_in = started.elapsed();
                let usable_at = Instant::now();
                world.session.read(world.session.current_id(), |_| Ok(())).unwrap();
                let usable_in = usable_at.elapsed();
                println!("close_preview took {closed_in:?}, the next read waited {usable_in:?}");

                if let Some(pid) = pid {
                    assert_gone(pid, "after close_preview");
                }
                (opening.join().unwrap(), closed_in.max(usable_in))
            })
        };

        // Either the load had finished (and the close ended the preview) or it
        // was cut short; no preview is left open either way.
        drop(opener);
        assert_eq!(world.helper_pid(), None);
        assert!(preview_support::helper_children().is_empty());
        took
    });
}

// The load limit is far past the test's own guard, so only the close can end
// this load (007 FR-014).
#[cfg(unix)]
#[test]
fn closing_during_a_load_that_never_answers_ends_it() {
    use std::os::unix::fs::PermissionsExt;

    let _serial = serial();
    let mut world = Fixture::new();
    let tiff = world.add("one.tif", &document_fixture("one-page.tif"));
    let text = world.add("note.txt", b"hello");
    // Where the session's preview ids are, so the next open's id is known.
    let current = Fixture::id_of(&world.open_ok(text));
    world.close(current);
    let stand_in = tempfile::TempDir::new().unwrap();
    let exe = stand_in.path().join("helper");
    std::fs::write(&exe, "#!/bin/sh\necho $$ > \"${0%/*}/pid\"\nexec /bin/sleep 600\n").unwrap();
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    world.preview.env.helper_exe = exe;
    world.preview.env.helper_limits.load = Duration::from_secs(600);

    let (session, preview_env) = (world.session.clone(), world.preview.env.clone());
    let (opened, opening) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let ended = preview::open_preview(&session, session.current_id(), &preview_env, tiff);
        opened.send(ended.map(drop)).ok();
    });
    let started = Instant::now();
    let pid: u32 = loop {
        let written = std::fs::read_to_string(stand_in.path().join("pid")).unwrap_or_default();
        if let Some(pid) = written.strip_suffix('\n') {
            break pid.parse().unwrap();
        }
        assert!(started.elapsed() < Duration::from_secs(30), "the stand-in never ran");
        std::thread::sleep(Duration::from_millis(1));
    };

    let session = world.session.clone();
    let (done, closed) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        preview::close_preview(&session, session.current_id(), current + 1).unwrap();
        session.read(session.current_id(), |_| Ok(())).unwrap();
        done.send(()).ok();
    });
    closed.recv_timeout(Duration::from_secs(30)).expect("the close waited for the load");
    // Cut short either way it reports it.
    let _ = opening.recv_timeout(Duration::from_secs(30)).expect("the load never ended");
    assert_gone(pid, "after close_preview");
    assert_eq!(world.helper_pid(), None);
}

// --- A crashing helper (007 research.md §11 "Failures") ---------------------------

#[cfg(unix)]
#[test]
fn a_killed_helper_fails_that_page_is_restarted_and_a_third_crash_ends_the_preview() {
    let _serial = serial();
    let world = Fixture::new();
    let id = world.add("three.tif", &hostile::tiff(3).bytes);
    let preview_id = Fixture::id_of(&world.open_ok(id));
    let kill = |pid: u32| {
        // SAFETY: SIGKILL to a child this test started.
        assert_eq!(unsafe { libc::kill(pid as i32, libc::SIGKILL) }, 0);
        assert!(wait_until_gone(pid, Duration::from_secs(3)));
    };

    let mut seen = vec![world.helper_pid().unwrap()];
    for crash in 1..=2 {
        kill(*seen.last().unwrap());
        assert_eq!(
            render(&world, preview_id, 0, 48).unwrap_err(),
            "PREVIEW_PAGE_FAILED",
            "crash {crash} fails that page"
        );
        assert!(render(&world, preview_id, 1, 48).is_ok(), "restarted for the next page");
        let pid = world.helper_pid().expect("the preview stays open");
        assert!(!seen.contains(&pid), "a new helper");
        seen.push(pid);
    }

    kill(*seen.last().unwrap());
    assert_eq!(render(&world, preview_id, 0, 48).unwrap_err(), "PREVIEW_FAILED", "the third crash");

    assert_eq!(
        render(&world, preview_id, 1, 48).unwrap_err(),
        "PREVIEW_CLOSED",
        "and it is closed"
    );
    assert_eq!(world.helper_pid(), None);
    assert!(preview_support::helper_children().is_empty());
}

// --- Page sizes and requests (007 research.md §14) --------------------------------

#[test]
fn the_width_is_clamped_to_4096_pixels() {
    let _serial = serial();
    let world = Fixture::new();
    // 8192 x 100 pixels.
    let wide = hostile::large_tiff(8192 * 100);
    let preview_id = Fixture::id_of(&world.open_ok(world.add(&wide.name, &wide.bytes)));

    let png = render(&world, preview_id, 0, 10_000).unwrap();

    let (width, height) = png_size(&png);
    assert_eq!(width, 4096);
    assert_eq!(height, 50, "the aspect ratio is kept");
}

#[test]
fn the_page_is_clamped_to_24_megapixels_for_its_aspect_ratio() {
    let _serial = serial();
    let mut world = Fixture::new();
    // The decode of 30 MiB takes a while in a debug build.
    world.preview.env.helper_limits.render = Duration::from_secs(120);
    let preview_id =
        Fixture::id_of(&world.open_ok(world.add_stored(&large().name, &large().bytes)));
    let native = png_aspect_of_large();

    // At 4096 wide this page would be about 31 megapixels.
    let png = render(&world, preview_id, 0, 4096).unwrap();

    let (width, height) = png_size(&png);
    let pixels = u64::from(width) * u64::from(height);
    assert!(width <= 4096);
    assert!(pixels <= 24 * 1024 * 1024, "{width} x {height} is {pixels} pixels");
    assert!(pixels > 20_000_000, "{width} x {height}: clamped by more than it needs");
    let aspect = f64::from(width) / f64::from(height);
    assert!((aspect - native).abs() / native < 0.01, "{width} x {height}");
}

/// Width over height of `large()`: as many rows as its size needs
/// (`hostile::gray_tiff`).
fn png_aspect_of_large() -> f64 {
    f64::from(LARGE_WIDTH) / f64::from((30 * 1024 * 1024u32).div_ceil(LARGE_WIDTH))
}

#[test]
fn a_bad_page_width_or_kind_of_preview_is_a_validation_error() {
    let _serial = serial();
    let world = Fixture::new();
    let tiff = world.add("two.tif", &hostile::tiff(2).bytes);
    let text = world.add("note.txt", b"hello");
    let pdf = world.add("a.pdf", &document_fixture("three-pages.pdf"));
    let tiff_id = Fixture::id_of(&world.open_ok(tiff));

    assert_eq!(
        render(&world, tiff_id, 2, 100).unwrap_err(),
        "VALIDATION_ERROR",
        "page out of range"
    );
    assert_eq!(render(&world, tiff_id, 0, 0).unwrap_err(), "VALIDATION_ERROR", "widthPx under 1");
    assert!(render(&world, tiff_id, 1, 1).is_ok(), "the last page, one pixel wide");

    let text_id = Fixture::id_of(&world.open_ok(text));
    assert_eq!(render(&world, text_id, 0, 100).unwrap_err(), "VALIDATION_ERROR", "a text preview");
    let pdf_id = Fixture::id_of(&world.open_ok(pdf));
    assert_eq!(render(&world, pdf_id, 0, 100).unwrap_err(), "VALIDATION_ERROR", "a PDF preview");
}

// --- The helper ends with the preview (007 US1-8) ---------------------------------

#[test]
fn the_helper_is_gone_after_close_preview_and_after_opening_another_document() {
    let _serial = serial();
    let world = Fixture::new();
    let tiff = world.add("a.tif", &document_fixture("one-page.tif"));
    let other_tiff = world.add("b.tif", &document_fixture("four-pages-mixed.tif"));
    let text = world.add("c.txt", b"hello");

    let first = Fixture::id_of(&world.open_ok(tiff));
    let pid = world.helper_pid().unwrap();
    world.close(first);
    assert_gone(pid, "after close_preview");
    assert_eq!(world.helper_pid(), None);

    world.open_ok(tiff);
    let pid = world.helper_pid().unwrap();
    world.open_ok(text);
    assert_gone(pid, "after opening a text document");

    world.open_ok(tiff);
    let pid = world.helper_pid().unwrap();
    world.open_ok(other_tiff);
    assert_gone(pid, "after opening another TIFF");
    let replacement = world.helper_pid().unwrap();
    assert_ne!(replacement, pid);
    assert!(!preview_support::process_is_gone(replacement));
}

// --- Nothing reaches the disk (007 FR-003, SC-002) --------------------------------

/// Points `TMPDIR` and the XDG folders at a scratch folder for the test and
/// puts them back after. Only this test changes the environment.
struct ScratchEnv {
    saved: Vec<(&'static str, Option<std::ffi::OsString>)>,
}

impl ScratchEnv {
    const VARS: [&'static str; 5] =
        ["TMPDIR", "XDG_CACHE_HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME"];

    fn point_at(scratch: &std::path::Path) -> Self {
        let saved = Self::VARS.iter().map(|v| (*v, std::env::var_os(v))).collect();
        for var in Self::VARS {
            let folder = scratch.join(var);
            std::fs::create_dir_all(&folder).unwrap();
            // SAFETY: no other test in this binary reads or writes these
            // variables, and the helper is started with a cleared environment.
            unsafe { std::env::set_var(var, folder) };
        }
        Self { saved }
    }
}

impl Drop for ScratchEnv {
    fn drop(&mut self) {
        for (var, value) in &self.saved {
            // SAFETY: as in `point_at`.
            unsafe {
                match value {
                    Some(value) => std::env::set_var(var, value),
                    None => std::env::remove_var(var),
                }
            }
        }
    }
}

#[test]
fn a_preview_leaves_no_file_holding_the_document() {
    let _serial = serial();
    let scratch = TempDir::new().unwrap();
    let _env = ScratchEnv::point_at(scratch.path());
    let marker: [u8; 64] =
        hoplodex_lib::db::random_hex(32).unwrap().into_bytes().try_into().unwrap();
    let world = Fixture::new();
    let id = world.add("marker.tif", &hostile::marker_tiff(&marker).bytes);

    let info = world.open_ok(id);
    let preview_id = Fixture::id_of(&info);
    render(&world, preview_id, 0, 16).unwrap();
    assert_eq!(any_file_holds(scratch.path(), &marker), None, "during the preview");

    world.close(preview_id);
    assert_eq!(any_file_holds(scratch.path(), &marker), None, "after it");
}
