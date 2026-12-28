#![cfg(not(target_os = "macos"))]

mod support;

use support::{Machine, outcome};

#[test]
fn update_stops_before_changing_anything() {
    let machine = Machine::new();
    let outcome = outcome(machine.command(&["update"]).env_remove("GH_TOKEN"));
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome.stderr.contains("does not support this system"),
        "{}",
        outcome.stderr
    );
    assert!(!machine.home().exists());
}
