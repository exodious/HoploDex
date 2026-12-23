//! Copying what the user chose from the other database (032 FR-008 to FR-014;
//! 032 research.md §5, §6). One run plans and saves a whole batch in a single
//! savepoint, through 031's `compare` and `apply` (so a record's fields, photos,
//! documents, mount and coverage are written one way only): policies first, then
//! firearms and accessories, a host before the items mounted on it. A check runs
//! the same batch and always rolls it back; an apply that is refused or stopped
//! saves nothing. The source is only read.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};

use rusqlite::{Connection, named_params};
use serde_json::Value;

use super::matching::{self, Outcome};
use crate::commands::CommandError;
use crate::models::database::OperationKind;
use crate::models::import_database::{
    How, ImportAnswers, ImportCheck, ImportChoice, ImportPolicyAnswer, ImportPolicyQuestion,
    ImportRefusal, ImportResult,
};
use crate::models::restore::{
    Answers, InsuranceAnswer, Kind, RestoreComparison, RestoreResult, RestoreTarget,
};
use crate::services::entry_text::EntryField;
use crate::services::mounts;
use crate::services::restore::apply::apply_with;
use crate::services::restore::compare::{
    Action, Plan, compare_with, id_by_uid, location_here, location_name, record_map, uid_of,
};
use crate::services::suggestions::{self, FieldVocabulary};

/// Whether a run saves (and refuses what it can't) or only reports.
#[derive(Clone, Copy)]
pub enum RunMode<'a> {
    /// `check_import`: nothing is saved, and a refusal is a line of the answer.
    Check,
    /// `apply_import`: the first refusal stops the batch, and replacing needs `confirmed`.
    Apply { confirmed: bool },
    /// An export into a new, empty database (037 FR-007, FR-008): saves like `Apply`, and
    /// takes every value as it is, with no spelling snapped to one already there. It carries
    /// the stop asked as each record is planned and before each of its photos and documents
    /// (037 FR-013).
    Export(&'a dyn Fn() -> bool),
}

impl RunMode<'_> {
    fn snaps(self) -> bool {
        !matches!(self, RunMode::Export(_))
    }
}

pub struct Ran {
    pub check: ImportCheck,
    pub result: ImportResult,
}

const FIELDS: [EntryField; 5] = [
    EntryField::Make,
    EntryField::Model,
    EntryField::Caliber,
    EntryField::Cartridge,
    EntryField::AcquisitionSource,
];
const FIREARM_ONLY_FIELDS: [EntryField; 2] =
    [EntryField::RegistrationForm, EntryField::RegisteredTo];

fn invalid(message: impl Into<String>) -> CommandError {
    CommandError::validation(message, Default::default())
}

fn stopped(mode: RunMode) -> CommandError {
    let operation = match mode {
        RunMode::Check => OperationKind::CheckImport,
        _ => OperationKind::ImportRecords,
    };
    CommandError::operation_stopped(operation, None, None)
}

/// A choice with what the source says about it.
struct Item {
    choice: ImportChoice,
    label: String,
    found: Option<i64>,
    depth: usize,
}

fn label_in_source(source: &Connection, kind: Kind, id: i64) -> Result<String, CommandError> {
    let map = crate::services::restore::compare::record_map(source, kind, id)?;
    Ok(crate::services::restore::compare::describe(&map, kind))
}

/// How many hosts are above a record in the source: a host is saved before its items.
fn depth(source: &Connection, kind: Kind, id: i64) -> usize {
    let mut depth = 0;
    let (mut kind, mut id) = (kind, id);
    while depth < 16 {
        let column = if kind == Kind::Firearm { "item_firearm_id" } else { "item_accessory_id" };
        let host: Option<(Option<i64>, Option<i64>)> = source
            .query_row(
                &format!(
                    "SELECT host_firearm_id, host_accessory_id FROM mounts WHERE {column} = :id"
                ),
                named_params! { ":id": id },
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .ok();
        match host {
            Some((Some(host), _)) => (kind, id) = (Kind::Firearm, host),
            Some((_, Some(host))) => (kind, id) = (Kind::Accessory, host),
            _ => break,
        }
        depth += 1;
    }
    depth
}

/// Checks each choice against the source and what is here now, and puts them
/// in the order they are saved.
fn plan_items(
    conn: &Connection,
    source: &Connection,
    choices: &[ImportChoice],
    mode: RunMode,
    stop: &dyn Fn() -> bool,
) -> Result<Vec<Item>, CommandError> {
    let mut seen = HashSet::new();
    let mut items = Vec::new();
    for choice in choices {
        if stop() {
            return Err(stopped(mode));
        }
        if !seen.insert((choice.kind, choice.backup_id)) {
            return Err(invalid("The same record is chosen twice."));
        }
        if uid_of(source, choice.kind, choice.backup_id)?.is_none() {
            return Err(invalid("A chosen record is not in the other database."));
        }
        let label = label_in_source(source, choice.kind, choice.backup_id)?;
        let found = match (matching::find(conn, source, choice.kind, choice.backup_id)?, choice.how)
        {
            (Outcome::New, How::New) => None,
            (Outcome::Here(found), How::Replace | How::AddAsNew) => Some(found.id),
            (Outcome::Blocked(reason), _) => return Err(invalid(format!("{label}: {reason}"))),
            (Outcome::New, _) => {
                return Err(invalid(format!(
                    "{label} is not here, so there is nothing to replace."
                )));
            }
            (Outcome::Here(_), How::New) => {
                return Err(invalid(format!(
                    "{label} is here already: replace it or add it as new."
                )));
            }
        };
        items.push(Item {
            choice: *choice,
            label,
            found,
            depth: if choice.kind == Kind::Policy {
                0
            } else {
                depth(source, choice.kind, choice.backup_id)
            },
        });
    }
    items.sort_by_key(|item| {
        (
            item.choice.kind != Kind::Policy,
            item.depth,
            item.choice.kind != Kind::Firearm,
            item.choice.backup_id,
        )
    });
    Ok(items)
}

/// What a record's entry text becomes where it differs from a spelling in use
/// here only in letter case or spacing (004 FR-026; 032 FR-013), noted.
fn snap_entries(
    conn: &Connection,
    plan: &mut Plan,
    label: &str,
    notes: &mut Vec<String>,
) -> Result<(), CommandError> {
    for field in
        FIELDS.iter().chain(if plan.kind == Kind::Firearm { &FIREARM_ONLY_FIELDS[..] } else { &[] })
    {
        let Some(Value::String(text)) = plan.backup.get(field.ipc_name()).cloned() else {
            continue;
        };
        let vocabulary = FieldVocabulary::load(conn, *field).map_err(CommandError::from_db)?;
        let (snapped, _) = suggestions::snap(&vocabulary, &text);
        if snapped != text.trim() {
            notes.push(format!(
                "{label}: {} \u{201C}{text}\u{201D} was changed to \u{201C}{snapped}\u{201D}, as it is spelled here.",
                field.label()
            ));
            plan.backup.insert(field.ipc_name().to_owned(), Value::String(snapped));
        }
    }
    Ok(())
}

/// The record here a source identifier stands for: one added under a new
/// identifier by this run, the one with that identifier, or the one the source
/// record matches (a host here by its serial number, a policy by name).
struct Resolver<'a> {
    conn: &'a Connection,
    source: &'a Connection,
    /// Source identifiers of the records added under a new one, to the id here.
    added: RefCell<HashMap<(Kind, String), i64>>,
}

impl Resolver<'_> {
    fn resolve(&self, kind: Kind, uid: &str) -> Result<Option<i64>, CommandError> {
        if let Some(id) = self.added.borrow().get(&(kind, uid.to_owned())) {
            return Ok(Some(*id));
        }
        if let Some(id) = id_by_uid(self.conn, kind, uid)? {
            return Ok(Some(id));
        }
        let Some(backup_id) = id_by_uid(self.source, kind, uid)? else { return Ok(None) };
        Ok(match matching::find(self.conn, self.source, kind, backup_id)? {
            Outcome::Here(found) => Some(found.id),
            _ => None,
        })
    }
}

struct Run<'a> {
    conn: &'a Connection,
    source: &'a Connection,
    resolver: &'a Resolver<'a>,
    today: &'a str,
    answers: &'a ImportAnswers,
    mode: RunMode<'a>,
    check: ImportCheck,
    result: ImportResult,
    questions: BTreeMap<i64, ImportPolicyQuestion>,
}

impl Run<'_> {
    fn refuse(&mut self, record: &str, reason: String) -> Result<(), CommandError> {
        match self.mode {
            RunMode::Check => {
                self.check.refusals.push(ImportRefusal { record: record.to_owned(), reason });
                Ok(())
            }
            RunMode::Apply { .. } | RunMode::Export(_) => {
                Err(invalid(format!("{record}: {reason}")))
            }
        }
    }

    fn tally(&mut self, kind: Kind, replaced: bool) {
        let tally = if replaced { &mut self.result.replaced } else { &mut self.result.created };
        match kind {
            Kind::Firearm => tally.firearms += 1,
            Kind::Accessory => tally.accessories += 1,
            Kind::Policy => tally.policies += 1,
        }
    }

    fn count(&mut self, kind: Kind, ran: &RestoreResult) {
        let n = |key: &str| ran.restored.get(key).copied().unwrap_or(0);
        self.result.photos += n("photos");
        self.result.documents += n("documents");
        self.result.mounts += n("mounts");
        // A policy copied for a record's sake.
        if kind != Kind::Policy {
            self.result.created.policies += n("policy");
        }
    }

    fn one(
        &mut self,
        item: &Item,
        cancel: &dyn Fn() -> bool,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), CommandError> {
        let ImportChoice { kind, backup_id, how } = item.choice;
        let resolver = self.resolver;
        let resolve = |kind: Kind, uid: &str| resolver.resolve(kind, uid);
        let target = RestoreTarget {
            kind,
            record_id: item.found.filter(|_| how == How::Replace),
            backup_id: Some(backup_id),
        };
        let mut plan = compare_with(
            self.conn,
            self.source,
            &target,
            self.today,
            &resolve,
            how == How::AddAsNew,
            true,
        )?;
        let mut answers = Answers::default();
        let chosen: HashSet<String>;
        let mut notes = Vec::new();
        if how == How::Replace {
            // All fields, and the photos and documents the record lacks; never its
            // mount, its scheduled policy or its main photo (owner Q3).
            chosen = plan
                .actions
                .iter()
                .map(|(key, _)| key.as_str())
                .filter(|key| {
                    key.starts_with("field:")
                        || key.starts_with("photo:")
                        || key.starts_with("document:")
                })
                .map(str::to_owned)
                .collect();
            if chosen.is_empty() {
                return Ok(());
            }
            if chosen.iter().any(|key| key.starts_with("field:")) {
                self.check.replaces.push(match item.found {
                    Some(id) => matching::label_here(self.conn, kind, id)?,
                    None => item.label.clone(),
                });
                if let RunMode::Apply { confirmed: false } = self.mode {
                    return Err(CommandError::confirmation_required(
                        "Confirm replacing what is on the records with what the other database holds.",
                    ));
                }
            }
            if self.mode.snaps() {
                snap_entries(self.conn, &mut plan, &item.label, &mut notes)?;
            }
            if kind == Kind::Policy {
                notes.extend(self.policy_places(&item.label, &plan.backup)?);
            }
        } else {
            if let Some(reason) = plan.public.refusal.clone() {
                return self.refuse(&item.label, reason);
            }
            if how == How::AddAsNew
                && matching::add_as_new(self.conn, self.source, kind, backup_id)?.0
                    == crate::models::import_database::Availability::Forbidden
            {
                let reason = matching::add_as_new(self.conn, self.source, kind, backup_id)?.1;
                return self.refuse(&item.label, reason.unwrap_or_default());
            }
            if self.mode.snaps() {
                snap_entries(self.conn, &mut plan, &item.label, &mut notes)?;
            }
            // An export's clash is a disposed firearm's name, which it keeps.
            if plan.public.nickname_taken && !matches!(self.mode, RunMode::Export(_)) {
                answers.nickname = Some(String::new());
                notes.push(format!(
                    "{}: its nickname is used by another firearm here, so it arrives without one.",
                    item.label
                ));
            }
            self.insurance(&plan, &item.label, &mut answers)?;
            self.unmounted(&plan.public, &item.label);
            notes.extend(self.places(&plan, &item.label)?);
            if kind == Kind::Policy {
                notes.extend(self.policy_places(&item.label, &plan.backup)?);
            }
            chosen = plan
                .actions
                .iter()
                .filter(|(_, action)| {
                    matches!(action, Action::Photo(_) | Action::Document(_) | Action::Mount(_))
                })
                .map(|(key, _)| key.clone())
                .collect();
        }
        if cancel() {
            return Err(stopped(self.mode));
        }
        let ran = apply_with(self.conn, self.source, &plan, &chosen, &answers, stop, &resolve)?;
        if how == How::AddAsNew
            && let Some(uid) = uid_of(self.source, kind, backup_id)?
        {
            resolver.added.borrow_mut().insert((kind, uid), ran.record_id);
        }
        self.tally(kind, how == How::Replace);
        self.count(kind, &ran);
        self.check.notes.extend(notes);
        Ok(())
    }

    /// The question about a record's policy that is neither here nor ended, and
    /// its answer (032 FR-011; 031 FR-021).
    fn insurance(
        &mut self,
        plan: &Plan,
        label: &str,
        answers: &mut Answers,
    ) -> Result<(), CommandError> {
        let Some(coverage) = &plan.coverage else { return Ok(()) };
        if coverage.standing == crate::services::restore::compare::Standing::GoneEnded {
            let name: String = self
                .source
                .query_row(
                    "SELECT name FROM insurance_policies WHERE id = :id",
                    named_params! { ":id": coverage.backup_policy },
                    |row| row.get(0),
                )
                .map_err(CommandError::from_db)?;
            self.check
                .notes
                .push(format!("{label}: its policy {name} has ended, so it arrives unscheduled."));
        }
        let Some(question) = &plan.public.insurance_question else { return Ok(()) };
        let entry = self.questions.entry(coverage.backup_policy);
        let asked = match entry {
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::btree_map::Entry::Vacant(entry) => {
                let (start, end): (String, String) = self
                    .source
                    .query_row(
                        "SELECT effective_start_date, effective_end_date FROM insurance_policies
                         WHERE id = :id",
                        named_params! { ":id": coverage.backup_policy },
                        |row| Ok((row.get(0)?, row.get(1)?)),
                    )
                    .map_err(CommandError::from_db)?;
                entry.insert(ImportPolicyQuestion {
                    policy_backup_id: coverage.backup_policy,
                    policy_name: question.policy_name.clone(),
                    start_date: start,
                    end_date: end,
                    records: Vec::new(),
                    can_copy_policy: question.can_restore_policy,
                    reason: question.reason.clone(),
                })
            }
        };
        asked.records.push(label.to_owned());
        let answer = self.answers.insurance.get(&coverage.backup_policy).copied();
        answers.insurance = Some(match (answer, self.mode) {
            (Some(ImportPolicyAnswer::WithoutPolicy), _) => InsuranceAnswer::WithoutPolicy,
            (Some(ImportPolicyAnswer::AlsoCopyPolicy), _) => InsuranceAnswer::AlsoRestorePolicy,
            (None, RunMode::Check) => InsuranceAnswer::WithoutPolicy,
            (None, RunMode::Apply { .. } | RunMode::Export(_)) => {
                return Err(invalid(format!(
                    "Choose what to do about the insurance policy {}.",
                    question.policy_name
                )));
            }
        });
        if answers.insurance == Some(InsuranceAnswer::AlsoRestorePolicy)
            && !question.can_restore_policy
        {
            let reason = question.reason.clone().unwrap_or_default();
            return self.refuse(label, reason);
        }
        if answers.insurance == Some(InsuranceAnswer::AlsoRestorePolicy) {
            let map = record_map(self.source, Kind::Policy, coverage.backup_policy)?;
            let notes = self.policy_places(&question.policy_name, &map)?;
            self.check.notes.extend(notes);
        }
        Ok(())
    }

    /// Where a copied record was kept, when no location here has its uid or its
    /// name: it arrives with no location, and a note says which place and why
    /// (032 FR-011; owner "2 B+D"). An item that arrives mounted takes its host's.
    fn places(&self, plan: &Plan, label: &str) -> Result<Option<String>, CommandError> {
        if plan.kind == Kind::Policy {
            return Ok(None);
        }
        let mounted =
            plan.actions.iter().any(|(_, action)| matches!(action, Action::Mount(Some(_))));
        let Some(Value::String(uid)) = plan.backup.get("storageLocationUid") else {
            return Ok(None);
        };
        if mounted || location_here(self.conn, Some(self.source), uid)?.is_some() {
            return Ok(None);
        }
        let place = location_name(self.source, uid).unwrap_or_default();
        Ok(Some(format!("{label}: {place} is not here, so it has no location.")))
    }

    /// Which of the places a policy applies at are not here, by uid or name, and
    /// what becomes of it: left out, or "Locations not recorded" when none is
    /// (032 FR-011; 029 FR-014).
    fn policy_places(
        &self,
        name: &str,
        map: &serde_json::Map<String, Value>,
    ) -> Result<Option<String>, CommandError> {
        if map.get("coversEveryStorageLocation").and_then(Value::as_bool) != Some(false) {
            return Ok(None);
        }
        let mut gone = Vec::new();
        let mut kept = 0;
        for uid in map
            .get("storageLocationUids")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            if location_here(self.conn, Some(self.source), uid)?.is_some() {
                kept += 1;
            } else {
                gone.push(location_name(self.source, uid).unwrap_or_default());
            }
        }
        if gone.is_empty() {
            return Ok(None);
        }
        gone.sort();
        let names = gone.join(", ");
        let (is, it) = if gone.len() == 1 { ("is", "it is") } else { ("are", "they are") };
        Ok(Some(if kept == 0 {
            format!(
                "{name}: it applies at {names}, which {is} not here, so its locations are not recorded."
            )
        } else {
            format!("{name}: it also applies at {names}, which {is} not here, so {it} left out.")
        }))
    }

    /// An item whose host is neither chosen nor here arrives unmounted (032 FR-012).
    fn unmounted(&mut self, public: &RestoreComparison, label: &str) {
        for note in &public.notes {
            if note.starts_with("It was mounted on ") {
                let why = if matches!(self.mode, RunMode::Export(_)) {
                    note.replace(
                        "is no longer in the collection.",
                        "was not among the records exported. It is unmounted in the new database.",
                    )
                } else {
                    format!("{note} It arrives unmounted.")
                };
                self.check.unmounted.push(format!("{label}: {why}"));
            }
        }
    }
}

/// Plans and saves (or only plans, for a check) the batch (032 research.md §6).
pub fn run(
    conn: &Connection,
    source: &Connection,
    choices: &[ImportChoice],
    answers: &ImportAnswers,
    mode: RunMode,
    today: &str,
    cancel: &dyn Fn() -> bool,
) -> Result<Ran, CommandError> {
    // Asked as each record is planned and before each of its photos and
    // documents. An export's `cancel` also counts its progress, so it brings its own.
    let stop = match mode {
        RunMode::Export(stop) => stop,
        _ => cancel,
    };
    let items = plan_items(conn, source, choices, mode, stop)?;
    let resolver = Resolver { conn, source, added: RefCell::new(HashMap::new()) };
    let mut run = Run {
        conn,
        source,
        resolver: &resolver,
        today,
        answers,
        mode,
        check: ImportCheck::default(),
        result: ImportResult::default(),
        questions: BTreeMap::new(),
    };
    let body = |run: &mut Run| -> Result<(), CommandError> {
        for item in &items {
            if cancel() {
                return Err(stopped(mode));
            }
            // A refused record leaves nothing of itself; in a check the rest go on.
            match mounts::atomically(conn, || run.one(item, cancel, stop)) {
                // Named for this run: a record's copy reports a stop as a restore's.
                Err(err) if err.code == "OPERATION_STOPPED" => return Err(stopped(mode)),
                // With the transaction gone, the records after this one would be
                // saved for real.
                Err(err)
                    if matches!(mode, RunMode::Check)
                        && err.code != "CONFIRMATION_REQUIRED"
                        && !conn.is_autocommit() =>
                {
                    run.check
                        .refusals
                        .push(ImportRefusal { record: item.label.clone(), reason: err.message });
                }
                // A refusal of the save rules names the record in the way.
                Err(mut err)
                    if !matches!(
                        err.code.as_str(),
                        "CONFIRMATION_REQUIRED" | "OPERATION_STOPPED"
                    ) && !err.code.starts_with("DATABASE_")
                        && !err.message.starts_with(&item.label) =>
                {
                    err.message = format!("{}: {}", item.label, err.message);
                    return Err(err);
                }
                other => other?,
            }
        }
        Ok(())
    };
    match mode {
        RunMode::Check => {
            conn.execute_batch("SAVEPOINT hd_import_check").map_err(CommandError::from_db)?;
            let outcome = body(&mut run);
            let _ = conn.execute_batch("ROLLBACK TO hd_import_check; RELEASE hd_import_check");
            outcome?;
        }
        RunMode::Apply { .. } | RunMode::Export(_) => mounts::atomically(conn, || body(&mut run))?,
    }
    run.check.policy_questions = run.questions.into_values().collect();
    run.result.notes = run.check.notes.iter().chain(&run.check.unmounted).cloned().collect();
    Ok(Ran { check: run.check, result: run.result })
}
