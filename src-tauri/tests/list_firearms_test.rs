//! Integration tests for `list_firearms`'s search/group/`includeDisposed`
//! behavior (001 US2-1 to US2-5), run against a real
//! temporary SQLCipher database — no mocks, per the constitution.

use crate::support;

use hoplodex_lib::commands::accessories::ops as accessory_ops;
use hoplodex_lib::commands::firearms::{GroupBy, ListFirearmsInput, ops};
use hoplodex_lib::commands::mounts::ops as mount_ops;
use hoplodex_lib::models::firearm::{FirearmInput, FirearmStatus, Origin};
use hoplodex_lib::models::record::RecordRef;
use serde_json::{Value, json};
use support::TestDb;

fn firearm(make: &str, model: &str, caliber: &str, firearm_type_id: i64) -> FirearmInput {
    FirearmInput {
        storage_location_id: None,
        make: make.into(),
        model: model.into(),
        serial_number: Some(format!("{make}-{model}")),
        no_serial_attested: false,
        caliber: caliber.into(),
        firearm_type_id,
        notes: None,
        accessories: None,
        barrel_length_hundredths: None,
        overall_length_hundredths: None,
        weight_tenths_oz: None,
        capacity: None,
        finish: None,
        condition: None,
        status: FirearmStatus::Active,
        estimated_value: None,
        value_updated_on: None,
        verified_on: None,
        acquisition_type: None,
        acquisition_source: None,
        acquisition_date: None,
        acquisition_price: None,
        disposition_type: None,
        disposition_recipient: None,
        disposition_date: None,
        disposition_price: None,
        insurance_policy_id: None,
        nickname: None,
        scheduled_coverage_amount: None,
        origin: None,
        year_of_manufacture: None,
        country_of_manufacture: None,
        importer_name: None,
        original_make: None,
        original_model: None,
        original_serial_number: None,
        registration_class_id: None,
        registration_form: None,
        registration_approved: None,
        registered_to: None,
        cartridge: None,
        action_type_id: None,
        mounted_on: None,
    }
}

#[test]
fn scenario_1_list_and_tile_views_return_the_same_data() {
    let db = TestDb::new();
    ops::create_firearm(&db.conn, &firearm("Glock", "19", "9mm", 1), false, None).unwrap();
    ops::create_firearm(&db.conn, &firearm("Ruger", "10/22", ".22 LR", 2), false, None).unwrap();

    let list_view = ops::list_firearms(
        &db.conn,
        &ListFirearmsInput { view: Some("list".into()), ..Default::default() },
    )
    .unwrap();
    let tile_view = ops::list_firearms(
        &db.conn,
        &ListFirearmsInput { view: Some("tile".into()), ..Default::default() },
    )
    .unwrap();

    assert_eq!(list_view.groups, tile_view.groups, "view is informational only");
    assert_eq!(list_view.groups.iter().map(|g| g.firearms.len()).sum::<usize>(), 2);
}

#[test]
fn scenario_2_group_by_type_buckets_firearms_correctly() {
    let db = TestDb::new();
    ops::create_firearm(&db.conn, &firearm("Glock", "19", "9mm", 1), false, None).unwrap();
    ops::create_firearm(&db.conn, &firearm("Sig", "P320", "9mm", 1), false, None).unwrap();
    ops::create_firearm(&db.conn, &firearm("Ruger", "10/22", ".22 LR", 2), false, None).unwrap();

    let result = ops::list_firearms(
        &db.conn,
        &ListFirearmsInput { group_by: Some(GroupBy::Type), ..Default::default() },
    )
    .unwrap();

    let handgun_group = result.groups.iter().find(|g| g.key == "Handgun").unwrap();
    assert_eq!(handgun_group.firearms.len(), 2);
    let rifle_group = result.groups.iter().find(|g| g.key == "Rifle").unwrap();
    assert_eq!(rifle_group.firearms.len(), 1);
}

#[test]
fn scenario_3_search_matches_free_form_notes_only() {
    let db = TestDb::new();
    let mut noted = firearm("Glock", "19", "9mm", 1);
    noted.notes = Some("cracked handle".into());
    ops::create_firearm(&db.conn, &noted, false, None).unwrap();
    ops::create_firearm(&db.conn, &firearm("Ruger", "10/22", ".22 LR", 2), false, None).unwrap();

    let result = ops::list_firearms(
        &db.conn,
        &ListFirearmsInput { query: Some("cracked handle".into()), ..Default::default() },
    )
    .unwrap();

    let all: Vec<_> = result.groups.iter().flat_map(|g| &g.firearms).collect();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].make, "Glock");
}

#[test]
fn scenario_4_search_a_shared_caliber_returns_all_matches() {
    let db = TestDb::new();
    ops::create_firearm(&db.conn, &firearm("Glock", "19", "9mm", 1), false, None).unwrap();
    ops::create_firearm(&db.conn, &firearm("Sig", "P320", "9mm", 1), false, None).unwrap();
    ops::create_firearm(&db.conn, &firearm("Ruger", "10/22", ".22 LR", 2), false, None).unwrap();

    let result = ops::list_firearms(
        &db.conn,
        &ListFirearmsInput { query: Some("9mm".into()), ..Default::default() },
    )
    .unwrap();

    let all: Vec<_> = result.groups.iter().flat_map(|g| &g.firearms).collect();
    assert_eq!(all.len(), 2);
}

#[test]
fn scenario_5_clearing_search_and_group_shows_the_full_collection() {
    let db = TestDb::new();
    ops::create_firearm(&db.conn, &firearm("Glock", "19", "9mm", 1), false, None).unwrap();
    ops::create_firearm(&db.conn, &firearm("Ruger", "10/22", ".22 LR", 2), false, None).unwrap();

    let result = ops::list_firearms(&db.conn, &ListFirearmsInput::default()).unwrap();

    let all: Vec<_> = result.groups.iter().flat_map(|g| &g.firearms).collect();
    assert_eq!(all.len(), 2);
}

#[test]
fn disposed_firearms_are_excluded_by_default_but_included_on_request() {
    let db = TestDb::new();
    let created =
        ops::create_firearm(&db.conn, &firearm("Glock", "19", "9mm", 1), false, None).unwrap();
    ops::dispose_firearm(
        &db.conn,
        created.id,
        &hoplodex_lib::commands::firearms::DisposeInput {
            disposition_type: hoplodex_lib::models::firearm::DispositionType::Sold,
            recipient: "Jane".into(),
            date: "2025-01-01".into(),
            price: 100,
            with_mounted: Vec::new(),
        },
    )
    .unwrap();
    ops::create_firearm(&db.conn, &firearm("Ruger", "10/22", ".22 LR", 2), false, None).unwrap();

    let default_result = ops::list_firearms(&db.conn, &ListFirearmsInput::default()).unwrap();
    let default_all: Vec<_> = default_result.groups.iter().flat_map(|g| &g.firearms).collect();
    assert_eq!(default_all.len(), 1, "disposed firearms excluded by default (001 FR-025)");

    let with_disposed = ops::list_firearms(
        &db.conn,
        &ListFirearmsInput { include_disposed: true, ..Default::default() },
    )
    .unwrap();
    let all_with_disposed: Vec<_> = with_disposed.groups.iter().flat_map(|g| &g.firearms).collect();
    assert_eq!(all_with_disposed.len(), 2);
}

/// Two firearms can share make and model, which is how the UI names a
/// firearm — browse rows carry the serial number so the UI can tell them
/// apart, plus the coverage assignment so the insurance view can list each
/// policy's firearms.
#[test]
fn summaries_carry_serial_number_and_coverage_assignment() {
    let db = TestDb::new();
    let policy = hoplodex_lib::commands::insurance::ops::create_policy(
        &db.conn,
        &hoplodex_lib::models::insurance_policy::InsurancePolicyInput {
            name: "Rider".into(),
            policy_number: "R-1".into(),
            insurance_company: "Acme".into(),
            company_contact: None,
            agent_name: None,
            agent_contact: None,
            notes: None,
            blanket_coverage_limit: None,
            limit_per_record: None,
            mounted_accessories_share_limit: None,
            covers_unattached_accessories: None,
            covers_every_storage_location: None,
            storage_location_ids: Vec::new(),
            effective_start_date: "2020-01-01".into(),
            effective_end_date: "2099-01-01".into(),
        },
    )
    .unwrap();

    let mut covered = firearm("Glock", "19", "9mm", 1);
    covered.serial_number = Some("AAA111".into());
    covered.insurance_policy_id = Some(policy.id);
    covered.scheduled_coverage_amount = Some(60_000);
    ops::create_firearm(&db.conn, &covered, false, None).unwrap();

    let mut twin = firearm("Glock", "19", "9mm", 1);
    twin.serial_number = None;
    twin.no_serial_attested = true;
    ops::create_firearm(&db.conn, &twin, false, None).unwrap();

    let result = ops::list_firearms(&db.conn, &ListFirearmsInput::default()).unwrap();
    let summaries = &result.groups[0].firearms;
    let with_serial = summaries.iter().find(|f| f.serial_number.is_some()).unwrap();
    assert_eq!(with_serial.serial_number.as_deref(), Some("AAA111"));
    assert_eq!(with_serial.insurance_policy_id, Some(policy.id));
    assert_eq!(with_serial.scheduled_coverage_amount, Some(60_000));

    let without_serial = summaries.iter().find(|f| f.serial_number.is_none()).unwrap();
    assert_eq!(without_serial.insurance_policy_id, None);
    assert_eq!(without_serial.scheduled_coverage_amount, None);
}

// 002 US4-1: grouping by origin, in a fixed
// order (Domestic, Imported, Re-imported, Unspecified) rather than
// alphabetically, with only the origins actually present in the result.
// 004 research.md §11 renamed "Not specified"
// to "Unspecified".

#[test]
fn group_by_origin_returns_groups_in_a_fixed_order_with_only_present_origins() {
    let db = TestDb::new();
    ops::create_firearm(
        &db.conn,
        &FirearmInput { origin: Some(Origin::Reimported), ..firearm("Inland", "M1", "9mm", 2) },
        false,
        None,
    )
    .unwrap();
    ops::create_firearm(
        &db.conn,
        &FirearmInput { origin: Some(Origin::Imported), ..firearm("FN", "1922", "9mm", 1) },
        false,
        None,
    )
    .unwrap();
    ops::create_firearm(&db.conn, &firearm("Ruger", "10/22", ".22 LR", 2), false, None).unwrap();
    ops::create_firearm(
        &db.conn,
        &FirearmInput { origin: Some(Origin::Domestic), ..firearm("Colt", "1911", ".45", 1) },
        false,
        None,
    )
    .unwrap();

    let result = ops::list_firearms(
        &db.conn,
        &ListFirearmsInput { group_by: Some(GroupBy::Origin), ..Default::default() },
    )
    .unwrap();

    let keys: Vec<_> = result.groups.iter().map(|g| g.key.as_str()).collect();
    assert_eq!(keys, vec!["Domestic", "Imported", "Re-imported", "Unspecified"]);
}

#[test]
fn group_by_origin_omits_origins_with_no_firearms() {
    let db = TestDb::new();
    ops::create_firearm(
        &db.conn,
        &FirearmInput { origin: Some(Origin::Domestic), ..firearm("Colt", "1911", ".45", 1) },
        false,
        None,
    )
    .unwrap();
    ops::create_firearm(&db.conn, &firearm("Ruger", "10/22", ".22 LR", 2), false, None).unwrap();

    let result = ops::list_firearms(
        &db.conn,
        &ListFirearmsInput { group_by: Some(GroupBy::Origin), ..Default::default() },
    )
    .unwrap();

    let keys: Vec<_> = result.groups.iter().map(|g| g.key.as_str()).collect();
    assert_eq!(keys, vec!["Domestic", "Unspecified"]);
}

// 004 US1-6, FR-008 and FR-027: the cartridge
// on each summary, and grouping by it.

fn chambered(make: &str, model: &str, cartridge: Option<&str>, caliber: &str) -> FirearmInput {
    FirearmInput { cartridge: cartridge.map(str::to_owned), ..firearm(make, model, caliber, 1) }
}

fn group_keys(conn: &rusqlite::Connection, group_by: GroupBy) -> Vec<(String, Vec<String>)> {
    ops::list_firearms(conn, &ListFirearmsInput { group_by: Some(group_by), ..Default::default() })
        .unwrap()
        .groups
        .into_iter()
        .map(|group| {
            let mut models: Vec<String> = group.firearms.into_iter().map(|f| f.model).collect();
            models.sort();
            (group.key, models)
        })
        .collect()
}

#[test]
fn summaries_carry_the_cartridge() {
    let db = TestDb::new();
    ops::create_firearm(
        &db.conn,
        &chambered("Glock", "17", Some("9x19mm Parabellum"), "9mm"),
        false,
        None,
    )
    .unwrap();
    ops::create_firearm(&db.conn, &chambered("Thompson", "Hawken", None, ".50"), false, None)
        .unwrap();

    let result = ops::list_firearms(&db.conn, &ListFirearmsInput::default()).unwrap();
    let all: Vec<_> = result.groups.iter().flat_map(|g| &g.firearms).collect();
    let glock = all.iter().find(|f| f.make == "Glock").unwrap();
    assert_eq!(glock.cartridge.as_deref(), Some("9x19mm Parabellum"));
    let hawken = all.iter().find(|f| f.make == "Thompson").unwrap();
    assert_eq!(hawken.cartridge, None);
}

// 004 US1-6
#[test]
fn group_by_cartridge_keys_by_the_stored_text_with_unspecified_last() {
    let db = TestDb::new();
    for (model, cartridge, caliber) in [
        ("A", Some("9x19mm Parabellum"), "9mm"),
        ("B", Some("9X19mm Parabellum"), "9mm"),
        ("C", Some(".45 ACP"), ".45"),
        ("D", None, ".50"),
        ("E", Some("9x19mm Parabellum"), "9mm"),
        ("F", Some("Zulu Wildcat"), ".30"),
        ("G", None, "12 gauge"),
    ] {
        ops::create_firearm(&db.conn, &chambered("Maker", model, cartridge, caliber), false, None)
            .unwrap();
    }

    let groups = group_keys(&db.conn, GroupBy::Cartridge);
    let keys: Vec<&str> = groups.iter().map(|(key, _)| key.as_str()).collect();
    // Spelling variants already on record stay separate groups (004 spec.md
    // Edge Cases); the rest are alphabetical, and firearms with none come last.
    assert_eq!(
        keys,
        vec![".45 ACP", "9X19mm Parabellum", "9x19mm Parabellum", "Zulu Wildcat", "Unspecified"]
    );
    let parabellum = groups.iter().find(|(key, _)| key == "9x19mm Parabellum").unwrap();
    assert_eq!(parabellum.1, vec!["A", "E"]);
    assert_eq!(groups.last().unwrap().1, vec!["D", "G"]);
}

#[test]
fn group_by_caliber_gathers_every_cartridge_of_the_bore_class() {
    // 004 US1-6: 9x19mm Parabellum, 9x18mm Makarov and a cartridge recorded as
    // just "9mm" all fall in the "9mm" group.
    let db = TestDb::new();
    ops::create_firearm(
        &db.conn,
        &chambered("Glock", "17", Some("9x19mm Parabellum"), "9mm"),
        false,
        None,
    )
    .unwrap();
    ops::create_firearm(
        &db.conn,
        &chambered("Makarov", "PM", Some("9x18mm Makarov"), "9mm"),
        false,
        None,
    )
    .unwrap();
    ops::create_firearm(&db.conn, &chambered("Hi-Point", "C9", Some("9mm"), "9mm"), false, None)
        .unwrap();
    ops::create_firearm(&db.conn, &chambered("Colt", "1911", Some(".45 ACP"), ".45"), false, None)
        .unwrap();

    let groups = group_keys(&db.conn, GroupBy::Caliber);
    assert_eq!(
        groups,
        vec![
            (".45".to_string(), vec!["1911".to_string()]),
            ("9mm".to_string(), vec!["17".to_string(), "C9".to_string(), "PM".to_string()]),
        ]
    );

    let by_cartridge = group_keys(&db.conn, GroupBy::Cartridge);
    let keys: Vec<&str> = by_cartridge.iter().map(|(key, _)| key.as_str()).collect();
    assert_eq!(keys, vec![".45 ACP", "9mm", "9x18mm Makarov", "9x19mm Parabellum"]);
}

#[test]
fn group_by_cartridge_deserializes_from_its_wire_name() {
    let input: ListFirearmsInput =
        serde_json::from_value(serde_json::json!({ "groupBy": "cartridge" })).unwrap();
    assert_eq!(input.group_by, Some(GroupBy::Cartridge));
}

// 004 US3-4: the action's name on each
// summary, and grouping by it in the action list's order.

fn acting(model: &str, firearm_type_id: i64, action_type_id: Option<i64>) -> FirearmInput {
    FirearmInput { action_type_id, ..firearm("Maker", model, "9mm", firearm_type_id) }
}

#[test]
fn summaries_carry_the_action_name_or_none() {
    let db = TestDb::new();
    ops::create_firearm(&db.conn, &acting("Bolty", 2, Some(3)), false, None).unwrap();
    ops::create_firearm(&db.conn, &acting("Plain", 2, None), false, None).unwrap();

    let result = ops::list_firearms(&db.conn, &ListFirearmsInput::default()).unwrap();
    let all: Vec<_> = result.groups.iter().flat_map(|g| &g.firearms).collect();
    let bolty = all.iter().find(|f| f.model == "Bolty").unwrap();
    assert_eq!(bolty.action_type_name.as_deref(), Some("Bolt action"));
    let plain = all.iter().find(|f| f.model == "Plain").unwrap();
    assert_eq!(plain.action_type_name, None);

    let json = serde_json::to_value(bolty).unwrap();
    assert_eq!(json["actionTypeName"], "Bolt action");
}

#[test]
fn group_by_action_type_follows_the_action_list_with_unspecified_last() {
    let db = TestDb::new();
    // Created out of list order, so alphabetical order would differ:
    // Revolver (2), Semi-automatic (1), Bolt action (3), Break action (6).
    for (model, type_id, action) in [
        ("A", 1, Some(2)),
        ("B", 1, Some(1)),
        ("C", 2, Some(3)),
        ("D", 3, Some(6)),
        ("E", 1, None),
        ("F", 1, Some(1)),
        ("G", 4, None),
    ] {
        ops::create_firearm(&db.conn, &acting(model, type_id, action), false, None).unwrap();
    }

    let groups = group_keys(&db.conn, GroupBy::ActionType);
    let keys: Vec<&str> = groups.iter().map(|(key, _)| key.as_str()).collect();
    assert_eq!(
        keys,
        vec!["Semi-automatic", "Revolver", "Bolt action", "Break action", "Unspecified"]
    );
    assert_eq!(groups[0].1, vec!["B", "F"]);
    assert_eq!(groups.last().unwrap().1, vec!["E", "G"]);
}

#[test]
fn group_by_action_type_deserializes_from_its_wire_name() {
    let input: ListFirearmsInput =
        serde_json::from_value(serde_json::json!({ "groupBy": "action_type" })).unwrap();
    assert_eq!(input.group_by, Some(GroupBy::ActionType));
}

// 005 US1-4: a Suppressor groups under its own
// type and shows its own drawing.

#[test]
fn a_suppressor_groups_under_suppressor_with_its_own_drawing() {
    let db = TestDb::new();
    ops::create_firearm(&db.conn, &firearm("SilencerCo", "Omega 300", ".30", 5), false, None)
        .unwrap();
    ops::create_firearm(&db.conn, &firearm("Ruger", "10/22", ".22 LR", 2), false, None).unwrap();

    let result = ops::list_firearms(
        &db.conn,
        &ListFirearmsInput { group_by: Some(GroupBy::Type), ..Default::default() },
    )
    .unwrap();

    let group = result.groups.iter().find(|g| g.key == "Suppressor").unwrap();
    assert_eq!(group.firearms.len(), 1);
    let summary = &group.firearms[0];
    assert_eq!(summary.generic_thumbnail_key, "suppressor");
    assert_eq!(summary.action_type_name, None);
}

// 005 US2-9
/// 005 US2-9, US2-10, FR-016.
#[test]
fn grouping_by_registration_follows_the_list_and_the_alphabet_with_unspecified_last() {
    let db = TestDb::new();
    let add = |serial: &str, class: Option<i64>, to: Option<&str>| {
        ops::create_firearm(
            &db.conn,
            &FirearmInput {
                serial_number: Some(serial.into()),
                registration_class_id: class,
                registered_to: to.map(str::to_owned),
                ..firearm("Make", &format!("M{serial}"), "9mm", 1)
            },
            false,
            None,
        )
        .unwrap();
    };
    add("1", Some(5), Some("Zed Trust"));
    add("2", None, None);
    add("3", Some(1), Some("Adams LLC"));
    add("4", Some(1), None);
    add("5", Some(2), Some("Zed Trust"));
    add("6", None, None);

    let grouped = |by| {
        ops::list_firearms(
            &db.conn,
            &ListFirearmsInput { group_by: Some(by), ..Default::default() },
        )
        .unwrap()
        .groups
    };
    let as_groups = grouped(GroupBy::RegisteredAs);
    let keys: Vec<(&str, usize)> =
        as_groups.iter().map(|g| (g.key.as_str(), g.firearms.len())).collect();
    assert_eq!(
        keys,
        [("Suppressor", 2), ("Short-barreled rifle", 1), ("Machine gun", 1), ("Unspecified", 2)]
    );
    assert_eq!(as_groups[0].firearms[0].registered_as.as_deref(), Some("Suppressor"));
    assert_eq!(as_groups[3].firearms[0].registered_as, None);

    let to_groups = grouped(GroupBy::RegisteredTo);
    let keys: Vec<(&str, usize)> =
        to_groups.iter().map(|g| (g.key.as_str(), g.firearms.len())).collect();
    // Unspecified holds every firearm with no "Registered to", classified or not.
    assert_eq!(keys, [("Adams LLC", 1), ("Zed Trust", 2), ("Unspecified", 3)]);
    let json = serde_json::to_value(&as_groups[0].firearms[0]).unwrap();
    assert_eq!(json["registeredAs"], "Suppressor");
}

#[test]
fn group_by_action_puts_automatic_after_break_action_and_before_falling_block() {
    // 005 US3: id 13 sorts seventh in the action list.
    let db = TestDb::new();
    for (model, action) in [("A", 7), ("B", 13), ("C", 6)] {
        ops::create_firearm(&db.conn, &acting(model, 2, Some(action)), false, None).unwrap();
    }
    let groups = group_keys(&db.conn, GroupBy::ActionType);
    let keys: Vec<&str> = groups.iter().map(|(key, _)| key.as_str()).collect();
    assert_eq!(keys, vec!["Break action", "Automatic or select-fire", "Falling block"]);
}

// --- Mounts (006 US2-11, FR-016a) ---------------------------------------------------------

const RIFLE: i64 = 2;
const SUPPRESSOR: i64 = 5;
const OPTIC: i64 = 1;
const LIGHT: i64 = 2;
const UPPER: i64 = 5;

fn add_firearm(db: &TestDb, input: &FirearmInput) -> RecordRef {
    RecordRef::Firearm(ops::create_firearm(&db.conn, input, false, None).unwrap().id)
}

fn add_accessory(db: &TestDb, kind: i64, make: &str, model: &str) -> RecordRef {
    let input = serde_json::from_value(
        json!({ "accessoryKindId": kind, "status": "active", "make": make, "model": model }),
    )
    .unwrap();
    RecordRef::Accessory(accessory_ops::create_accessory(&db.conn, &input, None).unwrap().id)
}

fn mount(db: &TestDb, item: RecordRef, host: RecordRef) {
    let input = serde_json::from_value(json!({ "item": item, "host": host })).unwrap();
    mount_ops::mount_record(&db.conn, &input).unwrap();
}

/// Every firearm `list_firearms` returns, as the frontend receives it, in
/// group and list order.
fn listed(db: &TestDb, input: &ListFirearmsInput) -> Vec<Value> {
    let output = ops::list_firearms(&db.conn, input).unwrap();
    serde_json::to_value(output).unwrap()["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|group| group["firearms"].as_array().unwrap().clone())
        .collect()
}

fn summary(all: &[Value], id: RecordRef) -> &Value {
    all.iter().find(|s| s["id"].as_i64() == Some(id.id())).unwrap()
}

fn named(
    make: &str,
    model: &str,
    serial: &str,
    type_id: i64,
    nickname: Option<&str>,
) -> FirearmInput {
    FirearmInput {
        serial_number: Some(serial.into()),
        nickname: nickname.map(Into::into),
        ..firearm(make, model, "9mm", type_id)
    }
}

#[test]
fn a_mounted_firearm_names_its_host_and_a_carrying_firearm_counts_what_is_below_it() {
    let db = TestDb::new();
    let deer = add_firearm(&db, &named("Ruger", "Precision", "R-1", RIFLE, Some("Deer rifle")));
    let can = add_firearm(&db, &named("SilencerCo", "Omega", "S-1", SUPPRESSOR, None));
    let optic = add_accessory(&db, OPTIC, "Leupold", "VX-5HD");
    let light = add_accessory(&db, LIGHT, "SureFire", "M300");
    let bare = add_firearm(&db, &named("Glock", "19", "G-1", 1, None));
    mount(&db, can, deer);
    mount(&db, optic, deer);
    mount(&db, light, deer);

    let all = listed(&db, &ListFirearmsInput::default());

    let suppressor = summary(&all, can);
    assert_eq!(suppressor["mountedOn"]["record"], json!({ "kind": "firearm", "id": deer.id() }));
    assert_eq!(suppressor["mountedOn"]["make"], "Ruger");
    assert_eq!(suppressor["mountedOn"]["model"], "Precision");
    assert_eq!(
        suppressor["mountedOn"]["nickname"], "Deer rifle",
        "named as firearms are (006 FR-016a; 001 FR-031)"
    );
    assert_eq!(suppressor["mountedCounts"], json!({ "firearms": 0, "accessories": 0 }));
    let rifle = summary(&all, deer);
    assert_eq!(rifle["mountedOn"], Value::Null);
    assert_eq!(
        rifle["mountedCounts"],
        json!({ "firearms": 1, "accessories": 2 }),
        "the suppressor, and the optic and the light (issue #56: by kind)"
    );
    let glock = summary(&all, bare);
    assert_eq!(glock["mountedOn"], Value::Null);
    assert_eq!(glock["mountedCounts"], json!({ "firearms": 0, "accessories": 0 }));
}

#[test]
fn the_count_includes_everything_below_at_any_depth() {
    let db = TestDb::new();
    let receiver = add_firearm(&db, &named("LaRue", "PredatAR", "L-1", RIFLE, None));
    let upper = add_accessory(&db, UPPER, "BCM", "RECCE-16");
    let scope = add_accessory(&db, OPTIC, "Vortex", "Razor");
    let red_dot = add_accessory(&db, OPTIC, "Aimpoint", "T-2");
    let light = add_accessory(&db, LIGHT, "SureFire", "M300");
    mount(&db, upper, receiver);
    mount(&db, scope, upper);
    mount(&db, red_dot, scope);
    mount(&db, light, upper);

    let all = listed(&db, &ListFirearmsInput::default());

    assert_eq!(
        summary(&all, receiver)["mountedCounts"],
        json!({ "firearms": 0, "accessories": 4 })
    );
    assert_eq!(summary(&all, receiver)["mountedOn"], Value::Null);
}

#[test]
fn a_firearm_mounted_on_an_accessory_names_the_accessory() {
    let db = TestDb::new();
    let case = add_accessory(&db, 11, "Pelican", "1750");
    let rifle = add_firearm(&db, &named("Ruger", "Precision", "R-1", RIFLE, None));
    mount(&db, rifle, case);

    let all = listed(&db, &ListFirearmsInput::default());

    let label = &summary(&all, rifle)["mountedOn"];
    assert_eq!(label["record"], json!({ "kind": "accessory", "id": case.id() }));
    assert_eq!(label["make"], "Pelican");
    assert_eq!(label["typeName"], "Case");
}

#[test]
fn a_disposed_host_leaves_nothing_to_name() {
    let db = TestDb::new();
    let rifle = add_firearm(&db, &named("Ruger", "Precision", "R-1", RIFLE, None));
    let can = add_firearm(&db, &named("SilencerCo", "Omega", "S-1", SUPPRESSOR, None));
    mount(&db, can, rifle);
    ops::dispose_firearm(
        &db.conn,
        rifle.id(),
        &serde_json::from_value(
            json!({ "dispositionType": "sold", "recipient": "Jane", "date": "2025-06-15", "price": 1 }),
        )
        .unwrap(),
    )
    .unwrap();

    let all = listed(&db, &ListFirearmsInput::default());

    assert_eq!(summary(&all, can)["mountedOn"], Value::Null);
}

#[test]
fn mounting_changes_neither_the_groups_nor_what_a_search_finds() {
    let db = TestDb::new();
    let mut noted = named("Ruger", "Precision", "R-1", RIFLE, None);
    noted.notes = Some("cracked stock".into());
    let rifle = add_firearm(&db, &noted);
    let can = add_firearm(&db, &named("SilencerCo", "Omega", "S-1", SUPPRESSOR, None));
    let pistol = add_firearm(&db, &named("Glock", "19", "G-1", 1, None));
    let by_type = ListFirearmsInput { group_by: Some(GroupBy::Type), ..Default::default() };
    let search = ListFirearmsInput { query: Some("cracked stock".into()), ..Default::default() };
    let keys = |input: &ListFirearmsInput| -> Vec<(String, Vec<i64>)> {
        let output = ops::list_firearms(&db.conn, input).unwrap();
        output
            .groups
            .iter()
            .map(|g| (g.key.clone(), g.firearms.iter().map(|f| f.id).collect()))
            .collect()
    };
    let groups_before = keys(&by_type);
    let found_before = keys(&search);

    mount(&db, can, rifle);
    mount(&db, rifle, pistol);

    assert_eq!(keys(&by_type), groups_before);
    assert_eq!(keys(&search), found_before);
    assert_eq!(found_before.iter().map(|(_, ids)| ids.len()).sum::<usize>(), 1);
}

// ----------------------------------------------------------------- 021 photos

fn photographed(db: &TestDb, record: RecordRef) -> i64 {
    hoplodex_lib::commands::photos::ops::add_photo(
        &db.conn,
        record,
        &support::sample_png_bytes(),
        "photo.png",
    )
    .unwrap()
    .id
}

fn valued(model: &str, value: i64) -> FirearmInput {
    FirearmInput { estimated_value: Some(value), ..firearm("Photo", model, "9mm", 1) }
}

fn accessory_worth(db: &TestDb, model: &str, value: i64) -> RecordRef {
    let input = serde_json::from_value(json!({
        "accessoryKindId": OPTIC, "status": "active", "make": "Optic", "model": model,
        "estimatedValue": value,
    }))
    .unwrap();
    RecordRef::Accessory(accessory_ops::create_accessory(&db.conn, &input, None).unwrap().id)
}

fn sold() -> hoplodex_lib::commands::firearms::DisposeInput {
    hoplodex_lib::commands::firearms::DisposeInput {
        disposition_type: hoplodex_lib::models::firearm::DispositionType::Sold,
        recipient: "Jane".into(),
        date: "2025-01-01".into(),
        price: 100,
        with_mounted: Vec::new(),
    }
}

fn photos(choice: &str) -> ListFirearmsInput {
    ListFirearmsInput {
        photos: serde_json::from_value(json!(choice)).unwrap(),
        ..Default::default()
    }
}

fn models(db: &TestDb, input: &ListFirearmsInput) -> Vec<String> {
    let mut models: Vec<String> =
        listed(db, input).iter().map(|s| s["model"].as_str().unwrap().to_string()).collect();
    models.sort();
    models
}

#[test]
fn the_photo_choice_keeps_the_firearms_with_or_without_photos_of_their_own() {
    // 021 US1-1, US2-1, US2-2, FR-002
    let db = TestDb::new();
    let with = add_firearm(&db, &valued("With", 100));
    add_firearm(&db, &valued("Without", 100));
    let several = add_firearm(&db, &valued("Several", 100));
    photographed(&db, with);
    for _ in 0..3 {
        photographed(&db, several);
    }

    assert_eq!(models(&db, &photos("any")), ["Several", "With", "Without"]);
    assert_eq!(models(&db, &photos("with")), ["Several", "With"], "listed once each");
    assert_eq!(models(&db, &photos("without")), ["Without"]);
    assert_eq!(models(&db, &ListFirearmsInput::default()), ["Several", "With", "Without"]);
}

#[test]
fn a_deleted_last_photo_moves_the_firearm_to_without_photos() {
    // 021 US1-4, FR-005
    let db = TestDb::new();
    let firearm = add_firearm(&db, &valued("Once", 100));
    let photo = photographed(&db, firearm);
    assert_eq!(models(&db, &photos("with")), ["Once"]);

    hoplodex_lib::commands::photos::ops::delete_photo(&db.conn, photo, true).unwrap();
    assert!(models(&db, &photos("with")).is_empty());
    assert_eq!(models(&db, &photos("without")), ["Once"]);
}

#[test]
fn only_the_firearms_own_photos_count_not_a_mounted_records_or_a_document() {
    // 021 US1-5, FR-002
    let db = TestDb::new();
    let rifle = add_firearm(&db, &valued("Rifle", 100));
    let optic = add_accessory(&db, OPTIC, "Optic", "Scope");
    mount(&db, optic, rifle);
    photographed(&db, optic);
    let documented = add_firearm(&db, &valued("Documented", 100));
    hoplodex_lib::commands::documents::ops::add_document(
        &db.conn,
        documented,
        b"%PDF-1.4 sample receipt contents",
        "receipt.pdf",
    )
    .unwrap();

    assert!(models(&db, &photos("with")).is_empty());
    assert_eq!(models(&db, &photos("without")), ["Documented", "Rifle"]);
}

#[test]
fn the_photo_choice_combines_with_search_grouping_and_disposed_firearms() {
    // 021 US3-1 to US3-4, FR-003, FR-004
    let db = TestDb::new();
    let colt_with = add_firearm(&db, &firearm("Colt", "M1911", ".45 ACP", 1));
    photographed(&db, colt_with);
    add_firearm(&db, &firearm("Colt", "Python", ".357", 1));
    add_firearm(&db, &firearm("Ruger", "10/22", ".22 LR", 2));
    let gone_with = add_firearm(&db, &firearm("Sold", "With", "9mm", 1));
    photographed(&db, gone_with);
    let gone_without = add_firearm(&db, &firearm("Sold", "Without", "9mm", 1));
    ops::dispose_firearm(&db.conn, gone_with.id(), &sold()).unwrap();
    ops::dispose_firearm(&db.conn, gone_without.id(), &sold()).unwrap();

    // A search of three or more characters (the index) and of two (LIKE).
    for query in ["Colt", "Co"] {
        let input = ListFirearmsInput { query: Some(query.into()), ..photos("without") };
        assert_eq!(models(&db, &input), ["Python"], "searching {query:?}");
    }

    let grouped = ListFirearmsInput { group_by: Some(GroupBy::Type), ..photos("with") };
    let output = ops::list_firearms(&db.conn, &grouped).unwrap();
    let keys: Vec<_> = output.groups.iter().map(|g| g.key.as_str()).collect();
    assert_eq!(keys, ["Handgun"], "no group for a type with no firearm with photos");

    assert_eq!(models(&db, &photos("with")), ["M1911"]);
    let shown = ListFirearmsInput { include_disposed: true, ..photos("with") };
    assert_eq!(models(&db, &shown), ["M1911", "With"]);
    let shown = ListFirearmsInput { include_disposed: true, ..photos("without") };
    assert_eq!(models(&db, &shown), ["10/22", "Python", "Without"]);
}

#[test]
fn the_photo_choice_deserializes_from_its_wire_names_and_defaults_to_any() {
    // 021 contracts/tauri-commands.md
    for name in ["any", "with", "without"] {
        let input: ListFirearmsInput = serde_json::from_value(json!({ "photos": name })).unwrap();
        assert_eq!(input.photos.as_sql(), name);
    }
    let input: ListFirearmsInput = serde_json::from_value(json!({})).unwrap();
    assert_eq!(input.photos.as_sql(), "any");
    assert!(serde_json::from_value::<ListFirearmsInput>(json!({ "photos": "some" })).is_err());
}

fn shown_value(db: &TestDb, input: &ListFirearmsInput) -> i64 {
    ops::list_firearms(&db.conn, input).unwrap().shown_value
}

#[test]
fn the_shown_value_counts_the_listed_firearms_and_what_is_mounted_on_them_once() {
    // 021 US4-1, US4-6, FR-010
    let db = TestDb::new();
    let colt = add_firearm(&db, &valued("M1911", 2_400));
    photographed(&db, colt);
    let suppressor = accessory_worth(&db, "Suppressor", 800);
    mount(&db, suppressor, colt);
    // An accessory on an accessory on a listed firearm counts too.
    let mount_rail = accessory_worth(&db, "Rail", 50);
    let light = accessory_worth(&db, "Light", 300);
    mount(&db, mount_rail, colt);
    mount(&db, light, mount_rail);
    // A firearm on a listed firearm, itself listed, counts once.
    let carrier = add_firearm(&db, &valued("Carrier", 1_000));
    photographed(&db, carrier);
    let carried = add_firearm(&db, &valued("Carried", 500));
    photographed(&db, carried);
    mount(&db, carried, carrier);
    // Not listed under "with": no photo, so neither it nor its optic counts.
    let bare = add_firearm(&db, &valued("Bare", 700));
    let bare_optic = accessory_worth(&db, "Bare optic", 90);
    mount(&db, bare_optic, bare);
    // No value adds nothing.
    let unvalued = add_firearm(&db, &firearm("Photo", "Unvalued", "9mm", 1));
    photographed(&db, unvalued);

    assert_eq!(shown_value(&db, &photos("with")), 2_400 + 800 + 50 + 300 + 1_000 + 500);
    assert_eq!(shown_value(&db, &photos("without")), 700 + 90);
    let none =
        ListFirearmsInput { query: Some("nothing matches this".into()), ..Default::default() };
    assert_eq!(shown_value(&db, &none), 0);
}

#[test]
fn disposed_records_add_nothing_to_the_shown_value() {
    // 021 US4-4, FR-009, FR-010
    let db = TestDb::new();
    let kept = add_firearm(&db, &valued("Kept", 1_000));
    let gone_optic = accessory_worth(&db, "Gone optic", 400);
    mount(&db, gone_optic, kept);
    let dispose = serde_json::from_value(json!({
        "dispositionType": "sold", "recipient": "Jane", "date": "2025-01-01", "price": 10,
    }))
    .unwrap();
    accessory_ops::dispose_accessory(&db.conn, gone_optic.id(), &dispose).unwrap();
    let sold_firearm = add_firearm(&db, &valued("Sold", 5_000));
    ops::dispose_firearm(&db.conn, sold_firearm.id(), &sold()).unwrap();

    let shown = ListFirearmsInput { include_disposed: true, ..Default::default() };
    assert_eq!(models(&db, &shown), ["Kept", "Sold"]);
    assert_eq!(shown_value(&db, &shown), 1_000);
}

// -------------------------------------------------------------- 034 documents

fn documented(db: &TestDb, record: RecordRef) -> i64 {
    hoplodex_lib::commands::documents::ops::add_document(
        &db.conn,
        record,
        b"%PDF-1.4 sample receipt contents",
        "receipt.pdf",
    )
    .unwrap()
    .id
}

fn documents(choice: &str) -> ListFirearmsInput {
    ListFirearmsInput {
        documents: serde_json::from_value(json!(choice)).unwrap(),
        ..Default::default()
    }
}

#[test]
fn the_documents_choice_keeps_the_firearms_with_or_without_documents_of_their_own() {
    // 034 US1-1, US2-1, US2-2, FR-002
    let db = TestDb::new();
    let with = add_firearm(&db, &valued("With", 100));
    add_firearm(&db, &valued("Without", 100));
    let several = add_firearm(&db, &valued("Several", 100));
    documented(&db, with);
    for _ in 0..3 {
        documented(&db, several);
    }

    assert_eq!(models(&db, &documents("any")), ["Several", "With", "Without"]);
    assert_eq!(models(&db, &documents("with")), ["Several", "With"], "listed once each");
    assert_eq!(models(&db, &documents("without")), ["Without"]);
    assert_eq!(models(&db, &ListFirearmsInput::default()), ["Several", "With", "Without"]);
}

#[test]
fn a_deleted_last_document_moves_the_firearm_to_without_documents() {
    // 034 US1-4, FR-005
    let db = TestDb::new();
    let firearm = add_firearm(&db, &valued("Once", 100));
    let document = documented(&db, firearm);
    assert_eq!(models(&db, &documents("with")), ["Once"]);

    hoplodex_lib::commands::documents::ops::delete_document(&db.conn, document, true).unwrap();
    assert!(models(&db, &documents("with")).is_empty());
    assert_eq!(models(&db, &documents("without")), ["Once"]);
}

#[test]
fn only_the_firearms_own_documents_count_not_a_mounted_records_or_a_photo() {
    // 034 US1-5, US1-6, FR-002
    let db = TestDb::new();
    let rifle = add_firearm(&db, &valued("Rifle", 100));
    let optic = add_accessory(&db, OPTIC, "Optic", "Scope");
    mount(&db, optic, rifle);
    documented(&db, optic);
    let photographed_only = add_firearm(&db, &valued("Photographed", 100));
    photographed(&db, photographed_only);

    assert!(models(&db, &documents("with")).is_empty());
    assert_eq!(models(&db, &documents("without")), ["Photographed", "Rifle"]);
    let both = ListFirearmsInput {
        photos: serde_json::from_value(json!("with")).unwrap(),
        ..documents("without")
    };
    assert_eq!(models(&db, &both), ["Photographed"]);
}

#[test]
fn the_documents_choice_combines_with_search_grouping_and_disposed_firearms() {
    // 034 US3-1 to US3-3, FR-003, FR-004
    let db = TestDb::new();
    let colt_with = add_firearm(&db, &firearm("Colt", "M1911", ".45 ACP", 1));
    documented(&db, colt_with);
    add_firearm(&db, &firearm("Colt", "Python", ".357", 1));
    add_firearm(&db, &firearm("Ruger", "10/22", ".22 LR", 2));
    let gone_with = add_firearm(&db, &firearm("Sold", "With", "9mm", 1));
    documented(&db, gone_with);
    let gone_without = add_firearm(&db, &firearm("Sold", "Without", "9mm", 1));
    ops::dispose_firearm(&db.conn, gone_with.id(), &sold()).unwrap();
    ops::dispose_firearm(&db.conn, gone_without.id(), &sold()).unwrap();

    // A search of three or more characters (the index) and of two (LIKE).
    for query in ["Colt", "Co"] {
        let input = ListFirearmsInput { query: Some(query.into()), ..documents("without") };
        assert_eq!(models(&db, &input), ["Python"], "searching {query:?}");
    }

    let grouped = ListFirearmsInput { group_by: Some(GroupBy::Type), ..documents("with") };
    let output = ops::list_firearms(&db.conn, &grouped).unwrap();
    let keys: Vec<_> = output.groups.iter().map(|g| g.key.as_str()).collect();
    assert_eq!(keys, ["Handgun"], "no group for a type with no firearm with documents");

    assert_eq!(models(&db, &documents("with")), ["M1911"]);
    let shown = ListFirearmsInput { include_disposed: true, ..documents("with") };
    assert_eq!(models(&db, &shown), ["M1911", "With"]);
    let shown = ListFirearmsInput { include_disposed: true, ..documents("without") };
    assert_eq!(models(&db, &shown), ["10/22", "Python", "Without"]);
}

#[test]
fn the_documents_choice_deserializes_from_its_wire_names_and_defaults_to_any() {
    // 034 FR-001
    for name in ["any", "with", "without"] {
        let input: ListFirearmsInput =
            serde_json::from_value(json!({ "documents": name })).unwrap();
        assert_eq!(input.documents.as_sql(), name);
    }
    let input: ListFirearmsInput = serde_json::from_value(json!({})).unwrap();
    assert_eq!(input.documents.as_sql(), "any");
    assert!(serde_json::from_value::<ListFirearmsInput>(json!({ "documents": "some" })).is_err());
}

#[test]
fn the_shown_value_follows_the_documents_choice() {
    // 034 US4-1, 021 FR-010
    let db = TestDb::new();
    let colt = add_firearm(&db, &valued("M1911", 2_400));
    documented(&db, colt);
    let suppressor = accessory_worth(&db, "Suppressor", 800);
    mount(&db, suppressor, colt);
    let bare = add_firearm(&db, &valued("Bare", 700));
    let bare_optic = accessory_worth(&db, "Bare optic", 90);
    mount(&db, bare_optic, bare);

    assert_eq!(shown_value(&db, &documents("with")), 2_400 + 800);
    assert_eq!(shown_value(&db, &documents("without")), 700 + 90);
    assert_eq!(shown_value(&db, &ListFirearmsInput::default()), 2_400 + 800 + 700 + 90);
}
