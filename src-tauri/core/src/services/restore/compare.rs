//! Comparing a record or policy with its backup (031 FR-008 to FR-013,
//! 031 FR-021 to FR-025; 031 data-model.md). Records are matched by their hidden
//! `uid`, never by name or serial number. The result is the page's
//! [`RestoreComparison`] and, beside it, the [`Plan`] that [`super::apply`]
//! follows for whatever keys the user chose, so what is shown and what is
//! done can't drift apart.

use std::collections::HashSet;

use rusqlite::types::{FromSql, ValueRef};
use rusqlite::{Connection, OptionalExtension, named_params};
use serde_json::{Map, Value};

use crate::commands::{CommandError, accessories, firearms, insurance};
use crate::db::Cached;
use crate::models::firearm::{AcquisitionType, Condition, Origin};
use crate::models::record::RecordRef;
use crate::models::restore::{
    Difference, InsuranceQuestion, Kind, Line, Mode, RestoreComparison, RestoreTarget,
};
use crate::services::mounts;

/// A choice that is several columns the save rules tie together (031 FR-010).
#[derive(Debug)]
pub struct Group {
    pub name: &'static str,
    pub label: &'static str,
    pub cols: &'static [&'static str],
}

const fn group(name: &'static str, label: &'static str, cols: &'static [&'static str]) -> Group {
    Group { name, label, cols }
}

/// What a firearm's serialized record holds that no group names: kept by the
/// database, the photo choice, the mount and the coverage, which are handled
/// on their own.
pub const FIREARM_OTHER: &[&str] = &[
    "id",
    "thumbnailPhotoId",
    "createdAt",
    "updatedAt",
    "mountedOn",
    "insurancePolicyId",
    "scheduledCoverageAmount",
    // 029 FR-016: a deleted record's location is matched by uid (`record_map`);
    // a changed record keeps the one it has.
    "storageLocationUid",
];

pub const FIREARM_GROUPS: &[Group] = &[
    group("make", "Make", &["make"]),
    group("model", "Model", &["model"]),
    group("serial", "Serial number", &["serialNumber", "noSerialAttested"]),
    group("type", "Type", &["firearmTypeId", "actionTypeId", "barrelLengthHundredths", "capacity"]),
    group("caliber", "Caliber", &["caliber"]),
    group("cartridge", "Cartridge", &["cartridge"]),
    group("nickname", "Nickname", &["nickname"]),
    group("notes", "Notes", &["notes"]),
    group("accessories", "Accessories", &["accessories"]),
    group("overallLength", "Overall length", &["overallLengthHundredths"]),
    group("weight", "Weight", &["weightTenthsOz"]),
    group("finish", "Finish", &["finish"]),
    group("condition", "Condition", &["condition"]),
    group(
        "origin",
        "Origin",
        &[
            "origin",
            "yearOfManufacture",
            "countryOfManufacture",
            "importerName",
            "originalMake",
            "originalModel",
            "originalSerialNumber",
        ],
    ),
    group(
        "registration",
        "Registration",
        &["registrationClassId", "registrationForm", "registrationApproved", "registeredTo"],
    ),
    group(
        "status",
        "Status",
        &[
            "status",
            "dispositionType",
            "dispositionRecipient",
            "dispositionDate",
            "dispositionPrice",
        ],
    ),
    group("value", "Estimated value", &["estimatedValue", "valueUpdatedOn"]),
    group("verified", "Last verified", &["verifiedOn"]),
    group(
        "acquired",
        "Acquired",
        &["acquisitionType", "acquisitionSource", "acquisitionDate", "acquisitionPrice"],
    ),
];

pub const ACCESSORY_OTHER: &[&str] = &[
    "id",
    "thumbnailPhotoId",
    "createdAt",
    "updatedAt",
    "mountedOn",
    "insurancePolicyId",
    "scheduledCoverageAmount",
    "storageLocationUid",
];

pub const ACCESSORY_GROUPS: &[Group] = &[
    group("kind", "Kind", &["accessoryKindId"]),
    group("make", "Make", &["make"]),
    group("model", "Model", &["model"]),
    group("serial", "Serial number", &["serialNumber"]),
    group("caliber", "Caliber", &["caliber"]),
    group("cartridge", "Cartridge", &["cartridge"]),
    group("notes", "Notes", &["notes"]),
    group(
        "status",
        "Status",
        &[
            "status",
            "dispositionType",
            "dispositionRecipient",
            "dispositionDate",
            "dispositionPrice",
        ],
    ),
    group("value", "Estimated value", &["estimatedValue", "valueUpdatedOn"]),
    group("verified", "Last verified", &["verifiedOn"]),
    group(
        "acquired",
        "Acquired",
        &["acquisitionType", "acquisitionSource", "acquisitionDate", "acquisitionPrice"],
    ),
];

pub const POLICY_OTHER: &[&str] = &["id", "createdAt", "updatedAt"];

pub const POLICY_GROUPS: &[Group] = &[
    group("name", "Name", &["name"]),
    group("policyNumber", "Policy number", &["policyNumber"]),
    group("company", "Insurance company", &["insuranceCompany"]),
    group("companyContact", "Company contact", &["companyContact"]),
    group("agent", "Agent", &["agentName"]),
    group("agentContact", "Agent contact", &["agentContact"]),
    group("notes", "Notes", &["notes"]),
    group(
        "blanket",
        "Unscheduled coverage",
        &[
            "blanketCoverageLimit",
            "limitPerRecord",
            "mountedAccessoriesShareLimit",
            "coversUnattachedAccessories",
            // 029 FR-016: where it applies goes with the unscheduled settings,
            // its locations matched by uid.
            "coversEveryStorageLocation",
            "storageLocationUids",
        ],
    ),
    group("dates", "Effective dates", &["effectiveStartDate", "effectiveEndDate"]),
];

pub fn groups_of(kind: Kind) -> &'static [Group] {
    match kind {
        Kind::Firearm => FIREARM_GROUPS,
        Kind::Accessory => ACCESSORY_GROUPS,
        Kind::Policy => POLICY_GROUPS,
    }
}

/// What choosing a key does ([`super::apply`] follows these).
#[derive(Debug, Clone)]
pub enum Action {
    Group(&'static Group),
    /// A photo or document of the backup, by its row there.
    Photo(i64),
    Document(i64),
    /// The main photo, by the photo's `uid`.
    MainPhoto(String),
    /// The host to mount on: by kind and `uid`, `None` for not mounted.
    Mount(Option<(Kind, String)>),
    Coverage,
    /// An item that was mounted on a deleted record: its kind and `uid`.
    MountedItem(Kind, String),
    /// A record the policy covered in the backup, by its id now, with the
    /// amount it had.
    PolicyRecord(Kind, i64, Option<i64>),
}

/// How the policy a record was scheduled on stands now (031 FR-021, FR-022).
#[derive(Debug, Clone)]
pub struct Coverage {
    /// The backup policy's row in the backup, and its `uid`.
    pub backup_policy: i64,
    pub policy_uid: String,
    pub amount: Option<i64>,
    pub standing: Standing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// The policy is in the database now, by its id.
    Exists(i64),
    /// It is gone and has not ended: the user is asked.
    GoneActive,
    /// It is gone and has ended: the record comes back unscheduled.
    GoneEnded,
}

/// Finds the record here that a record of the source's identifier stands for
/// (`kind`, hidden identifier). A restore finds it by that identifier; an import
/// also finds one it added under a new identifier, and one that is the same
/// firearm by its serial number (032 research.md §6).
pub type Resolve<'a> = &'a dyn Fn(Kind, &str) -> Result<Option<i64>, CommandError>;

/// What a comparison found, with what to do for each key.
pub struct Plan {
    /// Bring the record in under an identifier of its own, not the source's
    /// (032 "Add as new").
    pub fresh_uid: bool,
    /// A location is also matched by its name when no location here has its
    /// uid (032 FR-011): an import's, never a restore's.
    pub by_name: bool,
    pub kind: Kind,
    pub mode: Mode,
    pub current_id: Option<i64>,
    pub backup_id: i64,
    pub uid: String,
    pub current: Option<Map<String, Value>>,
    pub backup: Map<String, Value>,
    pub actions: Vec<(String, Action)>,
    pub coverage: Option<Coverage>,
    /// Photos and documents of a deleted record or policy, to bring back.
    pub public: RestoreComparison,
}

pub fn compare(
    conn: &Connection,
    source: &Connection,
    target: &RestoreTarget,
    today: &str,
) -> Result<Plan, CommandError> {
    compare_with(conn, source, target, today, &|kind, uid| id_by_uid(conn, kind, uid), false, false)
}

/// [`compare`] with the way a source record's identifier is found here, and, for
/// an import, a record that is here already taken as a new one (`as_new`) or
/// named by both its ids (`record_id` and `backup_id`: a match the import found
/// by its serial number or name, whose identifier differs). An import also
/// matches a location by its name when no location here has its uid
/// (`locations_by_name`, 032 FR-011).
pub fn compare_with(
    conn: &Connection,
    source: &Connection,
    target: &RestoreTarget,
    today: &str,
    resolve: Resolve,
    as_new: bool,
    locations_by_name: bool,
) -> Result<Plan, CommandError> {
    let kind = target.kind;
    let (current_id, backup_id, mode) = match (target.record_id, target.backup_id) {
        (Some(id), Some(backup_id)) => {
            uid_of(conn, kind, id)?
                .ok_or_else(|| CommandError::not_found("That record is no longer there."))?;
            uid_of(source, kind, backup_id)?
                .ok_or_else(|| CommandError::not_found("That is not in the other database."))?;
            (Some(id), backup_id, Mode::Changed)
        }
        (Some(id), None) => {
            let uid = uid_of(conn, kind, id)?
                .ok_or_else(|| CommandError::not_found("That record is no longer there."))?;
            match id_by_uid(source, kind, &uid)? {
                Some(backup_id) => (Some(id), backup_id, Mode::Changed),
                None => return not_held(conn, kind, id),
            }
        }
        (None, Some(backup_id)) => {
            let uid = uid_of(source, kind, backup_id)?
                .ok_or_else(|| CommandError::not_found("That is not in the backup."))?;
            if !as_new && id_by_uid(conn, kind, &uid)?.is_some() {
                return Err(CommandError::validation(
                    "That is in the collection already.",
                    Default::default(),
                ));
            }
            (None, backup_id, Mode::Deleted)
        }
        _ => {
            return Err(CommandError::validation(
                "Name one record to compare.",
                Default::default(),
            ));
        }
    };
    let backup = record_map(source, kind, backup_id)?;
    let uid = uid_of(source, kind, backup_id)?.expect("the record was just found");
    let current = match current_id {
        Some(id) => Some(record_map(conn, kind, id)?),
        None => None,
    };
    let mut builder = Builder {
        resolve,
        by_name: locations_by_name,
        conn,
        source,
        kind,
        mode,
        current_id,
        backup_id,
        today,
        actions: Vec::new(),
        differences: Vec::new(),
        notes: Vec::new(),
        staying: Vec::new(),
        question: None,
        coverage: None,
        refusal: None,
        nickname_taken: false,
    };
    builder.fields(current.as_ref(), &backup)?;
    builder.locations(&backup)?;
    if kind != Kind::Policy {
        builder.mount(current_id, backup_id)?;
        builder.coverage(current.as_ref(), &backup)?;
        builder.photos()?;
    }
    builder.documents()?;
    match kind {
        Kind::Policy => builder.policy_records(&uid)?,
        _ if mode == Mode::Deleted => builder.mounted_items(backup_id)?,
        _ => {}
    }
    if mode == Mode::Deleted {
        builder.refusals(&backup)?;
    }
    let fields = if mode == Mode::Deleted { builder.deleted_fields(&backup)? } else { Vec::new() };
    let label = describe(&backup, kind);
    let Builder {
        actions,
        differences,
        notes,
        staying,
        question,
        coverage,
        refusal,
        nickname_taken,
        ..
    } = builder;
    Ok(Plan {
        fresh_uid: as_new,
        by_name: locations_by_name,
        kind,
        mode,
        current_id,
        backup_id,
        uid,
        current,
        backup,
        actions,
        coverage,
        public: RestoreComparison {
            kind,
            mode,
            held_in_backup: true,
            label,
            differences,
            staying,
            insurance_question: question,
            notes,
            fields,
            nickname_taken,
            refusal,
        },
    })
}

/// A firearm's or accessory's name: make and model, then a nickname in quotes.
pub fn name_of(make: &str, model: &str, nickname: Option<&str>) -> String {
    let name = format!("{make} {model}").trim().to_owned();
    match nickname.filter(|nickname| !nickname.is_empty()) {
        Some(nickname) => format!("{name} \u{201C}{nickname}\u{201D}"),
        None => name,
    }
}

/// The record's name for a heading.
pub fn describe(map: &Map<String, Value>, kind: Kind) -> String {
    let text = |key: &str| map.get(key).and_then(Value::as_str).unwrap_or("").to_owned();
    match kind {
        Kind::Policy => text("name"),
        _ => name_of(&text("make"), &text("model"), map.get("nickname").and_then(Value::as_str)),
    }
}

fn not_held(conn: &Connection, kind: Kind, id: i64) -> Result<Plan, CommandError> {
    let current = record_map(conn, kind, id)?;
    let public = RestoreComparison {
        kind,
        mode: Mode::Changed,
        held_in_backup: false,
        label: describe(&current, kind),
        differences: Vec::new(),
        staying: Vec::new(),
        insurance_question: None,
        notes: Vec::new(),
        fields: Vec::new(),
        nickname_taken: false,
        refusal: None,
    };
    Ok(Plan {
        fresh_uid: false,
        by_name: false,
        kind,
        mode: Mode::Changed,
        current_id: Some(id),
        backup_id: 0,
        uid: String::new(),
        current: Some(current),
        backup: Map::new(),
        actions: Vec::new(),
        coverage: None,
        public,
    })
}

struct Builder<'a> {
    resolve: Resolve<'a>,
    by_name: bool,
    conn: &'a Connection,
    source: &'a Connection,
    kind: Kind,
    mode: Mode,
    current_id: Option<i64>,
    backup_id: i64,
    today: &'a str,
    actions: Vec<(String, Action)>,
    differences: Vec<Difference>,
    notes: Vec<String>,
    staying: Vec<Line>,
    question: Option<InsuranceQuestion>,
    coverage: Option<Coverage>,
    refusal: Option<String>,
    nickname_taken: bool,
}

impl Builder<'_> {
    fn push(&mut self, key: String, action: Action, difference: Difference) {
        self.actions.push((key, action));
        self.differences.push(difference);
    }

    fn difference(
        &self,
        key: &str,
        section: &'static str,
        label: impl Into<String>,
        now: String,
        backup: String,
    ) -> Difference {
        Difference {
            key: key.to_owned(),
            section,
            label: label.into(),
            now,
            backup,
            chosen_at_first: false,
            backup_id: None,
            size_bytes: None,
        }
    }

    /// The groups whose columns differ (a changed record only).
    fn fields(
        &mut self,
        current: Option<&Map<String, Value>>,
        backup: &Map<String, Value>,
    ) -> Result<(), CommandError> {
        let Some(current) = current else { return Ok(()) };
        let mut matched;
        let mut backup = backup;
        if self.by_name
            && let Some(Value::Array(uids)) = backup.get("storageLocationUids")
        {
            let mut here = Vec::new();
            for uid in uids.iter().filter_map(Value::as_str) {
                if let Some(id) = location_here(self.conn, Some(self.source), uid)? {
                    here.extend(location_uid(self.conn, id)?);
                }
            }
            here.sort();
            here.dedup();
            matched = backup.clone();
            matched.insert("storageLocationUids".into(), here.into());
            backup = &matched;
        }
        for group in groups_of(self.kind) {
            if group.cols.iter().all(|col| current.get(*col) == backup.get(*col)) {
                continue;
            }
            let key = format!("field:{}", group.name);
            let difference = self.difference(
                &key,
                "field",
                group.label,
                show_with(self.conn, Some(self.source), group.cols, current),
                show_with(self.conn, Some(self.source), group.cols, backup),
            );
            self.push(key, Action::Group(group), difference);
        }
        Ok(())
    }

    /// A deleted record's fields as it comes back.
    fn deleted_fields(&self, backup: &Map<String, Value>) -> Result<Vec<Line>, CommandError> {
        Ok(groups_of(self.kind)
            .iter()
            .filter_map(|group| {
                let value = show_with(self.conn, Some(self.source), group.cols, backup);
                (!value.is_empty() && value != "None")
                    .then(|| Line { label: group.label.to_owned(), value })
            })
            .chain(self.location_line(backup))
            .collect())
    }

    /// A deleted record's storage location as it comes back, when it is still
    /// there (029 FR-016).
    fn location_line(&self, backup: &Map<String, Value>) -> Option<Line> {
        let uid = backup.get("storageLocationUid")?.as_str()?;
        let name = location_name(self.conn, uid)?;
        Some(Line { label: "Storage location".to_owned(), value: name })
    }

    /// What a restore leaves out of where something was kept or applied,
    /// because this database has no location with that uid (029 FR-016): said
    /// before anything is restored.
    fn locations(&mut self, backup: &Map<String, Value>) -> Result<(), CommandError> {
        if self.kind != Kind::Policy {
            if self.mode != Mode::Deleted {
                return Ok(());
            }
            if let Some(Value::String(uid)) = backup.get("storageLocationUid")
                && location_id(self.conn, uid)?.is_none()
            {
                let name = location_name(self.source, uid).unwrap_or_default();
                self.notes.push(format!(
                    "It was kept at {name}, which is no longer in the collection, so it comes back with no storage location."
                ));
            }
            return Ok(());
        }
        // A changed policy only takes where it applies with its unscheduled
        // settings, when those are chosen.
        if self.mode == Mode::Changed
            && !self.actions.iter().any(
                |(_, action)| matches!(action, Action::Group(group) if group.name == "blanket"),
            )
        {
            return Ok(());
        }
        if backup.get("coversEveryStorageLocation").and_then(Value::as_bool) != Some(false) {
            return Ok(());
        }
        let mut gone = Vec::new();
        let mut kept = 0;
        for uid in backup
            .get("storageLocationUids")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            if location_id(self.conn, uid)?.is_some() {
                kept += 1;
            } else {
                gone.push(location_name(self.source, uid).unwrap_or_default());
            }
        }
        if gone.is_empty() {
            return Ok(());
        }
        let names = gone.join(", ");
        self.notes.push(if kept == 0 {
            format!(
                "It applied at {names}, none of which is in the collection now, so its unscheduled coverage comes back with its locations not recorded."
            )
        } else {
            format!(
                "It also applied at {names}, which {} no longer in the collection, so {} left out.",
                if gone.len() == 1 { "is" } else { "are" },
                if gone.len() == 1 { "it is" } else { "they are" },
            )
        });
        Ok(())
    }

    fn photos(&mut self) -> Result<(), CommandError> {
        let owner = owner_column(self.kind);
        let backups = attachments(self.source, "photos", "original_bytes", owner, self.backup_id)?;
        let now = match self.current_id {
            Some(id) => attachments(self.conn, "photos", "original_bytes", owner, id)?,
            None => Vec::new(),
        };
        let present: HashSet<&str> = now.iter().map(|a| a.uid.as_str()).collect();
        for photo in &backups {
            if present.contains(photo.uid.as_str()) {
                continue;
            }
            let key = format!("photo:{}", photo.id);
            let mut d = self.difference(
                &key,
                "photo",
                "Photo",
                "Not on the record".to_owned(),
                photo.describe(),
            );
            d.chosen_at_first = self.mode == Mode::Deleted;
            d.backup_id = Some(photo.id);
            d.size_bytes = Some(photo.size);
            self.push(key, Action::Photo(photo.id), d);
        }
        let held: HashSet<&str> = backups.iter().map(|a| a.uid.as_str()).collect();
        for photo in now.iter().filter(|a| !held.contains(a.uid.as_str())) {
            self.staying.push(Line { label: photo.name.clone(), value: "Photo".to_owned() });
        }
        // The main photo, when the backup's differs and is on the record or
        // comes back with it.
        let main = |conn: &Connection, id: i64| -> Result<Option<String>, CommandError> {
            conn.cached_row(
                &format!(
                    "SELECT p.uid FROM photos p JOIN {} r ON r.thumbnail_photo_id = p.id
                     WHERE r.id = :id",
                    table(self.kind)
                ),
                named_params! { ":id": id },
                |row| row.get(0),
            )
            .optional()
            .map_err(CommandError::from_db)
        };
        let backup_main = main(self.source, self.backup_id)?;
        let current_main = match self.current_id {
            Some(id) => main(self.conn, id)?,
            None => None,
        };
        if let Some(uid) = backup_main
            && self.mode == Mode::Changed
            && Some(&uid) != current_main.as_ref()
        {
            let restorable = backups.iter().any(|a| a.uid == uid);
            let on_record = now.iter().any(|a| a.uid == uid);
            if on_record || restorable {
                let key = "main-photo".to_owned();
                let d = self.difference(
                    &key,
                    "mainPhoto",
                    "Main photo",
                    current_main.map_or_else(|| "None".to_owned(), |uid| name_of_photo(&now, &uid)),
                    name_of_photo(&backups, &uid),
                );
                self.push(key, Action::MainPhoto(uid), d);
            }
        }
        Ok(())
    }

    fn documents(&mut self) -> Result<(), CommandError> {
        let owner = match self.kind {
            Kind::Policy => "policy_id",
            other => owner_column(other),
        };
        let backups =
            attachments(self.source, "document_attachments", "file_bytes", owner, self.backup_id)?;
        let now = match self.current_id {
            Some(id) => attachments(self.conn, "document_attachments", "file_bytes", owner, id)?,
            None => Vec::new(),
        };
        let present: HashSet<&str> = now.iter().map(|a| a.uid.as_str()).collect();
        for document in &backups {
            if present.contains(document.uid.as_str()) {
                continue;
            }
            let key = format!("document:{}", document.id);
            let mut d = self.difference(
                &key,
                "document",
                "Document",
                "Not on the record".to_owned(),
                document.describe(),
            );
            d.chosen_at_first = self.mode == Mode::Deleted;
            d.backup_id = Some(document.id);
            d.size_bytes = Some(document.size);
            self.push(key, Action::Document(document.id), d);
        }
        let held: HashSet<&str> = backups.iter().map(|a| a.uid.as_str()).collect();
        for document in now.iter().filter(|a| !held.contains(a.uid.as_str())) {
            self.staying.push(Line { label: document.name.clone(), value: "Document".to_owned() });
        }
        Ok(())
    }

    fn mount(&mut self, current_id: Option<i64>, backup_id: i64) -> Result<(), CommandError> {
        let ref_of = |id: i64| match self.kind {
            Kind::Accessory => RecordRef::Accessory(id),
            _ => RecordRef::Firearm(id),
        };
        let backup_host = mounts::host_of_record(self.source, ref_of(backup_id))?;
        let backup_host = match backup_host {
            Some(host) => {
                let (kind, uid) = ref_uid(self.source, host)?;
                Some((kind, uid, record_name(self.source, host)))
            }
            None => None,
        };
        let current_host = match current_id {
            Some(id) => mounts::host_of_record(self.conn, ref_of(id))?,
            None => None,
        };
        let current_uid = match current_host {
            Some(host) => Some(ref_uid(self.conn, host)?),
            None => None,
        };
        if backup_host.as_ref().map(|(k, u, _)| (*k, u.clone())) == current_uid {
            return Ok(());
        }
        // The host must be there, and active, to mount on.
        if let Some((kind, uid, name)) = &backup_host {
            let Some(host_id) = (self.resolve)(*kind, uid)? else {
                self.notes.push(format!(
                    "It was mounted on {name}, which is no longer in the collection."
                ));
                return Ok(());
            };
            let host_ref = match kind {
                Kind::Accessory => RecordRef::Accessory(host_id),
                _ => RecordRef::Firearm(host_id),
            };
            if !mounts::is_active(self.conn, host_ref)? {
                self.notes.push(format!("It was mounted on {name}, which is no longer active."));
                return Ok(());
            }
        }
        if self.mode == Mode::Changed || backup_host.is_some() {
            let now = match current_host {
                Some(host) => record_name(self.conn, host),
                None => "Not mounted".to_owned(),
            };
            let backup_text = backup_host
                .as_ref()
                .map_or_else(|| "Not mounted".to_owned(), |(_, _, name)| name.clone());
            let key = "mount".to_owned();
            let d = self.difference(&key, "mount", "Mounted on", now, backup_text);
            self.push(key, Action::Mount(backup_host.map(|(kind, uid, _)| (kind, uid))), d);
        }
        Ok(())
    }

    fn coverage(
        &mut self,
        current: Option<&Map<String, Value>>,
        backup: &Map<String, Value>,
    ) -> Result<(), CommandError> {
        let backup_policy = backup.get("insurancePolicyId").and_then(Value::as_i64);
        let amount = backup.get("scheduledCoverageAmount").and_then(Value::as_i64);
        let current_policy =
            current.and_then(|c| c.get("insurancePolicyId")).and_then(Value::as_i64);
        let current_amount =
            current.and_then(|c| c.get("scheduledCoverageAmount")).and_then(Value::as_i64);
        let current_uid = match current_policy {
            Some(id) => uid_of(self.conn, Kind::Policy, id)?,
            None => None,
        };
        let (backup_uid, name, ended) = match backup_policy {
            Some(id) => {
                let (uid, name, end): (String, String, String) = self
                    .source
                    .cached_row(
                        "SELECT uid, name, effective_end_date FROM insurance_policies WHERE id = :id",
                        named_params! { ":id": id },
                        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                    )
                    .map_err(CommandError::from_db)?;
                (Some(uid), Some(name), end.as_str() < self.today)
            }
            None => (None, None, false),
        };
        let now_text = match current_policy {
            Some(id) => format!("{}, {}", policy_name(self.conn, id), amount_text(current_amount)),
            None => "Not scheduled".to_owned(),
        };
        let standing = match &backup_uid {
            None => None,
            Some(uid) => Some(match (self.resolve)(Kind::Policy, uid)? {
                Some(id) => Standing::Exists(id),
                None if ended => Standing::GoneEnded,
                None => Standing::GoneActive,
            }),
        };
        let backup_text = match (&name, standing) {
            (None, _) => "Not scheduled".to_owned(),
            (Some(name), Some(Standing::GoneEnded)) => {
                self.notes.push(format!(
                    "It was scheduled on {name}, which has ended: it comes back unscheduled."
                ));
                "Not scheduled (its policy has ended)".to_owned()
            }
            (Some(name), _) => format!("{name}, {}", amount_text(amount)),
        };
        if let (Some(uid), Some(standing)) = (backup_uid.clone(), standing) {
            self.coverage = Some(Coverage {
                backup_policy: backup_policy.expect("a policy uid came from it"),
                policy_uid: uid,
                amount,
                standing,
            });
            if standing == Standing::GoneActive {
                let (can, reason) = self.can_restore_policy(backup_policy.expect("set"))?;
                self.question = Some(InsuranceQuestion {
                    policy_name: name.clone().unwrap_or_default(),
                    can_restore_policy: can,
                    reason,
                });
            }
        }
        if self.mode == Mode::Changed {
            // Whether the same policy and amount, or both unscheduled.
            let effective_uid = match standing {
                Some(Standing::GoneEnded) | None => None,
                _ => backup_uid.clone(),
            };
            let effective_amount = effective_uid.as_ref().and(amount);
            if effective_uid == current_uid && effective_amount == current_amount {
                return Ok(());
            }
            let key = "coverage".to_owned();
            let d = self.difference(&key, "coverage", "Coverage", now_text, backup_text);
            self.push(key, Action::Coverage, d);
        }
        Ok(())
    }

    /// Whether a policy that is gone may be made again: its name must be free
    /// and a blanket policy's dates must not overlap another's (031 FR-023).
    fn can_restore_policy(
        &self,
        backup_policy: i64,
    ) -> Result<(bool, Option<String>), CommandError> {
        let mut map = record_map(self.source, Kind::Policy, backup_policy)?;
        locations_by_id(self.conn, self.by_name.then_some(self.source), Kind::Policy, &mut map)?;
        let input: crate::models::insurance_policy::InsurancePolicyInput =
            serde_json::from_value(Value::Object(map)).map_err(|_| {
                CommandError::new("INTERNAL_ERROR", "That policy couldn't be read from the backup.")
            })?;
        let refused = insurance::ops::check_name_unique(self.conn, None, &input.name)
            .and_then(|()| insurance::ops::check_blanket_overlap(self.conn, None, &input));
        Ok(match refused {
            Ok(()) => (true, None),
            Err(err) => (false, Some(err.message)),
        })
    }

    /// The records a policy covered in the backup that exist now and are not
    /// on it (031 FR-025).
    fn policy_records(&mut self, uid: &str) -> Result<(), CommandError> {
        let current_policy = id_by_uid(self.conn, Kind::Policy, uid)?;
        for kind in [Kind::Firearm, Kind::Accessory] {
            let sql = format!(
                "SELECT uid, scheduled_coverage_amount FROM {} WHERE insurance_policy_id = :id",
                table(kind)
            );
            let rows: Vec<(String, Option<i64>)> = self
                .source
                .prepare_cached(&sql)
                .and_then(|mut stmt| {
                    stmt.query_map(named_params! { ":id": self.backup_id }, |row| {
                        Ok((row.get(0)?, row.get(1)?))
                    })?
                    .collect()
                })
                .map_err(CommandError::from_db)?;
            for (record_uid, amount) in rows {
                let Some(id) = id_by_uid(self.conn, kind, &record_uid)? else { continue };
                let on: Option<i64> = self
                    .conn
                    .cached_row(
                        &format!("SELECT insurance_policy_id FROM {} WHERE id = :id", table(kind)),
                        named_params! { ":id": id },
                        |row| row.get(0),
                    )
                    .map_err(CommandError::from_db)?;
                if on.is_some() && on == current_policy {
                    continue;
                }
                let name = {
                    let record = match kind {
                        Kind::Accessory => RecordRef::Accessory(id),
                        _ => RecordRef::Firearm(id),
                    };
                    record_name(self.conn, record)
                };
                let key = format!("policy-record:{}:{id}", kind_word(kind));
                let now = match on {
                    Some(policy) => format!("On {}", policy_name(self.conn, policy)),
                    None => "Not scheduled".to_owned(),
                };
                let mut d = self.difference(&key, "policyRecord", name, now, amount_text(amount));
                d.chosen_at_first = on.is_none();
                self.push(key, Action::PolicyRecord(kind, id, amount), d);
            }
        }
        Ok(())
    }

    /// The records that were mounted on a deleted record and still exist.
    fn mounted_items(&mut self, backup_id: i64) -> Result<(), CommandError> {
        let host = match self.kind {
            Kind::Accessory => "host_accessory_id",
            _ => "host_firearm_id",
        };
        let rows: Vec<(Option<i64>, Option<i64>)> = self
            .source
            .prepare_cached(&format!(
                "SELECT item_firearm_id, item_accessory_id FROM mounts WHERE {host} = :id"
            ))
            .and_then(|mut stmt| {
                stmt.query_map(named_params! { ":id": backup_id }, |row| {
                    Ok((row.get(0)?, row.get(1)?))
                })?
                .collect()
            })
            .map_err(CommandError::from_db)?;
        for (firearm, accessory) in rows {
            let (kind, item) = match (firearm, accessory) {
                (Some(id), _) => (Kind::Firearm, RecordRef::Firearm(id)),
                (_, Some(id)) => (Kind::Accessory, RecordRef::Accessory(id)),
                _ => continue,
            };
            let uid = uid_of(self.source, kind, item.id())?.unwrap_or_default();
            let Some(now_id) = id_by_uid(self.conn, kind, &uid)? else { continue };
            let now_ref = match kind {
                Kind::Accessory => RecordRef::Accessory(now_id),
                _ => RecordRef::Firearm(now_id),
            };
            if !mounts::is_active(self.conn, now_ref)? {
                continue;
            }
            let now = match mounts::host_of_record(self.conn, now_ref)? {
                Some(host) => format!("Mounted on {}", record_name(self.conn, host)),
                None => "Not mounted".to_owned(),
            };
            let key = format!("mounted-item:{}:{}", kind_word(kind), item.id());
            let mut d = self.difference(
                &key,
                "mountedItem",
                record_name(self.conn, now_ref),
                now,
                "Mounted on this".to_owned(),
            );
            d.chosen_at_first = mounts::host_of_record(self.conn, now_ref)?.is_none();
            self.push(key, Action::MountedItem(kind, uid), d);
        }
        Ok(())
    }

    /// What stops a deleted record or policy coming back (031 FR-017, FR-023).
    fn refusals(&mut self, backup: &Map<String, Value>) -> Result<(), CommandError> {
        match self.kind {
            Kind::Firearm => {
                let text = |key: &str| backup.get(key).and_then(Value::as_str).map(str::to_owned);
                if let Some(nickname) = text("nickname").filter(|n| !n.is_empty()) {
                    self.nickname_taken = self
                        .conn
                        .cached_row(
                            firearms::ops::NICKNAME_CLASH_SQL,
                            named_params! { ":exclude": Option::<i64>::None, ":nickname": nickname },
                            |_| Ok(()),
                        )
                        .optional()
                        .map_err(CommandError::from_db)?
                        .is_some();
                }
                if let (Some(make), Some(model), Some(serial)) =
                    (text("make"), text("model"), text("serialNumber"))
                    && !serial.trim().is_empty()
                    && backup.get("status").and_then(Value::as_str) == Some("active")
                {
                    let year = backup.get("yearOfManufacture").and_then(Value::as_i64);
                    if let Some(id) = firearms::ops::find_identity_clash(
                        self.conn, None, &make, &model, &serial, year,
                    )? {
                        self.refusal = Some(format!(
                            "An active firearm with this make, model and serial number is in the collection already: {}.",
                            record_name(self.conn, RecordRef::Firearm(id))
                        ));
                    }
                }
            }
            Kind::Policy => {
                let (can, reason) = self.can_restore_policy(self.backup_id)?;
                if !can {
                    self.refusal = reason;
                }
            }
            Kind::Accessory => {}
        }
        Ok(())
    }
}

fn kind_word(kind: Kind) -> &'static str {
    match kind {
        Kind::Firearm => "firearm",
        Kind::Accessory => "accessory",
        Kind::Policy => "policy",
    }
}

pub fn table(kind: Kind) -> &'static str {
    match kind {
        Kind::Firearm => "firearms",
        Kind::Accessory => "accessories",
        Kind::Policy => "insurance_policies",
    }
}

fn owner_column(kind: Kind) -> &'static str {
    match kind {
        Kind::Accessory => "accessory_id",
        _ => "firearm_id",
    }
}

/// A record's `uid` in `conn`, if it is there.
pub fn uid_of(conn: &Connection, kind: Kind, id: i64) -> Result<Option<String>, CommandError> {
    conn.prepare_cached(&format!("SELECT uid FROM {} WHERE id = :id", table(kind)))
        .and_then(|mut stmt| {
            stmt.query_row(named_params! { ":id": id }, |row| row.get(0)).optional()
        })
        .map_err(CommandError::from_db)
}

/// The id in `conn` of the record with `uid`, if it is there.
pub fn id_by_uid(conn: &Connection, kind: Kind, uid: &str) -> Result<Option<i64>, CommandError> {
    conn.cached_row(
        &format!("SELECT id FROM {} WHERE uid = :uid", table(kind)),
        named_params! { ":uid": uid },
        |row| row.get(0),
    )
    .optional()
    .map_err(CommandError::from_db)
}

fn ref_uid(conn: &Connection, record: RecordRef) -> Result<(Kind, String), CommandError> {
    let kind = match record {
        RecordRef::Firearm(_) => Kind::Firearm,
        RecordRef::Accessory(_) => Kind::Accessory,
    };
    Ok((kind, uid_of(conn, kind, record.id())?.unwrap_or_default()))
}

/// A record's serialized fields, as the page would be sent them.
pub fn record_map(
    conn: &Connection,
    kind: Kind,
    id: i64,
) -> Result<Map<String, Value>, CommandError> {
    let value = match kind {
        Kind::Firearm => serde_json::to_value(firearms::ops::get_firearm(conn, id)?),
        Kind::Accessory => {
            serde_json::to_value(accessories::ops::get_accessory(conn, id)?.accessory)
        }
        Kind::Policy => serde_json::to_value(insurance::ops::get_policy(conn, id)?),
    };
    match value {
        Ok(Value::Object(mut map)) => {
            locations_by_uid(conn, kind, &mut map)?;
            Ok(map)
        }
        _ => Err(CommandError::new("INTERNAL_ERROR", "A record couldn't be read.")),
    }
}

fn location_uid(conn: &Connection, id: i64) -> Result<Option<String>, CommandError> {
    conn.cached_row(
        "SELECT uid FROM storage_locations WHERE id = :id",
        named_params! { ":id": id },
        |row| row.get(0),
    )
    .optional()
    .map_err(CommandError::from_db)
}

fn location_id(conn: &Connection, uid: &str) -> Result<Option<i64>, CommandError> {
    conn.cached_row(
        "SELECT id FROM storage_locations WHERE uid = :uid",
        named_params! { ":uid": uid },
        |row| row.get(0),
    )
    .optional()
    .map_err(CommandError::from_db)
}

/// The location here a name stands for: the one whose name is the same once
/// trimmed and ignoring A to Z case (029 FR-001).
fn location_id_by_name(conn: &Connection, name: &str) -> Result<Option<i64>, CommandError> {
    conn.cached_row(
        "SELECT id FROM storage_locations WHERE trim(name) = trim(:name) COLLATE NOCASE",
        named_params! { ":name": name },
        |row| row.get(0),
    )
    .optional()
    .map_err(CommandError::from_db)
}

/// The location here for a uid of the other database: the one with that uid,
/// else, when `names_from` is the other database, the one with the same name as
/// the place it names there (032 FR-011).
pub fn location_here(
    conn: &Connection,
    names_from: Option<&Connection>,
    uid: &str,
) -> Result<Option<i64>, CommandError> {
    if let Some(id) = location_id(conn, uid)? {
        return Ok(Some(id));
    }
    match names_from.and_then(|source| location_name(source, uid)) {
        Some(name) => location_id_by_name(conn, &name),
        None => Ok(None),
    }
}

/// A location's name in `conn`, by its uid.
pub fn location_name(conn: &Connection, uid: &str) -> Option<String> {
    conn.cached_row(
        "SELECT name FROM storage_locations WHERE uid = :uid",
        named_params! { ":uid": uid },
        |row| row.get(0),
    )
    .ok()
}

/// 029 FR-016: a serialized record names its locations by integer id, which
/// means something only in the database it was read from. A restore matches a
/// location by its permanent uid instead, so every map from `record_map` holds a
/// record's location as `storageLocationUid` and a policy's as the sorted
/// `storageLocationUids`, never as ids.
fn locations_by_uid(
    conn: &Connection,
    kind: Kind,
    map: &mut Map<String, Value>,
) -> Result<(), CommandError> {
    if kind == Kind::Policy {
        let mut uids = Vec::new();
        if let Some(Value::Array(ids)) = map.remove("storageLocationIds") {
            for id in ids.iter().filter_map(Value::as_i64) {
                uids.extend(location_uid(conn, id)?);
            }
        }
        uids.sort();
        map.insert("storageLocationUids".into(), uids.into());
    } else {
        let uid = match map.remove("storageLocationId").and_then(|id| id.as_i64()) {
            Some(id) => location_uid(conn, id)?,
            None => None,
        };
        map.insert("storageLocationUid".into(), uid.map_or(Value::Null, Value::from));
    }
    Ok(())
}

/// The reverse, in the database a record is being written to: the uids become
/// this database's ids, and one with no location here is left out (a record
/// then has none). A policy that applies at chosen locations, none of which is
/// here, or that never had a choice recorded, comes back as "Locations not
/// recorded" (029 FR-014): the map says "every location" to pass the form's
/// rule, and the answer `true` tells the caller to mark the policy afterwards
/// with `mark_locations_unrecorded`.
pub fn locations_by_id(
    conn: &Connection,
    names_from: Option<&Connection>,
    kind: Kind,
    map: &mut Map<String, Value>,
) -> Result<bool, CommandError> {
    if kind != Kind::Policy {
        let id = match map.remove("storageLocationUid") {
            Some(Value::String(uid)) => location_here(conn, names_from, &uid)?,
            _ => None,
        };
        map.insert("storageLocationId".into(), id.map_or(Value::Null, Value::from));
        return Ok(false);
    }
    let mut ids = Vec::new();
    if let Some(Value::Array(uids)) = map.remove("storageLocationUids") {
        for uid in uids.iter().filter_map(Value::as_str) {
            ids.extend(location_here(conn, names_from, uid)?);
        }
    }
    let unscheduled = map.get("blanketCoverageLimit").is_some_and(|limit| !limit.is_null());
    let every = map.get("coversEveryStorageLocation").and_then(Value::as_bool);
    let unrecorded = unscheduled && (every.is_none() || (every == Some(false) && ids.is_empty()));
    if unrecorded {
        map.insert("coversEveryStorageLocation".into(), Value::Bool(true));
        ids.clear();
    }
    map.insert("storageLocationIds".into(), ids.into());
    Ok(unrecorded)
}

/// Puts a policy back in the state a policy from before storage locations is
/// in: no choice of locations recorded (029 FR-014).
pub fn mark_locations_unrecorded(conn: &Connection, policy: i64) -> Result<(), CommandError> {
    conn.cached_execute(
        "UPDATE insurance_policies SET covers_every_storage_location = NULL WHERE id = :id",
        named_params! { ":id": policy },
    )
    .map_err(CommandError::from_db)?;
    conn.cached_execute(
        "DELETE FROM insurance_policy_storage_locations WHERE policy_id = :id",
        named_params! { ":id": policy },
    )
    .map_err(CommandError::from_db)?;
    Ok(())
}

fn record_name(conn: &Connection, record: RecordRef) -> String {
    let table = match record {
        RecordRef::Firearm(_) => "firearms",
        RecordRef::Accessory(_) => "accessories",
    };
    conn.cached_row(
        &format!("SELECT make || ' ' || model FROM {table} WHERE id = :id"),
        named_params! { ":id": record.id() },
        |row| row.get(0),
    )
    .unwrap_or_else(|_| "a record".to_owned())
}

fn policy_name(conn: &Connection, id: i64) -> String {
    conn.cached_row(
        "SELECT name FROM insurance_policies WHERE id = :id",
        named_params! { ":id": id },
        |row| row.get(0),
    )
    .unwrap_or_else(|_| "a policy".to_owned())
}

fn amount_text(amount: Option<i64>) -> String {
    amount.map_or_else(|| "no amount".to_owned(), dollars)
}

pub(crate) fn dollars(amount: i64) -> String {
    let digits = amount.abs().to_string();
    let mut grouped = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(c);
    }
    format!("{}${grouped}", if amount < 0 { "-" } else { "" })
}

/// A photo or document row, without its bytes.
#[derive(Debug, Clone)]
pub struct Attachment {
    pub id: i64,
    pub uid: String,
    pub name: String,
    pub size: u64,
    pub created_at: String,
}

impl Attachment {
    pub(crate) fn describe(&self) -> String {
        format!(
            "{}, {}, added {}",
            self.name,
            size_text(self.size),
            // The date part; a backup's own odd text is shown whole, never sliced
            // through a character.
            self.created_at.get(..10).unwrap_or(&self.created_at)
        )
    }
}

fn size_text(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{} KB", bytes / 1024)
    } else {
        format!("{bytes} bytes")
    }
}

fn name_of_photo(photos: &[Attachment], uid: &str) -> String {
    photos
        .iter()
        .find(|photo| photo.uid == uid)
        .map_or_else(|| "A photo".to_owned(), |photo| photo.name.clone())
}

/// The rows of `table` an owner has, without their bytes (`length()` of a
/// blob reads no content).
pub fn attachments(
    conn: &Connection,
    table: &str,
    bytes: &str,
    owner: &str,
    id: i64,
) -> Result<Vec<Attachment>, CommandError> {
    conn.prepare_cached(&format!(
        "SELECT id, uid, original_filename, length({bytes}), created_at FROM {table}
         WHERE {owner} = :id ORDER BY id"
    ))
    .and_then(|mut stmt| {
        stmt.query_map(named_params! { ":id": id }, |row| {
            Ok(Attachment {
                id: row.get(0)?,
                uid: row.get(1)?,
                name: row.get(2)?,
                size: row.get::<_, i64>(3)? as u64,
                created_at: row.get(4)?,
            })
        })?
        .collect()
    })
    .map_err(CommandError::from_db)
}

// -- Showing values ----------------------------------------------------------

/// A column's label inside a multi-column group, in the words the record page
/// uses (`FirearmRecordPage.tsx`'s facts and title cells, `FirearmForm.tsx`'s
/// Value updated) and the policy form's labels (`InsurancePolicyForm.tsx`).
fn words(column: &str) -> &'static str {
    match column {
        "serialNumber" => "Serial number",
        "firearmTypeId" => "Type",
        "actionTypeId" => "Action",
        "barrelLengthHundredths" => "Barrel length",
        "capacity" => "Capacity",
        "origin" => "Origin",
        "yearOfManufacture" => "Year of manufacture",
        "countryOfManufacture" => "Country of manufacture",
        "importerName" => "Importer",
        "originalMake" => "Original maker",
        "originalModel" => "Original model",
        "originalSerialNumber" => "Original serial number",
        "registrationClassId" => "Registered as",
        "registrationForm" => "Form",
        "registrationApproved" => "Approved",
        "registeredTo" => "Registered to",
        "status" => "Status",
        "dispositionType" => "Disposition",
        "dispositionRecipient" => "Transferred to",
        "dispositionDate" => "Date",
        "dispositionPrice" => "Price received",
        "estimatedValue" => "Replacement value",
        "valueUpdatedOn" => "Value updated",
        "acquisitionType" => "How acquired",
        "acquisitionSource" => "Acquired from",
        "acquisitionDate" => "Date acquired",
        "acquisitionPrice" => "Price paid",
        "blanketCoverageLimit" => "Unscheduled coverage limit",
        "limitPerRecord" => "Limit per firearm or accessory",
        "mountedAccessoriesShareLimit" => "Mounted accessories share the limit",
        "coversUnattachedAccessories" => "Covers accessories not mounted",
        "coversEveryStorageLocation" => "Where it applies",
        "storageLocationUids" => "Locations",
        "effectiveStartDate" => "Coverage starts",
        "effectiveEndDate" => "Coverage ends",
        _ => "",
    }
}

/// An enum column's stored text as the record page shows it
/// (`types.ts`'s `*_OPTIONS`; `Origin`, `AcquisitionType` and `Condition`
/// carry the same labels). Every other string is shown as stored.
pub(crate) fn enum_label(column: &str, text: &str) -> Option<String> {
    // The column's own parser, not a deserializer: `text` can come from another copy.
    let stored = ValueRef::from(text);
    match column {
        "origin" => Origin::column_result(stored).ok().map(|v| v.label().to_owned()),
        "acquisitionType" => {
            AcquisitionType::column_result(stored).ok().map(|v| v.label().to_owned())
        }
        "condition" => Condition::column_result(stored).ok().map(|v| v.label().to_owned()),
        "status" => match text {
            "active" => Some("Active".to_owned()),
            "disposed" => Some("Disposed".to_owned()),
            _ => None,
        },
        "dispositionType" => match text {
            "sold" => Some("Sold".to_owned()),
            "traded" => Some("Traded".to_owned()),
            "gifted" => Some("Gifted".to_owned()),
            "destroyed" => Some("Destroyed".to_owned()),
            "lost_stolen" => Some("Lost or stolen".to_owned()),
            _ => None,
        },
        _ => None,
    }
}

fn lookup(conn: &Connection, table: &str, id: i64) -> String {
    conn.cached_row(
        &format!("SELECT name FROM {table} WHERE id = :id"),
        named_params! { ":id": id },
        |row| row.get(0),
    )
    .unwrap_or_else(|_| "Unknown".to_owned())
}

fn cell(conn: &Connection, backup: Option<&Connection>, column: &str, value: &Value) -> String {
    match (column, value) {
        (_, Value::Null) => String::new(),
        // 029 FR-016: locations are named by uid, in this database or, when
        // they are gone from it, in the backup.
        ("coversEveryStorageLocation", Value::Bool(true)) => "Every location".to_owned(),
        ("coversEveryStorageLocation", Value::Bool(false)) => "Chosen locations".to_owned(),
        ("storageLocationUids", Value::Array(uids)) => uids
            .iter()
            .filter_map(Value::as_str)
            .map(|uid| {
                location_name(conn, uid)
                    .or_else(|| backup.and_then(|backup| location_name(backup, uid)))
                    .unwrap_or_else(|| "A location no longer here".to_owned())
            })
            .collect::<Vec<_>>()
            .join(", "),
        ("storageLocationUid", Value::String(uid)) => location_name(conn, uid)
            .or_else(|| backup.and_then(|backup| location_name(backup, uid)))
            .unwrap_or_else(|| "A location no longer here".to_owned()),
        ("noSerialAttested", Value::Bool(true)) => "No serial number".to_owned(),
        (_, Value::Bool(false)) => String::new(),
        (_, Value::Bool(true)) => "Yes".to_owned(),
        (_, Value::String(text)) if text.is_empty() => String::new(),
        (
            "estimatedValue"
            | "acquisitionPrice"
            | "dispositionPrice"
            | "blanketCoverageLimit"
            | "limitPerRecord"
            | "scheduledCoverageAmount",
            Value::Number(n),
        ) => n.as_i64().map(dollars).unwrap_or_default(),
        ("barrelLengthHundredths" | "overallLengthHundredths", Value::Number(n)) => {
            format!("{:.2} in", n.as_f64().unwrap_or(0.0) / 100.0)
        }
        ("weightTenthsOz", Value::Number(n)) => {
            format!("{:.1} oz", n.as_f64().unwrap_or(0.0) / 10.0)
        }
        ("firearmTypeId", Value::Number(n)) => {
            lookup(conn, "firearm_types", n.as_i64().unwrap_or(0))
        }
        ("actionTypeId", Value::Number(n)) => lookup(conn, "action_types", n.as_i64().unwrap_or(0)),
        ("registrationClassId", Value::Number(n)) => {
            lookup(conn, "registration_classes", n.as_i64().unwrap_or(0))
        }
        ("accessoryKindId", Value::Number(n)) => {
            lookup(conn, "accessory_kinds", n.as_i64().unwrap_or(0))
        }
        (_, Value::String(text)) => enum_label(column, text).unwrap_or_else(|| text.clone()),
        (_, other) => other.to_string(),
    }
}

/// A group's value as the page shows it: a single column's value, or the
/// non-empty ones of several as "label: value".
pub fn show(conn: &Connection, cols: &[&str], map: &Map<String, Value>) -> String {
    show_with(conn, None, cols, map)
}

/// [`show`], naming a location that is no longer in `conn` from `backup`.
fn show_with(
    conn: &Connection,
    backup: Option<&Connection>,
    cols: &[&str],
    map: &Map<String, Value>,
) -> String {
    if let [only] = cols {
        let text = cell(conn, backup, only, map.get(*only).unwrap_or(&Value::Null));
        return if text.is_empty() { "None".to_owned() } else { text };
    }
    let parts: Vec<String> = cols
        .iter()
        .filter_map(|col| {
            let text = cell(conn, backup, col, map.get(*col).unwrap_or(&Value::Null));
            (!text.is_empty()).then(|| {
                if *col == "noSerialAttested" { text } else { format!("{}: {text}", words(col)) }
            })
        })
        .collect();
    if parts.is_empty() { "None".to_owned() } else { parts.join("; ") }
}
