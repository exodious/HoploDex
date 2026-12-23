//! Copying records from another database into the open one (032 US1-2 to
//! US1-5, US2-3 to US2-5, FR-008, FR-010, FR-013, FR-014, FR-015, SC-001,
//! SC-004). Real SQLCipher files, real photos and documents.

use crate::import_db_sources_test::{Other, open_typed, other_passphrase, seed};
use crate::restore_sources_test::{World, fingerprint};
use crate::support;

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::import_database::ops as import_db;
use hoplodex_lib::models::import_database::{
    How, ImportAnswers, ImportCheck, ImportChoice, ImportResult,
};
use hoplodex_lib::models::record::RecordRef;
use hoplodex_lib::models::restore::Kind;

pub(crate) fn choice(kind: Kind, backup_id: i64, how: How) -> ImportChoice {
    ImportChoice { kind, backup_id, how }
}

/// The row of the source holding the record whose make (a policy: name) is `make`.
pub(crate) fn backup_id(world: &World, source: u64, kind: Kind, make: &str) -> i64 {
    let (table, column) = match kind {
        Kind::Firearm => ("firearms", "make"),
        Kind::Accessory => ("accessories", "make"),
        Kind::Policy => ("insurance_policies", "name"),
    };
    world.with_source(source, |conn| {
        conn.query_row(&format!("SELECT id FROM {table} WHERE {column} = ?1"), [make], |r| r.get(0))
            .unwrap()
    })
}

/// The row here holding the record whose make (a policy: name) is `make`.
pub(crate) fn here_id(world: &World, kind: Kind, make: &str) -> Option<i64> {
    let (table, column) = match kind {
        Kind::Firearm => ("firearms", "make"),
        Kind::Accessory => ("accessories", "make"),
        Kind::Policy => ("insurance_policies", "name"),
    };
    world
        .session
        .read(world.id(), |conn| {
            Ok(conn
                .query_row(&format!("SELECT id FROM {table} WHERE {column} = ?1"), [make], |r| {
                    r.get(0)
                })
                .ok())
        })
        .unwrap()
}

pub(crate) fn count(world: &World, table: &str) -> i64 {
    world
        .session
        .read(world.id(), |conn| {
            Ok(conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0)).unwrap())
        })
        .unwrap()
}

pub(crate) fn apply(
    world: &World,
    source: u64,
    choices: &[ImportChoice],
    answers: &ImportAnswers,
    confirmed: bool,
) -> Result<ImportResult, CommandError> {
    import_db::apply_import(&world.session, world.id(), source, choices, answers, confirmed)
}

pub(crate) fn check(world: &World, source: u64, choices: &[ImportChoice]) -> ImportCheck {
    import_db::check_import(&world.session, world.id(), source, choices, &ImportAnswers::default())
        .unwrap()
}

/// The answer as the page sends it: `wire` is `withoutPolicy` or `alsoCopyPolicy` (032 contracts/tauri-commands.md).
pub(crate) fn answers(policy: i64, wire: &str) -> ImportAnswers {
    serde_json::from_value(serde_json::json!({ "insurance": { policy.to_string(): wire } }))
        .unwrap()
}

fn one(world: &World, sql: &str) -> String {
    world
        .session
        .read(world.id(), |conn| Ok(conn.query_row(sql, [], |r| r.get::<_, String>(0)).unwrap()))
        .unwrap()
}

/// A source with one firearm that has everything: dates, a past disposition,
/// two photos (the second the main one) and a document.
fn rich(world: &World) -> (Other, u64) {
    let other = Other::make(world, "Rich", &other_passphrase(), |conn| {
        let mut firearm = support::firearm("Colt", "Python", "A100");
        firearm.notes = Some("Grandfather's".into());
        firearm.finish = Some("Blued".into());
        firearm.estimated_value = Some(1200);
        firearm.value_updated_on = Some("2026-03-04".into());
        firearm.verified_on = Some("2026-04-05".into());
        let id = hoplodex_lib::commands::firearms::ops::create_firearm(conn, &firearm, false, None)
            .unwrap()
            .id;
        seed::photo(conn, RecordRef::Firearm(id), "front.png");
        seed::photo(conn, RecordRef::Firearm(id), "back.png");
        seed::document(conn, RecordRef::Firearm(id), "receipt.txt");
        conn.execute(
            "UPDATE firearms SET created_at = '2020-01-02 03:04:05',
                 thumbnail_photo_id = (SELECT id FROM photos WHERE firearm_id = ?1 ORDER BY id DESC LIMIT 1)
             WHERE id = ?1",
            [id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO disposition_history (firearm_id, disposition_type, disposition_recipient,
                 disposition_date, disposition_price, reversed_at)
             VALUES (?1, 'sold', 'Dad', '2021-05-06', 900, '2022-01-01 00:00:00')",
            [id],
        )
        .unwrap();
        let scope = seed::accessory(conn, "Leupold", "VX-3");
        seed::photo(conn, RecordRef::Accessory(scope), "scope.png");
    });
    let source = open_typed(world, &other).source_id;
    (other, source)
}

// 032 US1-2, US1-3, FR-010, SC-001: a record is copied whole: every field, its
// past dispositions, photos and which is main, documents, identifier and dates,
// byte for byte; no backup is made and one is due.
#[test]
fn a_new_record_is_copied_whole_and_byte_for_byte() {
    let world = World::new();
    let (other, source) = rich(&world);
    let before = fingerprint(&other.path);
    let firearm = backup_id(&world, source, Kind::Firearm, "Colt");
    let accessory = backup_id(&world, source, Kind::Accessory, "Leupold");

    let result = apply(
        &world,
        source,
        &[choice(Kind::Firearm, firearm, How::New), choice(Kind::Accessory, accessory, How::New)],
        &ImportAnswers::default(),
        false,
    )
    .unwrap();

    assert_eq!((result.created.firearms, result.created.accessories), (1, 1));
    assert_eq!((result.photos, result.documents), (3, 1));
    let id = here_id(&world, Kind::Firearm, "Colt").unwrap();
    let here = world.firearm(id);
    assert_eq!(here.notes.as_deref(), Some("Grandfather's"));
    assert_eq!(here.estimated_value, Some(1200));
    assert_eq!(here.value_updated_on.as_deref(), Some("2026-03-04"));
    assert_eq!(here.verified_on.as_deref(), Some("2026-04-05"));
    let source_uid: String = world.with_source(source, |c| {
        c.query_row("SELECT uid FROM firearms WHERE make = 'Colt'", [], |r| r.get(0)).unwrap()
    });
    assert_eq!(one(&world, "SELECT uid FROM firearms WHERE make = 'Colt'"), source_uid);
    assert_eq!(
        one(&world, "SELECT created_at FROM firearms WHERE make = 'Colt'"),
        "2020-01-02 03:04:05"
    );
    assert_eq!(
        one(&world, "SELECT disposition_recipient FROM disposition_history"),
        "Dad",
        "past dispositions come with it"
    );
    assert_eq!(
        one(
            &world,
            "SELECT p.original_filename FROM firearms f JOIN photos p ON p.id = f.thumbnail_photo_id
             WHERE f.make = 'Colt'"
        ),
        "back.png",
        "the main photo is the one the other database had"
    );
    let (here_bytes, source_bytes): (Vec<u8>, Vec<u8>) = (
        world
            .session
            .read(world.id(), |c| {
                Ok(c.query_row("SELECT file_bytes FROM document_attachments", [], |r| r.get(0))
                    .unwrap())
            })
            .unwrap(),
        world.with_source(source, |c| {
            c.query_row("SELECT file_bytes FROM document_attachments", [], |r| r.get(0)).unwrap()
        }),
    );
    assert_eq!(here_bytes, source_bytes);
    assert_eq!(one(&world, "SELECT CAST(changes_waiting AS TEXT) FROM app_state"), "1");
    assert_eq!(fingerprint(&other.path), before, "the other file is untouched (032 SC-002)");
}

// 032 FR-013: entry text that differs only in case or spacing from a spelling
// in use here is changed to it, and the result says so.
#[test]
fn entry_text_is_changed_to_the_spelling_in_use_here_and_reported() {
    let world = World::new();
    world.add_firearm("Colt", "Python", "H1");
    let other = Other::make(&world, "Spelled", &other_passphrase(), |conn| {
        seed::firearm(conn, "COLT", "Anaconda", "S1");
    });
    let source = open_typed(&world, &other).source_id;
    let id = backup_id(&world, source, Kind::Firearm, "COLT");

    let result = apply(
        &world,
        source,
        &[choice(Kind::Firearm, id, How::New)],
        &ImportAnswers::default(),
        false,
    )
    .unwrap();

    assert_eq!(here_id(&world, Kind::Firearm, "COLT"), None);
    assert!(
        result.notes.iter().any(|n| n.contains("Make") && n.contains("\u{201C}Colt\u{201D}")),
        "{:?}",
        result.notes
    );
    assert_eq!(count(&world, "firearms"), 2);
}

// 032 FR-014, SC-004: a refusal anywhere saves nothing, and names the record.
#[test]
fn a_refusal_saves_nothing_and_names_the_record() {
    let world = World::new();
    // Here, a firearm with 30 photos; in the other database, the same firearm
    // with 30 more: replacing it would pass the 50 a record can have.
    let here = world.add_firearm("Zzz", "Heavy", "Z1");
    world
        .session
        .write(world.id(), |conn| {
            support::answer_photo_storage(conn);
            for n in 0..30 {
                hoplodex_lib::commands::photos::ops::add_photo(
                    conn,
                    RecordRef::Firearm(here),
                    &support::sample_png_bytes(),
                    &format!("here{n}.png"),
                )?;
            }
            Ok(())
        })
        .unwrap();
    let other = Other::make(&world, "Heavy", &other_passphrase(), |conn| {
        seed::firearm(conn, "Aaa", "Good", "G1");
        let heavy = seed::firearm(conn, "Zzz", "Heavy", "z1");
        for n in 0..30 {
            seed::photo(conn, RecordRef::Firearm(heavy), &format!("there{n}.png"));
        }
    });
    let source = open_typed(&world, &other).source_id;
    let choices = [
        choice(Kind::Firearm, backup_id(&world, source, Kind::Firearm, "Aaa"), How::New),
        choice(Kind::Firearm, backup_id(&world, source, Kind::Firearm, "Zzz"), How::Replace),
    ];

    let err = apply(&world, source, &choices, &ImportAnswers::default(), true).unwrap_err();
    let checked = check(&world, source, &choices);

    assert!(err.message.contains("Zzz Heavy") && err.message.contains("photos"), "{}", err.message);
    assert_eq!(count(&world, "firearms"), 1, "the first record was not kept");
    assert_eq!(count(&world, "photos"), 30);
    assert_eq!(checked.refusals.len(), 1);
    assert_eq!(checked.refusals[0].record, "Zzz Heavy");
}

// 032 FR-012: a nickname already used here arrives empty, and the result says so.
#[test]
fn a_nickname_used_here_arrives_empty_and_is_noted() {
    let world = World::new();
    let id = world.add_firearm("Colt", "Python", "H1");
    world.edit(id, |f| f.nickname = Some("Snake".into()));
    let other = Other::make(&world, "Nick", &other_passphrase(), |conn| {
        let mut f = support::firearm("Ruger", "Mk IV", "R1");
        f.nickname = Some("Snake".into());
        hoplodex_lib::commands::firearms::ops::create_firearm(conn, &f, false, None).unwrap();
    });
    let source = open_typed(&world, &other).source_id;
    let id = backup_id(&world, source, Kind::Firearm, "Ruger");

    let result = apply(
        &world,
        source,
        &[choice(Kind::Firearm, id, How::New)],
        &ImportAnswers::default(),
        false,
    )
    .unwrap();

    let ruger = world.firearm(here_id(&world, Kind::Firearm, "Ruger").unwrap());
    assert_eq!(ruger.nickname, None);
    assert!(result.notes.iter().any(|n| n.contains("nickname")), "{:?}", result.notes);
}

// 032 FR-014: a check saves nothing, not even a record of having changed.
#[test]
fn a_check_writes_nothing() {
    let world = World::new();
    let (_other, source) = rich(&world);
    let id = backup_id(&world, source, Kind::Firearm, "Colt");

    let checked = check(&world, source, &[choice(Kind::Firearm, id, How::New)]);

    assert!(checked.refusals.is_empty());
    assert_eq!(count(&world, "firearms"), 0);
    assert_eq!(count(&world, "photos"), 0);
    assert_eq!(one(&world, "SELECT CAST(changes_waiting AS TEXT) FROM app_state"), "0");
}

// 032 FR-008: a choice that doesn't fit its row, the same row twice, and a row
// the source doesn't hold are refused before anything is saved.
#[test]
fn choices_that_do_not_fit_are_refused() {
    let world = World::new();
    world.add_firearm("Colt", "Python", "A100");
    let (_other, source) = rich(&world);
    let colt = backup_id(&world, source, Kind::Firearm, "Colt");
    let scope = backup_id(&world, source, Kind::Accessory, "Leupold");

    for choices in [
        vec![choice(Kind::Firearm, colt, How::New)], // it is here already
        vec![choice(Kind::Accessory, scope, How::Replace)], // there is nothing to replace
        vec![choice(Kind::Accessory, scope, How::New), choice(Kind::Accessory, scope, How::New)],
        vec![choice(Kind::Accessory, 9999, How::New)],
    ] {
        let err = apply(&world, source, &choices, &ImportAnswers::default(), true).unwrap_err();
        assert_eq!(err.code, "VALIDATION_ERROR");
    }
    assert_eq!(count(&world, "accessories"), 0);
}

// 032 US2-3, FR-008, Q3: Replace takes all the fields and the photos and
// documents the record lacks, removes none, keeps the record's identifier, mount
// and main photo, and needs the confirmation.
#[test]
fn replace_takes_the_fields_and_adds_what_is_missing_and_needs_confirming() {
    let world = World::new();
    let here = world.add_firearm("Colt", "Python", "a100");
    world.edit(here, |f| f.notes = Some("mine".into()));
    world
        .session
        .write(world.id(), |conn| {
            support::answer_photo_storage(conn);
            hoplodex_lib::commands::photos::ops::add_photo(
                conn,
                RecordRef::Firearm(here),
                &support::sample_png_bytes(),
                "mine.png",
            )
        })
        .unwrap();
    let uid_before = one(&world, "SELECT uid FROM firearms");
    let (_other, source) = rich(&world);
    let colt = backup_id(&world, source, Kind::Firearm, "Colt");
    let choices = [choice(Kind::Firearm, colt, How::Replace)];

    let err = apply(&world, source, &choices, &ImportAnswers::default(), false).unwrap_err();
    assert_eq!(err.code, "CONFIRMATION_REQUIRED");
    assert_eq!(world.firearm(here).notes.as_deref(), Some("mine"));
    assert!(check(&world, source, &choices).replaces.iter().any(|l| l.contains("Colt")));

    let result = apply(&world, source, &choices, &ImportAnswers::default(), true).unwrap();

    assert_eq!(result.replaced.firearms, 1);
    assert_eq!(world.firearm(here).notes.as_deref(), Some("Grandfather's"));
    assert_eq!(one(&world, "SELECT uid FROM firearms"), uid_before, "it keeps its identifier here");
    assert_eq!(count(&world, "firearms"), 1);
    assert_eq!(
        count(&world, "photos"),
        3,
        "its own photo stays and the other database's two are added"
    );
    assert_eq!(count(&world, "document_attachments"), 1);
    assert_eq!(
        one(
            &world,
            "SELECT p.original_filename FROM firearms f JOIN photos p ON p.id = f.thumbnail_photo_id"
        ),
        "mine.png",
        "the main photo is left as it was"
    );
}

// 032 US2-4: Add as new makes a second record with an identifier of its own and
// the other's content; the record that was there stays.
#[test]
fn add_as_new_makes_a_second_record_with_its_own_identifier() {
    let world = World::new();
    let (_other, source) = rich(&world);
    let scope = backup_id(&world, source, Kind::Accessory, "Leupold");
    apply(
        &world,
        source,
        &[choice(Kind::Accessory, scope, How::New)],
        &ImportAnswers::default(),
        false,
    )
    .unwrap();

    let result = apply(
        &world,
        source,
        &[choice(Kind::Accessory, scope, How::AddAsNew)],
        &ImportAnswers::default(),
        false,
    )
    .unwrap();

    assert_eq!(result.created.accessories, 1);
    assert_eq!(count(&world, "accessories"), 2);
    assert_eq!(one(&world, "SELECT CAST(count(DISTINCT uid) AS TEXT) FROM accessories"), "2");
    assert_eq!(
        one(&world, "SELECT CAST(count(DISTINCT uid) AS TEXT) FROM photos"),
        "2",
        "its photos have identifiers of their own"
    );
}

// 032 US2-4, FR-010: an Add as new copy's main photo is its own copy of the
// other's main photo, not the photo of the record that shares the source's
// photo identifiers (an import from a copy of this database).
#[test]
fn add_as_new_keeps_the_main_photo_among_its_own_photos() {
    let world = World::new();
    let (_other, source) = rich(&world);
    let colt = backup_id(&world, source, Kind::Firearm, "Colt");
    apply(
        &world,
        source,
        &[choice(Kind::Firearm, colt, How::New)],
        &ImportAnswers::default(),
        false,
    )
    .unwrap();
    world
        .session
        .write(world.id(), |conn| {
            conn.execute(
                "UPDATE firearms SET status = 'disposed', disposition_type = 'sold',
                 disposition_recipient = 'x', disposition_date = '2020-01-01'",
                [],
            )
            .map_err(hoplodex_lib::commands::CommandError::from_db)
        })
        .unwrap();
    let thumbnail_of = |newest: bool| {
        let order = if newest { "DESC" } else { "ASC" };
        one(
            &world,
            &format!(
                "SELECT f.id || '|' || f.thumbnail_photo_id || '|' || p.firearm_id || '|' || p.original_filename
                 FROM firearms f JOIN photos p ON p.id = f.thumbnail_photo_id
                 ORDER BY f.id {order} LIMIT 1"
            ),
        )
    };
    let before = thumbnail_of(false);

    apply(
        &world,
        source,
        &[choice(Kind::Firearm, colt, How::AddAsNew)],
        &ImportAnswers::default(),
        false,
    )
    .unwrap();

    let copy = thumbnail_of(true);
    let parts: Vec<&str> = copy.split('|').collect();
    assert_eq!(parts[0], parts[2], "the copy's main photo belongs to the copy: {copy}");
    assert_eq!(parts[3], "back.png", "and is the one that was main in the other database");
    assert_eq!(thumbnail_of(false), before, "the record that was here keeps its own main photo");
}

// 032 US2-5: Add as new is refused where a duplicate is forbidden.
#[test]
fn add_as_new_is_refused_where_a_duplicate_is_forbidden() {
    let world = World::new();
    world.add_firearm("Colt", "Python", "A100");
    let (_other, source) = rich(&world);
    let colt = backup_id(&world, source, Kind::Firearm, "Colt");

    let err = apply(
        &world,
        source,
        &[choice(Kind::Firearm, colt, How::AddAsNew)],
        &ImportAnswers::default(),
        true,
    )
    .unwrap_err();

    assert_eq!(err.code, "VALIDATION_ERROR");
    assert_eq!(count(&world, "firearms"), 1);
}

// 032 FR-016: a stop between records saves nothing.
#[test]
fn a_stop_saves_nothing() {
    let world = World::new();
    let other = Other::make(&world, "Two", &other_passphrase(), |conn| {
        seed::firearm(conn, "Aaa", "One", "1");
        seed::firearm(conn, "Bbb", "Two", "2");
    });
    let source = open_typed(&world, &other).source_id;
    let choices = [
        choice(Kind::Firearm, backup_id(&world, source, Kind::Firearm, "Aaa"), How::New),
        choice(Kind::Firearm, backup_id(&world, source, Kind::Firearm, "Bbb"), How::New),
    ];
    let calls = std::sync::atomic::AtomicUsize::new(0);

    // Stopped after the first record was saved: it is undone with the rest.
    let stopped = world
        .session
        .write_open(world.id(), |open| {
            let source = open.restore_sources.get(source)?.conn();
            Ok(hoplodex_lib::services::import_db::apply::run(
                &open.conn,
                source,
                &choices,
                &ImportAnswers::default(),
                hoplodex_lib::services::import_db::apply::RunMode::Apply { confirmed: true },
                "2026-12-01",
                &|| calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) >= 2,
            )
            .err())
        })
        .unwrap();

    assert_eq!(stopped.unwrap().code, "OPERATION_STOPPED");
    assert_eq!(count(&world, "firearms"), 0);
}

// 003 FR-037, 032 FR-016: a check stops between a record's photos too, and
// says it was the check that stopped.
#[test]
fn a_check_stops_within_a_record() {
    use hoplodex_lib::services::import_db::apply::{RunMode, run};

    let world = World::new();
    let other = Other::make(&world, "Two", &other_passphrase(), |conn| {
        let id = seed::firearm(conn, "Aaa", "One", "1");
        seed::photo(conn, RecordRef::Firearm(id), "a.png");
        seed::photo(conn, RecordRef::Firearm(id), "b.png");
    });
    let source = open_typed(&world, &other).source_id;
    let choices =
        [choice(Kind::Firearm, backup_id(&world, source, Kind::Firearm, "Aaa"), How::New)];
    let calls = std::sync::atomic::AtomicUsize::new(0);

    // Not as it is planned, started or about to be saved: only at a photo.
    let stopped = world
        .session
        .trial_open(world.id(), |open| {
            let source = open.restore_sources.get(source)?.conn();
            Ok(run(
                &open.conn,
                source,
                &choices,
                &ImportAnswers::default(),
                RunMode::Check,
                "2026-12-01",
                &|| calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) >= 3,
            )
            .err())
        })
        .unwrap();

    let stopped = stopped.expect("the check ran to its end");
    assert_eq!(stopped.code, "OPERATION_STOPPED");
    assert_eq!(stopped.details.unwrap()["operation"], "checkImport");
}

// 032 FR-015, FR-020, SC-002: after every list, check and apply, a refused one
// included, the other file's length, time and bytes are the same, and the open
// database's passphrase and settings and the other's are as they were.
#[test]
fn nothing_of_the_other_database_changes_whatever_is_done() {
    let world = World::new();
    let (other, source) = rich(&world);
    world.add_firearm("Colt", "Python", "a100");
    let before = fingerprint(&other.path);
    let settings = || {
        world
            .session
            .read(world.id(), |conn| {
                Ok(conn
                    .query_row("SELECT group_concat(key || '=' || value) FROM settings", [], |r| {
                        r.get::<_, Option<String>>(0)
                    })
                    .unwrap_or_default())
            })
            .unwrap()
    };
    let settings_before = settings();
    let colt = backup_id(&world, source, Kind::Firearm, "Colt");
    let scope = backup_id(&world, source, Kind::Accessory, "Leupold");

    let _ = import_db::list_import_records(
        &world.session,
        world.id(),
        source,
        "",
        Kind::Firearm,
        false,
        200,
    );
    let _ = check(&world, source, &[choice(Kind::Firearm, colt, How::Replace)]);
    // Refused (needs confirming), then taken.
    let _ = apply(
        &world,
        source,
        &[choice(Kind::Firearm, colt, How::Replace)],
        &ImportAnswers::default(),
        false,
    );
    apply(
        &world,
        source,
        &[choice(Kind::Firearm, colt, How::Replace), choice(Kind::Accessory, scope, How::New)],
        &ImportAnswers::default(),
        true,
    )
    .unwrap();

    assert_eq!(fingerprint(&other.path), before);
    assert_eq!(settings(), settings_before);
    world.with_source(source, |conn| {
        assert!(conn.execute("DELETE FROM firearms", []).is_err(), "the source stays read-only");
    });
}

// 041 FR-021, 032 FR-014: a pre-check that meets a rollback saves nothing: the
// records after it must not be saved for real.
#[test]
fn a_check_that_meets_a_rollback_saves_nothing() {
    let world = World::new();
    let makes = ["First", "Second", "Third", "Fourth"];
    let other = Other::make(&world, "Rolled", &other_passphrase(), |conn| {
        for make in makes {
            seed::firearm(conn, make, "Model", make);
        }
    });
    let source = open_typed(&world, &other).source_id;
    let choices: Vec<ImportChoice> = makes
        .iter()
        .map(|make| {
            let kind = Kind::Firearm;
            choice(kind, backup_id(&world, source, kind, make), How::New)
        })
        .collect();
    world
        .session
        .write(world.id(), |conn| {
            conn.execute_batch(
                "CREATE TEMP TRIGGER probe AFTER INSERT ON firearms WHEN NEW.make = 'Second'
                 BEGIN SELECT RAISE(ROLLBACK, 'probe'); END",
            )
            .unwrap();
            Ok(())
        })
        .unwrap();
    let before = count(&world, "firearms");

    let checked = import_db::check_import(
        &world.session,
        world.id(),
        source,
        &choices,
        &ImportAnswers::default(),
    );

    assert_eq!(count(&world, "firearms"), before, "a check saved records after the rollback");
    checked.expect_err("the rollback is reported");
}
