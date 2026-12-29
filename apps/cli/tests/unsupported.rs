#![cfg(not(target_os = "macos"))]

mod support;

use support::{Machine, outcome};

const COMMANDS: [&[&str]; 9] = [
    &["update"],
    &["add", "me/App"],
    &["up", "me/App"],
    &["remove", "me/App"],
    &["remove", "me/App", "--local"],
    &["start", "me/App"],
    &["stop", "me/App"],
    &["status", "me/App"],
    &["run", "me/App"],
];

#[test]
fn commands_stop_before_changing_anything() {
    let machine = Machine::new();
    for arguments in COMMANDS {
        let mut command = machine.command(arguments);
        command
            .env_remove("RUNNERPAD_EXPERIMENTAL")
            .env_remove("GH_TOKEN");
        let outcome = outcome(&mut command);
        assert_eq!(outcome.code, Some(1), "{arguments:?}");
        assert!(
            outcome.stderr.contains("does not support this system"),
            "{}",
            outcome.stderr
        );
    }
    assert!(!machine.home().exists());
}
