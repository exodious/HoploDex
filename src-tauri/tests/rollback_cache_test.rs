//! A rollback leaves the connection's copy of page 1 usable (#475). SQLCipher
//! 4.20.0 and earlier re-read a restored page 1 before decrypting it, so by
//! chance the connection then reported the database damaged until it closed
//! (sqlcipher/sqlcipher#635).

use crate::support::TestDb;

/// The bug shows about 1.5 times in 10,000 of these rollbacks, so one run on
/// an affected SQLCipher misses it about 1 time in 5 (the owner's choice of
/// run time over certainty; every later run is another try).
const ROLLBACKS: u32 = 10_000;

#[test]
fn the_schema_stays_readable_after_each_of_many_rollbacks() {
    let db = TestDb::new();
    db.conn.execute_batch("CREATE TABLE grows (x)").unwrap();
    let mut schema =
        db.conn.prepare("SELECT type, name, sql FROM sqlite_schema ORDER BY type, name").unwrap();

    for rollback in 1..=ROLLBACKS {
        // An insert that grows the file journals page 1.
        db.conn
            .execute_batch("BEGIN IMMEDIATE; INSERT INTO grows VALUES (zeroblob(16384)); ROLLBACK;")
            .unwrap();
        let read =
            schema.query_map([], |_| Ok(())).and_then(Iterator::collect::<Result<Vec<_>, _>>);
        if let Err(error) = read {
            panic!("the schema can't be read after rollback {rollback}: {error}");
        }
    }
}
