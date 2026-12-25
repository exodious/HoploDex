//! The timing budget check, `support::assert_budget` (docs/development/ci.md,
//! "Timing budgets"): an overrun is measured again, up to twice more, and the
//! fastest kept, so only three overruns in a row fail it. Its tries are
//! checked through `support::budget::tries`, which logs nothing, so a CI job's
//! summary gets no stand-in retry.

use std::cell::Cell;
use std::time::{Duration, Instant};

use crate::support;
use crate::support::budget::{TRIES, tries};

const BUDGET: Duration = Duration::from_millis(100);

/// The tries made of `times`, one per try, in ms.
fn tries_of(times: &[u64]) -> Vec<u64> {
    let made = Cell::new(0);
    let tries = tries(BUDGET, || {
        made.set(made.get() + 1);
        Duration::from_millis(times[made.get() - 1])
    });
    tries.iter().map(|took| took.as_millis() as u64).collect()
}

#[test]
fn a_time_within_its_budget_is_measured_once() {
    assert_eq!(tries_of(&[40]), [40]);
    assert_eq!(tries_of(&[100]), [100], "the budget itself is within it");
    let took = support::assert_budget("a stand-in", BUDGET, || Duration::from_millis(40));
    assert_eq!(took, Duration::from_millis(40));
}

#[test]
fn an_overrun_is_measured_again_until_a_try_is_within() {
    assert_eq!(tries_of(&[150, 90]), [150, 90]);
    assert_eq!(tries_of(&[150, 120, 99]), [150, 120, 99]);
}

#[test]
fn only_three_overruns_in_a_row_fail() {
    let three = tries_of(&[150, 120, 101]);
    assert_eq!(three.len(), TRIES);
    assert!(three.iter().all(|ms| *ms > 100), "the check fails on {three:?}");
}

/// A real overrun, not a stand-in: a deliberate slow path, always over its
/// budget, is over in all three tries.
#[test]
fn a_slow_path_is_over_in_all_three_tries() {
    let budget = Duration::from_millis(20);
    let made = Cell::new(0);
    let times = tries(budget, || {
        made.set(made.get() + 1);
        let started = Instant::now();
        std::thread::sleep(Duration::from_millis(60));
        started.elapsed()
    });
    assert_eq!(made.get(), TRIES);
    assert!(times.iter().all(|took| *took > budget), "{times:?}");
}

// --- The switch ----------------------------------------------------------------
//
// A limit is enforced only with `HOPLODEX_BUDGETS=1`, the run before a release.
// The switch is an environment variable, so each case runs in a process of its
// own, which leaves this one's alone.

const STUB: &str = "HOPLODEX_BUDGET_STUB";

/// Not a test of its own: a budget that is always over, in the process the two
/// tests below start. Run on its own, without the variable, it does nothing.
#[test]
fn a_stand_in_over_its_budget() {
    if std::env::var_os(STUB).is_none() {
        return;
    }
    support::assert_budget("a stand-in over its limit", BUDGET, || {
        println!("MEASURED");
        Duration::from_millis(150)
    });
}

/// Runs the stand-in with the switch as `switch` has it. Returns whether it
/// passed, how often it measured, and what it noted as not enforced.
fn over_budget_with(switch: Option<&str>) -> (bool, usize, String) {
    let dir = tempfile::TempDir::new().unwrap();
    let log = dir.path().join("not-enforced.log");
    let mut child = std::process::Command::new(std::env::current_exe().unwrap());
    child
        .args(["--exact", "budget_test::a_stand_in_over_its_budget", "--nocapture"])
        .env(STUB, "1")
        .env("HOPLODEX_BUDGETS_LOG", &log)
        .env_remove("GITHUB_STEP_SUMMARY")
        .env_remove("HOPLODEX_BUDGETS");
    if let Some(value) = switch {
        child.env("HOPLODEX_BUDGETS", value);
    }
    let output = child.output().unwrap();
    let measured = String::from_utf8_lossy(&output.stdout).matches("MEASURED").count();
    (output.status.success(), measured, std::fs::read_to_string(log).unwrap_or_default())
}

#[test]
fn without_the_switch_an_overrun_is_measured_once_noted_and_passes() {
    let (passed, measured, noted) = over_budget_with(None);
    assert!(passed);
    assert_eq!(measured, 1);
    assert!(noted.contains("a stand-in over its limit"), "{noted:?}");
}

/// The default place, where the release run looks. What was there is put back.
#[test]
fn the_note_goes_to_the_repository_root_by_default() {
    let log = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("budgets-not-enforced.log");
    let before = std::fs::read(&log).ok();
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "budget_test::a_stand_in_over_its_budget"])
        .env(STUB, "1")
        .env_remove("HOPLODEX_BUDGETS")
        .env_remove("HOPLODEX_BUDGETS_LOG")
        .env_remove("GITHUB_STEP_SUMMARY")
        .status()
        .unwrap();
    let noted = std::fs::read_to_string(&log).unwrap_or_default();
    match before {
        Some(bytes) => std::fs::write(&log, bytes).unwrap(),
        None => drop(std::fs::remove_file(&log)),
    }
    assert!(status.success());
    assert!(noted.contains("a stand-in over its limit"), "{noted:?}");
}

#[test]
fn with_the_switch_an_overrun_in_all_three_tries_fails() {
    let (passed, measured, noted) = over_budget_with(Some("1"));
    assert!(!passed);
    assert_eq!(measured, TRIES);
    assert_eq!(noted, "");
}
