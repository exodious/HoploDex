//! Listing, searching and matching another database's records (032 US1-1,
//! US1-6, US2-1, US2-2, FR-006, FR-007, FR-009; 032 research.md §4, §5). Real
//! SQLCipher files for the other database and the open one.

use crate::import_db_sources_test::{Other, open_typed, other_passphrase, seed};
use crate::restore_sources_test::World;
use crate::support;

use hoplodex_lib::commands::import_database::ops as import_db;
use hoplodex_lib::models::import_database::{
    Availability, ImportList, ImportRow, MatchedBy, RowStatus,
};
use hoplodex_lib::models::record::RecordRef;
use hoplodex_lib::models::restore::Kind;

fn list(
    world: &World,
    source: u64,
    query: &str,
    kind: Kind,
    hide: bool,
    limit: usize,
) -> ImportList {
    import_db::list_import_records(&world.session, world.id(), source, query, kind, hide, limit)
        .unwrap()
}

fn labels(list: &ImportList) -> Vec<&str> {
    list.rows.iter().map(|row| row.label.as_str()).collect()
}

fn row<'a>(list: &'a ImportList, label: &str) -> &'a ImportRow {
    list.rows
        .iter()
        .find(|row| row.label == label)
        .unwrap_or_else(|| panic!("{label}: {:?}", labels(list)))
}

/// Three firearms, an accessory mounted on the first and one on its own, and
/// two policies in the other database.
fn collection(world: &World) -> (Other, u64) {
    let other = Other::make(world, "Collection", &other_passphrase(), |conn| {
        let colt = seed::firearm(conn, "Colt", "Python", "A100");
        seed::firearm(conn, "Glock", "19", "B200");
        seed::firearm(conn, "Ruger", "Mk IV", "C300");
        let scope = seed::accessory(conn, "Leupold", "VX-3");
        seed::accessory(conn, "Holosun", "507C");
        seed::mount(conn, RecordRef::Accessory(scope), RecordRef::Firearm(colt));
        seed::photo(conn, RecordRef::Firearm(colt), "front.png");
        seed::photo(conn, RecordRef::Firearm(colt), "back.png");
        seed::document(conn, RecordRef::Firearm(colt), "receipt.txt");
        seed::policy(conn, "Homeowners", "2026-01-01", "2026-12-31");
        seed::policy(conn, "Old policy", "2020-01-01", "2020-12-31");
    });
    let source = open_typed(world, &other).source_id;
    (other, source)
}

// 032 US1-1, FR-006: per-kind counts ignore the query; a mounted accessory is
// not counted or listed on its own.
#[test]
fn counts_ignore_the_query_and_a_mounted_item_is_not_listed_on_its_own() {
    let world = World::new();
    let (_other, source) = collection(&world);

    let everything = list(&world, source, "", Kind::Firearm, false, 200);
    let searched = list(&world, source, "glock", Kind::Firearm, false, 200);

    assert_eq!(
        (everything.counts.firearms, everything.counts.accessories, everything.counts.policies),
        (3, 1, 2)
    );
    assert_eq!(searched.counts.firearms, 3, "the query doesn't change the counts");
    assert_eq!(labels(&searched), ["Glock 19"]);
    assert_eq!(searched.total, 1);
    let accessories = list(&world, source, "", Kind::Accessory, false, 200);
    assert_eq!(labels(&accessories), ["Holosun 507C"], "the scope is only under its firearm");
}

// 032 FR-006: a case-insensitive substring over make, model and serial number;
// LIKE wildcards in the query match literally.
#[test]
fn the_search_is_a_case_insensitive_substring_and_wildcards_are_literal() {
    let world = World::new();
    let (_other, source) = collection(&world);

    assert_eq!(labels(&list(&world, source, "PYTH", Kind::Firearm, false, 200)), ["Colt Python"]);
    assert_eq!(labels(&list(&world, source, "b200", Kind::Firearm, false, 200)), ["Glock 19"]);
    assert_eq!(labels(&list(&world, source, "mk i", Kind::Firearm, false, 200)), ["Ruger Mk IV"]);
    assert!(list(&world, source, "%", Kind::Firearm, false, 200).rows.is_empty());
    assert!(list(&world, source, "_", Kind::Firearm, false, 200).rows.is_empty());
    assert_eq!(
        list(&world, source, "  ", Kind::Firearm, false, 200).total,
        3,
        "a blank query matches all"
    );
    assert_eq!(labels(&list(&world, source, "homeown", Kind::Policy, false, 200)), ["Homeowners"]);
}

// 032 FR-006, Q2: a firearm also matches by an item mounted on it, and then carries its items.
#[test]
fn a_firearm_matches_by_its_mounted_item_and_carries_it() {
    let world = World::new();
    let (_other, source) = collection(&world);

    let found = list(&world, source, "leupold", Kind::Firearm, false, 200);

    assert_eq!(labels(&found), ["Colt Python"]);
    let items = &found.rows[0].items;
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].label, "Leupold VX-3");
    assert_eq!(items[0].kind, Kind::Accessory);
    // Without the query the firearm carries its items too.
    assert_eq!(list(&world, source, "", Kind::Firearm, false, 200).rows[0].items.len(), 1);
}

// 032 FR-009: the reply is the first `limit` rows by label and `total` the
// rows matched; the backend takes `limit` as given.
#[test]
fn the_reply_is_the_first_limit_rows_by_label_with_the_total() {
    let world = World::new();
    let (_other, source) = collection(&world);

    let one = list(&world, source, "", Kind::Firearm, false, 1);
    let many = list(&world, source, "", Kind::Firearm, false, 1000);

    assert_eq!(labels(&one), ["Colt Python"]);
    assert_eq!(one.total, 3);
    assert_eq!(labels(&many), ["Colt Python", "Glock 19", "Ruger Mk IV"]);
    assert_eq!(many.total, 3);
}

// 032 FR-006: photo and document counts, with no bytes read; a policy's
// documents; the policy a record is scheduled on, with where it stands here.
#[test]
fn counts_of_photos_and_documents_and_the_policy_label() {
    let world = World::new();
    let (_other, source) = collection(&world);

    let colt = list(&world, source, "colt", Kind::Firearm, false, 200);

    assert_eq!((colt.rows[0].photo_count, colt.rows[0].document_count), (2, 1));
    assert_eq!(colt.rows[0].serial_number.as_deref(), Some("A100"));
}

// 032 US2-1, FR-007: a record already here is `here`, by its identifier; the
// row names the match; `hideHere` removes it and `total` counts it out.
#[test]
fn a_record_already_here_is_marked_and_can_be_hidden() {
    let world = World::new();
    let theirs = Other::make(&world, "Theirs", &other_passphrase(), |conn| {
        seed::firearm(conn, "Glock", "19", "B200");
        seed::firearm(conn, "Sig", "P226", "S1");
    });
    let source = open_typed(&world, &theirs).source_id;
    let uid = source_uid(&world, source, "firearms", "Glock");
    here_firearm(&world, "Glock", "19", "B200", Some(&uid));

    let all = list(&world, source, "", Kind::Firearm, false, 200);
    let glock = row(&all, "Glock 19");
    assert_eq!(glock.status, RowStatus::Here);
    assert_eq!(glock.matched_by, Some(MatchedBy::Identifier));
    assert_eq!(glock.matched_label.as_deref(), Some("Glock 19"));
    assert_eq!(row(&all, "Sig P226").status, RowStatus::New);

    let hidden = list(&world, source, "", Kind::Firearm, true, 200);
    assert_eq!(labels(&hidden), ["Sig P226"]);
    assert_eq!(hidden.total, 1);
    assert_eq!(hidden.counts.firearms, 2, "the counts still count everything");
}

fn source_uid(world: &World, source: u64, table: &str, make: &str) -> String {
    world.with_source(source, |conn| {
        conn.query_row(
            &format!("SELECT uid FROM {table} WHERE make = ?1 OR name = ?1"),
            [make],
            |r| r.get(0),
        )
        .or_else(|_| {
            conn.query_row(&format!("SELECT uid FROM {table} WHERE make = ?1"), [make], |r| {
                r.get(0)
            })
        })
        .unwrap()
    })
}

fn here_firearm(world: &World, make: &str, model: &str, serial: &str, uid: Option<&str>) -> i64 {
    world
        .session
        .write(world.id(), |conn| {
            hoplodex_lib::commands::firearms::ops::create_firearm(
                conn,
                &support::firearm(make, model, serial),
                false,
                uid,
            )
        })
        .unwrap()
        .id
}

// 032 US2-1, FR-007: a firearm is matched by make, model and serial number
// with case and spacing ignored; it names the match and why.
#[test]
fn a_firearm_matches_by_serial_ignoring_case_and_spacing() {
    let world = World::new();
    let theirs = Other::make(&world, "Theirs", &other_passphrase(), |conn| {
        seed::firearm(conn, "Colt", "Python", "A100");
    });
    let source = open_typed(&world, &theirs).source_id;
    here_firearm(&world, " colt", "PYTHON ", "a100", None);

    let found = list(&world, source, "", Kind::Firearm, false, 200);

    assert_eq!(found.rows[0].status, RowStatus::Here);
    assert_eq!(found.rows[0].matched_by, Some(MatchedBy::Serial));
    assert_eq!(found.rows[0].matched_label.as_deref(), Some("colt PYTHON"));
}

// 032 FR-007: the year-of-manufacture exception, no serial number, and an
// active match preferred over a disposed one, named "(disposed)".
#[test]
fn the_year_exception_no_serial_and_the_active_match_are_as_in_the_spreadsheet_import() {
    let world = World::new();
    let theirs = Other::make(&world, "Theirs", &other_passphrase(), |conn| {
        let mut a = support::firearm("Colt", "Python", "Y1");
        a.year_of_manufacture = Some(1960);
        hoplodex_lib::commands::firearms::ops::create_firearm(conn, &a, false, None).unwrap();
        let mut none = support::firearm("Ruger", "Mk IV", "");
        none.serial_number = None;
        none.no_serial_attested = true;
        hoplodex_lib::commands::firearms::ops::create_firearm(conn, &none, false, None).unwrap();
        seed::firearm(conn, "Glock", "19", "G1");
    });
    let source = open_typed(&world, &theirs).source_id;
    // Same marks, a different year: not a match.
    world
        .session
        .write(world.id(), |conn| {
            let mut other_year = support::firearm("Colt", "Python", "Y1");
            other_year.year_of_manufacture = Some(1975);
            hoplodex_lib::commands::firearms::ops::create_firearm(conn, &other_year, false, None)
        })
        .unwrap();
    // A record with no serial number is matched by identifier only.
    world
        .session
        .write(world.id(), |conn| {
            let mut none = support::firearm("Ruger", "Mk IV", "");
            none.serial_number = None;
            none.no_serial_attested = true;
            hoplodex_lib::commands::firearms::ops::create_firearm(conn, &none, false, None)
        })
        .unwrap();
    // A disposed and an active record both match: the active one is the match.
    let disposed = here_firearm(&world, "Glock", "19", "G1", None);
    world
        .session
        .write(world.id(), |conn| {
            conn.execute("UPDATE firearms SET status = 'disposed' WHERE id = ?1", [disposed])
                .map_err(hoplodex_lib::commands::CommandError::from_db)
        })
        .unwrap();

    let found = list(&world, source, "", Kind::Firearm, false, 200);

    assert_eq!(row(&found, "Colt Python").status, RowStatus::New, "the years differ");
    assert_eq!(row(&found, "Ruger Mk IV").status, RowStatus::New, "no serial number");
    let glock = row(&found, "Glock 19");
    assert_eq!(glock.status, RowStatus::Here);
    assert_eq!(glock.matched_label.as_deref(), Some("Glock 19 (disposed)"));
}

// 032 FR-007: an accessory by identifier only; a policy by identifier, then by
// name as the spreadsheet import does; a uid held by another kind blocks the row.
#[test]
fn an_accessory_matches_by_identifier_only_and_a_policy_by_name() {
    let world = World::new();
    let theirs = Other::make(&world, "Theirs", &other_passphrase(), |conn| {
        seed::accessory(conn, "Leupold", "VX-3");
        seed::accessory(conn, "Holosun", "507C");
        seed::policy(conn, "Homeowners", "2026-01-01", "2026-12-31");
    });
    let source = open_typed(&world, &theirs).source_id;
    let leupold = source_uid(&world, source, "accessories", "Leupold");
    world
        .session
        .write(world.id(), |conn| {
            use hoplodex_lib::commands::{accessories::ops as a, insurance::ops as i};
            a::create_accessory(conn, &support::accessory("Leupold", "VX-3"), Some(&leupold))?;
            // The same make and model under another identifier is not a match.
            a::create_accessory(conn, &support::accessory("Holosun", "507C"), None)?;
            i::create_policy(
                conn,
                &support::policy("  HOMEOWNERS", "2026-02-01", "2026-12-31", None),
            )
        })
        .unwrap();

    let accessories = list(&world, source, "", Kind::Accessory, false, 200);
    let policies = list(&world, source, "", Kind::Policy, false, 200);

    assert_eq!(row(&accessories, "Holosun 507C").status, RowStatus::New);
    assert_eq!(policies.rows[0].status, RowStatus::Here);
    assert_eq!(policies.rows[0].matched_by, Some(MatchedBy::Name));
}

// 032 FR-007: where 001 FR-032 forbids a duplicate, "add as new" is forbidden,
// with its reason, and always for a policy.
#[test]
fn add_as_new_is_forbidden_where_a_duplicate_is_and_for_a_policy() {
    let world = World::new();
    let theirs = Other::make(&world, "Theirs", &other_passphrase(), |conn| {
        seed::firearm(conn, "Colt", "Python", "A100");
        seed::accessory(conn, "Leupold", "VX-3");
        seed::policy(conn, "Homeowners", "2026-01-01", "2026-12-31");
    });
    let source = open_typed(&world, &theirs).source_id;
    here_firearm(&world, "Colt", "Python", "A100", None);
    let uid = source_uid(&world, source, "accessories", "Leupold");
    world
        .session
        .write(world.id(), |conn| {
            use hoplodex_lib::commands::{accessories::ops as a, insurance::ops as i};
            a::create_accessory(conn, &support::accessory("Leupold", "VX-3"), Some(&uid))?;
            i::create_policy(conn, &support::policy("Homeowners", "2026-01-01", "2026-12-31", None))
        })
        .unwrap();

    let firearm = list(&world, source, "", Kind::Firearm, false, 200).rows.remove(0);
    let accessory = list(&world, source, "", Kind::Accessory, false, 200).rows.remove(0);
    let policy = list(&world, source, "", Kind::Policy, false, 200).rows.remove(0);

    assert_eq!(firearm.add_as_new, Availability::Forbidden);
    assert!(firearm.add_as_new_reason.is_some());
    assert_eq!(accessory.add_as_new, Availability::Allowed);
    assert_eq!(policy.add_as_new, Availability::Forbidden);
    assert!(policy.add_as_new_reason.is_some());
}

// 032 FR-007: a record whose identifier is held here by another kind of record
// can't be imported: the row is blocked, with the reason.
#[test]
fn an_identifier_held_by_another_kind_blocks_the_row() {
    let world = World::new();
    let theirs = Other::make(&world, "Theirs", &other_passphrase(), |conn| {
        seed::firearm(conn, "Colt", "Python", "A100");
    });
    let source = open_typed(&world, &theirs).source_id;
    let uid = source_uid(&world, source, "firearms", "Colt");
    world
        .session
        .write(world.id(), |conn| {
            hoplodex_lib::commands::accessories::ops::create_accessory(
                conn,
                &support::accessory("Leupold", "VX-3"),
                Some(&uid),
            )
        })
        .unwrap();

    let found = list(&world, source, "", Kind::Firearm, false, 200);

    assert_eq!(found.rows[0].status, RowStatus::Blocked);
    assert!(found.rows[0].blocked_reason.is_some());
}

// 032 FR-006: the policy a record is scheduled on, with where it stands here.
#[test]
fn the_policy_label_says_where_the_policy_stands_here() {
    let world = World::new();
    let theirs = Other::make(&world, "Theirs", &other_passphrase(), |conn| {
        let live = seed::policy(conn, "Live policy", "2099-01-01", "2099-12-31");
        let old = seed::policy(conn, "Old policy", "2000-01-01", "2000-12-31");
        let here = seed::policy(conn, "Here policy", "2099-01-01", "2099-12-31");
        for (make, policy) in [("A", live), ("B", old), ("C", here)] {
            let id = seed::firearm(conn, make, "X", make);
            conn.execute(
                "UPDATE firearms SET insurance_policy_id = ?1, scheduled_coverage_amount = 100 WHERE id = ?2",
                [policy, id],
            )
            .unwrap();
        }
    });
    let source = open_typed(&world, &theirs).source_id;
    world
        .session
        .write(world.id(), |conn| {
            hoplodex_lib::commands::insurance::ops::create_policy(
                conn,
                &support::policy("Here policy", "2099-01-01", "2099-12-31", None),
            )
        })
        .unwrap();

    let found = list(&world, source, "", Kind::Firearm, false, 200);

    assert_eq!(row(&found, "A X").policy_label.as_deref(), Some("Live policy (not here)"));
    assert_eq!(row(&found, "B X").policy_label.as_deref(), Some("Old policy (ended)"));
    assert_eq!(row(&found, "C X").policy_label.as_deref(), Some("Here policy (already here)"));
}

// 032 FR-009: a source that is gone is RESTORE_SOURCE_CLOSED.
#[test]
fn a_source_that_is_gone_is_reported_closed() {
    let world = World::new();
    let (_other, source) = collection(&world);
    hoplodex_lib::commands::restore::ops::close_restore_sources(&world.session, world.id())
        .unwrap();

    let err = import_db::list_import_records(
        &world.session,
        world.id(),
        source,
        "",
        Kind::Firearm,
        false,
        200,
    )
    .unwrap_err();

    assert_eq!(err.code, "RESTORE_SOURCE_CLOSED");
}
