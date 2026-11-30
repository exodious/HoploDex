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
