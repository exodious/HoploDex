//! The Insurance page's search (024 US1, US2): a policy is found by its seven
//! text fields and by its own documents' names, on a real SQLCipher database.

use crate::support;

use hoplodex_lib::commands::accessories::ListAccessoriesInput;
use hoplodex_lib::commands::accessories::ops as accessory_ops;
use hoplodex_lib::commands::documents::ops as document_ops;
use hoplodex_lib::commands::firearms::ListFirearmsInput;
use hoplodex_lib::commands::firearms::ops as firearm_ops;
use hoplodex_lib::commands::insurance::ops as insurance_ops;
use hoplodex_lib::models::insurance_policy::InsurancePolicyInput;
use hoplodex_lib::models::record::{DocumentOwner, RecordRef};
use rusqlite::params;
use support::{TestDb, firearm, policy};

const PDF: &[u8] = b"%PDF-1.4\n%%EOF\n";

/// A policy whose text fields share nothing a search below looks for.
fn plain(name: &str) -> InsurancePolicyInput {
    InsurancePolicyInput {
        policy_number: format!("PN-{name}"),
        ..policy(name, "2031-02-03", "2032-04-05", None)
    }
}

fn add(db: &TestDb, input: InsurancePolicyInput) -> i64 {
    insurance_ops::create_policy(&db.conn, &input).unwrap().id
}

fn found(db: &TestDb, query: &str) -> Vec<String> {
    insurance_ops::list_policy_views(&db.conn, Some(query))
        .unwrap()
        .into_iter()
        .map(|view| view.policy.name)
        .collect()
}

fn attach(db: &TestDb, policy_id: i64, name: &str) -> i64 {
    document_ops::add_document(&db.conn, DocumentOwner::Policy(policy_id), PDF, name).unwrap().id
}

/// 024 US1-1, 024 FR-002, 024 SC-001: each of the seven text fields.
#[test]
fn each_text_field_finds_its_policy() {
    let db = TestDb::new();
    add(&db, plain("Other"));
    add(
        &db,
        InsurancePolicyInput {
            policy_number: "ZZ-771204".into(),
            insurance_company: "Heritage Fine Arts".into(),
            company_contact: Some("claims@heritage.example".into()),
            agent_name: Some("Pat Alvarez".into()),
            agent_contact: Some("555-0142".into()),
            notes: Some("Renewal quote requested.".into()),
            ..plain("Collector Schedule")
        },
    );
    for query in [
        "lector Sched", // name
        "7712",         // policy number
        "ge Fine",      // insurance company
        "claims@",      // company contact
        "Alvar",        // agent name
        "0142",         // agent contact
        "quote req",    // notes
    ] {
        assert_eq!(found(&db, query), ["Collector Schedule"], "{query}");
    }
    assert_eq!(found(&db, "no such text"), Vec::<String>::new());
}

/// 024 US1-2, 024 FR-003: case and accents, one and two characters, and
/// characters special to the index or to LIKE as ordinary text.
#[test]
fn matches_as_the_other_searches_do() {
    let db = TestDb::new();
    add(
        &db,
        InsurancePolicyInput {
            insurance_company: "Société Générale".into(),
            notes: Some(r#"50% "agreed" value_a\b*"#.into()),
            ..plain("Qx")
        },
    );
    add(&db, plain("Beta"));
    for query in
        ["societe", "SOCIÉTÉ", "  Générale  ", "qx", "X", "%", "_", "\\", "*", "\"agreed\""]
    {
        assert_eq!(found(&db, query), ["Qx"], "{query}");
    }
    assert_eq!(found(&db, "50% \"agreed\""), ["Qx"]);
    // Text split across two fields matches neither.
    assert!(found(&db, "Qx Soc").is_empty());
}

/// 024 FR-003, 024 FR-007: no query, or only spaces, lists every policy, and
/// matches come in the usual order, by name.
#[test]
fn a_blank_query_lists_every_policy_in_name_order() {
    let db = TestDb::new();
    add(&db, plain("Zulu"));
    add(&db, plain("Alpha"));
    for query in ["", "   "] {
        assert_eq!(found(&db, query), ["Alpha", "Zulu"], "{query:?}");
    }
    assert_eq!(insurance_ops::list_policy_views(&db.conn, None).unwrap().len(), 2);
    assert_eq!(found(&db, "Acme"), ["Alpha", "Zulu"]);
    assert_eq!(found(&db, "Ac"), ["Alpha", "Zulu"]);
}

/// 024 FR-002: the dates and the blanket limit are not searched.
#[test]
fn dates_and_the_blanket_limit_are_not_searched() {
    let db = TestDb::new();
    add(
        &db,
        InsurancePolicyInput {
            blanket_coverage_limit: Some(987_654),
            limit_per_record: Some(987_654),
            mounted_accessories_share_limit: Some(false),
            covers_unattached_accessories: Some(true),
            covers_every_storage_location: Some(true),
            ..plain("Blanket")
        },
    );
    for query in ["2031-02-03", "2032", "987654", "987,654"] {
        assert!(found(&db, query).is_empty(), "{query}");
    }
}

/// 024 US1-5, 024 US2-5, 024 FR-004: nothing of a record scheduled on a
/// policy, its own or its documents', finds the policy.
#[test]
fn a_scheduled_record_does_not_find_its_policy() {
    let db = TestDb::new();
    let policy_id = add(&db, plain("Rider"));
    let gun =
        firearm_ops::create_firearm(&db.conn, &firearm("Webley", "Mk VI", "W-1"), false, None)
            .unwrap();
    insurance_ops::assign_firearm_coverage(&db.conn, gun.id, Some(policy_id), Some(100)).unwrap();
    document_ops::add_document(&db.conn, RecordRef::Firearm(gun.id), PDF, "provenance.pdf")
        .unwrap();
    for query in ["Webley", "Mk VI", "provenance", "We"] {
        assert!(found(&db, query).is_empty(), "{query}");
    }
}

/// 024 US2-1 to US2-3, 024 FR-005, 024 FR-008, 024 SC-001, 024 SC-003: a
/// document's name, as it is added, renamed and deleted.
#[test]
fn a_documents_name_finds_its_policy_until_it_changes() {
    let db = TestDb::new();
    add(&db, plain("Other"));
    let policy_id = add(&db, plain("Rider"));
    assert!(found(&db, "appraisal").is_empty());

    let document = attach(&db, policy_id, "Appraisal lettér.pdf");
    attach(&db, policy_id, "Appraisal summary.pdf");
    // Listed once however many of its documents match; a short search too.
    for query in ["appraisal", "APPRAISAL", "letter", "al letter", "pp"] {
        assert_eq!(found(&db, query), ["Rider"], "{query}");
    }

    db.conn
        .execute(
            "UPDATE document_attachments SET original_filename = 'Valuation.pdf' WHERE id = ?1",
            params![document],
        )
        .unwrap();
    assert!(found(&db, "letter").is_empty());
    assert_eq!(found(&db, "valuation"), ["Rider"]);

    document_ops::delete_document(&db.conn, document, true).unwrap();
    assert!(found(&db, "valuation").is_empty());
    assert_eq!(found(&db, "summary"), ["Rider"]);
}

/// 024 US2-4, 024 FR-008, 024 SC-003: an edited policy is found by its new
/// text only, and a deleted one not at all.
#[test]
fn an_edited_or_deleted_policy_is_followed() {
    let db = TestDb::new();
    let id =
        add(&db, InsurancePolicyInput { notes: Some("original words".into()), ..plain("Old") });
    attach(&db, id, "declarations.pdf");

    let edited =
        InsurancePolicyInput { notes: Some("replacement text".into()), ..plain("Renamed") };
    insurance_ops::update_policy(&db.conn, id, &edited).unwrap();
    assert!(found(&db, "original").is_empty());
    assert_eq!(found(&db, "replacement"), ["Renamed"]);
    assert_eq!(found(&db, "declarations"), ["Renamed"]);

    insurance_ops::delete_policy(&db.conn, id, true, None).unwrap();
    for query in ["replacement", "Renamed", "declarations", "de"] {
        assert!(found(&db, query).is_empty(), "{query}");
    }
}

/// 024 US2-5, 024 FR-004, 019 FR-009: a policy's details and documents make
/// no firearm or accessory match their searches.
#[test]
fn a_policy_finds_nothing_in_the_other_searches() {
    let db = TestDb::new();
    let policy_id =
        add(&db, InsurancePolicyInput { notes: Some("umbrella".into()), ..plain("Rider") });
    attach(&db, policy_id, "endorsement.pdf");
    let gun =
        firearm_ops::create_firearm(&db.conn, &firearm("Webley", "Mk VI", "W-1"), false, None)
            .unwrap();
    insurance_ops::assign_firearm_coverage(&db.conn, gun.id, Some(policy_id), Some(100)).unwrap();
    for query in ["umbrella", "endorsement", "um"] {
        let firearms = firearm_ops::list_firearms(
            &db.conn,
            &ListFirearmsInput { query: Some(query.into()), ..Default::default() },
        )
        .unwrap();
        assert!(firearms.groups.iter().all(|g| g.firearms.is_empty()), "{query}");
        let accessories = accessory_ops::list_accessories(
            &db.conn,
            &ListAccessoriesInput { query: Some(query.into()), ..Default::default() },
        )
        .unwrap();
        assert!(accessories.groups.iter().all(|g| g.accessories.is_empty()), "{query}");
    }
}

/// 034 FR-014: the documents choice keeps the policies with, or without, a
/// document attached to them, with or without a search.
#[test]
fn the_documents_choice_keeps_the_policies_with_or_without_documents() {
    // 034 US6-1, US6-2
    use hoplodex_lib::commands::firearms::DocumentFilter;
    let db = TestDb::new();
    let ids: Vec<i64> = ["Alpha", "Bravo", "Charlie", "Delta"].map(|n| add(&db, plain(n))).to_vec();
    attach(&db, ids[0], "declarations.pdf");
    attach(&db, ids[0], "rider.pdf");
    attach(&db, ids[2], "declarations.pdf");
    let names = |query: Option<&str>, documents| -> Vec<String> {
        insurance_ops::list_policy_views_with(&db.conn, query, documents)
            .unwrap()
            .into_iter()
            .map(|view| view.policy.name)
            .collect()
    };

    assert_eq!(names(None, DocumentFilter::Any), ["Alpha", "Bravo", "Charlie", "Delta"]);
    assert_eq!(names(None, DocumentFilter::With), ["Alpha", "Charlie"], "listed once each");
    assert_eq!(names(None, DocumentFilter::Without), ["Bravo", "Delta"]);
    assert_eq!(names(Some("Charlie"), DocumentFilter::With), ["Charlie"]);
    assert!(names(Some("Bravo"), DocumentFilter::With).is_empty());
    assert_eq!(insurance_ops::list_policy_views(&db.conn, None).unwrap().len(), 4);
}

#[test]
fn a_deleted_last_policy_document_moves_the_policy_to_without_documents() {
    // 034 US6-6, FR-005
    use hoplodex_lib::commands::firearms::DocumentFilter;
    let db = TestDb::new();
    let id = add(&db, plain("Alpha"));
    let document = attach(&db, id, "declarations.pdf");
    let with = || insurance_ops::list_policy_views_with(&db.conn, None, DocumentFilter::With);
    assert_eq!(with().unwrap().len(), 1);

    document_ops::delete_document(&db.conn, document, true).unwrap();
    assert!(with().unwrap().is_empty());
}
