//! Timing budgets, best of three (docs/development/ci.md, "Timing budgets"):
//! the integration tests' `support::assert_budget`, and the unit tests'
//! `crate::budget::assert_budget` (`lib.rs` includes this file). The same rule
//! as `expectWithinBudget` in `e2e/support/budgets.ts`.
// Not every test program (or OS's unit tests) has a budget.
#![allow(dead_code)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How many times a budget is measured at most: once, and twice more when over.
pub const TRIES: usize = 3;

/// Checks a timing budget. A limit is enforced only with `HOPLODEX_BUDGETS=1`,
/// the run before a release; otherwise `measure` runs once and a time over
/// `budget` is only noted ([`note_not_enforced`]). `measure` does the timed work and returns how long
/// it took. A time over `budget` is measured again, up to twice more, and the
/// fastest kept, so a burst of load on a shared machine doesn't fail a budget
/// the code meets: it fails only when all three tries are over. So `measure`
/// must be able to run again from the same start. A budget that needed a retry
/// is logged with each try's time ([`log_retries`]). Returns the fastest time.
pub fn assert_budget(
    what: &str,
    budget: Duration,
    mut measure: impl FnMut() -> Duration,
) -> Duration {
    if std::env::var_os("HOPLODEX_BUDGETS").is_none_or(|v| v != "1") {
        let took = measure();
        if took > budget {
            note_not_enforced(what, budget, took);
        }
        return took;
    }
    let tries = tries(budget, measure);
    let fastest = tries.iter().copied().min().unwrap_or_default();
    if tries.len() > 1 {
        log_retries(what, budget, &tries, fastest <= budget);
    }
    assert!(
        fastest <= budget,
        "{what}: over its {budget:?} budget in all {TRIES} tries: {tries:?}"
    );
    fastest
}

/// Each try's time: `measure` once, and again while every time so far is over
/// `budget`, up to [`TRIES`] in all. [`assert_budget`] without the log or the
/// check, which its own tests use so that a CI job's summary gets no stand-in.
pub fn tries(budget: Duration, mut measure: impl FnMut() -> Duration) -> Vec<Duration> {
    let mut tries = vec![measure()];
    while tries.len() < TRIES && tries.iter().all(|took| *took > budget) {
        tries.push(measure());
    }
    tries
}

/// Logs a budget that needed a retry, so one that keeps needing them shows up:
/// on stderr, which a test runner shows with a failure (nextest with every
/// test under `--no-capture`), and in the CI job's summary, the file GitHub
/// Actions names in `GITHUB_STEP_SUMMARY`.
fn log_retries(what: &str, budget: Duration, tries: &[Duration], held: bool) {
    let test = std::thread::current().name().unwrap_or("a test").to_owned();
    let outcome = if held { "held" } else { "over in every try" };
    let line = format!(
        "Timing budget re-measured in `{test}`: {what}: budget {budget:?}, tries {tries:?}, {outcome}"
    );
    eprintln!("{line}");
    summarize(&line);
}

/// Notes a limit that was only logged: on stderr, in the CI job's summary, and
/// in the file the release run looks for, `HOPLODEX_BUDGETS_LOG` or
/// `budgets-not-enforced.log` at the repository root.
fn note_not_enforced(what: &str, budget: Duration, took: Duration) {
    let line = format!("Timing budget not enforced: {what}: budget {budget:?}, took {took:?}");
    eprintln!("{line}");
    summarize(&line);
    let log = std::env::var_os("HOPLODEX_BUDGETS_LOG").filter(|p| !p.is_empty()).map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../budgets-not-enforced.log"),
        PathBuf::from,
    );
    append(&log, &line);
}

/// One line in the CI job's summary, the file `GITHUB_STEP_SUMMARY` names.
fn summarize(line: &str) {
    if let Some(summary) = std::env::var_os("GITHUB_STEP_SUMMARY") {
        append(Path::new(&summary), &format!("- {line}"));
    }
}

/// Only the note is lost if the file can't be written.
fn append(file: &Path, line: &str) {
    let _ = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(file)
        .and_then(|mut file| writeln!(file, "{line}"));
}
