//! A rollback leaves the connection's copy of page 1 usable (#475). SQLCipher
//! 4.20.0 and earlier re-read a restored page 1 before decrypting it, so by
//! chance the connection then reported the database damaged until it closed
//! (sqlcipher/sqlcipher#635).

use crate::support::TestDb;

/// The bug showed about once in 6,000 rollbacks, so this many miss it about
/// once in 3,400 runs.
const ROLLBACKS: u32 = 50_000;

#[test]
fn the_schema_stays_readable_after_each_of_many_rollbacks() {
    let db = TestDb::new();
    let mut schema =
        db.conn.prepare("SELECT type, name, sql FROM sqlite_schema ORDER BY type, name").unwrap();

    for rollback in 1..=ROLLBACKS {
        // A schema change always journals page 1.
        db.conn.execute_batch("BEGIN IMMEDIATE; CREATE TABLE rolled_back (x); ROLLBACK;").unwrap();
        let read =
            schema.query_map([], |_| Ok(())).and_then(Iterator::collect::<Result<Vec<_>, _>>);
        if let Err(error) = read {
            panic!("the schema can't be read after rollback {rollback}: {error}");
        }
    }
}
