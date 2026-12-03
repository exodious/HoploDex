//! Importing against the budgets of constitution Principle IV (032 SC-003;
//! 032 research.md §8): at 10,000 firearms and 10,000 accessories in both
//! databases, half of them in both, the list, a search and "hide records
//! already here" over every row each stay within 1 s once the source is open,
//! and so does one record's copy without large attachments. Release only, as
//! `restore_budget_test` is: `CARGO_PROFILE_RELEASE_PANIC=unwind cargo test --release --features
//! upgrade-test-steps --test integration import_db_budget_test:: -- --ignored --nocapture
//! --test-threads=1`.

use crate::import_db_apply_test::{apply, backup_id, choice};
use crate::import_db_sources_test::{Other, open_typed, other_passphrase};
use crate::restore_sources_test::World;
use crate::support;

use std::time::{Duration, Instant};

use hoplodex_lib::commands::import_database::ops as import_db;
use hoplodex_lib::models::import_database::{How, ImportAnswers};
use hoplodex_lib::models::restore::Kind;
use rusqlite::{Connection, params};

const COUNT: usize = 10_000;
const BUDGET: Duration = Duration::from_secs(1);

/// `COUNT` of each kind; the first half carry the identifiers in `shared`.
fn seed(conn: &Connection, side: &str, shared: &[(String, String)]) {
    let tx = conn.unchecked_transaction().unwrap();
    {
        let mut firearm = tx
            .prepare(
                "INSERT INTO firearms (uid, make, model, serial_number, no_serial_attested,
                    caliber, firearm_type_id, notes, status, created_at, updated_at)
                 VALUES (?1, 'Glock', ?2, ?3, 0, '9mm', 1, 'routine notes', 'active',
                    datetime('now'), datetime('now'))",
            )
            .unwrap();
        let mut accessory = tx
            .prepare(
                "INSERT INTO accessories (uid, accessory_kind_id, make, model, status,
                    created_at, updated_at)
                 VALUES (?1, 1, 'Leupold', ?2, 'active', datetime('now'), datetime('now'))",
            )
            .unwrap();
        for i in 0..COUNT {
            // The half in both is the same record; the rest differ in their marks.
            let in_both = i < COUNT / 2 && shared.get(i).is_some();
            let (f, a) = match shared.get(i) {
                Some((f, a)) if in_both => (f.clone(), a.clone()),
                _ => (support::uid(), support::uid()),
            };
            let marks = if i < COUNT / 2 { String::new() } else { format!("{side} ") };
            firearm.execute(params![f, format!("Model {i}"), format!("{marks}P-{i}")]).unwrap();
            accessory.execute(params![a, format!("{marks}Acc {i}")]).unwrap();
        }
    }
    tx.commit().unwrap();
}

#[test]
#[ignore = "release only: see docs/development/testing.md"]
fn importing_stays_within_the_budgets_at_10k_records() {
    let world = World::new();
    world
        .session
        .write(world.id(), |conn| {
            seed(conn, "here", &[]);
            Ok(())
        })
        .unwrap();
    let uids: Vec<(String, String)> = world
        .session
        .read(world.id(), |conn| {
            let f: Vec<String> = conn
                .prepare("SELECT uid FROM firearms ORDER BY id")
                .unwrap()
                .query_map([], |r| r.get(0))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap();
            let a: Vec<String> = conn
                .prepare("SELECT uid FROM accessories ORDER BY id")
                .unwrap()
                .query_map([], |r| r.get(0))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap();
            Ok(f.into_iter().zip(a).collect())
        })
        .unwrap();
    let other = Other::make(&world, "Big", &other_passphrase(), |conn| seed(conn, "other", &uids));
    let source = open_typed(&world, &other).source_id;
    let list = |query: &str, kind: Kind, hide: bool| {
        let started = Instant::now();
        let list = import_db::list_import_records(
            &world.session,
            world.id(),
            source,
            query,
            kind,
            hide,
            200,
        )
        .unwrap();
        (list, started.elapsed())
    };

    let (everything, listed) = list("", Kind::Firearm, false);
    let (_, searched) = list("model 77", Kind::Firearm, false);
    let (hidden, hid) = list("", Kind::Firearm, true);
    let (_, hid_accessories) = list("", Kind::Accessory, true);
    assert_eq!(everything.total, COUNT as u64);
    assert_eq!(hidden.total, (COUNT / 2) as u64);

    let one = backup_id(&world, source, Kind::Firearm, "Glock");
    let _ = one;
    let target: i64 = world.with_source(source, |c| {
        c.query_row("SELECT id FROM firearms WHERE model = ?1", ["Model 9999"], |r| r.get(0))
            .unwrap()
    });
    let started = Instant::now();
    apply(
        &world,
        source,
        &[choice(Kind::Firearm, target, How::New)],
        &ImportAnswers::default(),
        true,
    )
    .unwrap();
    let copied = started.elapsed();

    println!(
        "list {listed:?}, search {searched:?}, hide {hid:?}/{hid_accessories:?}, copy {copied:?}"
    );
    for (what, took) in [
        ("the list", listed),
        ("a search", searched),
        ("hiding the records already here", hid),
        ("hiding the accessories already here", hid_accessories),
        ("a copy", copied),
    ] {
        assert!(took < BUDGET, "{what} took {took:?}, over {BUDGET:?}");
    }
}
