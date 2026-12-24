//! The "What changed" list's own budget (042 SC-007): only the building is
//! timed, which no test outside the crate can reach. Release only: see
//! docs/development/testing.md.

use super::*;

// 042 SC-007: the "What changed" list of 1,000 changed records, among 10,000
// firearms and 10,000 accessories, is built within 1 s. Only the building:
// nothing is applied or sent.
#[test]
#[ignore = "release only: see docs/development/testing.md"]
fn the_summary_of_1000_changed_records_is_built_within_a_second_at_10k_records() {
    let dir = tempfile::TempDir::new().unwrap();
    let passphrase = Passphrase::from_input("a long enough test passphrase".to_owned());
    let machine = crate::services::machine_settings::MachineIdentity {
        id: "11111111111111111111111111111111".into(),
        display_name: "Desk A".into(),
    };
    let conn =
        db::create_database(&dir.path().join("Mine.hoplodex"), &passphrase, &machine).unwrap();
    conn.execute_batch(
        "BEGIN;
         WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 10000)
         INSERT INTO firearms (uid, make, model, serial_number, caliber, firearm_type_id,
             created_at, updated_at)
         SELECT lower(printf('%08x-0000-4000-8000-%012x', i, i)), 'Glock', 'M' || i, 'P' || i,
             '9mm', 1, datetime('now'), datetime('now') FROM n;
         WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 10000)
         INSERT INTO accessories (uid, accessory_kind_id, make, model, status, created_at,
             updated_at)
         SELECT lower(printf('%08x-0000-4000-9000-%012x', i, i)), 1, 'Leupold', 'A' || i,
             'active', datetime('now'), datetime('now') FROM n;
         COMMIT;",
    )
    .unwrap();
    let mut changes = Vec::new();
    for (kind, table) in [("firearm", "firearms"), ("accessory", "accessories")] {
        let mut stmt = conn.prepare(&format!("SELECT uid FROM {table} WHERE id <= 500")).unwrap();
        for uid in stmt.query_map([], |r| r.get::<_, String>(0)).unwrap().map(Result::unwrap) {
            changes.push(Change {
                key: uid.clone(),
                kind: kind.into(),
                uid: uid.clone(),
                field_group: "notes".into(),
                from: "other".into(),
                status: Status::Change,
                label: None,
                record: uid,
                mine: None,
                theirs: None,
                incoming: None,
            });
        }
    }
    let changes: Vec<&Change> = changes.iter().collect();
    let names = BTreeMap::from([("other".to_owned(), "Desk B".to_owned())]);

    let mut times = [(); 3].map(|()| {
        let started = std::time::Instant::now();
        let summary = summarize(&conn, &changes, &names, String::new());
        let took = started.elapsed();
        assert_eq!(summary.changed.len(), 1000);
        assert!(summary.changed.iter().all(|line| !line.label.is_empty()));
        took
    });
    println!("summary of 1,000 changed records: {times:?}");
    times.sort();
    assert!(times[1] <= std::time::Duration::from_secs(1), "over 1 s: {times:?}");
}
