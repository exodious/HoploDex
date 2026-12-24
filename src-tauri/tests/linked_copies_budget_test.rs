//! Linked copies on the desktop against 042 SC-007: two copies, each with
//! 10,000 firearms, 10,000 accessories, a 200 KB photo on every firearm and
//! 1,000 documents of 100 KB, exchanging 1,000 changed records and 10
//! conflicts. Each figure is the middle of three and at most 1 s; all are
//! printed before any is judged. The summary's own figure is in
//! `core/src/commands/linked_copies.rs`. Release only: see
//! docs/development/testing.md.

use std::fs;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use hoplodex_lib::commands::accessories::ops as accessories;
use hoplodex_lib::commands::firearms::ops as firearms;
use hoplodex_lib::commands::linked_copies::ops as linked;
use hoplodex_lib::commands::linked_copies::{Cycle, Why};
use hoplodex_lib::services::link::{self, Choice};
use rusqlite::params;

use crate::linked_copies_deferred_test::{Desk, converge, pair_with};
use crate::linked_copies_support::Folder;
use crate::support;

const RECORDS: usize = 10_000;
/// Records of each kind that the other copy changed.
const CHANGED: usize = 500;
const CONFLICTS: usize = 10;
const PHOTO_BYTES: usize = 200_000;
const DOCUMENT_BYTES: usize = 100_000;
const BUDGET: Duration = Duration::from_secs(1);

/// `head`, then bytes that differ for every `seed`, `len` in all.
fn made_up(head: &[u8], seed: u64, len: usize) -> Vec<u8> {
    let mut bytes = head.to_vec();
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    while bytes.len() < len {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        bytes.extend_from_slice(&x.to_le_bytes());
    }
    bytes.truncate(len);
    bytes
}

fn seed(desk: &Desk) {
    let thumbnail = vec![0x5A_u8; 4 * 1024];
    let png = support::sample_png_bytes();
    desk.session
        .write(desk.id(), |conn| {
            let tx = conn.unchecked_transaction().unwrap();
            {
                let mut firearm = tx
                    .prepare(
                        "INSERT INTO firearms (uid, make, model, serial_number, caliber,
                            firearm_type_id, created_at, updated_at)
                         VALUES (?1, 'Glock', ?2, ?3, '9mm', 1, datetime('now'), datetime('now'))",
                    )
                    .unwrap();
                let mut accessory = tx
                    .prepare(
                        "INSERT INTO accessories (uid, accessory_kind_id, make, model, status,
                            created_at, updated_at)
                         VALUES (?1, 1, 'Leupold', ?2, 'active', datetime('now'), datetime('now'))",
                    )
                    .unwrap();
                let mut photo = tx
                    .prepare(
                        "INSERT INTO photos (uid, firearm_id, original_bytes, original_filename,
                            mime_type, thumbnail_bytes, sort_order, created_at)
                         VALUES (?1, ?2, ?3, 'photo.png', 'image/png', ?4, 0, datetime('now'))",
                    )
                    .unwrap();
                let mut document = tx
                    .prepare(
                        "INSERT INTO document_attachments (uid, firearm_id, file_bytes,
                            original_filename, mime_type, created_at)
                         VALUES (?1, ?2, ?3, 'receipt.pdf', 'application/pdf', datetime('now'))",
                    )
                    .unwrap();
                for i in 0..RECORDS {
                    firearm
                        .execute(params![support::uid(), format!("M{i}"), format!("P-{i}")])
                        .unwrap();
                    let id = tx.last_insert_rowid();
                    let image = made_up(&png, i as u64, PHOTO_BYTES);
                    photo.execute(params![support::uid(), id, image, thumbnail]).unwrap();
                    if i % 10 == 0 {
                        let pdf = made_up(b"%PDF-1.7\n", (RECORDS + i) as u64, DOCUMENT_BYTES);
                        document.execute(params![support::uid(), id, pdf]).unwrap();
                    }
                    accessory.execute(params![support::uid(), format!("A{i}")]).unwrap();
                }
            }
            tx.commit().unwrap();
            Ok(())
        })
        .unwrap();
}

/// Two linked copies of the made-up collection, with nothing waiting.
fn collections(folder: &Folder) -> (Desk, Desk) {
    let started = Instant::now();
    let (a, b) = pair_with(folder, seed);
    println!("both collections built in {:?}", started.elapsed());
    for desk in [&a, &b] {
        assert_eq!(number(desk, "SELECT count(*) FROM firearms"), RECORDS as i64);
        assert_eq!(number(desk, "SELECT count(*) FROM accessories"), RECORDS as i64);
        assert_eq!(number(desk, "SELECT count(*) FROM photos"), RECORDS as i64);
        assert_eq!(number(desk, "SELECT count(*) FROM document_attachments"), 1000);
    }
    (a, b)
}

fn number(desk: &Desk, sql: &str) -> i64 {
    desk.session.read(desk.id(), |conn| Ok(conn.query_row(sql, [], |r| r.get(0)).unwrap())).unwrap()
}

/// Sets the notes of the records `first..=last` of `table`.
fn note(desk: &Desk, table: &str, first: usize, last: usize, text: &str) {
    desk.session
        .write(desk.id(), |conn| {
            let sql = format!("UPDATE {table} SET notes = ?1 WHERE id BETWEEN {first} AND {last}");
            assert_eq!(conn.execute(&sql, [text]).unwrap(), last + 1 - first);
            Ok(())
        })
        .unwrap();
}

fn noted(desk: &Desk, table: &str, text: &str) -> i64 {
    number(desk, &format!("SELECT count(*) FROM {table} WHERE notes = '{text}'"))
}

/// A changes 500 firearms and 500 accessories and sends them.
fn change_thousand(a: &Desk, text: &str) {
    note(a, "firearms", 1, CHANGED, text);
    note(a, "accessories", 1, CHANGED, text);
}

/// Both copies change the notes of the same 10 firearms.
fn conflict_ten(a: &Desk, b: &Desk, round: usize) {
    note(a, "firearms", CHANGED + 1, CHANGED + CONFLICTS, &format!("theirs {round}"));
    note(b, "firearms", CHANGED + 1, CHANGED + CONFLICTS, &format!("mine {round}"));
}

/// B takes A's side of every listed conflict.
fn take_theirs(b: &Desk) -> Duration {
    let rows = linked::list_conflicts(&b.session, b.id()).unwrap();
    assert_eq!(rows.len(), CONFLICTS);
    let choices = rows.into_iter().map(|row| (row.key, Choice::Theirs)).collect();
    let started = Instant::now();
    let outcome = linked::settle_conflicts(&b.session, &b.machine, b.id(), choices).unwrap();
    let took = started.elapsed();
    assert_eq!(outcome.result, Cycle::Applied);
    took
}

fn quiet(a: &Desk, b: &Desk) {
    converge(&[a, b]);
    assert_eq!((a.conflict_count(), b.conflict_count()), (0, 0));
}

fn middle(what: &str, mut times: Vec<Duration>) -> (String, Duration) {
    println!("{what}: {times:?}");
    times.sort();
    (what.to_owned(), times[times.len() / 2])
}

fn judge(figures: &[(String, Duration)]) {
    for (what, took) in figures {
        println!("figure: {what}: {took:?} (at most {BUDGET:?})");
    }
    let over: Vec<_> = figures.iter().filter(|(_, took)| *took > BUDGET).collect();
    assert!(over.is_empty(), "over {BUDGET:?}: {over:?}");
}

#[test]
#[ignore = "release only: see docs/development/testing.md"]
fn linked_copies_on_the_desktop_stay_within_the_budgets_at_full_size() {
    let folder = Folder::new();
    let (a, b) = collections(&folder);

    let (mut status, mut settle, mut listing) = (Vec::new(), Vec::new(), Vec::new());
    for round in 0..3 {
        change_thousand(&a, &format!("changed {round}"));
        conflict_ten(&a, &b, round);
        a.exchange(Why::Now);
        assert_eq!(b.exchange(Why::Now), Cycle::Conflicts);
        let started = Instant::now();
        let state = linked::get_link_state(&b.session, b.id()).unwrap();
        status.push(started.elapsed());
        assert_eq!(state.conflict_count, CONFLICTS);
        assert_eq!(state.other_changes.unwrap().changed.len(), 2 * CHANGED);
        take_theirs(&b);
        quiet(&a, &b);

        // The conflicts are the only changes waiting.
        let again = round + 3;
        conflict_ten(&a, &b, again);
        a.exchange(Why::Now);
        assert_eq!(b.exchange(Why::Now), Cycle::Conflicts);
        let state = linked::get_link_state(&b.session, b.id()).unwrap();
        assert!(state.other_changes.unwrap().changed.is_empty());
        settle.push(take_theirs(&b));
        assert_eq!(noted(&b, "firearms", &format!("theirs {again}")), CONFLICTS as i64);
        quiet(&a, &b);
    }

    let full = Folder::new();
    for n in 1..=1000 {
        fs::write(full.file(&format!("{}-{n}.hoplodex-changes", "a".repeat(32))), b"x").unwrap();
    }
    for _ in 0..3 {
        let started = Instant::now();
        let names = link::finished_names(full.path()).unwrap();
        listing.push(started.elapsed());
        assert_eq!(names.len(), 1000);
    }

    judge(&[
        middle("status read", status),
        middle("settle 10 conflicts", settle),
        middle("changes folder check", listing),
    ]);
}

/// The four requests a page makes, and how long each waited for its answer.
fn page_requests(desk: &Desk, id: hoplodex_lib::session::SessionId) -> [Duration; 4] {
    let session = &desk.session;
    let timed = |ask: &dyn Fn()| {
        let started = Instant::now();
        ask();
        started.elapsed()
    };
    [
        timed(&|| {
            let list = session
                .read(id, |conn| firearms::list_firearms(conn, &Default::default()))
                .unwrap();
            assert_eq!(list.groups.iter().map(|g| g.firearms.len()).sum::<usize>(), RECORDS);
        }),
        timed(&|| {
            let list = session
                .read(id, |conn| accessories::list_accessories(conn, &Default::default()))
                .unwrap();
            assert_eq!(list.groups.iter().map(|g| g.accessories.len()).sum::<usize>(), RECORDS);
        }),
        timed(&|| {
            session.read(id, |conn| firearms::get_firearm_detail(conn, 1)).unwrap();
        }),
        timed(&|| {
            linked::get_link_state(session, id).unwrap();
        }),
    ]
}

const REQUESTS: [&str; 4] = ["firearm list", "accessory list", "record", "linked state"];

// Nothing holds the exchange open: it runs on its own thread as the app's does,
// while the page's requests are made one after another.
#[test]
#[ignore = "release only: see docs/development/testing.md"]
fn a_page_waits_at_most_a_second_for_an_exchange_at_full_size() {
    let folder = Folder::new();
    let (a, b) = collections(&folder);
    let id = b.id();
    let alone = page_requests(&b, id);
    println!("with no exchange, {REQUESTS:?} took {alone:?}");

    let mut longest = Vec::new();
    for round in 0..3 {
        let text = format!("changed {round}");
        change_thousand(&a, &text);
        a.exchange(Why::Now);
        let (session, machine) = (Arc::clone(&b.session), Arc::clone(&b.machine));
        let exchange = thread::spawn(move || {
            let started = Instant::now();
            let outcome = linked::exchange(&session, &machine, Why::Now).unwrap();
            (outcome.result, started.elapsed())
        });
        let mut waits = [Duration::ZERO; 4];
        let mut asked = 0;
        while !exchange.is_finished() {
            for (worst, took) in waits.iter_mut().zip(page_requests(&b, id)) {
                *worst = (*worst).max(took);
            }
            asked += 1;
            // Leaves the database free for the exchange to take.
            thread::sleep(Duration::from_millis(10));
        }
        let (result, took) = exchange.join().unwrap();
        assert_eq!(result, Cycle::Applied);
        assert!(asked > 0, "nothing was asked while the exchange ran");
        assert_eq!(noted(&b, "firearms", &text), CHANGED as i64);
        assert_eq!(noted(&b, "accessories", &text), CHANGED as i64);
        println!("the exchange took {took:?}; {asked} rounds of requests; longest {waits:?}");
        longest.push(waits.into_iter().max().unwrap());
        quiet(&a, &b);
    }
    judge(&[middle("longest page wait", longest)]);
}
