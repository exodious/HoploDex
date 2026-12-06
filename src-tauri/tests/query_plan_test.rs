//! The duplicate checks use an index (008 research.md
//! §19). An import checks every row against the collection, and a query
//! that scans every firearm made 3,000 + 3,000 rows take 73 s; a rewrite
//! that stops the planner using the index brings that back without failing
//! any behavior test, so this one reads the plan.

use crate::support;

use hoplodex_lib::commands::firearms::ops;
use hoplodex_lib::commands::import_export::ops as import_ops;
use hoplodex_lib::commands::insurance::ops as insurance_ops;
use hoplodex_lib::commands::photos::ops as photo_ops;
use hoplodex_lib::commands::restore::ops as restore_ops;
use hoplodex_lib::services::import_matching::FIND_MATCH_SQL;
use hoplodex_lib::services::restore::apply::first_photo_sql;
use rusqlite::Connection;
use support::{TestDb, firearm};

/// The `detail` of each row of `EXPLAIN QUERY PLAN <sql>`.
fn plan(conn: &Connection, sql: &str) -> Vec<String> {
    let mut stmt = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
    // Every parameter bound (to a value the query can't match): the plan
    // doesn't depend on them, but SQLite wants each bound.
    let params = vec![rusqlite::types::Value::Text("x".into()); stmt.parameter_count()];
    stmt.query_map(rusqlite::params_from_iter(params), |row| row.get::<_, String>(3))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn assert_searches_index(conn: &Connection, name: &str, sql: &str, index: &str) {
    let steps = plan(conn, sql);
    assert!(
        steps.iter().any(|s| s.contains("SEARCH firearms USING INDEX") && s.contains(index)),
        "{name} should search `{index}`, the plan was {steps:?}"
    );
    assert!(
        !steps.iter().any(|s| s.contains("SCAN firearms")),
        "{name} scans every firearm: {steps:?}"
    );
}

#[test]
fn the_import_match_and_the_duplicate_checks_use_an_index() {
    let db = TestDb::new();
    for n in 0..20 {
        ops::create_firearm(&db.conn, &firearm("Glock", "19", &format!("S{n}")), false, None)
            .unwrap();
    }

    assert_searches_index(&db.conn, "find_match", FIND_MATCH_SQL, "idx_firearms_identity_key");
    assert_searches_index(
        &db.conn,
        "find_identity_clash",
        ops::IDENTITY_CLASH_SQL,
        "idx_firearms_identity_key",
    );
    assert_searches_index(
        &db.conn,
        "find_nickname_clash",
        ops::NICKNAME_CLASH_SQL,
        "idx_firearms_active_nickname",
    );
}

// ---- 009 US2: policy names (009 FR-006, FR-007, 009 research.md §2) ----

fn assert_searches_policy_name_index(conn: &Connection, name: &str, sql: &str) {
    let steps = plan(conn, sql);
    assert!(
        steps.iter().any(|s| s.contains("SEARCH insurance_policies USING INDEX")
            && s.contains("idx_insurance_policies_name")),
        "{name} should search `idx_insurance_policies_name`, the plan was {steps:?}"
    );
    assert!(
        !steps.iter().any(|s| s.contains("SCAN insurance_policies")),
        "{name} scans every policy: {steps:?}"
    );
}

#[test]
fn the_policy_name_check_and_import_lookups_use_the_name_index() {
    let db = TestDb::new();
    for n in 0..20 {
        insurance_ops::create_policy(
            &db.conn,
            &support::policy(&format!("Policy {n}"), "2020-01-01", "2099-01-01", None),
        )
        .unwrap();
    }

    assert_searches_policy_name_index(
        &db.conn,
        "the form's name check",
        insurance_ops::NAME_CLASH_SQL,
    );
    assert_searches_policy_name_index(&db.conn, "import's lookup", import_ops::POLICY_LOOKUP_SQL);
}

// ---- 024: the Insurance page's search (024 FR-010, 024 research.md §6) ----

/// A short search reads policy documents' names from the index alone, never
/// from rows whose file bytes come before the name.
#[test]
fn the_policy_search_reads_document_names_from_the_index_alone() {
    let db = TestDb::new();
    let plan = plan(&db.conn, insurance_ops::POLICY_MATCH_SQL);
    assert!(
        plan.iter().any(|step| step.contains("COVERING INDEX idx_document_attachments_policy")),
        "{plan:#?}"
    );
}

// ---- Photos: a list, a thumbnail and the sort order never read the original ----

/// A photo's name, sort order and thumbnail come after its original in the row,
/// so each read below must come from an index, never from the row: a record's 50
/// photos of 15 MiB took 1.4 s to list, and as long to add a photo to
/// (0011_photo_list_indexes.sql, 001 FR-007). The statements are the app's own.
#[test]
fn the_photo_reads_come_from_the_indexes_alone() {
    let db = TestDb::new();
    let covered = |name: &str, sql: &str, index: &str| {
        let plan = plan(&db.conn, sql);
        assert!(
            plan.iter().any(|s| s.contains("COVERING INDEX") && s.contains(index)),
            "{name} should read `{index}` alone, the plan was {plan:#?}"
        );
        assert!(
            !plan.iter().any(|s| s.contains("photos USING INTEGER PRIMARY KEY")),
            "{name} reads the row: {plan:#?}"
        );
    };
    for (table, column, index) in [
        ("firearms", "firearm_id", "idx_photos_firearm"),
        ("accessories", "accessory_id", "idx_photos_accessory"),
    ] {
        covered("the next sort order", &photo_ops::next_sort_order_sql(column), index);
        covered("the next-oldest photo", &photo_ops::next_oldest_sql(column), index);
        covered("the first photo", &first_photo_sql(table, column), index);
        // The strip's ids come from the owner's index alone, each photo from the summary's.
        let list = plan(&db.conn, &photo_ops::list_sql(column));
        assert!(
            list.iter().any(|s| s.contains("COVERING INDEX") && s.contains(index)),
            "the photo list should take its ids from `{index}` alone: {list:#?}"
        );
        assert!(
            list.iter().any(|s| s.contains("COVERING INDEX idx_photos_summary")),
            "the photo list should read each photo from `idx_photos_summary` alone: {list:#?}"
        );
    }
    covered("a photo by id", &photo_ops::summary_by_id_sql(), "idx_photos_summary");
    covered("the restore thumbnail", restore_ops::RESTORE_THUMBNAIL_SQL, "idx_photos_summary");
}

// ---- #324: the collection and Accessories pages' short searches ----

/// A short search reads each record's own documents' names from the index
/// alone, never from rows whose file bytes come before the name.
#[test]
fn the_short_searches_read_document_names_from_the_index_alone() {
    let db = TestDb::new();
    for (page, sql, index) in [
        (
            "collection",
            format!(
                "SELECT f.id FROM firearms f WHERE {}",
                hoplodex_lib::commands::firearms::ops::OWN_DOCUMENT_NAME_LIKE_SQL
            ),
            "idx_document_attachments_firearm",
        ),
        (
            "Accessories",
            format!(
                "SELECT a.id FROM accessories a WHERE {}",
                hoplodex_lib::commands::accessories::ops::OWN_DOCUMENT_NAME_LIKE_SQL
            ),
            "idx_document_attachments_accessory",
        ),
    ] {
        let plan = plan(&db.conn, &sql);
        assert!(
            plan.iter().any(|step| step.contains(&format!("COVERING INDEX {index}"))),
            "{page}: {plan:#?}"
        );
    }
}

// ---- A record's document list ----

/// The list reads each owner's documents from the index alone, never from rows
/// whose file bytes come before the name, type and date: 1,000 MiB of documents
/// took about 2 s to list before.
#[test]
fn the_document_list_reads_the_index_alone() {
    use hoplodex_lib::commands::documents::ops::list_documents_sql;
    use hoplodex_lib::models::record::DocumentOwner;
    let db = TestDb::new();
    for (owner, index) in [
        (DocumentOwner::Firearm(1), "idx_document_attachments_firearm"),
        (DocumentOwner::Accessory(1), "idx_document_attachments_accessory"),
        (DocumentOwner::Policy(1), "idx_document_attachments_policy"),
    ] {
        let plan = plan(&db.conn, &list_documents_sql(owner));
        assert!(
            plan.iter().any(|step| step.contains(&format!("COVERING INDEX {index}"))),
            "{plan:#?}"
        );
    }
}

// ---- 034: the documents filter ----

/// "Has documents" is one probe of the owner's index per record, never a scan
/// of `document_attachments` (034 research.md §1, §8). The statements are the
/// terms `list_firearms`, `list_accessories` and `list_insurance_policies` use.
#[test]
fn the_documents_filter_probes_each_owners_index() {
    let db = TestDb::new();
    for (sql, index) in [
        (
            format!(
                "SELECT f.id FROM firearms f WHERE {}",
                hoplodex_lib::commands::firearms::ops::HAS_DOCUMENTS_SQL
            ),
            "idx_document_attachments_firearm",
        ),
        (
            format!(
                "SELECT a.id FROM accessories a WHERE {}",
                hoplodex_lib::commands::accessories::ops::HAS_DOCUMENTS_SQL
            ),
            "idx_document_attachments_accessory",
        ),
        (
            insurance_ops::POLICY_IDS_WITH_DOCUMENTS_SQL.to_string(),
            "idx_document_attachments_policy",
        ),
    ] {
        let plan = plan(&db.conn, &sql);
        assert!(
            plan.iter().any(|s| s.contains(index)),
            "`{sql}` should use `{index}`, the plan was {plan:#?}"
        );
        assert!(
            !plan.iter().any(|s| s.contains("SCAN d") || s.contains("SCAN document_attachments")),
            "`{sql}` scans the documents table: {plan:#?}"
        );
    }
}
