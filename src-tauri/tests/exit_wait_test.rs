//! A process that exits waits for the threads a session still has running
//! (042 FR-004: the cycle on open runs on one), since an exit under one that
//! is using SQLCipher crashes. The exit is a real one: this test binary, run
//! again as a child.

use std::process::Command;
use std::time::Duration;

use crate::support::test_session;
use tempfile::TempDir;

const MARKER: &str = "HOPLODEX_TEST_EXIT_MARKER";

#[test]
fn an_exit_waits_for_the_threads_still_running() {
    if let Some(marker) = std::env::var_os(MARKER) {
        let dir = TempDir::new().unwrap();
        let (session, _) = test_session(dir.path());
        session.spawn_tracked(move || {
            std::thread::sleep(Duration::from_millis(500));
            std::fs::write(marker, "done").unwrap();
        });
        return;
    }
    let dir = TempDir::new().unwrap();
    let marker = dir.path().join("marker");

    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "exit_wait_test::an_exit_waits_for_the_threads_still_running"])
        .env(MARKER, &marker)
        .status()
        .unwrap();

    assert!(status.success());
    assert!(marker.exists(), "the process exited under a running thread");
}
