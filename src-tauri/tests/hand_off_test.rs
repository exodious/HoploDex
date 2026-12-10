//! #410: a second launch can reach the running copy before its main window is
//! ready, and must still bring it to the front once it is. The single-instance
//! plugin is compiled out of debug builds, so this tests the bookkeeping it
//! calls; `scripts/single-instance-check.py` tests the release build.

use hoplodex_lib::hand_off::HandOff;

#[test]
fn a_launch_once_the_window_is_ready_shows_it_at_once() {
    let hand_off = HandOff::default();
    hand_off.ready();

    assert!(hand_off.arrived());
}

#[test]
fn a_launch_before_the_window_is_ready_is_held_until_it_is() {
    let hand_off = HandOff::default();

    assert!(!hand_off.arrived(), "there is no window to show yet");
    assert!(hand_off.ready(), "the held launch is delivered");
}

#[test]
fn becoming_ready_with_no_launch_waiting_shows_nothing() {
    let hand_off = HandOff::default();

    assert!(!hand_off.ready());
}

#[test]
fn several_launches_before_ready_show_the_window_once() {
    let hand_off = HandOff::default();
    assert!(!hand_off.arrived());
    assert!(!hand_off.arrived());

    assert!(hand_off.ready());
    assert!(!hand_off.ready(), "nothing is left waiting");
}
