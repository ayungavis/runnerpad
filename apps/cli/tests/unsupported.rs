#![cfg(not(target_os = "macos"))]

mod support;

use support::{Machine, outcome};

#[test]
fn commands_stop_before_changing_anything() {
    let machine = Machine::new();
    for arguments in [
        &["update"][..],
        &["add", "me/App"],
        &["up", "me/App"],
        &["remove", "me/App"],
        &["remove", "me/App", "--local"],
        &["start", "me/App"],
        &["stop", "me/App"],
        &["status", "me/App"],
        &["run", "me/App"],
    ] {
        let outcome = outcome(machine.command(arguments).env_remove("GH_TOKEN"));
        assert_eq!(outcome.code, Some(1), "{arguments:?}");
        assert!(
            outcome.stderr.contains("does not support this system"),
            "{}",
            outcome.stderr
        );
    }
    assert!(!machine.home().exists());
}
