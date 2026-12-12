//! The "Main collection" seeding that `human_seed.rs` and `release_fixture.rs`
//! share: every kind of record, link, setting and attachment, made through the
//! same `ops` layer the app's commands use. Moved here from `human_seed.rs`
//! (009 T032) with no change to what it makes in [`Images::Photos`] mode.
//!
//! Included by `#[path]` into both examples and into
//! `tests/human_seed_coverage_test.rs` (through `human_seed.rs`), so each
//! includer uses only part of it.
#![allow(dead_code)]

use std::io::Cursor;

use hoplodex_lib::commands::accessories::{ReverseAccessoryDispositionInput, ops as accessory_ops};
use hoplodex_lib::commands::documents::ops as document_ops;
use hoplodex_lib::commands::firearms::ops as firearm_ops;
use hoplodex_lib::commands::firearms::{
    DisposeInput, DisposeWith, HistoryChoice, ReverseDispositionInput,
};
use hoplodex_lib::commands::insurance::ops as insurance_ops;
use hoplodex_lib::commands::photos::ops as photo_ops;
use hoplodex_lib::commands::storage_locations::ops as location_ops;
use hoplodex_lib::models::accessory::AccessoryInput;
use hoplodex_lib::models::firearm::{
    AcquisitionType, Condition, DispositionType, FirearmInput, FirearmStatus, Origin,
};
use hoplodex_lib::models::insurance_policy::InsurancePolicyInput;
use hoplodex_lib::models::record::{DocumentOwner, RecordRef};
use hoplodex_lib::models::storage_location::StorageLocationInput;
use jiff::ToSpan;
use rusqlite::Connection;

// Ids seeded by migration 0003_seed_firearm_types.
pub const HANDGUN: i64 = 1;
pub const RIFLE: i64 = 2;
pub const SHOTGUN: i64 = 3;
pub const OTHER: i64 = 4;
pub const SUPPRESSOR: i64 = 5;
// Ids of the registration classifications seeded by 0003_seed_firearm_types.
pub const REGISTERED_SUPPRESSOR: i64 = 1;
pub const REGISTERED_SBR: i64 = 2;
pub const REGISTERED_SBS: i64 = 3;
pub const REGISTERED_MACHINE_GUN: i64 = 5;
/// 005 US3: "Automatic or select-fire", unrelated to any classification.
pub const ACTION_AUTOMATIC: i64 = 13;

// Ids seeded by migration 0003_seed_firearm_types (004 FR-018).
pub const SEMI_AUTOMATIC: i64 = 1;
pub const REVOLVER: i64 = 2;
pub const BOLT_ACTION: i64 = 3;
pub const LEVER_ACTION: i64 = 4;
pub const PUMP_ACTION: i64 = 5;
pub const PERCUSSION: i64 = 11;

// Ids seeded by migration 0003_seed_firearm_types (006 FR-002): the accessory
// kinds.
pub const KIND_OPTIC: i64 = 1;
pub const KIND_LIGHT: i64 = 2;
pub const KIND_MAGAZINE: i64 = 3;
pub const KIND_STOCK: i64 = 4;
pub const KIND_UPPER: i64 = 5;
pub const KIND_BARREL: i64 = 6;
pub const KIND_MUZZLE: i64 = 7;
pub const KIND_CONVERSION: i64 = 8;
pub const KIND_MOUNT: i64 = 9;
pub const KIND_SLING: i64 = 10;
pub const KIND_CASE: i64 = 11;
pub const KIND_OTHER: i64 = 12;
pub const KIND_TRIGGER: i64 = 13;
pub const KIND_BIPOD: i64 = 14;

/// What the unscheduled active accessories may add to the blanket policy's
/// total: the blanket limit leaves room for them (`seed_accessories` checks).
pub const ACCESSORY_BLANKET_ALLOWANCE: i64 = 3_000;

/// Which images the seed attaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Images {
    /// The real photographs in `seed-photos/` and full-size generated images,
    /// as the human-testing sandbox shows them.
    Photos,
    /// The same images shrunk to fit 64 by 64 pixels, in their own format, so
    /// a database made for a test fixture stays small (009 research.md §12).
    Small,
}

impl Images {
    /// `bytes` as this mode attaches them.
    pub fn prepare(self, bytes: Vec<u8>) -> Vec<u8> {
        match self {
            Self::Photos => bytes,
            Self::Small => {
                let format = image::guess_format(&bytes).expect("a seed image has a known format");
                let small =
                    image::load_from_memory(&bytes).expect("decode a seed image").thumbnail(64, 64);
                let mut out = Vec::new();
                small.write_to(&mut Cursor::new(&mut out), format).expect("encode a seed image");
                out
            }
        }
    }
}

/// A real photo from `seed-photos/`, whose README records where each came
/// from and its license, as the `(name, bytes)` that `photos` takes.
macro_rules! seed_photo {
    ($name:literal) => {
        (
            $name,
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/seed-photos/", $name))
                .to_vec(),
        )
    };
}
#[allow(unused_imports)]
pub(crate) use seed_photo;

// ---------------------------------------------------------------------------
// Seed data
// ---------------------------------------------------------------------------

/// Fails loudly: a seed that half-applies would give misleading test data.
pub fn must<T, E: std::fmt::Debug>(result: Result<T, E>, what: &str) -> T {
    result.unwrap_or_else(|err| panic!("seeding {what} failed: {err:?}"))
}

pub fn text(value: &str) -> Option<String> {
    Some(value.to_owned())
}

/// A valid active firearm with only the required fields; records add what
/// they exercise with struct-update syntax.
pub fn base(make: &str, model: &str, serial: &str, caliber: &str, type_id: i64) -> FirearmInput {
    FirearmInput {
        storage_location_id: None,
        make: make.into(),
        model: model.into(),
        serial_number: text(serial),
        no_serial_attested: false,
        caliber: caliber.into(),
        firearm_type_id: type_id,
        nickname: None,
        notes: None,
        accessories: None,
        barrel_length_hundredths: None,
        overall_length_hundredths: None,
        weight_tenths_oz: None,
        capacity: None,
        finish: None,
        condition: None,
        status: FirearmStatus::Active,
        estimated_value: None,
        value_updated_on: None,
        verified_on: None,
        acquisition_type: None,
        acquisition_source: None,
        acquisition_date: None,
        acquisition_price: None,
        disposition_type: None,
        disposition_recipient: None,
        disposition_date: None,
        disposition_price: None,
        insurance_policy_id: None,
        scheduled_coverage_amount: None,
        origin: None,
        year_of_manufacture: None,
        country_of_manufacture: None,
        importer_name: None,
        original_make: None,
        original_model: None,
        original_serial_number: None,
        registration_class_id: None,
        registration_form: None,
        registration_approved: None,
        registered_to: None,
        cartridge: None,
        action_type_id: None,
        mounted_on: None,
    }
}

pub fn day(offset_from_today: i64) -> String {
    (jiff::ZonedDateTime::now().date() + offset_from_today.days()).strftime("%Y-%m-%d").to_string()
}

pub struct Policies {
    collector: i64,
    expired_rider: i64,
    vault: i64,
}

/// Policy dates are relative to today so every insurance state is on show
/// whenever the database is seeded: in force, expiring soon, expired, and
/// an expired blanket policy that a renewal has replaced.
pub fn seed_policies(conn: &Connection, places: &Places) -> Policies {
    let policy = |name: &str,
                  number: &str,
                  company: &str,
                  limit: Option<i64>,
                  start: i64,
                  end: i64,
                  notes: Option<&str>| {
        InsurancePolicyInput {
            name: name.into(),
            policy_number: number.into(),
            insurance_company: company.into(),
            company_contact: text("1-800-555-0142"),
            agent_name: text("Pat Alvarez"),
            agent_contact: text("pat.alvarez@example.com"),
            notes: notes.map(str::to_owned),
            blanket_coverage_limit: limit,
            // 026: the ended blanket policy's own terms, which change nothing.
            limit_per_record: limit.map(|_| 2_500),
            mounted_accessories_share_limit: limit.map(|_| false),
            covers_unattached_accessories: limit.map(|_| true),
            // 029 FR-007: the ended blanket policy applied at home only, as
            // its renewal does (so the renewal takes over everywhere it did).
            covers_every_storage_location: limit.map(|_| false),
            storage_location_ids: if limit.is_some() { vec![places.home] } else { Vec::new() },
            effective_start_date: day(start),
            effective_end_date: day(end),
        }
    };
    let create = |input: InsurancePolicyInput| {
        must(insurance_ops::create_policy(conn, &input), &input.name.clone()).id
    };

    // The renewal starts the day after the old blanket policy ends, so the
    // old one is expired-but-replaced and raises no warning (001 FR-028).
    create(policy(
        "Homeowners Blanket 2025",
        "HB-2025-88120",
        "Cascade Mutual",
        Some(10_000),
        -530,
        -166,
        None,
    ));
    Policies {
        collector: create(policy(
            "Collector Schedule",
            "CS-771204",
            "Heritage Fine Arts",
            None,
            -335,
            20,
            Some(
                "Renewal quote requested.\nAppraisals for the scheduled firearms are in the safe.",
            ),
        )),
        expired_rider: create(policy(
            "Range Bag Rider",
            "RB-30918",
            "Cascade Mutual",
            None,
            -700,
            -40,
            None,
        )),
        vault: create(policy(
            "Vault Schedule",
            "VS-559031",
            "Heritage Fine Arts",
            None,
            -100,
            265,
            None,
        )),
    }
}

/// The blanket policy in force today. The caller sizes `limit` so the
/// unscheduled firearms sit comfortably under it whatever `--extra` adds:
/// the app starts with a healthy blanket that one more firearm can tip over.
pub fn seed_blanket(conn: &Connection, limit: i64, places: &Places) {
    let input = InsurancePolicyInput {
        name: "Homeowners Blanket 2026".into(),
        policy_number: "HB-2026-90311".into(),
        insurance_company: "Cascade Mutual".into(),
        company_contact: text("1-800-555-0142"),
        agent_name: text("Pat Alvarez"),
        agent_contact: text("pat.alvarez@example.com"),
        notes: text(
            "Covers every firearm not scheduled individually.\nClaims line: 1-800-555-0142.",
        ),
        blanket_coverage_limit: Some(limit),
        // 026: a limit some records and a firearm with its optic are over,
        // and no cover for spare accessories, so each state is on show.
        limit_per_record: Some(2_000),
        mounted_accessories_share_limit: Some(true),
        covers_unattached_accessories: Some(false),
        // 029 FR-007: at home only; the cabin has a policy of its own.
        covers_every_storage_location: Some(false),
        storage_location_ids: vec![places.home],
        effective_start_date: day(-165),
        effective_end_date: day(200),
    };
    must(insurance_ops::create_policy(conn, &input), "the current blanket policy");
    // 029 FR-008, FR-009: a second unscheduled policy in force, at the cabin.
    let cabin = InsurancePolicyInput {
        name: "Cabin Blanket 2026".into(),
        policy_number: "CB-2026-44120".into(),
        insurance_company: "Northern Mutual".into(),
        company_contact: text("1-800-555-0177"),
        agent_name: text("Sam Lindqvist"),
        agent_contact: text("sam.lindqvist@example.com"),
        notes: text("Covers what is kept at the cabin."),
        blanket_coverage_limit: Some(9_000),
        limit_per_record: Some(3_000),
        mounted_accessories_share_limit: Some(false),
        covers_unattached_accessories: Some(true),
        covers_every_storage_location: Some(false),
        storage_location_ids: vec![places.cabin],
        effective_start_date: day(-120),
        effective_end_date: day(200),
    };
    must(insurance_ops::create_policy(conn, &cabin), "the cabin's unscheduled policy");
    // 029 FR-007: next year's, which applies at every location, and starts the
    // day the two above end, so it is the only unscheduled policy in force then.
    let next = InsurancePolicyInput {
        name: "Homeowners Blanket 2027".into(),
        policy_number: "HB-2027-90311".into(),
        effective_start_date: day(200),
        effective_end_date: day(565),
        covers_every_storage_location: Some(true),
        storage_location_ids: Vec::new(),
        notes: text("The renewal, quoted for every place the collection is kept."),
        ..InsurancePolicyInput {
            name: String::new(),
            policy_number: String::new(),
            insurance_company: "Cascade Mutual".into(),
            company_contact: text("1-800-555-0142"),
            agent_name: text("Pat Alvarez"),
            agent_contact: text("pat.alvarez@example.com"),
            notes: None,
            blanket_coverage_limit: Some(30_000),
            limit_per_record: Some(2_500),
            mounted_accessories_share_limit: Some(true),
            covers_unattached_accessories: Some(true),
            covers_every_storage_location: None,
            storage_location_ids: Vec::new(),
            effective_start_date: String::new(),
            effective_end_date: String::new(),
        }
    };
    must(insurance_ops::create_policy(conn, &next), "next year's unscheduled policy");
}

/// 029: the storage locations of the main collection.
pub struct Places {
    pub home: i64,
    pub cabin: i64,
}

/// Three places, one of them empty, so the Storage locations page shows a
/// location with notes, one without and one with nothing kept there.
pub fn seed_locations(conn: &Connection) -> Places {
    let add = |name: &str, notes: Option<&str>| {
        let input = StorageLocationInput { name: name.into(), notes: notes.map(str::to_owned) };
        must(location_ops::create_storage_location(conn, &input), name).id
    };
    let home = add("Home", Some("The gun safe in the basement.\nCombination is in the lockbox."));
    let cabin = add("Cabin", Some("Locked cabinet. The road is closed in winter."));
    add("Storage unit", None);
    Places { home, cabin }
}

/// 029 FR-005: everything is at home but every seventh firearm and accessory,
/// which are at the cabin, and the last firearms, which have no location, so
/// each coverage reason is on show. What is mounted goes with its host.
fn seed_placements(conn: &Connection, places: &Places) {
    let ids = |table: &str| -> Vec<i64> {
        let mut stmt = must(
            conn.prepare(&format!("SELECT id FROM {table} WHERE status = 'active' ORDER BY id")),
            table,
        );
        must(stmt.query_map([], |row| row.get(0)), table).map(|id| must(id, table)).collect()
    };
    let records: Vec<RecordRef> = ids("firearms")
        .into_iter()
        .map(RecordRef::Firearm)
        .chain(ids("accessories").into_iter().map(RecordRef::Accessory))
        .collect();
    let to = |records: Vec<RecordRef>, place: Option<i64>| {
        if !records.is_empty() {
            must(location_ops::move_to_storage_location(conn, &records, place), "a placement");
        }
    };
    to(records.clone(), Some(places.home));
    let firearms = ids("firearms");
    to(
        records.iter().copied().enumerate().filter(|(i, _)| i % 7 == 3).map(|(_, r)| r).collect(),
        Some(places.cabin),
    );
    // A move leaves out what is mounted on something that stays, so these two
    // last firearms are moved with what is mounted on them.
    to(firearms.iter().rev().take(2).copied().map(RecordRef::Firearm).collect(), None);
}

/// 023 FR-001, FR-005: value and verification dates of many ages, relative to
/// the day it is seeded, as policy dates are. Every fifth valued record's value
/// date is "not recorded", as after the upgrade, and every third record was
/// never verified, so the Filter menu, the sort and the Insurance page's line
/// all have something to show.
pub fn seed_review_dates(conn: &Connection) {
    for table in ["firearms", "accessories"] {
        must(
            conn.execute_batch(&format!(
                "UPDATE {table} SET value_updated_on = CASE
                     WHEN estimated_value IS NULL OR id % 5 = 0 THEN NULL
                     ELSE date('now', 'localtime', '-' || ((id * 97) % 1100) || ' days') END;
                 UPDATE {table} SET verified_on = CASE
                     WHEN id % 3 = 0 THEN NULL
                     ELSE date('now', 'localtime', '-' || ((id * 53) % 700) || ' days') END;"
            )),
            "the review dates",
        );
    }
}

/// 406: a record of each kind that is added and deleted before anything else,
/// so the numbers the seeded records get start after the deleted ones, as in a
/// collection where something was deleted: a number is never given twice.
pub fn seed_numbering(conn: &Connection) {
    let firearm = must(
        firearm_ops::create_firearm(
            conn,
            &base("Seed", "Deleted", "GONE-1", "9mm", HANDGUN),
            false,
            None,
        ),
        "a firearm to delete",
    );
    must(firearm_ops::delete_firearm(conn, firearm.id, true), "deleting it");
    let accessory = must(
        accessory_ops::create_accessory(conn, &bare_accessory(KIND_OPTIC, "Seed", "Deleted"), None),
        "an accessory to delete",
    );
    must(accessory_ops::delete_accessory(conn, accessory.id, true), "deleting it");
    let policy = must(
        insurance_ops::create_policy(
            conn,
            &InsurancePolicyInput {
                name: "Deleted policy".into(),
                policy_number: "GONE-1".into(),
                insurance_company: "Seed".into(),
                company_contact: None,
                agent_name: None,
                agent_contact: None,
                notes: None,
                blanket_coverage_limit: None,
                limit_per_record: None,
                mounted_accessories_share_limit: None,
                covers_unattached_accessories: None,
                covers_every_storage_location: None,
                storage_location_ids: Vec::new(),
                effective_start_date: day(-30),
                effective_end_date: day(30),
            },
        ),
        "a policy to delete",
    );
    must(insurance_ops::delete_policy(conn, policy.id, true, None), "deleting it");
    let location = must(
        location_ops::create_storage_location(
            conn,
            &StorageLocationInput { name: "Deleted place".into(), notes: None },
        ),
        "a location to delete",
    );
    must(location_ops::delete_storage_location(conn, location.id, None), "deleting it");
}

/// `pub` so `tests/human_seed_coverage_test.rs` can run it.
pub fn seed(conn: &Connection, extra: usize, mode: Images) {
    // 040 FR-008: full size with every detail, so seeded photos are stored as
    // their files are.
    must(
        conn.execute(
            "UPDATE collection_settings SET photo_size = 'full', photo_details = 'keep'",
            [],
        ),
        "how the database stores photos",
    );
    seed_numbering(conn);
    let places = seed_locations(conn);
    let policies = seed_policies(conn, &places);
    // 019 FR-013: the Collector Schedule's own paperwork, on its page.
    for (name, bytes) in [
        (
            "Collector Schedule declarations.pdf",
            simple_pdf(&[&["Declarations page", "Policy CS-771204", "Heritage Fine Arts"]]),
        ),
        (
            "Letter from Heritage Fine Arts.txt",
            b"Your renewal quote for the Collector Schedule is enclosed.\n".to_vec(),
        ),
    ] {
        must(
            document_ops::add_document(
                conn,
                DocumentOwner::Policy(policies.collector),
                &bytes,
                name,
            ),
            name,
        );
    }
    let extras = generated_firearms(extra);
    let extras_value: i64 = extras.iter().filter_map(|f| f.estimated_value).sum();
    seed_blanket(conn, 12_000 + extras_value + ACCESSORY_BLANKET_ALLOWANCE, &places);

    let add = |input: FirearmInput| {
        let label = format!("{} {}", input.make, input.model);
        must(firearm_ops::create_firearm(conn, &input, false, None), &label).id
    };
    let dispose = |id: i64, kind: DispositionType, recipient: &str, date: &str, price: i64| {
        let input = DisposeInput {
            disposition_type: kind,
            recipient: recipient.into(),
            date: date.into(),
            price,
            with_mounted: Vec::new(),
        };
        must(firearm_ops::dispose_firearm(conn, id, &input), "a disposition");
    };
    let photos = |firearm_id: i64, images: &[(&str, Vec<u8>)]| -> Vec<i64> {
        images
            .iter()
            .map(|(name, bytes)| {
                let bytes = mode.prepare(bytes.clone());
                must(photo_ops::add_photo(conn, RecordRef::Firearm(firearm_id), &bytes, name), name)
                    .id
            })
            .collect()
    };
    let documents = |firearm_id: i64, files: &[(&str, Vec<u8>)]| {
        for (name, bytes) in files {
            must(
                document_ops::add_document(conn, RecordRef::Firearm(firearm_id), bytes, name),
                name,
            );
        }
    };

    // -- Active, unscheduled (covered by the blanket policy) ---------------

    let glock = add(FirearmInput {
        nickname: text("Daily"),
        notes: text(
            "Trigger job done by a gunsmith in 2022. Fires reliably with 115 gr FMJ and 124 gr JHP.",
        ),
        accessories: text("Three 15-round magazines, Streamlight TLR-7 light, Kydex holster"),
        estimated_value: Some(550),
        value_updated_on: None,
        verified_on: None,
        acquisition_type: Some(AcquisitionType::Bought),
        acquisition_source: text("Ridgeline Arms"),
        acquisition_date: text("2021-03-14"),
        acquisition_price: Some(529),
        barrel_length_hundredths: Some(402),
        overall_length_hundredths: Some(740),
        weight_tenths_oz: Some(236),
        capacity: Some(15),
        finish: text("Black nDLC"),
        condition: Some(Condition::Excellent),
        // specs/004-cartridges-action-types: a built-in cartridge and its
        // bore class.
        cartridge: text("9x19mm Parabellum"),
        // 004 US3: an action allowed for each
        // seeded type (Handgun, Rifle, Shotgun, Other), below.
        action_type_id: Some(SEMI_AUTOMATIC),
        ..base("Glock", "19 Gen5", "BXKT482", "9mm", HANDGUN)
    });
    photos(
        glock,
        &[
            seed_photo!("glock-19-gen3.jpg"),
            seed_photo!("glock-19-gen4-fde.jpg"),
            seed_photo!("glock-19-atf.jpg"),
        ],
    );
    // specs/007-document-preview: one of each kind the preview handles or
    // hands on, so every manual check has a document to open. The password
    // is `hoplodex-test` (tests/fixtures/documents/SOURCE.md).
    documents(
        glock,
        &[
            (
                "Purchase receipt.pdf",
                simple_pdf(&[
                    &["Ridgeline Arms", "Sales receipt", "Glock 19 Gen5 - 529.00"],
                    &[
                        "Ridgeline Arms",
                        "Terms of sale",
                        "All sales final after the waiting period.",
                    ],
                    &["Ridgeline Arms", "Warranty", "Limited lifetime warranty on the frame."],
                ]),
            ),
            (
                "Appraisal (protected).pdf",
                include_bytes!("../../tests/fixtures/documents/password-protected.pdf").to_vec(),
            ),
            (
                "Appraisal scan.tif",
                include_bytes!("../../tests/fixtures/documents/four-pages-mixed.tif").to_vec(),
            ),
            (
                "owners-manual-notes.txt",
                b"Field strip: clear, lock slide back, pull down the takedown tabs.\n".to_vec(),
            ),
            (
                "Round count.csv",
                b"date,rounds\n2026-01-09,150\n2026-02-14,200\n2026-03-21,100\n".to_vec(),
            ),
            (
                "Bill of sale.docx",
                include_bytes!("../../tests/fixtures/documents/sample.docx").to_vec(),
            ),
            ("Range log.ods", include_bytes!("../../tests/fixtures/documents/sample.ods").to_vec()),
        ],
    );
    // A row stored before 007, of a type `add_document` now refuses: it stays
    // listed and deletable, and is neither previewed nor opened (007 FR-017).
    must(
        conn.execute(
            "INSERT INTO document_attachments
                (uid, firearm_id, file_bytes, original_filename, mime_type, created_at)
             VALUES (?3, ?1, ?2, 'Old scan.jpg', 'image/jpeg', datetime('now'))",
            rusqlite::params![
                glock,
                mode.prepare(gradient_image(600, 400, 40, true)),
                hoplodex_lib::services::record_id::generate()
            ],
        ),
        "a pre-007 document of another type",
    );

    // Deliberately no photos: shows the generic rifle thumbnail.
    add(FirearmInput {
        nickname: text("Plinker"),
        estimated_value: Some(380),
        value_updated_on: None,
        verified_on: None,
        acquisition_type: Some(AcquisitionType::Bought),
        acquisition_source: text("Gun show"),
        acquisition_date: text("2018-09-02"),
        acquisition_price: Some(340),
        barrel_length_hundredths: Some(1620),
        overall_length_hundredths: Some(3700),
        weight_tenths_oz: Some(736),
        capacity: Some(10),
        finish: text("Matte black"),
        condition: Some(Condition::Good),
        ..base("Ruger", "10/22 Takedown", "0012-34567", ".22 LR", RIFLE)
    });

    add(FirearmInput {
        notes: text(
            "Old duty gun; the bluing is worn at the muzzle and the forend has a hairline crack near the tang. Keep an eye on it. Bring the original barrel-length paperwork when transferring.",
        ),
        accessories: text(
            "Extra 20-inch barrel, Vang Comp magazine tube extension, sling swivels, 4-shell side saddle, Limbsaver recoil pad, spare bead sight, cleaning kit",
        ),
        estimated_value: Some(650),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2012-11-23"),
        barrel_length_hundredths: Some(2800),
        overall_length_hundredths: Some(4850),
        weight_tenths_oz: Some(1160),
        capacity: Some(4),
        finish: text("Blued, walnut stock"),
        condition: Some(Condition::Good),
        ..base("Remington", "870 Wingmaster", "RS12345M", "12 gauge", SHOTGUN)
    });

    let benelli = add(FirearmInput {
        nickname: text("Home Defense"),
        estimated_value: Some(1_900),
        value_updated_on: None,
        verified_on: None,
        acquisition_type: Some(AcquisitionType::Bought),
        acquisition_source: text("Ridgeline Arms"),
        acquisition_date: text("2020-02-08"),
        acquisition_price: Some(1_749),
        barrel_length_hundredths: Some(1850),
        overall_length_hundredths: Some(4000),
        weight_tenths_oz: Some(1248),
        capacity: Some(5),
        finish: text("Matte black"),
        condition: Some(Condition::LikeNew),
        ..base("Benelli", "M4 Super 90", "M123456", "12 gauge", SHOTGUN)
    });
    photos(benelli, &[seed_photo!("benelli-m4.jpg")]);

    // Same identity as a disposed record below: a firearm reacquired as a
    // new record (001 FR-032 only protects active records).
    let disposed_p365 = add(FirearmInput {
        nickname: text("Carry"),
        estimated_value: Some(600),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2022-01-15"),
        ..base("Sig Sauer", "P365 XL", "66A123456", "9mm", HANDGUN)
    });
    dispose(disposed_p365, DispositionType::Sold, "Dana Whitfield", "2023-04-02", 520);
    add(FirearmInput {
        nickname: text("Carry"),
        notes: text("Bought back from the same friend I sold it to."),
        estimated_value: Some(600),
        value_updated_on: None,
        verified_on: None,
        acquisition_type: Some(AcquisitionType::Traded),
        acquisition_source: text("Dana Whitfield"),
        acquisition_date: text("2025-10-11"),
        acquisition_price: Some(500),
        finish: text("Stainless slide, black frame"),
        condition: Some(Condition::NewInBox),
        ..base("Sig Sauer", "P365 XL", "66A123456", "9mm", HANDGUN)
    });

    let garand = add(FirearmInput {
        notes: text("Garand thumb is not a myth."),
        estimated_value: Some(1_600),
        value_updated_on: None,
        verified_on: None,
        acquisition_type: Some(AcquisitionType::Bought),
        acquisition_source: text("Civilian Marksmanship Program"),
        acquisition_date: text("2016-05-19"),
        acquisition_price: Some(1_050),
        barrel_length_hundredths: Some(2400),
        overall_length_hundredths: Some(4360),
        weight_tenths_oz: Some(1520),
        capacity: Some(8),
        finish: text("Parkerized"),
        condition: Some(Condition::Fair),
        ..base("Springfield Armory", "M1 Garand", "1234567", ".30-06", RIFLE)
    });
    photos(
        garand,
        &[
            seed_photo!("m1-garand-left.jpg"),
            seed_photo!("m1-garand-right.jpg"),
            seed_photo!("m1-garand-receiver.jpg"),
            seed_photo!("m1-garand-stock.jpg"),
            seed_photo!("m1-garand-sling.jpg"),
        ],
    );

    add(FirearmInput {
        no_serial_attested: true,
        serial_number: None,
        nickname: text("Project Gun"),
        notes: text("Built from an 80% lower; no serial number, attested."),
        estimated_value: Some(700),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2023-06-10"),
        acquisition_type: Some(AcquisitionType::Built),
        ..base("Homebuilt", "AR-15 80% Lower Build", "", "5.56 NATO", RIFLE)
    });

    let remington_replica = add(FirearmInput {
        no_serial_attested: true,
        serial_number: None,
        notes: text("Black powder; no serial number."),
        estimated_value: Some(250),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2019-08-03"),
        barrel_length_hundredths: Some(800),
        overall_length_hundredths: Some(1300),
        weight_tenths_oz: Some(400),
        capacity: Some(6),
        finish: text("Blued"),
        condition: Some(Condition::Poor),
        action_type_id: Some(PERCUSSION),
        acquisition_type: Some(AcquisitionType::Other),
        ..base("Pedersoli", "1858 Remington Replica", "", ".44 black powder", OTHER)
    });
    photos(remington_replica, &[seed_photo!("remington-new-model-army.jpg")]);

    // Only the required fields: no value, so no insurance warning either.
    add(FirearmInput {
        action_type_id: Some(PUMP_ACTION),
        ..base("Mossberg", "500", "V0123456", "12 gauge", SHOTGUN)
    });

    // specs/004-cartridges-action-types: a muzzleloader records only its
    // caliber (004 spec.md Edge Cases), and "7.62x39" finds the SKS (004 US1-9). No
    // value, so the blanket's totals are unchanged.
    add(FirearmInput {
        notes: text("Percussion cap; patched round ball over 90 gr FFg."),
        action_type_id: Some(PERCUSSION),
        ..base("Thompson/Center", "Hawken", "TC-50H-1182", ".50", RIFLE)
    });
    add(FirearmInput {
        cartridge: text("7.62x39mm"),
        ..base("Norinco", "SKS", "NOR-2419907", ".30", RIFLE)
    });

    add(FirearmInput {
        nickname: text("Ünïcödé Tëst"),
        notes: text("Accented text: crème brûlée, façade, señor, Zażółć gęślą jaźń."),
        estimated_value: Some(700),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2024-03-30"),
        ..base("Česká zbrojovka", "CZ 75 B", "ČZ-00042", "9mm", HANDGUN)
    });

    add(FirearmInput {
        estimated_value: Some(1_000),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2017-12-01"),
        action_type_id: Some(LEVER_ACTION),
        acquisition_type: Some(AcquisitionType::Gifted),
        ..base("Henry", "Big Boy", "BB0123456", ".44 Magnum", RIFLE)
    });

    add(FirearmInput {
        nickname: text("Backup"),
        estimated_value: Some(300),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2024-08-17"),
        ..base("Taurus", "G3C", "ABC12345", "9mm", HANDGUN)
    });

    // Disposed and reacquired twice, keeping both past dispositions
    // (001 FR-033): shows the disposition history on the record.
    let p320 = add(FirearmInput {
        nickname: text("Reacquired"),
        estimated_value: Some(500),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2019-04-20"),
        ..base("Sig Sauer", "P320", "58B123456", "9mm", HANDGUN)
    });
    photos(p320, &[seed_photo!("sig-p320-m18.jpg")]);
    dispose(p320, DispositionType::Sold, "Dave Rossi", "2022-05-10", 450);
    must(
        firearm_ops::reverse_disposition(
            conn,
            p320,
            &ReverseDispositionInput {
                history: HistoryChoice::Keep,
                nickname: None,
                confirmed_warnings: false,
            },
        ),
        "reversing a disposition",
    );
    dispose(p320, DispositionType::Traded, "Ridgeline Arms", "2023-08-02", 400);
    must(
        firearm_ops::reverse_disposition(
            conn,
            p320,
            &ReverseDispositionInput {
                history: HistoryChoice::Keep,
                nickname: None,
                confirmed_warnings: false,
            },
        ),
        "reversing a disposition",
    );

    // -- Scheduled under Collector Schedule (in force, expires in 20 days) --

    let s_and_w = add(FirearmInput {
        nickname: text("The Revolver"),
        notes: text("Wood grips are replacements; the originals are in the safe."),
        estimated_value: Some(850),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2015-07-04"),
        insurance_policy_id: Some(policies.collector),
        scheduled_coverage_amount: Some(1_000),
        cartridge: text(".357 Magnum"),
        action_type_id: Some(REVOLVER),
        ..base("Smith & Wesson", "Model 686 Plus", "CFK1290", ".357", HANDGUN)
    });
    let ids =
        photos(s_and_w, &[seed_photo!("sw-686-cylinder.jpg"), seed_photo!("sw-686-side.jpg")]);
    // Not the first photo: a chosen thumbnail rather than the default.
    must(
        photo_ops::set_thumbnail_photo(conn, RecordRef::Firearm(s_and_w), ids[1]),
        "choosing a thumbnail",
    );

    let winchester = add(FirearmInput {
        nickname: text("Elk Rifle"),
        estimated_value: Some(1_400),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2014-10-12"),
        insurance_policy_id: Some(policies.collector),
        scheduled_coverage_amount: Some(1_500),
        action_type_id: Some(BOLT_ACTION),
        ..base("Winchester", "Model 70 Featherweight", "G2841175", ".270 Win", RIFLE)
    });
    photos(winchester, &[seed_photo!("winchester-model-70-featherweight.jpg")]);

    // -- Scheduled under Vault Schedule (in force) --------------------------

    // Scheduled for less than its value: under-insured.
    let colt = add(FirearmInput {
        nickname: text("Grandpa's 1911"),
        notes: text("Inherited. Series 70. Family piece, never sell."),
        estimated_value: Some(2_400),
        value_updated_on: None,
        verified_on: None,
        acquisition_type: None,
        acquisition_source: text("Inherited"),
        acquisition_date: text("2009-06-01"),
        insurance_policy_id: Some(policies.vault),
        scheduled_coverage_amount: Some(2_000),
        cartridge: text(".45 ACP"),
        ..base("Colt", "1911 Government Model", "70S12345", ".45", HANDGUN)
    });
    photos(
        colt,
        &[seed_photo!("1911a1-field-stripped.jpg"), seed_photo!("colt-m1911-markings.jpg")],
    );

    // Scheduled for exactly its value: adequately insured.
    add(FirearmInput {
        nickname: text("Duck Gun"),
        estimated_value: Some(1_800),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2013-01-20"),
        insurance_policy_id: Some(policies.vault),
        scheduled_coverage_amount: Some(1_800),
        action_type_id: Some(SEMI_AUTOMATIC),
        ..base("Browning", "Auto-5 Light Twelve", "1V12345", "12 gauge", SHOTGUN)
    });

    // Long text everywhere, to check truncation and wrapping in tiles/rows,
    // and the largest amount a field takes ($99,999,999, #67) in its value and
    // its scheduled amount, to check how a long amount fits a tile and a row.
    let commemorative = add(FirearmInput {
        nickname: text("The Really Long Nickname Used To Check How Tiles And Rows Truncate"),
        notes: text("Commemorative presentation piece. ".repeat(12).trim_end()),
        estimated_value: Some(99_999_999),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2011-11-11"),
        insurance_policy_id: Some(policies.vault),
        scheduled_coverage_amount: Some(99_999_999),
        ..base(
            "Smith & Wesson",
            "Model 1911 A1 Government Commemorative Limited Edition Engraved Presentation Grade",
            "LONG-SERIAL-0000000000000000001",
            ".45 ACP",
            HANDGUN,
        )
    });
    // Twice as many photos as any other record, each a different color and
    // shape, in both formats, one of them a large full-size original: to see
    // how the photo strip and the viewer cope.
    const PRESENTATION_SHAPES: [(u32, u32, bool); 10] = [
        (1200, 800, false),
        (800, 1200, false),
        (2400, 1600, true),
        (1000, 1000, false),
        (320, 240, true),
        (1600, 400, false),
        (600, 1800, true),
        (1024, 768, true),
        (800, 600, false),
        (1600, 1200, true),
    ];
    for (i, &(width, height, jpeg)) in PRESENTATION_SHAPES.iter().enumerate() {
        let extension = if jpeg { "jpg" } else { "png" };
        let name = format!("presentation-{:02}.{extension}", i + 1);
        let bytes = mode.prepare(gradient_image(width, height, i as u32 * 36, jpeg));
        must(photo_ops::add_photo(conn, RecordRef::Firearm(commemorative), &bytes, &name), &name);
    }

    // -- Scheduled under an expired policy: uninsured despite the amount ----

    add(FirearmInput {
        estimated_value: Some(650),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2020-09-09"),
        insurance_policy_id: Some(policies.expired_rider),
        scheduled_coverage_amount: Some(700),
        // 004 US1-2: a wildcat, whose caliber
        // the form guesses from its name.
        notes: text("Rebarreled by a gunsmith to a wildcat of his own."),
        cartridge: text(".30 Custom Improved"),
        ..base("Savage", "110", "S0011223", ".30", RIFLE)
    });

    // -- specs/002-firearm-identification: origin, year, country, importer --

    add(FirearmInput {
        notes: text(
            "Bring-back from a relative's WWII service; the importer's stamp is on the barrel band.",
        ),
        estimated_value: Some(1200),
        value_updated_on: None,
        verified_on: None,
        acquisition_type: Some(AcquisitionType::Inherited),
        acquisition_source: text("Family estate"),
        acquisition_date: text("2015-08-14"),
        origin: Some(Origin::Reimported),
        importer_name: text("Century International Arms"),
        ..base("Inland", "M1 Carbine", "IN-2245567", ".30 Carbine", RIFLE)
    });

    add(FirearmInput {
        notes: text("Purchased new from the importer; original box and paperwork kept."),
        estimated_value: Some(850),
        value_updated_on: None,
        verified_on: None,
        acquisition_type: Some(AcquisitionType::Bought),
        acquisition_source: text("Ridgeline Arms"),
        acquisition_date: text("2022-05-02"),
        acquisition_price: Some(799),
        origin: Some(Origin::Imported),
        year_of_manufacture: Some(1943),
        country_of_manufacture: text("Belgium"),
        importer_name: text("Global Arms Import Co."),
        ..base("FN", "Model 1922", "FN-88431", ".32 ACP", HANDGUN)
    });

    // -- 002 US2: original maker's marks --

    // The importer assigned its own serial number (per the paperwork); the
    // maker's own make, model and serial are entered as the original marks
    // (002 contracts/ui-identification.md §8 example 3).
    add(FirearmInput {
        notes: text(
            "Importer re-stamped a new serial on the receiver; the maker's original \
                      marks are still legible underneath.",
        ),
        estimated_value: Some(720),
        value_updated_on: None,
        verified_on: None,
        acquisition_type: Some(AcquisitionType::Bought),
        acquisition_source: text("Ridgeline Arms"),
        acquisition_date: text("2021-03-19"),
        acquisition_price: Some(650),
        origin: Some(Origin::Imported),
        country_of_manufacture: text("Austria"),
        importer_name: text("Global Arms Import Co."),
        original_make: text("Glock"),
        original_model: text("19"),
        original_serial_number: text("AWC442"),
        registration_class_id: None,
        registration_form: None,
        registration_approved: None,
        registered_to: None,
        ..base("Ridgeline Arms", "Imported Glock 19", "RA-70019", "9mm", HANDGUN)
    });

    // The importer adopted the maker's own model and serial as the main
    // marks: no separate original-marks entry is needed (002 US2-3).
    let imported_beretta = add(FirearmInput {
        notes: text("Importer's stamp only; the maker's marks are already the main marks."),
        estimated_value: Some(480),
        value_updated_on: None,
        verified_on: None,
        acquisition_type: Some(AcquisitionType::Bought),
        acquisition_source: text("Online auction"),
        acquisition_date: text("2020-10-02"),
        origin: Some(Origin::Imported),
        country_of_manufacture: text("Italy"),
        importer_name: text("Global Arms Import Co."),
        ..base("Beretta", "92FS", "BER556213", "9mm", HANDGUN)
    });

    photos(imported_beretta, &[seed_photo!("beretta-92fs-atf.jpg")]);

    // A domestic firearm, so every `origin` value appears in the seed
    // (human_seed_coverage_test's CHECK-value sweep).
    add(FirearmInput {
        notes: text("Made in the U.S.A.; no import paperwork involved."),
        estimated_value: Some(600),
        value_updated_on: None,
        verified_on: None,
        acquisition_type: Some(AcquisitionType::Bought),
        acquisition_source: text("Ridgeline Arms"),
        acquisition_date: text("2019-06-01"),
        acquisition_price: Some(560),
        origin: Some(Origin::Domestic),
        ..base("Ruger", "GP100", "RU-100234", ".357 Magnum", HANDGUN)
    });

    // -- 002 US3: identity's year
    // exception and the original-marks warning --

    // Two pre-1968 revolvers whose maker restarted serial numbering: 002 FR-008
    // accepts the pair because each carries a year of manufacture and the
    // years differ (002 contracts/ui-identification.md §8 example 6).
    add(FirearmInput {
        notes: text("Maker restarted its serial range that year; see the paired 1962 example."),
        estimated_value: Some(450),
        value_updated_on: None,
        verified_on: None,
        acquisition_type: Some(AcquisitionType::Bought),
        acquisition_source: text("Estate sale"),
        acquisition_date: text("2016-05-20"),
        origin: Some(Origin::Domestic),
        year_of_manufacture: Some(1955),
        ..base("Smith & Wesson", "Model 10", "S-100", ".38 Special", HANDGUN)
    });
    add(FirearmInput {
        notes: text("Same make, model and serial as the 1955 example; the year tells them apart."),
        estimated_value: Some(470),
        value_updated_on: None,
        verified_on: None,
        acquisition_type: Some(AcquisitionType::Bought),
        acquisition_source: text("Gun show"),
        acquisition_date: text("2018-09-08"),
        origin: Some(Origin::Domestic),
        year_of_manufacture: Some(1962),
        ..base("Smith & Wesson", "Model 10", "S-100", ".38 Special", HANDGUN)
    });

    // A matching original-marks pair, so the 002 FR-009 warning is visible when
    // editing either one: both carry the same original maker, model and
    // serial number despite different main marks. Seeded with
    // `confirmed_warnings: true` since the warning would otherwise block the
    // second insert (002 research.md §5).
    let original_marks_first = FirearmInput {
        notes: text("Original-marks warning demo, firearm 1 of 2 (edit either to see it)."),
        estimated_value: Some(700),
        value_updated_on: None,
        verified_on: None,
        acquisition_type: Some(AcquisitionType::Bought),
        acquisition_source: text("Ridgeline Arms"),
        acquisition_date: text("2021-11-02"),
        origin: Some(Origin::Imported),
        country_of_manufacture: text("Belgium"),
        original_make: text("Fabrique Nationale"),
        original_model: text("High Power"),
        original_serial_number: text("FN-70044"),
        registration_class_id: None,
        registration_form: None,
        registration_approved: None,
        registered_to: None,
        ..base("Ridgeline Arms", "Imported Hi-Power A", "RA-90001", "9mm", HANDGUN)
    };
    must(
        firearm_ops::create_firearm(conn, &original_marks_first, false, None),
        "original-marks demo 1",
    );
    let original_marks_second = FirearmInput {
        notes: text(
            "Original-marks warning demo, firearm 2 of 2 (shares firearm 1's original marks).",
        ),
        estimated_value: Some(710),
        value_updated_on: None,
        verified_on: None,
        acquisition_type: Some(AcquisitionType::Bought),
        acquisition_source: text("Ridgeline Arms"),
        acquisition_date: text("2021-11-09"),
        origin: Some(Origin::Imported),
        country_of_manufacture: text("Belgium"),
        original_make: text("Fabrique Nationale"),
        original_model: text("High Power"),
        original_serial_number: text("FN-70044"),
        registration_class_id: None,
        registration_form: None,
        registration_approved: None,
        registered_to: None,
        ..base("Ridgeline Arms", "Imported Hi-Power B", "RA-90002", "9mm", HANDGUN)
    };
    must(
        firearm_ops::create_firearm(conn, &original_marks_second, true, None),
        "original-marks demo 2",
    );

    // -- Disposed ------------------------------------------------------------

    let kel_tec = add(FirearmInput {
        notes: text("Sold at a gun show; paperwork filed."),
        estimated_value: Some(250),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2017-03-03"),
        acquisition_price: Some(220),
        ..base("Kel-Tec", "P32", "R3K123", ".32 ACP", HANDGUN)
    });
    dispose(kel_tec, DispositionType::Sold, "Mark Tanaka", "2025-02-11", 250);

    let marlin = add(FirearmInput {
        estimated_value: Some(700),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2010-04-04"),
        ..base("Marlin", "336", "MR445566", ".30-30 Win", RIFLE)
    });
    dispose(marlin, DispositionType::Gifted, "Nephew Tom (Christmas)", "2024-12-25", 0);

    let lcp = add(FirearmInput {
        estimated_value: Some(280),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2019-01-19"),
        ..base("Ruger", "LCP", "371-00099", ".380 ACP", HANDGUN)
    });
    dispose(
        lcp,
        DispositionType::LostStolen,
        "Reported to police, case 23-118342",
        "2023-07-02",
        0,
    );

    let patriot = add(FirearmInput {
        estimated_value: Some(450),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2021-06-06"),
        // 004 US2-7: disposed, so its unique
        // cartridge is still suggested.
        cartridge: text("6.5 Patriot Wildcat"),
        ..base("Mossberg", "Patriot", "MP778899", "6.5mm", RIFLE)
    });
    dispose(patriot, DispositionType::Traded, "Ridgeline Arms", "2025-06-30", 400);

    let cracked = add(FirearmInput {
        estimated_value: Some(0),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2019-04-20"),
        ..base("Remington", "Model 700 (cracked receiver)", "RR700-2231", ".30-06", RIFLE)
    });
    dispose(cracked, DispositionType::Destroyed, "County buyback program", "2025-02-11", 0);

    // -- 004 US2: suggestion and snapping data -
    //
    // Typing "sw", "smith w" or "s&w" in Make lists "Smith & Wesson" (on
    // several firearms above) and "S&W" (on one, a different notation that
    // is kept as typed); "Springfield armory" is a variant of the three
    // "Springfield Armory" firearms, and snaps to that spelling. With make
    // "Ruger" on the form, Model lists "10/22" and "Mini-14" before Marlin's
    // "336".

    add(FirearmInput {
        estimated_value: Some(475),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2020-08-14"),
        cartridge: text(".38 Special"),
        ..base("S&W", "Model 60", "S&W-60-1", ".357", HANDGUN)
    });
    // 005 US1: a Suppressor has no action, barrel
    // length or capacity. Its caliber is its bore and its cartridge the most
    // powerful one it is rated for (005 research.md §15); this one's rating isn't
    // known, so it has no cartridge. No classification.
    add(FirearmInput {
        estimated_value: Some(450),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2024-05-18"),
        overall_length_hundredths: Some(500),
        weight_tenths_oz: Some(24),
        finish: text("Cerakote graphite black"),
        ..base("SilencerCo", "Sparrow 22", "SP22-20418", ".22", SUPPRESSOR)
    });
    // 005 US2: registration is a record of what
    // the owner enters, independent of the type. A Suppressor registered as
    // Suppressor on Form 4, with the approved form attached. A .30 bore rated
    // for .300 Winchester Magnum: neither value comes from the other.
    let registered_suppressor = add(FirearmInput {
        estimated_value: Some(1100),
        value_updated_on: None,
        verified_on: None,
        cartridge: text(".300 Winchester Magnum"),
        acquisition_type: Some(AcquisitionType::Bought),
        acquisition_source: text("Ridgeline Arms"),
        acquisition_date: text("2025-09-12"),
        overall_length_hundredths: Some(690),
        weight_tenths_oz: Some(115),
        finish: text("Anodized black"),
        registration_class_id: Some(REGISTERED_SUPPRESSOR),
        registration_form: text("Form 4"),
        registration_approved: text("2026-02-10"),
        registered_to: text("Smith Family Trust"),
        ..base("Dead Air", "Sandman-K", "SMK-51207", ".30", SUPPRESSOR)
    });
    // specs/007-document-preview: the approved form, and a TIFF that looks
    // like a real scan (three US Letter pages, 200 DPI, 1-bit), unlike the
    // Glock's tiny test pages.
    documents(
        registered_suppressor,
        &[
            (
                "Form 4 approval.pdf",
                simple_pdf(&[&["Approved Form 4", "Registered to Smith Family Trust"]]),
            ),
            (
                "Bill of sale (scan).tif",
                include_bytes!("../../tests/fixtures/documents/bill-of-sale-scan.tif").to_vec(),
            ),
        ],
    );
    // A Rifle made into a short-barreled rifle on a Form 1, to the owner.
    add(FirearmInput {
        estimated_value: Some(1300),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2024-11-03"),
        barrel_length_hundredths: Some(1050),
        registration_class_id: Some(REGISTERED_SBR),
        registration_form: text("Form 1"),
        registration_approved: text("2025-06-20"),
        registered_to: text("Alex Rivera"),
        ..base("Daniel Defense", "DDM4 V7", "DD-770231", ".223", RIFLE)
    });
    // A 10.5 in barrel with no classification: nothing about it is judged.
    add(FirearmInput {
        estimated_value: Some(950),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2023-07-29"),
        barrel_length_hundredths: Some(1050),
        ..base("Ruger", "Mini Thirty", "580-90021", ".30", RIFLE)
    });
    // A select-fire rifle registered as a Machine gun (005 US3): the action and
    // the classification are entered separately.
    add(FirearmInput {
        estimated_value: Some(14500),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2025-09-12"),
        action_type_id: Some(ACTION_AUTOMATIC),
        registration_class_id: Some(REGISTERED_MACHINE_GUN),
        registration_form: text("Form 4"),
        registration_approved: text("2025-12-02"),
        registered_to: text("Alex Rivera"),
        ..base("Colt", "M16A1", "CM-3317902", ".223", RIFLE)
    });
    // A classification with no approved date yet.
    add(FirearmInput {
        estimated_value: Some(700),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2026-01-15"),
        barrel_length_hundredths: Some(1200),
        registration_class_id: Some(REGISTERED_SBS),
        registration_form: text("Form 1"),
        registered_to: text("Alex Rivera"),
        ..base("Mossberg", "590 Shockwave", "MS-400518", "12 gauge", SHOTGUN)
    });
    // Disposed of, yet its registration stays, under a unique name to search.
    let disposed_registered = add(FirearmInput {
        estimated_value: Some(800),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2022-04-09"),
        overall_length_hundredths: Some(720),
        registration_class_id: Some(REGISTERED_SUPPRESSOR),
        registration_form: text("Form 4"),
        registration_approved: text("2022-08-01"),
        registered_to: text("Zephyr Holdings LLC"),
        ..base("SilencerCo", "Sparrow", "SP-7781", ".22", SUPPRESSOR)
    });
    dispose(disposed_registered, DispositionType::Sold, "Kestrel Outfitters", "2025-03-03", 650);
    // Typed in lower case: the form snaps it to "Smith Family Trust", and
    // this record shows what is kept when it is not snapped.
    add(FirearmInput {
        estimated_value: Some(600),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2024-02-20"),
        registration_class_id: Some(REGISTERED_SUPPRESSOR),
        registered_to: text("Smith family trust"),
        ..base("Griffin Armament", "Optimus", "GA-30412", ".22", SUPPRESSOR)
    });
    add(FirearmInput {
        estimated_value: Some(300),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2019-02-02"),
        ..base("Ruger", "10/22", "0013-99001", ".22", RIFLE)
    });
    add(FirearmInput {
        estimated_value: Some(900),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2021-10-09"),
        cartridge: text(".223 Remington"),
        ..base("Ruger", "Mini-14", "580-11234", ".22", RIFLE)
    });
    add(FirearmInput {
        estimated_value: Some(550),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2022-03-12"),
        cartridge: text("9x19mm Parabellum"),
        ..base("Springfield Armory", "XD-M Elite", "XM-330021", "9mm", HANDGUN)
    });
    add(FirearmInput {
        estimated_value: Some(520),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2023-01-21"),
        ..base("Springfield Armory", "Hellcat", "HC-778812", "9mm", HANDGUN)
    });
    add(FirearmInput {
        estimated_value: Some(1100),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2023-05-05"),
        ..base("Springfield armory", "Saint Victor", "SV-556677", ".223", RIFLE)
    });

    // -- Generated filler for scrolling, grouping and search ----------------

    for input in extras {
        add(input);
    }

    seed_accessories(conn, &policies, glock, mode);
    seed_mounts(conn);
    seed_placements(conn, &places);
}

/// A valid active accessory with only the required fields.
pub fn bare_accessory(kind: i64, make: &str, model: &str) -> AccessoryInput {
    AccessoryInput {
        storage_location_id: None,
        accessory_kind_id: kind,
        make: make.into(),
        model: model.into(),
        serial_number: None,
        caliber: None,
        cartridge: None,
        notes: None,
        status: FirearmStatus::Active,
        estimated_value: None,
        value_updated_on: None,
        verified_on: None,
        acquisition_type: None,
        acquisition_source: None,
        acquisition_date: None,
        acquisition_price: None,
        disposition_type: None,
        disposition_recipient: None,
        disposition_date: None,
        disposition_price: None,
        insurance_policy_id: None,
        scheduled_coverage_amount: None,
        mounted_on: None,
    }
}

/// specs/006-accessory-links: one accessory of every kind, some with every
/// field and some with only the required ones, a pair of magazines as one
/// record, one scheduled under a policy, photos and a document, and disposed
/// accessories with retained history covering every disposition type. The
/// mounts are `seed_mounts`'.
pub fn seed_accessories(conn: &Connection, policies: &Policies, glock: i64, mode: Images) {
    let bare = bare_accessory;
    let add = |input: AccessoryInput| {
        let label = format!("{} {}", input.make, input.model);
        must(accessory_ops::create_accessory(conn, &input, None), &label).id
    };
    let dispose = |id: i64, kind: DispositionType, recipient: &str, date: &str, price: i64| {
        let input = DisposeInput {
            disposition_type: kind,
            recipient: recipient.into(),
            date: date.into(),
            price,
            with_mounted: Vec::new(),
        };
        must(accessory_ops::dispose_accessory(conn, id, &input), "an accessory disposition");
    };
    let reacquire = |id: i64| {
        must(
            accessory_ops::reverse_accessory_disposition(
                conn,
                id,
                &ReverseAccessoryDispositionInput { history: HistoryChoice::Keep },
            ),
            "reversing an accessory disposition",
        );
    };
    let photo = |id: i64, name: &str, hue: u32| {
        let bytes = mode.prepare(gradient_image(1200, 800, hue, true));
        must(photo_ops::add_photo(conn, RecordRef::Accessory(id), &bytes, name), name).id
    };

    // -- Active: one of every kind -------------------------------------------

    // Every field, scheduled under the Collector Schedule, with two photos
    // (the second chosen as its thumbnail) and a receipt.
    let scope = add(AccessoryInput {
        serial_number: text("LP-5HD-30211"),
        notes: text("Illuminated reticle; zeroed at 100 yards with 168 gr match."),
        estimated_value: Some(1_000),
        value_updated_on: None,
        verified_on: None,
        acquisition_type: Some(AcquisitionType::Bought),
        acquisition_source: text("Ridgeline Arms"),
        acquisition_date: text("2024-03-16"),
        acquisition_price: Some(1_100),
        insurance_policy_id: Some(policies.collector),
        scheduled_coverage_amount: Some(1_200),
        // On the Glock, so the Glock's documents test that preview never
        // reaches the mounted record's (specs/007 FR-007); the Leupold's own
        // receipt is below.
        mounted_on: Some(RecordRef::Firearm(glock)),
        ..bare(KIND_OPTIC, "Leupold", "VX-5HD 3-15x44")
    });
    let scope_photos = [photo(scope, "scope-front.jpg", 200), photo(scope, "scope-side.jpg", 20)];
    must(
        photo_ops::set_thumbnail_photo(conn, RecordRef::Accessory(scope), scope_photos[1]),
        "choosing an accessory thumbnail",
    );
    must(
        document_ops::add_document(
            conn,
            RecordRef::Accessory(scope),
            &simple_pdf(&[&[
                "Ridgeline Arms",
                "Sales receipt",
                "Leupold VX-5HD 3-15x44 - 1,100.00",
            ]]),
            "receipt-leupold.pdf",
        ),
        "an accessory receipt",
    );
    add(AccessoryInput {
        serial_number: text("TL7-004418"),
        estimated_value: Some(140),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2023-11-02"),
        acquisition_price: Some(130),
        acquisition_type: Some(AcquisitionType::Gifted),
        ..bare(KIND_LIGHT, "Streamlight", "TLR-7 Sub")
    });
    // A pair of magazines kept together is one record, with the count in its
    // model and the value of both (006 FR-005).
    let magazines = add(AccessoryInput {
        caliber: text("9mm"),
        cartridge: text("9x19mm Parabellum"),
        notes: text("The two original magazines that came with the pistol."),
        estimated_value: Some(180),
        value_updated_on: None,
        verified_on: None,
        acquisition_type: Some(AcquisitionType::Bought),
        acquisition_source: text("Estate sale"),
        acquisition_date: text("2020-08-22"),
        ..bare(KIND_MAGAZINE, "Walther", "P38 magazines, pair")
    });
    photo(magazines, "p38-magazines.jpg", 120);
    add(AccessoryInput { estimated_value: Some(90), ..bare(KIND_STOCK, "Magpul", "MOE SL stock") });
    add(AccessoryInput {
        serial_number: text("AP-U-70213"),
        caliber: text(".223"),
        cartridge: text(".223 Remington"),
        estimated_value: Some(350),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2022-05-14"),
        acquisition_type: Some(AcquisitionType::Built),
        ..bare(KIND_UPPER, "Aero Precision", "M4E1 upper receiver")
    });
    add(AccessoryInput {
        serial_number: text("CB-1160"),
        caliber: text(".223"),
        estimated_value: Some(200),
        value_updated_on: None,
        verified_on: None,
        acquisition_type: Some(AcquisitionType::Traded),
        ..bare(KIND_BARREL, "Criterion", "Hybrid 16 in barrel")
    });
    add(AccessoryInput {
        estimated_value: Some(240),
        value_updated_on: None,
        verified_on: None,
        acquisition_price: Some(255),
        ..bare(KIND_TRIGGER, "Geissele", "SSA-E two-stage trigger")
    });
    add(AccessoryInput {
        estimated_value: Some(120),
        value_updated_on: None,
        verified_on: None,
        acquisition_price: Some(110),
        ..bare(KIND_MUZZLE, "SureFire", "SOCOM flash hider")
    });
    add(AccessoryInput {
        caliber: text(".22"),
        cartridge: text(".22 Long Rifle"),
        estimated_value: Some(300),
        value_updated_on: None,
        verified_on: None,
        acquisition_type: Some(AcquisitionType::Inherited),
        ..bare(KIND_CONVERSION, "CMMG", "Banshee .22 LR conversion kit")
    });
    add(AccessoryInput {
        estimated_value: Some(150),
        value_updated_on: None,
        verified_on: None,
        ..bare(KIND_MOUNT, "Geissele", "Super Precision 30 mm mount")
    });
    add(AccessoryInput {
        estimated_value: Some(110),
        value_updated_on: None,
        verified_on: None,
        ..bare(KIND_BIPOD, "Harris", "S-BRM 6-9 in bipod")
    });
    // Only the required fields, then a value, then notes.
    add(AccessoryInput {
        estimated_value: Some(40),
        value_updated_on: None,
        verified_on: None,
        ..bare(KIND_SLING, "Magpul", "MS4 two-point sling")
    });
    add(AccessoryInput {
        acquisition_type: Some(AcquisitionType::Other),
        ..bare(KIND_CASE, "Pelican", "1500 case")
    });
    add(AccessoryInput {
        notes: text("Box of spare springs, pins and a cleaning rod."),
        estimated_value: Some(25),
        value_updated_on: None,
        verified_on: None,
        ..bare(KIND_OTHER, "Real Avid", "Spare parts kit")
    });

    // -- Disposed, each type once; two keep their earlier dispositions ------

    let red_dot = add(AccessoryInput {
        estimated_value: Some(150),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2021-02-10"),
        ..bare(KIND_OPTIC, "Vortex", "Strikefire II")
    });
    dispose(red_dot, DispositionType::Sold, "Dave Rossi", "2022-06-01", 120);
    reacquire(red_dot);
    dispose(red_dot, DispositionType::Traded, "Ridgeline Arms", "2024-09-14", 110);

    let sling = add(AccessoryInput {
        estimated_value: Some(45),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2019-12-12"),
        ..bare(KIND_SLING, "Blue Force Gear", "Vickers sling")
    });
    dispose(sling, DispositionType::Gifted, "Nephew Tom", "2024-12-25", 0);

    let barrel = add(AccessoryInput {
        serial_number: text("FX-88341"),
        estimated_value: Some(220),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2020-06-30"),
        ..bare(KIND_BARREL, "Faxon", "Match barrel")
    });
    dispose(barrel, DispositionType::LostStolen, "Lost in transit, claim 23-4471", "2023-03-09", 0);
    reacquire(barrel);
    dispose(barrel, DispositionType::Sold, "Kestrel Outfitters", "2025-04-18", 190);

    let muzzle = add(AccessoryInput {
        estimated_value: Some(0),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2018-01-20"),
        ..bare(KIND_MUZZLE, "Noveske", "KX3 flash hider")
    });
    dispose(muzzle, DispositionType::Destroyed, "Cracked at the weld; scrapped", "2024-05-05", 0);

    let case = add(AccessoryInput {
        estimated_value: Some(60),
        value_updated_on: None,
        verified_on: None,
        acquisition_date: text("2017-09-01"),
        ..bare(KIND_CASE, "Plano", "Field locker")
    });
    dispose(
        case,
        DispositionType::LostStolen,
        "Stolen from a truck, report 24-9921",
        "2024-02-02",
        0,
    );

    // The blanket policy's limit leaves room for what is unscheduled.
    let unscheduled: i64 = must(
        conn.query_row(
            "SELECT COALESCE(SUM(estimated_value), 0) FROM accessories
             WHERE status = 'active' AND insurance_policy_id IS NULL",
            [],
            |row| row.get(0),
        ),
        "the unscheduled accessories' value",
    );
    assert!(
        unscheduled <= ACCESSORY_BLANKET_ALLOWANCE,
        "raise ACCESSORY_BLANKET_ALLOWANCE to at least {unscheduled}"
    );
}

/// 006 US2 (006 data-model.md "Seed and coverage"): the
/// user stories' mounts, with records of their own so the other parts of the
/// seed stay as they were. Every `mounts` column is set in some row: an
/// accessory and a firearm each as an item, and each as a host. Unvalued, so
/// the blanket policy's headroom is unchanged. Mounts are set the way the
/// forms set them, through `mountedOn` on the record's own input.
pub fn seed_mounts(conn: &Connection) {
    let add_firearm = |input: FirearmInput| {
        let label = format!("{} {}", input.make, input.model);
        RecordRef::Firearm(must(firearm_ops::create_firearm(conn, &input, false, None), &label).id)
    };
    let add_accessory = |input: AccessoryInput| {
        let label = format!("{} {}", input.make, input.model);
        RecordRef::Accessory(must(accessory_ops::create_accessory(conn, &input, None), &label).id)
    };
    let accessory = |kind: i64, make: &str, model: &str, host: RecordRef| AccessoryInput {
        mounted_on: Some(host),
        ..bare_accessory(kind, make, model)
    };

    // An optic and a suppressor on the rifle nicknamed "Deer rifle". The
    // suppressor is a firearm record and so is mounted by the firearm form's
    // field; the optic by the accessory form's.
    let deer_rifle = add_firearm(FirearmInput {
        nickname: text("Deer rifle"),
        finish: text("Walnut stock, blued"),
        ..base("Ruger", "Hawkeye Hunter", "RH-39-20417", ".308 Winchester", RIFLE)
    });
    add_accessory(accessory(KIND_OPTIC, "Vortex", "Diamondback Tactical 4-16x44", deer_rifle));
    add_firearm(FirearmInput {
        mounted_on: Some(deer_rifle),
        ..base("SilencerCo", "Hybrid 46M", "HY46-10442", ".30", SUPPRESSOR)
    });

    // A receiver with an upper carrying a scope (carrying a red dot) and a
    // light: nested mounts three deep.
    let receiver = add_firearm(FirearmInput {
        nickname: text("Stripped lower"),
        ..base("LaRue Tactical", "PredatAR lower", "LT-L-30915", ".223", RIFLE)
    });
    let upper = add_accessory(accessory(KIND_UPPER, "BCM", "RECCE-16 upper", receiver));
    let scope = add_accessory(accessory(KIND_OPTIC, "Primary Arms", "SLx 1-6x24", upper));
    add_accessory(accessory(KIND_OPTIC, "Holosun", "HS403B micro red dot", scope));
    add_accessory(accessory(KIND_LIGHT, "SureFire", "M300A Scout", upper));

    // An upper that is not on any receiver, carrying its own optic.
    let spare_upper = add_accessory(AccessoryInput {
        serial_number: text("DD-U-55102"),
        ..bare_accessory(KIND_UPPER, "Daniel Defense", "MK18 upper")
    });
    add_accessory(accessory(KIND_OPTIC, "Trijicon", "ACOG TA31 4x32", spare_upper));

    // A firearm mounted on an accessory (006 FR-010): a pistol kept in its case.
    let case =
        add_accessory(AccessoryInput { ..bare_accessory(KIND_CASE, "Pelican", "1170 case") });
    add_firearm(FirearmInput {
        mounted_on: Some(case),
        ..base("Walther", "PPK/S", "PPKS-221903", ".380", HANDGUN)
    });

    // 006 US3: a rifle carrying a launcher (a firearm) that carries a light, so
    // disposing of the rifle asks about the launcher and, through it, the
    // light.
    let carbine = add_firearm(FirearmInput {
        nickname: text("Range carbine"),
        ..base("Aero Precision", "M4E1 carbine", "AP-M4-70318", ".223", RIFLE)
    });
    let launcher = add_firearm(FirearmInput {
        mounted_on: Some(carbine),
        ..base("Midwest Industries", "40 mm launcher", "MI-L-2210", "40 mm", OTHER)
    });
    add_accessory(accessory(KIND_LIGHT, "Streamlight", "TLR-1 HL", launcher));
    // 020 US2: a sling that came with the carbine, whose value is counted in
    // the carbine's, entered as $0: a value, shown as "Valued at $0".
    add_accessory(AccessoryInput {
        estimated_value: Some(0),
        value_updated_on: None,
        verified_on: None,
        ..accessory(KIND_SLING, "Aero Precision", "Factory sling", carbine)
    });

    // A rifle disposed of with its optic, which went with it and has no
    // price of its own (006 FR-014); its light was kept, so it is active and
    // unmounted.
    let sold_rifle = add_firearm(FirearmInput {
        nickname: text("Sold with scope"),
        ..base("Savage", "110 Storm", "SV-110-46620", ".270 Winchester", RIFLE)
    });
    let sold_optic =
        add_accessory(accessory(KIND_OPTIC, "Leupold", "VX-3HD 3.5-10x40", sold_rifle));
    add_accessory(accessory(KIND_LIGHT, "Inforce", "WML Gen 2", sold_rifle));
    let RecordRef::Firearm(sold_rifle_id) = sold_rifle else { unreachable!() };
    let input = DisposeInput {
        disposition_type: DispositionType::Sold,
        recipient: "Dale Whitaker".into(),
        date: "2025-08-23".into(),
        price: 650,
        with_mounted: vec![DisposeWith { record: sold_optic, price: None }],
    };
    must(
        firearm_ops::dispose_firearm(conn, sold_rifle_id, &input),
        "a rifle disposed of with its optic",
    );
}

/// Deterministic filler: plain, valued, unscheduled firearms with distinct
/// serial numbers, spread across makes, calibers and types.
pub fn generated_firearms(count: usize) -> Vec<FirearmInput> {
    const MODELS: &[(&str, &str, &str, i64, i64)] = &[
        ("Glock", "17", "9mm", HANDGUN, 550),
        ("Beretta", "92FS", "9mm", HANDGUN, 650),
        ("Ruger", "GP100", ".357 Magnum", HANDGUN, 800),
        ("Smith & Wesson", "M&P Shield", "9mm", HANDGUN, 450),
        ("Kimber", "Micro 9", "9mm", HANDGUN, 700),
        ("Savage", "Axis", ".243 Win", RIFLE, 400),
        ("Marlin", "1895", ".45-70", RIFLE, 900),
        ("Tikka", "T3x", "6.5 Creedmoor", RIFLE, 1_000),
        ("Ruger", "American", ".308 Win", RIFLE, 550),
        ("Mossberg", "590A1", "12 gauge", SHOTGUN, 600),
        ("Stoeger", "Coach Gun", "20 gauge", SHOTGUN, 450),
        ("CVA", "Wolf", ".50 black powder", OTHER, 300),
    ];
    (0..count)
        .map(|i| {
            let (make, model, caliber, type_id, value) = MODELS[i % MODELS.len()];
            let serial = format!("GEN{:05}", i + 1);
            FirearmInput {
                estimated_value: Some(value),
                value_updated_on: None,
                verified_on: None,
                acquisition_date: Some(format!(
                    "20{:02}-{:02}-{:02}",
                    10 + i % 15,
                    1 + i % 12,
                    1 + i % 28
                )),
                ..base(make, model, &serial, caliber, type_id)
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Generated files
// ---------------------------------------------------------------------------

/// A diagonal color gradient with stripes, so each seeded photo looks
/// different in the tiles and the full-size view. PNG or JPEG.
pub fn gradient_image(width: u32, height: u32, hue: u32, jpeg: bool) -> Vec<u8> {
    let image = image::RgbImage::from_fn(width, height, |x, y| {
        let t = (x + y) as f32 / (width + height) as f32;
        let striped = ((x + y) / 40) % 2 == 0;
        let (r, g, b) =
            hsv_to_rgb((hue as f32 + t * 40.0) % 360.0, 0.55, if striped { 0.85 } else { 0.7 });
        image::Rgb([r, g, b])
    });
    let mut bytes = Vec::new();
    let format = if jpeg { image::ImageFormat::Jpeg } else { image::ImageFormat::Png };
    image.write_to(&mut Cursor::new(&mut bytes), format).expect("encode a seed image");
    bytes
}

pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (u8, u8, u8) {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let byte = |channel: f32| ((channel + m) * 255.0).round() as u8;
    (byte(r), byte(g), byte(b))
}

/// A PDF with real text, one page per slice of lines, small enough to build
/// by hand, so opening a document hands the viewer something it can
/// actually display.
pub fn simple_pdf(pages: &[&[&str]]) -> Vec<u8> {
    let escape = |line: &str| line.replace('\\', "\\\\").replace('(', "\\(").replace(')', "\\)");
    // Objects: 1 catalog, 2 page tree, 3 font, then a page and its content
    // stream for each page.
    let first_page = 4;
    let kids: Vec<String> =
        (0..pages.len()).map(|n| format!("{} 0 R", first_page + 2 * n)).collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), pages.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
    ];
    for (n, lines) in pages.iter().enumerate() {
        let mut content = String::from("BT /F1 16 Tf 72 720 Td 22 TL\n");
        for line in lines.iter() {
            content.push_str(&format!("({}) Tj T*\n", escape(line)));
        }
        content.push_str("ET");
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents {} 0 R \
             /Resources << /Font << /F1 3 0 R >> >> >>",
            first_page + 2 * n + 1
        ));
        objects.push(format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()));
    }
    let mut pdf = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    for (index, body) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.push_str(&format!("{} 0 obj\n{body}\nendobj\n", index + 1));
    }
    let xref = pdf.len();
    pdf.push_str(&format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1));
    for offset in offsets {
        pdf.push_str(&format!("{offset:010} 00000 n \n"));
    }
    pdf.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objects.len() + 1
    ));
    pdf.into_bytes()
}
