//! Restoring against the budgets of constitution Principle IV (031 SC-004,
//! research.md §8): at 10,000 firearms and 10,000 accessories in both the
//! database and its backup, with 1,000 of each deleted and 1,000 changed since,
//! the list of deleted records, a comparison and a restore of a record without
//! large attachments each stay within 1 s. Release only, as `performance_test`
//! is: `cargo test --release --features test-kdf --test integration
//! restore_budget_test:: -- --ignored --nocapture --test-threads=1`.

use crate::support;

use std::time::{Duration, Instant};

use hoplodex_lib::commands::restore::ops as restore;
use hoplodex_lib::models::restore::{Answers, Kind};
use rusqlite::{Connection, params};

use crate::restore_compare_test::{current, gone};
use crate::restore_sources_test::World;

const COUNT: usize = 10_000;
const GONE: usize = 1_000;
const BUDGET: Duration = Duration::from_secs(1);

fn seed(conn: &Connection) {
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
            firearm
                .execute(params![support::uid(), format!("Model {i}"), format!("P-{i}")])
                .unwrap();
            accessory.execute(params![support::uid(), format!("Acc {i}")]).unwrap();
        }
    }
    tx.commit().unwrap();
}

#[test]
#[ignore = "release only: see docs/development/testing.md"]
fn restoring_stays_within_the_budgets_at_10k_records() {
    let world = World::new();
    world
        .session
        .write(world.id(), |conn| {
            seed(conn);
            Ok(())
        })
        .unwrap();
    let backup = world.backup(1);
    // 1,000 of each deleted since, and 1,000 firearms changed.
    world
        .session
        .write(world.id(), |conn| {
            conn.execute("DELETE FROM firearms WHERE id <= ?1", [GONE as i64]).unwrap();
            conn.execute("DELETE FROM accessories WHERE id <= ?1", [GONE as i64]).unwrap();
            conn.execute(
                "UPDATE firearms SET notes = 'edited' WHERE id > ?1 AND id <= ?2",
                [GONE as i64, 2 * GONE as i64],
            )
            .unwrap();
            Ok(())
        })
        .unwrap();
    let source = world.open_typed(&backup).source_id;

    let started = Instant::now();
    let list = restore::list_restore_deleted(&world.session, world.id(), source).unwrap();
    let listed = started.elapsed();
    assert_eq!((list.firearms.len(), list.accessories.len()), (GONE, GONE));

    let changed: i64 = world
        .session
        .read(world.id(), |c| {
            Ok(c.query_row("SELECT min(id) FROM firearms WHERE notes = 'edited'", [], |r| r.get(0))
                .unwrap())
        })
        .unwrap();
    let started = Instant::now();
    let comparison = world.compare(source, &current(Kind::Firearm, changed));
    let compared = started.elapsed();
    assert_eq!(comparison.differences.len(), 1);

    let target = gone(Kind::Firearm, list.firearms[0].backup_id);
    let started = Instant::now();
    world.apply(source, &target, &[], &Answers::default(), false).unwrap();
    let applied = started.elapsed();

    println!("list {listed:?}, compare {compared:?}, restore {applied:?}");
    for (what, took) in [("the list", listed), ("a comparison", compared), ("a restore", applied)] {
        assert!(took < BUDGET, "{what} took {took:?}, over {BUDGET:?}");
    }
}
